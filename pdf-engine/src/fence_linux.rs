//! The fence on Linux (x86_64, the only one the add-on is built for): the engine reads files, and
//! nothing else. It puts it up by itself, for good, with PDFium loaded and before it reads a PDF:
//! whoever takes the engine over with a PDF made for it finds a program that cannot write, delete
//! or rename a file, use the network nor start another program. It can still read what the user can.
//!
//! Two walls, as one knows what the other does not:
//! - seccomp refuses system calls by their number (Linux 3.17 and later): a list of those refused,
//!   not of those allowed, which would change with every glibc. Without it the engine does not start;
//! - Landlock refuses to the files whatever call is made, also one not on the list, as far as the
//!   kernel knows it (from 5.13, when it is on): without it the engine goes on behind seccomp.
//!
//! No namespaces, which Flatpak and Ubuntu refuse to a program like this.

use std::io::Error;

use libc::{c_int, c_long, c_ulong, sock_filter};

/// Puts the fence up, for this thread, for those there are and for those it will start. An error:
/// seccomp is not there.
pub fn raise() -> Result<(), String> {
    close_inherited();
    no_new_privs()?;
    // As far as the kernel can: what it cannot, seccomp refuses.
    let _ = landlock(landlock_version());
    seccomp()
}

/// Closes what was left open by the program that started the engine: the input, the output and the
/// error stay. The engine has nothing else open here (PDFium keeps no file open).
fn close_inherited() {
    // SAFETY: nothing in the engine owns a descriptor from 3 on at this point.
    unsafe {
        if libc::syscall(libc::SYS_close_range, 3, c_long::from(u32::MAX), 0) != 0 {
            // Before Linux 5.9.
            for fd in 3..libc::sysconf(libc::_SC_OPEN_MAX).clamp(1024, 1 << 20) {
                libc::close(fd as c_int);
            }
        }
    }
}

/// No program started from here gains rights (setuid): asked by both walls of who is not root.
pub fn no_new_privs() -> Result<(), String> {
    // SAFETY: numbers only.
    let r = unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1 as c_ulong, 0 as c_ulong, 0 as c_ulong, 0 as c_ulong) };
    if r == 0 { Ok(()) } else { Err(failed("no_new_privs")) }
}

fn failed(what: &str) -> String {
    format!("{what}: {}", Error::last_os_error())
}

// ---- Landlock (include/uapi/linux/landlock.h) ----

/// `struct landlock_ruleset_attr`: what is refused, as nothing is then allowed back. A kernel with a
/// shorter one takes this as long as the rest is 0.
#[repr(C)]
#[derive(Debug, PartialEq)]
pub struct Refused {
    pub fs: u64,
    pub net: u64,
    pub scoped: u64,
}

/// What `version` of Landlock can refuse, reading aside (`READ_FILE` and `READ_DIR`, bits 2 and 3):
/// a right the kernel does not know would make it refuse the whole.
pub fn refused(version: u32) -> Refused {
    let from = |v: u32, bits: u64| if version >= v { bits } else { 0 };
    Refused {
        // EXECUTE and WRITE_FILE; removing, making and linking (bits 4 to 12); REFER (moving to
        // another folder), TRUNCATE, IOCTL_DEV, RESOLVE_UNIX (a Unix socket with a name).
        fs: from(1, 0b1_1111_1111_0011) | from(2, 1 << 13) | from(3, 1 << 14) | from(5, 1 << 15) | from(9, 1 << 16),
        // TCP bound and connected, then UDP.
        net: from(4, 0b11) | from(10, 0b1100),
        // The abstract Unix sockets and the signals of the programs outside.
        scoped: from(6, 0b11),
    }
}

/// The version of Landlock of this kernel, 0 when it has none or it is off.
pub fn landlock_version() -> u32 {
    const CREATE_RULESET_VERSION: c_long = 1;
    // SAFETY: with this flag and nothing else it only answers a number.
    let v = unsafe { libc::syscall(libc::SYS_landlock_create_ruleset, 0 as c_long, 0 as c_long, CREATE_RULESET_VERSION) };
    u32::try_from(v).unwrap_or(0)
}

/// Landlock as `version` has it (the kernel's, an older one in the tests). Only for this thread and
/// those it will start: the engine has no other yet, and seccomp below is for them all.
pub fn landlock(version: u32) -> Result<(), String> {
    if version == 0 {
        return Err("no Landlock".into());
    }
    let refused = refused(version);
    // SAFETY: `refused` lives until the call returns, with its size; the descriptor is ours.
    unsafe {
        let rules = libc::syscall(libc::SYS_landlock_create_ruleset, &raw const refused, size_of::<Refused>(), 0 as c_long);
        if rules < 0 {
            return Err(failed("landlock_create_ruleset"));
        }
        let on = libc::syscall(libc::SYS_landlock_restrict_self, rules, 0 as c_long);
        let said = if on == 0 { Ok(()) } else { Err(failed("landlock_restrict_self")) };
        libc::close(rules as c_int);
        said
    }
}

// ---- seccomp ----

/// Refused with EPERM whatever is asked of them.
const NEVER: &[c_long] = &[
    // Files written, emptied, made, deleted, renamed (opening to write: `open_rules`).
    libc::SYS_creat, libc::SYS_truncate, libc::SYS_unlink, libc::SYS_unlinkat, libc::SYS_rmdir,
    libc::SYS_rename, libc::SYS_renameat, libc::SYS_renameat2, libc::SYS_link, libc::SYS_linkat,
    libc::SYS_symlink, libc::SYS_symlinkat, libc::SYS_mkdir, libc::SYS_mkdirat, libc::SYS_mknod, libc::SYS_mknodat,
    // Their permissions, owner, dates and attributes, which Landlock has no right for. `ioctl` has
    // some too (FS_IOC_SETFLAGS on a file open for reading), and types in a terminal (TIOCSTI).
    libc::SYS_chmod, libc::SYS_fchmod, libc::SYS_fchmodat, libc::SYS_fchmodat2,
    libc::SYS_chown, libc::SYS_fchown, libc::SYS_lchown, libc::SYS_fchownat,
    libc::SYS_utime, libc::SYS_utimes, libc::SYS_futimesat, libc::SYS_utimensat,
    libc::SYS_setxattr, libc::SYS_lsetxattr, libc::SYS_fsetxattr,
    libc::SYS_removexattr, libc::SYS_lremovexattr, libc::SYS_fremovexattr, libc::SYS_ioctl,
    // The network and the session's services (D-Bus, Wayland): all begin with a socket.
    libc::SYS_socket, libc::SYS_socketpair,
    // Other programs started (`clone`: `thread_rules`).
    libc::SYS_execve, libc::SYS_execveat, libc::SYS_fork, libc::SYS_vfork,
    // The processes there are: read, changed, stopped (`tgkill`: `own_rules`).
    libc::SYS_ptrace, libc::SYS_process_vm_readv, libc::SYS_process_vm_writev, libc::SYS_process_madvise,
    libc::SYS_pidfd_getfd, libc::SYS_pidfd_send_signal, libc::SYS_kill, libc::SYS_tkill,
    libc::SYS_rt_sigqueueinfo, libc::SYS_rt_tgsigqueueinfo,
    // Memory and messages shared with them (System V's, as X11's pictures, and POSIX's).
    libc::SYS_shmget, libc::SYS_shmat, libc::SYS_shmctl, libc::SYS_msgget, libc::SYS_msgsnd, libc::SYS_msgrcv, libc::SYS_msgctl,
    libc::SYS_semget, libc::SYS_semop, libc::SYS_semtimedop, libc::SYS_semctl, libc::SYS_mq_open, libc::SYS_mq_unlink,
    // Calls made where the filter does not see them, and parts of the kernel a PDF has no use for.
    libc::SYS_io_uring_setup, libc::SYS_io_uring_enter, libc::SYS_io_uring_register,
    libc::SYS_bpf, libc::SYS_perf_event_open, libc::SYS_userfaultfd,
    libc::SYS_keyctl, libc::SYS_add_key, libc::SYS_request_key,
    // Namespaces, other roots, disks mounted.
    libc::SYS_unshare, libc::SYS_setns, libc::SYS_chroot, libc::SYS_pivot_root, libc::SYS_open_by_handle_at,
    libc::SYS_mount, libc::SYS_umount2, libc::SYS_mount_setattr, libc::SYS_move_mount, libc::SYS_open_tree,
    libc::SYS_fsopen, libc::SYS_fsconfig, libc::SYS_fsmount, libc::SYS_fspick,
];

/// Answered as not there (ENOSYS): what they are asked is in memory, which the filter cannot read.
/// glibc then asks `clone` and `openat`.
const NOT_THERE: &[c_long] = &[libc::SYS_clone3, libc::SYS_openat2];

/// The newest call the list above was made with. Those after it are not there either (programs go
/// back to the older ones): among them `setxattrat` and `fchroot`, and every number of x32 (bit
/// 30), the other way to ask the same calls.
const NEWEST: c_long = libc::SYS_mseal;

/// AUDIT_ARCH_X86_64: the calls of i386 (`int 0x80`) have other numbers and another architecture.
const X86_64: u32 = 0xc000_003e;

const ALLOW: u32 = libc::SECCOMP_RET_ALLOW;
const EPERM: u32 = libc::SECCOMP_RET_ERRNO | libc::EPERM as u32;
const ENOSYS: u32 = libc::SECCOMP_RET_ERRNO | libc::ENOSYS as u32;

fn load(offset: usize) -> sock_filter {
    sock_filter { code: (libc::BPF_LD | libc::BPF_W | libc::BPF_ABS) as u16, jt: 0, jf: 0, k: offset as u32 }
}

/// The low half of argument `n`: flags and process numbers have no more.
fn load_arg(n: usize) -> sock_filter {
    load(std::mem::offset_of!(libc::seccomp_data, args) + 8 * n)
}

fn answer(what: u32) -> sock_filter {
    sock_filter { code: (libc::BPF_RET | libc::BPF_K) as u16, jt: 0, jf: 0, k: what }
}

/// Goes on with the next one when what is loaded is as `test` says of `k`, past `skip` otherwise.
fn when(test: u32, k: u32, skip: u8) -> sock_filter {
    sock_filter { code: (libc::BPF_JMP | test | libc::BPF_K) as u16, jt: 0, jf: skip, k }
}

/// For the call `nr`: `yes` when its argument `arg` is as `test` says of `k`, otherwise `no`.
fn by_argument(nr: c_long, arg: usize, test: u32, k: u32, yes: u32, no: u32) -> [sock_filter; 5] {
    [when(libc::BPF_JEQ, nr as u32, 4), load_arg(arg), when(test, k, 1), answer(yes), answer(no)]
}

/// fcntl's commands that name the owner of a descriptor, to whom the kernel sends a signal when it
/// is ready (O_ASYNC, F_SETSIG): F_SETOWN, and F_SETOWN_EX (not in libc for this target).
const F_SETOWN: u32 = libc::F_SETOWN as u32;
const F_SETOWN_EX: u32 = 15;

/// `fcntl` as it comes, but for naming an owner: with it a descriptor would signal another program
/// of the user's, which only Landlock 6 stops (D9, doubts of 16/12). Every way answers, as the
/// accumulator holds the command and no longer the call.
fn fcntl_rules() -> [sock_filter; 6] {
    [
        when(libc::BPF_JEQ, libc::SYS_fcntl as u32, 5),
        load_arg(1),
        sock_filter { jt: 1, jf: 0, ..when(libc::BPF_JEQ, F_SETOWN, 0) },
        when(libc::BPF_JEQ, F_SETOWN_EX, 1),
        answer(EPERM),
        answer(ALLOW),
    ]
}

/// The filter, for the process `pid`.
fn filter(pid: u32) -> Vec<sock_filter> {
    let mut f = vec![
        load(std::mem::offset_of!(libc::seccomp_data, arch)),
        // The other way round from `when`: past the refusal when it is x86_64.
        sock_filter { jt: 1, jf: 0, ..when(libc::BPF_JEQ, X86_64, 0) },
        answer(EPERM),
        load(std::mem::offset_of!(libc::seccomp_data, nr)),
        when(libc::BPF_JGT, NEWEST as u32, 1),
        answer(ENOSYS),
    ];
    f.extend(NOT_THERE.iter().flat_map(|nr| [when(libc::BPF_JEQ, *nr as u32, 1), answer(ENOSYS)]));
    f.extend(NEVER.iter().flat_map(|nr| [when(libc::BPF_JEQ, *nr as u32, 1), answer(EPERM)]));
    // Files opened to be read only (O_TMPFILE asks O_WRONLY or O_RDWR too).
    let writing = (libc::O_WRONLY | libc::O_RDWR | libc::O_CREAT | libc::O_TRUNC) as u32;
    f.extend(by_argument(libc::SYS_open, 1, libc::BPF_JSET, writing, EPERM, ALLOW));
    f.extend(by_argument(libc::SYS_openat, 2, libc::BPF_JSET, writing, EPERM, ALLOW));
    // Threads, not processes.
    f.extend(by_argument(libc::SYS_clone, 0, libc::BPF_JSET, libc::CLONE_THREAD as u32, ALLOW, EPERM));
    // The engine's own signals (`abort`) and limits, nobody else's (0: whoever asks).
    f.extend(by_argument(libc::SYS_tgkill, 0, libc::BPF_JEQ, pid, ALLOW, EPERM));
    f.extend(by_argument(libc::SYS_prlimit64, 0, libc::BPF_JEQ, 0, ALLOW, EPERM));
    f.extend(fcntl_rules());
    f.push(answer(ALLOW));
    f
}

/// The filter put on every thread there is (TSYNC); those started later have it from theirs.
pub fn seccomp() -> Result<(), String> {
    let mut f = filter(std::process::id());
    let program = libc::sock_fprog { len: f.len() as u16, filter: f.as_mut_ptr() };
    // SAFETY: `program` and the filter it points to live until the call returns: the kernel copies it.
    let r = unsafe { libc::syscall(libc::SYS_seccomp, libc::SECCOMP_SET_MODE_FILTER, libc::SECCOMP_FILTER_FLAG_TSYNC, &raw const program) };
    match r {
        0 => Ok(()),
        // The thread that could not have it.
        r if r > 0 => Err(format!("seccomp: thread {r}")),
        _ => Err(failed("seccomp")),
    }
}
