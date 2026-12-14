# Roadmap

This page lists what is being worked on and what is decided. It has no dates and promises no version: we do not know when each feature will be ready. What each version brings is in its [release notes](https://github.com/IoSonoPiero/eyecansee/releases).

Everything else is an open idea or request: an [open issue with the enhancement label](https://github.com/IoSonoPiero/eyecansee/issues?q=is%3Aissue+is%3Aopen+label%3Aenhancement+sort%3Areactions-%2B1-desc), here sorted by votes. Vote for the ones you want with a 👍 reaction, or open an issue to ask for something new.

## In progress

Being finished and tested:

- Save photos as HEIC, with the FFmpeg add-on that EyeCanSee downloads on request (no HEVC encoder in EyeCanSee's packages) ([#388](https://github.com/IoSonoPiero/eyecansee/issues/388)).
- Windows: a smaller download, with ImageMagick downloaded on request as "Additional formats" only when a file needs it ([#389](https://github.com/IoSonoPiero/eyecansee/issues/389)).
- Drag and drop to copy and move ([#362](https://github.com/IoSonoPiero/eyecansee/issues/362)).
- On Windows and on Linux with Wayland, drag files from the grid to other applications, such as a file manager or a slicer: the files are copied, and only files on this computer can be dragged out ([#382](https://github.com/IoSonoPiero/eyecansee/issues/382)).
- Video: subtitles, with a choice of the track ([#193](https://github.com/IoSonoPiero/eyecansee/issues/193)).
- Video: a fuller player bar with the time left, the end time, jumps of 10 and 30 seconds, chapters, playback speed and a full screen button ([#374](https://github.com/IoSonoPiero/eyecansee/issues/374)).
- A file of a server or a phone opened again comes from a copy on this computer when it has not changed; the space for the copies chosen in the Options ([#357](https://github.com/IoSonoPiero/eyecansee/issues/357)).
- Grid: type the first letters of a name to jump to that file or folder ([#350](https://github.com/IoSonoPiero/eyecansee/issues/350)).
- Bookmarks in the left panel, as well as in the menu and the toolbar ([#351](https://github.com/IoSonoPiero/eyecansee/issues/351)).
- Image editor: the tools in a column on the left, which can be detached and moved over the picture ([#423](https://github.com/IoSonoPiero/eyecansee/issues/423)).
- Menus: the menu bar opened from the keyboard (Alt, F10, Alt + letter), as in other desktop apps ([#322](https://github.com/IoSonoPiero/eyecansee/issues/322)).
- Windows: EyeCanSee in Default apps with all its formats, a button to open that page, and "Open with EyeCanSee" in the right-click menu ([#325](https://github.com/IoSonoPiero/eyecansee/issues/325)).
- Undo the last move or copy of files between folders on this computer's disks, with Ctrl+Z or the Edit menu ([#377](https://github.com/IoSonoPiero/eyecansee/issues/377)).
- Take single files out of a copy or a cut, or drop the copy altogether, without selecting the others again ([#384](https://github.com/IoSonoPiero/eyecansee/issues/384)).
- Address bar: the rest of a folder name being typed, shown in grey; Tab completes it ([#380](https://github.com/IoSonoPiero/eyecansee/issues/380)).
- Folder tree: Tab and Shift + Tab leave it in one press, the arrows move inside it ([#386](https://github.com/IoSonoPiero/eyecansee/issues/386)).
- Yellow labels and status lines: only the names in bold, the values in regular weight ([#383](https://github.com/IoSonoPiero/eyecansee/issues/383)).
- New window: more than one EyeCanSee window at the same time ([#130](https://github.com/IoSonoPiero/eyecansee/issues/130)).
- PDF documents in the grid and in the viewer, with a PDF engine downloaded on request ([#396](https://github.com/IoSonoPiero/eyecansee/issues/396)): text to select, copy and search ([#425](https://github.com/IoSonoPiero/eyecansee/issues/425), [#427](https://github.com/IoSonoPiero/eyecansee/issues/427)), a strip of small pages ([#426](https://github.com/IoSonoPiero/eyecansee/issues/426)) and layers ([#428](https://github.com/IoSonoPiero/eyecansee/issues/428)).
- Print images and PDF documents ([#385](https://github.com/IoSonoPiero/eyecansee/issues/385)).
- Counting the copies in use, only if the user says yes ([#443](https://github.com/IoSonoPiero/eyecansee/issues/443)).

## Planned

Decided, not started yet. The order of the list means nothing.

- Encrypting and decrypting files and folders with a password, in the age format that opens also without EyeCanSee ([#19](https://github.com/IoSonoPiero/eyecansee/issues/19)).
- Edit, turn, save and convert TIFF files with several pages ([#439](https://github.com/IoSonoPiero/eyecansee/issues/439)).
- Save images as PDF, one per page ([#22](https://github.com/IoSonoPiero/eyecansee/issues/22)).

## Known limitations

- Windows: when the Recycle Bin is turned off for a disk, **Move to trash** deletes the file for good, without saying so. Corrected on main, for the next release ([#432](https://github.com/IoSonoPiero/eyecansee/issues/432)).
- Windows: a file reached through a link or a folder mount on C: that leads to a network share or a USB stick is deleted for good, although the button says Move to trash. Corrected on main, for the next release.
- Trash folders (phones, servers, and USB sticks and network drives on Windows): a file deleted in the few seconds while an emptied trash folder is being removed can go with it. Corrected on main, for the next release ([#391](https://github.com/IoSonoPiero/eyecansee/issues/391)).
- FTP: on servers that list a link to a folder as a real folder, deleting a folder for good (emptying a trash, deleting without the trash, the end of a move) can also delete the files the link leads to, if the server refuses a second listing. Corrected on main, for the next release ([#392](https://github.com/IoSonoPiero/eyecansee/issues/392)).
- FTP: pasting onto a server that does not tell capitals apart, a name that differs only in capitals from one there is not taken for the same name, so EyeCanSee does not ask, and the file there is written over. Corrected on main, for the next release ([#433](https://github.com/IoSonoPiero/eyecansee/issues/433)).
- Renaming an item to a name that differs only in capitals from another item there gives no warning, and where capitals do not count the other item can be lost; Restore with Replace, in the same case, can end in an error. Corrected on main, for the next release ([#434](https://github.com/IoSonoPiero/eyecansee/issues/434)).
- A file whose name says another format can be saved over as something else: a TIFF with several pages or an animated image named, for example, `scan.jpg` keeps only its first picture; a photo with a video or a depth map inside loses it; a photo named as a video, for example `photo.mp4`, becomes a video when rotated ([#440](https://github.com/IoSonoPiero/eyecansee/issues/440)).
- Rotating an MP4 or MOV video can lose or damage the extra data that some cameras record next to picture and sound, without saying so; picture, sound and subtitles are kept ([#441](https://github.com/IoSonoPiero/eyecansee/issues/441)).
- Windows: a file owned by another account (for example created as administrator) and replaced with Paste > Replace gets the current user as owner. Its content is right; files owned by the user are not affected ([#93](https://github.com/IoSonoPiero/eyecansee/issues/93)).
- A photo saved from a 10-bit or HDR HEIC (such as an iPhone HDR photo) becomes an 8-bit photo without HDR and loses the auxiliary images, such as the HDR gain map and the depth map.
- Converted Camera RAW photos do not keep the maker note, the camera maker's own data ([#41](https://github.com/IoSonoPiero/eyecansee/issues/41)).
- GIMP files (XCF) keep only their colour profile when converted: GIMP stores EXIF, XMP and IPTC as text of its own, which ImageMagick does not read ([#42](https://github.com/IoSonoPiero/eyecansee/issues/42)).
- Windows: after a photo is taken or a file is deleted on the phone, the Windows MTP driver can stop answering for a few minutes. See [docs/phone-stall.en.md](docs/phone-stall.en.md) ([#36](https://github.com/IoSonoPiero/eyecansee/issues/36)).
- Xiaomi phones: photos deleted from the Xiaomi Gallery go to the Gallery's own private trash, which EyeCanSee cannot see ([#39](https://github.com/IoSonoPiero/eyecansee/issues/39)).
- Windows: if the connection to the phone breaks while Windows still sees the phone, after Try again the open folder keeps saying the phone was disconnected until EyeCanSee is restarted. The file is saved anyway. Corrected on main, for the next release ([#40](https://github.com/IoSonoPiero/eyecansee/issues/40)).
- Windows, Microsoft Store copy: the buttons that open EyeCanSee's log folder, or the folder of an edited image that could not be saved to a phone or a server, open Documents instead. The image is not lost: **Try again** saves it. Corrected on main, for the next release.

## Not planned

- Blender .blend files: their layout changes with every Blender version. Export the model from Blender to glTF, FBX or OBJ, which EyeCanSee opens ([#352](https://github.com/IoSonoPiero/eyecansee/issues/352)).
- AI upscaling (Real-ESRGAN and similar): the models are large and their licenses vary. It could come back as an optional download if there is demand.
- Flathub: the Flatpak comes from EyeCanSee's own repository, signed by the developer (https://flatpak.eyecansee.app). Publishing it on Flathub may be considered later.
