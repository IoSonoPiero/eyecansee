# Security

## Reporting a problem

Please report security problems privately, not in a public issue: use "Report a vulnerability" in the Security tab of this repository, or write to security@eyecansee.app.

I read every report myself and usually answer within a few days. A confirmed problem is fixed in the next stable version, and its release notes say so under **Security**. Corrections go into the latest version only.

## How the code is checked

- **Audits**: before each scheduled release, AI agents in sessions of their own read the code area by area and report what they find, without changing anything. The areas are ten: viewer and video, image editor, phones and servers, files and copies, 3D models and CAD drawings, startup, menus and keys, add-ons and packages, security, performance and tests, texts and guide. Every finding is written down and followed until it is closed. A security defect found by an audit is fixed before the release goes out.
- **Tests**: more than 3,000 automated tests on Linux and more than 2,300 on Windows run at every push. A defect that a test can reproduce gets its test first, which must fail before the fix.
- **Files and servers that cannot be trusted**: a picture, a 3D model, a drawing, an archive or a server can declare a size it does not have. EyeCanSee checks these numbers against limits before it reserves memory and refuses what goes beyond them, with a message. Looking for cases still uncovered is part of every audit.
- **Libraries**: `cargo deny` checks them for known vulnerabilities at every push and every Monday. The advisories left open are in `deny.toml`, each with its reason.
- **Releases and add-ons**: the installer, the zip and the AppImage of every release are signed with minisign, with a key that is not on GitHub (the Flatpak is signed in its own repository), and the program installs only updates with a valid signature. Add-ons are downloaded only on request and checked against the SHA-256 written in the program.

**PDF engine on Linux.** PDFs are opened by a separate program, the PDF engine, not by EyeCanSee itself. Before it reads a PDF, the engine gives up, for good, what it does not need: it cannot create, change or delete files, use the network or start other programs. The kernel enforces this (seccomp, and Landlock too where the system has it on). On a system without seccomp filters the engine does not start, and EyeCanSee says why. Limits: the engine can still read the files your account can read, and this does not protect against flaws in the kernel itself.

**PDF engine on Windows.** Here too PDFs are opened by a separate program. Before it reads a PDF, the engine lowers itself, for good, to Windows' low integrity level: it cannot create, change or delete your files on Windows' own disk (NTFS), nor change your registry settings. It also refuses code generated while it runs and libraries loaded from network folders. If it cannot lower itself it does not start, and EyeCanSee says so. EyeCanSee also keeps the engine in a job object: it cannot start other programs, and, where Windows allows it, it ends when EyeCanSee ends, even if EyeCanSee is closed by force. Where Windows allows it (not inside some other programs' own jobs), the job also keeps it away from the clipboard and from the windows of other programs. Limits: the engine can still read the files your account can read and **can still use the network**. Low integrity does not protect the few folders Windows itself opens to programs at that level (such as AppData\LocalLow), nor files on FAT32 or exFAT disks (most USB sticks and memory cards), and it may not protect those in shared network folders. It does not protect against flaws in Windows itself.

Who writes the code and who tests it: [Use of AI](README.md#use-of-ai) in the README.
