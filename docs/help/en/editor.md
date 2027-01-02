# Editing an image

The editor is a page of its own where you draw on one image, cover private details, add filters, and rotate and crop it. The original file is never changed unless you choose to overwrite it.

![Editing an image](../img/editor.webp)

## Opening the editor

- **Image > Edit image…** (**Ctrl + E**), the ![Edit image](icon://square-pen) button on the toolbar, or **Edit image…** in the right-click menu.
- **Image > Rotate and crop…** opens the same page with the crop tool already chosen. See [Rotate and crop](editor-crop.md).
- **File > New image…** (**Ctrl + N**) opens an empty image in the editor. See [New image](new-image.md).
- **File > Open from clipboard** opens an image copied in another program in the editor. See [New image](new-image.md).

The editor works on one image at a time. With several images selected, these items are off; to rotate several images at once use [Rotating and flipping](rotate.md) or [Converting and resizing images](convert.md). They are also off for an animated image, in the grid as in the viewer, because only the first image would be saved.

A **TIFF with several pages** is edited one page at a time: from the viewer the page shown, from the grid the first. The status bar says which one, for example **Page 1 of 5**. To edit another page, close the editor, go to that page in the viewer and open it again. The file saved has all the pages: see [Saving an edited image](editor-save.md).

An image that would need more than half of the computer's memory once read whole (for example a HEIC, a 16-bit TIFF or a JPEG XL of hundreds of megapixels, on a computer with 8 GB) is not opened at once: a window says how much memory it needs and offers **Open anyway**. If you open it anyway, the computer may become very slow, or the system may close EyeCanSee. The choice holds for that file until EyeCanSee is closed (see [Viewing images](viewer.md)). **Cancel** is the default (also with **Enter** and **Esc**) and closes the editor.

## The page

- **Tools** (the column on the left): one button per tool, two a row, then ![Rotate 90° anticlockwise](icon://rotate-ccw-square) and ![Rotate 90° clockwise](icon://rotate-cw-square), ![Resize](icon://scaling) and ![Filters](icon://wand-sparkles). The tool in use is highlighted. Point at a button to see its name and key; on a button that is off you also see why. In a window too low for the column, it scrolls with the mouse wheel.
- The column can be detached: drag it by the dots at its top, or click the button beside them, and it becomes a small panel over the image, which you move by its dots wherever it is handy; it always stays inside the editor. In an editor too low for the panel, it is shown as the column on the left until there is room again, then it goes back where it was. In a window too low for the tools column, the button beside the dots is grey: make the window bigger to detach the column. Drag it back to the left edge, or click the button beside its dots, to attach it again. The next time, the editor opens with the column where you left it.
- **Properties bar** (top): ![Undo](icon://undo-2) and ![Redo](icon://redo-2), then the style of the selected object, or of the next one the tool will draw; with the crop tool, the crop controls. See [Colours, lines and the eyedropper](editor-colors.md). On the right: ![Copy](icon://copy), ![Close](icon://x) and **Save copy** (or **Overwrite…**, short for Overwrite the original…, if chosen in the [Options](options.md)) with its arrow ![More ways to save](icon://chevron-down).
- **Status bar** (bottom): the file name, the page being edited of a TIFF with several, the size of the result in pixels, a short hint for the tool, the zoom with its slider, and the **Keys** button. While the editor works on something in the background (resizing the image, copying the chosen area, preparing a pasted image or a save), the status bar says which, in yellow.

## The tools

| Tool | Key | Page |
|---|---|---|
| ![Select](icon://mouse-pointer-2) Select | V | this page |
| ![Area](icon://square-dashed) Area | M | [Selecting an area](editor-marquee.md) |
| ![Arrow](icon://move-up-right) Arrow | A | [Lines and arrows](editor-lines.md) |
| ![Line](icon://slash) Line | L | [Lines and arrows](editor-lines.md) |
| ![Freehand](icon://pencil) Freehand | P | [Pen, highlighter and shapes](editor-draw.md) |
| ![Rectangle](icon://square) Rectangle | R | [Pen, highlighter and shapes](editor-draw.md) |
| ![Ellipse](icon://ellipse) Ellipse | E | [Pen, highlighter and shapes](editor-draw.md) |
| ![Highlighter](icon://highlighter) Highlighter | H | [Pen, highlighter and shapes](editor-draw.md) |
| ![Spotlight](icon://spotlight) Spotlight | S | [Magnifier and spotlight](editor-lens.md) |
| ![Text](icon://type) Text | T | [Text, bubbles and steps](editor-text.md) |
| ![Speech bubble](icon://message-circle) Speech bubble | U | [Text, bubbles and steps](editor-text.md) |
| ![Step numbers](icon://list-ordered) Step numbers | N | [Text, bubbles and steps](editor-text.md) |
| ![Stamps](icon://stamp) Stamps | K | [Stamps](editor-stamps.md) |
| ![Magnifier](icon://search) Magnifier | Z | [Magnifier and spotlight](editor-lens.md) |
| ![Cover](icon://eye-off) Cover | B | [Covering parts of an image](editor-cover.md) |
| ![Rotate and crop](icon://crop) Rotate and crop | C | [Rotate and crop](editor-crop.md) |

The tool keys are single letters, without Ctrl. They do nothing while you are typing in a field.

## Selecting and changing objects

Everything you draw stays a separate object until you save: you can move it, change its style or delete it at any time.

1. Choose ![Select](icon://mouse-pointer-2) **Select** (V).
2. Click an object to select it. The properties bar shows its style; change it there.
3. Drag the object to move it. Drag a corner or an end to resize it; hold Shift to keep the proportions of a box. A pasted piece keeps its proportions without Shift, and Shift frees them (see [Selecting an area](editor-marquee.md)).
4. Drag the round handle above the selected object to rotate it around its centre; hold **Shift** to turn it 15° at a time. Its angle is also in the properties bar, from -180° to 180°, to type or drag. Every object rotates: lines and arrows round their middle point (curved ones too), speech bubbles with their tail, step numbers (a number left crooked after rotating the image is straightened this way) and every filter. A freehand stroke has no angle in the properties bar: it turns only by its handle, and with Shift 15° at a time from where it was.
5. Press **Del**, or click ![Delete](icon://trash) in the properties bar, to remove it.

Good to know:

- With a drawing tool, a click selects only an object of that tool's kind (an arrow with Arrow, a step with Step numbers). Anywhere else the tool does its own work, even on top of other objects.
- The corners and the round handle of the selected object can be dragged with any tool. On a rotated object the corners turn with it.
- A shape, line or bubble drawn entirely on the dark area around the image is not kept: only what reaches the image stays.
- A rectangle or an ellipse with no fill is picked by its border, not by its empty inside.
- Filters, highlighters and spotlights lie under the other objects: a click picks them only where no other object is.
- Objects are stacked in the order you draw them. With an object selected, ![Bring to front](icon://to-front) **Bring to front** and ![Send to back](icon://to-back) **Send to back** in the properties bar put it over all the others or under them; each is one step of Undo. Filters, highlighters and spotlights always lie under the other objects, so they do not have these buttons.
- Changing tools deselects the object (except when you choose Select).

## Copying and duplicating an object

- With an object selected, **Ctrl + C** copies the object, not the whole image, and **Ctrl + V** pastes it a little lower and to the right; each time you paste again, the copy goes a little further. The object copied also pastes into another image opened later in the editor: in the same place if all of it fits, otherwise in the middle, at the same size in pixels.
- **Ctrl + D** duplicates the selected object, a little lower and to the right.
- The copy stays selected, with the Select tool chosen, so you can drag it where you want at once. Each copy is a step of Undo. A step number copied takes the next number.
- Just after you draw an object it is selected, so **Ctrl + C** copies that object. To copy the whole image, use the ![Copy](icon://copy) **Copy** button, or press Esc to deselect the object and then **Ctrl + C**.
- The object copied does not go on the clipboard: it pastes only in EyeCanSee. A copy of the whole image or of an area made afterwards, also in the viewer, takes its place: **Ctrl + V** pastes the last thing copied. If after copying the object you switch to another program and there is an image copied in another program on the clipboard when you come back, **Ctrl + V** pastes that image, even if you copied it before the object.
- While you type a text, **Ctrl + C** and **Ctrl + V** copy and paste the letters, and **Ctrl + D** does nothing.

## Undo and redo

![Undo](icon://undo-2) **Undo** (**Ctrl + Z**) and ![Redo](icon://redo-2) **Redo** (**Ctrl + Y** or **Ctrl + Shift + Z**) go back and forward through every change, rotation and crop included. While you type in a text field, **Ctrl + Z** undoes the typing in that field. The editor keeps the last 1,000 changes, fewer when they include large pasted images: the oldest are dropped first, and you can always go back at least one step.

## Resizing the image

![Resize](icon://scaling) **Resize** (**Ctrl + Alt + I**) changes the size of the image, for example to make a marked-up screenshot smaller for a document.

1. Click ![Resize](icon://scaling) **Resize**. The window shows the size of the result now.
2. Type the new width or height, in **pixels** or in **percent** of the size now. With **Keep the proportions** on (the default), the other side follows.
3. Choose the **Filter**, if you like: Lanczos (the sharpest) to make it smaller, Catmull-Rom to make it larger, unless you choose another one. **Nearest pixel** keeps the hard edges of pixel art.
4. Click **Resize** (or press Enter).

What you drew follows the image: arrows, boxes, texts and the widths of the lines grow or shrink with it, and so does the crop. The tools then work in pixels of the new size.

Good to know:

- **Undo** (**Ctrl + Z**) takes the image back to the size it had, in one step. Resizing again always starts from the original, so the image never loses quality twice.
- With the image rotated by an angle (see [Rotate and crop](editor-crop.md)) the proportions stay as they are: changing them would distort it.
- The new size goes into the saved file's metadata, with the camera, the date, the place and the rest listed in [Saving an edited image](editor-save.md). An Ultra HDR photo stays HDR.
- At most 20000 pixels per side and 200 megapixels in all (or the size of the photo, if it is larger). To resize many images at once use [Converting and resizing images](convert.md).

## Moving around the image

- Mouse wheel (or **Ctrl + wheel**): zoom around the pointer.
- **+** and **−**: zoom around the middle. **0** or a double click: everything in view.
- In the status bar, click the percentage and type another (for example **37** and **Enter**; **Esc** leaves it as it was), or drag the slider beside it, with marks on round zooms (10%, 25%, 50%, 100%, 200%…), as in the [viewer](viewer.md).
- Drag with the right or middle button to move the view. With Select, dragging on an empty spot moves the view too.
- The zoom buttons ![Zoom in](icon://zoom-in) and ![Zoom out](icon://zoom-out) are in the status bar.

## Keys

The **Keys** button in the status bar lists the keys and mouse moves of the editor in groups with a title, in two columns: under **Now** those of the tool in use, then those of every tool (**Tools**, **View**, **Edits**, **File**). Point at it to see the list, or click it to keep the list open.

- ![Copy](icon://copy) **Copy** (or **Ctrl + C** with no object selected) puts the whole result, at full size, on the clipboard, to paste in another program. With Area it copies only the chosen area. With an object selected, **Ctrl + C** copies the object (see above).
- **Ctrl + D** duplicates the selected object.
- **Ctrl + R** and **Ctrl + Shift + R** turn the image a quarter turn to the right or left.
- **Ctrl + Alt + I** opens Resize.
- **Esc** does one thing at a time: it stops the eyedropper or a drag (what the drag did goes back: the object where it was, the view as it was; what was done before it stays), ends the text being typed, deselects the area or the object. When there is nothing left to stop, it closes the page.

## Closing

![Close](icon://x) **Close**, the window's ✕ or Esc close the page. If there are unsaved changes, EyeCanSee first asks whether to **Save** (the main save: a copy, as Save copy does, unless Overwrite is chosen in the Options; the page closes once the file is written), **Save as…** or **Don't save**; **Cancel** goes back to the page. See [Saving an edited image](editor-save.md). With **The window's ✕ goes back to the grid** off in [Options](options.md), the window's ✕ closes EyeCanSee too, after the same question.

## Phones and servers

An image on a phone or a server is edited in a copy on this computer, and the status bar says so. When you save, the result is sent back. See [Saving an edited image](editor-save.md).
