# Converting and resizing images

Converts many images at once: into another format, smaller or larger, rotated or flipped, into the same folder, a subfolder or another folder, also on another device. The originals are not changed: the new files are written beside them or where you choose.

Convert works on the files selected in the grid, as they are on disk, all with the same settings. For one image, as you see it in the viewer or the editor, with the name you choose, there is [Save as](save-as.md).

Videos go through the same window: see [Converting videos](convert-video.md).

## Starting

1. In the grid, select the images (see [Selecting files](selection.md)). With nothing selected, the image under the cursor is used.
2. Click ![Convert…](icon://scaling) in the toolbar, or choose **Tools > Convert…** (**Ctrl + B**), or right-click one of the selected files and choose **Convert…**. The window opens at the format choice, with the size **Unchanged** and no rotation or flip; **Resize > Custom…** opens it at the size choice (see below).
3. Make your choices in the window and click **Convert**. Each part has a box of its own: **Format**, **Rotate and flip**, **Size**, **Where**, and one for the videos or the audio files when there are some.

The window works on photos, videos and audio files (see [Converting videos](convert-video.md)). Other files you selected (3D models, CAD drawings) are left out: the window says how many, the summary at the end which ones. It does not work from the viewer, and only one conversion runs at a time.

![Converting and resizing images](../img/convert.webp)

## Resizing in one click

To only make smaller copies of photos, without the window: right-click the selected files, or open **Tools**, and choose **Resize** and one of its sizes: **Small (long side 1280 px)**, **Medium (long side 1920 px)**, **Large (long side 2560 px)** or **Half (50%)**. You can change the sizes in **Tools > Options… > Resize** (see [Options](options.md)).

The work starts at once on every image chosen, with the same box and **Cancel** as below and the summary at the end. The copies go next to the originals, in their format and with their metadata (an **Ultra HDR** photo stays Ultra HDR), with the size in their names: `photo (1920 px).jpg`, `photo (50%).jpg`. A name already taken gets " (2)". Images already of that size, or smaller (they are never enlarged), get no copy, and the message names them: so resizing a copy again does not make `photo (1920 px) (1920 px).jpg`. Images in a format Save cannot write (HEIC, RAW…) are left out, and the message says why. Videos, 3D models, CAD drawings and audio files are left out too, and the message names them. If some of them are among the files chosen, **Resize** is marked with **\***; if no image is chosen, it is greyed out.

**Resize > Custom…** opens this window on the images, at the rotation and size choices. Here the window is called **Resize** and its button is **Resize**; the format is **Same as the original** and the copies go next to the originals. It starts from the size and the rotation of the last Custom… (by default **Long side** 1920 px, no rotation); **Convert…** instead always starts from **Unchanged**, with no rotation or flip. As with the sizes above, the copies of the images that are really resized have the size in their names (those only rotated or flipped say what was done), in whatever format and wherever they go:

| Size | Name of the copy |
|---|---|
| Long side, Short side, Width or Height of 600 px | `photo (600 px).jpg` |
| Inside 800 × 600 | `photo (800x600).jpg` |
| Percent of the original, 50 | `photo (50%).jpg` |
| Exactly 800 × 600, cropped or stretched | `photo (800x600).jpg` |
| Unchanged, rotated (flipped too or not) | `photo (rotated).jpg` |
| Unchanged, only flipped | `photo (flipped).jpg` |

With a size and a rotation, the name says only the size. An image left at its size (already smaller than the size asked, not enlarged) keeps its own name: in another format only its extension changes, `photo.png`. A name already taken gets " (2)" after it: `photo (600 px) (2).jpg`, `photo (rotated) (2).jpg`.

## Format

- **Same as the original**: each image keeps its own format (a JPEG stays a JPEG, at the quality it had). Images in a format Save cannot write (HEIC, RAW…) are left out.
- One of the formats of [Save as](save-as.md), in the same order, HEIC included when FFmpeg can write it. Its options are under **JPEG options** (with the name of the format you chose): click the title to open them. **Metadata** is there too: all, all but the place, or none but the colour profile, as in [Save as](save-as.md).
- **PDF** makes one PDF for each image, or a single one for all of them (see "A single PDF" below).
- **Ultra HDR** phone photos stay HDR only in JPEG. When JPEG photos are among the files and you choose another format, the window warns you.

## A single PDF

To put several images in one PDF, a page each:

1. Select the images in the grid. They go in the PDF in the order of the grid, whatever the order you select them in: to change it, sort the grid first (see [The grid](grid.md)).
2. In **Convert…** choose the format **PDF** and tick **All in a single PDF** (not ticked at first; it is there with more than one image).
3. **Name of the PDF** is the name of the folder: change it if you want. ".pdf" is added by itself.
4. Choose the page and the quality under **PDF options**, as in [Save as](save-as.md), then where the PDF goes, and click **Convert**.

Good to know:

- A **TIFF with several pages** puts all its pages in the PDF, one after the other. If one of them cannot be read none of that TIFF goes in, and the summary says which page it is.
- An image that cannot be read, or is animated, is left out: the PDF is made with the others, and the summary names the ones missing.
- Videos and audio files chosen with the images do not go in the PDF: each is converted into its own file. PDFs chosen with them are left out, and the summary names them.
- The PDF is written at the end, once all its pages are ready: if you cancel, or the phone or the disk with the images is unplugged before then, there is no PDF.
- The PDF can be 1 GB at most. If it would be larger it is not made, and the summary says so: choose fewer images, a smaller size or a lower quality.

## Rotate and flip

This part is closed when the window opens, and its row says what is chosen: **No rotation**, or for example **Flip horizontally, 90° clockwise**. Click the row to open it, and again to close it.

- **No rotation**, **90° clockwise**, **180°** or **90° anticlockwise**.
- **Flip horizontally** and **Flip vertically**. With a rotation too, the flips come first, then the rotation.
- JPEG photos that are only rotated, in their own format, are rotated without losing quality when their size allows it, as Save does.

## Size

Choose the kind of size from the list; next to it are the numbers to write for that kind, if it has any.

- **Unchanged**.
- **Percent of the original** (50% by default).
- **Inside** a box of pixels (1920 × 1080 by default): each image is made as large as will fit in the box, keeping its proportions, after the rotation.
- **Long side**, **Short side**, **Width** or **Height** of a given number of pixels, keeping the proportions: a long side of 1920 makes landscape and portrait photos alike 1920 pixels on their longer side.
- **Exactly, cropped in the middle**: exactly the size written; what does not fit the proportions is cut off equally on both sides. A cropped image keeps the metadata listed in [Saving an edited image](editor-save.md).
- **Exactly, stretched**: exactly the size written, with the image stretched or squeezed to fit.
- With videos among the selected files, only **Unchanged**, **Percent of the original** and **Inside** can be chosen: the other sizes are for images only, and are greyed out in the list.
- **Enlarge smaller files too**, there once a size is chosen: off by default, so images already smaller than the size asked stay as they are (with an exact size, no side grows larger than the original's). In the format **Same as the original**, an image that would come out the same as the original gets no copy, and the message names it.
- **Filter**, also there once a size is chosen, for images: it says how the new pixels are worked out. Choose among **Lanczos** (sharpest, the default), **Catmull-Rom**, **Gaussian** (soft), **Bilinear** (fast), **Nearest pixel** (keeps the hard edges of pixel art).

If nothing would change (same format, same size, no rotation), **Convert** (or **Resize**) stays off and a red line says so: the images would only lose quality.

## Where

- **Next to the originals**.
- **In the subfolder**, with the name you write ("converted" by default). If it does not exist it is created, and removed again when nothing was saved in it (the work cancelled at once, or no file that could be converted).
- **In another folder, also on another device**: type a folder or an address as in the address bar (`mtp://…` for a phone, `sftp://…` for a server), or click **Browse…**; the field and the button appear when you choose this. The chooser shows your home folder, the disks, the connected phones and the saved servers on the left: click a folder to go into it, then **Use this folder**. A saved server opens in the folder it starts in, as in the grid. ![New folder](icon://folder-plus) next to the address makes a new folder there: a small window asks for its name, as **New folder** does in the grid ("New folder" already written and selected); type the one you want, then **Enter** or **Create**. The chooser then goes into it. If the folder is a shared one that has not answered yet, the work starts when it does.

A name already taken gets " (2)": nothing is ever written over a file. So you can, for example, convert the photos of a phone straight into a folder of the computer.

The window remembers the choices you confirm until EyeCanSee is closed. **Cancel** (or **Esc**) forgets those made since it opened: the next time it opens as it was before.

## While it works

A box at the bottom right shows how many files are done, a bar and the file being worked on, with **Cancel**. You can go on using EyeCanSee meanwhile. Cancel stops as soon as it can: the image being converted is not saved, those already done stay. On a phone, the image being sent is finished first.

If you close EyeCanSee (the window's ✕) while it works, it asks first. **Keep converting** (highlighted, also **Esc**) lets the work go on. **Close EyeCanSee** cancels it as **Cancel** does: the files already finished stay, no file is left half written, and EyeCanSee closes as soon as the work has stopped. While it makes a single PDF of all the images, the PDF is not made. For videos see [Converting videos](convert-video.md).

The new file gets its name only once it is complete. If EyeCanSee is forced to close before that, only a hidden file is left, and EyeCanSee removes it by itself the next time it starts (see [Copying and moving](copy-move.md)). On FTP servers and in folders opened through gvfs a half-written file can be left under its own name.

At the end a summary, titled with the command (or with what stopped, for example **Conversion stopped** or **Resize stopped**, when the phone or the disk was unplugged, or the phone stopped answering) and with the warning triangle when something was left out, says:

- with **All in a single PDF**, how many images are in it, how many pages it has when they are more (a TIFF with several pages), its name and where it is, or why it was not made;
- how many files were saved, and in which folder (its name); how many were saved as JPEG without a part of their metadata (EXIF, XMP, IPTC or the colour profile, ICC) too large for it, each named in a group with that part in brackets; how many were not done, when you stopped the work or the phone or the disk was unplugged (a count of zero is not shown);
- for TIFF files with several pages, how many pages were saved each in a file of its own, and which pages could not be, with the reason: the count of the files is always that of the originals;
- how long it took and, when files were saved, their size on disk before and after, with the percentage;
- the files left out, counted and grouped by reason (another kind of file, a format EyeCanSee cannot write, already of that size, animated, too large for the memory of this computer, FFmpeg missing, an error), each group with its file names, in order. A group of more than five files is collapsed: click its line to expand it. A long summary scrolls; the title and the buttons stay in place. ![Copy the message](icon://copy) at the right of the buttons copies the summary with the whole path of the folder and every file left out, including those in collapsed groups.
- after them, for **Copy without audio**, the copies saved without the preview stored by the camera, which could not be written into them (see [Converting videos](convert-video.md)).

**Open the folder** shows the thumbnails of the folder where the files went, on this computer, a phone or a server; it is there only when something was saved in a folder other than the one on screen, and it is greyed out while a page (the editor, Save as, the slideshow or the duplicates) covers the thumbnails. **Close**, **Enter** or **Esc** close the summary.

When a copy or a move ends while this summary is open, or ends with something to say while the work runs, there is one report, **Jobs finished**, with a part for each job in the order they ended: **Enter** or **Esc** close it all. Its **Open the folder** shows the folder of the conversion; when the conversion has none, the one of a copy that went to a folder not on screen. A message that comes while another is open waits for it to close.

## Things to know

- Animated images are left out: the new file would keep only the first image.
- A **TIFF with several pages** saved as TIFF, or only resized or turned, makes one file with all its pages, each with its own metadata; only turned, nothing is compressed again. Resized by a side, the pages already within that size stay as they are. If a page cannot be read the new TIFF is not made, and the summary says which page it is.
- Saved as **PDF** it makes one file with all its pages too, or none if a page cannot be read.
- In any other format each page makes a file of its own, with its number in the name: "scan.tif" makes "scan (page 1).jpg", "scan (page 2).jpg" and so on. A page that cannot be read is named in the summary, and the others are saved. If you stop the work halfway, the pages already saved stay.
- An image that would need more than half of the computer's memory once read whole (for example a HEIC, a 16-bit TIFF or a JPEG XL of hundreds of megapixels, on a computer with 8 GB), or while it is resized, is left out, without asking: the summary lists it. An image you chose to open anyway since EyeCanSee started (in the viewer, the editor, Save as or when saving a rotation) is not left out, nor is a JPEG only rotated or flipped without losing quality, which is not decoded. For a file larger than 32 MB, only the start is read, when the size of the image is written there.
- A phone's motion photo keeps its video only when it is just rotated and stays a JPEG; otherwise the new file is the photo alone, and the video stays in the original.
- It works on every source: the computer, disks, phones and servers.
- In the window **Enter** starts the conversion (when no field is being typed in) and **Esc** cancels.
