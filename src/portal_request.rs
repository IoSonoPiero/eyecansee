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
/// the portal gave no answer, or the connection has no name to wait on.
#[cfg(target_os = "linux")]
pub async fn ask<B>(conn: &zbus::Connection, interface: &str, method: &str, token: &str, body: &B) -> zbus::Result<Option<(u32, std::collections::HashMap<String, zbus::zvariant::OwnedValue>)>>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    use futures_util::StreamExt;

    // The portal answers on a request object named after us and the token: listened to before
    // asking, or the answer could come first.
    let Some(sender) = conn.unique_name() else { return Ok(None) };
    let sender = sender.trim_start_matches(':').replace('.', "_");
    let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let request = zbus::Proxy::new(conn, "org.freedesktop.portal.Desktop", path, "org.freedesktop.portal.Request").await?;
    let mut answers = request.receive_signal("Response").await?;
    let portal = zbus::Proxy::new(conn, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", interface).await?;
    let _: zbus::zvariant::OwnedObjectPath = portal.call(method, body).await?;
    let Some(answer) = answers.next().await else { return Ok(None) };
    Ok(Some(answer.body().deserialize()?))
}

/// A D-Bus error that says the desktop has no such portal, interface or method.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn missing(text: &str) -> bool {
    ["ServiceUnknown", "UnknownMethod", "UnknownInterface", "UnknownObject"].iter().any(|n| text.contains(&format!("org.freedesktop.DBus.Error.{n}")))
}

#[cfg(test)]
mod tests {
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
}
