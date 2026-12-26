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

## Editing the pages

**Ctrl + E**, or **Edit pages…** in the **Image** menu and in the right-click menu, shows all the pages of a PDF, small, to rotate, move and remove them, or to copy some of them into a new file. The PDF changes only when you save.

A click on a page ticks it, another click unticks it; **Shift** + click ticks all the pages up to it. Opened from the viewer, the page you were on is already ticked. The buttons at the top work on the ticked pages:

- **Rotate**: a quarter turn to the right or to the left.
- **Remove**: the pages go away at once, and **Undo** brings them back. At least one page must stay.
- **Undo** and **Redo**: every change, one at a time.
- **Restore all**: all the pages, not only the ticked ones, go back to how they were when you opened them here, including those removed. **Undo** brings your changes back.

To move pages, drag one: the line shows where it goes. If it is ticked, the other ticked pages go with it. A page that has changed place says under it which one it was in the file. The bar at the bottom shows the name of the PDF, how many pages are ticked and how a save went.

**Save**, at the top right, writes the changes over the PDF. **Save as…**, in the menu of the arrow ![More ways to save](icon://chevron-down) next to Save, puts them in another file, whose name and folder you choose, also on another disk, a phone or a server: it proposes the name of the PDF with "(edited)", in the same folder. **Extract pages…**, at the top next to the trash can, copies the ticked pages into a new file next to the PDF, as you see them, named after their numbers in the PDF ("scan (pages 2-4).pdf"). A new file never takes the place of one already there: if the name is taken, " (2)" is added. **Esc** or ![Close](icon://x) goes back; with changes not saved it asks first, and so does the window's ✕.

What happens when you save:

- **Save** asks before writing, and says where the original goes: to the trash, as when you delete it (see [Deleting and the trash](delete.md)). The new PDF is made and checked first, and only then takes the place of the original: if something goes wrong, the original stays as it was.
- While the new PDF is made a window says so. A large PDF can take up to two minutes, and other PDFs wait in the meantime. **Cancel**, **Esc** or the window's ✕ give it up: nothing has been written.
- If another program has changed the PDF in the meantime, nothing is saved, and a message says so.
- In the grid, **Ctrl + Z** right after a **Save** brings the original back and sends the version saved to the trash. Only on this computer's disks, and only if the file has not been changed since.
- On a phone or a server the original is deleted or goes to its trash folder, as chosen in the [Options](options.md). If the sending fails, the original there is unchanged and the new PDF is kept on this computer: a message says where, and lets you try again.
- With **The window's ✕ goes back to the grid** on, the ✕ while the PDF is being written closes the page once the file is saved. To close EyeCanSee, click the ✕ again.
- If you close EyeCanSee while the PDF is being written, it asks first: **Close EyeCanSee** closes once the file is saved, **Keep saving** (highlighted, **Esc** too) leaves everything as it is. If the save finishes successfully before you answer, EyeCanSee closes by itself. If the save never ends, click the ✕ again: **Keep waiting** (highlighted, **Esc** too) leaves everything as it is; **Close anyway** closes at once, and the changes not saved yet may be lost. With a phone it may take a few seconds.

**What goes with a page left out**: its form fields and what was written in them, its comments and links, and the descriptions of its pictures for people who cannot see them. The new file usually no longer has them. A field that is also on a page you keep stays there with its value.

**What stays**, even though it can no longer be seen on a page:

- The titles of the bookmarks, also those of the pages left out: they no longer lead anywhere.
- What belongs to the whole document: attachments, names of layers, title and author, and scripts, which can name a field that is gone.
- In a PDF protected by a password or by its author, in one that is badly made, and in some forms made with Adobe's XFA system, what was written in the fields. EyeCanSee tells you before saving.
- In some badly made PDFs, the descriptions of the pictures and the comments. EyeCanSee tells you before saving.

To give the pages to someone without any of this, print them to a new PDF instead.

| Key | What it does |
|---|---|
| Arrows, Home, End, Page Up, Page Down | Move between the pages |
| Space | Tick or untick the page |
| **Shift + Space** | Tick or untick all the pages up to this one |
| **Ctrl + A** | Tick all the pages |
| **Ctrl + R**, **Ctrl + Shift + R** | Rotate right, left |
| **Ctrl + ←**, **Ctrl + →** | Move the ticked pages back, forward |
| Del | Remove the ticked pages |
| **Ctrl + Z** | Undo |
| **Ctrl + Y**, **Ctrl + Shift + Z** | Redo |
| **Ctrl + S**, **Ctrl + Shift + S** | Save, Save as |
| Esc | Close |

Some PDFs cannot be changed, and a line at the top of the pages says why:

- The author of the document does not allow it: EyeCanSee respects it.
- It opens only with the backup engine.
- The PDF engine you have is an older one: update it from **Tools > Options… > Add-ons**.

A PDF with a digital signature can only be saved as a new file, because a change breaks the signature. On a PDF with a password, first open it and type the password.

## Printing

**Ctrl + P**, or **File > Print…**, prints the document. The Print window opens on the page you are looking at, with all the pages chosen: there you can choose some of them, and how they go on the paper. See [Printing](print.md).

## Things to know

- Pages are drawn as you reach them; a page still being drawn shows a grey sheet with a spinner, and one that cannot be drawn says why.
- Of a PDF you can change only the pages (see **Editing the pages**, above): the text and the pictures in them cannot be edited, and a PDF cannot be saved in another format yet.
- The links in a PDF cannot be clicked. Forms are shown with what they already hold, but cannot be filled in.
- The slideshow skips PDF documents.
- EyeCanSee does not become the program that opens your PDF documents unless you choose it. On Windows it is in the **Open with** list of a PDF.
- On Windows, the first time you open a PDF after installing EyeCanSee, Windows may ask which program to open it with: the default program changes only if you choose it there.
- On Linux EyeCanSee is in **Open with** for a PDF only if you tick **Open PDF documents with EyeCanSee**, in **Tools > Options… > PDF** or at the first start: from then on PDFs open with EyeCanSee.
