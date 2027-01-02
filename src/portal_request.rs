//! A call to the desktop's portal (xdg-desktop-portal) that answers later, on a request object of
//! its own (`org.freedesktop.portal.Request`): the eyedropper's colour (`PickColor`), the print
//! window and the print itself (`PreparePrint`, `Print`). Linux only: elsewhere just `missing`,
//! for the eyedropper's message.

use std::sync::atomic::{AtomicU64, Ordering};

/// One token a request: two requests with one token would share their answers.
static NEXT: AtomicU64 = AtomicU64::new(0);

/// A token of ours for `handle_token`, to put in the call's options.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn token() -> String {
    format!("eyecansee{}_{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

/// `method` of the portal's `interface` with `body`, whose options hold `handle_token` = `token`;
/// then its answer: the response code (0 done, 1 cancelled, 2 failed) and the results. `None` when
/// the portal ended without an answer, or the connection has no name to wait on.
#[cfg(target_os = "linux")]
pub async fn ask<B>(conn: &zbus::Connection, interface: &str, method: &str, token: &str, body: &B) -> zbus::Result<Option<(u32, std::collections::HashMap<String, zbus::OwnedVariant>)>>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    use futures_util::StreamExt;
    use futures_util::future::{Either, select};

    // The portal answers on a request object named after us and the token: listened to before
    // asking, or the answer could come first.
    let Some(sender) = conn.unique_name() else { return Ok(None) };
    let sender = sender.trim_start_matches(':').replace('.', "_");
    let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let request = zbus::Proxy::new(conn, "org.freedesktop.portal.Desktop", path, "org.freedesktop.portal.Request").await?;
    let mut answers = request.receive_signal("Response").await?;
    let portal = zbus::Proxy::new(conn, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", interface).await?;
    // A portal that ends (a crash, an update of the desktop) answers no more, nor does the one
    // that starts in its place.
    let gone = portal.receive_owner_changed().await?.filter(|owner| std::future::ready(owner.is_none()));
    let _: zbus::OwnedObjectPath = portal.call(method, body).await?;
    let (answer, gone) = (std::pin::pin!(answers.next()), std::pin::pin!(gone.into_future()));
    let Either::Left((Some(answer), _)) = select(answer, gone).await else {
        log!("portal: {method} without an answer");
        return Ok(None);
    };
    Ok(Some(answer.body().deserialize()?))
}

/// A D-Bus error that says the desktop has no such portal, interface or method.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn missing(text: &str) -> bool {
    ["ServiceUnknown", "UnknownMethod", "UnknownInterface", "UnknownObject"].iter().any(|n| text.contains(&format!("org.freedesktop.DBus.Error.{n}")))
}

#[cfg(test)]
pub(crate) mod tests {
    /// A bus of the test's own, which starts no service; one a process. It ends when dropped.
    #[cfg(target_os = "linux")]
    pub(crate) struct Bus {
        pub(crate) address: String,
        daemon: std::process::Child,
        dir: std::path::PathBuf,
    }

    #[cfg(target_os = "linux")]
    impl Bus {
        /// `None`: no `dbus-daemon` here, and the test is skipped.
        pub(crate) fn start() -> Option<Bus> {
            use std::io::BufRead;
            use std::process::{Command, Stdio};

            let dir = std::env::temp_dir().join(format!("eyecansee-bus-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let config = dir.join("bus.conf");
            let policy = "<policy context=\"default\"><allow send_destination=\"*\"/><allow receive_sender=\"*\"/><allow own=\"*\"/></policy>";
            std::fs::write(&config, format!("<busconfig><listen>unix:abstract=eyecansee-made-up-bus-{}</listen><auth>EXTERNAL</auth>{policy}</busconfig>", std::process::id())).unwrap();
            let daemon = Command::new("dbus-daemon").arg("--nofork").arg("--print-address=1").arg("--config-file").arg(&config).stdin(Stdio::null()).stdout(Stdio::piped()).spawn();
            let mut daemon = match daemon {
                Ok(daemon) => daemon,
                Err(e) => {
                    crate::test_skip::skip(&format!("no dbus-daemon: {e}"));
                    return None;
                }
            };
            let mut address = String::new();
            std::io::BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
            Some(Bus { address: address.trim().to_string(), daemon, dir })
        }
    }

    #[cfg(target_os = "linux")]
    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn tokens_differ() {
        assert_ne!(super::token(), super::token());
    }

    #[test]
    fn a_missing_portal() {
        assert!(super::missing("org.freedesktop.DBus.Error.UnknownMethod: No such method \u{2018}PreparePrint\u{2019}"));
        assert!(super::missing("org.freedesktop.DBus.Error.ServiceUnknown: The name is not activatable"));
        assert!(!super::missing("org.freedesktop.DBus.Error.NoReply: timeout"));
    }

    /// N14.d3 (audit 30/12): the portal that ends before it answers (a crash, made up here on a bus
    /// of the test's own, which starts no service) is no answer, not a wait without end: a print
    /// stayed "under way" and the eyedropper held until EyeCanSee was closed. One that answers is
    /// heard.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_portal_that_ends_is_no_answer() {
        let Some(bus) = Bus::start() else { return };
        let rt = tokio::runtime::Runtime::new().unwrap();
        let within = crate::test_wait::limit(crate::test_wait::SECS);
        let ended = rt.block_on(async { tokio::time::timeout(within, asked_of_a_made_up_portal(&bus.address, false)).await });
        let answered = rt.block_on(async { tokio::time::timeout(within, asked_of_a_made_up_portal(&bus.address, true)).await });
        assert_eq!(answered.expect("the answer not heard"), Some(1), "the answer of a portal that stays");
        assert_eq!(ended.expect("still waiting for a portal that is gone"), None);
    }

    /// `PickColor` asked of a portal made up on the bus at `address`, which takes the request and
    /// then answers 1 (cancelled), or goes: the code of the answer.
    #[cfg(target_os = "linux")]
    async fn asked_of_a_made_up_portal(address: &str, answers: bool) -> Option<u32> {
        use std::collections::HashMap;

        use futures_util::StreamExt;
        use zbus::Variant;
        use zbus::connection::Builder;

        const PATH: &str = "/org/freedesktop/portal/desktop/request";
        let portal = Builder::address(address).name("org.freedesktop.portal.Desktop").build().await.unwrap();
        let conn = Builder::address(address).build().await.unwrap();
        let token = super::token();
        let mut calls = zbus::MessageStream::from(portal.clone());
        let desktop = async {
            let call = loop {
                let m = calls.next().await.expect("the bus closed").unwrap();
                if m.header().member().is_some_and(|n| n.as_str() == "PickColor") {
                    break m;
                }
            };
            portal.reply(&call.header(), &zbus::ObjectPath::try_from(format!("{PATH}/made_up")).unwrap()).await.unwrap();
            if answers {
                let sender = call.header().sender().unwrap().trim_start_matches(':').replace('.', "_");
                let nothing: HashMap<String, Variant> = HashMap::new();
                portal.emit_signal(None::<&str>, format!("{PATH}/{sender}/{token}"), "org.freedesktop.portal.Request", "Response", &(1_u32, nothing)).await.unwrap();
            } else {
                portal.clone().close().await.unwrap();
            }
        };
        let options: HashMap<&str, Variant> = HashMap::from([("handle_token", Variant::from(token.as_str()))]);
        let body = ("", options);
        let (answer, ()) = futures_util::future::join(super::ask(&conn, "org.freedesktop.portal.Screenshot", "PickColor", &token, &body), desktop).await;
        answer.unwrap().map(|(code, _)| code)
    }
}
