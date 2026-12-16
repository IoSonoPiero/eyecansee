# Renaming and new folders

Gives a file or a folder a new name, and makes new folders: on this computer, on disks, phones and servers.

## Renaming

1. Select the file or folder in the grid, or open the image in the viewer.
2. Press **F2**, or click ![Rename…](icon://text-cursor-input) in the toolbar, or choose **File > Rename…**, or right-click it and choose **Rename…**. To rename a folder in the tree on the left, use its right-click menu.
3. The **New name** window opens with the old name, selected without the extension, so you can type the new one straight away.
4. Press **Enter** or click **Rename**. **Esc** or **Cancel** leave the name as it was.

EyeCanSee checks the name while you type: it cannot be empty, contain `/` or `\`, or be the name of another item in the same folder. Where capitals do not count (on Windows, on FAT and exFAT disks, on phones, on a server that ignores them or cannot say), a name that differs only in capitals from another item's ("B.JPG" where "b.jpg" is) is taken too; elsewhere, for example on a Linux disk, the two are different names. Changing only the capitals of the item itself ("a.jpg" to "A.JPG") is always allowed. On a phone or a server, if such a rename does not finish and the file or folder cannot get its old name back either, a message says so: it is intact, in the same place, under a hidden name the message gives. It also cannot be `.EyeCanSee-trash`, the name of the hidden trash folder of EyeCanSee (see [Deleting and the trash](delete.md)), nor, where capitals do not count, the same name with other capitals, such as `.eyecansee-trash`. In a folder of this computer on Windows it also cannot be a name Windows cannot write: one with `:` or one of `< > " | ? *`, one ending in a dot or a space, or a name Windows keeps for its devices, such as `CON`, `NUL` or `COM1`. A red line says what is wrong, and Rename stays off until you fix it.

## Things to know about renaming

- Rename works on one item at a time: with several selected it is off, and pointing at the button says why.
- If the new name changes or takes away the extension of a file shown in the grid (for example "b.jpg" to "b.jgp" or "b"), a line under the name says that the file will no longer be recognised and will not show in the grid. A new name starting with a dot (".b.jpg" for a file, ".Album" for a folder) makes the item hidden, and a line says that too. They are only warnings: Rename stays on.
- A photo's `.xmp` file (see [Image information](metadata.md)) is renamed with it, following the same pattern: "IMG_0001.CR2.xmp" or "IMG_0001.xmp" become "Sea.CR2.xmp" or "Sea.xmp". If another file already has the name the `.xmp` file would take, nothing is renamed and the message says which file.
- The top folder of a disk, phone or server, the storage areas of a phone and the items inside a trash cannot be renamed.
- On a server, the server itself renames the item, even a folder, so it is quick.

## New folder

1. Open the folder where the new one should go.
2. Press **Ctrl + Shift + N**, or click ![New folder…](icon://folder-plus) in the toolbar, or choose **File > New folder…**, or right-click an empty spot in the grid and choose **New folder…**.
3. The name is already written ("New folder", with " (2)" when it is taken) and selected: type the one you want.
4. Press **Enter** or click **Create**. The new folder is selected in the grid.

To make a folder inside another one without opening it, right-click that folder (in the grid or in the tree) and choose **New folder inside…**.

## Things to know about new folders

- The name is checked as for Rename.
- No folder can be made inside a trash, or on the list of a phone's storage areas: open one of them first.
- New folder is for the grid: in the viewer go back to the grid first.
