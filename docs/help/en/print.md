# Printing

EyeCanSee prints images and PDF documents. Its **Print** window shows each sheet as it will be printed, and there you choose how it goes on the paper and which sheets to print. Then the system's print window opens, where you choose the printer, the paper and the copies.

![The Print window](../img/print.webp)

## What is printed

- **In the viewer**, **File > Print…** or **Ctrl + P** prints the image or the PDF document shown, as you see it: an image with the rotation shown, also when it is not saved yet, and a PDF with the layers you chose.
- **In the grid**, select one or more images and PDF documents, then **File > Print…** or **Ctrl + P**.

Each image or page goes on a sheet of its own.

On Linux, while EyeCanSee prepares a print, **Esc** cancels it and nothing reaches the printer: it works until the pages are handed to the system, also after you press **Print** in the system's window.

If you close EyeCanSee (the window's ✕) while it prepares a print, it asks first. **Keep preparing** (highlighted, **Esc** too) lets it go on. **Close EyeCanSee** cancels the print, as **Esc** does, and closes: nothing reaches the printer.

On Windows the sheets go to the printer one at a time. To stop a print, cancel it from the system's print queue (on Windows 11: **Settings > Bluetooth & devices > Printers & scanners**, the printer, **Open print queue**): if you cancel halfway, some sheets may still come out.

If you close EyeCanSee (the window's ✕) while the sheets are going to the printer, it asks first. **Keep printing** (highlighted, **Esc** too) lets it go on. **Close EyeCanSee** stops the print and closes at once: the sheets already sent to the printer may still come out, the others are not printed.

## The Print window

At the left there is the sheet, with the image or the page where it will be printed; the dashed line is the edge the printer reaches. Under it you read the size on paper, and in brackets how large that is compared with the true size. With more than one sheet, the arrows show the others.

At the right, in the first box, you choose how everything goes on the sheets. The scaling, the position and the margin stay for the next print.

- **Image scaling** and **PDF scaling** (each only when there are images, or PDFs, to print):
  - **None**: the true size, made smaller only if it is larger than the paper. This is how PDFs start: an A4 form comes out the same size. If the printer does not reach the edge of the paper, a few millimetres at the edges of the page may not come out.
  - **Shrink to printable area**: only what goes past the edge the printer reaches is made smaller. This is how images start: the whole image, and a small one is not enlarged.
  - **Fit to printable area**: made larger or smaller, up to the edge the printer reaches, with nothing cut off.
  - **Fill, cutting the edges**: the sheet is filled, and what goes past it is cut off. **Position** says which part stays.
- **Position**: in the middle, at a side or in a corner of the sheet.
- **Margin**: the space left empty on each side, in millimetres, besides the edge the printer cannot reach. With the scaling **None** it does not make the image or the page smaller: it only moves it, when the position is at a side or in a corner and there is room on the sheet.

The sheet always turns like the image or the page.

With more than one sheet, the box **Sheets to print** under it says which ones:

- **All**.
- **Only the page open in the viewer**, when you print a file with several pages from there.
- **These**: write their numbers, for example `1-3, 5`. They are the numbers under the sheet at the left, from the first of the whole print, also when it has several files.

With more than 200 sheets the window says that getting them ready can be slow and use a lot of memory.

**Print…** (**Enter**) opens the system's print window; **Cancel** (**Esc**) closes the window without printing. The sheet shown is the paper of your last print, A4 the first time: if you then choose another paper, the same choices apply to it and the size can change.

## Things to know

- Of an animated image, the viewer prints the frame shown, the grid the first one.
- Of a TIFF with several pages, the grid prints every page, one per sheet; from the viewer only the page shown is chosen at first, and in the Print window you can choose the others. Each page keeps its own size and orientation.
- Thumbnails inside a TIFF do not count as pages. A RAW or DNG file prints as a single sheet.
- If a page cannot be read, the others are still printed and a message says how many are missing. If the phone with the files is unplugged or stops answering, the sheets already read are printed, and the message says why and how many images or pages were not printed. The same happens if the phone comes back locked.
- Videos, audio files, 3D models and CAD drawings are not printed: when they are among the files selected, they are left out and the status bar says how many. To print a model or a drawing, save it as an image first with **Save as…** (see [Save as](save-as.md)).
- An image open in the editor is printed after saving it and closing the editor.
- PDFs protected by a password are not printed from the grid, and EyeCanSee says so: open them in the viewer, type the password and print them from there.
- A PDF whose author does not allow printing it is left out, unless you choose otherwise in the [Options](options.md), in the **PDF** tab. Without the PDF engine (see [Add-ons](components.md)) PDF documents are left out too.
- A PDF document without pages is left out, and EyeCanSee says so.
- On Linux the system's print window is the one of the desktop: where the desktop does not offer one, EyeCanSee says so and does not print.
