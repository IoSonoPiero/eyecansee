# Disks and USB sticks

External disks, USB sticks and memory cards appear in the panel on the left as soon as you connect them, and work like the computer's folders: you can browse, view, copy, move, delete and convert. Phones have a page of their own: [Android phones](phone.md).

## Where they appear

- When you connect a disk, a USB stick, a memory card or a phone, the **Devices** block appears at the top left, with folders you can expand, as in the tree. Disks have the ![Disk](icon://color-disk) icon, phones ![Phone](icon://color-phone).
- Under **This computer** are the computer's folders and its internal disks: on Windows the drives, on Linux the system disk and the other mounted disks.
- Click a device to open it on the right. When you disconnect it, it disappears; if you were looking at it, EyeCanSee goes back to your home folder.

![Disks and USB sticks](../img/devices.webp)

## On Linux

- External disks appear wherever the system mounts them, also in `/mnt`.
- Another disk inside the computer, for example one mounted in `/mnt/data`, has its row under **This computer** as long as it is mounted: one click opens it. The parts of the system (`/boot`, `/home`) have no row of their own: they are in the folder tree.
- A partition the system did not mount by itself (for example because it has its own line in `/etc/fstab`) appears with a dimmed name: one click mounts it and opens it. If needed, the system asks for your password.
- An encrypted USB disk, once unlocked, and a ZFS disk open from the folder tree or the address bar.
- Cameras and iPhones open through the desktop's connection.

## On Windows

- USB sticks, memory cards and disks connected by USB appear with the name they have in File Explorer, for example "Backup (D:)".
- The internal drives (C: and any others) are under **This computer**: one click opens another drive.
- CDs and DVDs do not appear in the panel: open them with **File > Open address…**, for example `E:\` (see [Address bar and Open address](address.md)). Network drives are in the **Network** block (below).
- USB sticks, memory cards and network drives have no Recycle Bin: a file deleted there goes into a hidden `.EyeCanSee-trash` folder next to it, which you can open from EyeCanSee (see [Deleting and the trash](delete.md)).

## Network folders

- The **Network** block, after **Devices**, shows the shared folders of the network (a NAS, another computer) that this computer already reaches, with the ![Server](icon://color-server) icon. It is there only when it has something in it.
- On Linux: the shares mounted as folders (SMB, NFS, sshfs) and those the desktop opened, for example from the Files app (`smb://…`).
- On Windows: the network drives mapped to a letter, with the name they have in File Explorer, for example `Media (\\nas) (Z:)`.
- On Windows, a shared folder you open by its address, for example `\\nas\Media\Films` in the address bar, stays in the block as its share (`\\nas\Media`), the latest at the top, up to 10. To take one away, right-click it and choose **Remove from the list**.
- Under a shared folder you have already been inside, the panel shows the last folder you opened there ![Folder](icon://color-folder), as under a disk: one click takes you back there, and you can drop files on it to copy them there.
- Click a row to open it. EyeCanSee does not look for the computers of the network and does not ask for a user name and password: connect the share from the system first (File Explorer, the Files app), as before.

## Things to know

- If you unplug a disk or a stick while you are in one of its folders, the home folder opens and the bar says so with its name. An image or a video opened from it is closed. If a save, a deletion or other work was running at that moment, the bar or a window also says why it stopped.
- A network folder or a server is shown only while it answers. If it stops answering while you are in one of its folders (the NAS switched off, the Wi-Fi gone), after about 10 seconds the home folder opens and the bar says so ("… can't be reached: it is disconnected or not answering."): its files do not stay on screen. If you were going into one of its folders from somewhere else, you stay where you were. While EyeCanSee waits, the window does not freeze and the keys on the files do nothing. If you enter a folder you do not have permission to open (on a server, a phone or a network folder), you stay in the folder you came from and the bar says so ("Access denied to …").
- Thumbnails of a device stay in the cache after you disconnect it, so it opens quickly the next time.
- An image, a 3D model or a drawing opened from a phone or a server is kept in EyeCanSee's cache folder on this computer, where only you can read it. Opened again while its folder lists it with the same size and date, it is read from there instead of being downloaded again, and saving it does not download it again either. The copies stay after EyeCanSee is closed, within the space chosen in **Tools > Options… > Thumbnails** (2 GB by default): when it is full, the least recently opened go first (see [Options](options.md)).
- Folders on this computer and on disks update by themselves: files added, deleted or renamed by another program appear and disappear without F5. Folders of network shares do too, within a few seconds, while the EyeCanSee window is in front.
- On Windows, if the network drive you are in (for example `Z:`) is reconnected to a different shared folder while EyeCanSee is open, within a few seconds the grid shows the same folder on the new shared folder, or `Z:\` if that folder is not there. A copy, a move or a save that has already started finishes on the previous shared folder; an image or a window opened there stays on it until you close it.
- On Linux, in a folder opened through the file manager's connection (gvfs, for example a network folder opened from the Files app), EyeCanSee never saves over a file: there, replacing a file can lose the original. Use **Save as…** instead.
- On Linux, on an **NTFS** disk the Files app cannot restore from the trash: [Deleting and the trash](delete.md) says how to get the files back.
