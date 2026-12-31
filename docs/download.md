# Download

[EyeCanSee](../README.md)

## Windows

<a href="https://apps.microsoft.com/detail/9PK1598MXLBK"><img src="https://get.microsoft.com/images/en-us%20dark.svg" width="200" alt="Download from the Microsoft Store"/></a>

The recommended way: the [Microsoft Store](https://apps.microsoft.com/detail/9PK1598MXLBK). The package is signed by Microsoft, so Windows shows no SmartScreen warning, and the Store keeps it up to date. EyeCanSee also asks the Store whether a newer version is out and offers to open its page there; Options can turn this off, as in the other copies.

As an alternative, from the [latest release](https://github.com/IoSonoPiero/eyecansee/releases/latest), either run the installer (`-setup.exe`: Start menu entry, optional desktop shortcut, EyeCanSee in Default apps and in "Open with" for images, videos, 3D models, CAD drawings and PDFs, without changing your default programs, removal from Settings, no administrator rights needed) or download the zip, extract the whole folder anywhere and run `eyecansee.exe` (it needs the files next to it). These files are not signed with a Windows certificate, so Windows may warn you the first time: click **More info**, then **Run anyway**. They update themselves (see [Updates](#updates)).

To remove the zip copy, close EyeCanSee and delete its folder. The settings and saved servers are in `%APPDATA%\eyecansee`; the thumbnails, the add-ons, the edited images waiting to be sent to a phone or a server (`edits`) and the files recovered from an interrupted copy (`recovered`) are in `%LOCALAPPDATA%\eyecansee`. Delete these two folders too, unless you also use the installed copy, which shares them.

With [winget](https://learn.microsoft.com/windows/package-manager/winget/), from a terminal; the package runs the release's installer for your user, checked with its SHA-256:

```pwsh
winget install --id IoSonoPiero.EyeCanSee -e
```

Update it with `winget upgrade --id IoSonoPiero.EyeCanSee -e`.

With [Scoop](https://scoop.sh), from the developer's own bucket, which installs the same zip as the release, checked with its SHA-256:

```pwsh
scoop bucket add iosonopiero https://github.com/IoSonoPiero/scoop-bucket
scoop install iosonopiero/eyecansee
```

Update it with `scoop update eyecansee`: EyeCanSee recognises a copy installed by Scoop and leaves its updates to Scoop.

With [Chocolatey](https://community.chocolatey.org/packages/eyecansee), from a terminal opened as administrator; the package runs the release's installer for all users, checked with its SHA-256:

```pwsh
choco install eyecansee
```

Update it with `choco upgrade eyecansee`.

On [Uptodown](https://eyecansee.en.uptodown.com/windows) you get the same installer as the release, which then updates itself.

On [FossHub](https://www.fosshub.com/EyeCanSee.html) you find the links to the release files.

However it is installed, EyeCanSee downloads its add-ons only when you ask for them: the video engine, FFmpeg, the CAD engine, the PDF engine (7.0 MB) and the less common image formats.

## Linux

### Flatpak

Any distribution, Fedora Atomic included. EyeCanSee has its own Flatpak repository, signed by the developer (key `11F7D1A7D8D356D2FDE8AC47D54E92F7B64C427D`). Open [eyecansee.flatpakref](https://flatpak.eyecansee.app/eyecansee.flatpakref) with your software center, or in a terminal:

```bash
flatpak install https://flatpak.eyecansee.app/eyecansee.flatpakref
```

The runtime it needs comes from Flathub, added for you if it is missing. Updates come with `flatpak update` or your software center. Flatpak not set up? Follow [the guide for your distribution](https://flathub.org/setup) first. More on the [Flatpak page](https://flatpak.eyecansee.app/).

Tried on Fedora Workstation, Fedora Silverblue, Fedora KDE, Linux Mint and Kubuntu 24.04.

- **H.264 and HEVC** video conversion needs `org.freedesktop.Platform.codecs-extra`, which Flatpak installs with the runtime; AV1, VP9 and the audio formats work without it.
- **Separate settings**: the Flatpak has its own settings, so the list of servers starts empty and is apart from the AppImage's and the Fedora package's. Trusted SSH server keys (`~/.ssh/known_hosts`) are shared.

### Fedora Workstation

Fedora 43 and later: install it from the [COPR repository](https://copr.fedorainfracloud.org/coprs/iosonopiero/eyecansee/), and updates arrive with the system ones through `dnf`:
```bash
sudo dnf copr enable iosonopiero/eyecansee
sudo dnf install eyecansee
```
HEIC photos also need `libheif-freeworld` from [RPM Fusion](https://rpmfusion.org/), which `dnf` installs by itself if RPM Fusion is enabled.

### AppImage

For the other distributions.

Download the `.AppImage` file from the [latest release](https://github.com/IoSonoPiero/eyecansee/releases/latest), make it executable (`chmod +x EyeCanSee-*.AppImage`, or Properties → "Allow executing file as program" in the file manager) and run it. Nothing else to install: videos use the system's libmpv if there is one that plays H.264 and HEVC, otherwise EyeCanSee offers to download its video engine (11.5 MB) the first time a video is opened. PDF documents need a PDF engine (6.9 MB), downloaded once, when you ask for it. It needs a distribution from 2022 or later (glibc 2.35).

To have it in the applications menu (and in "Open with" for images and videos), open the AppImage with [Gear Lever](https://flathub.org/apps/it.mijorus.gearlever), available from the software centre of most distributions, and let it move the file into its folder and add it to the menu. For PDFs, tick **Open PDF documents with EyeCanSee** in **Options > PDF**. EyeCanSee keeps updating itself there.

It is also on [Portable Linux Apps](https://portable-linux-apps.github.io/en/app/eyecansee.html). With [AppMan](https://github.com/ivan-hc/AM), the version of AM that works without root: `appman -i eyecansee` downloads the AppImage of the latest release and adds it to the applications menu. Update it with `appman -u eyecansee`, remove it with `appman -r eyecansee`.

### Desktops

On Linux it is tested on GNOME, Cinnamon (Linux Mint) and KDE Plasma 5 and 6.

## Updates

The Microsoft Store version is updated by the Store, on Fedora updates come from `dnf` (from `rpm-ostree` on Fedora Atomic, where the package is layered), and the Flatpak is updated by `flatpak update` or your software center. The copy installed with Scoop is updated by `scoop update eyecansee`. The Windows installer, the zip and the AppImage update themselves: at startup EyeCanSee checks the latest release on GitHub in the background, downloads the new version, checks its SHA-256 and its signature, and offers to install it with one click. Only files signed with the developer's [minisign](https://jedisct1.github.io/minisign/) key are installed. The check can be turned off in Options.

## Checking the signatures

The installer, the zip, the AppImage and its `.zsync` file of every release have their minisign signature next to them (`.minisig`); the Flatpak is signed in its own repository. To check a file you downloaded by hand (the same works for the Windows installer and zip):

```bash
minisign -Vm EyeCanSee-<version>-x86_64.AppImage -P RWRgiMFmEPRN5JASovMqT3NdY1Ui/mhebEzDTdsmKDiXno3K/9B4/biD
```

The trusted comment it prints names the file and the version it was signed for.
