# Servers (FTP and SFTP)

EyeCanSee opens folders on a server, for example a NAS at home or a web space, through FTP, FTPS or SFTP. A server folder works like a folder on the computer: the tree, the grid and the viewer are the same, and you can copy and paste between the server, the computer, disks and phones.

## Opening a server

- Type its address in the address bar and press **Enter**, or choose **File > Open address…** and fill in protocol, server, port, user, password and folder (see [Address bar and Open address](address.md)).
- Or save it once in **File > Server manager…** and then open it with one click from the **Servers** section of the panel on the left (see [Managing servers](server-manager.md)).

Examples of addresses:

```text
ftp://user@example.com/Photos
ftps://user@example.com/Photos
sftp://user@example.com:2222/home/user/Photos
sftp://my-nas/
```

The last one is an alias from `~/.ssh/config`. Without a user, FTP logs in as `anonymous`. An address without a folder opens in the folder where the server starts (usually your home folder there). Passwords are never shown in the address bar.

## The first connection

- **SFTP**: the first time, EyeCanSee shows the server's key fingerprint in a highlighted box. Compare it letter by letter with the one the server shows, then click **Connect**; with **Cancel** you stay on the server without connecting, and **F5** asks again. Once trusted, the key goes into `~/.ssh/known_hosts`, as ssh does. A server whose key has changed is refused: someone could be pretending to be that server.
- **FTPS**: the server's certificate is checked the way a browser does. One that no known authority vouches for (common with NAS boxes, which make their own) is shown with its fingerprint the first time; once confirmed, EyeCanSee remembers it. If later the server shows another certificate, the window says that it has changed, with the fingerprint confirmed before and the new one, and **Cancel** is highlighted: someone may be pretending to be the server. Confirmed, the new certificate takes the place of the old one.

## Logging in with SFTP

- EyeCanSee reads `~/.ssh/config` as ssh does (aliases, HostName, User, Port, IdentityFile; not ProxyJump), on Linux and on Windows.
- It logs in with key files without a passphrase, or with the password. It never uses the system's SSH agent. For a key with a passphrase, save the server in the server manager.
- A password typed in the address is tried first.
- If the server refuses, **File > Open address…** opens with everything filled in, ready for the password; **Save and open** also keeps it among the saved servers. Why the server refused is written at the top of that window, and only there. With **Cancel** you stay on the server, which shows the start of the message in grey in the middle, and **F5** asks for the password again.
- RSA keys work; after a login with one, EyeCanSee suggests once per server switching to an ed25519 key, the kind ssh-keygen makes by default today.

## Working on a server

- Browse, view, copy, move, rename, delete and convert as on the computer. Renames and moves, folders included, are done by the server itself, so they are quick.
- Deleting moves the file into a hidden `.EyeCanSee-trash` folder next to it, unless you chose otherwise in the options (see [Deleting and the trash](delete.md)).
- A changed image is first kept on this computer and then sent: if sending fails, the original on the server stays as it was, and a window offers **Try again**, **Save as…** and **Open the folder**. If you do not save it, EyeCanSee asks again at the next start (see [Saving an edited image](editor-save.md)).
- An image, a 3D model or a drawing opened again is read from its copy on this computer while it has not changed on the server: it is not downloaded again (see [Disks and USB sticks](devices.md)).
- Videos play while they are read, a piece at a time, without being copied whole.
- Changes made on the server by other programs do not show up by themselves: press **F5**.

## Things to know

- Plain FTP is not encrypted: the password and the files travel in clear. Use FTPS or SFTP when the server offers them, above all outside your home network.
- A server folder that no longer exists (moved, deleted, or reopened at startup) gives way to the saved server's folder, or to the folder where the server starts.
- If an SFTP server stops answering, EyeCanSee drops that connection, usually after about 20 seconds of silence, and repeats the request on a new one.
- If a copy to an SFTP server stops (**Cancel**, an error, EyeCanSee closed with the window's ✕), EyeCanSee removes at once what it had written of the file in progress. Only if EyeCanSee is closed by force or the server can no longer be reached, that piece can stay in the server's folder as a hidden file whose name contains `.eyecansee-paste-`. It also stays if the server does not allow deleting it. It is not a whole file, and EyeCanSee neither shows it nor removes it: you can delete it with a program that shows hidden files. On an FTP server half a file can stay under its own name.
- If an FTPS server accepts the password but its folders do not open, open it with SFTP, if it has it.
- If you closed EyeCanSee with **Close anyway** during a save and the original is missing, open its folder again: EyeCanSee gives it its name back. On an FTP server that does not list hidden files, look for it with the server's own file manager: its name starts with a dot and ends with `.eyecansee-old`. Rename it to get it back.
- EyeCanSee keeps one connection per SFTP server, and up to four per FTP server.
- To close the connection to a saved server, right-click it in the panel and choose **Close connection**.
