# Printing

EyeCanSee prints images and PDF documents through the system's print window, where you choose the printer, the paper, the copies and the pages.

## What is printed

- **In the viewer**, **File > Print…** or **Ctrl + P** prints the image or the PDF document shown, as you see it: an image with the rotation shown, also when it is not saved yet, and a PDF with the layers you chose.
- **In the grid**, select one or more images and PDF documents, then **File > Print…** or **Ctrl + P**.

Each image or page goes on a sheet of its own. With more than 20 sheets EyeCanSee first asks whether to print them all; with more than 200 it also says that getting them ready can be slow and use a lot of memory.

On Linux, while EyeCanSee prepares a print, **Esc** cancels it and nothing reaches the printer: it works until the pages are handed to the system, also after you press **Print**.

If you close EyeCanSee (the window's ✕) while it prepares a print, it asks first. **Keep preparing** (highlighted, **Esc** too) lets it go on. **Close EyeCanSee** cancels the print, as **Esc** does, and closes: nothing reaches the printer.

On Windows the sheets go to the printer one at a time. To stop a print, cancel it from the system's print queue (on Windows 11: **Settings > Bluetooth & devices > Printers & scanners**, the printer, **Open print queue**): if you cancel halfway, some sheets may still come out.

If you close EyeCanSee (the window's ✕) while the sheets are going to the printer, it asks first. **Keep printing** (highlighted, **Esc** too) lets it go on. **Close EyeCanSee** stops the print and closes at once: the sheets already sent to the printer may still come out, the others are not printed.

## How it goes on the sheet

- The sheet turns like the image. The whole image is printed, with nothing cut off, and a small image is not enlarged to fill the sheet.
- A PDF prints at its true size: an A4 form comes out the same size. If the printer does not reach the edge of the paper, a few millimetres at the edges of the page may not come out: in **Options > PDF**, **Print scaling**, choose **Shrink to printable area** or **Fit to printable area**.

## Things to know

- Of an animated image, the viewer prints the frame shown, the grid the first one.
- From the grid, every page of a TIFF with several pages is printed, one per sheet; from the viewer, only the page shown. Each page keeps its own size and orientation.
- Thumbnails inside a TIFF do not count as pages. A RAW or DNG file prints as a single sheet.
- If a page cannot be read, the others are still printed and a message says how many are missing.
- Videos, audio files, 3D models and CAD drawings are not printed: when they are among the files selected, they are left out and the status bar says how many. To print a model or a drawing, save it as an image first with **Save as…** (see [Save as](save-as.md)).
- An image open in the editor is printed after saving it and closing the editor.
- PDFs protected by a password are not printed from the grid, and EyeCanSee says so: open them in the viewer, type the password and print them from there.
- A PDF whose author does not allow printing it is left out, unless you choose otherwise in the [Options](options.md), in the **PDF** tab. Without the PDF engine (see [Add-ons](components.md)) PDF documents are left out too.
- A PDF document without pages is left out, and EyeCanSee says so.
- On Linux the print window is the one of the desktop: where the desktop does not offer one, EyeCanSee says so and does not print.
