//! The update killed halfway: its download, and the helper that puts the new AppImage in place of the
//! old one (`crate::killed`). The installer and the zip of Windows are the work of other programs.

use super::*;
use crate::killed::{BIG, Op, made_up, put};

/// The AppImage there; the new one waits beside it as "<name>.new", downloaded as "<name>.part".
fn installed(dir: &Path) {
    put(dir, &[("E.AppImage", 1, 700_000)]);
}

fn sha() -> String {
    sha256_of(&mut &made_up(2, BIG)[..]).unwrap()
}

#[test]
fn download() {
    let work = |dir: &Path| {
        let url = tests::serve_once(made_up(2, BIG), usize::MAX, Duration::ZERO);
        fetch_here(&agent_with(crate::test_wait::limit(60)), &url, &dir.join("E.AppImage.new"), &sha(), MAX_UPDATE, |_| Ok(()), None, || {}).unwrap();
    };
    // Begun again from nothing by the next check, over what is there.
    let mut op = Op::new("update::killed::download", installed, work);
    op.part = |name| name == "E.AppImage.part";
    op.killed_at_each_moment();
}

/// Killed at each change the helper makes: the AppImage is the old one or the new one, whole.
#[cfg(target_os = "linux")]
#[test]
fn appimage_put_in_place() {
    use std::os::unix::fs::PermissionsExt;
    let before = |dir: &Path| {
        installed(dir);
        put(dir, &[("E.AppImage.new", 2, BIG)]);
        std::fs::set_permissions(dir.join("E.AppImage.new"), std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    let work = |dir: &Path| {
        let mut gone = std::process::Command::new("true").spawn().unwrap();
        gone.wait().unwrap();
        // Made-up bytes, no program: `sh` says so at the end, once they are in place.
        let _ = appimage_helper(gone.id(), &dir.join("E.AppImage.new"), &dir.join("E.AppImage"), &sha()).status().unwrap();
    };
    Op::new("update::killed::appimage_put_in_place", before, work).killed_at_each_moment();
}
