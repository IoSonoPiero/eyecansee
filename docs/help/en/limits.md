# Known limits

What EyeCanSee does not do yet, or does only in part.

## Images

- Images larger than 8192 pixels per side are shown reduced; the status bar still shows their real size. SVG drawings are drawn at 2048 pixels on their long side, without the images they take from other files (those inside the drawing are shown).
- Images larger than about 537 million pixels (width × height) do not open, nor GIMP files (XCF) whose layers add up to more: the viewer says their size. A real photo of 300 megapixels opens.
- An image that needs more than half of the computer's memory gets no thumbnail. The viewer, Save as and the editor open it only with **Open anyway**, a choice that holds until EyeCanSee is closed (see [Viewing images](viewer.md)). Convert and Resize leave it out and say so in their summary. Saving a rotation over the original (**Save**, see [Rotating and flipping](rotate.md)) asks the same, or leaves it out when done from the grid; a JPEG rotated without losing quality is not decoded, so it is never asked about.
- HDR images (EXR, HDR, PFM) are shown without tone mapping and may look overexposed.
- AVIF sequences show only their first frame in the viewer (animated GIF, PNG and WebP are played).
- For a Photoshop file, the viewer shows only the merged image, not its layers.
- Ultra HDR photos are shown as normal photos, even on a screen that supports HDR ([#124](https://github.com/IoSonoPiero/eyecansee/issues/124)).
- EyeCanSee saves a photo from a 10-bit or HDR HEIC (such as an iPhone HDR photo) as an 8-bit photo without HDR: the auxiliary images, such as the gain map and the depth map, are lost.
- EyeCanSee cannot save JPEG XL files, and saves HEIC only through FFmpeg (the system's or the one it downloads once): see [Supported formats](formats.md).
- EyeCanSee saves an SVG edited in the image editor as a PNG ([#56](https://github.com/IoSonoPiero/eyecansee/issues/56)).
- Converted Camera RAW photos do not keep the maker note, the camera maker's own data.
- EyeCanSee keeps only the colour profile of a GIMP file (XCF) it converts: GIMP stores EXIF, XMP and IPTC in a form of its own, which is not read.
- A TIFF with the name of a RAW photo (for example `.nef` or `.dng`) is treated as a RAW: Save does not write over it, and rotating from the grid skips it.
- Sigma X3F files (Foveon sensors) do not open.
- Phase One P40+ files open at full size only where ImageMagick can read them (the Fedora package); in the AppImage and the Flatpak they show their small preview.
- A Canon CR3 or CRM file from a camera `rawler` does not know yet does not open, on any system: these files are never handed to ImageMagick. Going by the camera lists, this leaves out the photos of the EOS R1 and the EOS Ra, and the CRM files of most cameras (not tried with real files).
- A picture compressed whole with gzip or bzip2 does not open, whatever its name: ImageMagick is not given compressed files either. Unpack it first. SVGZ drawings open.
- Sony DSC-F828 files (SRF) open with a strong cyan cast: the camera has a four-colour sensor.
- **Copying an image to the clipboard**: in an X11 session an image larger than about 16 MB (as PNG) cannot go on the clipboard, and EyeCanSee says so; save it with **Save as…** and open the file in the other program. On Wayland and on Windows there is no such limit, except for copies made in the editor on GNOME: there other programs receive at most about 16 MB, and a larger copy pastes only in EyeCanSee. On Linux the image stays on the clipboard after EyeCanSee is closed only if the desktop keeps a copy of it (GNOME does). On Wayland the image goes on the clipboard only while the EyeCanSee window is in front. Wait for **Image copied** in the status bar before switching to the other program: if you switch earlier, you paste there what was already on the clipboard, and the image arrives only when you come back to EyeCanSee, in place of anything you copied in the meantime.
- Below 100%, a picture with a regular pattern of lines two or more pixels wide can show stripes at some zooms (lines two pixels wide between 40% and 48%), as with any Lanczos-3 resize; lines one pixel wide come out an even grey.

## Videos

- EyeCanSee draws video frames with the processor: at 4K and 60 frames per second a slow computer may drop frames ([#17](https://github.com/IoSonoPiero/eyecansee/issues/17)).
- **Copy without audio** and **Convert…** do not bring every track of the video into the new file: what is left out is written in [Converting videos](convert-video.md).
- EyeCanSee does not carry the data track of Parrot drones into a converted video or a copy without audio.

## Browsing

- Hidden files and folders (whose name starts with a dot, or on Windows with the "hidden" attribute) are not shown. A hidden folder you open yourself (from the address bar, for example) appears in the folder tree while you are inside it.
- A file or folder whose name is not valid UTF-8 (on Linux, for example one made by an old program or copied from an old disk) is shown with � in place of the characters that cannot be read, but it cannot be opened, copied or converted: rename it in the file manager.
- Changes made on a server by other programs are seen only after **F5**.
- **Touch screens**: dragging a finger on the grid does not move files and does not scroll yet. Scroll with the bar on the right; move files with the mouse or with Cut and Paste.

## Phones

- On Windows, right after you take a photo or delete a file on the phone, Windows' own driver can stop talking to the phone for about six minutes. Unplugging the cable and plugging it in again frees it at once. More in [Windows stops talking to the phone](https://github.com/IoSonoPiero/eyecansee/blob/main/docs/phone-stall.en.md).
- On GNOME, if EyeCanSee is killed while it reads a phone, the phone can leave file transfer mode: choose **File transfer** again on the phone.
- Sometimes a phone does not answer a request for a long time (seen on Windows, deleting files just created). The status bar says so, with the seconds and the file, and EyeCanSee carries on by itself as soon as the phone answers.
- While a phone writes a large file, its folders and thumbnails wait until the write ends; the status bar says so while that phone is open (see [Android phones](phone.md)).
- A phone opened through the file manager's connection is slower than the direct one: in folders with hundreds of files about one thumbnail per second.
- Photos deleted from the Xiaomi Gallery go to the Gallery's own private trash, which EyeCanSee cannot see.

## Disks and servers

- On Linux, on **NTFS** disks (for example an external disk also used with Windows) the Files app cannot restore from the trash, not even files it deleted itself. The files are still in the trash and can be restored from a terminal: `gio trash --list` shows what is there, `gio trash --restore "<trash:/// address from that line>"` puts it back.
- In a folder where new files cannot be created, EyeCanSee writes over the file itself: if it is forced to close or the power goes off in that moment, the file can be damaged.
- On Windows, CDs and DVDs do not appear in the panel: open them with **File > Open address…**.
- On Linux, encrypted USB disks and ZFS disks have no row in the panel: open them from the folder tree or the address bar.
- Copying from a phone or a server: an item whose name no file can have here (a name with `/`, `\`, `..`, a drive such as `C:` or control characters, which would lead out of the folder it is pasted into) is left out, and the copy ends with a message that names it (the first ten, then how many more; ![Copy the message](icon://copy) copies every name). A moved folder that holds such an item stays where it was: its files are copied, not moved, and the message says so. The same happens to a name that ends with a space, also when copying from a disk of the computer. On Windows the same happens to a name Windows cannot write, which a phone or a server allows: one with `:` or one of `< > " | ? *`, one ending in a dot or a space, or a name Windows keeps for its devices, such as `CON`, `NUL` or `COM1`, also with an extension (`NUL.jpg`).
- FTPS: a server that wants the data connection to resume the TLS session of the control connection may never send the data.
- SFTP: ProxyJump and ProxyCommand of `~/.ssh/config` are not supported.
- A **Save as…**, a conversion or an export cut off by a forced close can leave, on FTP servers and in folders opened through the file manager (gvfs), a cut-short file under its real name.
- On an FTP server that does not list hidden files, after **Close anyway** the original can stay hidden on the server: its name starts with a dot and ends with `.eyecansee-old`.
- If EyeCanSee is forced to close, or a phone is unplugged, between a photo copied with **Keep both** and its `.xmp` file, doing the copy again does not bring the two together. No photo is lost.
- If EyeCanSee is forced to close between a photo pasted with **Replace** and its `.xmp` file, the new photo has the old `.xmp` file next to it until you do the copy again.
- On a few unusual disks (some FUSE file systems without hard links), if EyeCanSee is forced to close at the very moment a new file gets its name, an empty file can stay under that name. The whole file is next to it, hidden: its name starts with a dot and contains `.eyecansee-paste-`. Rename it to get it back.
- Copying a folder from a server: on FTP a link to a folder is left out, as FTP does not say where it leads; on SFTP it is copied only when it leads outside the folders already copied, never to the folder itself, to a folder above or to one inside. In a move a link left out stays where it was, with the folders that hold it. At the end of the copy a message says how many links were left out, and names them (see [Copying and moving](copy-move.md)).
- On an FTP server whose lists of files do not tell a link to a folder from a folder (lists without the lines "." and "..", from a server other than vsftpd, pyftpdlib, SFTPGo, which Hetzner Storage Boxes use, or the FTP server of Synology NAS devices; one of them is the FTP server of Windows, IIS): **Delete for good** of a folder and **Empty the trash…** stop at the first folder that cannot be checked, and a folder moved to another device is copied but stays on the server; the end of the move says how many files were copied but not moved, and names the empty folders that stayed. The message says the name of the folder. Deleting there could empty the folder a link leads to. **Find duplicates…** does not search the subfolders that cannot be checked, and says how many. On such a server a copy of a folder also brings the files of the folders its links lead to.
- Some FTP servers (ProFTPD with `ShowSymlinks off`) leave a broken link, one that leads nowhere, out of their lists of files. **Empty the trash…** cannot delete it there: it deletes everything else, and the message says the name of the folder that stayed in the trash.
- On FTP a name with a space at its start, or a link whose name holds " -> ", could be mixed up with another name in the lists of files: **Delete for good** and **Empty the trash…** stop at the folder that holds it, deleting nothing there, and a folder with such a name, moved to another device, stays on the server. The message says the name.

## 3D models and CAD drawings

- **3D models**: there is only one light and no surroundings are reflected, so metals look less shiny than they are. In Collada, 3DS, 3MF, VRML and X3D only the base colour and its image are used. glTF 1.0 and VRML 1.0 files are not opened. Animations are not played: models show in their rest pose. Texts in VRML and X3D use a system font. A compressed model (3MF, zipped AMF and Collada, `.wrz`, `.x3dz`, compressed glTF) that unpacks to more than 100 times its size (past its first 16 MB), or to more than 2 GB in all, does not open: real models compress 5 to 10 times. A model that places the same parts so many times that reading it would take too long does not open either, and EyeCanSee says so.
- **CAD drawings** are seen from above: 3D solids are not drawn, viewports show the model from above and cut to their rectangle, hatches too dense to see show as a light fill, a line type too fine at the current zoom is drawn continuous, texts whose SHX font is not found use a system font, and an image attached to the drawing whose file is not next to it shows as a frame with a cross.

## PDF documents

- Of a PDF only the pages can be changed: rotated, moved, removed, copied into a new file (**Edit pages…**, see [PDF documents](pdf.md)). The text and the pictures in it cannot be edited, and a PDF cannot be saved in another format yet.
- The links in a PDF cannot be clicked. Forms are shown with what they already hold, but cannot be filled in.
- PDF documents made only of scans have no text to select or search.
- PDF files larger than 1 GB do not open.
- The layers of a PDF with a password cannot be changed: it is shown with the layers that are on to begin with.
- In a PDF protected by a password or by its author, or badly made, what was written in the form fields of a page left out can stay: EyeCanSee says so before saving.

## Linux desktops

- On GNOME, and on KDE with X11, logging out or shutting down closes EyeCanSee without asking: a rotation or an edit not saved yet is lost. The photo stays as it was.
- On KDE Plasma, if you choose **Cancel** in EyeCanSee while the session is ending, Plasma still ends the session after two minutes unless you cancel it there too.
- On KDE with X11, **Move here** in Dolphin or on the desktop moves the originals dragged out of EyeCanSee.

## Windows

- If EyeCanSee closes by itself at every start, before its window is shown, the graphics card's Vulkan driver may be what stops it (seen with an Intel driver). EyeCanSee draws with DirectX 12 unless Vulkan is chosen in **Tools > Options… > Appearance**, and from version 0.78 a start with Vulkan that stops before the window is shown makes the next start go back to DirectX 12 by itself (see [Options](options.md)). With an older version, or if it still does not start, do any one of these: set the environment variable `WGPU_BACKEND` to `dx12` (search for "environment variables" in the Start menu, add it to your account's variables) and start EyeCanSee again; remove the line `"graphics": "vulkan"` from `settings.json` (`%APPDATA%\eyecansee\settings.json` for the zip and the installer); for the copy from the Microsoft Store, **Settings > Apps > Installed apps > EyeCanSee > Advanced options > Reset**, which also clears all of EyeCanSee's settings and thumbnails.
- If the graphics card's driver closes EyeCanSee and the card cannot draw with DirectX 12 either (from version 0.78), EyeCanSee draws without the graphics card, with Windows' own software renderer: everything works, but more slowly, above all large images, videos and 3D models. It says so at the start that finds it; after that, **Help > About EyeCanSee** shows the processor as the graphics card in use. Update the driver from the website of the computer's maker (for a laptop or a ready-made computer) or of the graphics card's maker (Intel, AMD, NVIDIA), then choose **Vulkan** in **Tools > Options… > Appearance** to try the card again; if after an update the card draws with DirectX 12, EyeCanSee goes back to it by itself. If the window cannot be opened at all, a Windows message says to update the driver.
- If you installed EyeCanSee for all users in a folder you chose (not in Program Files) with 0.77 or 0.78, the automatic update of those versions makes a second copy for your user only. Run the installer of the new version once and choose **Install for all users**, then remove the second copy, **EyeCanSee** in `%LOCALAPPDATA%\Programs\EyeCanSee`, from **Control Panel > Programs and Features** (Settings > Apps shows only one of the two).
- When the Microsoft Store copy is uninstalled, the icon it put on the desktop (from the first-start window or with **Tools > Create desktop icon**) stays there: Windows removes what is inside the Store package and the app's own data, not the files the app wrote elsewhere. Delete the icon by hand.
- When you paste a file with **Replace** over one that belongs to another account (for example one made by a program run as administrator), the new file belongs to your account: Windows does not let a program give a file to someone else without administrator rights. Its content is right.

## Graphics card

- **Help > About EyeCanSee** shows the graphics card EyeCanSee draws with: its name, its kind (dedicated card, integrated card or, without one, the processor), the way it draws (Vulkan, OpenGL, DirectX 12) and its driver. **Copy (to report a problem)** copies it to the clipboard, so you can paste it when you tell us about a problem. If it says *processor*, everything is slower than it should be: update the graphics card's driver (on Linux the Mesa packages of your distribution, or the NVIDIA driver).
- Without a dedicated card EyeCanSee draws with the integrated one, from version 0.78 even when Vulkan is there only as a software renderer and the card draws with OpenGL; before, it could draw with the processor.
- On Linux, if EyeCanSee cannot open its window at all, from version 0.78 a message says so, with the error, in the desktop's own window (zenity on GNOME, kdialog on KDE); without either, the message is written only in the terminal. The graphics card's driver is not always the cause: with an NVIDIA card and NVIDIA's own driver, forcing OpenGL (the environment variable `WGPU_BACKEND=gl`) gives no window, a limit of the graphics library EyeCanSee uses: start EyeCanSee without that variable. Without a graphical session (for example in a terminal reached over SSH) there is no window to open. Otherwise update the graphics drivers with your distribution's updates (the Mesa packages, or the NVIDIA driver).
