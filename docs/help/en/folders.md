# Folders and the side panel

The panel on the left of the window takes you to every place EyeCanSee can open: your bookmarks, the folders of this computer, your disks and phones, and your saved servers. You can make it wider or narrower by dragging its right edge.

![Folders and the side panel](../img/side-panel.webp)

## The parts of the panel

- **Bookmarks**: your bookmarks, in the order of **Bookmarks > Configure…**. A click opens one, a right click offers **Open**, **Configure…** and **Remove from the bookmarks**. This part appears only when you have a bookmark. See [Bookmarks](bookmarks.md).
- **Devices**: the disks, USB sticks, SD cards ![Disk](icon://color-disk) and Android phones ![Phone](icon://color-phone) connected to the computer. This part appears only when something is connected. See [Disks and USB sticks](devices.md) and [Android phones](phone.md).
- **Network**: the shared folders of the network (a NAS, another computer) this computer reaches, and on Windows those opened lately by their address ![Server](icon://color-server). This part appears only when it has something. See [Disks and USB sticks](devices.md).
- **Servers**: the servers saved in **File > Server manager…** ![Server](icon://color-server). See [Servers (FTP and SFTP)](servers.md).
- **This computer**: the folder tree of this computer. The internal disks of the computer ![Internal disk](icon://color-internal-disk) are here too: see [Disks and USB sticks](devices.md).

## Opening a folder

Click the name of a folder: the grid shows what is inside it, and the folder opens in the tree to show its subfolders. The small arrow in front of a folder opens or closes it without changing the folder shown in the grid. A folder's subfolders are read only when you open it, so phones and servers stay quick.

When you change folder in another way (from the grid, the address bar or a bookmark), the tree opens down to that folder and highlights it.

## Devices and servers

- A click on a device opens it. On Linux a disk that the system has not opened yet has a dimmed name: a click opens it.
- A click on a saved server connects to it and opens its folder. A right click offers **Close connection** and **Edit…**. If your saved servers are protected by a master password, the panel shows **Unlock the saved servers…** until you type it (see [Saved passwords](passwords.md)).
- When you go back to a phone or a server with a click in the panel, after another place, EyeCanSee opens the folder you were last in there. It remembers that folder as long as EyeCanSee stays open, or until you close the server's connection (for a saved server, only if that folder is inside the server's own folder). If that folder is gone, it opens the first folder, as the first time. The panel shows that folder under the name of the phone, the server or the disk ![Folder](icon://color-folder), as **This computer** does under your home: one click takes you back there. Each shared folder of the **Network** block does the same with the last folder you opened inside it. The phone, the server or the disk that is open shows its folders under its name instead, down to the one you are in.
- A click on a USB stick or an external disk in the panel opens the folder you were last in there, if it is still there; otherwise its root.
- While a phone or a server is open, **This computer** shows your home folder ![Home](icon://color-home) and the last folder of the computer you were in (with a server or a phone opened directly, also the drives of the computer): one click takes you back there.

## The right-click menu of a folder

A right click on a folder in the tree offers **Open**, **New folder inside…**, **Cut**, **Copy**, **Paste into this folder** (when you have copied something), **Add this folder to the bookmarks** (see [Bookmarks](bookmarks.md)), **Find duplicates…**, **Encrypt with a password…** (see [Encrypting files and folders](encrypt.md)), **Rename…**, **Delete…** and **Delete for good…**. See [Copying and moving](copy-move.md), [Renaming and new folders](rename.md), [Deleting and the trash](delete.md) and [Finding duplicates](duplicates.md).

The top folder of a disk, a phone or a server, and the storage areas of a phone, cannot be renamed or deleted; they can become bookmarks.

## Keys

In the folder tree:

| Key | What it does |
|---|---|
| Down, Up | Next, previous folder |
| Right | Opens the folder; if it is already open, goes to its first subfolder |
| Left | Closes the folder; if it is already closed, goes to the folder above |
| Backspace | Parent folder |

Among the devices: **Down** and **Up** change device (Down on an open device enters its first folder), **Right** and **Left** open and close it, **Enter** opens it in the grid.

**Tab** goes round the parts of the window: in the grid it goes to the next item, and from the last one to the bookmarks, if there are any, then to the devices and the network folders; among these to the next one, and from the last one to the tree; from the tree in one press, whatever folder is selected (in the tree you move with the arrows), to the box of a work under way, if there is one, and otherwise straight back to the grid. **Shift + Tab** goes the other way: from the tree straight to the last network folder, or without network folders to the last device, or without devices to the last bookmark. When you reach the tree, the folder open in the grid is selected, and the tree does not move. The part that receives the keys has a thin frame, and its selection is solid blue; in the other parts the selection is paler.
