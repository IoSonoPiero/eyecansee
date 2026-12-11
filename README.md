# EyeCanSee

A viewer and manager for photos, videos, 3D models and CAD drawings, with an image editor, for Linux and Windows, written in Rust. It browses them on computers, disks, servers and phones, copies and moves them from one device to another, finds duplicate copies and converts them to other formats. The editor annotates images and covers private data in them. Free and open source.

<p>
  <a href="#windows"><img src="https://img.shields.io/badge/Microsoft_Store-1D3557?style=for-the-badge&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0id2hpdGUiIGQ9Ik04IDdWNmE0IDQgMCAwIDEgOCAwdjFoNGwtMSAxNUg1TDQgN3ptMiAwaDRWNmEyIDIgMCAwIDAtNCAweiIvPjwvc3ZnPgo%3D" height="28" alt="Microsoft Store"/></a>
  <a href="#flatpak"><img src="https://img.shields.io/badge/Flatpak-1D3557?style=for-the-badge&logo=flatpak&logoColor=white" height="28" alt="Flatpak"/></a>
  <a href="#fedora-workstation"><img src="https://img.shields.io/badge/Fedora_COPR-1D3557?style=for-the-badge&logo=fedora&logoColor=white" height="28" alt="Fedora COPR"/></a>
  <a href="#appimage"><img src="https://img.shields.io/badge/AppImage-1D3557?style=for-the-badge&logo=linux&logoColor=white" height="28" alt="AppImage"/></a>
</p>

Website: [eyecansee.app](https://eyecansee.app/)

It is under active development. This page lists only what works now: new features arrive step by step, each one only when it is ready and tested.

- No import and no database: you open a folder and the photos are there.
- Folders, disks, SFTP and FTP servers and Android phones are browsed the same way.
- Opens modern and camera formats: HEIC, AVIF, JPEG XL, Camera RAW, PSD and videos.
- Photo and video conversion, on the graphics card when it can.
- An image editor to annotate images and cover private data, also on phones and servers.
- By default, Delete goes to a trash on every device, and a copy or a save that fails is made to leave nothing half-written.
- An illustrated guide inside the program: F1 opens the page of what is on screen.
- Signed releases that update themselves. Before each scheduled release, AI agents audit the code.

<img src="docs/screenshots/browse.gif" width="100%" alt="EyeCanSee in use: a folder of photos in the grid, a photo opened and zoomed in, the editor adding an arrow, a text and a box that covers a part, three photos converted, and a 3D model turned with the mouse">

![The grid: thumbnails of a folder, with the devices and the folder tree on the left](docs/screenshots/grid.png)

![The image editor: a speech bubble, an ellipse, numbered steps, a text and a stamp on a photo](docs/screenshots/editor.png)

![The illustrated guide inside the program: its contents and the page about the image editor](docs/screenshots/guide.webp)

![A 3D model with its textures](docs/screenshots/model-3d.png)

<details>
<summary>More screenshots</summary>

![The viewer](docs/screenshots/viewer.png)

![A DWG drawing with layers and dimensions](docs/screenshots/cad-drawing.png)

![Folders, two servers and a phone side by side in the left panel](docs/screenshots/devices.png)

![Save as, the original and the result side by side](docs/screenshots/convert.png)

![Converting videos, on the graphics card when it can](docs/screenshots/video-convert.png)

![Rotating and cropping](docs/screenshots/rotate.png)

![The server manager, with a master password for the saved servers](docs/screenshots/servers.png)

![The Bookmarks menu: folders, a disk and a server saved by name, opened with one click](docs/screenshots/bookmarks.webp)

</details>

## About

I have been using computers since MS-DOS 3.22 and have worked in IT for over twenty years, mostly with Linux servers, Docker and networks. I have not written code for years. I needed a photo and video viewer that just opens, without importing or cataloguing anything, and that treats folders, disks, servers and the phone the same way, on both Linux and Windows, so I started thinking about something of my own.

Bug reports and suggestions are welcome in the [issues](https://github.com/IoSonoPiero/eyecansee/issues).

### Use of AI

Almost all of EyeCanSee is written by generative AI. [Claude Code](https://claude.com/claude-code), Anthropic's coding agent, writes the code, the automated tests and the documentation, guide included, on my instructions, and almost every commit says so in its `Co-Authored-By` line. I decide what the program does and how it behaves, and nothing is released without my go-ahead. I check what the program does, and the code is checked by the tests and the audits described below.

- **By hand**: I try every new feature on Fedora and on Windows, on my own computers, disks, servers and phones, before the release that brings it. The [phones](#phones) and [servers](#servers) it was tried with are listed below.
- **Automated tests**: more than 2,500 on Linux and about 2,000 on Windows, run at every push to `main` together with Clippy (warnings are errors) and `cargo deny` (known vulnerabilities and licences), which also runs every Monday: see the [Actions](https://github.com/IoSonoPiero/eyecansee/actions). A defect that a test can reproduce gets its test first, which must fail before the fix.
- **Code audits**: since version 0.77.0, before each scheduled release separate AI agents, in sessions of their own, read the code area by area (ten areas today, one of them security) and report what they find, without changing anything. Every finding is written down and followed until it is closed, and a defect is fixed together with its test. A security defect found by an audit is fixed before the release goes out. Each version's release notes say what was fixed, under **Security**; the whole method is in [SECURITY.md](SECURITY.md).
- **Releases**: a stable version every second Monday; the code is frozen on the Thursday before, and from then on only corrections go in. Each one is built by GitHub Actions, which also installs and starts the Windows packages. The packages and the self-update are then tried in Linux and Windows virtual machines, and I sign every release with a key that is not on GitHub.
- **Known limits**: the guide says what is known not to work ([Known limits](docs/help/en/limits.md)), and so does the [roadmap](ROADMAP.md#known-limitations).

## How EyeCanSee handles your files

- **By default, Delete goes to a trash.** On the computer it is the system trash. On phones and servers, on Windows also on USB sticks, memory cards and network drives, and on Linux on network folders opened through the file manager, it is a `.EyeCanSee-trash` folder next to the files, and EyeCanSee restores from it. The confirmation button says what happens: **Move to trash**, or **Delete** when it is for good.
- **A copy or a move does not replace a file without asking.** When the name is already there, EyeCanSee asks what to do: replace (merge, for a folder), skip or keep both.
- **A copy or a save that fails is made to leave nothing half-written.** The file being written is removed, and a file it was replacing stays until the new one is whole. A device unplugged, or EyeCanSee closed by force, in the middle of a file can leave part of it behind.
- **A move takes away only what was copied.** A file that could not be copied stays where it was.
- **The editor does not change the original unless you ask.** **Save copy** writes a new file next to it, and conversions write new files too.
- **In the duplicates, at least one copy of every group always stays.**

Each of these rules has its automated tests. The details are in the guide: [Deleting and the trash](docs/help/en/delete.md), [Copying and moving](docs/help/en/copy-move.md), [Saving an edited image](docs/help/en/editor-save.md), [Converting and resizing images](docs/help/en/convert.md), [Finding duplicates](docs/help/en/duplicates.md).

The cases where a rule does not hold yet are listed in the [known limitations](ROADMAP.md#known-limitations).

## Why another image and video manager?

EyeCanSee does not do heavy photo retouching or catalogues. What it does is browse, view, convert, annotate and clean up photos and videos on whatever device they are on, the computer, an external disk, a server or a phone, without a database to build first: you open a folder and the photos are there. It works the same way on Linux and Windows, and it is open source. On Linux it talks to the phone directly over USB, so a folder with hundreds of photos that took minutes through the file manager opens in seconds.

## What it does today

What is being worked on and what is planned, without dates, is in [ROADMAP.md](ROADMAP.md); other ideas and requests are [open issues](https://github.com/IoSonoPiero/eyecansee/issues?q=is%3Aissue+is%3Aopen+label%3Aenhancement+sort%3Areactions-%2B1-desc) that anyone can vote for.

- **Browsing** of folders on the computer, external disks (also USB sticks, SD cards and dashcams that connect as a USB disk), Android phones and cameras (opened directly over USB) and network folders the system has already connected (on Linux the shares mounted as folders, on Windows the mapped drives and the shares opened lately by their address, listed in the left panel), with cached thumbnails; pictures, 3D models and drawings opened from phones and servers are kept on the computer, within a space you choose, and opened again from there while they have not changed; folders on the computer and on phones update by themselves when files change. Sorting by name, date, size or type; images and videos shown together or apart; typing a name jumps to it, and a filter shows only the names that match (also with `*`); bookmarks, in the side panel and in the menus, to jump between folders, phones, disks and servers; "Open with" from the file manager, for images and videos, shows the file in the window used last, or in a new window while every window is editing an image; more windows side by side, each with its own grid, viewer and editor, to copy from one picture into another. On Linux the phone opens directly over USB, in seconds.
- **Viewer** with zoom (mouse wheel, keys, a typed percentage or a slider, also smaller than the window) and preloading, so the next image is usually ready, animated GIF, WebP and PNG images played, the pages of TIFF files turned, the video of motion photos played, 360° panoramas from drones, phones and 360° cameras shown from the inside, and you look around by dragging, photo details such as camera, exposure, date, location, title, keywords and rating (also from the `.xmp` files Lightroom, darktable and digiKam keep beside photos, which follow their photo when it is copied, moved, renamed or deleted), the image shown (or a video's frame) copied to the clipboard at its full size, to paste it into another program, and a full-screen slideshow with fades.
- **File management**: copy and move (also from one device to another, with the keyboard or by dragging onto a folder, and, on Windows and on Linux with Wayland, by dragging files from the computer into other programs, always as a copy; the last move or copy between folders of the computer can be undone), create folders, rename and delete, also several items at once, with a trash on every device to restore or empty. A copy or a save that fails, for example on a full disk, is made to leave no half-written file, and a file being replaced stays as it was until the new one is complete; on the computer's disks the file replaced then goes to the trash, and undoing the paste brings it back.
- **Videos**: thumbnails in the grid, playback with audio, volume control, speed and chapters in the viewer, subtitles (tracks of the file or subtitle files beside it) and the choice of the audio language, the frame shown saved as a picture with the video's camera, date and place, and their details (date, length, format, location from phones), on the computer, external disks and phones (with the system's libmpv on Linux when it plays H.264 and HEVC, otherwise a video engine downloaded the first time a video is opened, as always on Windows). Audio files are shown and played too, with their cover when they have one.
- **Duplicates**: finds identical photos, videos and audio files in a folder and its subfolders, on any device, and deletes the copies you choose, always keeping at least one.
- **Image editor**: arrows and lines (also curved), rectangles, ellipses, freehand, highlighter, spotlight, text (also along a curve), speech bubbles, numbered steps, stamps, a magnifier, solid boxes to cover private data (nothing of what they cover is left in the saved picture; the photo's details, such as the place where it was taken, are a separate choice when you save), filters (blur, pixelate, sharpen, black and white, sepia, brightness, contrast), a selection to copy, cut and paste (a pasted piece can be rotated, flipped and resized), crop and rotation by any angle, resizing (what is drawn follows the image), an eyedropper, undo and redo. Everything stays an object to move, resize, rotate, copy, duplicate or delete until saving, also into another image. It saves a copy next to the original, or overwrites the original (which goes to a trash), keeping the metadata (or, at your choice, all but the GPS position, or none), also on phones and servers, and you choose which of the two Ctrl+S does and whether the editor stays open after saving; the result can also be copied to the clipboard, and an image copied in another program opened from it. Formats EyeCanSee does not write back in the editor (HEIC, RAW, JPEG XL, PSD) are saved as JPEG or PNG.
- **Rotating**: flips and quarter turns on one or many images at once, saved over the original without loss where the format allows it, and quarter turns of MP4, MOV, MKV and WebM videos without encoding them again.
- **3D models**: STL, 3MF, OBJ, PLY (also point clouds), glTF, FBX, Collada, 3DS, OFF, AMF, VRML, X3D and IFC (building models), and STEP, IGES and BREP from mechanical CAD programs (with a CAD engine downloaded on first use), in the grid and in the viewer with their colours and textures, turned, moved and zoomed with the mouse or the keys, measured (size, surface, volume, distances), cut with a section plane, drawn by the graphics card, saved as an image just as they are shown, or converted to glTF or OBJ (with their textures and materials), PLY or STL.
- **CAD drawings**: DWG and DXF from AutoCAD and other CAD programs, with their layers (turned on and off in the viewer), blocks, dimensions and texts, their number and title block data under the thumbnails and in the details panel, measured (distances with snap, areas, angles), two versions compared one over the other, and HP-GL plot files, sharp at any zoom, and exported as images, SVG, or DWG ↔ DXF, many at once.
- **Save as…** in another format (JPEG, PNG, WebP, AVIF, HEIC through FFmpeg, TIFF and others) and in another folder, also on another device, with every option of each format, the original and the result side by side, and the file size before you save; the metadata are kept, or all but the place where the photo was taken, or none but the colour profile.
- **Converting and resizing many files at once**: format, turn, size and filter for a whole selection of images and videos, into new files next to the originals, in a subfolder or in another folder, also on another device.
- **Resizing many photos in one click** from the right-click menu or Tools (small, medium, large or half size, presets you can change in Options): copies next to the originals, in their own format, with their metadata.
- **Video conversion** with FFmpeg (the system's, or downloaded once: 64.2 MB on Windows, 67.8 MB on Linux): MP4, MKV, WebM, MOV, AVI and GIF with H.264, HEVC, AV1, VP9 and other codecs, turned and resized, on the graphics card when it can (NVIDIA, Intel, AMD, VA-API), or copied as they are without re-encoding; the audio can also be taken out of a video, or extracted into files of its own, without re-encoding; audio files are converted to MP3, AAC, Opus, FLAC, WAV or Ogg Vorbis, many at once, keeping their tags and cover; the metadata go into the new file, including a dashcam's GPS position and speeds (`gps.sqlite` on the card) and a DJI drone's position (`.SRT`), so the copy keeps them away from the card. Details in [docs/video-formats.md](docs/video-formats.md).
- **Servers**: SFTP, FTP and FTPS, on Linux and Windows, browsed like any folder (thumbnails, viewer, videos, copy and move to and from any other device, rename, trash). A server manager keeps the servers you use, with password or SSH key, in the left panel next to the disks, in a file that a master password can encrypt; a server opened from **Open location** is added to it with **Save and open**. SFTP downloads come close to FileZilla's speed, and videos play from a server without stutter, even in 4K, when the connection is fast enough. Tested on a Synology NAS, a Hetzner Storage Box and Linux servers.
- English and Italian, light and dark theme, an illustrated guide built in: F1 opens the page of what is on screen, with search across every page; the menu bar also opens from the keyboard (Alt, F10 or Alt + a letter).

### Formats

- JPEG, PNG, WebP, GIF, BMP, TIFF, HEIC, AVIF, JPEG XL, SVG, and less common ones such as PSD, JPEG 2000, PCX, DDS and OpenRaster.
- Further rare formats through ImageMagick (XCF, PSB, DPX, FITS and others; on Windows downloaded on first use).
- 3D models: STL, 3MF, OBJ, PLY, glTF, FBX, Collada, 3DS, OFF, AMF, VRML, X3D, IFC, STEP, IGES and BREP; CAD drawings: DWG, DXF and HP-GL.
- Camera RAW files: CR2, CR3, NEF, ARW, RAF, ORF, RW2, DNG and others (tested with real files from Canon, Nikon, Sony, Fujifilm, Olympus, Panasonic and Google cameras, and a Samsung Galaxy phone).

All the formats it opens and saves, on Linux and Windows: [Supported formats](docs/help/en/formats.md). Sample files to try them, including real HEIC and Camera RAW photos: [download the test files](https://github.com/IoSonoPiero/eyecansee/releases/download/test-files/EyeCanSee-test-files.zip) (zip, 138 MB), and for 3D models and CAD drawings [the 3D and CAD test files](https://github.com/IoSonoPiero/eyecansee/releases/download/test-files/EyeCanSee-test-files-3d-cad.zip) (zip, 46 MB); sources and licences in the [release page](https://github.com/IoSonoPiero/eyecansee/releases/tag/test-files) and in each zip.

Every feature, key and known limit is described in the guide, which the program also shows with F1: [English](docs/help/en/index.md), [Italiano](docs/help/it/index.md).

## Phones

![Opening a phone folder in EyeCanSee](docs/screenshots/mtp-open.gif)

*Opening a folder of 400 files on an Android phone over USB (Fedora 44, cold caches): the file manager (gvfs) takes 9.3 s to list the names; EyeCanSee lists them in 0.07 s after a 0.5 s open and shows the first thumbnails within 0.8 s. Test images: public-domain photos, copied several times.*

| Model | System | Notes |
|---|---|---|
| POCO X7 Pro (Android 16, HyperOS 3) | Fedora 44, Windows | All features; the phone used for most of the testing |
| POCO X6 Pro (Android 16, HyperOS 3) | Fedora 44, Windows | All features |
| Samsung Galaxy A57 5G (Android 16, One UI 8.5) | Windows 11, Fedora 44 | Browsing, copying and video conversion on Windows; on Windows, after a driver error (`0x8007001f`) the phone has to be unplugged and plugged in again |
| Samsung Galaxy A56 5G (Android 16, One UI 8.5) | Fedora 44, Windows | Connection, listing and transfer tests of the MTP library |
| Samsung Galaxy Tab S11 5G (Android 16, One UI 8.5) | Fedora 44, Windows | Connection, listing and transfer tests of the MTP library |

Other Android phones open directly when mtp-rs supports them, otherwise through the file manager's mount, slower (see the guide: [English](docs/help/en/index.md), [Italiano](docs/help/it/index.md)). iPhones open through the file manager's mount only.

On Windows, Windows' own MTP driver can stall for minutes after a photo is taken or a file deleted on the phone: after 15 s EyeCanSee says so and explains what to do ([docs/phone-stall.en.md](docs/phone-stall.en.md)).

## Servers

| Server | Protocols | Systems | Notes |
|---|---|---|---|
| Synology DS725+ | FTP, FTPS, SFTP | Linux, Windows | FTPS with the NAS's own certificate, SFTP with password |
| Hetzner Storage Box | FTP, FTPS, SFTP | Linux, Windows | FTP and FTPS over IPv6, SFTP on ports 22 and 23 |
| Linux servers (Ubuntu, Fedora) | SFTP | Linux, Windows | SFTP with key |
| Rebex and Wing FTP public test servers | FTP, FTPS, SFTP | Linux | Read only |

No SMB, WebDAV or cloud services for now. FTPS on servers that want the data connection to resume the TLS session is a known limit, in the [roadmap](ROADMAP.md).

## Download

### Windows

<a href="https://apps.microsoft.com/detail/9PK1598MXLBK"><img src="https://get.microsoft.com/images/en-us%20dark.svg" width="200" alt="Download from the Microsoft Store"/></a>

The recommended way: the [Microsoft Store](https://apps.microsoft.com/detail/9PK1598MXLBK). The package is signed by Microsoft, so Windows shows no SmartScreen warning, and the Store keeps it up to date. EyeCanSee also asks the Store whether a newer version is out and offers to open its page there; Options can turn this off, as in the other copies.

As an alternative, from the [latest release](https://github.com/IoSonoPiero/eyecansee/releases/latest), either run the installer (`-setup.exe`: Start menu entry, optional desktop shortcut, EyeCanSee in Default apps and in "Open with" for every type it opens, removal from Settings, no administrator rights needed) or download the zip, extract the whole folder anywhere and run `eyecansee.exe` (it needs the files next to it). These files are not signed with a Windows certificate, so Windows may warn you the first time: click **More info**, then **Run anyway**. They update themselves (see [Updates](#updates)).

With [Scoop](https://scoop.sh), from the developer's own bucket, which installs the same zip as the release, checked with its SHA-256:

```pwsh
scoop bucket add iosonopiero https://github.com/IoSonoPiero/scoop-bucket
scoop install iosonopiero/eyecansee
```

Update it with `scoop update eyecansee`.

With [Chocolatey](https://community.chocolatey.org/packages/eyecansee), from a terminal opened as administrator; the package runs the release's installer for all users, checked with its SHA-256:

```pwsh
choco install eyecansee
```

Update it with `choco upgrade eyecansee`. Each new version reaches Chocolatey after its moderators approve it, so it can come some days after the release.

### Linux

#### Flatpak

Any distribution, Fedora Atomic included. EyeCanSee has its own Flatpak repository, signed by the developer (key `11F7D1A7D8D356D2FDE8AC47D54E92F7B64C427D`); it is not on Flathub. Open [eyecansee.flatpakref](https://flatpak.eyecansee.app/eyecansee.flatpakref) with your software center, or in a terminal:

```bash
flatpak install https://flatpak.eyecansee.app/eyecansee.flatpakref
```

The runtime it needs comes from Flathub, added for you if it is missing. Updates come with `flatpak update` or your software center. Flatpak not set up yet? Follow [the guide for your distribution](https://flathub.org/setup) first. More on the [Flatpak page](https://flatpak.eyecansee.app/).

Tried on Fedora Workstation, Fedora Silverblue, Fedora KDE, Linux Mint and Kubuntu 24.04; not yet on Ubuntu with GNOME and its App Center.

- **H.264 and HEVC** video conversion needs `org.freedesktop.Platform.codecs-extra`, which Flatpak installs with the runtime; AV1, VP9 and the audio formats work without it.
- **Separate settings**: the Flatpak has its own settings, so the list of servers starts empty and is apart from the AppImage's and the Fedora package's. Trusted SSH server keys (`~/.ssh/known_hosts`) are shared.

#### Fedora Workstation

Fedora 43 and later: install it from the [COPR repository](https://copr.fedorainfracloud.org/coprs/iosonopiero/eyecansee/), and updates arrive with the system ones through `dnf`:
```bash
sudo dnf copr enable iosonopiero/eyecansee
sudo dnf install eyecansee
```
HEIC photos also need `libheif-freeworld` from [RPM Fusion](https://rpmfusion.org/), which `dnf` installs by itself if RPM Fusion is enabled.

#### AppImage

For the other distributions.

Download the `.AppImage` file from the [latest release](https://github.com/IoSonoPiero/eyecansee/releases/latest), make it executable (`chmod +x EyeCanSee-*.AppImage`, or Properties → "Allow executing file as program" in the file manager) and run it. Nothing else to install: videos use the system's libmpv if there is one that plays H.264 and HEVC, otherwise EyeCanSee offers to download its video engine (11.5 MB) the first time a video is opened. It needs a distribution from 2022 or later (glibc 2.35).

To have it in the applications menu (and in "Open with" for images and videos), open the AppImage with [Gear Lever](https://flathub.org/apps/it.mijorus.gearlever), available from the software centre of most distributions, and let it move the file into its folder and add it to the menu. EyeCanSee keeps updating itself there.

The installer, the zip, the AppImage and its `.zsync` file of every release have their minisign signature next to them (`.minisig`); the Flatpak is signed in its own repository. To check a file you downloaded by hand (the same works for the Windows installer and zip):

```bash
minisign -Vm EyeCanSee-<version>-x86_64.AppImage -P RWRgiMFmEPRN5JASovMqT3NdY1Ui/mhebEzDTdsmKDiXno3K/9B4/biD
```

The trusted comment it prints names the file and the version it was signed for.

#### Desktops

On Linux it is tested on GNOME, Cinnamon (Linux Mint) and KDE Plasma 5 and 6. Other desktops that use gvfs for phones (Xfce, MATE) should work the same way, but they have not been tried. On KDE, opening a phone asks first: KDE holds it in its kiod service, and closing that service also makes KDE forget the passwords of network folders open in Dolphin.

### Updates

The Microsoft Store version is updated by the Store, on Fedora updates come from `dnf` (from `rpm-ostree` on Fedora Atomic, where the package is layered), and the Flatpak is updated by `flatpak update` or your software center. The Windows installer, the zip and the AppImage update themselves: at startup EyeCanSee checks the latest release on GitHub in the background, downloads the new version, checks its SHA-256 and its signature, and offers to install it with one click. Only files signed with the developer's [minisign](https://jedisct1.github.io/minisign/) key are installed; the key is not on GitHub, so whoever could upload files to a release could not ship an update. The check can be turned off in Options.

## Build

### Linux (Fedora)

```bash
sudo dnf install libheif-devel ImageMagick-devel clang-devel cmake nasm
cargo build --release
./target/release/eyecansee ~/Pictures
```

`./install-linux.sh` builds and installs it for the current user (applications menu, "Open with"), without `sudo`. `./install-linux.sh --uninstall` removes it.

`tools/copr-build.sh` builds the source RPM from `eyecansee.spec` and sends it to COPR. `tools/build-appimage.sh` builds the AppImage in an Ubuntu 22.04 container (needs `podman`), with libheif, its decoders and ImageMagick compiled from source.

### Windows

In PowerShell, once:

```powershell
winget install --id Git.Git -e
winget install --id Rustlang.Rustup -e
winget install --id Kitware.CMake -e
winget install --id NASM.NASM -e
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

Then open a new PowerShell window (so that `PATH` is reloaded) and check that every tool answers:

```powershell
git --version; cargo --version; cmake --version; nasm -v
```

If `nasm` is not found, add its folder to `PATH` for the current user and open a new window. The folder depends on the NASM installer: look for `nasm.exe` in `%LOCALAPPDATA%\bin\NASM` or `C:\Program Files\NASM`. For example:

```powershell
[Environment]::SetEnvironmentVariable("Path", [Environment]::GetEnvironmentVariable("Path", "User") + ";$env:LOCALAPPDATA\bin\NASM", "User")
```

HEIC and AVIF need libheif, built once with [vcpkg](https://vcpkg.io) (a few minutes):

```powershell
git clone https://github.com/microsoft/vcpkg.git $env:USERPROFILE\vcpkg
& $env:USERPROFILE\vcpkg\bootstrap-vcpkg.bat -disableMetrics
& $env:USERPROFILE\vcpkg\vcpkg.exe install "libheif[core,libde265,dav1d]:x64-windows-static"
```

The rare formats (XCF, PSB, DPX, FITS and others) need the official ImageMagick build with its development files, and LLVM (libclang generates the bindings):

```powershell
winget install LLVM.LLVM
# ImageMagick-<version>-Q16-HDRI-x64-dll.exe from https://imagemagick.org/script/download.php#windows
.\ImageMagick-7.1.2-36-Q16-HDRI-x64-dll.exe /SILENT /TASKS=install_devel /DIR="$env:USERPROFILE\ImageMagick"
```

Build and run (without `--features magick` the rare formats are left out and ImageMagick and LLVM are not needed; without `heif` HEIC and AVIF are left out too, and vcpkg is not needed):

```powershell
git clone https://github.com/IoSonoPiero/eyecansee.git
cd eyecansee
$env:VCPKG_ROOT = "$env:USERPROFILE\vcpkg"
$env:IMAGE_MAGICK_DIR = "$env:USERPROFILE\ImageMagick"
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
$env:EYECANSEE_MAGICK = $env:IMAGE_MAGICK_DIR   # where the exe in target\release loads ImageMagick from
cargo build --release --no-default-features --features heif,magick
.\target\release\eyecansee.exe $env:USERPROFILE\Pictures
```

## Built on

The phones are read with [mtp-rs](https://github.com/vdavid/mtp-rs), a pure Rust MTP library by vdavid. Working on EyeCanSee I contributed to it: dates on Windows ([#41](https://github.com/vdavid/mtp-rs/pull/41)), folder listings with `GetObjectPropList` ([#45](https://github.com/vdavid/mtp-rs/pull/45)) and sequential reads on Windows for fast copies ([#46](https://github.com/vdavid/mtp-rs/pull/46)); I tested the maintainer's mapping of Windows HRESULTs to MTP error codes ([#42](https://github.com/vdavid/mtp-rs/pull/42)), and device testing on a POCO X6 Pro found a cancel bug ([issue #43](https://github.com/vdavid/mtp-rs/issues/43)), fixed in mtp-rs 0.34.2. Copying a large file on Windows while browsing the phone made mtp-rs 0.38.0 read the file again from the start whenever another request came between two of its reads ([issue #61](https://github.com/vdavid/mtp-rs/issues/61)); the maintainer fixed it in mtp-rs 0.38.1 with partial reads, and a 1 GB video from a POCO X6 Pro, browsing the phone meanwhile, now copies in 46 s instead of 61 s. On the maintainer's phones, listing a folder with #45 went from 5.5 s to 0.40 s (Galaxy S23 Ultra, 3248 photos) and from 2.8 s to 0.24 s (Pixel 9 Pro XL, 274 photos).

## Translations

The interface is available in English and Italian. To add a language, see [CONTRIBUTING.md](CONTRIBUTING.md).

## Privacy

EyeCanSee collects no data. It connects only to GitHub (optional components and, in the copies installed from GitHub, the update check), to the Microsoft Store (the update check of the Store version), to the servers you add and, when you ask, to OpenStreetMap: see [PRIVACY.md](PRIVACY.md).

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
