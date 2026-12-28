# Security

## Where the security corrections come from

EyeCanSee looks for its own defects. Since version 0.77.0, before each scheduled release, the code is read area by area in separate sessions, and what is found is reported.

The release notes from 0.75.0 to 0.79.0 list 35 security corrections:

- 33 come from those audits and from the work of correcting what they found;
- 2 come from advisories published for a library ([SQLite](https://rustsec.org/advisories/RUSTSEC-2026-0459), [PDFium](https://nvd.nist.gov/vuln/detail/CVE-2026-153142)).

None of them was reported from outside, and no case is known where one of them was used against anyone.

The audits also cover what EyeCanSee does with libraries written by others. In these cases the protection went into EyeCanSee without waiting for a corrected library:

- **RAW photos (rawler).** A broken file could make the library reserve more than a gigabyte before it read a single pixel. EyeCanSee now checks the declared size first: DNG files since 0.78.0, TIFF based RAW files since 0.79.0. The problem was already [reported by another user](https://github.com/dnglab/dnglab/issues/856), and [our case was added there](https://github.com/dnglab/dnglab/issues/856#issuecomment-7406669476).
- **Compressed SVG (resvg).** A small file could unpack to gigabytes. Since 0.79.0 it unpacks within a limit. Others had already [reported it to the library](https://github.com/linebender/resvg/issues/1138).
- **Limits inside EyeCanSee.** The video engine opens only the file itself (0.78.0), of a file with many images read by ImageMagick only the first is read (0.79.0), and reading an FBX model has a memory ceiling (0.79.0).

Defects that are not security ones, found in libraries while working on EyeCanSee, were reported to their maintainers, for example to [ImageMagick](https://github.com/ImageMagick/ImageMagick/issues/9179), [OpenDAL](https://github.com/apache/opendal/issues/8456), [egui](https://github.com/emilk/egui/issues/9359) and [mtp-rs](https://github.com/vdavid/mtp-rs/issues/59).

**PDFs are opened apart.** A separate program, the PDF engine, reads them; it is downloaded only when you ask. Before it reads a PDF, it gives up rights it does not need. On Linux it cannot create, change or delete files, use the network or start other programs. On Windows it cannot change your files on NTFS disks or start other programs. It can still read the files your account can read, and on Windows it can still use the network. The details are below.

## Reporting a problem

Please report security problems privately, not in a public issue: use "Report a vulnerability" in the Security tab of this repository, or write to security@eyecansee.app.

I read every report myself and usually answer within a few days. A confirmed problem is fixed in the next stable version, and its release notes say so under **Security**. Corrections go into the latest version only.

## How the code is checked

- **Audits**: before each scheduled release, AI agents in sessions of their own read the code area by area and report what they find, without changing anything. The areas are ten: viewer and video, image editor, phones and servers, files and copies, 3D models and CAD drawings, startup, menus and keys, add-ons and packages, security, performance and tests, texts and guide. Every finding is written down and followed until it is closed. The rule today: a security defect found by an audit is corrected before the release goes out.
- **Tests**: more than 3,000 automated tests on Linux and more than 2,300 on Windows run at every push to `main`. A defect that a test can reproduce gets its test first, which must fail before the fix.
- **Files and servers that cannot be trusted**: an image, a 3D model, a drawing, an archive or a server can declare a size it does not have. EyeCanSee checks these numbers against limits before it reserves memory and refuses what goes beyond them, with a message. STEP, IGES and BREP models are read by a program of their own, stopped after 120 seconds (15 for a thumbnail) or past 4 GB of memory. Looking for cases still uncovered is part of every audit.
- **Libraries**: `cargo deny` checks the Rust libraries for known vulnerabilities at every push to `main` and every Monday. It does not cover the C libraries. The advisories left open are in `deny.toml`, each with its reason.
- **Releases and add-ons**: the installer, the zip and the AppImage of every release are signed with minisign, with a key that is not on GitHub (the Flatpak is signed in its own repository), and the program installs only updates with a valid signature. Add-ons are downloaded only on request and checked against the SHA-256 written in the program.

**PDF engine on Linux.** PDFs are opened by a separate program, the PDF engine, not by EyeCanSee itself. Before it reads a PDF, the engine gives up, for good, what it does not need: it cannot create, change or delete files, use the network or start other programs. The kernel enforces this (seccomp, and Landlock too where the system has it on). On a system without seccomp filters the engine does not start, and EyeCanSee says why. Limits: the engine can still read the files your account can read, and this does not protect against flaws in the kernel itself.

**PDF engine on Windows.** Here too PDFs are opened by a separate program. EyeCanSee starts it in an AppContainer without any capability: it has no network access, not even to this computer, and it cannot read or change your files on Windows' own disk (NTFS) or your registry settings. There it reads only what Windows lets every app read, such as its system files and fonts, and its own folder; EyeCanSee hands it the PDF to show. This has not been tested for files on FAT32 or exFAT disks (most USB sticks and memory cards) or in shared network folders, which may not be protected. Before it reads a PDF, the engine also lowers itself, for good, to Windows' low integrity level, and refuses code generated while it runs and libraries loaded from network folders. If it cannot lower itself it does not start, and EyeCanSee says so. EyeCanSee also keeps the engine in a job object: it cannot start other programs, and, where Windows allows it, it ends when EyeCanSee ends, even if EyeCanSee is closed by force. Where Windows allows it (not inside some other programs' own jobs), the job also keeps it away from the clipboard and from the windows of other programs.

Where Windows does not let the engine run in its AppContainer, the PDF still opens, with the other protections only, and the diagnostic log says so when it is on. In that case the engine **can read the files your account can read and can use the network**. Low integrity still keeps it from writing your files on Windows' own disk (NTFS), but it does not protect the few folders Windows itself opens to programs at that level (such as AppData\LocalLow), nor files on FAT32 or exFAT disks (most USB sticks and memory cards), and it may not protect those in shared network folders. In either case this does not protect against flaws in Windows itself.

Who writes the code and who tests it: [Use of AI](README.md#use-of-ai) in the README.
