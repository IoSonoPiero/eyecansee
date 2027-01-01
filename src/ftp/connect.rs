//! A new connection to an FTP or FTPS server. Split from `ftp.rs` on 2026-12-30.

use std::sync::atomic::Ordering;
use std::time::Duration;

use suppaftp::tokio::AsyncRustlsConnector;
use suppaftp::types::FileType;
use suppaftp::{FtpError, Mode, Status};

use super::{Server, Stream, error, silent, tls, tree, waited};
use crate::source::{Error, SILENT, bare_host};

impl Server {
    /// A new connection, logged in, binary transfers, passive mode to the server's own address.
    pub(super) async fn connect(&self) -> Result<Stream, Error> {
        let t = &self.target;
        #[cfg(test)]
        crate::test_live::host(&t.host)?;
        let label = self.label();
        let started = std::time::Instant::now();
        let connecting = Stream::connect(format!("{}:{}", t.host, t.port));
        let mut s = match tokio::time::timeout(Duration::from_secs(20), connecting).await {
            Err(_) => return Err((SILENT, label)),
            Ok(Err(e)) => return Err(("error-detail", format!("{label}: {e}"))),
            Ok(Ok(s)) => s,
        };
        self.lists_links.store(tree::lists_links(s.get_welcome_msg().unwrap_or_default()), Ordering::Relaxed);
        // EPSV in IPv6, where PASV cannot work (a Storage Box answers it with 421); PASV in IPv4,
        // where old servers may lack EPSV.
        if s.get_ref().await.peer_addr().inspect(|a| crate::save_dialogs::saving::reached(&t.host, a.ip())).is_ok_and(|a| a.is_ipv6()) {
            s.set_mode(Mode::ExtendedPassive);
        } else {
            s.set_mode(Mode::Passive);
            s.set_passive_nat_workaround(true);
        }
        if let Some(tls) = &self.tls {
            let key = format!("{}:{}", t.host, t.port);
            s = waited(s.into_secure(AsyncRustlsConnector::from(tls.clone()), bare_host(&t.host))).await.map_err(|e| match tls::waiting(&key) {
                true => ("error-cert-unknown", label.clone()),
                false if silent(&e) => (SILENT, label.clone()),
                false => ("error-detail", format!("{label}: {e}")),
            })?;
        }
        let (user, password) = if t.user.is_empty() { ("anonymous", "anonymous@") } else { (t.user.as_str(), t.password.as_str()) };
        waited(s.login(user, password)).await.map_err(|e| match e {
            FtpError::UnexpectedResponse(r) if r.status == Status::NotLoggedIn => ("error-login", format!("{user}@{label}")),
            e if silent(&e) => (SILENT, label.clone()),
            // A server may repeat the password in its answer (audit 30/12 T30b.2).
            e if t.password.is_empty() => ("error-detail", format!("{label}: {e}")),
            e => ("error-detail", format!("{label}: {}", e.to_string().replace(&t.password, "***"))),
        })?;
        waited(s.transfer_type(FileType::Binary)).await.map_err(|e| error(e, &label, &label))?;
        // Asked now: on a connection used before the answer is the folder it was left in.
        if self.home.get().is_none() {
            match waited(s.pwd()).await {
                Ok(home) => _ = self.home.set(home),
                Err(e) if silent(&e) => return Err((SILENT, label)),
                Err(_) => {}
            }
        }
        // The time on a line of its own: the first connection comes before the names may be written (`address_log`).
        log!("ftp {label}: connected as {user}");
        log!(told: "ftp: connected in {:.2} s", started.elapsed().as_secs_f64());
        Ok(s)
    }
}
