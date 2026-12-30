# The thumbnail grid

The grid shows what is in the open folder: first the ![..](icon://color-up) **..** cell, which goes up one level (not at the top of a disk, phone or server), then the subfolders, then the files as thumbnails.

## What you see in the grid

- ![Folder](icon://color-folder) **Folders**, by name (by date when the files are sorted by date).
- **Photos**, each in its own tile with its name under it.
- **Videos**, with a frame of the video and the ![Video](icon://color-video) sign in the corner. See [Playing videos](video.md).
- **Audio files**, with their cover and the ![Audio](icon://color-audio) sign, or a musical note when they have no cover.
- **3D models** and **CAD drawings**, with an image of the model or the drawing. See [3D models](model-3d.md) and [CAD drawings](cad.md).
- **PDF documents**, with their first page, or a padlock when they need a password. See [PDF documents](pdf.md).
- **Encrypted files** (`.age`), with a padlock: a double click asks for the password and decrypts them. See [Encrypting files and folders](encrypt.md).
- **TIFF files with several pages**, with their first page and the number of pages in a small square at the bottom right. For files on a phone or a server EyeCanSee does not download a whole file only to count: a thumbnail made by an earlier version may have no number until you open the file.

Rest the mouse on a file to see its details, in two columns: the full name with its extension (the name under the thumbnail may be cut short), the size, the file date and, once its metadata have been read, the size in pixels. On a folder you see its name.

A spinning circle means the thumbnail is still being made. The ![Download](icon://color-download) sign means that an add-on must be downloaded first to show that file (see [Add-ons](components.md)). Hidden files and folders are not shown. An empty folder says "Nothing to show in this folder".

Files you have copied or cut show the ![Copied](icon://color-copied) or ![Cut](icon://color-cut) sign until you paste them, and cut files look faded (see [Copying and moving](copy-move.md)). A folder where you deleted something on a phone or a server has a strip at the top with **Open the trash** (see [Deleting and the trash](delete.md)).

## Moving around

- Click an item to select it. Double-click it, or press **Enter**, to open it: a folder shows its contents, a file opens in the [viewer](viewer.md).
- **Backspace**, ![Parent folder](icon://arrow-up) **Parent folder** in the toolbar, or a double click on the **..** cell go up one level. The folder you came from is then selected.
- The **arrows** move the selection; **Home** and **End** go to the first and the last item. From the first item, the left arrow reaches the **..** cell.
- **Tab** goes to the next item; from the last one it moves on to the side panel. See [Folders and the side panel](folders.md).

When you enter a folder, nothing is selected: the first arrow you press selects the first item.

## Order of the files

The drop-down list next to the address bar chooses the order: **Name**, **Date modified**, **Size** or **Type** (the file extension). The button next to it reverses the order: ![Ascending order](icon://arrow-up-narrow-wide) **Ascending order** or ![Descending order](icon://arrow-down-wide-narrow) **Descending order**. The same choices are in **View > Sort by**.

Folders always come first. They are sorted by name, or by date when you choose **Date modified**, in the same direction as the files; folders without a date (some phones and servers do not give one) come after the others, by name. Names are sorted ignoring upper and lower case, with numbers in order of value: `photo2` comes before `photo10`, and `photo.jpg` before `photo (2).jpg`. Files with the same date, size or type are sorted by name. When sorting by date, files without a date go to the end. EyeCanSee remembers your choice.

## The details view

![Details view](icon://list) next to the button of the order, **View > Details** or **Ctrl + 2** shows one row for each folder and file, with a small thumbnail and five columns: **Name**, **Type**, **Size**, **Resolution** (the dimensions in pixels of photos and videos) and **Date modified**. ![Grid view](icon://layout-grid), **View > Grid** or **Ctrl + 1** goes back to the thumbnails. The choice holds for every folder, and at the next start too.

- A click on the title of a column puts the files in that order, ascending; another click reverses it. The arrow next to the title says which order is on: it is the same as in the drop-down list, and the viewer follows it too.
- **Resolution** puts the files in order by their number of pixels, those without a resolution last in both directions, and the folders by name. This order is not in the drop-down list: it holds for the open folder, until you choose another one or go to another folder. In a large folder the files not read yet stay last: the rows do not move by themselves, click again or press **F5** to put them in their place.
- The resolution appears as the files are read. It stays empty when a file has none, and when the whole file would have to be read to know it.
- In a narrow window the name keeps its room and the columns go one at a time: first **Type**, then **Resolution**, **Date modified** and **Size**.
- Selection, dragging, the right-click menu, the filter and the keys are the same as in the grid. To drag files, start from the thumbnail or the name; from the rest of the row you draw the rectangle that selects.

## Which files to show

**View > Show** (also in the right-click menu on an empty space in the grid) chooses what the grid shows:

- **Images, videos and audio** (the default): everything.
- **Images only**: photos, 3D models, CAD drawings and PDF documents, without videos, audio and encrypted files.
- **Videos only** or **Audio only**.

The choice stays for every folder until you change it. The status bar counts images (3D models and CAD drawings too), PDF documents, encrypted files, audio files and videos separately.

## Finding a file by its name

**Type** in the grid: a small box at the bottom says **Go to:** with what you typed, and the selection goes to the first folder or file whose name starts with it, after the one selected. Upper and lower case do not count, nor accents (`perche` finds `Perché`), and **\*** stands for any letters (`*sea` finds `Holiday by the sea.jpg`).

- **↓** and **↑** go to the next and the previous name that matches, round the end of the folder.
- **Backspace** takes back the last letter; **Enter** opens what is selected; **Esc** closes the box and leaves the selection where it is.
- When no name matches, the letters turn red and the selection does not move. The box closes by itself after 5 seconds without keys, and the next letter starts a new search.

**Ctrl + I**, or **View > Filter…**, shows only the folders and files whose name **contains** what you type in the field above the grid (`sea`), or that **match** it when it has a **\*** (`*.jpg`: the names ending in `.jpg`; `IMG_*`: those starting with `IMG_`). The grid follows as you type. **Enter** or **↓** goes back to the grid with the filter on, and **Ctrl + I** back to the field. The status bar says the filter is on and how many items it shows (**Filter "sea": 3 of 40**).

With the filter on, the viewer, the slideshow and **Ctrl + A** see only the files shown, and a file the filter hides is no longer selected. **Esc**, or the ![Close](icon://x) button at the end of the field, closes it and shows everything again; so does opening another folder, or a picture that the filter hides (from the address bar, or from the page of the duplicates). The folder is not read again for the filter, so it is quick on phones and servers too; **F5** keeps it.

## Size of the thumbnails

The slider at the right end of the toolbar, next to ![Thumbnail size](icon://image), makes the thumbnails larger or smaller, in seven sizes from 64 to 256 pixels: it stops at each one, marked by a notch under it, and the size is written next to it. The cells spread over the whole width of the grid. In the details view thumbnails have one size, and the slider is grey.

Under each thumbnail there are its name, its dimensions in pixels and file size, and its date, with the duration of videos and audio files; in **Tools > Options… > Thumbnails > Under the thumbnails** you choose which of them to see, all ticked by default (see [Options](options.md)). With small thumbnails only the name stays.

## Thumbnails

EyeCanSee makes the thumbnail of the selected file first, then those visible in the window, then the others of the folder. Thumbnails are saved on disk, so the next time the folder opens at once; a thumbnail is made again when its file changes. Large photos (RAW, HEIC, PSD, TIFF at 16 bits) take much more memory than JPEGs while their thumbnails are made: EyeCanSee makes only as many at once as fit in a quarter of the computer's memory, so their thumbnails come more slowly, and a very large one is made on its own. The thumbnails of smaller photos do not wait behind a large one: they are made first while there is room, and after a few seconds the large one gets its turn. A photo that would need more than half of the computer's memory gets no thumbnail, and for a file larger than 32 MB EyeCanSee reads only the beginning, when that is enough to tell: in its place there is ![Too large for a thumbnail](icon://color-picture) with the words **Too large for a thumbnail**. The viewer opens it only when you choose **Open anyway** (see [Viewing images](viewer.md)).

If a thumbnail looks wrong, right-click the file (or several selected files) and choose **Redo thumbnails**: it works on every kind of file, even on an audio file, whose thumbnail is its cover. **View > Redo all thumbnails in the folder** (**Shift + F5**) makes them all again. The space the thumbnails take on disk is set in [Options](options.md).

## Refreshing

**F5**, or ![Refresh](icon://refresh-cw) **Refresh** in the toolbar, reads the folder again. A folder on this computer updates by itself when another program adds, deletes or renames files in it; a folder of a network share (a NAS, say) is also read again every few seconds while the EyeCanSee window is in front, since what another computer changes there may not be announced; on a server press **F5**. If the open folder of this computer is deleted, renamed or moved by another program, the first folder above it that still exists opens, and the status bar says so.

## The right-click menu

- On a **file**: the actions that work on it, such as Open, Slideshow, Edit image…, Convert…, Resize, Encrypt with a password… (see [Encrypting files and folders](encrypt.md)), Cut, Copy, Rename… and Delete…. With several files selected, the menu works on all of them (see [Selecting files](selection.md)).
- On a **folder**: Open, New folder inside…, Cut, Copy, Paste into this folder, Add this folder to the bookmarks (see [Bookmarks](bookmarks.md)), Find duplicates…, Encrypt with a password…, Rename…, Delete…, Delete for good….
- On an **empty space**: Paste (when you have copied something), Select all, New folder…, Parent folder, Refresh, Show and Find duplicates….

An entry marked with **\*** works only on some of the selected files (for example Convert… on the photos and videos among them, Resize on the photos; folders selected with the files are left out too); a line at the bottom of the menu says so. An entry that works on none of them stays in its place, greyed out: hold the mouse over it to read why (for example "No image among the selected files").

## The status bar

At the bottom of the window: how many folders, images, videos and audio files the folder has, and the name, size and date of the selected file (for a folder, its name). With several items selected it shows how many there are and the total size of their files. After Copy or Cut it reminds you to press **Ctrl + V**. On its right, **Keys** lists the keys of the grid while you point at it, or until you click it again: in groups (Moving, Selecting and finding, Files, Images, Other) in two columns, with the keys of the box of the letters while it is open. With the keyboard in the panel on the left it lists only the keys that do something there. In first place, under **Now**, the keys of what is open at that moment (the guide, the Options, a job under way, a window that asks, the address bar while you type in it). Dragging and all the other keys are in [Keyboard shortcuts](keyboard.md).
