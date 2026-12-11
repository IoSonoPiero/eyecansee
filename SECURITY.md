# Security

## Reporting a problem

Please report security problems privately, not in a public issue: use "Report a vulnerability" in the Security tab of this repository, or write to security@eyecansee.app.

I read every report myself and usually answer within a few days. A confirmed problem is fixed in the next stable version, and its release notes say so under **Security**. Corrections go into the latest version only.

## How the code is checked

- **Audits**: before each scheduled release, AI agents in sessions of their own read the code area by area and report what they find, without changing anything. The areas are ten: viewer and video, image editor, phones and servers, files and copies, 3D models and CAD drawings, startup, menus and keys, add-ons and packages, security, performance and tests, texts and guide. Every finding is written down and followed until it is closed. A security defect found by an audit is fixed before the release goes out.
- **Tests**: more than 2,500 automated tests on Linux and about 2,000 on Windows run at every push. A defect that a test can reproduce gets its test first, which must fail before the fix.
- **Files and servers that cannot be trusted**: a picture, a 3D model, a drawing, an archive or a server can declare a size it does not have. EyeCanSee checks these numbers against limits before it reserves memory and refuses what goes beyond them, with a message. Looking for cases still uncovered is part of every audit.
- **Libraries**: `cargo deny` checks them for known vulnerabilities at every push and every Monday. The advisories left open are in `deny.toml`, each with its reason.
- **Releases and add-ons**: the installer, the zip and the AppImage of every release are signed with minisign, with a key that is not on GitHub (the Flatpak is signed in its own repository), and the program installs only updates with a valid signature. Add-ons are downloaded only on request and checked against the SHA-256 written in the program.

Who writes the code and who tests it: [Use of AI](README.md#use-of-ai) in the README.
