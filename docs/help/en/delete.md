# Deleting and the trash

Deletes files and folders, and gets them back from the trash. On this computer files go to the system trash; phones and servers have no trash EyeCanSee can reach, so EyeCanSee keeps a trash of its own in every folder where you delete something.

## Deleting

1. Select the files or folders in the grid, or open the image in the viewer.
2. Press **Del**, or click ![Delete…](icon://trash) in the toolbar, or choose **File > Delete…**, or right-click and choose **Delete…**. To delete a folder of the tree on the left, use its right-click menu.
3. A window asks for confirmation, with the name and size (for several items: how many there are, and the size of their images). The button says what happens: **Move to trash**, or **Delete** when it is for good.
4. **Enter** confirms, **Esc** cancels. When the deletion is for good, **Cancel** is highlighted and **Enter** cancels too: click **Delete**, or reach it with **Tab** and press **Enter**.

In the viewer, the next image appears at once.

## Deleting a folder

A folder is deleted with everything inside it. When a folder is among the items, EyeCanSee reads its first level while the window opens, and the confirmation button waits a moment for it. If the folder holds files or folders the grid does not show (documents, hidden files and the like), which would be deleted too, the window says so with an example; if the folder cannot be read, it says that too. With a folder, **Enter** cancels, like **Esc**: to delete, click the button, or reach it with **Tab** and press **Enter**.

## Where deleted files go

- **Files on this computer and external disks** go to the system trash, where they can be restored with your file manager.
- **On Windows, USB sticks, memory cards and network drives** have no Recycle Bin: there the file goes into the hidden `.EyeCanSee-trash` folder next to it, as on phones, and the window says so.
- **On Windows, when the Recycle Bin is turned off** for the disk (in the Recycle Bin's properties, or for every disk by a policy), Windows would delete the file for good: the window asks as for deleting for good, with **Delete** in red, and says that the Recycle Bin is turned off. What EyeCanSee itself sets aside there (the original of **Save**, of the rotations and of **Overwrite the original…** in the editor, a file replaced by a paste, the copies of a paste undone) goes instead into the hidden `.EyeCanSee-trash` folder next to it, and the questions of Save, the rotations and the editor say so.
- **On Windows, a file too big for the Recycle Bin**: Windows itself asks whether to delete it for good. With **No** the file stays where it is, and the other items chosen go on all the same.
- **Items on different disks** (for example from **Find duplicates…**): each goes its own way, to the trash, to the `.EyeCanSee-trash` folder next to it or for good, and the window says so. As soon as one would be deleted for good, the window is the red one for deleting for good, with how many.
- **Phones and servers**: by default the file goes into a hidden `.EyeCanSee-trash` folder inside its own folder. In **Tools > Options… > Deleting** you can choose **Delete for good** instead (see [Options](options.md)).
- **A network folder that does not answer** (the NAS switched off, the Wi-Fi gone): after about 10 seconds EyeCanSee stops waiting and says so. If the system gives up the deletion later (on Windows even a minute later), the bar says the file was not deleted ("… was not deleted: … could not be reached. Try again."), or how many files, if there were more, and the message stays until you do something else. No deletion starts again by itself: once the folder answers again, press **Del** again.
- With the option **Delete the files on this computer for good, without the trash (dangerous)**, files on this computer are deleted forever.

**Shift + Del**, or **File > Delete for good…**, deletes for good just that once, whatever the options say.

## Several items

With several items selected, **Del** deletes all of them after one confirmation. If one fails, the following ones are not deleted. While a deletion runs, the status bar says so with a spinner, and no other deletion can start: on a phone, a folder with hundreds of files takes several seconds.

On Linux, on a FAT32 or exFAT USB stick or memory card, a box at the bottom right shows the progress: the items done and the total. **Cancel** stops the deletion: what is already in the trash stays there, the rest stays where it is.

If you close EyeCanSee (the window's ✕) during a deletion, or while a trash is being emptied, it asks first. **Keep deleting** (**Keep emptying** for a trash; highlighted, **Esc** too) lets it go on. **Close EyeCanSee** stops it and closes at once: what has already been deleted stays deleted, the rest stays where it is.

## The trash of phones and servers

Every folder where you deleted something on a phone or a server (and on a USB stick on Windows) has its own trash.

- A strip at the top of the grid says **This folder has a trash**, with the **Open the trash** button.
- Inside, the strip says which folder the trash belongs to and has **Restore all** and **Empty the trash…**. In the folder tree on the left the trash is a row called **Trash**, under its folder, while you are inside it.
- Inside the trash you can look at the images, restore them (right-click, or **File** or **Edit** > **Restore**: they go back to the folder that holds the trash) or delete them for good. There, **Del** always deletes for good. Cut, Copy, Rename, the rotations, the editor, Save and Save as… are greyed out: restore the item first.
- Right-click an empty spot inside the trash: **Restore all** and **Empty the trash…** (everything deleted forever, after a confirmation).
- A trash left empty goes away together with its strip.
- On a server EyeCanSee deletes a folder for good only when it is sure that it is not a link to another folder, whose files would be lost. When an FTP server does not say, the deletion stops there and the message names the folder: open the server with SFTP, if it has it, and delete the folder from there.

![Deleting and the trash](../img/trash-strip.webp)

If the name of an item being restored is already taken, EyeCanSee asks: for a file **Replace** or **Keep both** (the restored one becomes for example `photo (2).jpg`); for a folder **Merge** or **Keep both**. If the item there has the name with other capitals ("A.JPG" for "a.jpg"), the question names it as it is there, and **Replace** and **Merge** keep that name. **Cancel** also stops the rest of a Restore all.

If you close EyeCanSee (the window's ✕) while items are being restored, it asks first. **Keep restoring** (highlighted, **Esc** too) lets it go on. **Close EyeCanSee** stops it and closes at once: what is already back in its place stays there, the rest stays in the trash.

## Android's own trash

On Android phones, the trash of a folder also shows the photos and videos the phone's gallery put in its own trash (hidden files that Android deletes by itself after 30 days, as Google Photos and Files by Google do). They appear with their real name and are restored like the others. **Empty the trash…** deletes them too. The Xiaomi Gallery keeps its own trash elsewhere, which EyeCanSee cannot see.

## Things to know

- A photo's `.xmp` file (see [File information](metadata.md)) is deleted with it, into the same trash. In EyeCanSee's trash it takes the photo's name there ("IMG_0001 (2).CR2" with "IMG_0001 (2).CR2.xmp"), and **Restore** puts it back with the photo. In the system trash they are two items: restore both with your file manager.
- The top folder of a disk, phone or server and the storage areas of a phone cannot be deleted.
- A folder moved to another device, or merged into a folder with the same name, takes its trash along; a copy leaves it out.
- On Linux, on an **NTFS** disk (for example an external disk also used with Windows), the Files app cannot restore from the trash. The files are still there, and you restore them from a terminal: `gio trash --list` shows what is in the trash, and `gio trash --restore "<trash:/// address from that line>"` puts a file back.
- In a folder opened through the file manager's connection (on Linux), deleting follows the choice for phones and servers.
