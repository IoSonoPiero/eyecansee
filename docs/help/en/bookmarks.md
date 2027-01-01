# Bookmarks

Bookmarks take you back with one click to the places you use most: a folder on this computer, a disk, a folder on a phone or a server, or a single photo. They are handy for copying and pasting between a phone, a disk and a server.

## Adding a bookmark

Click the ![Add this folder to the bookmarks](icon://star) **star** next to the address bar: the open folder (in the viewer, the photo shown) becomes a bookmark. The status bar says so for a few seconds.

You can also use **Bookmarks > + Add current folder** in the menu bar (in the viewer **+ Add this image**).

To bookmark a folder without opening it, right-click it in the grid or in the folder tree on the left, and choose **Add this folder to the bookmarks**. It works on one folder at a time: with several items selected the entry is greyed out.

A new bookmark takes the name of the folder or the photo; for the top of a disk or a phone, the name of the device. A place that is already a bookmark is not added twice: the star is lit, and the menu item is greyed out.

## Opening a bookmark

![Bookmarks](../img/bookmarks-menu.webp)

- Click ![Bookmarks](icon://bookmark) **Bookmarks**, the drop-down just after the star, and choose a bookmark. Pointing at a bookmark shows its address.
- Or use the **Bookmarks** menu in the menu bar.
- Or click it in the **Bookmarks** block at the top of the panel on the left (see [Folders and the side panel](folders.md)). The block is there as soon as you have a bookmark. Each bookmark has an icon for where it is: a folder ![Folder](icon://color-folder), a photo ![Photo](icon://color-picture), a disk or USB stick ![Disk](icon://color-disk), a phone ![Phone](icon://color-phone) or a server ![Server](icon://color-server). The bookmark of the place open is highlighted. **Tab** reaches the block from the last item of the grid; **↓** and **↑** move between the bookmarks and **Enter** opens the one highlighted.
- Or press **Ctrl + Shift + D**: the drop-down opens; the **Down** arrow enters the list and **Enter** opens the chosen bookmark.

A bookmark opens exactly as if you typed its address in the address bar: a server asks for its password or the master password as usual, and if you rotated a photo and did not save it, EyeCanSee first asks what to do.

## Removing a bookmark

When the open place is a bookmark, the star is lit and filled, ![Remove from the bookmarks](icon://star-filled): click it to remove the bookmark. The status bar says so.

In the **Bookmarks** block of the panel on the left, a right click on a bookmark offers **Open**, **Configure…** (see below) and ![Remove from the bookmarks](icon://star-filled) **Remove from the bookmarks**.

On a folder that is already a bookmark, the right-click menu offers ![Remove from the bookmarks](icon://star-filled) **Remove from the bookmarks**, with the filled star, in place of Add, which has the empty one.

## Configure

**Configure…**, at the bottom of the drop-down and of the Bookmarks menu, and in the right-click menu of a bookmark in the panel on the left, opens the list of your bookmarks, one box each, with the name and the address under it:

- ![Change name and address](icon://pencil) changes the name and the address. **Done** or **Enter** ends the change; with no address, or with the address of another bookmark, **Done** is off. A password typed in the address is not kept.
- ![Move up](icon://chevron-up) and ![Move down](icon://chevron-down) move the bookmark up or down in the list (and in the panel on the left).
- ![Remove from the bookmarks](icon://trash) removes it.

The changes are saved when you close the window with **Close** or **Esc**.

## Good to know

- A bookmark whose place no longer exists, or whose disk or phone is not connected, is never removed by itself: choosing it says why it cannot be opened, and it stays in the list for when the device is connected again.
- A bookmark to a server folder that no longer exists opens the saved server's folder instead, or else the folder where the server starts.
- Bookmarks are saved with the other settings, in `settings.json`; a server's address is kept without its password.
