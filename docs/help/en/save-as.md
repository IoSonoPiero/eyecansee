# Save as

Saves one image as a new file, in the format and the folder you choose, for example a phone's HEIC photo as a JPEG, or a PNG as a smaller WebP. Before saving you see exactly how the new file will look and how large it will be. The original is never changed.

Save as works on **one** image, as you see it, with the changes not saved yet. For many images at once, as they are on disk, there is [Converting and resizing](convert.md).

## Opening the page

- In the grid, select one image and click ![Save as…](icon://file-output) in the toolbar, or press **Ctrl + Shift + S**, or choose **File > Save as…**, or right-click the image and choose **Save as…**.
- In the viewer, press **Ctrl + Shift + S** too, or use the same menu items. If you rotated or flipped the image in the viewer, it is saved that way.
- A 3D model or a CAD drawing can be saved as an image too. In the viewer, as it is shown on screen: a model at least 1920 pixels on its long side, a drawing with the layout you are looking at. From the grid, a model from its starting view at 1920 × 1440 pixels, and a drawing whole. With other files selected too, **Save as…** is marked with **\*** and works on the one image, model or drawing among them. **Ctrl + S** and **File > Save** save over the original, which is not possible for a model or a drawing: for these they are greyed out, and pointing at **Save** says what to use instead.
- In the viewer of a video, **Save frame as…** (also **Ctrl + Shift + S**) pauses it and opens this page with the frame shown: see [Playing videos](video.md). The frame has no file of its own, so its size on disk and the percentage are not shown.
- In the editor, **Save as…** opens this page with the edited image (see [Saving an edited image](editor-save.md)). Closing it without saving (**Cancel**, **Esc** or the window's ✕) goes back to the editor, with the changes.

![Save as](../img/save-as.webp)

## What the page shows

The page takes the whole window. The image is large on the left, divided by a line: left of the line is the original, right of it the converted image, at the same spot. Under the image are the format, the size in pixels and the size on disk of the original; those of the converted image are at the top right, in the **Converted** box, with its size on disk in large letters and its percentage of the original. The converted image's size in pixels is that of the file that will be written: swapped after a quarter turn in the viewer, reduced for an icon. A new image from the editor has no file yet, so its size on disk and the percentage are not shown.

The part right of the line is the real file: every time you change an option, EyeCanSee makes the file again and shows it. While it works, the size says "Working out the size…" and **Save** waits, so the size you see is always the size of the file you will get. For a PDF you see the image that goes on the page, without the margins around it.

An image flipped or rotated in the viewer is shown that way on both sides of the line, so that the two match; under the image the original's size on disk stays, with what the viewer did, for example "rotated 90° clockwise in the viewer". After a quarter turn the size written under the image is that of the turned image too, the same as in the **Converted** box: "4000 × 3000 pixels · rotated 90° clockwise in the viewer".

Drag the line, by its handle or by any other point of it, to see more of the original or more of the converted image; a double click puts it back in the middle. From the keyboard reach it with **Tab** (it comes after the **100%** box): **←** and **→** move it a little at a time, with **Shift** further, **Home** and **End** take it to the edges. When a format has no preview, or the conversion fails, you see the whole original, without the line.

Under the **Converted** box are **Format**, with the metadata, and the options of the format you chose; at the bottom **Where**, with the folder and the name of the new file, then **Save** and **Cancel**. When you change the format, the options or the name, the image, the fields and the buttons stay where they are; in a low window the options scroll. If something fails, the reason appears over the lower part of the image.

Tick **100%** to see the real pixels. Then drag the image: the original and the converted one move together and the line stays still, so you bring a detail under the line and compare it.

## Saving

1. Choose the **Format**: the most used are at the top of the list, the others under the line, in alphabetical order. The page opens with the format of the last image saved from it while EyeCanSee is open; the first time, with JPEG. PDF is not remembered: after a PDF, the page opens with the format you used before it. A new image from the editor always opens with PNG. An image too large for that format (WebP holds at most 16383 pixels on a side, JPEG 65500, GIF and TGA 65535) opens with JPEG or PNG, as the first time. The options of the format start as described below.
2. Change its options if you want (see below).
3. Check the folder in **Folder**: at first it is the original's. When the path is long you see its last folders; hover over it to see the whole path. To save somewhere else click **Browse…** and choose another folder, also on another device: a phone, a disk or a saved server, as in [Converting and resizing images](convert.md). **Enter** or **Use this folder** chooses it, **Esc** or **Cancel** keeps the folder you had. While a shared folder has not answered yet, **Save** waits for it.
4. Check the name in **File name**, then click **Save**.

If the name is already taken in that folder, " (2)" is added, and the page tells you before you save. If the name is taken while the page is open (by another program, or by another computer on a server or a shared folder), the new file gets " (2)" all the same, and the file already there is left as it is. Once saved, the page closes.

The extension of the format is added to the name you type, also after a dot that is part of it: with **JPEG** chosen, "Sea 12.30" becomes "Sea 12.30.jpg". If the name ends in the extension of another image format (for example "photo.png" with **JPEG** chosen), it stays as you typed it, and the page tells you under the name. You can save all the same: the file gets the name you typed and the format you chose.

If you opened the page from the viewer, the viewer then shows the new file, already turned or flipped as you left it. To show a PDF it needs the [PDF engine](components.md), and offers to download it if it is not there yet; saving the PDF does not need it. The original stays as it is on disk: it is no longer marked as modified, and closing asks nothing. If you saved into another folder, the viewer stays on the original, shown again as it is on disk, and a message says where the new file is. If you close the page without saving, or saving fails, the viewer stays as it was, turns included. The same holds when you open it from the editor started in the viewer: once the file is saved the editor closes, and the viewer does as above.

**Cancel**, next to **Save**, closes the page without saving, as **Esc** or the window's ✕ do: from the editor you are back in the editor, otherwise where you opened it. While the file is being written it is greyed out.

If you close EyeCanSee (the window's ✕) while the file is being written, it asks first, and the page stays open. **Keep saving** (highlighted, **Esc** too) leaves everything as it is. If the save finishes successfully before you answer, EyeCanSee closes by itself. **Close EyeCanSee** cancels the save and closes: the file cut short is removed from the folder or the server it was going to, and the original stays as it is. If the server does not answer, EyeCanSee closes all the same, within 40 seconds, and the file cut short may stay there. A phone, instead, must be given the whole file: there EyeCanSee closes as soon as it is saved. If the save to a phone never ends, click the ✕ again: **Keep waiting** (highlighted, **Esc** too) leaves everything as it is; **Close anyway** closes at once, and the new file may be left incomplete. With a phone it may take a few seconds. If the page was opened from the editor, the editor then asks what to do with the changes not saved.

The new file gets its name only once it is complete. If EyeCanSee is forced to close before that, only a hidden file is left, and EyeCanSee removes it by itself the next time it starts (see [Copying and moving](copy-move.md)). On FTP servers and in folders opened through gvfs a half-written file can be left under its own name.

## Formats and options

| Format | Options |
|---|---|
| JPEG | Quality, Colour detail, Progressive, Optimised compression, Arithmetic coding, Lossless JPEG |
| PNG | Compression level (0 to 9), Filter |
| WebP | Lossy (Quality, Sharper colour edges) or Lossless (Near lossless); Compression effort |
| AVIF | Quality, Transparency quality (for images with transparency), Speed, 10 bits per colour, RGB inside the file |
| HEIC | Quality, 10 bits per colour |
| TIFF | Compression (None, LZW, Deflate fast, normal or maximum, PackBits), Horizontal predictor |
| PDF | Page (A4, A3, Letter, As large as the image); Lossy (Quality, Colour detail) or Lossless |
| GIF | Colour reduction quality (at most 256 colours) |
| TGA | Compressed (RLE) |
| BMP, Farbfeld, ICO, OpenEXR, PNM, QOI, Radiance HDR | none |

- For a JPEG original, its own quality and colour detail are proposed, read from the file; otherwise quality 90 and colour detail Quarter (4:2:0).
- A **PDF** has the image on a page turned like the image, centred within margins of 1 cm and never enlarged; the page **As large as the image** has no margins. See [Supported formats](formats.md) for how large the image is on the page.
- Under the options a line says when the new file keeps exactly the same pixels ("Lossless"), or when it has 8 bits per colour and the original has more.
- Arithmetic coding and Lossless JPEG make smaller or exact files, but many programs cannot open them.
- HEIC is written by FFmpeg, with its HEVC encoder (x265, or kvazaar, which writes only 8 bits): EyeCanSee has none of its own, because of the HEVC patents. When no FFmpeg on this computer can write it, the list shows **HEIC (needs FFmpeg)**, greyed: choosing it opens **FFmpeg needed**, where **Download FFmpeg** downloads it once (see [Add-ons](components.md)); once it is there, HEIC is chosen. With **Always the system's, whatever its version** in **Tools > Options… > Video**, and a system FFmpeg that cannot write HEVC, it cannot be chosen; pointing at it says why. **10 bits per colour** is greyed when that FFmpeg writes only 8.

## Files with several pages

For a TIFF with several pages the page shows the one you were looking at in the viewer, or the first when you open it from the grid. The new file can have all of them or only that one:

- With **TIFF** or **PDF** as the format there is a box, **All the pages**, with their number, ticked at first: the new file has every page, each saved with the options and the metadata you chose; in a PDF each one is on a page of its own, turned like it. The turn made in the viewer is only of the page shown. The size on the right is that of the page shown alone, and says so: "Page 1 of 3: 200 KB on disk. All the pages are saved."
- Without the tick, or with another format, only the page shown is saved, at its full quality, and the page says which.
- If a page cannot be read, or needs more memory than an image may take, no file is saved, and the page says which one it is: a file never comes out with fewer pages without telling you. Untick **All the pages** to save the page shown.

To make a JPEG or a PNG of every page use [Converting and resizing](convert.md). After saving all the pages from the viewer, it shows the new file from its first page.

## Metadata

**Metadata** says what the new file keeps of the original's, and starts on **All (EXIF, XMP, IPTC, colour profile)**: the camera, the date the photo was taken, the place (GPS), author, copyright, descriptions, keywords, the colour profile and the resolution (dots per inch). The other two choices are for a copy to share:

- **All but the place (no GPS position)**: the same without where the photo was taken: the GPS position (with its altitude and direction), and the city, state, country and location written in the XMP or the IPTC.
- **None (only the colour profile)**: nothing but the colour profile, which the image needs to show its colours right.

The choice starts again on **All** each time the page opens.

- Only JPEG, PNG, WebP, AVIF, HEIC, TIFF and PDF can hold metadata. BMP holds only the resolution: with BMP a box, **Keep the metadata (resolution only)**, takes the place of the list, and can be changed when the original has a resolution. With another format, or when the original has none, it is greyed out; pointing at it says why.
- The **resolution** (for example the 600 dpi of a scan) is part of the metadata: with **None** the file is saved without it, also when the original has nothing else.
- The orientation is set to upright, since the saved pixels are already turned, and the sizes written inside are those of the new image.
- Left out: the small previews that cameras store inside the file and the video of a motion photo, which the new file does not have; the Lightroom and Camera Raw settings of a RAW file, which EyeCanSee does not use when it develops it. Those of other photos stay, marked as already applied, also with **All but the place**; with **None** they go, as the maker note does.
- A photo changed in the editor, or cropped by Convert, keeps the metadata listed in [Saving an edited image](editor-save.md).
- A JPEG holds at most 64 KB of EXIF and 64 KB of IPTC, and an XMP larger than that only when it can be split: an EXIF too large loses first the thumbnail of the original and then, if needed, the maker note, so that the camera, the date and the place stay. What does not fit even so is left out, and a yellow line under the options says which part.
- An **Ultra HDR** phone photo stays HDR when you save it as JPEG with the metadata, also from the editor: its HDR part is turned, cropped and covered together with the photo. Without the place it stays HDR too. In another format, or with **None**, it loses its HDR, and the page tells you before you save.
- An **OpenEXR**, **Radiance HDR** or **PFM** image keeps what is brighter than white when you save it as OpenEXR or Radiance HDR, also turned. In another format, or changed in the editor, what is brighter than white is made less bright, and the page tells you before you save.

## Things to know

- JPEG, Radiance HDR and a lossy PDF have no transparency: transparent parts become white. The page says so.
- An icon (ICO) holds at most 256 × 256 pixels: a larger image is reduced. The page says so.
- An animated image (GIF, WebP, APNG, AVIF) is saved as a single image: opened from the viewer, the frame shown there, at its full quality; from the grid, the first. Where the viewer shows only the first, as for an AVIF, that one is saved. The page says so.
- A glTF model that places one of its parts more than once in its hierarchy, which the format does not allow, shows that part once: the new file has it once, and the page says so.
- An image longer than 65500 pixels on a side goes in a PDF only with **Lossless**: otherwise the page says that it is too large.
- A PDF can be 1 GB at most. If it would be larger it is not made, and the page says so: choose a lower quality, or save fewer pages.
- An image that would need more than half of the computer's memory once read whole is not opened at once: a window says how much memory it needs and offers **Open anyway** (the computer may then become very slow, or the system may close EyeCanSee). The choice holds for that file until EyeCanSee is closed. **Cancel** is the default (also with **Enter** and **Esc**) and closes the page.
- Only JPEG, PNG, WebP, AVIF, TIFF, BMP, GIF, QOI and PSD files (flattened) can also be written back over the original after a turn (see [Rotating and flipping](rotate.md)); the other formats only through this page.
- For a PDF in which the text of the image can be selected and searched, use **Tools > Recognize text…** (see [Recognizing text (OCR)](ocr.md)).
- The table of every format and its options is in [Supported formats](formats.md).
