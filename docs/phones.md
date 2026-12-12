# Phones

[EyeCanSee](../README.md)

![Opening a phone folder in EyeCanSee](screenshots/mtp-open.gif)

*Opening a folder of 400 files on an Android phone over USB (Fedora 44, cold caches): the file manager (gvfs) takes 9.3 s to list the names; EyeCanSee lists them in 0.07 s after a 0.5 s open and shows the first thumbnails within 0.8 s. Test images: public-domain photos, copied several times.*

| Model | System | Notes |
|---|---|---|
| POCO X7 Pro (Android 16, HyperOS 3) | Fedora 44, Windows | All features; the phone used for most of the testing |
| POCO X6 Pro (Android 16, HyperOS 3) | Fedora 44, Windows | All features |
| Samsung Galaxy A57 5G (Android 16, One UI 8.5) | Windows 11, Fedora 44 | Browsing, copying and video conversion on Windows; on Windows, after a driver error (`0x8007001f`) the phone has to be unplugged and plugged in again |
| Samsung Galaxy A56 5G (Android 16, One UI 8.5) | Fedora 44, Windows | Connection, listing and transfer tests of the MTP library |
| Samsung Galaxy Tab S11 5G (Android 16, One UI 8.5) | Fedora 44, Windows | Connection, listing and transfer tests of the MTP library |

Other Android phones open directly when mtp-rs supports them, otherwise through the file manager's mount, slower (see the guide: [English](help/en/index.md), [Italiano](help/it/index.md)). iPhones open through the file manager's mount only.

On Windows, Windows' own MTP driver can stall for minutes after a photo is taken or a file deleted on the phone: after 15 s EyeCanSee says so and explains what to do ([docs/phone-stall.en.md](phone-stall.en.md)).

## The MTP library

The phones are read with [mtp-rs](https://github.com/vdavid/mtp-rs), a pure Rust MTP library by vdavid. Working on EyeCanSee I contributed to it: dates on Windows ([#41](https://github.com/vdavid/mtp-rs/pull/41)), folder listings with `GetObjectPropList` ([#45](https://github.com/vdavid/mtp-rs/pull/45)) and sequential reads on Windows for fast copies ([#46](https://github.com/vdavid/mtp-rs/pull/46)); I tested the maintainer's mapping of Windows HRESULTs to MTP error codes ([#42](https://github.com/vdavid/mtp-rs/pull/42)), and device testing on a POCO X6 Pro found a cancel bug ([issue #43](https://github.com/vdavid/mtp-rs/issues/43)), fixed in mtp-rs 0.34.2. Copying a large file on Windows while browsing the phone made mtp-rs 0.38.0 read the file again from the start whenever another request came between two of its reads ([issue #61](https://github.com/vdavid/mtp-rs/issues/61)); the maintainer fixed it in mtp-rs 0.38.1 with partial reads, and a 1 GB video from a POCO X6 Pro, browsing the phone meanwhile, now copies in 46 s instead of 61 s. On the maintainer's phones, listing a folder with #45 went from 5.5 s to 0.40 s (Galaxy S23 Ultra, 3248 photos) and from 2.8 s to 0.24 s (Pixel 9 Pro XL, 274 photos).
