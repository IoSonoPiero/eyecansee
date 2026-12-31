# Encrypting files and folders

**Encrypt with a password…**, in the right-click menu and in the **Tools** menu, locks files and folders into a file that opens only with the password. It works on the disks of this computer; the encrypted file can then be copied anywhere, to a phone or a server too. If the entry is grey, another job on files is running: wait for it to finish.

![The Encrypt with a password window](../img/encrypt.webp)

- A single file becomes, for example, `photo.jpg.age`: its name can be seen, its contents cannot.
- A folder, or several files together, become one file ending in `.zip.age`: not even the names can be seen from outside.
- A photo takes its `.xmp` file along, where programs such as Lightroom, darktable and digiKam keep ratings and edits: they are two files, so they become a `.zip.age`. If that file also belongs to another photo you did not choose, it stays where it is, not encrypted, and the window says so.

To open it again: **Decrypt…**, or a double click. The files are in the open **age** format: they open without EyeCanSee too, with the free programs `age` and `rage`.

## The password

**If you lose it, the files are lost**: nobody can get them back. Keep it in a password manager. A long one, made of unrelated words, is safer than a short and complicated one.

## The originals

With **Destroy the originals**, EyeCanSee reads the encrypted file again from the disk, compares it with the originals and only then overwrites and deletes them, without going through the trash. This cannot be undone. Links are neither encrypted nor touched, and neither is what they lead to.

- Until the job is finished, the other entries that use or change files, such as Paste, Delete and Convert, are off. You can still look at the photos.
- If a folder you chose has another disk or a network folder inside, EyeCanSee destroys nothing and says so: keep the originals, or open that disk and encrypt its files from there.

## While it works

A box at the bottom right shows the progress.

- **Cancel** during an encryption or a decryption stops it: no new file is left half written. The originals, or the encrypted file you were opening, stay as they are.
- **Cancel** while the originals are being destroyed stops after the current file. Those already destroyed do not come back: they are in the encrypted file. The others stay as they are.
- If the destruction is interrupted, at the next start EyeCanSee finishes destroying the file it was working on, without asking, if the encrypted file is there and whole. If it cannot, it tells you that the original is still there and asks whether to delete it: that original may already be partly overwritten, so trust only the encrypted file, if it is there. It also asks about the originals it had not reached yet.

If you close EyeCanSee (the window's ✕) meanwhile, it asks first. **Keep encrypting** (**Keep destroying** while the originals are being destroyed, **Keep decrypting** during a decryption; highlighted, **Esc** too) lets it go on. **Close EyeCanSee** stops it as **Cancel** does, and EyeCanSee closes as soon as the work has stopped. If the original being destroyed never ends, click the ✕ again: **Keep waiting** (highlighted, **Esc** too) leaves everything as it is; **Close anyway** closes at once, and that original may stay on the disk half overwritten. The encrypted file has already been checked.

## Can the originals be recovered?

It depends on the disk, and the window says so beforehand:

- **Traditional hard disks (with platters)**: ordinary recovery programs should not find the files. EyeCanSee recognises these disks only on Linux, and not over USB: otherwise the window says what it says of SSDs.
- **SSDs, USB sticks and SD cards**: ordinary recovery programs should not find the files, but the chips may keep copies that only a laboratory can read.
- **btrfs and ZFS**: the disk may keep old copies, above all with snapshots. EyeCanSee deletes the files, but cannot guarantee more.
- **A disk of a kind EyeCanSee does not know**: EyeCanSee overwrites and deletes the files, but cannot guarantee that they are gone for good.
- **Files the disk keeps compressed, encrypted by Windows or with empty parts**: overwriting does not help there. EyeCanSee deletes them, but cannot guarantee that they are gone for good.
- **Files with another name in another folder** (hard links): EyeCanSee removes only the one chosen, and in the other place the file is **still not encrypted**. The summary at the end says so.

EyeCanSee also removes its own thumbnails and data of the files destroyed. **It cannot remove** copies made by others: backups, snapshots and restore points, copies in the cloud, versions that went to the trash in the past, temporary files and copies made by other programs that opened them, the system's own thumbnails and lists of recent files.

If the files are really private, the best protection is a fully encrypted disk (BitLocker on Windows, LUKS on Linux), and encrypting the files **before** copying them to USB sticks, phones and servers.
