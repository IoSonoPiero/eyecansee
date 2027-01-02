# Saving an edited image

The editor never changes the original unless you ask. The main button, **Save copy**, writes a new file next to it. In **Tools > Options… > Editor** (see [Options](options.md)) you can make **Overwrite the original…** the main button instead, and have the editor close after saving.

## Save copy

**Save copy** (**Ctrl + S**) makes a copy next to the original:

- Its name is the original's with "(edited)", for example `beach (edited).jpg`; "(edited 2)" when that name is taken.
- Its format is the original's when EyeCanSee can write that format (JPEG, PNG, WebP, AVIF, TIFF, BMP, GIF, QOI). Otherwise it is a PNG when the image has transparency or comes from an OpenEXR, Radiance HDR or PFM file, and a JPEG in the other cases (a HEIC, a RAW or a PSD, for example).
- Before writing, a window shows the copy's name and what it loses, if anything: compressed again with a little loss, 8 bits per colour instead of more, what is brighter than white, made less bright, the video of a motion photo, a depth map, other data a phone puts after the photo, the EXIF, XMP or IPTC too large for a JPEG. **Save** writes it; **Cancel** goes back.
- In the same window, **Metadata** chooses what the copy keeps of the original's metadata: **All** (the default), **All but the place** (no GPS position, no city, state or country: for a photo to share) or **None** (only the colour profile), as in [Save as](save-as.md). The page remembers the choice for its next saves, Overwrite included, until it is closed. A copy without all the metadata is always encoded again, even when the image is only turned; an **Ultra HDR** photo stays HDR when saved without the place, but not with **None**: the window says so. If the image has a cover box and the photo records the place where it was taken, a yellow line under **All** says so.

The original stays as it is. The page stays open, so you can go on; meanwhile the viewer behind it, and the window's title, stay on the image you are editing. When you close it, the grid selects the file saved last and the viewer shows it: the copy, or the original if you overwrote it after the copy.

In the Options, **After saving** can close the page as soon as the file is written (**Stay in the editor** by default). With **Go back to where you were** the grid selects the copy if you opened the editor from the grid, the viewer shows it if you opened it from the viewer; with **Go back to the thumbnails** you are always back in the thumbnails with the copy selected. This goes for **Update copy** and **Overwrite the original…** too. A save that fails leaves the page open, as below.

If a save fails, a message with a warning triangle at the bottom of the window says why in plain words (for example that the folder is read-only or the disk is full), and the page stays open with your changes. Nothing half-written is left in the folder: a new copy that does not fit is removed, and a copy being updated stays as it was. The message goes away when you close the page, or earlier with its ✕.

## Update copy

After the first copy is written the button becomes **Update copy**. It writes the same copy again, always from the original with all the changes, so nothing is compressed twice. If the copy was deleted or another program changed it, a new copy is made and the status bar says so.

A save that fails changes nothing here: the button stays as it was, and your changes are still there to save. If no copy was written before, the next save makes a new one; if one was, it updates that one.

The button is off when there is nothing new to save.

## More ways to save

The arrow ![More ways to save](icon://chevron-down) next to Save copy has two more (with Overwrite as the main button, see below, it has **Save copy** and **Save as…**):

- ![Save as…](icon://file-output) **Save as…** (**Ctrl + Shift + S**): opens [Save as](save-as.md) with the result, to choose the name, the format and the folder. The editor waits under it: once the file is saved, it closes. If you opened the editor from the viewer, the viewer then goes to the new file; if you saved into another folder, it stays on the original, no longer marked as modified, and a message says where the new file is. If you close Save as without saving (Cancel, Esc or the window's ✕), even after a save that failed, you are back in the editor with your changes, still to save.
- ![Overwrite the original…](icon://save) **Overwrite the original…**: writes the edited image over the original, after asking; the question says what the new file loses, as for the copy (the video of a motion photo, for example). The original goes to the trash, even when deleting for good is chosen in the [Options](options.md). If it cannot go to a trash, nothing is overwritten. The page stays open (unless **After saving** in the Options says to go back: then it closes, and the thumbnails keep the image selected, or the viewer shows it, as chosen there); a second Overwrite starts again from the original as it was opened and replaces what was written before, so only the true original is in the trash. See [Deleting and the trash](delete.md).

Before writing over the original, EyeCanSee looks at the file again. If it has changed since you opened it in the editor, or since your last Overwrite (another program, or a rotation saved from the grid), nothing is written and a window says so: your changes stay in the editor, and **Save as…** in that window, or **Save copy**, puts them in a new file. The original stays as it is now. This is also so on phones and servers. A file whose content is the same, with only a new date, is saved as usual. A TIFF with several pages has its own rules, below.

Overwrite is off for a new image, for a format EyeCanSee does not write back (HEIC, RAW…), in places where EyeCanSee never writes over a file (a folder opened through the file manager's gvfs link, a temporary copy made by Windows), and while the original itself is still being saved (for example a rotation saved from the viewer and still being sent to a phone). Pointing at it says why.

At the bottom of the same menu, ![Options…](icon://settings) **Options…** opens the [Options](options.md) without leaving the editor, for example to change the main save button (below). While they are open, the editor's keys wait.

## The main save button

In **Tools > Options… > Editor**, **Main save button (also Ctrl + S)** is **Save copy** (the default) or **Overwrite the original**. With Overwrite the original:

- the main button is **Overwrite…** (pointing at it shows the whole name, Overwrite the original…), and **Ctrl + S** overwrites, after the same question;
- **Save copy** (or **Update copy**) is in the arrow's menu, with Save as…;
- **Save** in the question on closing overwrites too.

Where the original cannot be overwritten (a format EyeCanSee does not write back, such as HEIC or RAW, and the places listed above) the main button stays **Save copy**, and pointing at it says why. A new image keeps **Save as…**.

## What the saved file keeps

- A JPEG saved as JPEG keeps the quality it was saved with, so it is not compressed harder. An image of another format saved as JPEG is written at quality 95.
- The metadata say the new size, and keep what the photo says of itself: the camera and the lens, the date, the exposure, the place, the title, the caption, the keywords, the author and the copyright, with the colour profile and the resolution.
- An Ultra HDR photo from a phone stays HDR. The video of a motion photo is not kept, unless you only turned or flipped the photo. Neither is a depth map, nor the other images or data a phone photo may carry after the photo: the window before saving says so.
- Every object, filter and crop is applied at full size.

## A TIFF with several pages

The editor works on one page of the file, and its saves keep the others:

- **Save copy** and **Overwrite the original…** write all the pages: the one you edited, and the others as they are in the file, not compressed again. The window before saving says which page changes.
- **Save as…** writes only the page you edited.
- A page in black and white at 1 bit per pixel (a fax, many scans) is saved in greys or in colour once edited, and takes more space; a page in CMYK, the colours of printing, is saved in RGB. The window before saving says so. A page only turned or flipped stays as it was, unless you choose not to keep all its metadata.
- The choice of the **Metadata** is for the page you edited: the others keep theirs, the place included, and the window says so.
- If the file changes while the page is open in the editor (pages taken out in another window, another program), a save looks for that page in the file as it is now, and leaves the other pages as they are now. If the page is no longer there, has changed, or cannot be told from another one just like it, nothing is saved and EyeCanSee says so: your changes stay in the editor, and **Save as…** writes them in a new file.
- If you open the editor while the file is still being saved, the page appears once that save ends.

## Closing with changes not saved

Close, the window's ✕ or Esc first ask what to do:

- **Save**: the main save: a copy, as Save copy does, or over the original when that is the main button (Save as… for a new image). Once you confirm, the page closes as soon as the file is written. If saving fails, the page stays open with your changes.
- **Save as…**: opens the Save as page. The page closes once the file is saved; if you close Save as without saving, you are back in the page with your changes.
- **Don't save**: closes and forgets the changes.
- **Cancel**: back to the page.

Save also before you log out or shut down the computer: GNOME tells you in its own window that there are unsaved changes, KDE with X11 closes EyeCanSee without letting it ask (see [Rotating and flipping](rotate.md)).

## Copy to the clipboard

![Copy](icon://copy) **Copy** (**Ctrl + C**) puts the whole result, at full size, on the clipboard, to paste it into another program. Nothing is written to disk. With an object selected, **Ctrl + C** copies the object instead, to paste it in the editor (see [Editing an image](editor.md)); the Copy button always copies the result.

On Linux with Plasma 5 on X11, keep the EyeCanSee window open until you have pasted: once it is closed, the image is no longer on the clipboard. On GNOME the image stays.

Other programs do not get a copy larger than about 16 MB on X11, nor on GNOME, where the clipboard goes through Xwayland; the status bar says so. On Windows there is no such limit.

## Phones and servers

An image on a phone or a server is edited in a copy on this computer, and the status bar says so. The new file is kept on the computer first, then sent. If sending fails, it stays on the computer, and a window offers **Try again**, **Save as…** and **Open the folder**. While a file is still being sent, the next save waits for it: Save is greyed out, also in the question on closing, and pointing at it says why. See [Android phones](phone.md) and [Servers (FTP and SFTP)](servers.md).

If you close EyeCanSee before the file has arrived, at the next start a window lists the changes still on this computer. **Save to the phone** or **Save to the server** sends the file where it belongs, and **Save as…** saves it wherever you like; with several files the two buttons are **Save** and **Save to a folder…**. **Delete…** deletes them for good, **Later** keeps them for next time. If the original has changed meanwhile, you choose **Replace** or **Save next to it**.

A phone photo opened from File Explorer on Windows is a temporary copy made by Windows: Save copy goes straight to Save as… there.
