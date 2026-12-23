# Servers

[EyeCanSee](../README.md)

| Server | Protocols | Systems | Notes |
|---|---|---|---|
| Synology DS725+ | FTP, FTPS, SFTP | Linux, Windows | FTPS with the NAS's own certificate, SFTP with password |
| Hetzner Storage Box | FTP, FTPS, SFTP | Linux, Windows | FTP and FTPS over IPv6, SFTP on ports 22 and 23 |
| Linux servers (Ubuntu, Fedora) | SFTP | Linux, Windows | SFTP with key |
| Rebex and Wing FTP public test servers | FTP, FTPS, SFTP | Linux | Read only |

No SMB, WebDAV or cloud services for now. FTPS on servers that want the data connection to resume the TLS session is a known limit, described in the guide: [Known limits](help/en/limits.md). On some FTP servers, the one of Windows (IIS) among them, a link to a folder cannot be told from a folder: there **Delete for good** and emptying a trash stop at a folder that cannot be checked, rather than delete what a link leads to.

![The server manager, with a master password for the saved servers](screenshots/servers.png)

![Folders, two servers and a phone side by side in the left panel](screenshots/devices.png)
