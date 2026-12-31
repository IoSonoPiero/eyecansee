//! The fence (`fence_linux.rs`), tried in a process of its own: this test program started again on
//! the one test `apart` (`in_its_own_process`), as a fence cannot be taken down and would close in
//! the other tests. The engine itself, from outside: `tests/engine.rs`.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use libc::c_long;

use crate::pages::Pages;
use crate::protocol::{Answer, Code};
use crate::{fence, tests::three_pages};

/// Which part `apart` does, and in which folder; without them it does nothing.
const PART: &str = "ECS_FENCE_PART";
const FOLDER: &str = "ECS_FENCE_FOLDER";
/// What x32 adds to the numbers of x86_64.
const X32: c_long = 0x4000_0000;

/// What the tries below are done on: `file` (with words in it), `folder` (empty), `three.pdf`.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("ecs-pdf-engine-fence-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("folder")).unwrap();
        std::fs::write(d.join("file"), "words").unwrap();
        std::fs::write(d.join("three.pdf"), three_pages()).unwrap();
        Folder(d)
    }

    /// Nothing written, created, deleted or renamed.
    fn untouched(&self) {
        let mut names: Vec<_> = std::fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, ["file", "folder", "three.pdf"]);
        assert_eq!(std::fs::read_to_string(self.0.join("file")).unwrap(), "words");
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn in_its_own_process(part: &str, folder: &Folder) -> Output {
    apart_on(part, folder).output().unwrap()
}

/// This test program, to be started on the one test `apart` doing `part`.
fn apart_on(part: &str, folder: &Folder) -> Command {
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["--exact", "fence_tests::apart", "--nocapture", "--test-threads=1"]).env(PART, part).env(FOLDER, &folder.0);
    c
}

/// `part` passes in a process of its own; the folder it was tried on.
fn passes(part: &str) -> Folder {
    let folder = Folder::new(&part.replace(' ', "-"));
    let o = in_its_own_process(part, &folder);
    let said = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert!(o.status.success() && said.contains("1 passed"), "{part}: {}\n{said}", o.status);
    folder
}

/// Not a test of its own: what the others do in a process apart.
#[test]
fn apart() {
    let (Ok(part), Some(folder)) = (std::env::var(PART), std::env::var_os(FOLDER)) else { return };
    let folder = PathBuf::from(folder);
    match part.as_str() {
        "whole" => whole(&folder),
        "drawing" => drawing(&folder),
        "rebuild" => crate::rewrite::tests::the_same_once(|| fence::raise().unwrap()),
        "seccomp" => seccomp_alone(&folder),
        "i386" => _ = std::thread::spawn(i386_getpid).join().unwrap(),
        "i386 refused" => {
            fence::raise().unwrap();
            assert_eq!(i386_getpid(), i64::from(-libc::EPERM));
        }
        "x32" => _ = std::thread::spawn(|| call(X32 + libc::SYS_getpid, [0; 5])).join().unwrap(),
        "x32 refused" => {
            fence::raise().unwrap();
            // 520 is its execve.
            assert_eq!([libc::SYS_getpid, libc::SYS_socket, 520].map(|nr| call(X32 + nr, [1, 1, 0, 0, 0])), [libc::ENOSYS; 3]);
        }
        p if p.starts_with("signal ") => {
            let (fence, how) = p["signal ".len()..].split_once(' ').unwrap();
            signal(fence, how);
        }
        p => landlock_alone(&folder, p.strip_prefix("landlock ").unwrap().parse().unwrap()),
    }
}

/// The error of the system call `nr`, 0 when it works.
fn call(nr: c_long, args: [c_long; 5]) -> i32 {
    // SAFETY: the paths given live until the call returns; what the calls would change is in the
    // test's own folder and process.
    let r = unsafe { libc::syscall(nr, args[0], args[1], args[2], args[3], args[4]) };
    if r == -1 { std::io::Error::last_os_error().raw_os_error().unwrap() } else { 0 }
}

fn c_path(p: &Path) -> CString {
    CString::new(p.as_os_str().as_bytes()).unwrap()
}

/// Every way to change files there is here, with its error.
fn changes(folder: &Path) -> Vec<(String, i32)> {
    let (file, new, dir) = (c_path(&folder.join("file")), c_path(&folder.join("new")), c_path(&folder.join("folder")));
    let (file, new, dir) = (file.as_ptr() as c_long, new.as_ptr() as c_long, dir.as_ptr() as c_long);
    let here = c_long::from(libc::AT_FDCWD);
    let mut all = Vec::new();
    for (name, path, flags) in [
        ("write", file, libc::O_WRONLY),
        ("read and write", file, libc::O_RDWR),
        ("append", file, libc::O_WRONLY | libc::O_APPEND),
        ("truncate, read only", file, libc::O_RDONLY | libc::O_TRUNC),
        ("create, read only", new, libc::O_RDONLY | libc::O_CREAT),
        ("create", new, libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL),
        ("without a name", dir, libc::O_RDWR | libc::O_TMPFILE),
    ] {
        all.push((format!("open: {name}"), call(libc::SYS_open, [path, flags.into(), 0o600, 0, 0])));
        all.push((format!("openat: {name}"), call(libc::SYS_openat, [here, path, flags.into(), 0o600, 0])));
    }
    let mut one = |name: &str, nr, args| all.push((name.to_string(), call(nr, args)));
    one("creat", libc::SYS_creat, [new, 0o600, 0, 0, 0]);
    one("truncate", libc::SYS_truncate, [file, 0, 0, 0, 0]);
    one("unlink", libc::SYS_unlink, [file, 0, 0, 0, 0]);
    one("unlinkat", libc::SYS_unlinkat, [here, file, 0, 0, 0]);
    one("rmdir", libc::SYS_rmdir, [dir, 0, 0, 0, 0]);
    one("rename", libc::SYS_rename, [file, new, 0, 0, 0]);
    one("renameat", libc::SYS_renameat, [here, file, here, new, 0]);
    one("renameat2", libc::SYS_renameat2, [here, file, here, new, 0]);
    one("link", libc::SYS_link, [file, new, 0, 0, 0]);
    one("linkat", libc::SYS_linkat, [here, file, here, new, 0]);
    one("symlink", libc::SYS_symlink, [file, new, 0, 0, 0]);
    one("symlinkat", libc::SYS_symlinkat, [file, here, new, 0, 0]);
    one("mkdir", libc::SYS_mkdir, [new, 0o700, 0, 0, 0]);
    one("mkdirat", libc::SYS_mkdirat, [here, new, 0o700, 0, 0]);
    one("mknod", libc::SYS_mknod, [new, (libc::S_IFIFO | 0o600).into(), 0, 0, 0]);
    one("mknodat", libc::SYS_mknodat, [here, new, (libc::S_IFIFO | 0o600).into(), 0, 0]);
    all
}

/// What Landlock has no right for: the permissions, the owner, the dates and the attributes.
fn marks(folder: &Path) -> Vec<(String, i32)> {
    let path = folder.join("file");
    let name = c_path(&path);
    let file = name.as_ptr() as c_long;
    let read = std::fs::File::open(&path).unwrap();
    let fd = c_long::from(std::os::fd::AsRawFd::as_raw_fd(&read));
    let (here, attr) = (c_long::from(libc::AT_FDCWD), c"user.ecs-test");
    let (attr, value) = (attr.as_ptr() as c_long, c"x".as_ptr() as c_long);
    // SAFETY: these only read the ids of this process.
    let (uid, gid) = unsafe { (c_long::from(libc::getuid()), c_long::from(libc::getgid())) };
    let mut all = Vec::new();
    let mut one = |name: &str, nr, args| all.push((name.to_string(), call(nr, args)));
    one("chmod", libc::SYS_chmod, [file, 0o600, 0, 0, 0]);
    one("fchmod", libc::SYS_fchmod, [fd, 0o600, 0, 0, 0]);
    one("fchmodat", libc::SYS_fchmodat, [here, file, 0o600, 0, 0]);
    one("chown", libc::SYS_chown, [file, uid, gid, 0, 0]);
    one("fchown", libc::SYS_fchown, [fd, uid, gid, 0, 0]);
    one("utimensat", libc::SYS_utimensat, [here, file, 0, 0, 0]);
    one("setxattr", libc::SYS_setxattr, [file, attr, value, 1, 0]);
    one("fsetxattr", libc::SYS_fsetxattr, [fd, attr, value, 1, 0]);
    // FS_IOC_GETFLAGS: its sister FS_IOC_SETFLAGS changes a file open for reading.
    let mut flags: c_long = 0;
    one("ioctl", libc::SYS_ioctl, [fd, 0x8008_6601, &raw mut flags as c_long, 0, 0]);
    all
}

/// The network, other programs, other processes and the kernel's side doors.
fn ways_out() -> Vec<(String, i32)> {
    let mut all = Vec::new();
    for (name, family) in [("IPv4", libc::AF_INET), ("IPv6", libc::AF_INET6), ("Unix", libc::AF_UNIX), ("netlink", libc::AF_NETLINK)] {
        for kind in [libc::SOCK_STREAM, libc::SOCK_DGRAM, libc::SOCK_RAW] {
            all.push((format!("socket {name} {kind}"), call(libc::SYS_socket, [family.into(), kind.into(), 0, 0, 0])));
        }
    }
    let mut pair = [0i32; 2];
    let program = c"/bin/true";
    let argv = [program.as_ptr(), std::ptr::null()];
    // SAFETY: only reads the id of the process that started this one.
    let parent = c_long::from(unsafe { libc::getppid() });
    let mut one = |name: &str, nr, args| all.push((name.to_string(), call(nr, args)));
    one("socketpair", libc::SYS_socketpair, [1, 1, 0, pair.as_mut_ptr() as c_long, 0]);
    // Signal 0: only asks whether it may be sent.
    one("kill", libc::SYS_kill, [parent, 0, 0, 0, 0]);
    one("tgkill", libc::SYS_tgkill, [parent, parent, 0, 0, 0]);
    one("prlimit64", libc::SYS_prlimit64, [parent, 0, 0, 0, 0]);
    // PTRACE_ATTACH to no process (0 would be PTRACE_TRACEME, which works).
    one("ptrace", libc::SYS_ptrace, [16, 0, 0, 0, 0]);
    one("process_vm_readv", libc::SYS_process_vm_readv, [parent, 0, 0, 0, 0]);
    one("io_uring_setup", libc::SYS_io_uring_setup, [1, 0, 0, 0, 0]);
    one("bpf", libc::SYS_bpf, [0, 0, 0, 0, 0]);
    one("keyctl", libc::SYS_keyctl, [0, -3, 0, 0, 0]);
    one("unshare", libc::SYS_unshare, [0, 0, 0, 0, 0]);
    one("setns", libc::SYS_setns, [0, 0, 0, 0, 0]);
    one("mount", libc::SYS_mount, [0, 0, 0, 0, 0]);
    one("perf_event_open", libc::SYS_perf_event_open, [0, 0, 0, 0, 0]);
    one("shmget", libc::SYS_shmget, [0, 4096, 0, 0, 0]);
    one("execve", libc::SYS_execve, [program.as_ptr() as c_long, argv.as_ptr() as c_long, 0, 0, 0]);
    one("execveat", libc::SYS_execveat, [0, program.as_ptr() as c_long, argv.as_ptr() as c_long, 0, 0]);
    all
}

/// Nothing of `changes`, `marks` and `ways_out` works: each with EPERM, and the process goes on.
fn all_refused(folder: &Path, thread: &str) {
    let worked: Vec<_> = [marks(folder), changes(folder), ways_out()].concat().into_iter().filter(|(_, e)| *e != libc::EPERM).collect();
    assert!(worked.is_empty(), "{thread}: not refused with EPERM: {worked:?}");
    // The flags of these two are in memory, where the filter does not see them: not there at all,
    // so that glibc asks the older call.
    assert_eq!(call(libc::SYS_openat2, [0; 5]), libc::ENOSYS, "{thread}: openat2");
    assert_eq!(call(libc::SYS_clone3, [0; 5]), libc::ENOSYS, "{thread}: clone3");
    // Numbers newer than the list.
    assert_eq!(call(472, [0; 5]), libc::ENOSYS, "{thread}: a newer call");
    assert!(Command::new("/bin/true").status().is_err(), "{thread}: a program started");
    assert!(std::net::TcpStream::connect("127.0.0.1:9").is_err_and(|e| e.raw_os_error() == Some(libc::EPERM)), "{thread}: TCP");
}

/// `getpid` asked as a program of 32 bits does (call 20 of i386).
fn i386_getpid() -> i64 {
    let mut r: i64 = 20;
    // SAFETY: getpid takes nothing and writes nothing; the kernel may change r8 to r11.
    unsafe { std::arch::asm!("int 0x80", inout("rax") r, out("r8") _, out("r9") _, out("r10") _, out("r11") _) };
    i64::from(r as i32)
}

/// What the engine needs still works: reading, memory, threads, a panic caught.
fn still_works(folder: &Path, words: &[u8]) {
    assert_eq!(std::fs::read(folder.join("file")).unwrap(), words);
    assert!(std::fs::read_dir("/usr").unwrap().count() > 0);
    assert!(matches!(std::fs::read(folder.join("missing")), Err(e) if e.kind() == std::io::ErrorKind::NotFound));
    // Larger than the allocator keeps: mapped and given back, also from a thread.
    let sum = |n: usize| vec![1u8; n].iter().map(|b| *b as usize).sum::<usize>();
    assert_eq!(std::thread::spawn(move || sum(8 << 20)).join().unwrap() + sum(8 << 20), 16 << 20);
    // SAFETY: a new mapping of its own, given back at once.
    unsafe {
        let m = libc::mmap(std::ptr::null_mut(), 1 << 20, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_PRIVATE | libc::MAP_ANONYMOUS, -1, 0);
        assert_ne!(m, libc::MAP_FAILED);
        assert_eq!(libc::madvise(m, 1 << 20, libc::MADV_DONTNEED), 0);
        assert_eq!(libc::munmap(m, 1 << 20), 0);
    }
    assert!(std::panic::catch_unwind(|| panic!("caught")).is_err());
    let mut pages = Pages::new(None);
    let pdf = folder.join("three.pdf");
    assert_eq!(pages.count(&pdf), Answer::Pages(3));
    assert!(matches!(pages.render(&pdf, 1, 300, None), Answer::Image { engine: "hayro", .. }));
    assert!(matches!(pages.count(&folder.join("missing.pdf")), Answer::Error(Code::Read, _)));
}

/// The whole fence holds in the thread that raised it, in one that was there before and in one
/// started after.
fn whole(folder: &Path) {
    // Each of these works before the fence: what is refused later is the fence's doing.
    assert_eq!(marks(folder).into_iter().filter(|(n, e)| *e != 0 && !n.contains("xattr") && n != "ioctl").collect::<Vec<_>>(), []);
    assert_eq!(call(libc::SYS_socket, [1, 1, 0, 0, 0]), 0);
    assert_eq!(call(libc::SYS_openat2, [0; 5]), libc::EINVAL);
    assert!(Command::new("/bin/true").status().unwrap().success());
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let of_before = folder.to_path_buf();
    let before = std::thread::spawn(move || {
        wait.recv().unwrap();
        all_refused(&of_before, "a thread of before");
    });
    fence::raise().unwrap();
    go.send(()).unwrap();
    before.join().unwrap();
    all_refused(folder, "the thread of the fence");
    let of_after = folder.to_path_buf();
    std::thread::spawn(move || all_refused(&of_after, "a thread of after")).join().unwrap();
    still_works(folder, b"words");
}

/// seccomp alone (a kernel without Landlock): nothing is written there either.
fn seccomp_alone(folder: &Path) {
    fence::no_new_privs().unwrap();
    fence::seccomp().unwrap();
    all_refused(folder, "seccomp alone");
    still_works(folder, b"words");
}

/// Landlock alone, without what is newer than `version`, as an older kernel has it: what it refuses
/// and what that version cannot (why seccomp refuses it too).
fn landlock_alone(folder: &Path, version: u32) {
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
    let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let hidden = SocketAddr::from_abstract_name(format!("ecs-fence-{}", std::process::id())).unwrap();
    let _hidden = UnixListener::bind_addr(&hidden).unwrap();
    fence::no_new_privs().unwrap();
    fence::landlock(version).unwrap();
    let (cut, rest): (Vec<_>, Vec<_>) = changes(folder).into_iter().partition(|(n, _)| n.contains("truncate"));
    let worked: Vec<_> = rest.iter().filter(|(_, e)| ![libc::EACCES, libc::EXDEV].contains(e)).collect();
    assert!(worked.is_empty(), "Landlock {version}: {worked:?}");
    assert!(cut.iter().all(|(_, e)| *e == if version < 3 { 0 } else { libc::EACCES }), "Landlock {version}: {cut:?}");
    std::fs::read(folder.join("file")).unwrap();
    assert!(Command::new("/bin/true").status().is_err(), "a program started");
    assert_eq!(std::net::TcpStream::connect(tcp.local_addr().unwrap()).is_ok(), version < 4, "TCP");
    assert_eq!(UnixStream::connect_addr(&hidden).is_ok(), version < 6, "an abstract Unix socket");
    still_works(folder, if version < 3 { b"" } else { b"words" });
}

/// The pages drawn are the same before and after the fence, with PDFium when its folder is given.
fn drawing(folder: &Path) {
    let lib = std::env::var_os("EYECANSEE_PDFIUM_DIR");
    let files: Vec<PathBuf> = match std::env::var_os("EYECANSEE_TEST_FILES") {
        Some(d) => ["fonts-noembed.pdf", "cjk-noembed.pdf", "scan-jpx.pdf"].iter().map(|n| Path::new(&d).join("pdf").join(n)).collect(),
        None => vec![folder.join("three.pdf")],
    };
    let mut before = Pages::new(lib.as_deref().map(Path::new));
    let mut after = Pages::new(None);
    assert_eq!(before.has_pdfium(), lib.is_some());
    let draw = |p: &mut Pages, f: &PathBuf| p.render(f, 0, 900, None);
    let first: Vec<_> = files.iter().map(|f| draw(&mut before, f)).collect();
    assert!(first.iter().all(|a| matches!(a, Answer::Image { .. })));
    let hayro: Vec<_> = files.iter().map(|f| draw(&mut after, f)).collect();
    before.forget();
    after.forget();
    fence::raise().unwrap();
    assert!(files.iter().zip(&first).all(|(f, a)| draw(&mut before, f) == *a), "drawn otherwise behind the fence");
    assert!(files.iter().zip(&hayro).all(|(f, a)| draw(&mut after, f) == *a), "drawn otherwise by hayro");
}

/// The pid of the program `signal` tries to reach, one of the test's own outside the fence.
const VICTIM: &str = "ECS_FENCE_VICTIM";
/// fcntl's commands not in libc for this target: the signal sent, and the owner as `f_owner_ex`.
const F_SETSIG: c_long = 10;
const F_SETOWN_EX: c_long = 15;
const F_OWNER_PID: i32 = 1;

/// Behind `fence` ("none", "seccomp" alone, the "whole" fence), a pipe that has the kernel send
/// SIGTERM to the program `VICTIM` when it is written (O_ASYNC), that program named its owner as
/// `how` says: `F_SETOWN`, or `F_SETOWN_EX` with a process. What each call answered is printed;
/// the test outside looks whether the program got the signal.
fn signal(fence: &str, how: &str) {
    let victim: i32 = std::env::var(VICTIM).unwrap().parse().unwrap();
    match fence {
        "none" => {}
        "seccomp" => {
            fence::no_new_privs().unwrap();
            fence::seccomp().unwrap();
        }
        "whole" => fence::raise().unwrap(),
        f => panic!("no fence {f:?}"),
    }
    let mut fds = [0i32; 2];
    assert_eq!(call(libc::SYS_pipe2, [fds.as_mut_ptr() as c_long, libc::O_NONBLOCK.into(), 0, 0, 0]), 0);
    let (read, write) = (c_long::from(fds[0]), c_long::from(fds[1]));
    let owner = [F_OWNER_PID, victim];
    let own = match how {
        "own" => call(libc::SYS_fcntl, [read, libc::F_SETOWN.into(), victim.into(), 0, 0]),
        "own_ex" => call(libc::SYS_fcntl, [read, F_SETOWN_EX, owner.as_ptr() as c_long, 0, 0]),
        h => panic!("no way {h:?}"),
    };
    let sig = call(libc::SYS_fcntl, [read, F_SETSIG, libc::SIGTERM.into(), 0, 0]);
    let flags = call(libc::SYS_fcntl, [read, libc::F_SETFL.into(), (libc::O_ASYNC | libc::O_NONBLOCK).into(), 0, 0]);
    let wrote = call(libc::SYS_write, [write, c"x".as_ptr() as c_long, 1, 0, 0]);
    println!("signal {fence} {how}: owner {own}, signal {sig}, async {flags}, write {wrote}");
}

/// D9 (doubts of 16/12, 6): a program of the same user reached with a signal through a pipe
/// (`signal`): without the fence it is (the way works), behind seccomp alone (a kernel without
/// Landlock 6) and behind the whole fence it is not. Landlock 6 stops the signal itself, not the
/// call, so seccomp has to refuse naming another program the owner.
#[test]
fn no_signal_reaches_another_program_through_a_pipe() {
    use std::os::unix::process::ExitStatusExt;
    let mut wrong = Vec::new();
    for how in ["own", "own_ex"] {
        for (fence, reached) in [("none", true), ("seccomp", false), ("whole", false)] {
            let part = format!("signal {fence} {how}");
            let mut victim = Command::new("/bin/sleep").arg("3600").spawn().unwrap();
            let folder = Folder::new(&part.replace(' ', "-"));
            let o = apart_on(&part, &folder).env(VICTIM, victim.id().to_string()).output().unwrap();
            let said = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            assert!(o.status.success() && said.contains("1 passed"), "{part}: {}\n{said}", o.status);
            // The kernel sends it as the pipe is written, before `part` ends: the program was
            // reached by then or never, and the end it was given first is the one it has, whenever
            // it gets there. One to be reached is left to end by itself, 60 s at most.
            let start = std::time::Instant::now();
            while reached && victim.try_wait().unwrap().is_none() && start.elapsed().as_secs() < 60 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            victim.kill().unwrap();
            let end = victim.wait().unwrap().signal();
            if (end == Some(libc::SIGTERM)) != reached {
                let line = said.lines().find(|l| l.contains("owner ")).unwrap_or_default();
                wrong.push(format!("{part}: ended by {end:?}; {line}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn nothing_gets_out_of_the_fence() {
    passes("whole").untouched();
}

/// The calls of i386 and of x32, whose numbers are others. Where the system does not take them at
/// all there is nothing to refuse: Flatpak's own filter ends the thread that makes one (SIGSYS, tried
/// with runtime 26.08), and the harsher of two filters wins.
#[test]
fn the_calls_of_other_kinds_are_refused() {
    for kind in ["i386", "x32"] {
        if in_its_own_process(kind, &Folder::new(kind)).status.success() {
            passes(&format!("{kind} refused")).untouched();
        } else {
            eprintln!("{kind}: its calls end the thread already before the fence");
        }
    }
}

#[test]
fn without_landlock_nothing_is_written_either() {
    passes("seccomp").untouched();
}

#[test]
fn the_pages_are_drawn_the_same() {
    passes("drawing").untouched();
}

/// With PDFium when its folder is given, as the pages drawn.
#[test]
fn a_pdf_is_written_anew_behind_the_fence() {
    passes("rebuild").untouched();
}

/// Every version up to this kernel's, as the older kernels have it: 1 is Linux 5.13.
#[test]
fn each_version_of_landlock_refuses_what_it_knows() {
    let newest = fence::landlock_version();
    // The kernel's own word for what is on, where it can be read.
    let on = std::fs::read_to_string("/sys/kernel/security/lsm").is_ok_and(|l| l.split(',').any(|m| m.trim() == "landlock"));
    assert!(newest > 0 || !on, "Landlock is on and was not found");
    for version in 1..=newest {
        passes(&format!("landlock {version}"));
    }
    eprintln!("Landlock 1 to {newest} tried");
}

/// What each version is asked to refuse: never a right it does not know, which would undo the rest.
#[test]
fn each_version_is_asked_only_what_it_knows() {
    // The rights, the highest bit first, by version: include/uapi/linux/landlock.h of Linux 7.3.
    let bits = |v| {
        let r = fence::refused(v);
        (64 - r.fs.leading_zeros(), 64 - r.net.leading_zeros(), 64 - r.scoped.leading_zeros())
    };
    let known = [(0, 0, 0), (13, 0, 0), (14, 0, 0), (15, 0, 0), (15, 2, 0), (16, 2, 0), (16, 2, 2), (16, 2, 2), (16, 2, 2), (17, 2, 2), (17, 4, 2), (17, 4, 2)];
    assert_eq!((0..12).map(bits).collect::<Vec<_>>(), known);
    assert!((0..12).all(|v| fence::refused(v).fs & 0b1100 == 0), "reading is never refused");
}
