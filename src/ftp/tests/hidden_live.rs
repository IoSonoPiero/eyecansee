//! Names that start with a dot on a real server that leaves them out of its lists (vsftpd as
//! installed: `force_dot_files` off), found with `spaces_vsftpd_live` on 24/12: a rename to a name
//! that a hidden file has replaced that file without a word. Here every way the app has to write
//! under a name, each in a folder of its own where a hidden item has that name already: the
//! hidden item must be as it was at the end, whatever the answer. The same on an SFTP server, whose
//! lists hold those names, to compare. Up to 0.79.0 the FTP one fell on vsftpd 3.0.3 by four ways (a
//! rename, a restore from the trash, a cut pasted within the server, a save over a file whose
//! earlier original was left aside): #459.
//!
//! In a new folder of the server, made and removed by the test (on vsftpd what is hidden stays:
//! the folder is not seen empty). Made-up data.
//! `EYECANSEE_FTP=ftp://user:password@host:port/ cargo test hidden_names_ftp_live -- --ignored --nocapture`
//! `EYECANSEE_SFTP=sftp://user:password@host/ cargo test hidden_names_sftp_live -- --ignored --nocapture`

use crate::source::{Conflict, Deletion, Store, TRASH_DIR};
use crate::transfer::{Clip, Progress};

const HIDDEN: &[u8] = b"hidden, there before, made up\n";
const NEW: &[u8] = b"new, made up\n";

struct Live {
    op: Store,
    base: String,
    /// The test's folder on the server.
    top: String,
    /// The test's folder on this computer, and the store of it.
    here: std::path::PathBuf,
    local: Store,
    lost: Vec<String>,
}

impl Live {
    /// `data` as `path` of the test's folder on the server, its folders made.
    async fn put(&self, path: &str, data: &[u8]) {
        let mut at = self.top.clone();
        let (dirs, _) = path.rsplit_once('/').unwrap_or(("", path));
        for part in dirs.split('/').filter(|p| !p.is_empty()) {
            at = format!("{at}{part}/");
            self.op.create_dir(&at).await.unwrap();
        }
        crate::replace::write_whole(&self.op, &format!("{}{path}", self.top), data.to_vec()).await.unwrap();
    }

    /// `data` as `path` of the test's folder on this computer.
    fn put_here(&self, path: &str, data: &[u8]) {
        let file = self.here.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, data).unwrap();
    }

    /// What is at `path` of the test's folder on the server now, asked of the file itself.
    async fn now(&self, path: &str) -> String {
        match self.op.read(&format!("{}{path}", self.top)).await {
            Ok(d) if d == HIDDEN => "as it was".into(),
            Ok(d) => format!("REPLACED by {:?}", String::from_utf8_lossy(&d)),
            Err(e) => format!("GONE ({})", e.0),
        }
    }

    /// The line of a way: the answer, and the hidden file `path` now.
    async fn told(&mut self, way: &str, answer: String, path: &str) {
        let now = self.now(path).await;
        println!("WAY {way}: {answer}; {path}: {now}");
        if now != "as it was" {
            self.lost.push(format!("{way}: {path} {now}"));
        }
    }

    /// The line of a way that may move the hidden file `path` of the folder `dir`: the answer, and
    /// where its content is now, there or under another name of `dir` or of its trash.
    async fn kept(&mut self, way: &str, answer: String, dir: &str, path: &str) {
        let mut places = vec![path.to_string()];
        for d in [dir.to_string(), format!("{dir}{TRASH_DIR}/")] {
            let names = self.op.names(&format!("{}{d}", self.top)).await.unwrap_or_default();
            places.extend(names.into_iter().map(|n| format!("{d}{n}")));
        }
        let mut found = None;
        for place in places {
            if found.is_none() && self.op.read(&format!("{}{place}", self.top)).await.is_ok_and(|d| d == HIDDEN) {
                found = Some(place);
            }
        }
        println!("WAY {way}: {answer}; {path}: {}", found.as_ref().map_or("GONE, its content nowhere".into(), |f| format!("kept as {f}")));
        if found.is_none() {
            self.lost.push(format!("{way}: {path} gone"));
        }
    }

    /// Copy, or with `cut` Cut, of `paths` of `from` and Paste into the folder `to` of the test's
    /// folder on the server, as the app: the question first, and the paste only when there is
    /// nothing to ask (the app waits for the answer, and a Replace is the user's).
    async fn paste(&self, from: &Store, base: &str, paths: &[String], to: &str, cut: bool) -> String {
        let clip = Clip { op: from.clone(), base: base.into(), paths: paths.to_vec(), cut, text: String::new() };
        let to = format!("{}{to}", self.top);
        match crate::transfer::conflicts(&clip, &self.op, &self.base, &to).await {
            Ok(asked) if asked.is_empty() => {}
            asked => return format!("the app asks, or stops: {asked:?}"),
        }
        let p = Progress::default();
        let (_, r) = crate::transfer::run(&clip, &self.op, &self.base, &to, &Default::default(), &p).await;
        format!("nothing asked, then {r:?}, failed {:?}, left {:?}, kept {}", p.failed.lock().unwrap(), p.left.lock().unwrap(), p.kept.load(std::sync::atomic::Ordering::Relaxed))
    }

    fn clip_here(&self, path: &str) -> (Store, &'static str, Vec<String>) {
        (self.local.clone(), "test-local://", vec![path.to_string()])
    }

    fn clip_server(&self, path: &str) -> (Store, String, Vec<String>) {
        (self.op.clone(), self.base.clone(), vec![format!("{}{path}", self.top)])
    }
}

/// Rename, of a file and of a folder, and Restore from the folder's trash.
async fn renames(t: &mut Live) {
    t.put("ren/.x.jpg", HIDDEN).await;
    t.put("ren/x.jpg", NEW).await;
    let r = crate::sidecar_follow::rename(&t.op, &format!("{}ren/x.jpg", t.top), ".x.jpg").await;
    t.told("rename of a file", format!("{r:?}"), "ren/.x.jpg").await;

    t.put("rendir/.album/in.jpg", HIDDEN).await;
    t.put("rendir/d/a.jpg", NEW).await;
    let r = crate::sidecar_follow::rename(&t.op, &format!("{}rendir/d/", t.top), ".album").await;
    t.told("rename of a folder", format!("{r:?}"), "rendir/.album/in.jpg").await;

    t.put("restore/.x.jpg", HIDDEN).await;
    t.put(&format!("restore/{TRASH_DIR}/.x.jpg"), NEW).await;
    let r = crate::sidecar_follow::restore(&t.op, &format!("{}restore/{TRASH_DIR}/.x.jpg", t.top), Conflict::Ask, &mut Default::default()).await;
    t.told("restore from the trash", format!("{r:?}"), "restore/.x.jpg").await;
}

/// Paste, of a copy and of a cut, from this computer and from another folder of the server.
async fn pastes(t: &mut Live) {
    for (cut, dir) in [(false, "copy-pc"), (true, "cut-pc")] {
        t.put(&format!("{dir}/.x.jpg"), HIDDEN).await;
        t.put_here(&format!("{dir}/.x.jpg"), NEW);
        let (from, base, paths) = t.clip_here(&format!("{dir}/.x.jpg"));
        let r = t.paste(&from, base, &paths, &format!("{dir}/"), cut).await;
        let left = t.here.join(dir).join(".x.jpg").exists();
        t.told(if cut { "paste of a cut from this computer" } else { "paste of a copy from this computer" }, format!("{r}, the file of this computer there: {left}"), &format!("{dir}/.x.jpg")).await;
    }
    for (cut, dir) in [(false, "copy-srv"), (true, "cut-srv")] {
        t.put(&format!("{dir}/.x.jpg"), HIDDEN).await;
        t.put(&format!("{dir}-from/.x.jpg"), NEW).await;
        let (from, base, paths) = t.clip_server(&format!("{dir}-from/.x.jpg"));
        let r = t.paste(&from, &base, &paths, &format!("{dir}/"), cut).await;
        let left = t.op.there(&format!("{}{dir}-from/.x.jpg", t.top)).await;
        t.told(if cut { "paste of a cut from the server" } else { "paste of a copy from the server" }, format!("{r}, the original there: {left}"), &format!("{dir}/.x.jpg")).await;
    }
    // A folder onto a hidden folder of its name: one of its files has the name of one in it.
    t.put("dir-pc/.album/in.jpg", HIDDEN).await;
    t.put_here("dir-pc/.album/in.jpg", NEW);
    t.put_here("dir-pc/.album/more.jpg", NEW);
    let (from, base, paths) = t.clip_here("dir-pc/.album/");
    let r = t.paste(&from, base, &paths, "dir-pc/", false).await;
    let more = t.op.there(&format!("{}dir-pc/.album/more.jpg", t.top)).await;
    t.told("paste of a folder from this computer", format!("{r}, its other file arrived: {more}"), "dir-pc/.album/in.jpg").await;

    t.put("dir-srv/.album/in.jpg", HIDDEN).await;
    t.put("dir-srv-from/.album/in.jpg", NEW).await;
    let (from, base, paths) = t.clip_server("dir-srv-from/.album/");
    let r = t.paste(&from, &base, &paths, "dir-srv/", true).await;
    let left = t.op.there(&format!("{}dir-srv-from/.album/in.jpg", t.top)).await;
    t.told("paste of a cut folder from the server", format!("{r}, the original there: {left}"), "dir-srv/.album/in.jpg").await;
}

/// New folder, Save as, Save and Convert (the functions they write with).
async fn writes(t: &mut Live) {
    t.put("newdir/.album/in.jpg", HIDDEN).await;
    let r = t.op.create_dir(&format!("{}newdir/.album/", t.top)).await;
    t.told("new folder named as a hidden folder", format!("{r:?}"), "newdir/.album/in.jpg").await;
    t.put("newdir/.x.jpg", HIDDEN).await;
    let r = t.op.create_dir(&format!("{}newdir/.x.jpg/", t.top)).await;
    t.told("new folder named as a hidden file", format!("{r:?}"), "newdir/.x.jpg").await;

    t.put("save/.x.jpg", HIDDEN).await;
    let r = crate::save_stop::write_free(&t.op, &format!("{}save/.x.jpg", t.top), NEW.to_vec(), &Default::default()).await;
    t.told("save as (save_stop::write_free)", format!("{r:?}"), "save/.x.jpg").await;

    // Save over the original, where a save cut short left an earlier original aside, under the
    // hidden name every save of that file uses.
    t.put("save-over/a.jpg", NEW).await;
    let old = crate::source::save_names("save-over/a.jpg").1;
    t.put(&old, HIDDEN).await;
    let r = crate::replace::replace(&t.op, &format!("{}save-over/a.jpg", t.top), b"saved, made up\n".to_vec(), Deletion::TrashFolder).await;
    t.kept("save over the original (replace::replace)", format!("{r:?}"), "save-over/", &old).await;

    t.put("convert/.x.jpg", HIDDEN).await;
    let r = crate::replace::write_beside(&t.op, &format!("{}convert/.x.jpg", t.top), NEW.to_vec()).await;
    t.told("convert (replace::write_beside)", format!("{r:?}"), "convert/.x.jpg").await;
}

/// Every way on `op` (its `base`), in the new folder `top` of it; the hidden items not as they were.
async fn all(op: Store, base: String, top: String, here: std::path::PathBuf) -> Vec<String> {
    op.create_dir(&top).await.unwrap();
    let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(here.to_str().unwrap())).unwrap());
    let mut t = Live { op, base, top: top.clone(), here, local, lost: Vec::new() };
    let cases = async {
        t.put("seen/.x.jpg", HIDDEN).await;
        let listed = t.op.names(&format!("{top}seen/")).await;
        println!("the server lists a name with a dot: {:?}", listed.map(|n| n.contains(".x.jpg")));
        renames(&mut t).await;
        pastes(&mut t).await;
        writes(&mut t).await;
    };
    // Not `test_live::in_a_folder`: a server that hides the names with a dot may keep the folder.
    let ran = futures_util::FutureExt::catch_unwind(std::panic::AssertUnwindSafe(cases)).await;
    let r = crate::sidecar_follow::delete(&t.op, &top, Deletion::Permanent, &mut Default::default()).await;
    println!("the test's folder removed: {r:?}; still there: {}", t.op.there(&top).await);
    ran.unwrap_or_else(|e| std::panic::resume_unwind(e));
    t.lost
}

fn live(var: &str) {
    let url = crate::test_live::address(var);
    let here = super::spaces::Folder(std::env::temp_dir().join(format!("eyecansee-hidden-live-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&here.0);
    std::fs::create_dir_all(&here.0).unwrap();
    // On a thread with room, as `spaces_vsftpd_live`: a debug build takes more than a test's 2 MiB.
    let run = move || {
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let s = crate::source::open(&url).unwrap();
            let home = match &s.op {
                Store::Sftp(server) => server.home().await.unwrap(),
                Store::Ftp(server) => server.home().await.unwrap(),
                _ => panic!("not a server"),
            };
            let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
            let top = format!("{}eyecansee-hidden-{secs}/", if s.home { &home } else { &s.dir });
            all(s.op.clone(), s.base.clone(), top, here.0.clone()).await
        })
    };
    let lost = std::thread::Builder::new().stack_size(8 << 20).spawn(run).unwrap().join().unwrap();
    assert!(lost.is_empty(), "hidden items not as they were: {lost:#?}");
}

#[test]
#[ignore = "needs a real FTP server that leaves the names with a dot out of its lists (vsftpd as installed): EYECANSEE_FTP"]
fn hidden_names_ftp_live() {
    live("EYECANSEE_FTP");
}

#[test]
#[ignore = "needs a real SFTP server: EYECANSEE_SFTP"]
fn hidden_names_sftp_live() {
    live("EYECANSEE_SFTP");
}
