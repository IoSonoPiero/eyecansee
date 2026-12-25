# Copying and moving

Copies or moves files and folders, with everything inside them, to another folder: on the same disk, on another disk, on a phone or a server, even from one device to another. Moving a folder of the phone to the computer, or photos from the computer to a server, works the same way.

## Copy or move

1. Select the files or folders (see [Selecting files](selection.md)).
2. Press **Ctrl + C** to copy them, or **Ctrl + X** to cut them (to move them). You can also click ![Copy](icon://copy) or ![Cut](icon://scissors) in the toolbar, or use the **Edit** menu or the right-click menu.
3. Open the folder where they should go: on this computer, a disk, a phone or a server (see [Folders and the side panel](folders.md)).
4. Press **Ctrl + V**, or click ![Paste](icon://clipboard-paste), or choose **Edit > Paste**. When it ends, what was pasted is selected in the folder (the last item, if there are several).

To paste straight into a folder without opening it, right-click it (in the grid or in the tree) and choose **Paste into this folder**. In the viewer, **Ctrl + C** copies the image to the clipboard, for another program (see [The viewer](viewer.md)); to copy the file shown use **Edit > Copy file**, and **Ctrl + X** cuts it. **Ctrl + V** and **Edit > Paste** do nothing there: go back to the grid to paste.

## Dragging onto a folder

You can also drag the selected files and folders with the mouse and let go of them on a folder: a folder of the grid, the parent folder (**..**), a folder of the tree on the left, or a place of the side panel (home, a disk, a saved server, the last folder visited on a phone or a server).

![Dragging photos onto a folder](../img/drag.webp)

- Start the drag on a thumbnail or on its name. An item that is not selected is dragged alone. A drag that starts on the empty space around the thumbnails draws the selection rectangle instead (see [Selecting files](selection.md)).
- Beside the pointer a label says how many items you are dragging and, over a folder, what letting go does: **Move to** or **Copy to** that folder, which is framed.
- Without keys the items are moved when the folder is on the same disk, phone or server, and copied when it is on another device, as in the file managers. Hold **Ctrl** to copy or **Shift** to move: what counts is the key held when you let go.
- Hold the drag on a closed folder of the tree for a moment and it opens, so you can reach a folder inside it. Near the top or bottom edge the grid and the tree scroll by themselves.
- **Esc**, or letting go anywhere else, cancels the drag.
- Then it goes as with **Ctrl + V**: the same questions when a name is already there, the same box at the bottom right, the same message at the end. What you copied or cut with **Ctrl + C** or **Ctrl + X** stays ready to paste.
- A folder cannot take items while another copy, or an undo (**Ctrl + Z**), is in progress: wait for it to end. Nothing can be dropped on a trash, on a phone's own name (the list of its storage areas), or on a folder being dragged.

## Dragging to other programs

On Windows and on Linux you can also drag files and folders out of the EyeCanSee window into another program, for example the file manager, an image viewer or a browser.

- Start the drag on a thumbnail or on its name, as above, and move out of the window while holding the button: from there the other program takes over. Let go over it.
- EyeCanSee offers the files only as a **copy**: with most programs the originals stay where they are, even when you let go on a folder of the file manager on the same disk. On KDE with X11 it is Dolphin or the desktop that decides: when you let go they can ask what to do, and **Move here** moves the originals. Choose **Copy here**, or hold **Ctrl** when you let go. Letting go on the trash in Dolphin's side panel puts the originals in the trash, without asking.
- Only files and folders on the computer can go out: those on its disks, and those of a network folder opened through the file manager. From a phone or a server, the label beside the pointer and the status bar tell you: copy them to the computer first, then drag them from there.
- On Linux, if you bring the drag back over the EyeCanSee window, it becomes an EyeCanSee drag again: let go on a folder to move or copy there, as above, or leave the window again for another program. **Ctrl** and **Shift** count when you let go; on Wayland, until then the label shows what happens without keys. On Windows it stays the other programs' drag: letting go over EyeCanSee does nothing.
- Nothing can be dragged into EyeCanSee from other programs.

## What you see

- Copied items get a blue badge ![Copied](icon://color-copied) in the corner of their cell; cut items an orange one with scissors ![Cut](icon://color-cut), and they fade. The status bar says how many are waiting for **Ctrl + V**; the ![Close](icon://x) beside it takes them all out of the copy (see below, "Correcting the copy").
- During the copy a box at the bottom right shows the file being copied, the name of the destination folder (pointing at it shows its whole path), how many files and how much data are done, the percentage, the speed of the last seconds and the time left. With many folders it first says how many items it found while looking inside them.
- The destination folder fills while the copy runs.
- When the copy ends the box goes. A copy or a move that took 10 seconds or more ends with a message (**Copy finished** or **Move finished**): how many files went where (a folder moved whole, on the same disk or inside a phone, counts as a folder), how much data in how long and how fast on average, and how many items were skipped because their name was already there. When the destination is not the open folder, **Open the folder** opens it. If something was left out (except EyeCanSee's trash, which is counted in the summary), the message appears even after a shorter copy and, under those lines, says what: each kind of item under its own heading in bold, with how many there are and their names in order. A shorter move that copied some files but left their originals where they were says so too, with how many. In both cases the title is **Partly copied** or **Partly moved**, with the warning triangle; when nothing at all arrived it is **No file copied** or **No file moved**. The message is short: it gives only the name of the destination folder, and the files left out start from the folder copied (`trip/Moth.jpg`); ![Copy the message](icon://copy) copies it all, with the whole paths. A message too long for the screen scrolls with the mouse wheel; the title and the buttons stay in place. A shorter copy or move with nothing of this to say opens no window. If a conversion ends at about the same time (see [Converting](convert.md)), both end up in one report, **Jobs finished**; then a copy with nothing to say has its line there too (**Copy finished** with how many files, or **Copy cancelled** with how many were done before **Cancel**). A message that comes while another is open waits for it to close.
- If links to folders on a server were left out (see [Known limits](limits.md)), a message at the end says how many and names them (the first ten, then how many more; ![Copy the message](icon://copy) copies every name). A link left out is not copied; in a move it is not deleted either: only what was copied goes, so the link stays where it was, and so do the folders that hold it.
- A file that cannot be read (a server that stops sending it, a file that went away meanwhile or changed size while it was being read, as one that another program is still writing) is left out and the copy goes on with the others. At the end the message names the files not copied, or not moved, each with the reason in a few words, when it is known (![Copy the message](icon://copy) copies the whole reason); in a move they stay where they were, with their folders. The same goes for a file, or a folder with everything in it, that the phone refuses without giving a reason. If the source itself cannot be reached any more (a server gone, a phone unplugged), the copy stops there, and a message with the warning triangle (**Copy stopped**) says how many files had been copied and why it stopped. For a move it also says how many replaced files went to the trash.

## Correcting the copy

- You copied a file by mistake: right-click that file, **Don't copy this file any more** (**Don't cut this file any more** if you cut it; on a folder **Don't copy this folder any more**). It takes out only that one, even if the others are still selected. The others stay ready to paste.
- To take out several at once: select them (click the first, **Ctrl + click** the others), right-click one of them, **Don't copy the 5 selected any more** (the item says how many). There is also **Edit > Don't copy the selected any more**, or **Ctrl + Shift + C** in the grid: it takes out the selected files that have the badge, and does nothing when none of them has it.
- To drop it all: the ![Close](icon://x) in the status bar, **Esc** in the grid or in the panel on the left, or **Edit > Don't copy anything any more**. If the box of the letters or the filter is open, **Esc** closes that first.
- With the pointer on the text in the status bar you see which folder the files come from. A file is taken out on its own in its folder, where its badge shows.
- Taking files out of the copy does not touch them: they stay where they are. The files left go on the clipboard in place of the ones before, so **Ctrl + V** pastes exactly the files with the badge.
- When you take everything out, EyeCanSee also empties the clipboard, so the file manager does not paste those files either; if you have copied something else in another program meanwhile, the clipboard stays as it was.

## When a name is already there

If an item with the same name is already in the destination, EyeCanSee asks what to do:

- **Replace**: the file there is replaced. On this computer's disks it goes to the trash (on Windows with the Recycle Bin turned off, the hidden `.EyeCanSee-trash` folder next to it; see [Deleting and the trash](delete.md)), and undoing the paste brings it back; phones and servers have no trash, so there it is deleted. For a folder the button is **Merge**: its contents go into the folder already there, and files with the same name are replaced in the same way. If EyeCanSee is forced to close while it replaces a file, the file that was there is kept: when you open that folder again it has its name back or, if the new file is already in place, it is next to it as "name (2)".
- **Skip**: this item is not copied.
- **Keep both**: the new one becomes "name (2)".
- **Cancel**: nothing is pasted.

On Windows, on FAT and exFAT disks, on phones, on an SFTP server that ignores capitals and on an FTP server that ignores them or cannot say, a name that differs only in capitals ("IMG_001.JPG" and "img_001.jpg") is the same name, and EyeCanSee asks; **Replace** keeps the name already there. Elsewhere the two are different names, but **Keep both** never gives a name that differs only in capitals from one already there.

With several such items, tick **Do the same for all the other names already there** to answer once.

On Linux, in a folder opened through the file manager's connection (gvfs, for example a network folder opened from the Files app, or a phone when the direct connection fails, see [Android phones](phone.md)), **Replace** and **Merge** are not offered, and the window says why: there replacing a file can lose the original. Choose **Keep both** or **Skip**; a move there also keeps both.

## Cancelling

**Cancel** in the box stops the copy. The files already copied stay; the file being copied is not left half-written. When copying to a phone, Cancel waits for the end of the file being copied, because a phone that receives half a file stops answering. If a cancelled move had already replaced some files, a message says how many went to the trash.

Closing EyeCanSee (the window's ✕) during a copy or a move asks first (**Close EyeCanSee?**), and the window says what happens to the files. **Keep copying** (**Keep moving** in a move; highlighted, also **Esc**) lets the copy go on, and EyeCanSee stays open when it ends. **Close EyeCanSee** cancels it as **Cancel** does, and EyeCanSee closes as soon as it has stopped: when copying to a phone, after the end of the file being copied. In a move, the originals not deleted yet stay where they were.

## Undoing a move or a copy

**Ctrl + Z** in the grid or in the panel on the left, or **Edit > Undo move** (**Undo copy** after a copy), undoes the last move or copy of files, made by dragging or with **Ctrl + C**, **Ctrl + X** and **Ctrl + V**.

- Undoing a move puts the files and folders back in the folder they came from, under their own names. If the move had left a folder in place because of a name ending in a space, undoing it sends the copies of its files to the trash.
- Undoing a copy moves the copies to the trash (see [Deleting and the trash](delete.md)); the originals stay where they are.
- Only the last move or copy can be undone, and only once. It stays ready while you open other folders.
- Only between folders of this computer's disks, external disks included. After a move or a copy with a phone or a server, or with a folder opened through the file manager's connection (gvfs), **Undo** is greyed out, and its tip says why.
- An item changed, renamed or removed since the move or the copy is left as it is; so is an item whose folder of origin now holds another one with the same name. A folder counts as changed when something inside it was added, removed or changed. A message at the end names them (the first ten, then how many more; ![Copy the message](icon://copy) copies every name, with the whole paths). With nothing left out, the status bar says how many items were put back or sent to the trash.
- In a folder merged into one already there (**Merge**), only what the move or the copy brought is undone: what was there before stays.
- A file that replaced another (**Replace**) is undone too, and the file it replaced comes back from the trash to its place. If the file that replaced it is left as it is, or the file replaced is no longer in the trash, it stays where it is, and the message names it.
- Moving back from another disk copies the files again: after a moment a box at the bottom right shows how far it is, and **Cancel** stops it. What another program puts into a folder meanwhile, or changes there, stays where it is with its folder, and the message at the end names it. What was not put back yet can still be undone with **Ctrl + Z**. If you close EyeCanSee (the window's ✕) while it puts things back, it asks first. **Keep undoing** (highlighted, also **Esc**) lets it go on. **Close EyeCanSee** stops it as **Cancel** does, and EyeCanSee closes as soon as it has stopped: what has not been put back yet stays where it is and can no longer be undone. If a disk stops answering and the undo does not stop within 40 seconds, EyeCanSee closes all the same: the item it was copying back stays, hidden, next to its place, as ".name.eyecansee-back" (never under its own name, where it would look whole), and the diagnostic log, if it is on (see [Options](options.md)), names it.
- In the viewer, **Ctrl + Z** undoes the turns and flips not saved (see [Rotating and flipping](rotate.md)).
- After a **Save** of the pages of a PDF (see [PDF documents](pdf.md)), **Ctrl + Z** in the grid, or **Edit > Undo save**, undoes that: the original comes back from the trash, and the version saved goes there.

## Things to know

- A photo's `.xmp` file (its "sidecar", see [Image information](metadata.md)) goes with it, even from one device to another: with **Keep both** it takes the photo's new name ("IMG_0001 (2).CR2" with "IMG_0001 (2).CR2.xmp"), with **Replace** it replaces the one there. A name taken only by an `.xmp` file in the destination counts as a name already there. Cancelled halfway, a photo is never left without its own `.xmp` file in the folder it came from.
- Each copy or cut is pasted once: to paste again, copy again.
- After you copy something else in another program, **Ctrl + V** and Paste no longer paste the items copied in EyeCanSee. It notices at the first **Ctrl + V** (or Paste), or when you copy an image or a frame in the viewer: the badges and the text in the status bar go away.
- Pasted into the folder they came from, copies become "name (2)"; a move does nothing. This also holds when that folder is reached through a link, or opened as another source: on this computer, or on the same SFTP server. Where EyeCanSee cannot tell (the same server opened through SFTP and through FTP), a move answered **Replace** or **Merge** that would replace an item with itself stops before writing or deleting anything, and says so.
- A copy that fails, for example because the disk is full, leaves nothing half-written: the file being copied is removed, and a file it was replacing stays as it was. For this reason, while a file is being replaced, the disk needs room for both versions.
- A new file gets its name only once it is whole. If the copy stops (**Cancel**, an error, a full disk, EyeCanSee closed with the window's ✕), EyeCanSee removes at once what it had written of the file in progress. Only if EyeCanSee is closed by force, the power goes, or the disk or the server disappears, that piece stays next to its place as a hidden file whose name contains `.eyecansee-paste-`. It also stays if the disk or the server does not allow deleting it. It is not a whole file, and EyeCanSee neither shows it nor removes it: you can delete it with a program that shows hidden files (File Explorer on Windows does). On FTP servers and in folders opened through gvfs a half-written file can be left under its own name. On a phone connected to Linux the piece is left as a hidden file, with `.EyeCanSee-part-` in its name: EyeCanSee removes it by itself when you open that folder again, unless the file is already whole.
- On this computer the old file goes to the trash only once the new one is whole, and the new one takes its place with the permissions and attributes of the old one. If the trash refuses the old file, that file is not replaced and stays as it was, the one pasted stays where it was, and the rest is pasted: the message at the end names the files not replaced, and why. A file reached through a link, one with more than one name (hard links), or one in a folder where nothing new can be made does not go to the trash: the new content is written into it, as before, so the link and its other names show it. A read-only file is not replaced, and the message says so.
- Moving on the same disk only changes the place, at once. Between different devices, EyeCanSee copies everything first and deletes the originals only after the copy worked; the originals do not go to the trash. Only what was copied is deleted, file by file, then each folder left empty, and the box says how many files have gone; **Cancel** stops there, and what has not gone stays where it was. Something that arrives in a folder while the folder is being moved (a photo taken on the phone meanwhile) stays where it was, with its folder, and a message at the end names it (the first ten, then how many more; ![Copy the message](icon://copy) copies every name). A link to a folder inside a folder moved from this computer or from an SFTP server is removed once what it leads to has been copied; the folder it leads to stays.
- Copies inside the same phone are made by the phone itself, except files of 32 MB or more between the internal storage and the memory card and, on Windows, very big files copied inside one storage: those go through this computer, with a real progress bar, and need free space on it. A copy inside one storage of the phone keeps EyeCanSee waiting, with a window in the middle, until the phone is done, and **Cancel** there stops after the file being copied (see [Android phones](phone.md)).
- A folder cannot be pasted inside itself, not even through a link or from another source on this computer or on the same SFTP server. Nothing can be pasted into a trash or onto the list of a phone's storage areas, and items inside a trash cannot be copied.
- A folder moved takes its EyeCanSee trash along (see [Deleting and the trash](delete.md)); a copy leaves it out, and the summary at the end counts it among the items skipped. EyeCanSee cannot tell its trash from a folder of yours with the same name, `.EyeCanSee-trash`: a copy leaves that out too.
