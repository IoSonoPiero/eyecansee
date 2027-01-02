# Rotating and flipping

A photo taken sideways can be turned upright, and an image can be flipped as in a mirror. In the viewer you see the change first and save it when you want; in the grid the change is saved straight away, also on many photos at once.

## The commands

They are in the **Image** menu, and in the right-click menu under **Transform**:

- ![Flip horizontally](icon://square-split-horizontal) **Flip horizontally** and ![Flip vertically](icon://square-split-vertical) **Flip vertically**;
- **Rotate 90° clockwise** (**Ctrl + R**), ![Rotate 90° clockwise](icon://rotate-cw-square) in the toolbar;
- **Rotate 90° anticlockwise** (**Ctrl + Shift + R**), ![Rotate 90° anticlockwise](icon://rotate-ccw-square) in the toolbar;
- **Rotate 180°**.

They work on photos, and the three rotations on videos too (see below); on 3D models and CAD drawings they are greyed out. To turn a photo by any angle, for example to straighten a horizon, use **Image > Rotate and crop…**: see [Rotate and crop](editor-crop.md).

## In the viewer

1. Open the photo and turn or flip it: you see the result at once, and the status bar says **Changed, not saved**.
2. **File > Save** (**Ctrl + S**) saves it over the original, after asking. **File > Save as…** (**Ctrl + Shift + S**) saves a new file in the format you choose, and leaves the original as it is (see [Save as](save-as.md)).

**Ctrl + Z** undoes the last turn or flip not saved yet, and **Ctrl + Y** (or **Ctrl + Shift + Z**) redoes it. When the photo is back as it is on disk, it is no longer marked as changed.

A **TIFF with several pages** is turned one page at a time: the turn is of the page shown, and **Save** changes only that page; the other pages stay as they are in the file. Going to another page of the file with a turn not saved asks first too, in the same way. If another program has changed the pages of the file in the meantime, Save writes nothing and says so.

If you leave the photo without saving (another photo, back to the grid, the slideshow, a bookmark, an address typed in the bar or opened from the file manager, closing EyeCanSee), EyeCanSee asks first: **Save**, **Save as…**, **Don't save**, or **Cancel** to stay on the photo. The window says where the original goes, usually to the trash, and **Save** saves at once, then does what you asked for. It asks once more only when the original would be deleted for good, when the photo loses a little quality, or when a PSD would be flattened. Until the photo is saved you stay on it; if saving fails, you are still there, with your changes. Changing the sort order or renaming the photo does not leave it: the viewer stays on it, with its changes.

Save before you log out or shut down the computer. On GNOME the window that asks you to confirm names EyeCanSee, with **Unsaved changes**: choose **Cancel** there and save; if you go on, the changes are lost (the photo stays as it was). KDE with X11 closes EyeCanSee without letting it ask, and a change not saved is lost. On KDE Plasma, if you answer **Cancel** to stay on the photo, cancel the logout in Plasma too: otherwise it closes EyeCanSee after two minutes.

If the save takes long (on a phone or a server), you don't have to wait: Esc, the arrows or anything else leave the photo at once, and the save goes on by itself, over that photo only, even if you open another place. If EyeCanSee still has to ask you something about it, the window opens where you are by then; **Cancel** there leaves the original as it is, and the turn is lost. Until the save ends that photo cannot be turned again, deleted, renamed, moved or replaced by a paste, nor can the folder it is in be deleted, renamed or moved: EyeCanSee asks you to try again once the save ends. Chosen together with others, it is left out and the others go on. If EyeCanSee finds that the photo has changed or disappeared in the meantime, it writes nothing and says so. If you close EyeCanSee (the window's ✕) in the meantime, it asks first. **Keep saving** (highlighted, **Esc** too) leaves everything as it is. If the save finishes successfully before you answer, EyeCanSee closes by itself. **Close EyeCanSee** cancels a save that has not started writing yet, and the original stays as it is; a photo already being written is finished first, then EyeCanSee closes. If that save fails, EyeCanSee stays open and says why. If the save never ends, click the ✕ again: **Keep waiting** (highlighted, **Esc** too) leaves everything as it is; **Close anyway** closes at once, and the changes not saved yet may be lost. With a phone it may take a few seconds. The same goes for **Ctrl + S**: if you leave the photo before its question opens, the question opens where you are by then.

If EyeCanSee ends while it is writing a photo on a disk of this computer or on a USB stick (the power goes, for example), the next time you open its folder a message with the warning triangle at the bottom of the window says that the photo is as it was before. It says so once, and only when EyeCanSee is sure of it.

## In the grid

Select one or more photos and choose a turn or a flip from the **Image** menu, the toolbar or the right-click menu, or press **Ctrl + R** or **Ctrl + Shift + R**. A window says how many photos will be saved over and where the originals go; **Save** does it, **Cancel** (or **Esc**) does nothing. **Enter** does not confirm here, so you cannot overwrite many photos by mistake. The thumbnails are then made again, and a message titled with what was done (for example **Images rotated**, or **Save stopped** if the phone was unplugged or stopped answering) says how many photos were saved. When some were skipped, it names them: the first ten, then how many more; ![Copy the message](icon://copy) copies the message with every name.

Images in a format Save does not write over (HEIC, RAW…) are skipped, and the window says how many. Animated images and photos with a depth map (the portrait photos of some phones) are skipped too, because saving over them would lose those parts; phone motion photos are turned with their video, and Ultra HDR phone photos with their HDR. A **TIFF with several pages** is turned with **all its pages**: to turn only one, open the file and go to that page. A photo that is still being saved (after a turn made just before, for example) is left out too. If every chosen photo is still being saved, the window says so. When the only photo chosen cannot be saved over itself, the window says why and offers **Save as…**, already turned.

## Videos

A video is turned as a photo is, in the viewer or in the grid, and saved over the original in the same way, with the original going to the trash. In the viewer it turns at once, and **Ctrl + Z** and **Ctrl + Y** undo and redo a turn not saved yet, as for a photo. Once saved, it stays where it was: at the same time, paused or playing as before. It loses no quality: only the note that tells players how to show it changes, so it takes seconds, and the metadata stays. It works on MP4, MOV, MKV and WebM, and needs FFmpeg (see [Converting videos](convert-video.md)): if EyeCanSee has none to use, or for an MKV or a WebM only an FFmpeg older than 6.1, it offers to download it when you save. A video cannot be flipped this way: to flip it, use **Convert…**. On other videos (AVI, MPEG…) the rotations and the flips are greyed out (in the right-click menu, the whole **Transform** submenu): to flip or turn them, use **Convert…**. **Rotate and crop…** and **Edit image…** work on images only: on a video they are greyed out too, and pointing at them says why.

## Saving over the original

- The original goes where a deletion would send it, usually the trash, so you can get it back (on Windows with the Recycle Bin turned off, the hidden `.EyeCanSee-trash` folder next to it). See [Deleting and the trash](delete.md).
- A JPEG is turned without losing quality when its width and height are multiples of 16 pixels; otherwise it is saved again at the quality it had. WebP, AVIF and GIF are saved again too, and may lose a little quality. The confirmation says so.
- A TIFF is not compressed again: only the note that says which way up the image is changes. One with several pages keeps them all.
- The metadata (date, camera, place) stays in the file.
- Phone photos with Ultra HDR keep their HDR, and motion photos keep their video, shown turned like the photo (the video is not encoded again).
- An image that would need more than half of the computer's memory to be saved again (for example a HEIC, a 16-bit TIFF or a PNG of hundreds of megapixels, or a TIFF with several pages larger than 2 GB, on a computer with 8 GB) is not saved at once: a window says how much memory it needs and offers **Open anyway** (the computer may then become very slow, or the system may close EyeCanSee); the choice holds for that file until EyeCanSee is closed. In the grid such an image is left out, and the message at the end names it. EyeCanSee never asks this for a JPEG turned without losing quality: it is not decoded.
- On a folder where saving over a file is not safe (for example a network folder opened from the Files app, or a phone opened through the file manager's connection), Save explains why and offers **Save as…**.
- If an MKV or a WebM is damaged and the new file would be shorter, **Save** leaves the original as it is and says so.
