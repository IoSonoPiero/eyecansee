# EyeCanSee

**Photos, videos, 3D, CAD and PDFs: one program.**

A multimedia manager for Linux and Windows. One place to manage your photos, videos, 3D models, CAD drawings and PDFs, wherever they are: view, edit, convert and organize them, on computers, disks, servers and phones. Free and open source.

<p>
  <a href="#windows"><img src="https://img.shields.io/badge/Microsoft_Store-1D3557?style=for-the-badge&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0id2hpdGUiIGQ9Ik04IDdWNmE0IDQgMCAwIDEgOCAwdjFoNGwtMSAxNUg1TDQgN3ptMiAwaDRWNmEyIDIgMCAwIDAtNCAweiIvPjwvc3ZnPgo%3D" height="28" alt="Microsoft Store"/></a>
  <a href="#flatpak"><img src="https://img.shields.io/badge/Flatpak-1D3557?style=for-the-badge&logo=flatpak&logoColor=white" height="28" alt="Flatpak"/></a>
  <a href="#fedora-workstation"><img src="https://img.shields.io/badge/Fedora_COPR-1D3557?style=for-the-badge&logo=fedora&logoColor=white" height="28" alt="Fedora COPR"/></a>
  <a href="#appimage"><img src="https://img.shields.io/badge/AppImage-1D3557?style=for-the-badge&logo=linux&logoColor=white" height="28" alt="AppImage"/></a>
</p>

<img src="docs/screenshots/browse.gif" width="100%" alt="EyeCanSee in use: a folder of photos in the grid, the editor adding an arrow, a text and a box that covers a part, a photo in Save as with the original and the copy compared, three photos converted, a word searched in a PDF document, and a 3D model turned with the mouse">

Website: [eyecansee.app](https://eyecansee.app/)

## Features

### Photos

- [View](docs/help/en/viewer.md) them with zoom, in a [slideshow](docs/help/en/slideshow.md) and with their [details](docs/help/en/metadata.md), animated images, motion photos, 360° panoramas and multi-page TIFF files included.
- [Edit](docs/help/en/editor.md) them, also on servers and phones: crop, apply filters and add annotations.
- [Convert and resize](docs/help/en/convert.md) one or many, also into a PDF, keeping the metadata, and [rotate](docs/help/en/rotate.md) them.

![The image editor: a speech bubble, an ellipse, numbered steps, a text and a stamp on a photo](docs/screenshots/editor.png)

### Videos

- [Play](docs/help/en/video.md) videos and audio files, and save the frame shown as an image.
- [Convert](docs/help/en/convert-video.md) both with FFmpeg, videos on the graphics card.
- Rotate MP4, MOV, MKV and WebM videos by quarter turns, without encoding them again.

### 3D models and CAD drawings

- Turn [3D models](docs/help/en/model-3d.md) with the mouse, measure them, cut them with a section plane and convert them.
- Open [CAD drawings](docs/help/en/cad.md) with their layers, measure them, compare two versions one over the other and export them.

![A 3D model with its textures](docs/screenshots/model-3d.png)

### PDF documents

- [Read](docs/help/en/pdf.md) the pages one under another, copy and search the text, and turn the layers on and off.
- Rotate, move, remove or extract the pages.
- Print documents and images, one or many at once.

### Wherever your files are

- [Browse](docs/help/en/grid.md) folders, external disks, [SFTP, FTP and FTPS servers](docs/help/en/servers.md), cameras and Android phones the same way, with thumbnails, a details view and [bookmarks](docs/help/en/bookmarks.md), no import and no database.
- [Copy and move](docs/help/en/copy-move.md) files from one device to another, rename them, find the [duplicates](docs/help/en/duplicates.md) among photos, videos and audio files, and [delete](docs/help/en/delete.md), with a trash on every device.
- [Encrypt](docs/help/en/encrypt.md) files and folders with a password, in the open age format.
- Press F1 to open the illustrated guide at the page of what is on screen.

![The illustrated guide inside the program: its contents and the page about the image editor](docs/screenshots/guide.webp)

In full: [docs/features.md](docs/features.md). The guide: [English](docs/help/en/index.md), [Italiano](docs/help/it/index.md). Planned: [ROADMAP.md](ROADMAP.md).

## Download

### Windows

From the [Microsoft Store](https://apps.microsoft.com/detail/9PK1598MXLBK), which keeps it up to date; also as an installer or a zip, from Uptodown or FossHub, or with winget, Scoop and Chocolatey ([details](docs/download.md#windows)).

<a name="linux"></a>

### Flatpak

Any Linux distribution: open [eyecansee.flatpakref](https://flatpak.eyecansee.app/eyecansee.flatpakref) with your software center ([details](docs/download.md#flatpak)).

### Fedora Workstation

From the [COPR repository](https://copr.fedorainfracloud.org/coprs/iosonopiero/eyecansee/), with `dnf` ([details](docs/download.md#fedora-workstation)).

### AppImage

From the [latest release](https://github.com/IoSonoPiero/eyecansee/releases/latest) or [Portable Linux Apps](https://portable-linux-apps.github.io/en/app/eyecansee.html) ([details](docs/download.md#appimage)).

<a name="desktops"></a><a name="updates"></a>

The Windows installer, the zip and the AppImage update themselves and are signed with minisign: [updates](docs/download.md#updates), [checking the signatures](docs/download.md#checking-the-signatures). On Linux it is tested on GNOME, Cinnamon and KDE Plasma: [desktops](docs/download.md#desktops).

Small to download: the video engine, FFmpeg, the CAD engine, the PDF engine and, on Windows, the less common formats are add-ons, downloaded only if you need them.

## Formats

- **Images**: JPEG, PNG, WebP, GIF, BMP, TIFF, HEIC, AVIF, JPEG XL, SVG, PSD, Camera RAW and others.
- **3D models**: STL, 3MF, OBJ, PLY, glTF, FBX, IFC, STEP and others.
- **CAD drawings**: DWG, DXF and HP-GL.
- **PDF documents**, with an engine downloaded once.

[All the formats](docs/help/en/formats.md).

## About

I have worked in IT for over 25 years. I wrote software for banks, where a wrong figure is a real problem, and I designed from scratch management programs used every day by people who are not technical. I design and run Linux and Docker infrastructure in production: automated releases, tested backups, security. I worked for companies in the space and defence sectors, in closed, offline environments, where every change must be traced and tested before it goes in.

EyeCanSee is made with the same method. I decide what it does and how it behaves. Every version goes through thousands of automated tests on Linux and Windows and my trials on real devices; scheduled versions also go through a security audit of the code. Every release is signed, and nothing is released without my go-ahead.

Bug reports and suggestions are welcome in the [issues](https://github.com/IoSonoPiero/eyecansee/issues).

### Use of AI

EyeCanSee is developed with [Claude Code](https://claude.com/claude-code), Anthropic's coding agent. I decide what the program does and how it behaves, and nothing is released without my go-ahead. On my instructions the agent writes almost all of the code, the automated tests and the documentation, guide included, and almost every commit says so in its `Co-Authored-By` line. I check what the program does, and the code is checked by the tests and the audits described below.

- **By hand**: I try every new feature on Fedora and on Windows, on my own computers, disks, servers and phones, before the release that brings it. The [phones](docs/phones.md) and [servers](docs/servers.md) it was tried with are listed in their pages.
- **Automated tests**: more than 3,000 on Linux and more than 2,300 on Windows, run at every push to `main` together with Clippy (warnings are errors) and `cargo deny` (known vulnerabilities and licences), which also runs every Monday: see the [Actions](https://github.com/IoSonoPiero/eyecansee/actions). A defect that a test can reproduce gets its test first, which must fail before the fix.
- **Code audits**: since version 0.77.0, before each scheduled release separate AI agents, in sessions of their own, read the code area by area (ten areas today, one of them security) and report what they find, without changing anything. Every finding is written down and followed until it is closed, and a defect is fixed together with its test. The rule today: a security defect found by an audit is corrected before the release goes out. Each version's release notes say what was fixed, under **Security**.
- **Releases**: a stable version every second Monday; the code is frozen on the Thursday before, and from then on only corrections go in. Each one is built by GitHub Actions, which also installs and starts the Windows packages. The packages and the self-update are then tried in Linux and Windows virtual machines, and I sign every release with a key that is not on GitHub.

<a name="linux-fedora"></a><a name="windows-1"></a>

## Build

On Fedora and on Windows: [docs/build.md](docs/build.md).

## Built on

The phones are read with [mtp-rs](https://github.com/vdavid/mtp-rs), a pure Rust MTP library by vdavid.

## Translations

The interface is available in English and Italian. To add a language, see [CONTRIBUTING.md](CONTRIBUTING.md).

## Privacy

EyeCanSee collects no personal data. It connects only to GitHub (optional components, the update check in the copies installed from GitHub and, only if you say yes, the count of the copies in use: a small file, one for each version and kind of copy, read at most once a day), to the Microsoft Store (the update check of the Store version), to the servers you add and, when you ask, to OpenStreetMap: see [PRIVACY.md](PRIVACY.md).

## Elsewhere

<a href="https://alternativeto.net/software/eyecansee/about/?utm_source=badge&amp;utm_medium=referral"><img src="site/img/alternativeto-badge.svg" width="190" height="65" alt="EyeCanSee | AlternativeTo"></a>&nbsp;&nbsp;&nbsp;
<a href="https://appimage.github.io/EyeCanSee/"><img src="site/img/appimage-badge.svg" width="190" height="65" alt="EyeCanSee | AppImage catalog"></a>&nbsp;&nbsp;&nbsp;
<a href="https://portable-linux-apps.github.io/en/app/eyecansee.html"><img src="site/img/portable-linux-apps-badge.svg" width="190" height="65" alt="EyeCanSee | Portable Linux Apps"></a>&nbsp;&nbsp;&nbsp;
<a href="https://www.fosshub.com/EyeCanSee.html"><img src="site/img/fosshub-badge.svg" width="190" height="65" alt="EyeCanSee | FossHub"></a>

## License

EyeCanSee is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. It is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE: see [LICENSE](LICENSE).
