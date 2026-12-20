# Roadmap

This page lists what is being worked on and what is decided. It has no dates and promises no version: we do not know when each feature will be ready. What each version brings is in its [release notes](https://github.com/IoSonoPiero/eyecansee/releases).

Everything else is an open idea or request: an [open issue with the enhancement label](https://github.com/IoSonoPiero/eyecansee/issues?q=is%3Aissue+is%3Aopen+label%3Aenhancement+sort%3Areactions-%2B1-desc), here sorted by votes. Vote for the ones you want with a 👍 reaction, or open an issue to ask for something new.

## Planned

Decided, not started yet. The order of the list means nothing.

- Encrypting and decrypting files and folders with a password, in the age format that opens also without EyeCanSee ([#19](https://github.com/IoSonoPiero/eyecansee/issues/19)).
- Edit, turn, save and convert TIFF files with several pages ([#439](https://github.com/IoSonoPiero/eyecansee/issues/439)).
- Save images as PDF, one per page ([#22](https://github.com/IoSonoPiero/eyecansee/issues/22)).

## Known limitations

- Windows: a file owned by another account (for example created as administrator) and replaced with Paste > Replace gets the current user as owner. Its content is right; files owned by the user are not affected ([#93](https://github.com/IoSonoPiero/eyecansee/issues/93)).
- A photo saved from a 10-bit or HDR HEIC (such as an iPhone HDR photo) becomes an 8-bit photo without HDR and loses the auxiliary images, such as the HDR gain map and the depth map.
- Converted Camera RAW photos do not keep the maker note, the camera maker's own data ([#41](https://github.com/IoSonoPiero/eyecansee/issues/41)).
- GIMP files (XCF) keep only their colour profile when converted: GIMP stores EXIF, XMP and IPTC as text of its own, which ImageMagick does not read ([#42](https://github.com/IoSonoPiero/eyecansee/issues/42)).
- Windows: after a photo is taken or a file is deleted on the phone, the Windows MTP driver can stop answering for a few minutes. See [docs/phone-stall.en.md](docs/phone-stall.en.md) ([#36](https://github.com/IoSonoPiero/eyecansee/issues/36)).
- Xiaomi phones: photos deleted from the Xiaomi Gallery go to the Gallery's own private trash, which EyeCanSee cannot see ([#39](https://github.com/IoSonoPiero/eyecansee/issues/39)).

## Not planned

- Blender .blend files: their layout changes with every Blender version. Export the model from Blender to glTF, FBX or OBJ, which EyeCanSee opens ([#352](https://github.com/IoSonoPiero/eyecansee/issues/352)).
- AI upscaling (Real-ESRGAN and similar): the models are large and their licenses vary. It could come back as an optional download if there is demand.
- Flathub: the Flatpak comes from EyeCanSee's own repository, signed by the developer (https://flatpak.eyecansee.app). Publishing it on Flathub may be considered later.
