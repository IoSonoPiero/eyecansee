//! The size and the date of a file asked of the server for a save (`Store::stamp`), and a save by
//! them: the folder is not listed for it.

use super::names_told::{VSFTPD, server};
use crate::replace::seen::Seen;
use crate::source::{Deletion, Store};

/// R16.1: on a server without SIZE a `b.xmp` goes with its photo, as elsewhere; one larger than any sidecar
/// is not one there either.
#[test]
fn a_sidecar_follows_its_photo_without_size() {
    let (s, seen) = server(VSFTPD);
    let (rt, op) = (tokio::runtime::Runtime::new().unwrap(), Store::Ftp(s));
    let names = ["b.jpg", "b.xmp"].map(String::from).into();
    let following =|xmp: Vec<u8>| {
        seen.stored.lock().unwrap().insert("/nosize/b.xmp".into(), xmp);
        rt.block_on(crate::sidecar_follow::following(&op, "nosize/b.jpg", &names))
    };
    // Made up.
    assert_eq!(following(b"<x/>".to_vec()), ["nosize/b.xmp"]);
    assert!(following(vec![b' '; crate::sidecar::MAX as usize + 2]).is_empty());
}

/// SIDFTP: so there the stars and the development of a photo's `.xmp` are read, and what is kept of the
/// photo is read again when the `.xmp` changes; one larger than any sidecar is none.
#[test]
fn a_sidecar_is_read_without_size() {
    let (s, seen) = server(VSFTPD);
    let (rt, op) = (tokio::runtime::Runtime::new().unwrap(), Store::Ftp(s));
    // Made up.
    let send = |name: &str, xmp: Vec<u8>| seen.stored.lock().unwrap().insert(format!("/nosize-xmp/{name}"), xmp);
    let xmp = |stars: &str| format!(r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><made-up stars="{stars}"/></x:xmpmeta>"#).into_bytes();
    send("s.jpg.xmp", xmp("3"));
    let found = rt.block_on(crate::sidecar::read(&op, "nosize-xmp/s.jpg")).map(|s| (s.name, s.xmp));
    assert_eq!(found, Some(("s.jpg.xmp".to_string(), xmp("3"))));
    let key = |photo: &str| rt.block_on(crate::sidecar::key(&op, photo));
    let before = key("nosize-xmp/s.jpg");
    assert!(before.starts_with(&format!("xmp s.jpg.xmp {} ", xmp("3").len())), "{before}");
    send("s.jpg.xmp", xmp("three"));
    assert_ne!(key("nosize-xmp/s.jpg"), before);

    let mut big = xmp("3");
    big.resize(crate::sidecar::MAX as usize + 2, b' ');
    send("big.jpg.xmp", big);
    assert!(rt.block_on(crate::sidecar::read(&op, "nosize-xmp/big.jpg")).is_none());
    assert_eq!(key("nosize-xmp/big.jpg"), "");
}

/// SRTFTP: so there the position in the `.SRT` beside a drone's video is read, from its start alone, and what
/// is kept of the video is read again when a `.SRT` comes; a video without one has none.
#[test]
fn a_drone_s_srt_is_read_without_size() {
    use crate::video_read::{drone_start, meta_key};
    let (s, seen) = server(VSFTPD);
    let (rt, op) = (tokio::runtime::Runtime::new().unwrap(), Store::Ftp(s));
    let send = |name: &str, srt: Vec<u8>| seen.stored.lock().unwrap().insert(format!("/nosize/{name}"), srt);
    let start = |video: &str| rt.block_on(drone_start(&op, video));
    let key = |video: &str| rt.block_on(meta_key(&op, &crate::source::File { path: video.into(), size: 5, modified: "m".into() })).modified;
    let alone = key("nosize/v.mp4");
    assert_eq!(start("nosize/v.mp4"), None);
    // Made up.
    let place = b"[latitude: 12.3] [longitude: 67.8]";
    send("v.SRT", place.to_vec());
    assert_eq!(start("nosize/v.mp4"), Some((12.3, 67.8)));
    assert_ne!(key("nosize/v.mp4"), alone);
    // The extension in small letters, and longer than what is read of it.
    let head = crate::gps_track::SRT_HEAD as usize;
    send("w.srt", [&place[..], &vec![b' '; head]].concat());
    assert_eq!(start("nosize/w.mp4"), Some((12.3, 67.8)));
    send("far.SRT", [&vec![b' '; head][..], place].concat());
    assert_eq!(start("nosize/far.mp4"), None, "read past its start");
}

/// VIDFTP: so there a video's details and a frame of it are read too, with the size that its folder's listing gives.
/// Not of a link, which the listing gives the length of its path. Without a real video, which the details need: the
/// error is not the server's.
#[test]
fn a_video_is_read_without_size() {
    let (s, _seen) = server(VSFTPD);
    let (rt, op) = (tokio::runtime::Runtime::new().unwrap(), Store::Ftp(s));
    let frame = |path: &str| {
        let (send, image) = std::sync::mpsc::channel();
        send.send(image::RgbaImage::new(2, 2)).unwrap();
        rt.block_on(crate::video_frame::original(&op, path, 0.0, image)).map(|(_, _, size)| size)
    };
    assert_eq!(frame("nosize/b.jpg"), Ok(b"not a jpeg".len() as u64));
    let refused = |said: &str| said.contains("SIZE not implemented");
    let meta = rt.block_on(crate::video_read::video_meta(&op, "nosize/b.jpg"));
    assert!(!meta.as_ref().is_err_and(|e| refused(e)), "{meta:?}");
    assert!(frame("nosize/lk/l.jpg").is_err_and(|e| refused(&e)));
}

#[test]
fn a_file_asked_without_its_folder() {
    let (s, seen) = server(VSFTPD);
    let (rt, op) = (tokio::runtime::Runtime::new().unwrap(), Store::Ftp(s));
    let size = |path: &str| rt.block_on(op.stamp(path)).map(|s| s.size);
    assert_eq!(size("hname-save/a.jpg"), Ok(Some(b"not a jpeg".len() as u64)));
    assert_eq!(size("nosize/b.jpg"), Ok(None), "a server without SIZE");
    assert!(size("hname-save/none.jpg").is_err());
    assert!(seen.listed.lock().unwrap().is_empty(), "a folder listed: {:?}", seen.listed.lock().unwrap());
    // It gives no date: its bytes tell.
    let save = |sha| {
        let seen = Seen { sha: Some(sha), ..rt.block_on(Seen::of(&op, "hname-from/.x.jpg")) };
        rt.block_on(crate::replace::replace_seen(&op, "hname-from/.x.jpg", b"saved".to_vec(), Deletion::Permanent, false, Some(&seen))).map_err(|e| e.0)
    };
    assert_eq!(save([0; 32]), Err("save-changed-meanwhile"));
    let before = rt.block_on(op.read("hname-from/.x.jpg")).unwrap();
    assert_ne!(before, b"saved");
    assert_eq!(save(crate::tiff_file::mark::sha256(&before)), Ok(()));
    assert_eq!(rt.block_on(op.read("hname-from/.x.jpg")).unwrap(), b"saved");
}
