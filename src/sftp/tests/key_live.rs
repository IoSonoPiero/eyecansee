//! Logging in with a key file on a real SSH server, as a saved server does: only that key, never
//! the system's agent nor the keys and `known_hosts` of `~/.ssh`. Each run takes one key:
//! - `EYECANSEE_SFTP`: the address, without a password (`sftp://user@host:port/folder/`);
//! - `EYECANSEE_SSH_KEY` and `EYECANSEE_SSH_PASSPHRASE` (unset or "" = none);
//! - `EYECANSEE_SSH_DIR`: the folder in place of `~/.ssh`, whose `known_hosts` has the server.
//!
//! One test a run, e.g. `cargo test sftp::tests::key_live::sftp_key_live -- --exact --ignored
//! --nocapture`; `sftp_key_refused_live` with a key the server does not know. Any OpenSSH server
//! with the keys in `authorized_keys` will do, such as one in a container on 127.0.0.1.

use crate::source::{self, Deletion, Store};
use crate::sftp::{Server, Target};

/// The server of `EYECANSEE_SFTP` with the key `key` and `passphrase`, the folder where the test
/// makes its own, and the server as the login error names it ("user@host:port").
pub(super) fn server(key: &str, passphrase: &str) -> (std::sync::Arc<Server>, source::Source, String) {
    let url = std::env::var("EYECANSEE_SFTP").expect("EYECANSEE_SFTP not set");
    let ssh = std::env::var("EYECANSEE_SSH_DIR").expect("EYECANSEE_SSH_DIR not set (a folder with the server in known_hosts)");
    let u = url::Url::parse(&url).unwrap();
    assert!(u.password().is_none(), "EYECANSEE_SFTP with a password: the key would not be the only way in");
    let (user, host) = (u.username().to_string(), u.host_str().unwrap().to_string());
    let target = Target { user: user.clone(), host: host.clone(), port: u.port(), password: None, key: Some((key.into(), passphrase.into())), saved: true };
    let named = match u.port() {
        Some(port) if port != 22 => format!("{user}@{host}:{port}"),
        _ => format!("{user}@{host}"),
    };
    (Server::with_ssh_dir(target, ssh.into()), source::open(&url).unwrap(), named)
}

fn key() -> (String, String) {
    let key = std::env::var("EYECANSEE_SSH_KEY").expect("EYECANSEE_SSH_KEY not set");
    (key, std::env::var("EYECANSEE_SSH_PASSPHRASE").unwrap_or_default())
}

/// The key of `EYECANSEE_SSH_KEY` logs in: a file written, read back and deleted, in a new folder
/// deleted at the end. With a wrong passphrase the key does not open; an RSA key is warned about.
#[test]
#[ignore = "needs a real SSH server: EYECANSEE_SFTP, EYECANSEE_SSH_KEY, EYECANSEE_SSH_DIR"]
fn sftp_key_live() {
    let (key, passphrase) = key();
    let rsa = russh::keys::load_secret_key(&key, (!passphrase.is_empty()).then_some(passphrase.as_str())).expect("the key does not open").algorithm().is_rsa();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        if !passphrase.is_empty() {
            let (wrong, ..) = server(&key, &format!("{passphrase}x"));
            let e = wrong.home().await.unwrap_err();
            assert_eq!(e.0, "error-key-failed", "wrong passphrase: {e:?}");
        }
        let (server, s, _) = server(&key, &passphrase);
        let home = server.home().await.unwrap_or_else(|e| panic!("login with {key}: {e:?}"));
        assert_eq!(crate::sftp::rsa_login().is_some(), rsa, "RSA warning");
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let dir = format!("{}eyecansee-key-test-{secs}/", if s.home { &home } else { &s.dir });
        println!("logged in with {key}{}, rsa {rsa}: {dir}", if passphrase.is_empty() { "" } else { " (passphrase)" });
        let op = Store::Sftp(server);
        op.create_dir(&dir).await.unwrap();
        let data: Vec<u8> = (0..1u32 << 20).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
        crate::replace::write_whole(&op, &format!("{dir}a.bin"), data.clone()).await.unwrap();
        assert!(op.read(&format!("{dir}a.bin")).await.unwrap() == data, "read back differs");
        op.delete(&dir, Deletion::Permanent).await.unwrap();
    });
}

/// A key the server does not know (`EYECANSEE_SSH_KEY`, opening with its passphrase): the login
/// is refused, and the error names the server as the user reads it.
#[test]
#[ignore = "needs a real SSH server: EYECANSEE_SFTP, EYECANSEE_SSH_KEY, EYECANSEE_SSH_DIR"]
fn sftp_key_refused_live() {
    let (key, passphrase) = key();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, _, named) = server(&key, &passphrase);
        let e = server.home().await.unwrap_err();
        assert_eq!(e, ("error-login-ssh", named));
        println!("refused: {e:?}");
    });
}
