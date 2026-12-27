# EyeCanSee

**Photos, videos, 3D, CAD and PDFs: one program.**

A viewer and manager for photos, videos, 3D models, CAD drawings and PDFs, with an image editor, for Linux and Windows, written in Rust. It browses them on computers, disks, servers and phones, copies and moves them from one device to another, finds duplicate files, and converts images, videos, 3D models and drawings to other formats. The editor annotates images and covers private data in them. Free and open source.

<p>
  <a href="#windows"><img src="https://img.shields.io/badge/Microsoft_Store-1D3557?style=for-the-badge&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0id2hpdGUiIGQ9Ik04IDdWNmE0IDQgMCAwIDEgOCAwdjFoNGwtMSAxNUg1TDQgN3ptMiAwaDRWNmEyIDIgMCAwIDAtNCAweiIvPjwvc3ZnPgo%3D" height="28" alt="Microsoft Store"/></a>
  <a href="#flatpak"><img src="https://img.shields.io/badge/Flatpak-1D3557?style=for-the-badge&logo=flatpak&logoColor=white" height="28" alt="Flatpak"/></a>
  <a href="#fedora-workstation"><img src="https://img.shields.io/badge/Fedora_COPR-1D3557?style=for-the-badge&logo=fedora&logoColor=white" height="28" alt="Fedora COPR"/></a>
  <a href="#appimage"><img src="https://img.shields.io/badge/AppImage-1D3557?style=for-the-badge&logo=linux&logoColor=white" height="28" alt="AppImage"/></a>
</p>

<img src="docs/screenshots/browse.gif" width="100%" alt="EyeCanSee in use: a folder of photos in the grid, a photo opened and zoomed in, the editor adding an arrow, a text and a box that covers a part, three photos converted, and a 3D model turned with the mouse">

Website: [eyecansee.app](https://eyecansee.app/)

It is under active development. This page lists only what works now: new features arrive step by step, each one only when it is ready and tested.

- No import and no database: you open a folder and the photos are there.
- Folders, disks, SFTP and FTP servers and Android phones are browsed the same way.
- Opens modern and camera formats: HEIC, AVIF, JPEG XL, Camera RAW, PSD and videos.
- Small to download: the video engine, FFmpeg, the CAD engine, the PDF engine and, on Windows, the less common formats are add-ons, downloaded only if you need them.
- Photo and video conversion, on the graphics card when it can.
- An image editor to annotate images and cover private data, also on phones and servers.
- By default, Delete goes to a trash on every device, and a copy or a save that fails is made to leave nothing half-written.
- An illustrated guide inside the program: F1 opens the page of what is on screen.
- Signed releases that update themselves. Before each scheduled release, AI agents audit the code.

## Download

### Windows

From the [Microsoft Store](https://apps.microsoft.com/detail/9PK1598MXLBK), which keeps it up to date; also as an installer or a zip, from Uptodown, or with Scoop and Chocolatey ([details](docs/download.md#windows)).

<a name="linux"></a>

### Flatpak

Any Linux distribution: open [eyecansee.flatpakref](https://flatpak.eyecansee.app/eyecansee.flatpakref) with your software center ([details](docs/download.md#flatpak)).

### Fedora Workstation

From the [COPR repository](https://copr.fedorainfracloud.org/coprs/iosonopiero/eyecansee/), with `dnf` ([details](docs/download.md#fedora-workstation)).

### AppImage

From the [latest release](https://github.com/IoSonoPiero/eyecansee/releases/latest) ([details](docs/download.md#appimage)).

<a name="desktops"></a><a name="updates"></a>

The Windows installer, the zip and the AppImage update themselves and are signed with minisign: [updates](docs/download.md#updates), [checking the signatures](docs/download.md#checking-the-signatures). On Linux it is tested on GNOME, Cinnamon and KDE Plasma: [desktops](docs/download.md#desktops).

## What it does today

- **[Browsing](docs/help/en/grid.md)** of folders, external disks, servers, cameras and Android phones, with thumbnails, a details view and [bookmarks](docs/help/en/bookmarks.md).
- **[Viewer](docs/help/en/viewer.md)** with zoom, animated images, motion photos, 360° panoramas, multi-page TIFF files, [photo details](docs/help/en/metadata.md) and a [slideshow](docs/help/en/slideshow.md).
- **[File management](docs/help/en/copy-move.md)**: copy and move, also from one device to another, rename and delete, with a [trash](docs/help/en/delete.md).
- **[Videos](docs/help/en/video.md)**: thumbnails in the grid, playback in the viewer, the frame shown saved as an image; audio files are played too.
- **[Duplicates](docs/help/en/duplicates.md)**: identical photos, videos and audio files found on any device.
- **[Image editor](docs/help/en/editor.md)**: annotations, solid boxes over private data, filters, crop, rotation, resizing.
- **[Rotating](docs/help/en/rotate.md)** of images, without loss where the format allows it, and of videos.
- **[3D models](docs/help/en/model-3d.md)** turned, measured, cut with a section plane and converted.
- **[CAD drawings](docs/help/en/cad.md)** with their layers, measured, compared and exported.
- **[PDF documents](docs/help/en/pdf.md)**: pages, text to copy and search, layers; pages rotated, moved, removed or extracted. PDFs and images can be printed.
- **[Converting and resizing](docs/help/en/convert.md)** of images, one or many, also into a PDF, keeping the metadata.
- **[Video conversion](docs/help/en/convert-video.md)** with FFmpeg, also of audio files.
- **[Servers](docs/help/en/servers.md)**: SFTP, FTP and FTPS.

In full: [docs/features.md](docs/features.md). The guide: [English](docs/help/en/index.md), [Italiano](docs/help/it/index.md). Planned: [ROADMAP.md](ROADMAP.md).

![The image editor: a speech bubble, an ellipse, numbered steps, a text and a stamp on a photo](docs/screenshots/editor.png)

![A 3D model with its textures](docs/screenshots/model-3d.png)

![The illustrated guide inside the program: its contents and the page about the image editor](docs/screenshots/guide.webp)

### Formats

- **Images**: JPEG, PNG, WebP, GIF, BMP, TIFF, HEIC, AVIF, JPEG XL, SVG, PSD, Camera RAW and others.
- **3D models**: STL, 3MF, OBJ, PLY, glTF, FBX, IFC, STEP and others.
- **CAD drawings**: DWG, DXF and HP-GL.
- **PDF documents**, with an engine downloaded once.

[All the formats](docs/help/en/formats.md) and [files to try them](docs/features.md#formats).

## How EyeCanSee handles your files

- **By default, Delete goes to a trash.** On the computer it is the system trash. On phones and servers, on Windows also on USB sticks, memory cards and network drives, and on Linux on network folders opened through the file manager, it is a `.EyeCanSee-trash` folder next to the files, and EyeCanSee restores from it. The confirmation button says what happens: **Move to trash**, or **Delete** when it is for good.
- **A copy or a move does not replace a file without asking.** When the name is already there, EyeCanSee asks what to do: replace (merge, for a folder), skip or keep both.
- **A copy or a save that fails is made to leave nothing half-written.** The file being written is removed, and a file it was replacing stays until the new one is whole. A device unplugged, or EyeCanSee closed by force, in the middle of a file can leave part of it behind.
- **A move takes away only what was copied.** A file that could not be copied stays where it was.
- **The editor does not change the original unless you ask.** **Save copy** writes a new file next to it, and conversions write new files too.
- **In the duplicates, at least one copy of every group always stays.**

Each of these rules has its automated tests. The details are in the guide: [Deleting and the trash](docs/help/en/delete.md), [Copying and moving](docs/help/en/copy-move.md), [Saving an edited image](docs/help/en/editor-save.md), [Converting and resizing images](docs/help/en/convert.md), [Finding duplicates](docs/help/en/duplicates.md).

The cases where a rule does not hold yet are listed in the [known limitations](ROADMAP.md#known-limitations).

<a name="servers"></a><a name="phones"></a>

## Devices

What it was tried with: [servers](docs/servers.md) and [phones](docs/phones.md).

## About

I have worked in IT for over 25 years. I wrote software for banks, where a wrong figure is a real problem, and I designed from scratch management programs used every day by people who are not technical. I design and run Linux and Docker infrastructure in production: automated releases, tested backups, security. I worked for companies in the space and defence sectors, in closed, offline environments, where every change must be traced and tested before it goes in.

I needed a photo and video viewer that just opens, without importing or cataloguing anything, and that treats folders, disks, servers and the phone the same way, on both Linux and Windows, so I started thinking about something of my own.

EyeCanSee is made with the same method. I decide what it does and how it behaves, and the code is written by an AI agent under my direction. Every version goes through thousands of automated tests on Linux and Windows and my trials on real devices; scheduled versions also go through a security audit of the code. Every release is signed, and nothing is released without my go-ahead.

Bug reports and suggestions are welcome in the [issues](https://github.com/IoSonoPiero/eyecansee/issues).

### Use of AI

EyeCanSee is developed with [Claude Code](https://claude.com/claude-code), Anthropic's coding agent. I decide what the program does and how it behaves, and nothing is released without my go-ahead. On my instructions the agent writes almost all of the code, the automated tests and the documentation, guide included, and almost every commit says so in its `Co-Authored-By` line. I check what the program does, and the code is checked by the tests and the audits described below.

- **By hand**: I try every new feature on Fedora and on Windows, on my own computers, disks, servers and phones, before the release that brings it. The [phones](docs/phones.md) and [servers](docs/servers.md) it was tried with are listed in their pages.
- **Automated tests**: more than 3,000 on Linux and more than 2,300 on Windows, run at every push to `main` together with Clippy (warnings are errors) and `cargo deny` (known vulnerabilities and licences), which also runs every Monday: see the [Actions](https://github.com/IoSonoPiero/eyecansee/actions). A defect that a test can reproduce gets its test first, which must fail before the fix.
- **Code audits**: since version 0.77.0, before each scheduled release separate AI agents, in sessions of their own, read the code area by area (ten areas today, one of them security) and report what they find, without changing anything. Every finding is written down and followed until it is closed, and a defect is fixed together with its test. The rule today: a security defect found by an audit is corrected before the release goes out. Each version's release notes say what was fixed, under **Security**; the whole method is in [SECURITY.md](SECURITY.md).
- **Releases**: a stable version every second Monday; the code is frozen on the Thursday before, and from then on only corrections go in. Each one is built by GitHub Actions, which also installs and starts the Windows packages. The packages and the self-update are then tried in Linux and Windows virtual machines, and I sign every release with a key that is not on GitHub.
- **Known limits**: the guide says what is known not to work ([Known limits](docs/help/en/limits.md)), and so does the [roadmap](ROADMAP.md#known-limitations).

## Why another image and video manager?

EyeCanSee does not do heavy photo retouching or catalogues. What it does is browse, view, convert, annotate and clean up photos and videos on whatever device they are on, the computer, an external disk, a server or a phone, without a database to build first: you open a folder and the photos are there. It works the same way on Linux and Windows, and it is open source. On Linux it talks to the phone directly over USB, so a folder with hundreds of photos that took minutes through the file manager opens in seconds.

<a name="linux-fedora"></a><a name="windows-1"></a>

## Build

On Fedora and on Windows: [docs/build.md](docs/build.md).

## Built on

The phones are read with [mtp-rs](https://github.com/vdavid/mtp-rs), a pure Rust MTP library by vdavid, to which I contributed ([details](docs/phones.md#the-mtp-library)).

## Translations

The interface is available in English and Italian. To add a language, see [CONTRIBUTING.md](CONTRIBUTING.md).

## Privacy

EyeCanSee collects no personal data. It connects only to GitHub (optional components, the update check in the copies installed from GitHub and, only if you say yes, the count of the copies in use: a small file, one for each version and kind of copy, read at most once a day), to the Microsoft Store (the update check of the Store version), to the servers you add and, when you ask, to OpenStreetMap: see [PRIVACY.md](PRIVACY.md).

## Elsewhere

<a href="https://alternativeto.net/software/eyecansee/about/?utm_source=badge&amp;utm_medium=referral"><img src="site/img/alternativeto-badge.svg" width="244" height="83" alt="EyeCanSee | AlternativeTo"></a>&nbsp;&nbsp;&nbsp;
<a href="https://appimage.github.io/EyeCanSee/"><img src="site/img/appimage-badge.svg" width="244" height="83" alt="EyeCanSee | AppImage catalog"></a>&nbsp;&nbsp;&nbsp;
<a href="https://portable-linux-apps.github.io/en/app/eyecansee.html"><img src="site/img/portable-linux-apps-badge.svg" width="244" height="83" alt="EyeCanSee | Portable Linux Apps"></a>

## Articles and reviews

- [EyeCanSee il visualizzatore multimediale open source per Linux](https://www.linuxeasy.org/eyecansee-il-visualizzatore-multimediale-open-source-per-linux/), Linux Easy, by Roberto Ferramosca, in Italian, 26 November 2026.
- Review by embrace909 in the image viewer comparison thread on forum.ru-board.com, in Russian, 14 November 2026 ([post](https://forum.ru-board.com/topic.cgi?forum=5&topic=14959&start=1900#11)).

## License

EyeCanSee is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. It is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE: see [LICENSE](LICENSE). Keep a backup of the files you care about.

## Trademarks

All product and company names mentioned here (Windows, Microsoft Store, Android, AutoCAD, DWG, Lightroom and the others) are trademarks of their respective owners. EyeCanSee is an independent project, not affiliated with, sponsored or endorsed by any of them.
