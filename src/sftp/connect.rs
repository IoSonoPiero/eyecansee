//! Opening an SFTP connection as `ssh` would: the host as `~/.ssh/config` describes it (alias,
//! HostName, User, Port, IdentityFile), the server's key checked against `~/.ssh/known_hosts`,
//! then the login: a saved server only with its own password and key; any other address with the
//! key files without a passphrase or the password. Never the system's SSH agent (user's rule).
//! Not supported: ProxyJump and ProxyCommand.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::client::{self, AuthResult, Handle, KeyboardInteractiveAuthResponse};
use russh::keys::{self, HashAlg, PrivateKeyWithHashAlg, PublicKey, PublicKeyOrCertificate};

use crate::source::{Error, SILENT};

/// Where to connect, as the address gives it; what is missing comes from `~/.ssh/config`.
#[derive(Clone, PartialEq, Eq)]
pub struct Target {
    /// "" = the one in `~/.ssh/config`, or the user logged in on this computer.
    pub user: String,
    pub host: String,
    pub port: Option<u16>,
    pub password: Option<String>,
    /// A saved server's key file and its passphrase ("" = none).
    pub key: Option<(PathBuf, String)>,
    /// A saved server: only its own password and key, never the keys in ~/.ssh.
    pub saved: bool,
}

/// Without its password and the passphrase of its key, which a line of the log could show (audit 30/12 S30.d1).
impl std::fmt::Debug for Target {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Target").field("user", &self.user).field("host", &self.host).field("port", &self.port).field("password", &self.password.as_ref().map(|_| "***")).field("key", &self.key.as_ref().map(|k| &k.0)).field("saved", &self.saved).finish()
    }
}

/// Servers logged in to with an RSA key in this session, each warned once, and the one whose
/// warning is still to be shown (`rsa_login`): ed25519 is the default of ssh-keygen today.
static RSA: Mutex<(Vec<String>, Option<String>)> = Mutex::new((Vec::new(), None));

/// The server just logged in to with an RSA key, to warn about it once.
pub fn rsa_login() -> Option<String> {
    RSA.lock().unwrap().1.take()
}

/// A server key not in known_hosts, to ask the user about.
#[derive(Clone, PartialEq, Debug)]
pub struct Unknown {
    /// The server, as the question names it.
    pub label: String,
    host: String,
    port: u16,
    key: PublicKey,
}

impl Unknown {
    /// The key's fingerprint, as ssh shows it.
    pub fn fingerprint(&self) -> String {
        self.key.fingerprint(HashAlg::Sha256).to_string()
    }
}

#[cfg(test)]
impl Unknown {
    /// A made-up server with a made-up ed25519 key (made for the tests, no server has it).
    pub fn made_up(label: &str) -> Self {
        let key = PublicKey::from_openssh("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAICZmqgzxve/DNGiRQgqurmn1W9XZ3RNZju6f22TBRQiw").unwrap();
        Unknown { label: label.to_string(), host: label.to_string(), port: 22, key }
    }
}

/// The key of the last connection refused for it, waiting for the app to ask (`take`).
static UNKNOWN: Mutex<Option<Unknown>> = Mutex::new(None);

/// The server whose key is waiting to be asked about: its name and the key's fingerprint.
pub fn unknown() -> Option<(String, String)> {
    UNKNOWN.lock().unwrap().as_ref().map(|u| (u.label.clone(), u.fingerprint()))
}

/// The key waiting, to be asked about: the question keeps it, and what it shows is what `trust`
/// saves (audit 2.10). It stays waiting until the answer (`forget`).
pub fn pending() -> Option<Unknown> {
    UNKNOWN.lock().unwrap().clone()
}

/// After an answer: what connections left meanwhile is not asked about with the next server.
pub fn forget() {
    UNKNOWN.lock().unwrap().take();
}

/// The user trusts the key asked about: written to `~/.ssh/known_hosts`, as ssh does.
pub fn trust(u: &Unknown) {
    #[cfg(not(test))]
    let r = keys::known_hosts::learn_known_hosts(&u.host, u.port, &u.key);
    // Never the user's.
    #[cfg(test)]
    let r = keys::known_hosts::learn_known_hosts_path(&u.host, u.port, &u.key, crate::test_live::ssh_dir().join("known_hosts"));
    log!("sftp: key of {} trusted: {r:?}", u.label);
}

pub(super) struct Client {
    label: String,
    host: String,
    port: u16,
    /// The known_hosts file read; `None` = russh's own (`~/.ssh/known_hosts`).
    known_hosts: Option<PathBuf>,
    /// Why the key was refused, read after `connect` fails.
    refused: Arc<Mutex<Option<Error>>>,
}

impl client::Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        let PublicKeyOrCertificate::PublicKey { key, .. } = key else {
            *self.refused.lock().unwrap() = Some(("error-detail", format!("{}: host certificates are not supported", self.label)));
            return Ok(false);
        };
        let known = match &self.known_hosts {
            Some(file) => keys::check_known_hosts_path(&self.host, self.port, key, file),
            None => keys::check_known_hosts(&self.host, self.port, key),
        };
        let refused = match known {
            Ok(true) => return Ok(true),
            Err(keys::Error::KeyChanged { line }) => ("error-host-changed", format!("{} (known_hosts, line {line})", self.label)),
            // Not there, or no known_hosts yet.
            _ => {
                *UNKNOWN.lock().unwrap() = Some(Unknown { label: self.label.clone(), host: self.host.clone(), port: self.port, key: key.clone() });
                ("error-host-unknown", self.label.clone())
            }
        };
        log!("sftp: key of {} refused: {}", self.label, refused.0);
        *self.refused.lock().unwrap() = Some(refused);
        Ok(false)
    }
}

/// Host, port, user and key files after `~/.ssh/config`.
struct Resolved {
    host: String,
    port: u16,
    user: String,
    files: Vec<PathBuf>,
    key: Option<(PathBuf, String)>,
    saved: bool,
}

/// `ssh`: the folder of `config` and of the keys; `None` = `~/.ssh`.
fn resolve(t: &Target, ssh: Option<&Path>) -> Resolved {
    let host = crate::source::bare_host(&t.host);
    let cfg = match ssh {
        Some(dir) => russh_config::parse_path(dir.join("config"), host),
        None => russh_config::parse_home(host),
    };
    let cfg = cfg.unwrap_or_else(|_| russh_config::Config::default(host));
    let user = if t.user.is_empty() { cfg.user() } else { t.user.clone() };
    let mut files = cfg.host_config.identity_file.clone().unwrap_or_default();
    if let Some(ssh) = ssh.map(Path::to_path_buf).or_else(|| std::env::home_dir().map(|h| h.join(".ssh"))) {
        files.extend(["id_ed25519", "id_ecdsa", "id_rsa"].map(|f| ssh.join(f)));
    }
    Resolved { host: cfg.host().to_string(), port: t.port.unwrap_or_else(|| cfg.port()), user, files, key: t.key.clone(), saved: t.saved }
}

/// The server as the user wrote it, with the address it stands for when it is an alias of
/// `~/.ssh/config`: "nas (192.0.2.10:2222)".
fn label(t: &Target, r: &Resolved) -> String {
    // An IPv6 address as in the address of the server.
    let host = if r.host.contains(':') { format!("[{}]", r.host) } else { r.host.clone() };
    let addr = if r.port == 22 { host } else { format!("{host}:{}", r.port) };
    if crate::source::bare_host(&t.host) == r.host { addr } else { format!("{} ({addr})", t.host) }
}

/// russh's key exchanges with ECDH before Diffie-Hellman, and the Diffie-Hellman group exchange
/// last: with it the SFTP of a Hetzner Storage Box on port 22 (ProFTPD mod_sftp) failed with "Key
/// exchange init failed", while group14, group16 and ECDH worked (2026-10-30).
const KEX: &[russh::kex::Name] = &[
    russh::kex::MLKEM768X25519_SHA256,
    russh::kex::CURVE25519,
    russh::kex::CURVE25519_PRE_RFC_8731,
    russh::kex::ECDH_SHA2_NISTP256,
    russh::kex::ECDH_SHA2_NISTP384,
    russh::kex::ECDH_SHA2_NISTP521,
    russh::kex::DH_G18_SHA512,
    russh::kex::DH_G17_SHA512,
    russh::kex::DH_G16_SHA512,
    russh::kex::DH_G15_SHA512,
    russh::kex::DH_G14_SHA256,
    russh::kex::DH_GEX_SHA256,
    russh::kex::EXTENSION_SUPPORT_AS_CLIENT,
    russh::kex::EXTENSION_OPENSSH_STRICT_KEX_AS_CLIENT,
];

/// The whole login, every key and password tried: a few answers of the server, some of them after
/// its pause for a refused password (2-3 s in OpenSSH [Inference]).
const LOGIN: Duration = Duration::from_secs(30);

/// Connected and logged in. `ssh`: the folder of `config`, `known_hosts` and the keys, instead of
/// `~/.ssh` (the tests' own).
pub(super) async fn connect(t: &Target, ssh: Option<&Path>) -> Result<Handle<Client>, Error> {
    #[cfg(test)]
    crate::test_live::own_keys(ssh, t.key.iter().map(|k| &k.0))?;
    let r = resolve(t, ssh);
    // What `config` makes of the name, and the keys it gives.
    #[cfg(test)]
    crate::test_live::host(&r.host).and_then(|()| crate::test_live::own_keys(ssh, &r.files))?;
    let label = label(t, &r);
    // A saved key that does not open (wrong passphrase, missing file): no login another way.
    let key = match &r.key {
        Some((file, passphrase)) => match keys::load_secret_key(file, (!passphrase.is_empty()).then_some(passphrase.as_str())) {
            Ok(key) => Some(key),
            Err(e) => {
                log!("sftp: saved key {}: {e}", file.display());
                return Err(("error-key-failed", label));
            }
        },
        None => None,
    };
    let refused = Arc::new(Mutex::new(None));
    let known_hosts = ssh.map(|dir| dir.join("known_hosts"));
    let handler = Client { label: label.clone(), host: r.host.clone(), port: r.port, known_hosts: known_hosts.clone(), refused: refused.clone() };
    let config = Arc::new(client::Config {
        keepalive_interval: Some(Duration::from_secs(30)),
        // russh's 2 MiB (asked again at half) held downloads from a Storage Box (50 ms ping) to
        // 10 MB/s; 8 MiB gave 22-31, like FileZilla.
        window_size: 8 << 20,
        preferred: russh::Preferred { key: known_first(&r.host, r.port, known_hosts.as_deref()).into(), kex: KEX.into(), ..Default::default() },
        ..Default::default()
    });
    // What `client::connect` does (its `nodelay` is off here), which does not tell the address it
    // reached: the key is checked by `handler` as with it.
    let connecting = async {
        let socket = tokio::net::TcpStream::connect((r.host.as_str(), r.port)).await?;
        let peer = socket.peer_addr();
        let handle = client::connect_stream(config, socket, handler).await?;
        if let Ok(peer) = peer {
            crate::save_dialogs::saving::reached(&t.host, peer.ip());
        }
        Ok::<_, russh::Error>(handle)
    };
    let mut handle = match tokio::time::timeout(Duration::from_secs(20), connecting).await {
        Err(_) => return Err((SILENT, label)),
        Ok(Err(e)) => return Err(refused.lock().unwrap().take().unwrap_or(("error-detail", format!("{label}: {e}")))),
        Ok(Ok(h)) => h,
    };
    // Within a time limit too: the connection's lock is held meanwhile, and every request waits
    // for it (#75).
    let rsa = match tokio::time::timeout(LOGIN, login(&mut handle, &r, t.password.as_deref(), key)).await {
        Err(_) => return Err((SILENT, label)),
        Ok(r) => r,
    };
    let rsa = rsa.map_err(|()| ("error-login-ssh", format!("{}@{label}", r.user)))?;
    log!("sftp: logged in to {label} as {}{}", r.user, if rsa { " with an RSA key" } else { "" });
    let mut warned = RSA.lock().unwrap();
    if rsa && !warned.0.contains(&label) {
        warned.0.push(label.clone());
        warned.1 = Some(label);
    }
    drop(warned);
    Ok(handle)
}

/// The key types known_hosts has for this server first, as ssh does: otherwise a server with an
/// ECDSA line would offer its Ed25519 key and look unknown.
fn known_first(host: &str, port: u16, known_hosts: Option<&Path>) -> Vec<keys::Algorithm> {
    let known = match known_hosts {
        Some(file) => keys::known_hosts::known_host_keys_path(host, port, file),
        None => keys::known_hosts::known_host_keys(host, port),
    };
    let mut algs: Vec<_> = known.unwrap_or_default().into_iter().map(|(_, k)| k.algorithm()).collect();
    for a in russh::Preferred::default().key.iter() {
        if !algs.contains(a) {
            algs.push(a.clone());
        }
    }
    algs
}

/// As ssh: every key until the server accepts one or stops answering (MaxAuthTries). A password
/// in the address goes first: whoever typed it wants to log in with it. `Ok(true)`: with an RSA key.
async fn login(h: &mut Handle<Client>, r: &Resolved, password: Option<&str>, key: Option<keys::PrivateKey>) -> Result<bool, ()> {
    if let Some(p) = password
        && password_login(h, &r.user, p).await
    {
        return Ok(false);
    }
    let rsa_hash = h.best_supported_rsa_hash().await.ok().flatten().flatten();
    if let Some(key) = key
        && let Some(rsa) = key_login(h, &r.user, key, rsa_hash).await
    {
        return Ok(rsa);
    }
    if r.saved {
        return Err(());
    }
    for file in r.files.iter().filter(|f| f.exists()) {
        // A key with a passphrase is skipped: never the system's agent (the user's rule), so a
        // saved server with its passphrase is the way to use it.
        let Ok(key) = keys::load_secret_key(file, None) else { continue };
        if let Some(rsa) = key_login(h, &r.user, key, rsa_hash).await {
            return Ok(rsa);
        }
    }
    Err(())
}

/// A private key: `Some(it is RSA)` when the server accepts it.
async fn key_login(h: &mut Handle<Client>, user: &str, key: keys::PrivateKey, rsa_hash: Option<HashAlg>) -> Option<bool> {
    let rsa = key.algorithm().is_rsa();
    let key = PrivateKeyWithHashAlg::new(Arc::new(key), rsa_hash);
    matches!(h.authenticate_publickey(user, key).await, Ok(AuthResult::Success)).then_some(rsa)
}

/// "password", or "keyboard-interactive" answering each question with the password (servers
/// that only allow the latter ask just for it).
async fn password_login(h: &mut Handle<Client>, user: &str, password: &str) -> bool {
    if matches!(h.authenticate_password(user, password).await, Ok(AuthResult::Success)) {
        return true;
    }
    let mut step = h.authenticate_keyboard_interactive_start(user, None).await;
    for _ in 0..3 {
        match step {
            Ok(KeyboardInteractiveAuthResponse::Success) => return true,
            Ok(KeyboardInteractiveAuthResponse::InfoRequest { prompts, .. }) => {
                let answers = prompts.iter().map(|_| password.to_string()).collect();
                step = h.authenticate_keyboard_interactive_respond(answers).await;
            }
            _ => return false,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    /// Without a line in ~/.ssh/config the address is used as it is, on port 22.
    #[test]
    fn resolve_without_config() {
        let t = super::Target { user: "me".into(), host: "server.invalid".into(), port: None, password: None, key: None, saved: false };
        // Not the user's `~/.ssh/config`: a folder that is not there.
        let ssh = std::env::temp_dir().join("eyecansee-no-ssh-folder");
        let r = super::resolve(&t, Some(&ssh));
        assert_eq!((r.host.as_str(), r.port, r.user.as_str()), ("server.invalid", 22, "me"));
        let t = super::Target { port: Some(2222), ..t };
        assert_eq!(super::resolve(&t, Some(&ssh)).port, 2222);
    }

    /// The tests keep to the test container also where their `config` leads elsewhere, by the name or by
    /// the key, and where a test would use `~/.ssh` (`test_live`).
    #[test]
    fn a_config_leads_no_test_elsewhere() {
        let ssh = crate::test_folders::Scratch::new("eyecansee-config-elsewhere");
        let rt = tokio::runtime::Runtime::new().unwrap();
        let theirs = std::env::home_dir().unwrap().join(".ssh/made-up");
        let t = |key| super::Target { user: "me".into(), host: "localhost".into(), port: Some(1), password: None, key, saved: false };
        let refused = |t: &super::Target, config: &str| {
            std::fs::write(ssh.join("config"), config).unwrap();
            rt.block_on(super::connect(t, Some(&ssh))).err().unwrap().1
        };
        assert!(refused(&t(None), "Host localhost\n    HostName server.invalid\n").contains("only to the test container"));
        assert!(refused(&t(None), &format!("Host localhost\n    IdentityFile {}\n", theirs.display())).contains("own SSH folder"));
        assert!(refused(&t(Some((theirs, String::new()))), "").contains("own SSH folder"));
        assert!(super::super::Server::shared(t(None)).ssh.is_some(), "~/.ssh in a test");
    }

    /// Audit 30/12 N49.4: an IPv6 address, between "[" and "]" in a server's address, is connected to
    /// without them, and shown as it was typed. One of those kept for examples (RFC 3849).
    #[test]
    fn an_ipv6_address_without_its_brackets() {
        let t = super::Target { user: "me".into(), host: "[2001:db8::1]".into(), port: None, password: None, key: None, saved: false };
        let r = super::resolve(&t, Some(std::path::Path::new("/made up/no ssh folder")));
        assert_eq!(r.host, "2001:db8::1");
        assert_eq!(super::label(&t, &r), "[2001:db8::1]");
        // Of FTPS too: the name its certificate is checked for.
        assert!(rustls::pki_types::ServerName::try_from(crate::source::bare_host(&t.host)).is_ok());
        assert_eq!(super::label(&t, &super::Resolved { port: 2222, ..r }), "[2001:db8::1]:2222");
    }

    /// An alias shows the address it stands for; an address is shown once.
    #[test]
    fn label_of_alias() {
        let t = super::Target { user: String::new(), host: "box".into(), port: None, password: None, key: None, saved: false };
        let r = |host: &str, port| super::Resolved { host: host.into(), port, user: String::new(), files: vec![], key: None, saved: false };
        assert_eq!(super::label(&t, &r("10.0.0.1", 2222)), "box (10.0.0.1:2222)");
        assert_eq!(super::label(&t, &r("box", 22)), "box");
    }

    /// What the client offered with russh 0.65.4, read off the wire by `offered_algorithms_kept`.
    const KEX: &[&str] = &[
        "mlkem768x25519-sha256",
        "curve25519-sha256",
        "curve25519-sha256@libssh.org",
        "ecdh-sha2-nistp256",
        "ecdh-sha2-nistp384",
        "ecdh-sha2-nistp521",
        "diffie-hellman-group18-sha512",
        "diffie-hellman-group17-sha512",
        "diffie-hellman-group16-sha512",
        "diffie-hellman-group15-sha512",
        "diffie-hellman-group14-sha256",
        "diffie-hellman-group-exchange-sha256",
        "ext-info-c",
        "kex-strict-c-v00@openssh.com",
    ];
    const KEY: &[&str] = &["ssh-ed25519", "ecdsa-sha2-nistp256", "ecdsa-sha2-nistp384", "ecdsa-sha2-nistp521", "rsa-sha2-512", "rsa-sha2-256", "ssh-rsa"];
    const CIPHER: &[&str] = &["chacha20-poly1305@openssh.com", "aes256-gcm@openssh.com", "aes256-ctr", "aes192-ctr", "aes128-ctr"];
    const MAC: &[&str] = &["hmac-sha2-512-etm@openssh.com", "hmac-sha2-256-etm@openssh.com", "hmac-sha2-512", "hmac-sha2-256"];
    const COMPRESSION: &[&str] = &["none", "zlib", "zlib@openssh.com"];

    /// The lists of the client's first message (KEXINIT) as a server reads them: key exchanges,
    /// host keys, then ciphers, MACs and compression each way.
    async fn offered(listener: tokio::net::TcpListener) -> Vec<Vec<String>> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (mut s, _) = listener.accept().await.unwrap();
        s.write_all(b"SSH-2.0-Test\r\n").await.unwrap();
        let mut banner = Vec::new();
        while !banner.ends_with(b"\n") {
            banner.push(s.read_u8().await.unwrap());
        }
        let mut packet = vec![0; s.read_u32().await.unwrap() as usize];
        s.read_exact(&mut packet).await.unwrap();
        let payload = &packet[1..packet.len() - packet[0] as usize];
        assert_eq!(payload[0], 20, "not a KEXINIT");
        let mut r = &payload[17..];
        (0..8)
            .map(|_| {
                let n = u32::from_be_bytes(r[..4].try_into().unwrap()) as usize;
                let list = std::str::from_utf8(&r[4..4 + n]).unwrap().split(',').map(String::from).collect();
                r = &r[4 + n..];
                list
            })
            .collect()
    }

    /// Every algorithm the client offered with russh 0.65 is offered still: russh 0.66 put them
    /// behind features, and one left out would shut out the servers that speak only it. Read off
    /// the wire, from `connect` itself; new ones may come.
    #[test]
    fn offered_algorithms_kept() {
        let lists = tokio::runtime::Runtime::new().unwrap().block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = tokio::spawn(offered(listener));
            let t = super::Target { user: "me".into(), host: "127.0.0.1".into(), port: Some(port), password: None, key: None, saved: true };
            // A folder that is not there: no config, known_hosts or keys of this computer.
            let ssh = std::env::temp_dir().join("eyecansee-no-ssh-folder");
            let _ = super::connect(&t, Some(&ssh)).await;
            server.await.unwrap()
        });
        println!("{lists:?}");
        let expected: [&[&str]; 8] = [KEX, KEY, CIPHER, CIPHER, MAC, MAC, COMPRESSION, COMPRESSION];
        for (list, want) in lists.iter().zip(expected) {
            let missing: Vec<_> = want.iter().filter(|w| !list.iter().any(|l| l == *w)).collect();
            assert!(missing.is_empty(), "no longer offered: {missing:?}");
        }
    }
}
