# PDF documents

PDF documents appear in the grid with their first page as the thumbnail, and open in the viewer with their pages one under the other, as in a PDF reader. They are shown by the PDF engine, an add-on that EyeCanSee downloads once (see [Add-ons](components.md)).

![A PDF document in the viewer](../img/pdf.webp)

## Reading a PDF

Double-click a PDF, or select it and press **Enter**. It opens with its pages as wide as the window, but never larger than 100%: on a wide screen margins stay at the sides. A thin dark strip separates one page from the next.

| Key or mouse | What it does |
|---|---|
| Mouse wheel, two fingers on a touchpad | Scroll the pages; at the end of the last page it stops |
| Down, Up | Scroll a little |
| Page Down, Page Up | The start of the next, the previous page |
| Home, End | The first, the last page |
| **Ctrl** + mouse wheel | Zoom in and out around the pointer |
| + and − | Zoom in and out around the middle of the window |
| 0 | Back to the zoom it opens at |
| 1 | 100%: the size of the page on a screen with 96 dots per inch. On a screen with finer dots the page looks smaller than on paper |
| Drag outside the text | Move the pages |
| →, Space | Next file |
| ←, Backspace | Previous file |
| **Ctrl + Home**, **Ctrl + End** | First, last file |
| F9 | Show or hide the page thumbnails |
| F11 | Full screen |
| Esc | With text selected, deselects it; otherwise back to the grid, or closes EyeCanSee when **The window's ✕ goes back to the grid** is off in the [Options](options.md) |
| Double click outside the text | Back to the grid, or full screen and back, as set in the [Options](options.md) |

On a PDF the mouse wheel always scrolls the pages, also when the [Options](options.md) set it to show the next image; **Ctrl** and the wheel zoom. Without the PDF engine, where the viewer offers to download it, the wheel set this way changes file.

The scroll bar at the right shows where you are in the document; drag it to go further quickly. When the pages are zoomed wider than the window, a second bar at the bottom moves them sideways.

At the left of the pages a strip shows a thumbnail for each page with its number under it. The page you are on is highlighted, and the strip follows it as you scroll; the mouse wheel over the strip scrolls only the strip. A click on a thumbnail brings that page to the top of the window. The button beside the page number in the status bar, **F9** or **View > Page thumbnails** show and hide the strip, and EyeCanSee remembers it. A PDF of a single page has no strip; at full screen it is not there.

The status bar, at the bottom of the window, shows the page that takes most of the window (for example Page 2 / 14), with the size of that page in millimetres (for example 210 × 297 mm). The arrows beside it go to the start of the previous and the next page; to go to a certain page, click the number, type it and press **Enter**. The **Keys** button in the status bar lists the keys.

On a PDF the **View** menu has **First page** and **Last page** (Home, End), then **First file** and **Last file** (**Ctrl + Home**, **Ctrl + End**), and **Page thumbnails** (F9).

Going back to a PDF you have already looked at, it opens where you left it, as long as EyeCanSee stays open.

## Selecting, copying and searching the text

Text is selected by dragging or by double clicking a word, copied with **Ctrl + C** and searched with **Ctrl + F** (regardless of capitals and accents). Documents made only of scans, and those EyeCanSee opens with its backup engine, have no text to select or search. Arabic and Hebrew text may come out in the wrong order. If the author of the document does not allow copying, EyeCanSee respects it, unless you choose otherwise in the [Options](options.md), in the **PDF** tab.

While the search is open, a panel on the right of the pages lists every result: a piece of the sentence with the match standing out, and the page number. A click on a row goes to that result. Drag the panel's edge to make it wider; it closes with the search. A search stops after 1,000,000 results and says **Search stopped: too many results**: the results found until then stay in the list.

## Layers

A PDF with layers (maps, technical drawings) has the **Layers** button in the status bar: a click, or **Ctrl + L**, opens the list of layers on the right, each with its box. Untick or tick a box to hide or show a layer; **All on** and **All off** change them all. The file is not changed: the choice stays while EyeCanSee is open. Search and selection also find the text of hidden layers.

## PDF documents with a password

A PDF that needs a password to be opened has a padlock in the grid in place of its thumbnail. When you open it, EyeCanSee asks for the password, and remembers it only until you close EyeCanSee. The padlock stays in the grid also after the password, so the first page is never saved among the thumbnails.

## Printing

**Ctrl + P**, or **File > Print…**, prints the document. The Print window opens on the page you are looking at, with all the pages chosen: there you can choose some of them, and how they go on the paper. See [Printing](print.md).

## Things to know

- Pages are drawn as you reach them; a page still being drawn shows a grey sheet with a spinner, and one that cannot be drawn says why.
- PDF documents are only shown and printed: they cannot be edited, rotated or saved in another format yet.
- The links in a PDF cannot be clicked. Forms are shown with what they already hold, but cannot be filled in.
- The slideshow skips PDF documents.
- EyeCanSee does not become the program that opens your PDF documents unless you choose it. On Windows it is in the **Open with** list of a PDF.
- On Windows, the first time you open a PDF after installing EyeCanSee, Windows may ask which program to open it with: the default program changes only if you choose it there.
- On Linux EyeCanSee is in **Open with** for a PDF only if you tick **Open PDF documents with EyeCanSee**, in **Tools > Options… > PDF** or at the first start: from then on PDFs open with EyeCanSee.
