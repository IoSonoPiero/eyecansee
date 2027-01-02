# Viewing images

The viewer shows one photo at a time, as large as the window allows. From there you move to the next photo, zoom in, rotate the photo, and go back to the grid.

![Viewing images](../img/viewer.webp)

## Opening and closing the viewer

- Double-click a photo in the grid, or select it and press **Enter** (also **View > Open**).
- To go back to the grid: **Enter**, **Esc** (unless **The window's ✕ goes back to the grid** is off in the [Options](options.md): then Esc closes EyeCanSee, see [Keyboard shortcuts](keyboard.md)), a double click on the photo (unless it is set to go to full screen in the [Options](options.md)), ![Back to the grid](icon://layout-grid) **Back to the grid** in the toolbar, or **View > Back to the grid**. The photo you were looking at is then selected in the grid.
- The window's ✕ also goes back to the grid instead of closing EyeCanSee. You can change this in [Options](options.md).

With several files selected, Enter opens the first of them, and the viewer moves only among them.

## Moving between photos

| Key | What it does |
|---|---|
| →, Space, Page Down | Next photo |
| ←, Backspace, Page Up | Previous photo |
| Home, End | First, last photo |

The same items are in the **View** menu (Next, Previous, First, Last). After the last photo the viewer stops; in [Options](options.md) you can make it start again from the first. The photos around the one shown are read in advance, so moving between them is quick even on a phone or a server. STEP, IGES and BREP models are read only when you get to them, so that a slow one does not hold up the photos near it.

## Very large images

An image larger than 8192 pixels on its long side is shown reduced to 8192 pixels; a JPEG is read already reduced, so it takes less memory. An image that would need more than half of the computer's memory to open (for example a HEIC, a 16-bit TIFF, a Photoshop file or a JPEG XL of hundreds of megapixels, on a computer with 8 GB) is not opened at once: in its place the viewer says how much memory it needs and offers **Open anyway**. If you open it anyway, the computer may become very slow, or the system may close EyeCanSee. Once opened anyway, that image opens without asking (including in the editor, Save as, Convert, Resize and when saving a rotation) until EyeCanSee is closed; when EyeCanSee starts again, the viewer asks again. The arrows go on to the next image as usual; an image not opened stays closed, and the viewer says so again when you come back to it. An image that large is never prepared in advance as a neighbour, even once opened anyway: its file is read whole at once when it is up to 32 MB, and for a larger one only the beginning, when the size of the image is stored there (a TIFF often has it at the end, and is read whole), and it is not opened; the slideshow does not show it, unless it was opened anyway: then it opens when its turn comes. In the grid it has no thumbnail (see [The thumbnail grid](grid.md)).

## Animations and pages

Animated GIF, WebP and PNG (APNG) images play in the viewer in a loop. **Space** pauses and resumes them, as does the button in the small bar at the bottom of the image, which also shows the frame (for example Frame 3 / 20, also in the status bar). The animation stops when you move to another image and starts again from the first frame when you come back. A very long or very large animation (more than 256 MB once decoded) is not played: the viewer shows its first frame and says why.

A TIFF with several pages (a scanned document, a fax) opens on its first page. **Page Down** and **Page Up** turn the pages, as do the arrows in the bar at the bottom, which shows the page (for example Page 2 / 5, also in the status bar); past the last page Page Down goes to the next file, and before the first Page Up to the previous one. Each page is fitted to the window. However many pages there are, only those near the one shown are kept in memory: a page far away can take a moment to appear, and the viewer says so meanwhile. A page that cannot be read says so in its own place, and the others open; a file cut short shows the pages it has, and the bar says that some may be missing. If you rotated or flipped a page without saving, going to another page first asks whether to save (see [Rotating and flipping](rotate.md)).

**Extract pages…** and **Remove pages…**, in the **File** menu and in the right-click menu of a TIFF with several pages, in the viewer and in the grid, open a window with the pages small, each with a check box; from the viewer the page shown is already ticked. A click on a page ticks it too, and **Shift** + click ticks all the pages up to that one.

- **Extract pages…** copies the pages ticked, as they are, into a new file in the same folder, named after the original and the pages (for example `scan (pages 2-4).tif`). The original does not change, and a file already there is never replaced.
- **Remove pages…** takes the pages ticked out of the file, after a confirmation that says how many go and how many stay. The original, with all its pages, goes where **Save** sends it (usually the trash, see [Rotating and flipping](rotate.md)). At least one page must stay, and no page is removed from a damaged file.

The pages are not compressed again, so they lose no quality. Where a file cannot be replaced (some servers and shared folders), Remove pages… is off and says why: use Extract pages… and tick the pages to keep.

## Motion photos

A motion photo (Google Pixel, Samsung, Xiaomi and other phones) carries a short video recorded with the photo. The viewer shows the photo with a **Play motion** button at the bottom; the button or **Space** plays the video once, with the bar of a [video](video.md), then the photo comes back. The video needs the video engine, as all videos do.

## 360° panoramas

A 360° panorama (from a drone, a phone or a 360° camera) is a photo of everything around the camera, unrolled into an image twice as wide as it is tall. When the file says so (the Google Photo Sphere tags in its metadata, which most cameras and apps write), the viewer shows it from the inside, as if you were standing where it was taken:

![A 360° panorama in the viewer](../img/viewer-360.webp)

- Drag to look around. The **mouse wheel**, **+** and **−** zoom in and out (the wheel as set in [Options](options.md), and always with **Ctrl**); **0** goes back to the starting view, **1** shows the middle at 100%. The percentage in the status bar is that of the middle of the view.
- A partial panorama (not the whole way round, or not up to the top and the bottom) shows only what it covers, and the view stops at its edges.
- **P**, or **Flat photo** at the bottom left, shows the photo flat, like any other; **P** or **360° view** shows it as a sphere again. The choice holds for the panoramas you open next, until EyeCanSee is closed.
- Rotated or flipped and not saved yet (see [Rotating and flipping](rotate.md)), or while measuring, a panorama is shown flat. The thumbnails, the slideshow, saving, copying and the editor always use the flat photo.
- Saved turned upside down or on its side, flipped top to bottom, or cropped, a panorama is no longer one: EyeCanSee removes its Photo Sphere tags, and the rest of its metadata stays. Made smaller or larger, or flipped left to right, it stays a panorama.

A panorama larger than 8192 pixels is shown reduced to 8192 (see Very large images above).

## Zooming

- The **mouse wheel** zooms in and out around the pointer (as set in the [Options](options.md), and always with **Ctrl**); **+** and **−** around the middle of the window.
- **0** fits the photo to the window again; **1** shows it at 100%, one pixel of the photo for each pixel of the screen. The percentages count the pixels of the file, even for a very large photo shown reduced and for an SVG drawing (at the size it declares).
- At the right of the status bar, beside **Keys**: ![Zoom out](icon://zoom-out) and ![Zoom in](icon://zoom-in) do the same as **−** and **+**; click the percentage and type another (for example **37** and **Enter**; **Esc** leaves it as it was), or drag the slider beside it: its marks are at round zoom levels (10%, 25%, 50%, 100%, 200%…), and the closer to the left, the smaller the photo.
- Drag a zoomed photo to move it.
- Below 100% each point of the screen shows the average of the pixels it covers, at every zoom level: edges stay smooth and fine details (grass, hair) do not turn grainy. It can be turned off in **Tools > Options… > Appearance** (see [Options](options.md)).

A photo opens fitted to the window, and a small photo at its real size, not enlarged. You can make it smaller than fitted, down to 1% (a long panorama stops when its short side is 16 pixels on the screen): zooming out, the wheel and **−** stop once at fitted, then go on; smaller than the window, the photo stays in the middle. An SVG drawing is enlarged to fit the window, even when it is smaller. A CAD drawing is never shown smaller than fitted. The largest zoom (2000% by default) is set in [Options](options.md); for an SVG drawing smaller than 2048 pixels it is based on the 2048 pixels the drawing is rendered at, so its percentage can go much higher. In Options you can also make the wheel change photo instead of zooming: then **Ctrl** and the wheel still zoom. The next photo starts fitted again.

## Copying the image

**Ctrl + C** (also **Edit > Copy image** and the right-click menu) puts the whole image on the clipboard, at its own size and turned as you see it, to paste it into another program; the file is not marked for a copy. On an animation or a TIFF with pages it copies the frame or page shown, on a 360° panorama the flat photo, on a 3D model or a CAD drawing the image **Save as…** would make. Wait for **Image copied** in the status bar before going to the other program; on Linux, paste before closing EyeCanSee. To copy the file itself, to paste it in a folder, use **Edit > Copy file**. On X11 an image larger than 16 MB cannot go on the clipboard: save it with **Save as…** instead.

To copy only the words written in the image there is **Edit > Copy the text**: see [Recognizing text (OCR)](ocr.md).

## The status bar of the viewer

At the bottom: the file name, its position among the files shown (for example 12 / 51), its size in pixels (its own, as in the metadata panel, even when it is shown reduced, and for an SVG drawing the size it declares), its size on disk, and its date: the date taken when its metadata were already read in the grid, otherwise the date the file was modified. After a rotation not yet saved it also says **Changed, not saved**; while the file is being saved, also from the grid, **Saving…**. On the right, on a photo, the zoom with its buttons and slider (see Zooming, above).

The **Keys** button on the right lists the keys of what you are looking at (a photo, a video, a 3D model or a CAD drawing), and those to move to another file and to leave, in groups with a title (**Zoom and move**, **Other files**, **View and exit**…); with a window open over it (a job under way, the guide, the Options), that window's keys too, at the top under **Now**, where Measure's keys also go while it is on. The keys for files (copy, rename, delete…) work in the viewer as well and are in [Keyboard shortcuts](keyboard.md). The list shows while the mouse is on the button, or until you click it again.

## The toolbar in the viewer

The toolbar keeps only what works on the photo shown: ![Rename…](icon://text-cursor-input) **Rename…**, ![Delete…](icon://trash) **Delete…**, ![Rotate 90° anticlockwise](icon://rotate-ccw-square) and ![Rotate 90° clockwise](icon://rotate-cw-square) to rotate it, ![Edit image…](icon://square-pen) **Edit image…**, ![Save](icon://save) **Save** and ![Save as…](icon://file-output) **Save as…**, then the bookmarks and the address bar. New folder, cut, copy, paste and the tools are for the grid; they stay in the menus. On a video the rotate buttons, **Save** and **Save frame as…** work (see [Rotating and flipping](rotate.md)); the other buttons for images, and all of them on an audio file, are greyed out: hovering over one shows why.

## Full screen

**F11**, or **View > Full screen**, shows the photo alone, without menus and bars, on black. The right-click menu has the same entry; at full screen it reads **Leave full screen**. **Esc** first leaves full screen, then goes back to the grid (or closes EyeCanSee, as above).

With **Double click in the viewer** set to **Goes to full screen** in the [Options](options.md), a double click on a photo, a video, a model or a drawing goes to full screen, and another double click comes back to the window. While measuring, the double click is used by Measure.

A video at full screen fills the screen: its bar appears over the bottom of the frame when the mouse moves, and hides, together with the pointer, once the mouse has been still for 2 seconds (it stays while the pointer is on it).

## What else you can do

- Rotate and flip the photo: see [Rotating and flipping](rotate.md).
- Draw on it, crop it, hide parts of it: see [Editing an image](editor.md) (**Ctrl + E**).
- Save a copy in another format: see [Save as](save-as.md) (**Ctrl + Shift + S**).
- Print it: see [Printing](print.md) (**Ctrl + P**).
- **F2** renames the photo and **Del** deletes it, as in the grid; after a deletion the next photo appears.
- A right click on the photo opens a menu with these actions and more.
