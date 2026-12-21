# Build

[EyeCanSee](../README.md)

## Linux (Fedora)

Rust 1.95 or later is needed: Fedora's packages (`rust`, `cargo`) are recent enough once the system is updated, or install it with [rustup](https://rustup.rs). Then the libraries and the build:

```bash
sudo dnf install git rust cargo   # leave out rust and cargo with rustup
sudo dnf install libheif-devel ImageMagick-devel clang-devel cmake nasm
git clone https://github.com/IoSonoPiero/eyecansee.git
cd eyecansee
cargo build --release
./target/release/eyecansee ~/Pictures
```

This is built and tested on Fedora. On other distributions the packages have other names.

`./install-linux.sh` builds and installs it for the current user (applications menu, "Open with"), without `sudo`. `./install-linux.sh --uninstall` removes it.

`tools/copr-build.sh` builds the source RPM from `eyecansee.spec` and sends it to COPR. `tools/build-appimage.sh` builds the AppImage in an Ubuntu 22.04 container (needs `podman`), with libheif, its decoders and ImageMagick compiled from source.

The tests:

```bash
cargo test
```

The tests of the videos need three more things, or they skip themselves: libmpv (`sudo dnf install mpv-libs`), an `ffmpeg` that has the `libx264` encoder (Fedora's own `ffmpeg-free` does not: the `ffmpeg` of [RPM Fusion](https://rpmfusion.org/Configuration) does), and a sound output, which a container or a remote session may lack. A test skipped this way prints a line with `SKIPPED` that says what is missing, and Cargo still counts it as passed.

## Windows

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

The less common formats (XCF, PSB, DPX, FITS and others) need the official ImageMagick build with its development files, and LLVM (libclang generates the bindings):

```powershell
winget install LLVM.LLVM
# ImageMagick-<version>-Q16-HDRI-x64-dll.exe from https://imagemagick.org/script/download.php#windows
# (tried with 7.1.2-37): below, write the name of the file you downloaded.
.\ImageMagick-<version>-Q16-HDRI-x64-dll.exe /SILENT /TASKS=install_devel /DIR="$env:USERPROFILE\ImageMagick"
```

Build and run (without `--features magick` the less common formats are left out and ImageMagick and LLVM are not needed; without `heif` HEIC and AVIF are left out too, and vcpkg is not needed; `pdf` and `print` are the PDF documents and printing, and need nothing more to build; `count` is the counting of the copies in use, with its question in the first-start window and its box in the Options: the project's packages have it (those on GitHub and in the Microsoft Store, the Flatpak and the Fedora package), a build without `--features count` does not):

```powershell
git clone https://github.com/IoSonoPiero/eyecansee.git
cd eyecansee
$env:VCPKG_ROOT = "$env:USERPROFILE\vcpkg"
$env:IMAGE_MAGICK_DIR = "$env:USERPROFILE\ImageMagick"
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
$env:EYECANSEE_MAGICK = $env:IMAGE_MAGICK_DIR   # where the exe in target\release loads ImageMagick from
cargo build --release --no-default-features --features heif,magick,pdf,print
.\target\release\eyecansee.exe $env:USERPROFILE\Pictures
```

The four variables hold only for that PowerShell window: set them again in a new one, or the build stops with an error about `pkg-config`. The first build takes about 10 minutes (measured with 12 cores and 12 GB of memory) and about 4.5 GB.

`cargo test` runs the tests, with the same variables set (about 15 GB in all). The tests of the videos skip themselves without libmpv and FFmpeg, and say so: the Windows job in [`ci.yml`](../.github/workflows/ci.yml) shows where to put them.
