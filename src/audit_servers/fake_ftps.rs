//! A small FTPS server on 127.0.0.1 for the tests of the trust question (audit 2.10 and 2.14):
//! explicit TLS (AUTH TLS) on the control connection and on every data connection (PROT P), with
//! a certificate no authority vouches for (`CERT`, made with openssl for 127.0.0.1 only, valid
//! until 2126, with its key `KEY`: for these tests and nothing else). Plain threads and passive
//! mode, as the fakes of `ftp` and `audit_family_1`. It asks for the password: a login with another one is
//! refused (530), as a real server does. What it holds: "/" with the folder `album/`, which holds
//! `a.png`.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

/// The certificate (DER) and its key (PKCS#8), as bytes: `cargo test` reads every file of `src`
/// as text (`i18n::tests::error_ids_exist`).
#[rustfmt::skip]
const CERT: &[u8] = &[
    0x30, 0x82, 0x01, 0x90, 0x30, 0x82, 0x01, 0x37, 0xa0, 0x03, 0x02, 0x01, 0x02, 0x02, 0x14, 0x07,
    0xe2, 0x14, 0x4f, 0x04, 0x3f, 0x4d, 0x31, 0x08, 0x59, 0x1e, 0xe7, 0x3d, 0x2f, 0x73, 0xbc, 0xef,
    0x8e, 0x8f, 0x3b, 0x30, 0x0a, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02, 0x30,
    0x25, 0x31, 0x23, 0x30, 0x21, 0x06, 0x03, 0x55, 0x04, 0x03, 0x0c, 0x1a, 0x45, 0x79, 0x65, 0x43,
    0x61, 0x6e, 0x53, 0x65, 0x65, 0x20, 0x74, 0x65, 0x73, 0x74, 0x20, 0x46, 0x54, 0x50, 0x53, 0x20,
    0x73, 0x65, 0x72, 0x76, 0x65, 0x72, 0x30, 0x20, 0x17, 0x0d, 0x32, 0x36, 0x31, 0x31, 0x32, 0x34,
    0x31, 0x38, 0x30, 0x32, 0x31, 0x32, 0x5a, 0x18, 0x0f, 0x32, 0x31, 0x32, 0x36, 0x31, 0x30, 0x33,
    0x31, 0x31, 0x38, 0x30, 0x32, 0x31, 0x32, 0x5a, 0x30, 0x25, 0x31, 0x23, 0x30, 0x21, 0x06, 0x03,
    0x55, 0x04, 0x03, 0x0c, 0x1a, 0x45, 0x79, 0x65, 0x43, 0x61, 0x6e, 0x53, 0x65, 0x65, 0x20, 0x74,
    0x65, 0x73, 0x74, 0x20, 0x46, 0x54, 0x50, 0x53, 0x20, 0x73, 0x65, 0x72, 0x76, 0x65, 0x72, 0x30,
    0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86,
    0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00, 0x04, 0x96, 0x4b, 0x82, 0x3b, 0x4a, 0xf6,
    0x9f, 0x89, 0x01, 0xf8, 0xac, 0x80, 0xb9, 0x35, 0x14, 0x38, 0x9a, 0x9c, 0xdf, 0x7c, 0x5c, 0xb8,
    0xd9, 0x0d, 0xa9, 0x51, 0xcf, 0xb6, 0xe8, 0x38, 0xd6, 0x3e, 0x6e, 0xfb, 0xf5, 0xc2, 0xca, 0x25,
    0xeb, 0x34, 0xf0, 0xb3, 0xb4, 0xf6, 0xd5, 0xc0, 0xe5, 0x38, 0x12, 0xb2, 0xfa, 0x1e, 0xad, 0x1c,
    0x0e, 0x78, 0x03, 0x34, 0x15, 0x90, 0x66, 0x37, 0xe7, 0xaa, 0xa3, 0x43, 0x30, 0x41, 0x30, 0x1d,
    0x06, 0x03, 0x55, 0x1d, 0x0e, 0x04, 0x16, 0x04, 0x14, 0x8b, 0x9a, 0x5d, 0x91, 0x7a, 0xd9, 0x13,
    0xae, 0xef, 0x93, 0x44, 0x61, 0x55, 0x6b, 0xb4, 0x30, 0x2c, 0x52, 0x17, 0x5a, 0x30, 0x0f, 0x06,
    0x03, 0x55, 0x1d, 0x13, 0x01, 0x01, 0xff, 0x04, 0x05, 0x30, 0x03, 0x01, 0x01, 0xff, 0x30, 0x0f,
    0x06, 0x03, 0x55, 0x1d, 0x11, 0x04, 0x08, 0x30, 0x06, 0x87, 0x04, 0x7f, 0x00, 0x00, 0x01, 0x30,
    0x0a, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02, 0x03, 0x47, 0x00, 0x30, 0x44,
    0x02, 0x20, 0x11, 0x4b, 0x5f, 0xf6, 0xa8, 0xeb, 0x4b, 0x4d, 0x7b, 0xa5, 0xa5, 0x97, 0x03, 0x62,
    0xc7, 0x1d, 0x24, 0x44, 0x33, 0xe4, 0xdf, 0x3f, 0x22, 0xac, 0x7c, 0x54, 0x58, 0x88, 0xf4, 0x33,
    0xd9, 0xbf, 0x02, 0x20, 0x4b, 0x17, 0x08, 0xb5, 0x19, 0xd5, 0x3c, 0x52, 0x7b, 0x21, 0xbd, 0xd6,
    0x9c, 0xef, 0x75, 0xa3, 0x93, 0xac, 0x60, 0x17, 0x47, 0x33, 0x2a, 0xb4, 0x19, 0x61, 0xb2, 0xa7,
    0xcd, 0xcb, 0xec, 0x46
];
#[rustfmt::skip]
const KEY: &[u8] = &[
    0x30, 0x81, 0x87, 0x02, 0x01, 0x00, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02,
    0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x04, 0x6d, 0x30, 0x6b, 0x02,
    0x01, 0x01, 0x04, 0x20, 0x29, 0x4a, 0x39, 0x1a, 0xf2, 0xa0, 0x1f, 0xca, 0x99, 0x25, 0x8a, 0x57,
    0x65, 0x4d, 0xa3, 0xa2, 0xdd, 0x25, 0xf2, 0x95, 0xa7, 0x2d, 0x61, 0xe8, 0x5b, 0x6a, 0x83, 0xca,
    0xc1, 0xbe, 0x9e, 0x46, 0xa1, 0x44, 0x03, 0x42, 0x00, 0x04, 0x96, 0x4b, 0x82, 0x3b, 0x4a, 0xf6,
    0x9f, 0x89, 0x01, 0xf8, 0xac, 0x80, 0xb9, 0x35, 0x14, 0x38, 0x9a, 0x9c, 0xdf, 0x7c, 0x5c, 0xb8,
    0xd9, 0x0d, 0xa9, 0x51, 0xcf, 0xb6, 0xe8, 0x38, 0xd6, 0x3e, 0x6e, 0xfb, 0xf5, 0xc2, 0xca, 0x25,
    0xeb, 0x34, 0xf0, 0xb3, 0xb4, 0xf6, 0xd5, 0xc0, 0xe5, 0x38, 0x12, 0xb2, 0xfa, 0x1e, 0xad, 0x1c,
    0x0e, 0x78, 0x03, 0x34, 0x15, 0x90, 0x66, 0x37, 0xe7, 0xaa
];

/// What the server holds and saw.
pub struct Server {
    pub port: u16,
    pub password: String,
    /// A PNG in `/album/a.png`.
    pub png: Vec<u8>,
    /// Every command, the password as "PASS ok" or "PASS wrong".
    pub log: Mutex<Vec<String>>,
}

impl Server {
    pub fn logins(&self) -> Vec<String> {
        self.log.lock().unwrap().iter().filter(|l| l.starts_with("PASS")).cloned().collect()
    }
}

trait Stream: Read + Write + Send {}
impl<T: Read + Write + Send> Stream for T {}

fn tls_config() -> Arc<rustls::ServerConfig> {
    // ring, as the client (`ftp::tls::connector`).
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(KEY.to_vec()));
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![CertificateDer::from(CERT.to_vec())], key)
        .unwrap();
    // No session resumed: every connection shows its certificate and has it checked, as with a
    // server whose certificate changed (its sessions went with the old one).
    let mut config = config;
    config.session_storage = Arc::new(rustls::server::NoServerSessionStorage {});
    config.send_tls13_tickets = 0;
    Arc::new(config)
}

/// The TLS of the server side on `tcp`, the handshake done.
fn secured(tcp: TcpStream, config: &Arc<rustls::ServerConfig>) -> std::io::Result<rustls::StreamOwned<rustls::ServerConnection, TcpStream>> {
    let conn = rustls::ServerConnection::new(config.clone()).map_err(std::io::Error::other)?;
    let mut tls = rustls::StreamOwned::new(conn, tcp);
    while tls.conn.is_handshaking() {
        tls.conn.complete_io(&mut tls.sock)?;
    }
    Ok(tls)
}

/// One line of the client, without its "\r\n"; `None` at the end of the connection.
fn line(s: &mut dyn Stream) -> Option<String> {
    let mut bytes = Vec::new();
    let mut b = [0u8];
    loop {
        match s.read(&mut b) {
            Ok(1) if b[0] == b'\n' => return Some(String::from_utf8_lossy(&bytes).trim_end_matches('\r').to_string()),
            Ok(1) => bytes.push(b[0]),
            _ => return None,
        }
    }
}

/// `body` on the data connection of `listener`, in TLS, between "150" and "226".
fn send(s: &mut dyn Stream, listener: TcpListener, body: &[u8], config: &Arc<rustls::ServerConfig>) -> std::io::Result<()> {
    s.write_all(b"150 here it comes\r\n")?;
    let (tcp, _) = listener.accept()?;
    let mut data = secured(tcp, config)?;
    data.write_all(body)?;
    data.conn.send_close_notify();
    data.flush()?;
    drop(data);
    s.write_all(b"226 sent\r\n")
}

fn session(control: TcpStream, server: &Server, config: &Arc<rustls::ServerConfig>) -> std::io::Result<()> {
    let mut s: Box<dyn Stream> = Box::new(control.try_clone()?);
    s.write_all(b"220 test FTPS server\r\n")?;
    let mut data: Option<TcpListener> = None;
    while let Some(line) = line(s.as_mut()) {
        let (command, arg) = line.split_once(' ').unwrap_or((&line, ""));
        let command = command.to_ascii_uppercase();
        let logged = match command.as_str() {
            "PASS" if arg == server.password => "PASS ok".to_string(),
            "PASS" => "PASS wrong".to_string(),
            _ => line.clone(),
        };
        server.log.lock().unwrap().push(logged);
        let answer = match command.as_str() {
            "AUTH" => {
                s.write_all(b"234 TLS, please\r\n")?;
                // A client that refused the certificate leaves here.
                s = Box::new(secured(control.try_clone()?, config)?);
                continue;
            }
            "USER" => "331 password, please".to_string(),
            "PASS" if arg == server.password => "230 logged in".to_string(),
            "PASS" => "530 Login incorrect.".to_string(),
            "PBSZ" | "PROT" | "TYPE" | "NOOP" => "200 fine".to_string(),
            "PWD" => "257 \"/\" is the current folder".to_string(),
            "QUIT" => return s.write_all(b"221 bye\r\n"),
            "PASV" => {
                let listener = TcpListener::bind("127.0.0.1:0")?;
                let port = listener.local_addr()?.port();
                data = Some(listener);
                format!("227 Entering Passive Mode (127,0,0,1,{},{})", port >> 8, port & 255)
            }
            "CWD" => if matches!(arg.trim_end_matches('/'), "" | "/" | "/album") { "250 fine" } else { "550 no such folder" }.to_string(),
            "SIZE" if arg == "/album/a.png" => format!("213 {}", server.png.len()),
            "LIST" | "RETR" => {
                let body = match (command.as_str(), arg.trim_end_matches('/')) {
                    ("LIST", "" | "/") => Some(b"drwxr-xr-x    2 me       users        4096 Oct 30 09:10 album\r\n".to_vec()),
                    ("LIST", "/album") => Some(format!("-rw-r--r--    1 me       users {:>12} Oct 30 09:10 a.png\r\n", server.png.len()).into_bytes()),
                    ("RETR", "/album/a.png") => Some(server.png.clone()),
                    _ => None,
                };
                match (body, data.take()) {
                    (Some(body), Some(listener)) => {
                        send(s.as_mut(), listener, &body, config)?;
                        continue;
                    }
                    _ => "550 no such file or folder".to_string(),
                }
            }
            _ => "500 unknown command".to_string(),
        };
        s.write_all(format!("{answer}\r\n").as_bytes())?;
    }
    Ok(())
}

/// Starts the server on a free port of 127.0.0.1, with `password` for every user.
pub fn start(password: &str) -> Arc<Server> {
    let control = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut png = Vec::new();
    image::DynamicImage::new_rgb8(8, 6).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let server = Arc::new(Server { port: control.local_addr().unwrap().port(), password: password.to_string(), png, log: Mutex::new(Vec::new()) });
    let (shared, config) = (server.clone(), tls_config());
    std::thread::spawn(move || {
        for connection in control.incoming().flatten() {
            let (server, config) = (shared.clone(), config.clone());
            // A client that leaves in the middle (a refused certificate) ends its session, nothing more.
            std::thread::spawn(move || session(connection, &server, &config));
        }
    });
    server
}
