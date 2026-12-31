# Updates

EyeCanSee can keep itself up to date. How it does so depends on how you installed it.

## Which copies update themselves

- **Windows installer, Windows zip and AppImage**: EyeCanSee updates itself, as described below.
- **Microsoft Store**: the Store updates it. EyeCanSee asks the Store whether it has a newer version: if so, a red **Update in the Microsoft Store** button appears at the top right of the menu bar, and clicking it opens EyeCanSee's page in the Store, where you update it.
- **Flatpak**: it is updated by `flatpak update` or by your software centre (for example GNOME Software, Discover or the Linux Mint Update Manager).
- **Scoop**: update it with `scoop update eyecansee`. It has no **Check for updates at startup** option.
- **Fedora package**: it is updated with the rest of the system, by `sudo dnf upgrade` or by your software centre (GNOME Software, Discover). On Fedora Atomic (Silverblue, Kinoite), where it is layered with `rpm-ostree`, it is updated by `rpm-ostree upgrade` and a restart, or by the software centre. It has no **Check for updates at startup** option.

## How it works

1. At startup EyeCanSee asks GitHub, in the background, for the latest published version.
2. If it is newer, EyeCanSee downloads it and checks it twice: against the SHA-256 fingerprint GitHub publishes for it (to catch a broken download), and against the developer's signature, made with a key that never leaves the developer's computer (to catch a file that does not come from the developer). A file without a valid signature is never installed.
3. When it is ready, a red **Install … and restart** button appears at the top right of the menu bar, with the new version number.
4. Click it: EyeCanSee closes, installs the new version and opens again. Nothing is installed until you click it. If you stop EyeCanSee from closing (for example with **Cancel** when it asks about unsaved changes), it stays open and nothing is installed: click the button again whenever you want.

If you close EyeCanSee (the window's ✕) while it downloads an update by itself at startup, **it closes at once without asking**: EyeCanSee is not updated, and the update is downloaded again at the next start.

On Windows, if you find two EyeCanSee after an update from 0.77 or 0.78 (it happens with the installer used for all users, in a folder you chose), run the installer of the new version once and choose **Install for all users**. Then remove the second copy, **EyeCanSee** in `%LOCALAPPDATA%\Programs\EyeCanSee`, from **Control Panel > Programs and Features**.

## Checking by hand

**Help > Check for updates** (![Check for updates](icon://download)) does the same check at any time and tells you the outcome: that you have the latest version, that a new one is ready (then click the red button), or why this copy is not updated by EyeCanSee (Flatpak, Fedora package, Scoop, or a development build). In the copy from the Microsoft Store it asks the Store. If the check fails, it says why.

If you close EyeCanSee (the window's ✕) while it downloads an update found by **Check for updates**, it asks first. **Keep downloading** (highlighted, **Esc** too) lets it go on. **Close EyeCanSee** stops the download and closes at once: EyeCanSee is not updated, and the update is downloaded again at the next check.

## Turning the check off

Untick **Check for updates at startup** in **Tools > Options… > General**. EyeCanSee then looks for a new version only when you choose **Check for updates**. Only the request for the latest version is sent, with what any download carries (your IP address, the app's name and version): nothing about your images.

## Counting the copies in use

If you say yes, EyeCanSee lets its developer know how many copies are in use. As soon as you say yes, and then when it starts, at most once a day, it reads a small file on GitHub: there is one for each version and kind of copy (Microsoft Store, installer, zip, AppImage, Flatpak, Fedora package). The developer sees only how many times each file has been read in all. GitHub sees what it sees for any download: your IP address and the app's name and version. Nothing tells your copy from the others, and nothing is sent about your files.

It is off until you turn it on. EyeCanSee asks once, in the first-start window; afterwards you find it in **Tools > Options… > General**, **Count this copy among those in use**. Without a connection nothing happens: no message, and no wait.
