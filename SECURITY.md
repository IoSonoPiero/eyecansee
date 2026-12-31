# Security

## Reporting a problem

Please report security problems privately, not in a public issue: use "Report a vulnerability" in the Security tab of this repository, or write to security@eyecansee.app.

I read every report myself. A confirmed problem is fixed in the next stable version, and its release notes say so under **Security**.

## How the code is checked

- **Audits**: before each scheduled release, the code is checked with Trivy, OSV-Scanner, Gitleaks and Semgrep, and finally with Claude Mythos.
- **Releases and add-ons**: the installer, the zip and the AppImage of every release are signed with minisign (the Flatpak is signed in its own repository), and the program installs only updates with a valid signature. Add-ons are downloaded only on request and checked against the SHA-256 written in the program.
