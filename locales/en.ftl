# EyeCanSee, English (reference language).
# Every other locale must contain the same message ids: `cargo test` checks it.

# Name of the language written in the language itself, for the choice in Options.
language-name = English

counter = { $n } of { $total }
folder-empty = Nothing to show in this folder
cannot-load =
    Cannot open { $file }
    { $error }
video-no-mpv = Videos need libmpv, which is missing: install mpv-libs (Fedora), libmpv2 (Debian, Ubuntu, openSUSE; libmpv1 on Ubuntu 22.04) or mpv (Arch).
video-component-title = Video engine
video-component-restart-needed = The video engine is downloaded, but it could not be started. Starting EyeCanSee again usually solves it.
video-component-restart = Restart EyeCanSee
video-component-ask = Playing videos needs the video engine, downloaded once: { $size }.
video-component-ask-update = The video engine you have is an older version: update it to play videos ({ $size }).
video-component-button = Download the video engine ({ $size })
video-component-update-button = Update the video engine ({ $size })
video-copying = Reading from the phone: { $done } of { $total }
video-component-progress = Downloading: { $done } of { $total }
video-component-error = The download failed: { $error }
video-engine-old = The video engine on this computer is too old: { $found }, while EyeCanSee needs at least libmpv { $required }. EyeCanSee can download its own, once ({ $size }).
video-engine-lacks = The video engine on this computer ({ $found }) cannot play { $missing }, the formats phones record in. EyeCanSee can download its own, which plays them, once ({ $size }).
video-engine-system-only = The video engine (libmpv) is not installed on this computer, and in the Options you chose to use only the system's one.
    Install it (mpv-libs on Fedora, libmpv2 on Debian and Ubuntu, mpv on Arch), or change the choice in Tools > Options… > Video.
meta-video-engine = The details of videos and audio files are read by the video engine, which is not installed. It is downloaded once ({ $size }): press the "Download the video engine" button in the menu bar, or open the file and you will be asked there.
video-play = Play (Space)
video-pause = Pause (Space)
video-mute = Mute (M)
video-unmute = Unmute (M)
video-volume = Volume { $volume } (up and down arrows, mouse wheel on the video)
video-time-left = Show the time left (T)
video-time-total = Show the length (T)
video-ends-at = Ends at { $time }
video-back = 10 seconds back (J)
video-on = 30 seconds forward (L)
video-chapter-back = Previous chapter (Ctrl + Page Up)
video-chapter-on = Next chapter (Ctrl + Page Down)
video-chapter-number = Chapter { $n }
video-timeline = Playback position
video-timeline-chapter = { $time } · { $chapter }
video-speed = Speed
video-speed-normal = Normal
video-speed-tip = Speed: { $speed } (Shift + , and Shift + .)
video-full = Full screen (F11)
video-leave-full = Leave full screen (F11)
video-subtitles = Subtitles
video-subtitles-off = Off
video-subtitles-tip = Subtitles: { $track } (V)
video-subtitles-tip-off = Subtitles: off (V)
video-subtitles-said = Subtitles: { $track }
video-subtitles-said-off = Subtitles off
video-no-subtitles = This video has no subtitles
video-audio-track = Audio track
video-audio-track-tip = Audio track: { $track }
video-track-number = Track { $n }
video-track-forced = { $track } (forced)
video-track-titled = { $language } · { $title }
lang-it = Italian
lang-en = English
lang-fr = French
lang-de = German
lang-es = Spanish
lang-pt = Portuguese
lang-nl = Dutch
lang-ru = Russian
lang-pl = Polish
lang-ja = Japanese
lang-zh = Chinese
lang-ko = Korean
video-no-audio = This video has no audio
video-sound-only = This file has only audio.
video-not-video = The file is not a video, or it is damaged.
video-no-frame = No frame can be shown: the video is damaged.
video-no-sound = The audio cannot be heard: EyeCanSee found no working audio output (speakers or headphones).
video-no-decoder = The video uses a format the video engine cannot read.
# The errors of a video's frame (a thumbnail, the slideshow), after "Cannot open" and the file's name.
video-cannot-play = The video engine cannot play this file.
video-still-timeout = No frame of the video arrived within 20 seconds.
video-no-picture = The file has no video to show.
# Why a video's details are not in the metadata panel.
video-info-timeout = The video's details did not arrive within 20 seconds.
video-cannot-open = The video engine cannot open this file.
# Why a video does not open, play or show its details: the video engine did not start, or did not take the file.
video-engine-not-started = The video engine could not start.
video-engine-not-loaded = The video engine could not open this file.
video-frame-back-busy = Preparing the previous frame…
video-stalled =
    No data for 20 seconds: the phone or the server is not answering.
    The video will start as soon as it answers. Press Enter to go back to the grid.
error-unsupported = EyeCanSee cannot open **{ $detail }** addresses.
error-no-host = The address has no server name: **{ $detail }**
error-path = Cannot open **{ $detail }**
error-address-missing = **{ $detail }** does not exist: check the address.
error-network-unreached = **{ $detail }** can't be reached: it is disconnected or not answering.
place-unreached-home = **{ $place }** can't be reached: it is disconnected or not answering. The home folder is open now.
delete-not-done-unreached = { $n ->
    [one] **{ $name }** was not deleted: **{ $folder }** could not be reached. Try again.
   *[other] **{ $n } files** were not deleted: **{ $folder }** could not be reached. Try again.
}
error-source = Cannot open the folder: { $detail }
error-detail = { $detail }
error-login = The server refused the login: wrong user name or password.
error-login-ssh = The server **{ $detail }** refused the login.
    It accepted none of your SSH keys and no password was given, or the password is wrong.
error-key-failed = The saved key of **{ $detail }** could not be opened: wrong passphrase, or the file is missing or is not a key.
    Fix it in File > Server manager….
error-key-failed-open = The saved key of **{ $detail }** could not be opened: wrong passphrase, or the file is missing or is not a key.
    Fix it in the Server manager, open on this server.
error-permission = Permission denied: { $detail }
error-no-sftp = The server answers over SSH but has no SFTP service.
    On a NAS, turn SFTP on in its settings.
error-host-unknown = This computer has never connected to **{ $detail }** before: confirm its key to connect.
error-cert-unknown = The certificate of **{ $detail }** is not vouched for by a known authority: confirm it to connect.
error-ftp-listing-too-big = The list of files of **{ $detail }** sent by the server is over 64 MB: EyeCanSee stopped reading it.
error-host-changed = The key of **{ $detail }** has changed: it is not the one recorded in ~/.ssh/known_hosts, so EyeCanSee does not connect.
    Someone may be pretending to be that server.
    If the server was reinstalled, remove its old line from known_hosts.
error-server-silent = The server **{ $detail }** does not answer: check that it is on and reachable, then try again.
error-server-cut = The server stopped sending **"{ $name }"** before the end.
error-server-cut-brief = the server stopped sending it before the end
error-rename-left = The rename did not finish: the file is intact and is now called "{ $name }", in the same folder (it is a hidden name).
error-rename-left-folder = The rename did not finish: the folder is intact and is now called "{ $name }", in the same place (it is a hidden name).
error-transfer-lost = The connection to the server was lost while transferring **"{ $name }"**: try again.
error-longer-than-said = **"{ $name }"** is larger than the server said ({ $size }): EyeCanSee stopped reading it.
error-over-half-memory = The server did not say how large **"{ $name }"** is, and it is over half of this computer's memory ({ $size }): EyeCanSee stopped reading it.
error-file-shrank = **"{ $name }"** became smaller while it was being read: another program may have changed it.
error-file-grew = **"{ $name }"** became larger while it was being read: another program may still be writing it.
error-file-changed = **"{ $name }"** changed while it was being moved: another program may have modified it.
error-replace-lost = **"{ $name }"** may be damaged: it could be neither replaced nor put back as it was. The file from before is safe here: **{ $path }**
error-not-a-link = **"{ $name }"** was not removed: it is no longer a link to a folder.
    It was left where it is.
host-ask =
    { "**" }First connection to { $host }.**

    Its key fingerprint, to compare with the one the server shows (in its settings, or with ssh-keygen -lf on it):

    `{ $fingerprint }`

    If it is the same, press **Connect**: EyeCanSee remembers it in ~/.ssh/known_hosts, as ssh does.
cert-ask =
    { "**" }First connection to { $host } (FTPS).**

    Its certificate is not vouched for by a known authority (common with NAS boxes, which make their own).
    Its SHA-256 fingerprint, to compare with the one the server shows in its settings:

    `{ $fingerprint }`

    If it is the same, press **Connect**: EyeCanSee remembers the certificate.
cert-changed-ask =
    { "**" }The certificate of { $host } (FTPS) has changed.**

    It is not the one you confirmed before: someone may be pretending to be that server.
    If the server's certificate was made again (the NAS set up again, a certificate renewed), compare the new fingerprint with the one the server shows in its settings.

    Before: `{ $old }`

    Now: `{ $fingerprint }`

    If the new fingerprint is the same as the one the server shows, press **Connect**: EyeCanSee remembers the new certificate in place of the old one.
host-ok = Connect
sftp-rsa-key = **{ $host }** opened with an RSA key.

    It works. **ed25519 keys are what ssh-keygen makes by default today.**
    Better switch to one (ssh-keygen -t ed25519).

    This warning appears once per server each time EyeCanSee starts.
error-trash-failed = The original could not be moved to the trash: it is unchanged.
# Emptying the trash stopped by an error (why, on the line under it) or by a phone unplugged.
trash-emptying-stopped = Emptying the trash has stopped: the files that were not deleted are still in the trash.
# Empty the trash on FTP: a folder the server does not let go, or only the trash itself.
error-trash-folder-stays = **{ $detail }** stayed in the trash: it holds something the server does not show, perhaps a broken link.
error-trash-stays = The trash still holds something the server does not show, perhaps a broken link.
# The same of a folder that is not in the trash, deleted for good: what it held that the server shows is gone.
error-folder-stays = **{ $detail }** was not completely deleted: the folder stayed, with something in it that the server does not show, perhaps a broken link.
# A folder that an FTP server refuses to delete without saying why.
error-delete-no-reason = The server refused to delete **{ $detail }** and does not say why.
error-replaced-trash = **"{ $name }"** was already there and could not be moved to the trash: it was not replaced and is unchanged.
error-replaced-not-back = **"{ $name }"** could be neither replaced nor put back in its place: it is in the trash.
error-not-found = Not found: **{ $detail }**
error-bad-name = The name of **"{ $detail }"** has characters EyeCanSee cannot read.
    Rename it in the file manager to open it.
error-image-too-large = The image is too large: { $detail } pixels.
    EyeCanSee opens images of up to about 537 million pixels.
view-too-large-title = Image too large for this computer's memory
view-too-large-ask =
    The image needs about { $need } of memory, more than half of the { $ram } this computer has.

    If you open it anyway, the computer may become very slow or EyeCanSee may close.
view-open-anyway = Open anyway
error-device-busy =
    EyeCanSee cannot open the device: another program is using it.
    Close the file manager and the other programs using it, then press F5.
    If that is not enough, unplug the device, plug it back in (on a phone choose "File transfer") and open it in EyeCanSee first.
error-device-kde-back = KDE took the phone back: close Dolphin and press Release the phone again.
error-device-kde = KDE is using the phone (its kiod service).
    Press F5 to open it in EyeCanSee anyway.
# The -once ones: for a paste or a save that nothing tries again by itself (fault::tried_once).
error-device-busy-once = Another program is using the phone. Open the phone in EyeCanSee, then try again.
error-use-mount-once = The phone could not be opened. Open it in EyeCanSee, then try again.
error-no-device-once = The device was not found: if it is connected, unlock it and choose "File transfer" on it.
error-no-device = { error-no-device-once }
    EyeCanSee retries by itself every 2 seconds.
error-phone-disconnected = The phone was disconnected.
error-phone-busy =
    The phone is busy with another program, for example a photo import.
    Wait for it to finish or close it, then press F5.
error-phone-timeout = The phone stopped answering: it may have been disconnected or locked.
error-phone-name-taken = The phone refused the copy: the folder already has a file with that name.
    Nothing was changed.
error-not-ready-once = The phone does not answer: unlock it and choose "File transfer" in its USB notification.
error-not-ready = { error-not-ready-once }
    EyeCanSee retries by itself every 2 seconds.
error-use-mount = Direct access to the device failed.
settings-unread = Your settings could not be read: EyeCanSee started with the default settings.
    The file was left as it was. The changes you make now last until you close EyeCanSee, then they are lost.
error-no-storage-once = The device shows no storage: unlock it and choose "File transfer" on it.
    If it is already chosen, unplug the cable and plug it in again.
error-no-storage = { error-no-storage-once }
    EyeCanSee retries by itself every 2 seconds.

menu-file = File
menu-new-window = New window
menu-open-location = Open address…
menu-servers = Server manager…
menu-options = Options…
menu-quit = Quit
menu-edit = Edit
menu-tools = Tools
menu-select-all = Select all
key-select-all = Ctrl + A
menu-view = View
menu-refresh = Refresh
menu-back-to-grid = Back to the grid
menu-full-screen = Full screen
menu-leave-full-screen = Leave full screen
menu-help = Help
menu-manual = Guide
help-back = Back
help-forward = Forward
help-contents = Contents
help-search = Search the guide
help-clear-search = Clear the search
help-nothing-found = Nothing found.
help-previous-match = Previous match
help-next-match = Next match
menu-copy = Copy
menu-copy-image = Copy image
menu-copy-frame = Copy frame
menu-copy-file = Copy file
menu-undo = Undo
menu-undo-move = Undo move
menu-undo-copy = Undo copy
menu-cut = Cut
menu-paste = Paste
menu-paste-into = Paste into this folder
menu-take-out-file = { $cut ->
    [yes] Don't cut this file any more
   *[no] Don't copy this file any more
}
menu-take-out-folder = { $cut ->
    [yes] Don't cut this folder any more
   *[no] Don't copy this folder any more
}
menu-take-out-n = { $cut ->
    [yes] Don't cut the { $n } selected any more
   *[no] Don't copy the { $n } selected any more
}
menu-take-out-chosen = { $cut ->
    [yes] Don't cut the selected any more
   *[no] Don't copy the selected any more
}
menu-take-out-all = { $cut ->
    [yes] Don't cut anything any more
   *[no] Don't copy anything any more
}
key-copy = Ctrl + C
key-cut = Ctrl + X
key-paste = Ctrl + V
key-take-out-chosen = Ctrl + Shift + C
key-undo = Ctrl + Z
key-redo = Ctrl + Y
key-pick = I
key-pick-screen = I, Shift + I
paste-taken = **"{ $name }"** is already in this folder.
paste-skip = Skip
paste-all = Do the same for all the other names already there
paste-gvfs = Here a file **cannot be replaced**, nor a folder merged: this folder is open through the file manager, where replacing a file can lose the original.
    Choose **Keep both** or **Skip**.
transfer-copying = Copying
transfer-moving = Moving
transfer-looking = Looking inside the folders: { $n } items found
transfer-counts = { $n } of { $total } files, { $done } of { $size }
transfer-to = To **{ $dir }**
transfer-reading-phone = Reading { $name } from the phone
transfer-writing-phone = Writing { $name } to { $storage }
transfer-stop-at-end = Stopping after { $name }: the phone must receive it whole
drag-items = { $n ->
    [one] **1** item
   *[other] **{ $n }** items
}
drag-move = Move to **{ $dir }**
drag-copy = Copy to **{ $dir }**
drag-busy = **A copy is in progress**: wait for it to end, then drag again.
drag-busy-undo = **An undo is in progress**: wait for it to end, then drag again.
drag-out-local = These files are not on the computer: to drag them to another program, **copy them to the computer first**.
transfer-why-pc = Why does it go through the computer?
# The title of the section of the guide's page phone.md that `transfer-why-pc` opens: the same words.
transfer-why-pc-section = Big files: through the computer
# The copy window while the phone copies by itself inside one storage (#354).
phone-copy-title = The phone is copying
phone-copy-counting = Counting the files…
phone-copy-nth = File { $n } of { $total }
phone-copy-for = { $size }, copying for { $time }
phone-copy-total = { $size } in all
phone-copy-done = { $done } of { $size } copied so far
phone-copy-speed = { $speed }/s (measured on the big files copied so far), about { $time } left
phone-copy-notice = The phone copies by itself and does not answer meanwhile: that is why EyeCanSee waits.
phone-copy-keep = Do not unplug the phone.
phone-copy-long = Copying this file has taken more than 3 minutes. The phone goes on until it is done: all you can do is wait.
phone-copy-cancel-tip = The phone finishes the file it is copying, then EyeCanSee removes that copy. The files already copied stay.
phone-copy-cancel-tip-kept = The phone finishes the file it is copying, which stays. The files already copied stay.
phone-copy-cancel-tip-through-pc = Stops reading the file from the phone at once; a file already being written to the phone is finished and stays. The files already copied stay.
phone-copy-cancelled = Cancelled, waiting for the phone
phone-copy-leaving = No longer waiting…
phone-copy-through-pc = This file is big and goes through this computer: the bar shows the real progress.
    If you press Cancel, reading stops at once; a file the phone is already receiving is finished.
phone-copy-leaving-note = EyeCanSee stops waiting. If the phone finishes this file by itself, the copy may stay on the phone.
phone-copy-cancelled-note = The phone finishes this file, then EyeCanSee removes the copy just made.
phone-copy-cancelled-kept-note = The phone finishes this file, which stays.
phone-copy-others = { $n ->
    [one] The other file is not copied.
   *[other] The other { $n } files are not copied.
}
phone-copy-why = Why do I have to wait?
# The title of the section of the guide's page phone.md that `phone-copy-why` opens: the same words.
phone-copy-why-section = Copies inside one storage: the phone works alone
transfer-left = { $percent }%, { $speed }/s, about { $time } left
transfer-removing = Removing the originals
transfer-removed = { $n } of { $total } originals removed
transfer-summary = { $size } in { $time }, { $speed }/s on average.
transfer-copied = Copy finished
transfer-moved = Move finished
# Titles of a copy or a move that did not do all that was asked: something left out, or originals that stayed.
transfer-copied-partly = Partly copied
transfer-moved-partly = Partly moved
# The same when nothing at all arrived.
transfer-copied-none = No file copied
transfer-moved-none = No file moved
jobs-report-title = Jobs finished
transfer-copy-cancelled = Copy cancelled
transfer-move-cancelled = Move cancelled
transfer-files-copied = { $n ->
    [one] 1 file copied to **{ $dir }**.
   *[other] { $n } files copied to **{ $dir }**.
}
transfer-files-moved = { $n ->
    [one] 1 file moved to **{ $dir }**.
   *[other] { $n } files moved to **{ $dir }**.
}
transfer-kept-heading = { $n ->
    [one] 1 file not moved
   *[other] { $n } files not moved
}
transfer-kept-why = { $n ->
    [one] It was copied, but the original stayed where it was.
   *[other] They were copied, but the originals stayed where they were.
}
transfer-in-trash-heading = { $n ->
    [one] 1 replaced file in the trash
   *[other] { $n } replaced files in the trash
}
transfer-kept-name = { $space ->
    [yes] Reason: **{ $folder }** contains **“{ $name }”**, a name that begins with a space.
        On this server it could be mistaken for another name, so EyeCanSee deletes nothing there.
   *[no] Reason: **{ $folder }** contains **“{ $name }”**.
        On this server the name could be mistaken for another, so EyeCanSee deletes nothing there.
}
transfer-kept-folder = Reason: the server does not say whether **{ $name }** is a folder or a link to another folder, so EyeCanSee does not delete it.
transfer-empty-heading = { $n ->
    [one] 1 empty folder not moved
   *[other] { $n } empty folders not moved
}
transfer-empty-why = { $n ->
    [one] It was copied, but the original stayed where it was.
   *[other] They were copied, but the originals stayed where they were.
}
transfer-folders-moved = { $n ->
    [one] 1 folder moved to **{ $dir }**.
   *[other] { $n } folders moved to **{ $dir }**.
}
transfer-files-folders-moved = { $files ->
    [one] 1 file
   *[other] { $files } files
} and { $folders ->
    [one] 1 folder
   *[other] { $folders } folders
} moved to **{ $dir }**.
transfer-skipped = { $n ->
    [one] 1 item skipped: its name was already there.
   *[other] { $n } items skipped: their names were already there.
}
transfer-trash-skipped = { $n ->
    [one] 1 .EyeCanSee-trash folder skipped: a copy leaves out EyeCanSee's trash.
   *[other] { $n } .EyeCanSee-trash folders skipped: a copy leaves out EyeCanSee's trash.
}
transfer-done-before-cancel = { $n } of { $total } files copied to **{ $dir }** before you cancelled.
transfer-moved-before-cancel = { $n } of { $total } files moved to **{ $dir }** before you cancelled.
transfer-done-before-error = { $n } of { $total } files copied to **{ $dir }** before it stopped.
transfer-moved-before-error = { $n } of { $total } files moved to **{ $dir }** before it stopped.
transfer-not-done-after-error = { $n ->
    [one] 1 file was not copied: the original stayed where it was.
   *[other] { $n } files were not copied: the originals stayed where they were.
}
transfer-not-moved-after-error = { $n ->
    [one] 1 file was not moved: it stayed where it was.
   *[other] { $n } files were not moved: they stayed where they were.
}
# The same, under the files copied but not moved (transfer-kept-heading): the others.
transfer-others-not-moved-after-error = { $n ->
    [one] 1 more file was not moved: it stayed where it was.
   *[other] { $n } more files were not moved: they stayed where they were.
}
# A phone gone between a photo and its .xmp file, which was not copied.
transfer-xmp-missing = { $n ->
    [one] The .xmp file of 1 photo is missing: it stayed where it was.
   *[other] The .xmp file of { $n } photos is missing: it stayed where it was.
}
# The same, with an .xmp file already there, not replaced.
transfer-xmp-old = { $n ->
    [one] Next to 1 photo there is still the old .xmp file: the new one did not arrive.
   *[other] Next to { $n } photos there is still the old .xmp file: the new one did not arrive.
}
# Undo of the last move or copy of files (#377): its box, its end.
undo-moving-title = Undoing the move
undo-copying-title = Undoing the copy
undo-counts = { $n } of { $total } items
undo-moved = { $n ->
    [one] 1 item put back in **{ $dir }**.
   *[other] { $n } items put back in **{ $dir }**.
}
undo-trashed = { $n ->
    [one] 1 copy moved to the trash.
   *[other] { $n } copies moved to the trash.
}
undo-partly-title = Partly undone
undo-stopped-title = Undo stopped
undo-stopped-rest = The rest can still be undone with **Ctrl + Z**.
undo-changed-heading = { $n ->
    [one] 1 item left as it is
   *[other] { $n } items left as they are
}
undo-changed-why-move = { $n ->
    [one] It was changed, renamed or removed after the move.
   *[other] They were changed, renamed or removed after the move.
}
undo-changed-why-copy = { $n ->
    [one] It was changed, renamed or removed after the copy.
   *[other] They were changed, renamed or removed after the copy.
}
undo-taken-heading = { $n ->
    [one] 1 item not put back
   *[other] { $n } items not put back
}
undo-taken-why = { $n ->
    [one] Its folder already has an item with that name.
   *[other] Their folders already have items with those names.
}
undo-failed-heading = { $n ->
    [one] 1 item not undone because of an error
   *[other] { $n } items not undone because of an error
}
undo-in-trash-heading = { $n ->
    [one] 1 replaced file left in the trash
   *[other] { $n } replaced files left in the trash
}
undo-in-trash-why = { $n ->
    [one] The item that replaced it was left as it is.
   *[other] The items that replaced them were left as they are.
}
undo-gone-heading = { $n ->
    [one] 1 replaced file not found in the trash
   *[other] { $n } replaced files not found in the trash
}
undo-gone-why = { $n ->
    [one] It was removed from the trash, or put back, after you pasted.
   *[other] They were removed from the trash, or put back, after you pasted.
}
not-replaced-heading = { $n ->
    [one] 1 file not replaced
   *[other] { $n } files not replaced
}
not-replaced-why = { $n ->
    [one] The file already there could not be moved to the trash: it is unchanged.
        The file to paste stayed where it was.
   *[other] The files already there could not be moved to the trash: they are unchanged.
        The files to paste stayed where they were.
}
in-clear-title = Encryption by Windows not kept
in-clear-heading = { $n ->
    [one] 1 file no longer encrypted by Windows
   *[other] { $n } files no longer encrypted by Windows
}
in-clear-why = { $n ->
    [one] The file it replaced was encrypted, but Windows refused to encrypt the new one.
   *[other] The files they replaced were encrypted, but Windows refused to encrypt the new ones.
}
transfer-copy-stopped = Copy stopped
transfer-move-stopped = Move stopped
transfer-links-heading = { $n ->
    [one] 1 link to a folder skipped
   *[other] { $n } links to folders skipped
}
transfer-links-why = Links to folders are not copied in two cases: on an FTP server, and when they lead back into the folders being copied.
transfer-links-why-moved = Links to folders stay where they were, with the folder that holds them, in two cases: on an FTP server, and when they lead back into the folders being moved.
transfer-links-out-heading = { $n ->
    [one] 1 link skipped
   *[other] { $n } links skipped
}
transfer-links-out-why = { $n ->
    [one] It leads out of the folder being copied, so it is not copied.
   *[other] They lead out of the folder being copied, so they are not copied.
}
transfer-links-out-why-moved = { $n ->
    [one] It leads out of the folder being moved, so it stays where it was, with the folder that holds it.
   *[other] They lead out of the folder being moved, so they stay where they were, with the folder that holds them.
}
notice-guide = More in the guide (F1).
error-move-same-item = Move stopped: the destination already has **{ $detail }**, and it is the same item, reached through another address or a link.
    It stayed as it was.
error-move-not-told = Move stopped before copying **{ $detail }**: it stayed where it was.
    EyeCanSee could not tell whether the item to replace and the original were the same.
error-paste-inside = A folder cannot go inside itself: **{ $detail }**
error-name-too-long = The name is too long for the phone: { $detail } characters, while a phone takes at most 254 (an emoji counts as two).
    Shorten it and try again; nothing was written to the phone.
error-phone-name-refused = The phone does not accept the name **"{ $detail }"**: it is too long, it ends with a dot or a space, or it has a character a phone cannot write, such as ? or :.
    Change the name and try again; nothing was written to the phone.
name-refused-heading = { $n ->
    [one] 1 item not copied because of its name
   *[other] { $n } items not copied because of their names
}
# The same in a move.
move-name-refused-heading = { $n ->
    [one] 1 item not moved because of its name
   *[other] { $n } items not moved because of their names
}
name-refused-why = { $n ->
    [one] Its name cannot be used: it stayed where it was.
   *[other] Their names cannot be used: they stayed where they were.
}
move-left-heading = { $n ->
    [one] 1 item not moved
   *[other] { $n } items not moved
}
move-left-why = { $n ->
    [one] It arrived during the move, or it is not shown here: it stayed where it was, with its folder.
   *[other] They arrived during the move, or they are not shown here: they stayed where they were, with their folders.
}
copy-failed-heading = { $n ->
    [one] 1 item not copied
   *[other] { $n } items not copied
}
# The same in a move.
move-failed-heading = { $n ->
    [one] 1 file not moved
   *[other] { $n } files not moved
}
# The same with a folder among them; "one" is a folder alone.
move-failed-heading-folders = { $n ->
    [one] 1 folder not moved
   *[other] { $n } files and folders not moved
}
copy-failed-why = { $n ->
    [one] The original stayed where it was.
   *[other] The originals stayed where they were.
}
# The same when others in the list are no longer there; $n: without them.
copy-failed-others-why = { $n ->
    [one] The other original stayed where it was.
   *[other] The other originals stayed where they were.
}
# After it, when three files in a row that did not arrive whole stopped the paste: those not even tried.
copy-stopped-not-whole = { $n ->
    [one] The copy stopped after three files in a row did not arrive whole: one more file was not copied.
   *[other] The copy stopped after three files in a row did not arrive whole: { $n } more files were not copied.
}
move-stopped-not-whole = { $n ->
    [one] The move stopped after three files in a row did not arrive whole: one more file was not moved.
   *[other] The move stopped after three files in a row did not arrive whole: { $n } more files were not moved.
}
list-more = { $n ->
    [one] and 1 more
   *[other] and { $n } more
}
# The same, in a list of images ("immagini" is feminine in Italian).
list-more-images = { $n ->
    [one] and 1 more
   *[other] and { $n } more
}
error-phone-left = The phone is still working on **{ $detail }**: EyeCanSee stopped waiting for it.
    It does not answer until it is done; if it finishes, the copy may stay on the phone.
error-phone-copy-unseen = The phone copied **{ $detail }**, but it took longer than Windows waits, and Windows does not show the copy. Unplug the phone and plug it in again, then check whether the copy is there: if it is missing, copy it again.
error-phone-copy-lost = It is not known whether the copy of **{ $detail }** worked: the phone took longer than Windows waits.
    Wait a few minutes, unplug the phone and plug it in again, then check whether the copy is there: if it is missing, copy it again.
error-copy-not-made = The phone did not make the copy of **{ $detail }**: the original was left as it was.
error-copy-not-whole = The copy of **{ $detail }** did not arrive whole: the original was left as it was.
error-save-not-whole = The saved version of **{ $detail }** did not arrive whole: the original was not touched.
error-pc-space = Not enough free space on this computer for **{ $detail }**: a big file copied inside the phone goes through this computer.
    Free some space and try again.
error-phone-full = The phone did not take the file: its storage is full, or the file is too big for it (on a FAT32 memory card a file must stay under 4 GB).
error-phone-space = Not enough free space on the phone for **{ $detail }**.
error-phone-not-made = The phone did not create **"{ $detail }"** and gives no reason. Try another name or another folder.
error-phone-not-made-brief = the phone did not create it and gives no reason
error-cancelled = Cancelled.
error-too-deep = Too many folders one inside another in **{ $detail }**
menu-about = About EyeCanSee
menu-meta = Metadata boxes
about-slogan = Photos, videos, 3D, CAD and PDFs: one program.
about-tagline = One place to manage your photos, videos, 3D models, CAD drawings and PDFs, wherever they are.
about-license = Free software under the GNU General Public License, version 3 or later.
about-warranty =
    It comes with no warranty, to the extent permitted by law: you use it at your own risk.
    You may copy, share and change it under the terms of this licence.
about-license-link = Licence text
about-source = Source code on GitHub
about-third-party = Built with open source libraries: their licences come with every package of EyeCanSee.
about-third-party-link = Licences of the libraries
about-gpu = Graphics card in use:
about-gpu-copy = Copy (to report a problem)
about-copyright = © 2026-2027 Pierluigi Montinaro
gpu-discrete = dedicated card
gpu-integrated = integrated card
gpu-virtual = virtual card
gpu-cpu = processor (no graphics card)
gpu-other = other card
menu-open-selected = Open
menu-next = Next
menu-prev = Previous
menu-first = First
menu-last = Last
menu-first-page = First page
menu-last-page = Last page
menu-first-file = First file
menu-last-file = Last file
menu-parent = Parent folder

key-enter = Enter
key-backspace = Backspace
key-home = Home
key-end = End
# On a PDF in the viewer, where Home and End go to its first and last page (PDF35).
key-ctrl-home = Ctrl + Home
key-ctrl-end = Ctrl + End

tb-up = Parent folder (Backspace)
tb-address-hint = Folder, ftp://… or sftp://…
tb-address-copy = Copy the address
tb-address-paste = Paste an address (then Enter)
tb-thumb-size = Thumbnail size
tb-thumb-size-fixed = In the details view thumbnails have one size

status-folders = Folders: { $n }
status-images = Images: { $n }
status-documents = Documents: { $n }
status-videos = Videos: { $n }
status-audio = Audio: { $n }
status-deleting = Deleting { $n }…
status-file-removed = **{ $name }** was removed from the device.
status-folder-gone = The folder { $name } no longer exists: { $parent } is open now.
delete-phone-busy = The phone is { $what ->
        [move] moving
       *[other] copying
    } **{ $name }** ({ $s } s): **{ $button }** turns on when it is done.
quit-phone-title = The phone is still working
quit-phone-ask = The phone is { $what ->
        [move] moving
       *[other] copying
    } **{ $name }** by itself and cannot be stopped. Close EyeCanSee now?

    The phone may finish this file by itself: { $later ->
        [removed] EyeCanSee then removes the copy the next time it opens the phone.
        [moved] the file is then in its new place.
       *[other] the copy may then stay on the phone.
    }
quit-phone-yes = Close EyeCanSee
quit-phone-no = Keep waiting
quit-copy-title = Close EyeCanSee?
quit-copy-ask = { $what ->
        [move] { $to ->
                [phone]
                    { "**" }A move is still in progress.**

                    If you close now, the move **is cancelled**:
                    - what has already arrived **stays**
                    - a file the phone is already receiving **is finished and stays**
                    - the originals not yet removed **stay where they were**

                    EyeCanSee closes **as soon as the move has stopped**.
               *[other]
                    { "**" }A move is still in progress.**

                    If you close now, the move **is cancelled**:
                    - what has already arrived **stays**
                    - the file cut short **is removed**
                    - the originals not yet removed **stay where they were**
            }
       *[other] { $to ->
                [phone]
                    { "**" }A copy is still in progress.**

                    If you close now, the copy **is cancelled**:
                    - the files already copied **stay**
                    - a file the phone is already receiving **is finished and stays**: a phone must receive a file whole

                    EyeCanSee closes **as soon as the copy has stopped**.
                [removed]
                    { "**" }A copy is still in progress.**

                    If you close now, the copy **is cancelled**:
                    - the files already copied **stay**
                    - the phone **finishes the file it is copying**, then EyeCanSee **removes that copy**

                    EyeCanSee closes **as soon as the copy has stopped**.
                [kept]
                    { "**" }A copy is still in progress.**

                    If you close now, the copy **is cancelled**:
                    - the files already copied **stay**
                    - the phone **finishes the file it is copying**, which **stays**

                    EyeCanSee closes **as soon as the copy has stopped**.
               *[other]
                    { "**" }A copy is still in progress.**

                    If you close now, the copy **is cancelled**:
                    - the files already copied **stay**
                    - the file cut short **is removed**
            }
    }
quit-convert-title = Close EyeCanSee?
quit-convert-ask = **A conversion is still in progress.**

    If you close now, the conversion **is cancelled**:
    - the files already converted **stay**
    - no file **is left half written**
# The same, while all the images go in a single PDF (#22): nothing of it is kept.
quit-convert-ask-pdf = **A conversion is still in progress.**

    If you close now, the conversion **is cancelled**: the PDF **is not made**
quit-convert-ask-copy = **A copy is still in progress.**

    If you close now, the copy **is cancelled**:
    - the files already copied **stay**
    - the file cut short **is removed**
# Under EyeCanSee's name in the desktop's own window, when the user logs out or shuts down: why it asks to wait.
log-out-unsaved = Unsaved changes
log-out-saving = Saving a file
quit-convert-no = Keep converting
quit-convert-no-copy = Keep copying
quit-undo-ask = **An undo is still in progress.**

    If you close now, the undo **is stopped**:
    - what has already been undone **stays undone**
    - the rest **stays where it is**, and **can no longer be undone**
quit-undo-no = Keep undoing
quit-export-ask = **An export is still in progress.**

    If you close now, the export **is cancelled**:
    - the models already exported **stay**
    - no file **is left half written**
quit-export-no = Keep exporting
quit-save-as-ask = { $to ->
        [phone]
            { "**" }A file is still being saved.**

            If you close now, EyeCanSee **closes once the file is saved**.
        [many]
            { "**" }{ $n } files are still being saved.**

            If you close now, EyeCanSee **closes once they are all saved**.
        [mixed]
            { "**" }Some files are still being saved.**

            If you close now:
            - the ones being written over the original **are finished**, then EyeCanSee closes
            - the others **are cancelled**, and their originals **stay as they are**
       *[other]
            { "**" }A file is still being saved.**

            If you close now, the save **is cancelled**:
            - the original **stays as it is**
            - the file cut short **is removed**
    }
quit-save-as-no = Keep saving
# The window's ✕ again, while EyeCanSee waits for that save.
quit-save-stuck-ask = { $to ->
        [many]
            { "**" }The saves are not finished yet.**

            If you close anyway, the changes not saved yet **may be lost**, and a new file **may be left incomplete**. The originals **are not lost**: if one is missing, open that folder again.
        [new]
            { "**" }The save is not finished yet.**

            If you close anyway, the changes not saved yet **may be lost**, and the new file **may be left incomplete**.
       *[one]
            { "**" }The save is not finished yet.**

            If you close anyway, the changes not saved yet **may be lost**, and the new file **may be left incomplete**. The original **is not lost**: if it is missing, open that folder again.
    }
quit-save-stuck-no = Keep waiting
quit-save-stuck-yes = Close anyway
quit-delete-ask = **A deletion is still in progress.**

    If you close now, the deletion **is stopped**:
    - what has already been deleted **stays deleted**
    - the rest **stays where it is**
quit-delete-no = Keep deleting
quit-empty-ask = **The trash is still being emptied.**

    If you close now, emptying it **is stopped**:
    - what has already been deleted **stays deleted**
    - the rest **stays in the trash**
quit-empty-no = Keep emptying
quit-print-ask = **A print is still being prepared.**

    If you close now, the print **is cancelled**: nothing reaches the printer.
quit-print-no = Keep preparing
quit-duplicates-ask = **A search for duplicates is still in progress.**

    If you close now, the search **is stopped**. No file is touched.
quit-duplicates-no = Keep searching
quit-download-ask = **A download is still in progress.**

    If you close now, the download **stops**.
quit-download-no = Keep downloading
quit-restore-ask = **A restore from the trash is still in progress.**

    If you close now, the restore **is stopped**:
    - what is already back in its place **stays there**
    - the rest **stays in the trash**
quit-restore-no = Keep restoring
quit-print-sheets-ask = **A print is still in progress.**

    If you close now, the print **is stopped**:
    - the sheets already sent to the printer **may still come out**
    - the others **are not printed**
quit-print-sheets-no = Keep printing
quit-update-ask = **EyeCanSee is still downloading an update.**

    If you close now, the download **is stopped**: EyeCanSee **is not updated**, and the update is downloaded again at the next check.
quit-copy-yes = Close EyeCanSee
quit-copy-no = { $what ->
        [move] Keep moving
       *[other] Keep copying
    }
phone-left-removed = { $n ->
    [one] Cancelled copy removed from the phone: **{ $name }**.
   *[other] **{ $n }** cancelled copies removed from the phone.
}
phone-left-cut-short = { $n ->
    [one] Cancelled copy cut short, still on the phone: **{ $name }**.
   *[other] **{ $n }** cancelled copies cut short, still on the phone.
}
phone-left-title = { $n ->
    [one] Cancelled copy on the phone
   *[other] Cancelled copies on the phone
}
status-phone-working = The phone is { $what ->
        [move] moving
       *[other] copying
    } { $name } ({ $s } s)…
status-phone-deaf = The phone is writing **{ $name }**: its folders will open when it is done.
status-phone-waiting = The phone has not answered for { $s } s ({ $name }): waiting…
status-phone-waiting-open = The phone has not answered for { $s } s: waiting…
status-phone-stalled = Windows has not talked to the phone for { $s } s: it usually recovers in 5-6 minutes, or unplug the cable and plug it in again
phone-stalled =
    { "**" }Windows has lost the connection with the phone.**

    It usually recovers by itself in 5-6 minutes. If you would rather not wait, unplug the cable and plug it in again (then "File transfer").
    The phone and its files are fine.
phone-stalled-upload =
    { "**" }Windows has lost the connection with the phone.**

    It usually recovers by itself in 5-6 minutes. If you would rather not wait, unplug the cable and plug it in again (then "File transfer").
    The phone and its files are fine.

    { "**" }{ $name }** will need copying again.
phone-stalled-why = Why does this happen?
phone-stalled-url = https://github.com/IoSonoPiero/eyecansee/blob/main/docs/phone-stall.en.md
status-copied = { $n ->
    [one] 1 item copied: Ctrl + V to paste
   *[other] { $n } items copied: Ctrl + V to paste
}
status-cut = { $n ->
    [one] 1 item cut: Ctrl + V to move
   *[other] { $n } items cut: Ctrl + V to move
}
status-taken-out = { $cut ->
    [yes] No longer cut: { $n }
   *[no] No longer copied: { $n }
}
status-clip-from = { $cut ->
    [yes] From: { $dir }. Right-click a file to stop cutting it
   *[no] From: { $dir }. Right-click a file to stop copying it
}
status-temp-copy = A temporary copy made by Windows, not the original: use Save as… to keep the changes.
status-taken-from-gvfs = The phone is now open in EyeCanSee. To open it in the file manager, close EyeCanSee.
status-through-mount = The phone is open through the file manager, which is slower
status-marked = Selected: { $n } ({ $size })
decimal-separator = .
date-format = %Y-%m-%d %H:%M
date-day-format = %Y-%m-%d

options-title = Options
opt-remember-location = Reopen the last folder at startup
opt-remember-scroll = Remember how far you had scrolled in each folder
opt-remember-scroll-hint = When you go back to a folder you already viewed, the grid starts where you left it instead of from the first thumbnail. It lasts until EyeCanSee is closed.
opt-wrap-around = After the last image start again from the first
opt-wrap-around-hint = Going back from the first image shows the last one.
    Off: the viewer stops at the first and the last image.
opt-close-to-grid = The window's ✕ goes back to the grid
opt-close-to-grid-hint = On: the ✕ works like Esc and closes one thing at a time: the editor first, then the viewer, then EyeCanSee.
    Off: the ✕ closes EyeCanSee from the viewer and from the editor too; from the viewer Esc closes it as well, after leaving full screen.
    If there are unsaved changes, it asks about them first.
opt-wheel = Mouse wheel in the viewer:
opt-wheel-zoom = Zooms in and out
opt-wheel-next = Shows the next or previous image
opt-wheel-hint = Holding Ctrl, the wheel always zooms.
# Options > PDF: a card for each subject, with its title (the first is default-app-title).
opt-pdf-wheel-title = Mouse wheel
opt-wheel-pdf = On a PDF the wheel always scrolls the pages; Ctrl + wheel zooms.
opt-pdf-rules-title = Document restrictions
opt-pdf-print-rule = Respect the PDF's restriction on printing
opt-pdf-copy-rule = Respect the PDF's restriction on copying its text
opt-pdf-change-rule = Respect the PDF's restriction on changing it
opt-pdf-rules-about = Some PDFs ask not to be printed, changed, or have their text copied. With the box off, EyeCanSee does it anyway. The password to open a PDF is always needed.
# The scaling of a picture on its sheet, in the print window (`print::window`).
opt-pdf-print-scaling-none = None
opt-pdf-print-scaling-shrink = Shrink to printable area
opt-pdf-print-scaling-fit = Fit to printable area
opt-double = Double click in the viewer:
opt-double-grid = Goes back to the grid
opt-double-full = Goes to full screen
opt-double-hint = At full screen another double click goes back to the window; Esc does the same.
opt-max-zoom = Largest zoom in the viewer:
opt-max-zoom-hint = How far the wheel and the + key can enlarge an image.
    At 100% one pixel of the image takes one pixel of the screen.
opt-remember-location-hint = When EyeCanSee starts without a folder (for example from the applications menu), it opens the folder you were viewing when you closed it. A saved server opens with its saved password; on other servers you may have to type the password again.
opt-cache-maintenance = Clean up the thumbnail cache
opt-cache-maintenance-hint = Once each time EyeCanSee starts, for each address opened: removes thumbnails of deleted images, recreates those of changed images and keeps the cache within the limit. Folders that cannot be found or reached are skipped.
opt-cache-limit = Cache limit
opt-window = Window at startup
opt-window-normal = Normal size
opt-window-maximized = Maximized
opt-window-remember = Size it had when closed
opt-language = Language
opt-language-system = Same as the system
# Options > General: a slider in seconds (#464). In the hint, the names of opt-double and opt-double-full.
opt-double-time = Time for a double click:
opt-double-time-hint = How long you have to make the second click. Raise it if your double clicks are not recognised. It applies everywhere in EyeCanSee.
    With "Double click in the viewer" set to "Goes to full screen", a click on a video waits this long before it pauses or plays.
opt-theme = Colours
opt-theme-system = Same as the system
opt-theme-light = Light
opt-theme-dark = Dark
opt-smooth = Smooth images shown below 100%
opt-smooth-hint = Keeps edges and fine details (grass, hair, thin lines) smooth when an image is shown smaller than its real size, in the viewer, the slideshow, the editor and the thumbnails.
    Off: a little sharper, but with jagged edges and grain.
    Above 100% nothing changes.
opt-smooth-halves = Fast
opt-smooth-halves-hint = The lightest for the graphics card.
    On very fine patterns, faint patterns that are not in the image may remain.
opt-smooth-whole = Precise
opt-smooth-whole-hint = Almost no false patterns, but more work for the graphics card, most of all with images shown very small.
opt-smooth-mitchell = Soft
opt-smooth-mitchell-hint = Like Precise, but with less halo around edges and a little less sharp.
opt-graphics = Graphics: draw with
opt-graphics-hint = The system EyeCanSee uses to draw with the graphics card.
    DirectX 12: the screen does not flash when entering full screen (F11, the slideshow).
    Vulkan: choose it if images or videos do not look right with DirectX 12.
opt-graphics-directx12 = DirectX 12
opt-graphics-vulkan = Vulkan
vulkan-failed-title = Vulkan did not start
vulkan-failed-text = The last start with Vulkan did not get as far as showing the window: EyeCanSee now draws with DirectX 12.
    You can change it in Tools > Options… > Appearance.
graphics-broken-title = The graphics card's driver does not work
graphics-broken-text = A start with Vulkan ended before showing the window, and the graphics card cannot draw with DirectX 12.
    EyeCanSee now draws without the graphics card, more slowly.
    Update the driver from the website of the computer's maker or of the graphics card's maker.
    Then, to try the card again, choose Vulkan in Tools > Options… > Appearance.
graphics-no-window = EyeCanSee could not open its window: the graphics card's driver does not work.
    Update it from the website of the computer's maker or of the graphics card's maker, then start EyeCanSee again.
graphics-no-window-linux = EyeCanSee could not open its window with this graphics card.
    What to try is in the guide, Graphics card: https://github.com/IoSonoPiero/eyecansee/blob/main/docs/help/en/limits.md

devices = Devices
servers = Servers
network = Network
network-forget = Remove from the list
this-computer = This computer
device-mount-hint = Disk not opened yet ({ $device }): click to open it
error-mount = Cannot open the disk.
    ({ $detail })
mount-not-allowed = the system did not give permission
opt-purge = Empty the thumbnail cache…
opt-purge-confirm = Delete { $n } thumbnails ({ $size })?

    Your images are not touched: thumbnails are created again when needed.
opt-purge-yes = Empty
opt-purge-no = Cancel
opt-copies-hint = A copy of each image, 3D model or drawing opened from a phone or a server is kept on this computer. When you open it again and it has not changed, it is read from here instead of being downloaded again. Only you can read the copies; when their space is full, the copies opened least recently are removed first.
opt-copies-space = Space for the copies of the files opened from phones and servers
opt-unit-mb = MB
opt-unit-gb = GB
opt-copies-empty = Delete the copies…
opt-copies-empty-confirm = { $n ->
    [one] Delete 1 copy ({ $size })?
   *[other] Delete { $n } copies ({ $size })?
}

    The files on the phones and servers are not touched: they are downloaded again when opened.

meta-title = Metadata
meta-collapse = Collapse the panel
meta-expand = Expand the panel
# For screen readers only: the edge of a panel, dragged to make it wider or narrower.
panel-resize = Resize the panel
meta-file = File
meta-file-name = Name
meta-file-size = Size
meta-file-date = File date
meta-pixels = Pixels
meta-pages = Pages
meta-pages-of = { $total } (data of page { $n })
meta-bytes = { $n ->
    [one] byte
   *[other] bytes
}
thousands-separator = ,
meta-camera = Camera
meta-shot = Shot
meta-image = Image
meta-gps = Location
meta-drawing = Drawing
cad-props-none = No properties or title block in this drawing
cad-prop-title = Title
cad-prop-subject = Subject
cad-prop-author = Author
cad-prop-keywords = Keywords
cad-prop-comments = Comments
cad-prop-revision = Revision number
cad-prop-saved-by = Last saved by
cad-title-block = Title block
meta-make = Make
meta-model = Model
meta-lens = Lens
meta-software = Software
meta-taken = Date taken
meta-exposure = Exposure
meta-aperture = Aperture
meta-iso = ISO
meta-focal = Focal length
meta-flash = Flash
meta-flash-yes = Fired
meta-flash-no = Not fired
meta-width = Width
meta-height = Height
meta-format = Format
meta-color = Colour
meta-color-rgb = RGB
meta-color-rgba = RGB with transparency
meta-color-gray = Greyscale
meta-color-graya = Greyscale with transparency
meta-depth = Depth
meta-duration = Duration
meta-fps = Frame rate
meta-video-codec = Video
meta-audio = Audio
# A video's audio channels, after its codec and kHz: "AAC 48 kHz stereo".
meta-audio-mono = mono
meta-audio-stereo = stereo
meta-audio-channels = { $n } channels
meta-bitrate = Bit rate
meta-color-uncalibrated = Uncalibrated
meta-colorspace = Colour space
meta-altitude = Altitude
meta-gps-date = GPS date
meta-speed-avg = Average speed
meta-speed-max = Top speed
meta-coords = Coordinates
meta-info = Description
meta-xmp-title = Title
meta-xmp-caption = Caption
meta-xmp-keywords = Keywords
meta-xmp-rating = Rating
meta-xmp-rejected = Rejected
meta-xmp-label = Label
meta-xmp-creator = Author
meta-xmp-rights = Copyright
meta-xmp-sidecar = XMP file
meta-label-red = Red
meta-label-yellow = Yellow
meta-label-green = Green
meta-label-blue = Blue
meta-label-purple = Purple
meta-map = Open on the map
meta-close = Close (reopen it from View or with the ℹ button)
meta-none-selected = Select a file
meta-loading = Reading…
loading-file = Loading the file…
meta-no-exif = This file contains no metadata
meta-empty = No data
tb-meta = Metadata: show or hide the boxes

# The two views of the grid (#449): entries of View, and the button after the order, which says the other one.
view-grid = Grid
view-details = Details
key-view-grid = Ctrl + 1
key-view-details = Ctrl + 2
view-grid-hint = Grid view (Ctrl + 1)
view-details-hint = Details view (Ctrl + 2)
sort-by = Sort by
sort-name = Name
sort-date = Date modified
sort-size = Size
sort-type = Type
sort-desc = Descending order
show-menu = Show
show-all = Images, videos and audio
show-images = Images only
show-videos = Videos only
show-audio = Audio only
# #350: the jump to a name typed in the grid, and the filter of Ctrl+I.
menu-filter = Filter…
key-filter = Ctrl + I
filter-label = Filter:
filter-hint = Part of the name, or *.jpg
filter-close = Close the filter (Esc)
filter-nothing = Nothing in this folder matches "{ $text }"
status-filter = Filter "{ $text }": { $n } of { $total }
jump-box = Go to:
sort-asc = Ascending order
# The details view (#449): the titles of its columns are those of "Sort by", but for this one.
column-resolution = Resolution
# The type of a folder, in the column Type.
column-folder = Folder
# A folder or a disk of the tree, after its name, for screen readers only.
tree-row-open = open folder
tree-row-closed = closed folder

menu-delete = Delete…
key-delete = Del
menu-delete-permanent = Delete for good…
menu-rename = Rename…
rename-title = New name
rename-ok = Rename
rename-bad = Not a valid name
rename-taken = There is already an item with this name in the folder
rename-unseen = With this name the file will no longer be recognised and will not show in the grid.
rename-hidden = With this name the file becomes hidden and will not show in the grid.
rename-folder-hidden = With this name the folder becomes hidden and will not show in the grid.
error-exists = There is already an item with this name: **{ $detail }**
error-save-temp-copy = This file is a temporary copy made by Windows: the original is elsewhere, for example on the phone.
    Use Save as…
    ({ $detail })
error-save-gvfs = This folder is open through the file manager: here EyeCanSee does not save over a file, because the original could be lost.
    Use Save as…
    ({ $detail })
delete-confirm-dir-trash = Move the folder **"{ $name }"**, with everything inside it, **to the trash**?
delete-confirm-dir-folder = Move the folder **"{ $name }"**, with everything inside it, to **this folder's Trash** (the hidden folder .EyeCanSee-trash)?

    You can **restore** it in EyeCanSee with **Open the trash**, at the top of the grid.
delete-confirm-dir-permanent = Delete the folder **"{ $name }"** and everything inside it **for good**?

    { "**" }It cannot be undone.**
key-shift-delete = Shift + Del
delete-confirm-trash = Move **"{ $name }"** ({ $size }) **to the trash**?
delete-confirm-folder = Move **"{ $name }"** ({ $size }) to **this folder's Trash** (the hidden folder .EyeCanSee-trash)?

    You can **restore** it in EyeCanSee with **Open the trash**, at the top of the grid.
delete-confirm-permanent = Delete **"{ $name }"** ({ $size }) **for good**?

    { "**" }It cannot be undone.**
delete-confirm-many-trash = Move **{ $n } items to the trash**?

    Files: { $size }.{ $folders }
delete-confirm-many-folder = Move **{ $n } items** to **the Trash of their folder** (the hidden folder .EyeCanSee-trash)?

    Files: { $size }.{ $folders }

    You can **restore** them in EyeCanSee with **Open the trash**, at the top of the grid.
delete-confirm-many-permanent = Delete **{ $n } items for good**?

    Files: { $size }.{ $folders }
    { "**" }It cannot be undone.**
delete-confirm-many-mixed = Move **{ $n } items to the trash**? Those on a disk without a Recycle Bin (USB stick, memory card, network drive) go to **the Trash of their folder** (the hidden folder .EyeCanSee-trash).

    Files: { $size }.{ $folders }
delete-confirm-many-some-permanent = Delete **{ $n } items**? **{ $k } of them are deleted for good**; the others go to the trash.

    Files: { $size }.{ $folders }
    { "**" }It cannot be undone.**
delete-bin-off-disk = The Recycle Bin is turned off for this disk.
delete-bin-off-computer = The Recycle Bin is turned off on this computer.
delete-many-folders = The folders are deleted with everything they contain.
delete-unseen-found = { $n ->
    [one] This folder contains
   *[other] The folder **{ $folder }** contains
} files or folders that EyeCanSee does not show, for example **{ $name }**.
    { $how ->
        [permanent] They will be deleted too
       *[trash] They will be moved to the trash too
    }: check it with your file manager if you are not sure.
delete-unseen-failed = The folder could not be checked: it may contain files or folders that EyeCanSee does not show.
delete-name-unsure = { $space ->
    [yes] Deletion stopped: **{ $folder }** contains **“{ $name }”**, a name that begins with a space.
        On this server it could be mistaken for another name, and the wrong item could be deleted.
   *[no] Deletion stopped: **{ $folder }** contains **“{ $name }”**.
        On this server the name could be mistaken for another, and the wrong item could be deleted.
}
delete-folder-or-link = Deletion stopped: the server does not say whether **{ $name }** is a folder or a link to another folder.
    If it were a link, the files of that other folder would be deleted.
delete-move-to-trash = Move to trash
delete-yes = Delete
delete-no = Cancel
opt-local-permanent = Delete the files on this computer for good, without the trash (dangerous)
opt-local-permanent-hint = Deleted files cannot be recovered. With the option off they go to the system trash.
opt-remote-delete = Deleting on phones and servers (they have no trash):
opt-remote-delete-folder = Move to the hidden .EyeCanSee-trash folder next to the file
opt-remote-delete-permanent = Delete for good
opt-tab-general = General
opt-tab-look = Appearance
opt-tab-viewer = Viewer
opt-tab-pdf = PDF
opt-tab-ocr = OCR
opt-tab-deleting = Deleting
opt-tab-thumbnails = Thumbnails
opt-tab-addons = Add-ons
opt-tab-diagnostics = Diagnostics
opt-log = Write a diagnostic log, from the next start
opt-log-hint = At every start EyeCanSee writes what it does to a new file in the logs folder: attach it when you report a problem. At 5 MB a new file is started; the 10 newest files are kept and the older ones are deleted.
opt-log-private = The log contains the names of the folders and files you open, the addresses and user names of your servers, and the serial numbers of your phones: read it before attaching it to a public report.
opt-log-variable = The EYECANSEE_LOG environment variable is set: it decides where the log goes, and this switch has no effect.
opt-log-now = This session writes its log to { $file }
opt-log-folder = Open the logs folder
opt-addons-text = Downloaded only if you want them.
    Each one is also offered when needed.
# Options > OCR: the heads of the columns of the languages.
opt-ocr-search = Search for a language…
opt-ocr-language = Language
opt-ocr-alphabet = Alphabet
opt-ocr-fast = Fast
opt-ocr-best = Best
# The two groups of the languages, when some are already here.
opt-ocr-here = Downloaded
opt-ocr-others = Other languages
opt-ocr-alphabets = Can't find the language? Choose the alphabet
opt-ocr-needed = Can't be removed: needed by { $languages }.
# What a cell of the table does, under the pointer and for a screen reader: "Download Italian, Fast (2.6 MB)".
opt-ocr-download = Download { $language }, { $quality } ({ $size })
opt-ocr-remove = Remove { $language }, { $quality }
opt-ocr-update = Update { $language }, { $quality }
opt-ocr-cancel = Cancel the download of { $language }, { $quality }
opt-under-thumbs = Under the thumbnails
opt-under-thumbs-hint = The details chosen go on one line under the name. With small thumbnails only the name stays.
opt-under-name = Name
opt-under-pixels = Dimensions in pixels
opt-under-pixels-hint = They are read from each photo when its thumbnail is made, and kept with it: the next time they appear at once.
opt-under-size = Size
opt-under-date = Date
opt-under-date-hint = When the photo was taken, if the file says so; otherwise when the file was modified. With the mouse over the date, a tip says which one it is.
opt-under-duration = Duration
opt-under-duration-hint = Of videos and audio files, beside the date. Read once from each file and kept with its thumbnail.
opt-under-drawing = Drawing number and revision
opt-under-drawing-hint = Of DWG and DXF drawings, before the size: from the title block (attributes such as DWG_NO or NUMBER, and REV), otherwise from the drawing's title and revision number. Read once from each drawing and kept with its thumbnail.
thumb-pixels = { $w } × { $h }
# After the number of a CAD drawing, under its thumbnail: "A-101 rev. C"
thumb-revision = rev. { $revision }
thumb-taken-on = Taken on { $date }
thumb-recorded-on = Recorded on { $date }
tip-taken = Taken
tip-recorded = Recorded
thumb-modified-on = Last modified: { $date }
thumb-too-large = Too large for a thumbnail
trash = Trash
menu-restore = Restore
menu-restore-all = Restore all
menu-empty-trash = Empty the trash…
trash-bar-has = This folder has a trash
trash-open = Open the trash
trash-bar-inside = Trash of the folder { $folder }
delete-confirm-empty-trash = **Empty this trash?**

    Everything inside it is deleted **for good**.
    { "**" }It cannot be undone.**
restore-taken = In **"{ $folder }"** there is already an item named **"{ $name }"**.
restore-replace = Replace
restore-keep-both = Keep both
restore-merge = Merge
delete-ntfs = This is an **NTFS disk**: the Files app (Nautilus) cannot restore from its trash.
    The file can still be restored: the guide (F1), in Deleting and the trash, says how.

opt-check-updates = Check for updates at startup
opt-check-updates-hint = When EyeCanSee starts, it asks GitHub for the latest release. A newer version is downloaded in the background and checked; it is installed only when you click "Install … and restart". This applies to the Windows copies (installer and zip) and to the AppImage. The copy from the Microsoft Store asks the Store instead, and the button opens its page.
update-install = Install { $version } and restart
update-failed = Cannot install the update: { $detail }
update-close-others = Close the other EyeCanSee windows first.
new-window-failed = Could not open a new window.
menu-check-updates = Check for updates
update-checking = Checking for updates…
update-latest = EyeCanSee { $version } is the latest version.
update-found = EyeCanSee { $version } is ready: click the red button at the top right to install it.
update-found-store = A newer EyeCanSee is in the Microsoft Store.
    Click the red button at the top right to open its page and update.
update-in-store = Update in the Microsoft Store
update-flatpak = This copy is a Flatpak.
    It is updated through flatpak update or your software centre.
update-scoop = This copy was installed with Scoop.
    To update it, run **scoop update eyecansee** in PowerShell or the Command Prompt.
update-rpm = This copy is the Fedora package.
    It is updated with the rest of the system, by sudo dnf upgrade or by your software centre (GNOME Software, Discover).
update-rpm-ostree = This copy is the Fedora package, layered with rpm-ostree on Fedora Atomic (Silverblue, Kinoite).
    It is updated with the system, by rpm-ostree upgrade and a restart, or by your software centre (GNOME Software, Discover).
update-unavailable = This copy is not updated by EyeCanSee.
    Development builds and copies built from the sources are never updated.
update-check-failed = Cannot check for updates: { $detail }
# After "The download failed:" or "Cannot check for updates:".
download-stalled = nothing has arrived from the server for a minute. Try again later.
download-no-data-folder = this system has no folder for the app's data
download-no-connection = check your internet connection.
download-no-answer = the server is not answering.
download-damaged = the file arrived damaged.
download-try-later = try again later.
download-stopped = the download stopped unexpectedly
update-no-file = release { $tag } has no file for this copy
update-incomplete-file = a file of release { $tag } is incomplete
update-no-sha = GitHub has no checksum (SHA-256) for { $name }
update-no-signature = release { $tag } has no signature for this file
update-bad-signature = the signature of { $name } is not valid
update-not-our-key = { $name } is not signed with an EyeCanSee key
update-signature-other = the signature of { $name } is for another file or version
update-no-folder = the program's folder was not found
update-store-own = the Microsoft Store installs its own updates
menu-redo-thumbs = Redo thumbnails
menu-redo-all-thumbs = Redo all thumbnails in the folder
key-shift-f5 = Shift + F5
convert-title = Save as
convert-original = Original
convert-result = Converted
convert-working = Converting…
convert-no-preview = There is no preview for this format: the file can be saved all the same.
convert-calculating = Working out the size…
convert-error = Cannot convert: { $detail }
convert-error-other = The image cannot be converted to this format.
convert-actual-one = 100% (drag the image to move around)
convert-split = Comparison line: the original on its left, the converted image on its right. Drag it, or use the arrow keys.
convert-pixels = { $w } × { $h } pixels
convert-frame-at = frame at { $time }
save-frame-subtitles = With the subtitles
convert-turned = { $turn ->
    [cw] rotated 90° clockwise in the viewer
    [half] rotated 180° in the viewer
    [ccw] rotated 90° anticlockwise in the viewer
    [flip-h] flipped horizontally in the viewer
    [flip-v] flipped vertically in the viewer
    [flip-h-cw] flipped horizontally and rotated 90° clockwise in the viewer
   *[flip-h-ccw] flipped horizontally and rotated 90° anticlockwise in the viewer
}
model-triangles = { $n } triangles
model-node-again = A part of the model is shown only once: the file repeats it in a way glTF does not allow
model-node-again-saved = { $name }: a part of the model was repeated in a way glTF does not allow; the new file has it only once
model-parts-missing = Some parts of the assembly are missing: they are in other files, which could not be opened
model-parts-missing-saved = { $name }: some parts of the assembly are in other files, which could not be opened; the new file does not have them
error-gltf-bin-missing = The file with the model's data is missing: **{ $detail }**
error-gltf-bin-outside = The file with the model's data is not read: EyeCanSee does not read files outside the model's folder or from the internet.
    { "**" }{ $detail }**
# { $detail }: empty, or the model's name in brackets (Convert).
error-gltf-data-damaged = The model's data written inside the file is damaged{ $detail }
error-glb-incomplete = The file is incomplete: the block with the model's data is missing{ $detail }
error-glb-cut = The file is incomplete{ $detail }
# { $expected }, { $actual }: sizes ("12.4 MB"), the one the file's header gives and the file's.
error-glb-cut-sizes = The file is incomplete{ $detail }: it should be { $expected } but it is { $actual }.
    Perhaps the download or the copy stopped: try downloading or copying it again.
# A 3D model with more triangles than EyeCanSee opens in its format: { $max } in millions (10, 20, 50), { $format } the kind of file.
# The formats read whole before the cap is met (OFF, Collada, VRML, X3D, FBX, IFC, a binary PLY left to the old parser, the CAD engine's) do not say why.
error-model-too-many-triangles = The model has more than { $max } million triangles.
    EyeCanSee opens { $format ->
        [obj] OBJ files
        [three-mf] 3MF files
        [ply-text] text PLY files
        [ply-binary] binary PLY files
        [ply-binary-whole] binary PLY files
        [stl] STL files
        [stl-text] text STL files
        [glb] GLB files
        [gltf] glTF files
        [three-ds] 3DS files
        [off] OFF files
        [collada] Collada files
        [vrml] VRML files
        [x3d] X3D files
        [fbx] FBX files
        [amf] AMF files
        [ifc] IFC files
       *[other] 3D models
    } with up to { $max } million triangles{ $format ->
        [off] .
        [collada] .
        [vrml] .
        [x3d] .
        [fbx] .
        [ply-binary-whole] .
        [ifc] .
        [other] .
       *[read] , so as not to fill the computer's memory.
    }
# A point cloud (PLY) with more points than EyeCanSee opens: { $max } in millions (2.5, 12.5), { $format } the kind of file.
error-model-too-many-points = The point cloud has more than { $max } million points.
    EyeCanSee opens { $format ->
        [ply-binary] binary PLY files
        [ply-binary-whole] binary PLY files
       *[ply-text] text PLY files
    } with up to { $max } million points{ $format ->
        [ply-binary-whole] .
       *[read] , so as not to fill the computer's memory.
    }
# The rarer refusals of a model or a drawing too large: { $max } in millions (1, 1.25, 200) where the sentence says "million", else as it is (1000 files, "2 GB" with its unit, 100 times).
error-model-too-many-offered = The model has more than { $max } million points and triangles, too many to open.
error-model-too-many-lines = The model has more than { $max } million lines and points, too many to open.
error-model-too-many-placed = The model repeats its parts more than { $max } million times, too many to open.
error-model-too-many-inlined = The model includes other files more than { $max } times, too many to open.
error-model-unpacks-too-large = Unpacked, the file would take more than { $max }, too much to open.
error-model-unpacks-too-many-times = Unpacked, the file would be more than { $max } times larger, too much to open.
error-drawing-too-many-points = The drawing has more than { $max } million points, too many to open.
error-drawing-too-many-entities = The drawing has more than { $max } million elements, too many to open.
error-drawing-too-many-placed = The drawing repeats its blocks more than { $max } million times, too many to open.
# A model refused before the cap of its triangles, because reading it would take too much memory (the tree of a 3MF or an AMF, the rows of a PLY in text, the data a glTF makes from nothing): no number.
error-model-needs-too-much-memory = The file would take too much memory to open.
# A model that places the same parts so many times that reading them again would take too long: no number.
error-model-takes-too-long = The model repeats its parts so many times that it would take too long to open.
# A model not exported as GLB: the file cannot be larger than 4 GB.
error-model-glb-too-large = The new GLB would be too large: at most 4 GB.
# A STEP, IGES or BREP model on which the CAD engine, a program of its own, worked longer than its time: it was stopped (#175). $seconds: 120 in the viewer, 15 for a thumbnail.
error-model-timeout = The CAD engine took too long on this model and was stopped (after { $seconds } seconds).
# A STEP, IGES or BREP model that needed more memory than the CAD engine may take (4 GB): it was stopped (#175).
error-model-memory = The model needs more memory than the CAD engine may use.
# A 3D model, of any format, with only lines and points, or empty.
error-model-no-surfaces = The model has no surfaces to show.
# A BREP model with an edge or a surface without an end, or a model of any format with points too far apart to be drawn.
error-model-endless = The model has parts that run to infinity: EyeCanSee cannot show it.
# A 3D model or a DWG drawing in a version of its format that is not read (glTF 1.0, VRML 1.0, OFF in four dimensions or binary, DWG before R13).
error-model-version = The file is in a version of its format that EyeCanSee cannot read.
# A DXF, DWG or HP-GL drawing with nothing in its model space, or only things that are not drawn.
error-drawing-empty = The drawing has nothing that EyeCanSee can show.
# A DWG drawing that asks a password to be opened.
error-drawing-protected = The drawing is protected by a password: EyeCanSee cannot open it.
# A few words after a file's name in the list of a message ("a.gltf: the file a.bin is missing"): no capital, no full stop.
error-gltf-bin-missing-brief = the file { $detail } is missing
error-gltf-bin-outside-brief = the data is outside the model's folder ({ $detail })
error-gltf-data-damaged-brief = the data written inside the file is damaged
error-glb-incomplete-brief = the block with the data is missing
error-glb-cut-brief = the file is incomplete
error-glb-cut-sizes-brief = the file is incomplete
error-model-too-many-triangles-brief = more than { $max } million triangles
error-model-too-many-points-brief = more than { $max } million points
error-model-too-many-offered-brief = more than { $max } million points and triangles
error-model-too-many-lines-brief = more than { $max } million lines and points
error-model-too-many-placed-brief = parts repeated more than { $max } million times
error-model-too-many-inlined-brief = other files included more than { $max } times
error-model-unpacks-too-large-brief = unpacked, more than { $max }
error-model-unpacks-too-many-times-brief = unpacked, more than { $max } times larger
error-drawing-too-many-points-brief = more than { $max } million points
error-drawing-too-many-entities-brief = more than { $max } million elements
error-drawing-too-many-placed-brief = blocks repeated more than { $max } million times
error-model-needs-too-much-memory-brief = too much memory to open
error-model-takes-too-long-brief = parts repeated too many times
error-model-glb-too-large-brief = the new GLB would be too large: at most 4 GB
error-model-timeout-brief = took too long to read
error-model-memory-brief = needs too much memory
error-model-no-surfaces-brief = no surfaces to show
error-model-endless-brief = parts that run to infinity
error-model-version-brief = a format version that cannot be read
error-drawing-empty-brief = nothing to show
error-drawing-protected-brief = protected by a password
# The keys of the viewer, under the status bar: a list for each group, with its title (`keys_list::group_title`); a `-print` list is the one before with Ctrl + P (#385).
hint-image-files = →, Space, Page Down: next | ←, Backspace, Page Up: previous | Home, End: first, last | Page Down, Page Up on a TIFF with pages: next, previous page
hint-image-zoom = Wheel, + and −: zoom (Ctrl + wheel when the wheel changes image) | Drag: move a zoomed image | 0: fit the window | 1: 100%
hint-image-edit = Ctrl + R, Ctrl + Shift + R: rotate right, left | Ctrl + Z: undo an unsaved rotation | Ctrl + Y, Ctrl + Shift + Z: redo the rotation | Ctrl + E: edit image | Ctrl + S, Ctrl + Shift + S: save, save as | Ctrl + C: copy the image, to paste it into another program
hint-image-view = Space on an animation: pause and play | Space on a motion photo: play its video | P on a 360° panorama: 360° view | F11: full screen | F1: guide | Double click: { $double } | Enter: back to the grid | Esc: back, or close EyeCanSee like the window's ✕
hint-image-edit-print = Ctrl + R, Ctrl + Shift + R: rotate right, left | Ctrl + Z: undo an unsaved rotation | Ctrl + Y, Ctrl + Shift + Z: redo the rotation | Ctrl + E: edit image | Ctrl + S, Ctrl + Shift + S: save, save as | Ctrl + P: print | Ctrl + C: copy the image, to paste it into another program
hint-pano-files = →, Space, Page Down: next | ←, Backspace, Page Up: previous | Home, End: first, last
hint-pano-zoom = Drag: look around | Wheel, + and −: zoom (Ctrl + wheel when the wheel changes image) | 0: starting view | 1: 100% in the middle
hint-pano-edit = Ctrl + R, Ctrl + Shift + R: rotate right, left (shown flat) | Ctrl + E: edit image | Ctrl + S, Ctrl + Shift + S: save, save as | Ctrl + C: copy the image, to paste it into another program
hint-pano-view = P: flat photo | F11: full screen | F1: guide | Double click: { $double } | Enter: back to the grid | Esc: back, or close EyeCanSee like the window's ✕
hint-pano-edit-print = Ctrl + R, Ctrl + Shift + R: rotate right, left (shown flat) | Ctrl + E: edit image | Ctrl + S, Ctrl + Shift + S: save, save as | Ctrl + P: print | Ctrl + C: copy the image, to paste it into another program
hint-video-play = Space, click: pause and play | Ctrl + ← →: 5 seconds back, forward | J, L: 10 seconds back, 30 forward | Ctrl + Page Up, Page Down: previous, next chapter (file, when the video has none) | Full stop, comma: one frame forward, back | Shift + comma, full stop: slower, faster | T: time left or length
hint-video-volume = ↑ ↓, wheel: volume | M: audio on and off | V: subtitles on and off
hint-video-turn = Ctrl + R, Ctrl + Shift + R: rotate right, left | Ctrl + Z: undo an unsaved rotation | Ctrl + Y, Ctrl + Shift + Z: redo the rotation | Ctrl + S: save the rotation | Ctrl + Shift + S: save the frame shown as an image | Ctrl + C: copy the frame, to paste it into another program
hint-media-files = →, Page Down: next | ←, Backspace, Page Up: previous | Home, End: first, last
hint-viewer-leave = F11: full screen | F1: guide | Double click: { $double } | Enter: back to the grid | Esc: back, or close EyeCanSee like the window's ✕
hint-audio-play = Space, click: pause and play | Ctrl + ← →: 5 seconds back, forward | J, L: 10 seconds back, 30 forward | Ctrl + Page Up, Page Down: previous, next chapter (file, when it has none) | Shift + comma, full stop: slower, faster | T: time left or length
hint-audio-volume = ↑ ↓, wheel: volume | M: audio on and off
hint-pdf-pages = Wheel, two fingers on the touchpad: scroll | ↓, ↑: scroll a little | Page Down, Page Up: next, previous page | Home, End: first, last page
hint-pdf-pages-print = Wheel, two fingers on the touchpad: scroll | ↓, ↑: scroll a little | Page Down, Page Up: next, previous page | Home, End: first, last page | Ctrl + P: print
hint-pdf-zoom = Ctrl + wheel, + and −: zoom | Drag outside the text: move | 0: the whole page | 1: 100%
hint-pdf-text = Drag over the text: select | Double click on a word: select it | Ctrl + A: all the text | Ctrl + C: copy the selected text | Ctrl + F: search
hint-pdf-view = F9: show or hide the page thumbnails | Ctrl + L: layers | F11: full screen | F1: guide | Double click outside the text: { $double } | Enter: back to the grid | Esc: back, or close EyeCanSee like the window's ✕
hint-pdf-files = →, Space: next file | ←, Backspace: previous file | Ctrl + Home, Ctrl + End: first, last file
hint-model-turn = Arrows or drag: rotate | Shift + drag, middle button drag: move | Wheel, + and −: zoom | 0: starting view
hint-model-section = S: section on and off | X, Y, Z: axis of the section | Full stop, comma or Alt + wheel: move the section | F: the other side of the section
hint-viewer-measure = M: measure | Ctrl + Shift + S: save as an image | Ctrl + C: copy the image, to paste it into another program
hint-model-files = Space, Page Down: next | Backspace, Page Up: previous | Home, End: first, last
hint-cad-zoom = Wheel, + and −: zoom (Ctrl + wheel when the wheel changes file) | Drag: move | 0: whole drawing | 1: 100%
hint-cad-layers = Ctrl + L: layers | N, Shift + N: next, previous difference of a comparison
hint-cad-files = →, Space, Page Down: next | ←, Backspace, Page Up: previous | Home, End: first, last
hint-cad-layouts-layers = L, Shift + L: next, previous layout | Ctrl + L: layers | N, Shift + N: next, previous difference of a comparison
hint-cad-layouts-files = →, Space, Page Down: next file | ←, Backspace, Page Up: previous file | Home, End: first, last file
hint-measure-cad-points = Click: a point, snapped to ends, middles, centres and crossings | D: distance | A: area | G: angle | Enter, double click: close an area | Backspace: take back the last point | Ctrl + C: copy the results | Esc: clear the points, then close Measure | M: close Measure
hint-measure-cad-files = →, ←, Space, Page Down, Page Up, Home, End: other files
hint-measure-cad-view = Ctrl + L, N, Shift + N, Ctrl + Shift + S, F11, F1: as usual
hint-measure-cad-layouts = L, Shift + L: next, previous layout
hint-measure-3d-points = Click two points: their distance | Backspace: take back the last point | Ctrl + C: copy the results | Esc: clear the points, then close Measure | M: close Measure
hint-measure-3d-section = S, X, Y, Z, F, full stop, comma and Alt + wheel: the section, as usual
hint-measure-3d-files = Space, Page Down, Page Up, Home, End: other files
hint-measure-3d-view = Ctrl + Shift + S, F11, F1: as usual | Enter: back to the grid
menu-layers = Layers of the drawing
menu-layers-pdf = Layers of the document
key-layers = Ctrl + L
cad-layers-title = Layers
cad-layers-close = Close the layers panel (Ctrl + L)
cad-layers-off = Only for a DWG or DXF drawing open in the viewer, with something drawn on its layers
cad-layers-count = { $shown } of { $total } shown
cad-layers-search = Search
cad-layers-all-on = All on
cad-layers-all-off = All off
cad-layers-all-hint = For the layers in the list: all of them, or only those found by the search
cad-layers-none = No layer with this name
menu-measure = Measure
menu-compare = Compare drawings
compare-off = Choose two CAD drawings in the grid to compare them
compare-reading = Comparing the drawings…
compare-failed =
    The drawings could not be compared
    { $error }
compare-both = In both
compare-only = Only in { $name }
compare-status = Compared with { $name }: { $n ->
    [one] 1 difference
   *[other] { $n } differences
} (N: next)
compare-units = ⚠ Different units: { $first } in { $a }, { $second } in { $b }. Compared as they are, not converted.
compare-no-unit = no unit
model-not-drawn = **The model could not be drawn.** Turn or zoom the view to try again.
measure-off = Only for a CAD drawing or a 3D model in the viewer
measure-title = Measure
measure-distance = Distance
measure-area = Area
measure-angle = Angle
measure-perimeter = Perimeter
measure-hint-distance = click two points; they snap to ends, middles, centres and crossings
measure-hint-area = click the corners; Enter or a double click closes the shape
measure-hint-angle = click a point, the corner, then a point on the other side
measure-hint-3d = click two points on the model for their distance
measure-measuring = Measuring the model…
measure-size = Size (X × Y × Z)
measure-surface = Surface
measure-volume = Volume
measure-open = not available: the model is not closed ({ $n } open edges)
measure-flipped = not available: some faces are flipped ({ $n } edges)
measure-no-unit = the file does not say the unit of measure
measure-copy = Copy
section-title = Section
section-flip = Other side
section-keys = Alt + wheel, comma, full stop: move · X, Y, Z: axis · F: other side · S: off
section-open = not filled: the model is not closed
cad-model = Model
cad-units = units
cad-pictures-left-out = Some images of the drawing are not shown: too many to draw
keys-button = Keys
keys-group-now = Now
keys-group-move = Moving
keys-group-select = Selecting and finding
keys-group-files = Files
keys-group-images = Images
keys-group-other = Other
keys-group-other-images = Other images
keys-group-zoom-move = Zoom and move
keys-group-edit = Rotate, edit and save
keys-group-leave = View and exit
keys-group-pages = Pages
keys-group-text = Text
keys-group-other-files = Other files
keys-group-playback = Playback
keys-group-volume = Volume and subtitles
keys-group-turn-save = Rotate and save
keys-group-turn-zoom = Rotate and zoom
keys-group-section = Section
keys-group-measure-save = Measure and save
keys-group-layers = Layers, layouts and compare
keys-group-tools = Tools
keys-group-view = View
keys-group-changes = Edits
keys-group-file = File
keys-group-frame = Frame
keys-group-copies = Copies
menu-export-3d = Export as a 3D model…
status-exported = Saved as { $name }
model-export-title = Export as a 3D model
model-export-count = { $n ->
    [one] One 3D model chosen.
   *[other] { $n } 3D models chosen.
}
model-export-format = Format:
model-export-where = Each copy goes next to its model, with the same name; a name already taken gets " (2)".
model-export-ok = Export
model-export-done-title = Export finished
model-export-partly-title = Partly exported
model-export-none-title = No model exported
model-export-cancelled = Export cancelled
# Of a drawing too. Stopped because the phone was unplugged or does not answer, as transfer-copy-stopped.
model-export-stopped = Export stopped
# A STEP assembly: some of its parts are in files of their own, missing or on a phone or a server.
model-export-parts-heading = { $n ->
    [one] 1 model exported without some of its parts
   *[other] { $n } models exported without some of their parts
}
model-export-parts-why = They are in other files, which could not be opened.
model-export-pictures-heading = { $n ->
    [one] 1 model exported without its images
   *[other] { $n } models exported without their images
}
model-export-pictures-why = { $n ->
    [one] Its new format cannot hold images: their colours were put on the model instead. glTF (GLB) and OBJ keep them.
   *[other] Their new format cannot hold images: their colours were put on the models instead. glTF (GLB) and OBJ keep them.
}
model-export-surfaces-heading = { $n ->
    [one] 1 model exported without all of its materials
   *[other] { $n } models exported without all of their materials
}
model-export-surfaces-why = { $n ->
    [one] Its new format cannot hold everything about its materials (how smooth or metallic they are, bumps, shadows in the creases, their own light). glTF (GLB) keeps it all.
   *[other] Their new format cannot hold everything about their materials (how smooth or metallic they are, bumps, shadows in the creases, their own light). glTF (GLB) keeps it all.
}
model-export-smaller-heading = { $n ->
    [one] 1 model exported with smaller images
   *[other] { $n } models exported with smaller images
}
model-export-smaller-why = { $n ->
    [one] EyeCanSee reduces larger images to 2048 pixels, and saves them that way.
   *[other] EyeCanSee reduces larger images to 2048 pixels, and saves them that way.
}
model-export-left-out-heading = { $n ->
    [one] 1 model exported without some of its images
   *[other] { $n } models exported without some of their images
}
model-export-left-out-why = { $n ->
    [one] It has more than 64 images: EyeCanSee reads the first 64, and saves those.
   *[other] They have more than 64 images: EyeCanSee reads the first 64, and saves those.
}
model-export-solids-heading = { $n ->
    [one] 1 model exported with its points and lines turned into triangles
   *[other] { $n } models exported with their points and lines turned into triangles
}
model-export-solids-why = { $n ->
    [one] In the new file, each point and each line is replaced by a small shape made of triangles.
        It looks as before, but a program for point clouds no longer opens it as a cloud.
   *[other] In the new files, each point and each line is replaced by a small shape made of triangles.
        They look as before, but a program for point clouds no longer opens them as clouds.
}
model-export-running = Exporting 3D models
model-export-counts = Model { $n } of { $total }
model-export-files = { $n ->
    [one] 1 model exported.
   *[other] { $n } models exported.
}
model-export-before-cancel = { $n } of { $total } models exported before cancelling.
model-export-failed-heading = { $n ->
    [one] 1 model not exported
   *[other] { $n } models not exported
}
model-export-again-heading = { $n ->
    [one] 1 model exported with a change
   *[other] { $n } models exported with a change
}
model-export-again-why = { $n ->
    [one] It repeated one of its parts in a way glTF does not allow: the new file has it only once.
   *[other] They repeated one of their parts in a way glTF does not allow: the new files have it only once.
}
# The window of Export, when models already read have more triangles than EyeCanSee opens in the format chosen: { $n } of them, { $all } yes when they are all the models chosen, { $max } the cap in millions, { $format } the format ("OBJ").
model-export-beyond = { $n ->
    [one] { $all ->
        [yes] The model has
       *[no] One of the models has
    }
   *[other] { $n } of the models have
} more than { $max } million triangles: EyeCanSee will not be able to open the new { $format } { $n ->
    [one] file. You can still export it.
   *[other] files. You can still export them.
}
model-export-beyond-heading = { $n ->
    [one] 1 model exported to a file that EyeCanSee will not be able to open
   *[other] { $n } models exported to files that EyeCanSee will not be able to open
}
model-export-beyond-why = { $n ->
    [one] It has more triangles than EyeCanSee can open in that format.
   *[other] They have more triangles than EyeCanSee can open in that format.
}
hint-edit-select = Click: select an object | Drag: move it | Drag a corner or an end: resize (Shift keeps the proportions of a box; a pasted piece keeps them by itself, and Shift frees them) | Drag the round handle above the object: rotate it (Shift: 15° at a time) | Double click on a text or bubble: change its text | I, Shift + I: eyedropper, on an object with a colour | Del: delete | Esc: deselect the object, then close the editor
hint-edit-marquee = Drag: choose an area | Shift + drag: a square | Ctrl + C: copy the area | Ctrl + X: cut it | Ctrl + V: paste as an object | Click or Esc: deselect the area (Esc again: close the editor)
hint-edit-arrow = Drag: draw | Drag the middle point: bend | Drag an end: move it | Drag the round handle: rotate (Shift: 15° at a time) | I, Shift + I: eyedropper on the image, on the screen | Alt + click: take a colour, the tool stays | Del: delete | Esc: deselect, then close the editor
hint-edit-line = Drag: draw | Drag the middle point: bend | Drag an end: move it | Drag the round handle: rotate (Shift: 15° at a time) | I, Shift + I: eyedropper on the image, on the screen | Alt + click: take a colour, the tool stays | Del: delete | Esc: deselect, then close the editor
hint-edit-pen = Drag: draw | Drag a corner: stretch | Drag the round handle: rotate (Shift: 15° at a time from where it was) | I, Shift + I: eyedropper on the image, on the screen | Alt + click: take a colour, the tool stays | Del: delete | Esc: deselect, then close the editor
hint-edit-rect = Drag: draw | Shift + drag: a square | Drag a corner: resize (Shift: same proportions) | Drag the round handle: rotate (Shift: 15° at a time) | I, Shift + I: eyedropper on the image, on the screen | Alt + click: take a colour, the tool stays | Del: delete | Esc: deselect, then close the editor
hint-edit-ellipse = Drag: draw | Shift + drag: a circle | Drag a corner: resize (Shift: same proportions) | Drag the round handle: rotate (Shift: 15° at a time) | I, Shift + I: eyedropper on the image, on the screen | Alt + click: take a colour, the tool stays | Del: delete | Esc: deselect, then close the editor
hint-edit-highlight = Drag: highlight | Shift + drag: a square | Drag a corner: resize (Shift: same proportions) | Drag the round handle: rotate (Shift: 15° at a time) | I, Shift + I: eyedropper on the image, on the screen | Alt + click: take a colour, the tool stays | Del: delete | Esc: deselect, then close the editor
hint-edit-spotlight = Drag: light a part | Shift + drag: a square or a circle | Drag a corner: resize (Shift: same proportions) | Drag the round handle: rotate (Shift: 15° at a time) | Del: delete | Esc: deselect, then close the editor
hint-edit-text = Click: put a text to type | Enter: new line | Double click on a text: change it | Drag the round handle: rotate (Shift: 15° at a time) | I, Shift + I: eyedropper on the image, on the screen | Alt + click: take a colour, the tool stays | Del: delete the text (when you are not typing it) | Esc: end the text, then close the editor
hint-edit-bubble = Drag: draw a bubble, then type its text | Enter: new line | Drag the end of the tail: point it | Drag a corner: resize (Shift: same proportions) | Drag the round handle: rotate (Shift: 15° at a time) | Double click: change the text | I, Shift + I: eyedropper on the image, on the screen | Alt + click: take a colour, the tool stays | Del: delete | Esc: end the text, then close the editor
hint-edit-step = Click: next number | Drag a corner: resize (Shift: same proportions) | Drag the round handle: rotate (Shift: 15° at a time) | I, Shift + I: eyedropper on the image, on the screen | Alt + click: take a colour, the tool stays | Del: delete | Esc: deselect, then close the editor
hint-edit-stamp = Click: put the stamp | Drag a corner: resize | Drag the round handle: rotate (Shift: 15° at a time) | I, Shift + I: eyedropper on the image, on the screen | Alt + click: take a colour, the tool stays | Del: delete | Esc: deselect, then close the editor
hint-edit-lens = Drag: draw a magnifier | Shift + drag: a square or a circle | Drag a corner: resize (Shift: same proportions) | Drag the round handle: rotate (Shift: 15° at a time) | I, Shift + I: eyedropper on the image, on the screen | Alt + click: take a colour, the tool stays | Del: delete | Esc: deselect, then close the editor
hint-edit-cover = Drag: cover | Shift + drag: a square | Drag a corner: resize (Shift: same proportions) | Drag the round handle: rotate (Shift: 15° at a time) | I, Shift + I: eyedropper on the image, on the screen | Alt + click: take a colour, the tool stays | Del: delete | Esc: deselect, then close the editor
hint-edit-crop = Drag a side or corner: crop | Drag the round handle above the crop, or just outside a corner: rotate the image (Shift: 15° at a time) | Drag inside: move the crop | Drag farther out: move the view | Shift + wheel: rotate by 0.1° | Double click: whole image in view | Enter: apply | Esc: close the editor
hint-edit-tools = V, M, A, L, P, R, E, H, S, T, U, N, K, Z, B, C: the tools | Tab, Shift + Tab: the buttons of the bar and of the tools
hint-edit-view = Wheel, + and −: zoom | 0: whole image | Right or middle button drag: move the view (with Crop: any button, outside the crop)
hint-edit-changes = Ctrl + Z: undo | Ctrl + Y, Ctrl + Shift + Z: redo | Ctrl + R, Ctrl + Shift + R: rotate right, left | Ctrl + Alt + I: resize | Ctrl + C, Ctrl + V: copy the object selected or the result, paste the object or an image (with Area: see Now) | Ctrl + D: duplicate the object selected
hint-edit-file = Ctrl + S, Ctrl + Shift + S: save, save as | F1: guide
hint-grid-move = Arrows: move | Home, End: first, last | Enter: open | Backspace: parent folder
hint-grid-tab = Tab, Shift + Tab: next, previous item, then the bookmarks, the devices, the network folders and the folders on the left
hint-grid-select = Shift + arrows, Shift + Home, Shift + End: extend the selection | Ctrl + A: select all | Letters: go to the name that starts with them (* for any letters) | Ctrl + I: filter, only the names that match | Esc: close the "Go to" box, then the filter, then stop copying everything
hint-grid-letters = ↓ ↑ with the "Go to" box open: next, previous name that matches | Backspace with the box open: take back a letter
hint-grid-files = Ctrl + C, Ctrl + X, Ctrl + V: copy, cut, paste | Ctrl + Shift + C: stop copying the selected | Ctrl + Z: undo the last move or copy of files, or the last Save of the pages of a PDF | F2: rename | Ctrl + Shift + N: new folder | Del: delete | Shift + Del: delete for good
hint-grid-images = Ctrl + R, Ctrl + Shift + R: rotate right, left | Ctrl + E: edit image | Ctrl + Shift + S: save as | Ctrl + B: convert | Ctrl + D: find duplicates | Ctrl + N: new image
# With printing built in (#385, feature `print`): the lists above with Ctrl + P.
hint-grid-images-print = Ctrl + R, Ctrl + Shift + R: rotate right, left | Ctrl + E: edit image | Ctrl + Shift + S: save as | Ctrl + B: convert | Ctrl + P: print | Ctrl + D: find duplicates | Ctrl + N: new image
hint-grid-other = Ctrl + Shift + D: bookmarks | Ctrl + 1, Ctrl + 2: grid, details | F5: read the folder again | Shift + F5: redo the thumbnails | F11: full screen | F1: guide
# With the keyboard in the panel on the left, only the keys that work there (#384): the block's own, then those of the grid.
hint-grid-tree = ↓ ↑ → ← in the folders on the left: next, previous, open, close | Backspace: parent folder
hint-grid-bookmarks = ↓ ↑: next, previous bookmark | Enter: open
hint-grid-devices = ↓ ↑: next, previous device | → ←: show, hide its folders | Enter: open
hint-grid-network = ↓ ↑: next, previous network folder | Enter: open
hint-grid-panel-find = Ctrl + I: filter, only the names that match | Esc: close the filter, then stop copying everything
hint-grid-panel-files = Ctrl + V: paste | Ctrl + Z: undo the last move or copy of files, or the last Save of the pages of a PDF | Ctrl + Shift + N: new folder
hint-grid-panel-images = Ctrl + D: find duplicates | Ctrl + N: new image
hint-dup-copies = ↑ ↓: move between the copies | Space: tick or untick the copy | Click on an image: open it in the viewer (Esc comes back here, with the ticks)
hint-dup-other = Tab, Shift + Tab: the buttons of the page | F1: guide | Esc: close (Enter does not delete)
hint-jobs = F6, then Enter: cancel a job (F6 again: the next one)
hint-phone-left = F6, then Enter: close the box of the cancelled copy on the phone
hint-help-open = F1: close the guide | Esc twice in a row: close it, with the pointer or the keyboard in the guide, or with the guide over a window
hint-options-open = Esc: close the Options
hint-asking = Enter: answer the open window | Esc: close it
hint-address = Enter: open the address | Tab: write the folder proposed in grey | Esc: take the proposal away, then leave the bar
hint-pdf-find = Enter, Shift + Enter: next, previous result | Esc: close the search
hint-pdf-selected = Esc: deselect the text
hint-print-wait = Esc: cancel printing
keys-double-grid = back to the grid
keys-double-full = enter and leave full screen
cad-engine-title = CAD engine
cad-engine-ask = Opening CAD models (STEP, IGES, BREP) needs the CAD engine, downloaded once: { $size }.
cad-engine-ask-update = The CAD engine you have is an older version: update it to open STEP, IGES and BREP models ({ $size }).
cad-engine-button = Download the CAD engine ({ $size })
cad-engine-update-button = Update the CAD engine ({ $size })
cad-engine-missing = The CAD engine is missing.
cad-engine-missing-brief = the CAD engine is missing
pdf-engine-missing = The PDF engine is missing.
magick-ask = Opening this file needs the additional formats, downloaded once: { $size }.
magick-ask-update = The additional formats you have are an older version: update them to open this file ({ $size }).
magick-button = Download the additional formats ({ $size })
magick-update-button = Update the additional formats ({ $size })
magick-missing = The additional formats are missing.
magick-missing-brief = the additional formats are missing
addon-video = Video engine
addon-video-about = Plays videos and audio files.
addon-ffmpeg = FFmpeg
addon-ffmpeg-about = Converts videos, saves rotated videos and photos as HEIC.
addon-cad = CAD engine
addon-cad-about = Opens 3D models from CAD programs (STEP, IGES, BREP).
addon-magick = Additional formats
addon-magick-about = Opens less common formats, such as PSB (Photoshop) and XCF (GIMP).
# PDF engine (#396, feature `pdf`).
addon-pdf = PDF engine
addon-pdf-about = Shows the pages of PDF documents.
# OCR engine (#507).
addon-ocr = OCR engine
addon-ocr-about = Reads the text in images and scanned PDFs.
# In the viewer, on a PDF without the PDF engine (pdf_view.rs): its download.
pdf-engine-title = PDF engine
pdf-engine-ask = Viewing PDF documents needs the PDF engine, downloaded once: { $size }.
pdf-engine-ask-update = The PDF engine you have is an older version: update it to view PDF documents ({ $size }).
pdf-engine-button = Download the PDF engine ({ $size })
pdf-engine-update-button = Update the PDF engine ({ $size })
addon-download = Download
addon-update = Update
addon-downloaded = Downloaded.
addon-older = You have an older version: it is not used until you update it.
addon-on-system = Already on this computer: { $version }.
addon-system-only = Not downloaded: Options > Video is set to "Always the system's".
first-start-welcome = Welcome to EyeCanSee
first-start-welcome-text = Choose your language and colours.
first-start-welcome-later = In Tools > Options… you can change them at any time.
first-start-addons = Add-ons
first-start-addons-text = They are large and not everybody needs them.
    Tick the ones you want to download now.
first-start-addons-later = The others are offered when you need them.
    You can find them all in Tools > Options… > Add-ons.
first-start-addons-why = { $what ->
    [update] { $n ->
        [one] There is a new version of an add-on you downloaded.
            Tick it if you want to update it now.
       *[other] There are new versions of { $n } add-ons you downloaded.
            Tick the ones you want to update now.
    }
    [both] There are new add-ons, and new versions of the ones you downloaded.
        Tick the ones you want to download now.
   *[new] { $n ->
        [one] There is a new add-on.
            Tick it if you want to download it now.
       *[other] There are { $n } new add-ons.
            Tick the ones you want to download now.
    }
}
first-start-addons-alone-later = You can find all the add-ons in Tools > Options… > Add-ons.
first-start-count = { $n } of { $of }
first-start-back = Back
first-start-next = Next
first-start-skip = Skip
first-start-download = Download
first-start-done = Done
first-start-leave = { $n ->
    [one] You chose 1 add-on but did not download it.
   *[other] You chose { $n } add-ons but did not download them.
}
first-start-leave-download = Download and close
first-start-leave-close = Close without downloading
# In the bar: downloads that failed after the window was closed; $names, the add-ons.
first-start-failed = The download failed: { $names }. You can try again from Tools > Options… > Add-ons.

# The count of the copies in use (#443, copy_count.rs), only of who says yes: the last page of the
# first-start window, then the box in Options > General.
count-copy-title = Will you tell me that you use it?
count-copy-text =
    EyeCanSee is free, with no ads and no account. I ask one thing in return: let me know that you use it.

    If you say yes, I count one more copy. I don't know who you are, and you can stop whenever you want in Options.
count-copy-yes = Yes, count this copy
count-copy-how = How it works: once a day the program reads a small file on GitHub, which sees your IP address, as with any download.
count-copy-privacy = Privacy policy
opt-count-copy = Count this copy among those in use
opt-count-copy-hint = When you tick this box and then at startup, at most once a day, EyeCanSee reads a small file on GitHub (there is one for each version and kind of copy: Microsoft Store, AppImage, Flatpak…). We only see how many times each file has been read in all; GitHub sees your IP address, as with any download. It does not change the update check.

# The desktop icon on Windows (#210): Tools menu, first-start window, messages.
menu-desktop-icon = Create desktop icon
desktop-icon-title = Desktop icon
desktop-icon-question = Do you want EyeCanSee on the desktop, to start it with a double click?
desktop-icon-yes = Yes
desktop-icon-no = No
desktop-icon-choose = Choose Yes or No.
desktop-icon-done = The icon is on the desktop.
desktop-icon-later = With Tools > Create desktop icon you can make one at any time.
desktop-icon-failed = The icon could not be created.
desktop-icon-not-removed = The icon could not be removed.
desktop-icon-made = The icon **{ $name }** is on the desktop.
desktop-icon-there = An icon that starts EyeCanSee is already on the desktop.
# EyeCanSee as the default app on Windows (#325): Options > General, first-start window, message.
default-app-title = Default app
default-app-text =
    Windows lets only you choose the app that opens each type of file.
    The button opens EyeCanSee in Default apps in Windows Settings: there you choose the file types EyeCanSee should open.
# …-w10: on Windows 10, where the button opens the general Default apps page.
default-app-text-w10 =
    Windows lets only you choose the app that opens each type of file.
    The button opens Default apps in Windows Settings. There choose **Set defaults by app**, then **EyeCanSee**, then **Manage**, and finally the file types it should open.
default-app-button = Make EyeCanSee the default…
default-app-hint = Opens EyeCanSee in Default apps in Windows Settings, where you choose the file types it opens. Windows leaves this choice to you.
default-app-hint-w10 = Opens Default apps in Windows Settings. There choose **Set defaults by app**, then **EyeCanSee**, then **Manage**. Windows leaves this choice to you.
default-app-later = You can do it at any time from Tools > Options… > General.
default-app-opened = Windows Settings is open at EyeCanSee: choose the types there, then come back here.
default-app-opened-w10 = Windows Settings is open at Default apps. Choose **Set defaults by app**, then **EyeCanSee**, then **Manage**, and finally the types. Then come back here.
default-app-failed = Windows Settings could not be opened.
default-app-pdf = Open PDF documents with EyeCanSee
default-app-pdf-text = If you want, PDFs open with EyeCanSee when you double-click them.
default-app-pdf-later = You can change it at any time from Tools > Options… > PDF.
default-app-pdf-too = To open PDFs with EyeCanSee too, choose .pdf there as well.
default-app-pdf-failed = The app that opens PDF documents could not be changed.
default-app-bad-address = The address cannot be opened: { $uri }
default-app-unknown-copy = Windows does not know this copy
default-app-explain =
    This copy of EyeCanSee is **not registered in Windows**: the zip copy writes nothing to the system.
    To open a file type with it, right-click a file of that type and choose **Open with > Choose another app**.
    Then **Choose an app on your PC**, **eyecansee.exe** in **{ $folder }**, and **Always**.
    More in the guide (F1).
default-app-explain-gone =
    This copy of EyeCanSee is **not registered in Windows**: its registration is missing.
    To put it back, install EyeCanSee again.
    To open a file type with it, right-click a file of that type and choose **Open with > Choose another app**.
    Then **Choose an app on your PC**, **eyecansee.exe** in **{ $folder }**, and **Always**.
    More in the guide (F1).
convert-file-size = { $size } on disk
convert-ratio = { $percent }% of the original
# The name of a control written before it ("Quality:").
convert-named = { $name }:
convert-format = Format
convert-quality = Quality
convert-speed = Speed
convert-speed-hint = A lower speed gives a smaller file, with the same quality.
convert-lossless = Lossless: the same pixels as the original.
convert-gif = At most 256 colours.
convert-keep-meta = Keep the metadata (EXIF, XMP, IPTC, colour profile)
meta-keep = Metadata
meta-keep-hint = What the new file keeps of the original's metadata. "All but the place" leaves out the GPS position and the city, state and country, for a photo to share; "None" keeps only the colour profile, which the image needs to look right.
meta-keep-all = All (EXIF, XMP, IPTC, colour profile)
meta-keep-no-place = All but the place (no GPS position)
meta-keep-nothing = None (only the colour profile)
# The image has a cover box and the photo records where it was taken (#359).
edit-place-kept =
    This photo records the place where it was taken.
    Choose "All but the place" to leave it out.
convert-keep-density = Keep the metadata (resolution only)
convert-ultra-hdr-lost = This photo is Ultra HDR: it stays HDR only if you save it as JPEG and keep the metadata.
convert-over-white = What is **brighter than white** in the original is made less bright.
convert-first-only = This image is animated: only the frame shown is saved.
convert-one-page = This file has { $total } pages: only page { $n } is saved.
convert-all-pages = All the pages ({ $total })
# All the pages ticked: only the one shown is made before Save, so this is its size.
convert-page-size = Page { $n } of { $total }: { $size } on disk. All the pages are saved.
convert-page-failed = Page { $detail } cannot be converted, so nothing was saved. Untick All the pages to save only the page shown.
convert-pages-too-large = Saving all the pages would need more than half of the memory of this computer, so nothing was saved. Untick All the pages to save only the page shown.
convert-no-meta = The original has no metadata.
convert-meta-unsupported = This format cannot keep metadata.
convert-meta-density-only = This format keeps only the resolution (dpi), when the original has one.
# Between the last two names of a list ("EXIF and XMP").
list-and = and
convert-meta-too-large = The new file will be saved without the original's { $parts } data, because it is too large for a JPEG file.
# In Save as and in the question of the editor's Save: a picture file cut short that opens all the same.
save-end-missing = The end of this file is missing: the new file will have the part of the image that can be seen.
# In the same places: a block of metadata that cannot be read, and that the new file goes without.
save-meta-unread = Some of this photo's metadata cannot be read: the new file will not have it.
convert-folder = Folder
convert-name = File name
convert-save = Save
convert-cancel = Cancel
convert-exists = An item with this name already exists: the new file will be saved as { $name }.
# Under the name in Save as, when it ends in the extension of another format. $ext: "png"; $format: "JPEG".
convert-other-ext = The name ends in .{ $ext }, but the file will be in { $format } format.
convert-saved-elsewhere-title = Image saved
convert-saved-elsewhere = Saved as **{ $path }**.

    The image shown is the original, as it is on disk.
convert-chroma = Colour detail
convert-chroma-full = Full (4:4:4)
convert-chroma-half = Half (4:2:2)
convert-chroma-quarter = Quarter (4:2:0)
convert-chroma-grey = Greys only
convert-progressive = Progressive (appears blurry first while loading)
convert-optimize = Optimised compression (smaller, same quality)
convert-arithmetic = Arithmetic coding (smaller, but many programs cannot open it)
convert-jpeg-lossless = Lossless JPEG (many programs cannot open it)
convert-png-level = Compression level (0 = none)
convert-png-filter = Filter
convert-filter-adaptive = Adaptive
convert-filter-average = Average
convert-none = None
convert-lossy = Lossy
convert-lossless-mode = Lossless
convert-near-lossless = Near lossless (100 = off)
convert-sharp-yuv = Sharper colour edges (slower)
convert-effort = Compression effort
convert-alpha-quality = Transparency quality
convert-ten-bit = 10 bits per colour
convert-heic-needs-ffmpeg = HEIC (needs FFmpeg)
convert-heic-system-only = The system FFmpeg cannot save as HEIC. Under Tools > Options… > Video you can choose the one EyeCanSee downloads.
error-heic-too-large = This image is too large for HEIC (at most about 142 million pixels).
error-heic-no-ffmpeg = No FFmpeg on this computer can save as HEIC.
convert-avif-rgb = RGB inside the file (for graphics, larger)
convert-compression = Compression
convert-deflate-fast = Deflate, fast
convert-deflate-best = Deflate, maximum
convert-predictor = Horizontal predictor (smaller with LZW and Deflate)
convert-gif-quality = Colour reduction quality
convert-tga-rle = Compressed (RLE; a few old programs cannot open it)
convert-ico-reduced = An icon holds at most 256 × 256 pixels: the image is reduced.
convert-on-white = No transparency in this format: transparent parts become white.
convert-pdf-on-white = With loss, the transparent parts become white. Without loss they stay transparent.
# A picture saved as PDF (#22): the page it goes on; A4, A3 and Letter are written so.
convert-pdf-page = Page
convert-pdf-paper-image = As large as the image
pdf-save-too-large = This image is too large for a PDF with these options.
menu-image = Image
menu-transform = Transform
tf-flip-h = Flip horizontally
tf-flip-v = Flip vertically
tf-rotate-cw = Rotate 90° clockwise
tf-rotate-ccw = Rotate 90° anticlockwise
tf-rotate-180 = Rotate 180°
menu-rotate-crop = Rotate and crop…
# The copy an edit saves next to the original: "photo (edited).jpg".
edit-copy-word = edited
rc-rotation = Rotation
rc-reset = Back to 0°
rc-straighten = Straighten
rc-straighten-hint = Draw a line along the horizon, or along something upright: the image rotates to make it level.
rc-one-only = "Edit image" and "Rotate and crop" work on one image at a time. To rotate several images together use the items above or Convert…
rename-one-only = Rename works on one file at a time.
rc-rotation-hint = You can also drag the round handle above the crop, or just outside one of its corners; with Shift it turns 15° at a time. Shift + mouse wheel on the image: 0.1° at a time.
rc-crop = Crop
rc-free = Free proportions
rc-original = As the original
rc-custom = Custom
rc-swap = Swap width and height
rc-inside = No empty corners
rc-inside-hint = The largest crop with no empty corners.
rc-whole = Whole image
rc-whole-hint = All of the rotated image, with the empty corners filled.
rc-empty = Empty corners
rc-transparent = Transparent
rc-color = Colour
rc-jpeg-white = JPEG has no transparency: Save makes the empty corners white.
rc-save = Save
rc-save-hint = Saves a copy next to the original, named as the original with "(edited)"; the original stays as it is.
rc-save-as-hint = Saves the result as a new file, in the format you choose; the original stays as it is.
rc-close = Close
rc-discard = Don't save
rc-leave = The changes to **{ $name }** are not saved.

    { "**" }Save** writes them over the original.
    { "**" }Save as…** makes a new file.
    { "**" }Don't save** loses them.
# As rc-leave, when the original goes to a trash: Save asks nothing more.
rc-leave-trash = The changes to **{ $name }** are not saved.

    { "**" }Save** writes them over the original, which goes to the trash.
    { "**" }Save as…** makes a new file.
    { "**" }Don't save** loses them.
rc-leave-folder = The changes to **{ $name }** are not saved.

    { "**" }Save** writes them over the original, which goes to this folder's Trash.
    { "**" }Save as…** makes a new file.
    { "**" }Don't save** loses them.
menu-edit-image = Edit image…
key-edit = Ctrl + E
edit-tool-select = Select
edit-tool-arrow = Arrow
edit-tool-line = Line
edit-tool-pen = Freehand
edit-tool-rect = Rectangle
edit-tool-ellipse = Ellipse
edit-tool-highlight = Highlighter
edit-tool-spotlight = Spotlight
edit-tool-text = Text
edit-tool-stamp = Stamps
edit-tool-lens = Magnifier
edit-tool-bubble = Speech bubble
edit-tool-step = Step numbers
edit-tool-cover = Cover
edit-tool-crop = Rotate and crop
edit-save-copy = Save copy
edit-update-copy = Update copy
edit-update-hint = Saves the earlier copy again, with all the changes; if it is gone or another program changed it, a new copy is made.
edit-update-confirm = **{ $copy }** is written again with the changes.

    The original stays as it is.
edit-overwrite-again = **{ $name }** was already overwritten: it is now written again with all the changes.
    The original stays in the trash.
edit-copy-gone = The copy saved before is gone or was changed by another program: a new copy was made.
edit-off-sending = The last save is still in progress.
edit-overwrite-busy = A save of **{ $name }** is still in progress.
    You can overwrite it as soon as that save ends.
edit-save-more = More ways to save
edit-off-unchanged = No changes to save.
edit-off-preparing = The image is still being prepared.
edit-off-undo = Nothing to undo.
edit-off-redo = Nothing to redo.
edit-off-copying = Copying to the clipboard.
edit-zoom-in = Zoom in
edit-zoom-out = Zoom out
edit-col-red = Red
edit-col-orange = Orange
edit-col-yellow = Yellow
edit-col-green = Green
edit-col-blue = Blue
edit-col-purple = Purple
edit-col-black = Black
edit-col-white = White
edit-col-other = Other colour
edit-tip-select = Click an object to select it, drag it to move it.
edit-tip-draw = Drag on the image to draw (with Shift a square or a circle); drag the middle point of a line or an arrow to bend it.
edit-tip-text = Click the image where the text goes.
edit-tip-stamp = Choose a stamp in the bar, then click the image to put it there.
edit-stamp-check = Check
edit-stamp-cross = Cross
edit-stamp-warning = Warning
edit-stamp-info = Information
edit-stamp-question = Question
edit-stamp-star = Star
edit-stamp-thumbs-up = Thumbs up
edit-stamp-thumbs-down = Thumbs down
edit-stamp-heart = Heart
edit-stamp-smile = Smile
edit-stamp-grin = Big smile
edit-stamp-frown = Frown
edit-stamp-circle-check = Check in a circle
edit-stamp-circle-x = Cross in a circle
edit-stamp-exclamation = Exclamation mark
edit-stamp-ban = Not allowed
edit-stamp-plus = Plus
edit-stamp-minus = Minus
edit-stamp-up = Arrow up
edit-stamp-down = Arrow down
edit-stamp-left = Arrow left
edit-stamp-right = Arrow right
edit-stamp-flag = Flag
edit-stamp-pin = Place
edit-stamp-target = Target
edit-stamp-idea = Idea
edit-stamp-bell = Bell
edit-stamp-lock = Closed lock
edit-stamp-unlock = Open lock
edit-stamp-eye = Look
edit-stamp-clock = Clock
edit-stamp-calendar = Calendar
edit-stamp-mail = Mail
edit-stamp-phone = Phone
edit-stamp-home = Home
edit-stamp-camera = Camera
edit-stamp-person = Person
edit-stamp-people = People
edit-stamp-award = Award
edit-stamp-trophy = Trophy
edit-stamp-crown = Crown
edit-stamp-verified = Verified
edit-stamp-shield = Safe
edit-stamp-bookmark = Bookmark
edit-stamp-gift = Gift
edit-stamp-party = Party
edit-stamp-rocket = Rocket
edit-stamp-fire = Fire
edit-stamp-bolt = Lightning
edit-stamp-sparkles = Sparkles
edit-stamp-sun = Sun
edit-stamp-moon = Moon
edit-stamp-cloud = Cloud
edit-stamp-coffee = Coffee
edit-stamp-car = Car
edit-stamp-plane = Plane
edit-stamp-hand = Hand
edit-stamp-more = More stamps
edit-tip-spotlight = Drag on the image over what must stand out: the rest is darkened (with several, all of them stay bright); with Shift a square or a circle.
edit-intensity = Intensity
edit-tip-lens = Drag on the image to draw a magnifier: it shows the part under it larger; with Shift a square or a circle.
edit-zoom = Zoom:
edit-lens-objects = Magnify objects too
edit-lens-objects-hint = The magnifier also enlarges the objects drawn before it (those drawn after it stay over it). Cover boxes and filters always show.
edit-round = Round
edit-square = Square
edit-tip-bubble = Drag on the image to draw a bubble, then type its text; drag the end of its tail to point it.
edit-bubble-rounded = Rounded
edit-bubble-oval = Oval
edit-bubble-square = Square
edit-bubble-cloud = Thought (cloud)
edit-bubble-shout = Shout
edit-letters = Letters:
edit-tip-step = Click the image to put the next number; you can change it in the bar.
edit-step-number = Number
edit-tip-cover = Drag over what must be hidden: nothing of it is left in the saved file.
edit-tip-crop = Drag sides and corners to crop; the round handle, or just outside a corner, to rotate.
rc-apply = Apply
rc-apply-hint = Back to the previous tool, with the result cropped. Ctrl + Z undoes the crop.
rc-reset-off = The angle is already 0°.
rc-swap-off = With free or 1:1 proportions there is nothing to swap.
rc-color-off = Choose Colour first.
edit-head-filled = Filled head
edit-head-open = Open head
edit-head-double = Head at both ends
edit-head-dot = Dot
# The list of the fonts, for a screen reader only.
edit-font = Font
edit-font-default = Default
edit-font-hint = Point at a font in the list to see the text in it; click one to choose it.
# The eyedroppers, one for each colour: { $name } is one of the names below.
edit-pick = { $name }: takes a colour from anywhere on the screen, with the system's picker (this button or Shift + I). The I key takes it from the image, drawings included
edit-pick-other = { $name }: takes a colour from anywhere on the screen, with the system's picker
edit-pick-image = { $name }: take a colour from the image
edit-pick-name = Eyedropper
edit-pick-border = Border eyedropper
edit-pick-fill = Fill eyedropper
edit-pick-letters = Letters eyedropper
edit-pick-outline = Outline eyedropper
edit-pick-back = Background eyedropper
edit-picked = Colour taken: { $codes } (code copied to the clipboard)
edit-pick-size = One pixel, or the average of the pixels around it
# The colours the eyedroppers took: the list, the values to copy, the buttons that use a colour.
edit-taken = Colours taken
edit-taken-none = No colour taken
edit-taken-hint = Click a value to copy it
edit-taken-copy = Copy { $value }
edit-taken-copied = Copied: { $value }
edit-taken-clear = Clear
edit-use = Use
edit-use-border = Use for the border
edit-use-fill = Use for the fill
edit-use-letters = Use for the letters
edit-use-outline = Use for the outline
edit-use-back = Use for the background
# The same in every language today (audit 5.16): the key of Close, the sizes of the eyedropper, the zoom of a magnifier.
key-esc = Esc
edit-pick-one = 1 px
edit-pick-three = 3×3
edit-pick-five = 5×5
edit-lens-times = { $zoom }×
edit-pick-screen-busy = Choose the point of the screen in the system's window.
edit-pick-failed = Cannot take the colour from the screen: the I key takes it from the image.
    ({ $detail })
edit-pick-no-answer = the system did not answer
edit-pick-no-colour = the system sent no colour
edit-pick-not-here = not possible on this system
edit-result-failed = The edited image could not be made: { $detail }
edit-result-failed-alone = The edited image could not be made.
edit-tip-pick = Click the image to take its colour; Esc cancels.
edit-props-next = Next object:
edit-props-next-hint = Colour, width and opacity are those of the next object you draw with this tool. To change one already drawn, select it.
edit-props-selected = Selected object:
edit-props-selected-hint = The changes go to the selected object, and stay for the next ones of the same kind.
edit-border = Border:
edit-fill = Fill:
edit-fill-none = No fill
edit-tool-marquee = Area
edit-tip-marquee = Drag on the image to choose an area; Ctrl + C copies it, Ctrl + X cuts it, Ctrl + V pastes it as an object.
edit-copy-part = Copy the area
edit-cut-part = Cut the area
edit-paste-part = Paste
edit-off-no-marquee = Choose an area first, dragging on the image.
edit-off-no-clip = Nothing to paste: copy or cut an area first.
edit-paste-none = There is no image on the clipboard.
edit-paste-too-big = Not pasted: the image is { $w } × { $h } pixels, and the editor accepts at most { $max } per side and { $mp } megapixels in all.
edit-crop-max = The crop cannot be larger: at most { $w } × { $h } pixels, and { $mp } megapixels in all.
edit-copy-too-large = The copy is too large for other programs ({ $size }, at most 16 MB): it can be pasted only here, with Ctrl + V.
status-image-copying = Preparing the image for the clipboard…
status-image-copied = Image copied: Ctrl + V pastes it into another program.
status-frame-copied = Frame copied: Ctrl + V pastes it into another program.
image-copy-x11-too-large = Image not copied: it is too large for this desktop's clipboard ({ $size }, at most 16 MB). You can save it with Save as… and open the file in the other program.
image-copy-memory = Image not copied: it would need about { $need } of RAM, more than half of this computer's ({ $ram }).
image-copy-failed = Image not copied: { $detail }
image-copy-failed-other = Image not copied: copying it to the clipboard did not work.
edit-part-copied = Area copied: Ctrl + V pastes it as an object, also in another program.
edit-part-copied-reduced = Copied at 8000 pixels on the long side.
edit-object-copied = The object is copied, not the whole image: Ctrl + V pastes it.
edit-filters = Filters
edit-tools-grip = Drag to move the tools; let go at the left edge to attach them again
edit-tools-detach = Detach the tools
edit-tools-attach = Attach the tools to the left edge
edit-tools-no-room = There is no room to detach it: make the window bigger
edit-filters-part = On the area chosen:
edit-filters-whole = On the whole image (for one area only, choose it first with Area):
edit-filter-blur = Blur
edit-filter-pixelate = Pixelate
edit-filter-sharpen = Sharpen
edit-filter-gray = Black and white
edit-filter-sepia = Sepia
edit-filter-brightness = Brightness
edit-filter-contrast = Contrast
edit-filter-done = Done
edit-filter-done-hint = The filter is already applied: it stays as it is and goes into the file with Save copy. A click on the filter opens it again to change it.
edit-filter-amount = Intensity
edit-filter-not-cover = For private text or numbers use Cover (B): Blur and Pixelate do not really hide them.
edit-text-curve = On a curve
edit-text-curve-hint = The text follows a line: drag its middle point to bend it, its ends to stretch or rotate it.
edit-outline = Outline
edit-outline-hint = A line round the letters, to read them on any photo.
edit-text-back = Background
edit-text-back-hint = A box behind the letters (on a curve: a band along all its line).
edit-margin = Margin
edit-corners = Corners
menu-new-image = New image…
key-new-image = Ctrl + N
menu-open-clipboard = Open from clipboard
clip-open-name = Pasted image
clip-open-title = Open from clipboard
clip-open-none = The clipboard has no image.
    Copy one in another program first (a screenshot, an image from a web page), then choose Open from clipboard again.
new-title = New image
new-name = New image
new-size = Size
new-custom = Custom
new-width-height = Width × Height
new-swap = Swap width and height
new-dpi = Resolution
new-dpi-off = The resolution is for sizes in millimetres, centimetres or inches.
new-background = Background
new-white = White
new-transparent = Transparent
new-colour = Colour
new-pixels = { $w } × { $h } pixels
new-too-big = { $w } × { $h } pixels, { $mp } megapixels: a new image can have at most { $max } megapixels.
new-create = Create
# The same in every language today (audit 4.16): units written after a number. New image's sizes and resolution, the frames a second of a video or a 3D model, the seconds of the slideshow, the pixels, altitude, speeds, bit rate and audio of the metadata panel.
unit-px = px
unit-mm = mm
unit-cm = cm
unit-in = in
unit-dpi = dpi
unit-fps = fps
unit-seconds = s
unit-khz = kHz
unit-mbits = Mbit/s
unit-kmh = km/h
unit-m = m
# The same in every language today (audit 1.18): sizes of files, minutes and hours of a time left.
unit-kb = KB
unit-mb = MB
unit-gb = GB
unit-minutes = min
unit-hours = h
# The same in every language today (audit 1.18): percent and degrees of the editor's fields and sliders.
unit-percent = %
unit-degrees = °
new-letter = Letter
new-legal = Legal
new-square = Square
new-story = Upright, for stories
edit-new-off = It is a new image: there is no file yet to write over. Use Save as…
edit-undo = Undo
edit-redo = Redo
edit-resize = Resize
edit-resize-hint = Changes the size of the image in pixels; what you drew follows it. Ctrl + Z undoes it.
key-edit-resize = Ctrl + Alt + I
resize-title = Resize the image
resize-now = Now
resize-size = New size
resize-pixels = { $w } × { $h } pixels
resize-unit-pixels = pixels
resize-percent = percent
resize-keep = Keep the proportions
resize-keep-off = The image has been rotated: changing the proportions would distort it.
resize-result = The result will be
resize-same = It is the size the image has now.
resize-too-big = Too large: at most { $max } pixels per side and { $mp } megapixels in all.
resize-apply = Resize
edit-copy = Copy
edit-copied = The result is on the clipboard.
edit-width = Thickness
edit-size = Size
edit-opacity = Opacity
edit-solid = Solid
edit-dashed = Dashed
edit-dotted = Dotted
edit-delete = Delete
edit-turn-hint = How far the object is rotated. You can also drag the round handle above it; hold Shift to rotate it 15° at a time.
edit-patch-ccw = Rotate the piece 90° anticlockwise
edit-patch-cw = Rotate the piece 90° clockwise
edit-patch-flip-h = Flip the piece horizontally
edit-patch-flip-v = Flip the piece vertically
edit-patch-width = Width
edit-patch-height = Height
edit-patch-keep-hint = Width and height change together, here and when you drag a corner. Hold Shift while dragging a corner to change them separately.
edit-patch-front = Bring to front
edit-patch-back = Send to back
edit-select-hint = Select an object to change it, or choose a tool.
edit-text-hint = Click on the image where the text goes, then type it here.
edit-animated = **{ $name }** cannot be edited: it is animated, and only the first image would be saved.
edit-animated-off = This image is animated: only the first image would be saved.
# The editor on a page of a TIFF of several: in the status bar, then in the questions of its saves.
edit-page = Page { $page } of { $total }
edit-copy-pages = The copy has all { $total } pages: only page **{ $page }** is edited, the others stay as they are.
edit-page-1-bit = The page is in **black and white, 1 bit** per pixel (as a fax): once edited it is saved in greys or in colour, and takes more space.
edit-page-cmyk = The page is in **CMYK**, the colours of printing: once edited it is saved in RGB.
# Under the choice of the metadata, when not all of it.
edit-pages-keep = The other pages keep all their metadata.
# Not saved: the TIFF was written meanwhile, and the page edited is not found in it for sure.
edit-page-changed = **{ $detail }** has changed in the meantime, and the page open here is no longer there as it was: nothing was saved. With Save as… you can keep it, with your changes, in a new file.
edit-overwrite = Overwrite the original…
edit-overwrite-short = Overwrite…
edit-overwrite-hint = Writes the edited image over the original, after asking; the original goes to the trash, also when deleting for good is chosen in the Options.
edit-overwrite-yes = Overwrite
edit-save-confirm = A copy of **{ $name }** is saved next to it as **{ $copy }**.

    The original stays as it is.
edit-loss-lossy = The copy is **compressed again** and may lose a little quality.
edit-loss-8bit = The copy has **8 bits per colour**, fewer than the original: the finest shades stay only in the original.
edit-loss-hdr = The copy is a 16-bit PNG: what is **brighter than white** in the original is made less bright.
edit-loss-ultra-hdr = The copy is no longer **Ultra HDR**: the HDR part stays only in the original.
edit-loss-video = The copy has no **video**: the motion photo stays only in the original.
edit-loss-pictures = The copy is the photo alone: the **depth map** or the other images the original carries stay only in the original.
edit-loss-other = The copy is the photo alone: the **other data** the original file holds stay only in the original.
edit-loss-meta = The copy is a JPEG without the original's **{ $parts }** data, because it is too large for a JPEG file.
edit-overwrite-trash = **{ $name }** is replaced by the edited image.

    The original goes **to the trash**.
edit-overwrite-folder = **{ $name }** is replaced by the edited image.

    The original goes to **this folder's Trash** (the hidden folder .EyeCanSee-trash), where **Open the trash** restores it.
edit-over-loss-lossy = The new file is **compressed again** and may lose a little quality.
edit-over-loss-8bit = The new file has **8 bits per colour**, the original more.
edit-over-loss-hdr = The new file has 16 bits per colour: what is **brighter than white** in the original is cut.
edit-over-loss-ultra-hdr = The new file is no longer **Ultra HDR**: its HDR part is lost.
edit-over-loss-video = The new file has no **video**: the motion photo becomes a still photo.
edit-over-loss-pictures = The new file is the photo alone: the **depth map** or the other images the original carries are not kept.
edit-over-loss-other = The new file is the photo alone: the **other data** the original file holds are not kept.
edit-over-loss-meta = The new file is a JPEG without the original's **{ $parts }** data, because it is too large for a JPEG file.
edit-leave = The changes to **{ $name }** are not saved.

    { "**" }Save** makes a copy next to the original.
    { "**" }Save as…** makes a new file where you choose.
    { "**" }Don't save** loses them.
edit-leave-over = The changes to **{ $name }** are not saved.

    { "**" }Save** writes them over the original, which goes to the trash.
    { "**" }Save as…** makes a new file where you choose.
    { "**" }Don't save** loses them.
edit-leave-new = The new image **{ $name }** is not saved yet.

    With **Save** or **Save as…** you choose where to save it and in which format.
    { "**" }Don't save** loses it.
edit-temp-copy = A temporary copy made by Windows: choose where to save it, because Windows may delete anything saved next to it.
edit-remote-phone = The image is edited in a copy on this computer: Save sends the result to the phone.
edit-remote-server = The image is edited in a copy on this computer: Save sends the result to the server.
edit-open-later = { $name } opens when you close the editor.
key-rotate-cw = Ctrl + R
key-rotate-ccw = Ctrl + Shift + R
menu-save = Save
key-save = Ctrl + S
menu-save-copy = Save as…
menu-save-frame = Save frame as…
key-save-copy = Ctrl + Shift + S
# Printing (#385, feature `print`).
menu-print = Print…
key-print = Ctrl + P
save-confirm-trash = Save the changes over **{ $name }**?

    The original goes **to the trash**.
save-confirm-folder = Save the changes over **{ $name }**?

    The original goes to **this folder's Trash** (the hidden folder .EyeCanSee-trash), where **Open the trash** restores it.
save-confirm-permanent = Save the changes over **{ $name }**?

    The original is deleted **for good**.
save-yes = Save
save-failed = Cannot save.
    { $detail }
# The same, once the picture is no longer on the screen.
save-failed-name = Cannot save { $name }.
    { $detail }
## Extract pages… and Remove pages… of a TIFF (src/pages_page.rs, #439)
menu-pages-extract = Extract pages…
menu-pages-remove = Remove pages…
pages-extract-title = Extract pages
pages-remove-title = Remove pages
pages-extract-what = Tick the pages of **{ $name }** to copy into a new file. This file does not change.
pages-choose-remove = Tick the pages to take out of **{ $name }**.
pages-extract-ok = Extract
pages-remove-ok = Remove…
pages-all = All
pages-none = None
pages-page = Page { $n }
pages-unreadable = Cannot be read
pages-chosen = Pages ticked: { $n } of { $total }
pages-shift-hint = Shift + click ticks all the pages up to that one.
# The name of the new file: { $name }.
pages-new-file = New file: { $name }
# In the name of the new file, between brackets: { $n } pages; { $pages } which ones, as "2-4, 7", when { $known } is yes.
pages-new-name = { $known ->
    [yes] { $n ->
        [one] page { $pages }
       *[other] pages { $pages }
    }
   *[no] { $n } pages
}
pages-extracted = Pages saved in { $name }
pages-none-chosen = Tick at least one page.
pages-file-changed = **{ $detail }** has changed in the meantime: nothing was removed. Open it again and choose the pages.
# The question of Remove: { $n } pages go, { $pages } which ones, { $left } stay in the file { $name }.
pages-remove-what = { $n ->
    [one] Remove page **{ $pages }** from **{ $name }**?
   *[other] Remove **{ $n } pages** ({ $pages }) from **{ $name }**?
}
pages-remove-left = { $left ->
    [one] **1 page** stays in the file.
   *[other] **{ $left } pages** stay in the file.
}
pages-remove-trash = The original, with all its pages, goes **to the trash**.
pages-remove-folder = The original, with all its pages, goes to **this folder's Trash** (the hidden folder .EyeCanSee-trash), where **Open the trash** restores it.
pages-remove-permanent = The original is deleted **for good**: the pages removed cannot be recovered.
pages-remove-yes = { $n ->
    [one] Remove 1 page
   *[other] Remove { $n } pages
}
pages-too-large = This file is too large for this computer's memory: its pages cannot be extracted or removed here.
pages-off-choose = Select one TIFF with several pages.
pages-off-kind = Only for a TIFF with several pages.
pages-off-one = This file has only one page.
pages-off-temp = This is a temporary copy made by Windows: first copy the file to a folder of the computer.
pages-off-here = Here a file cannot be replaced safely. Use Extract pages… and tick the pages to keep.
## Pages of a PDF: the page with all of them (src/pdf_pages.rs)
menu-edit-pages = Edit pages…
pdfpages-remove = Remove the ticked pages
pdfpages-was = was page { $n }
pdfpages-turned = turned { $degrees }° clockwise
pdfpages-number-was = { $n } (was { $was })
pdfpages-moving = { $n ->
    [one] Move { $n } page
   *[other] Move { $n } pages
}
pdfpages-signed = This PDF has a digital signature, and a change would break it. Save as… and Extract pages… put your changes in a new file.
pdfpages-denied = The author of this document does not allow changing it. To change this: Tools > Options… > PDF.
pdfpages-backup-engine = This PDF opens only with the backup engine: its pages can be viewed and printed, not changed.
pdfpages-old-engine = The PDF engine you have cannot change pages: update it from Tools > Options… > Add-ons.
pdfpages-choose-one = Select a single PDF.
pdfpages-password = This PDF has a password: open it first and type the password.
hint-pages-choose = Arrows, Home, End, Page Up, Page Down: move | Space: tick or untick the page | Shift + Space: tick or untick up to this one | Ctrl + A: tick all
hint-pages-edit = Ctrl + R, Ctrl + Shift + R: rotate right, left | Ctrl + ←, Ctrl + →: move the ticked pages back, forward | Del: remove | Ctrl + Z: undo | Ctrl + Y, Ctrl + Shift + Z: redo
hint-pages-file = Ctrl + S, Ctrl + Shift + S: save, save as | Tab, Shift + Tab: the buttons of this screen | F1: guide | Esc: close
keys-edit-pages = edit pages
# F1 there opens the guide at the section with this title: as written in docs/help/en/pdf.md.
pdfpages-help-section = Editing the pages

## Pages of a PDF: Save, Save as, Extract (src/pdf_pages/save.rs)
# While the PDF engine makes the new file; under it, after some seconds.
pdfpages-making = Making the new PDF…
pdfpages-making-about = A large PDF can take up to two minutes, and other PDFs wait in the meantime. **{ $name }** has not been touched.
# In the question of Save, then pages-remove-left: { $n } pages taken out.
pdfpages-save-removed = { $n ->
    [one] **1 page** is taken out.
   *[other] **{ $n } pages** are taken out.
}
# In the question of Save, Save as and Extract, when the PDF has a form and pages are left out.
pdfpages-form = This PDF has a form that EyeCanSee cannot clean. What is written in the fields of the pages left out **stays inside the new file**, even though it can no longer be seen.
# As pdfpages-form, when the pages or the tags (descriptions of the pictures…) of the PDF cannot be followed; after it when both are said.
pdfpages-words = This PDF is built in a way that EyeCanSee cannot clean up. The descriptions of the pictures and the comments of the pages left out **may stay inside the new file**, even though they can no longer be seen.
# In the name of the new file of Save as: "scan (edited).pdf".
pdfpages-copy-word = edited
# In the status bar.
pdfpages-saved = { $name } saved.
pdfpages-saved-undo = { $name } saved. Ctrl + Z undoes it.
# Why Save and Save as are off.
pdfpages-nothing = Nothing has been changed.
pdfpages-too-large = This PDF is too large for this computer's memory: changes to its pages cannot be saved here, and pages cannot be extracted.
pdfpages-too-many = Too many changes at once for the PDF engine. Undo the last ones until Save works, save, then make the others.
# In place of kept-title, kept-failed-phone and kept-failed-server, for a PDF.
pdfpages-kept-title = PDF not saved
pdfpages-kept-phone = **{ $name }** was not saved on the phone.

    { $error }

    The new PDF is kept on this computer, in this folder, until it is saved on the phone:

    { $folder }
pdfpages-kept-server = **{ $name }** was not saved on the server.

    { $error }

    The new PDF is kept on this computer, in this folder, until it is saved on the server:

    { $folder }
# Undo of a save (src/file_undo/saved.rs).
menu-undo-save = Undo save
undo-saving-title = Undoing the save
off-undo-save-remote = Cannot undo: the last save was on a phone or a server.
off-undo-save-gone = Cannot undo: the original of the last save was deleted for good.
undo-save-done = **{ $name }** is as it was before the save. The version saved is in the trash.
undo-save-changed = **{ $name }** was left as it is: it was changed, renamed or removed after the save.
undo-save-gone = **{ $name }** was left as it is: the original is no longer in the trash.
undo-save-failed = The save of **{ $name }** was not undone: the file is as it was saved.
undo-save-not-back = **"{ $name }"** could not be put back in its place: the original and the saved version are in the trash.
undo-save-one-left = **"{ $name }"** could not be put back in its place: only one of the two versions is in the trash.
undo-save-none-left = **"{ $name }"** could not be put back in its place: neither of the two versions is in the trash.

## Pages of a PDF: errors of the engine (src/pdf_engine/write.rs)
pdf-error-write = The PDF engine could not make the new PDF. The original is as it was.

## Pages of a TIFF (src/tiff_file.rs, #439)
tiff-error-not-tiff = The file is not a TIFF.
tiff-error-cut = The file is incomplete or damaged: not all its pages can be read.
tiff-error-no-such-page = The file has no page { $detail }.
tiff-error-no-pages = At least one page must stay in the file.
tiff-error-unsupported = This TIFF is written in an unusual way that EyeCanSee cannot change without losing something.
tiff-error-byte-order = These pages are written in two different ways and cannot go in the same TIFF.
tiff-error-too-large = The new TIFF would be too large.
tiff-error-check = The new file, read again, is not whole: the original was left as it was.
## Errors said plainly (src/fault.rs). $known is "yes" when the file's name is known, then in $name.
fault-denied = { $known ->
    [yes] Access denied to **"{ $name }"**: the file or the folder is protected, and you do not have permission to read or change it.
   *[no] Access denied: the file or the folder is protected, and you do not have permission to read or change it.
}
fault-read-only = { $known ->
    [yes] The disk or the folder is read-only: **"{ $name }"** cannot be written there.
   *[no] The disk or the folder is read-only: nothing can be written there.
}
fault-no-space = { $known ->
    [yes] There is no space left on the disk for **"{ $name }"**: free some space and try again.
   *[no] There is no space left on the disk: free some space and try again.
}
fault-no-space-replace = { $known ->
    [yes] There is not enough space on the disk to replace **"{ $name }"**: while it is being replaced, the disk needs room for a second copy of the file.
        Free some space and try again.
   *[no] There is not enough space on the disk to replace the file: while it is being replaced, the disk needs room for a second copy of it.
        Free some space and try again.
}
fault-too-large = { $known ->
    [yes] **"{ $name }"** is too large for this disk: some disks, such as FAT32 USB sticks, only take files smaller than 4 GB.
   *[no] The file is too large for this disk: some disks, such as FAT32 USB sticks, only take files smaller than 4 GB.
}
fault-not-found = { $known ->
    [yes] **"{ $name }"** is not there any more: it may have been moved, renamed or deleted.
   *[no] The file or folder is not there any more: it may have been moved, renamed or deleted.
}
fault-exists = { $known ->
    [yes] There is already an item named **"{ $name }"** there.
   *[no] There is already an item with this name there.
}
fault-in-use = { $known ->
    [yes] **"{ $name }"** is open in another program: close that program and try again.
   *[no] The file is open in another program: close that program and try again.
}
fault-bad-name = { $known ->
    [yes] The name **"{ $name }"** is not accepted there: it is too long, or has characters this disk does not allow.
   *[no] The name is not accepted there: it is too long, or has characters this disk does not allow.
}
fault-unplugged = { $known ->
    [yes] **"{ $name }"**: the disk was disconnected.
   *[no] The disk was disconnected.
}
fault-trash-link = { $known ->
    [yes] **"{ $name }"**: the trash of this disk is a link, not a folder.
   *[no] The trash of this disk is a link, not a folder.
}
# As the sentences above, in a few words after a file's name in the list of a message.
fault-denied-brief = access denied
fault-read-only-brief = read-only disk or folder
fault-no-space-brief = no space left on the disk
fault-no-space-replace-brief = not enough space on the disk
fault-too-large-brief = too large for this disk
fault-not-found-brief = no longer there
fault-exists-brief = an item with this name is already there
fault-in-use-brief = open in another program
fault-bad-name-brief = name not accepted there
fault-unplugged-brief = the disk was disconnected
fault-trash-link-brief = the trash of this disk is a link, not a folder
## Titles of the message and confirmation windows.
save-title = Save over the original
save-not-possible = Cannot save over the original
leave-title = Changes not saved
kept-title = Image not saved
kept-saved-title = Copy saved
file-removed-title = File removed
phone-stalled-title = The phone does not answer
bm-missing-title = Bookmark not available
taken-title = Name already in use
delete-title-trash = Move to the trash
delete-title-permanent = Delete for good
delete-title-empty = Empty the trash
kiod-title = Phone held by KDE
host-title = New SSH server
cert-title = New FTPS server
cert-changed-title = FTPS certificate changed
sftp-rsa-title = Better change this RSA key
edit-overwrite-title = Overwrite the original
dup-ask-title = Find duplicates
vault-plain-title = Servers saved in plain text
vault-rewritten-title = Servers file written again
# $error: why, then kept-original-phone or kept-original-server, but when a file or a folder was not found there.
kept-failed-phone = **{ $name }** was not saved on the phone.

    { $error }

    The edited image is kept on this computer, in this folder, until it is saved on the phone:

    { $folder }
kept-failed-server = **{ $name }** was not saved on the server.

    { $error }

    The edited image is kept on this computer, in this folder, until it is saved on the server:

    { $folder }
kept-original-phone = The original on the phone is unchanged.
kept-original-server = The original on the server is unchanged.
kept-retry = Try again
kept-open-folder = Open the folder
kept-saved = Saved as **{ $path }**.
# The changed versions an earlier start left on this computer (src/kept/start_ui.rs).
kept-start-phone = **{ $name }** is not yet saved on the phone.

    The edited version is on this computer, the original on the phone is unchanged.

    With **Later** it stays here: EyeCanSee asks again at the next start.
kept-start-server = **{ $name }** is not yet saved on the server.

    The edited version is on this computer, the original on the server is unchanged.

    With **Later** it stays here: EyeCanSee asks again at the next start.
# Where the file is, under its name.
kept-start-place-phone = Phone, { $folder }
kept-start-save-phone = Save to the phone
kept-start-save-server = Save to the server
kept-start-later = Later
kept-start-delete = The edited version of **{ $name }** is deleted **for good**.

    The original is not touched.
kept-start-delete-many = The edited versions of **{ $n } files** are deleted **for good**.

    The originals are not touched.
kept-start-changed-title = Original changed
kept-start-changed = **The original of { $name } has changed** since your edit.

    { "**" }Replace** puts your version in its place: the changes made to the original are lost.

    { "**" }Save next to it** creates **{ $copy }** and leaves the original as it is.
kept-start-unknown = **EyeCanSee cannot tell whether the original of { $name } has changed** since your edit.

    { "**" }Replace** puts your version in its place: the changes made to the original are lost.

    { "**" }Save next to it** creates **{ $copy }** and leaves the original as it is.
# After one of the two above: where the original replaced goes.
kept-start-goes-folder = The original goes to **this folder's Trash** (the hidden folder .EyeCanSee-trash), where **Open the trash** restores it.
kept-start-goes-permanent = The original is deleted **for good**.
kept-start-beside = Save next to it
kept-start-gone = **{ $name }** is not in the folder.

    { "**" }Save** creates it with your version.
kept-start-many = **{ $n } files** are not yet saved on the phone or the server.

    The edited versions are on this computer, the originals are unchanged.
kept-start-later-text = With **Later** they stay here: EyeCanSee asks again at the next start.
kept-start-folder = Save to a folder…
kept-start-done-title = Saved
kept-start-done-phone = **{ $name }** was saved on the phone.
kept-start-done-server = **{ $name }** was saved on the server.
kept-start-done-many = **{ $n } files saved** where they belong.
# $list: a line for each file, with its name and the error.
kept-start-failed = { $k ->
    [one] **1 of { $n } files not saved.**

    { $list }

    It stays on this computer: EyeCanSee asks again at the next start.
   *[other] **{ $k } of { $n } files not saved.**

    { $list }

    They stay on this computer: EyeCanSee asks again at the next start.
}
kept-start-folder-done = **{ $n } files** saved in **{ $folder }**.
status-modified = Changed, not saved
status-saving = Saving…
status-preparing = Preparing to save…
edit-working-resize = Resizing the image…
edit-working-copy = Copying the chosen area…
edit-working-paste = Preparing the pasted image…
zoom-field-hint = Zoom: click to type a percentage, then Enter (Esc cancels)
zoom-slider-hint = Zoom: drag to make the image larger or smaller
batch-turn-confirm = { $what ->
    [videos] { $n ->
        [one] **1 video** will be rotated and saved over its original.
       *[other] Up to **{ $n } videos** will be rotated and saved over their originals.
    }
    [mixed] Up to **{ $n } images and videos** will be changed and saved over their originals.
   *[other] { $n ->
        [one] **1 image** will be changed and saved over its original.
       *[other] Up to **{ $n } images** will be changed and saved over their originals.
    }
}
batch-originals-trash = The originals go **to the trash**.
batch-originals-folder = The originals go to **this folder's Trash** (the hidden folder .EyeCanSee-trash), where **Open the trash** restores them.
batch-originals-permanent = The originals are deleted **for good**.
batch-lossy = JPEG files whose sides are multiples of 16 pixels are rotated without losing quality.
    The other JPEG files, WebP, AVIF and GIF are compressed again and may lose a little quality.
batch-skipped = { $n ->
    [one] **1 image** is skipped: Save does not write over files in this format (HEIC, RAW…).
   *[other] **{ $n } images** are skipped: Save does not write over files in this format (HEIC, RAW…).
}
batch-none = None of these **{ $n } images** can be saved over its original: Save does not write over files in this format (HEIC, RAW…).

    Open them one at a time and use **Save as…**.
# A turn or a flip from the grid of images and videos all still being saved: { $n } of them, { $name } the name of the one.
batch-busy = { $n ->
    [one] A save of **{ $name }** is still in progress.

        Try again as soon as that save ends.
   *[other] A save of these **{ $n } files** is still in progress.

        Try again as soon as that save ends.
}
batch-save-as-hint = **Save as…** saves it already rotated to a new file, in the format you choose.
    The original stays as it is.
status-saving-n = { $n ->
    [one] Saving 1 file…
   *[other] Saving { $n } files…
}
save-lossy = This image is **compressed again** and may lose a little quality.
    A JPEG is rotated without loss only when its sides are multiples of 16 pixels; lossy WebP, AVIF and GIF are always compressed again.
save-animated = The changes cannot be saved over **{ $detail }**.
    It is animated: saving over it would keep only the first frame.
# Under the question of Save, and of Overwrite in the editor, on a TIFF of several pages.
save-one-page = Only page **{ $page }** of { $total } changes: the other pages stay as they are.
# In the error bar, once, as a folder is opened again: the rest of a change cut short was taken away.
save-cut-short = { $n ->
    [one] The last change to { $name } did not finish.
        The file is as it was before.
   *[other] The last change to { $n } files did not finish.
        The files are as they were before.
}
# Not saved: the file of several pages (a TIFF, a PDF) was written meanwhile by another program.
save-file-changed = **{ $detail }** has changed in the meantime, and its pages may no longer be the same: nothing was saved.
# The same for a file without pages: any photo, a TIFF or a PDF of one page.
save-changed-meanwhile = **{ $detail }** has changed in the meantime: nothing was saved.
save-extra = The changes cannot be saved over **{ $detail }**.
    It also carries the video of a motion photo or a depth map, which would be lost.
save-temp-copy = You **cannot save over the original** here: this is a temporary copy that Windows made when it opened the file from a phone or another device.
    Saving over it would change only the copy, which Windows can delete.
    Use **Save as…** to keep the changes.
save-gvfs = You **cannot save over the original** here.
    This folder is on a phone, a camera or a network share connected by the system, where replacing a file can lose the original.
save-no-rename = You **cannot save over the original** here.
    On this server a file cannot be replaced.
save-video-no-rotation = { $detail }: only MP4, MOV, MKV and WebM videos can be rotated this way. To rotate it, use Convert…
batch-turn-videos = **Videos** lose no quality: only the note that tells players how to show them changes, in seconds.
off-video-flip = A video can only be rotated here: to flip it, use Convert…
batch-animated = **Animated** images, **motion photos** and photos with a **depth map** (the portrait photos of some phones) are skipped: saving over them would lose those parts.
    Ultra HDR photos are rotated with their HDR map, and with their video when they are motion photos too.
# Turning or flipping from the grid, with TIFFs among the images.
batch-pages = In a TIFF with several pages, **all the pages** change.
batch-skipped-heading = { $n ->
    [one] 1 image skipped
   *[other] { $n } images skipped
}
batch-skipped-why = { $n ->
    [one] It is animated, is a motion photo or carries a depth map: Save does not write it again.
   *[other] They are animated, are motion photos or carry a depth map: Save does not write them again.
}
batch-skipped-format = Save does not write over files in this format (HEIC, RAW…).
# The pictures turned from the grid, or the audio saved to a file, stopped because the phone was unplugged or does not answer.
batch-done-stopped = Save stopped
# $op is the id of the menu item of the change (tf-…).
batch-done-title = { $what ->
    [videos] { $n ->
        [one] Video rotated
       *[other] Videos rotated
    }
    [mixed] Images and videos rotated
   *[other] { $op ->
        [tf-flip-h] { $n ->
            [0] No file saved
            [one] Image flipped
           *[other] Images flipped
        }
        [tf-flip-v] { $n ->
            [0] No file saved
            [one] Image flipped
           *[other] Images flipped
        }
       *[other] { $n ->
            [0] No file saved
            [one] Image rotated
           *[other] Images rotated
        }
    }
}
batch-done = { $what ->
    [videos] { $n ->
        [one] 1 video was { $op ->
            [tf-rotate-cw] rotated 90° clockwise
            [tf-rotate-ccw] rotated 90° anticlockwise
           *[other] rotated 180°
        } and saved over its original.
       *[other] { $n } videos were { $op ->
            [tf-rotate-cw] rotated 90° clockwise
            [tf-rotate-ccw] rotated 90° anticlockwise
           *[other] rotated 180°
        } and saved over their originals.
    }
    [mixed] { $n } files (images and videos) were { $op ->
        [tf-rotate-cw] rotated 90° clockwise
        [tf-rotate-ccw] rotated 90° anticlockwise
       *[other] rotated 180°
    } and saved over their originals.
   *[other] { $n ->
        [0] No file was saved.
        [one] 1 image was { $op ->
            [tf-flip-h] flipped horizontally
            [tf-flip-v] flipped vertically
            [tf-rotate-cw] rotated 90° clockwise
            [tf-rotate-ccw] rotated 90° anticlockwise
           *[other] rotated 180°
        } and saved over its original.
       *[other] { $n } images were { $op ->
            [tf-flip-h] flipped horizontally
            [tf-flip-v] flipped vertically
            [tf-rotate-cw] rotated 90° clockwise
            [tf-rotate-ccw] rotated 90° anticlockwise
           *[other] rotated 180°
        } and saved over their originals.
    }
}
save-psd-flatten = **This PSD will be flattened**: layers, text, effects and masks are lost, only the image as it looks remains.
    To keep them use **Save as…**, which leaves the PSD as it is.
batch-psd-flatten = PSD files with several layers, text or effects are **flattened**: only the image as it looks remains.
save-format = The changes cannot be saved over **{ $name }**.
    Save does not write over files in this format (HEIC, RAW…).
save-as-hint = **Save as…** saves it to a new file, in the format you choose.
    The original stays as it is.
notice-close = Close
notice-copy = Copy the message

## File > Open address
addr-title = Open address
addr-or = or fill in the fields:
addr-protocol = Protocol
addr-host = Server
addr-port = Port
addr-user = User
addr-user-hint = anonymous
addr-password = Password
addr-folder = Folder
addr-bad-port = The port must be a number from 1 to 65535.
addr-open = Open
addr-save-open = Save and open
addr-save-open-hint = Also saves the server with its password in File > Server manager. If it is already there with the same user, its password is updated.
addr-save-open-local = This address is not a server: it cannot be saved.
addr-name = Name
addr-key = Key file
addr-key-hint = ~/.ssh/id_ed25519
addr-passphrase = Key passphrase
srv-disconnect = Close connection
srv-edit = Edit…
# Under the field of the windows that ask a password (a PDF, the saved servers): how long it lasts.
password-note = EyeCanSee remembers it only until you close it.
vault-unlock-title = Saved servers
vault-unlock-text = They are encrypted with the master password. Type it to use them.
vault-unlock = Unlock
vault-unlock-row = Unlock the saved servers…
vault-wrong = Wrong password.
vault-unreadable = The file of the servers cannot be read: { $detail }
vault-no-random = the system gave no random numbers
vault-encrypt-failed = encryption failed
vault-damaged-header = it is damaged
vault-not-vault = it is not an encrypted file of EyeCanSee
vault-on = 🔒 Master password on: the list of servers is encrypted.
vault-on-hint = Every change is written at once, encrypted. EyeCanSee asks for the password once per window, at the first server you open, and remembers it while the window stays open.
vault-off = No master password: passwords and passphrases are saved in plain text.
vault-off-hint =
    Anyone who can read your files can read these passwords too.
    Set a master password to encrypt the list of servers.
vault-set = Set a master password…
vault-change = Change the master password…
vault-remove = Remove the master password…
vault-remove-warning = Without the master password the file of the servers goes back to plain text: anyone who can read your files can read the passwords and passphrases too.
vault-remove-yes = Remove it and save in plain text
vault-new = New master password
vault-again = Type it again
vault-strength-0 = Very weak
vault-strength-1 = Weak
vault-strength-2 = Fair
vault-strength-3 = Strong
vault-strength-4 = Very strong
vault-too-weak = Not strong enough: use a longer password, for example several unrelated words.
vault-different = The two passwords are different.
vault-forget = If you forget it, the saved servers cannot be recovered: keep it in a password manager.
vault-save = Save the master password
vault-rewritten-text = The encrypted file of the saved servers was no longer there. EyeCanSee has written it again, encrypted with the same master password, with the servers this window remembered.
vault-plain-warning =
    The passwords and passphrases of your servers are written **in plain text**, readable by anyone, in the servers file.

    { "**" }Anyone who can read your files can read these passwords too.**

    To protect them, set a **master password** at the top of File > Server manager….

    This warning is shown only once.
srv-title = Server manager
srv-new = New server
srv-connect = Save and connect
srv-save = Save
srv-master-first = Save or cancel the new master password first.
srv-delete = Delete
srv-close = Close
srv-empty = No saved servers: fill in the fields and press Save.
srv-file = Saved in { $path }, passwords in plain text.
srv-file-vault = Saved encrypted in { $path }.
srv-delete-ask = Delete "{ $name }" from the saved servers?
srv-save-failed = The servers cannot be saved.
    { $detail }
srv-locked = The saved servers are locked: unlock them with the master password.
srv-read-back = The servers file was not written correctly: try again.
srv-unreadable = The servers file cannot be read: nothing was written over it.
# Server manager and panel, when servers.json is there and cannot be read.
srv-unreadable-list = The servers file cannot be read: it stays as it is. Fix it or move it, then open this window again.
srv-unreadable-row = The servers file cannot be read…
kiod-ask = KDE is holding the phone through its kiod service, the one Dolphin uses for phones.

    To open the phone, EyeCanSee has to close that service.
    KDE restarts it by itself, but it **forgets the passwords of network folders** (Samba, SFTP…) opened in Dolphin, and will ask for them again next time.

    This **does not depend on EyeCanSee**: KDE keeps phones and those passwords in the same service, and lets nobody release only the phone.

    Press **Release the phone** to go on.
kiod-ok = Release the phone
kiod-ask-flatpak =
    The phone is held by a KDE service, and the Flatpak version of EyeCanSee cannot take it over by itself.

    Close Dolphin and press **Release the phone**: EyeCanSee closes that service, and KDE starts it again when needed.

    - Network folder passwords that were not saved are forgotten.
    - Copies running in Dolphin stop, but they can be resumed with Retry.
kiod-free = Release the phone

# Find duplicates
menu-duplicates = Find duplicates…
dup-ask = Look for identical files in **{ $folder }**?

    Identical means the same content, even under another name.
dup-sub = Also in subfolders
dup-phone = On a phone this takes time: every file that could be a copy is read in full.
dup-search = Search
dup-searching = Looking for identical files…
dup-progress = Examined { $n } files out of { $m }, { $size } read
dup-title = Duplicates in { $folder }
dup-order = Order
dup-by-date = Date, oldest first
dup-by-name = Shortest name
dup-by-path = Path
dup-keep-first = Keep the first
dup-keep-last = Keep the last
dup-keep-all = Keep all
dup-group = { $n } identical copies, { $size } each
dup-stays = Stays
dup-mark = Delete this copy
dup-last-one = At least one copy stays
dup-view = Open in the viewer
dup-summary = Groups: { $groups }. Copies to delete: { $n }, freeing { $size }.
dup-checking = Checking that the files have not changed…
dup-closed-checking = The page was closed during the check: nothing was deleted.
dup-delete = Delete the marked copies…
dup-none = No duplicates in this folder.
# On an FTP server that does not tell a link to a folder from a folder.
dup-left-out = { $n ->
    [one] 1 subfolder was not searched: EyeCanSee could not tell whether it is a folder or a link to a folder.
   *[other] { $n } subfolders were not searched: EyeCanSee could not tell whether they are folders or links to folders.
} Through a link the same file would show twice.
# On an FTP server that shows a link to a file as the file.
dup-untold = { $n ->
    [one] 1 file is not listed as a copy: EyeCanSee could not tell whether it is a copy or a link to another file.
   *[other] { $n } files are not listed as copies: EyeCanSee could not tell whether they are copies or links to another file.
} Deleting the file a link leads to would lose the only one.
dup-changed = { $n ->
    [one] 1 group left as it is
   *[other] { $n } groups left as they are
}: a file was changed or removed after the search. Search for duplicates again.
menu-batch = Convert…
menu-batch-about = All the files selected in the grid at once, as they are on disk: the same format and settings for all, each with its own name. Also for resizing, and also for videos and drawings.
menu-save-copy-about = One image, the one open or selected, as you see it: with unsaved rotations and the editor's work; for a video, the frame shown. You choose the name, the format and the folder, with a preview.
menu-print-about = The image open in the viewer, or the images selected in the grid, as you see them: with the rotation shown. Each image or page goes on a sheet of its own. First you choose how they go on the sheet and which ones to print, then the printer, the paper and the copies in the system's print window.
menu-print-about-pdf = The image or PDF document open in the viewer, or the images and PDF documents selected in the grid, as you see them: with the rotation shown. Each image or page goes on a sheet of its own. First you choose how they go on the sheet and which ones to print, then the printer, the paper and the copies in the system's print window.
menu-resize = Resize
menu-resize-custom = Custom…
batch-title-resize = Resize
batch-title-resize-stopped = Resize stopped
batch-working-resize = Resizing
batch-start-resize = Resize
batch-title-copy-meta = Copy with the metadata
batch-start-copy = Copy
batch-working-copy = Copying
# In the name of the file of each page of a TIFF: "scan (page 3).jpg".
batch-page = page
batch-tag-rotated = rotated
batch-tag-flipped = flipped
preset-small = Small
preset-medium = Medium
preset-large = Large
preset-half = Half
preset-desc-percent = { $a }%
preset-desc-fit = inside { $a } × { $b } px
preset-desc-long = long side { $a } px
preset-desc-short = short side { $a } px
preset-desc-width = width { $a } px
preset-desc-height = height { $a } px
preset-desc-crop = exactly { $a } × { $b } px, cropped
preset-desc-stretch = exactly { $a } × { $b } px, stretched
menu-export-drawings = Export drawing…
menu-partial = * Only on some of the selected files
menu-partial-hint = The entries marked with * work only on the files of the kinds they are for (for example Convert… on photos and videos); the other selected files are left out.
menu-copy-meta = Copy with the metadata…
menu-strip-audio = Copy without audio…
menu-extract-audio = Save the audio to a file…
batch-title = Convert
# Convert stopped because the phone was unplugged or does not answer, as transfer-copy-stopped.
batch-title-stopped = Conversion stopped
batch-title-strip = Copy without audio
batch-title-extract = Save the audio to a file
batch-strip-hint = Makes a new video, the same as the original but without audio, in the same format. The original is not touched. Video, subtitles, chapters and metadata are copied as they are, with no loss of quality.
batch-extract-hint = Saves the audio of the video in a separate file. The video is not touched. Every audio track is copied as it is into a file of its own, with no loss of quality and with its metadata; the kind of file depends on the audio (AAC becomes .m4a, Opus .opus, MP3 .mp3, FLAC .flac). For another format, use Convert…
batch-audio-not-ready = FFmpeg is not ready yet.
batch-images = { $n ->
    [one] **1 file** in **{ $folder }**.
   *[other] **{ $n } files** in **{ $folder }**.
}
batch-same-format = Same as the original
batch-same-format-hint = Each image keeps its own format (a JPEG stays a JPEG, at the quality it had). Formats EyeCanSee cannot write (HEIC, RAW…) are left out.
batch-ultra-hdr-lost = If some photos are Ultra HDR, they lose their HDR in this format: only JPEG keeps it.
# As PDF, with more than one image (#22): all of them in one file, and the field of its name.
batch-one-pdf = All in a single PDF
batch-one-pdf-name = Name of the PDF
batch-size = Size
batch-size-same = Unchanged
batch-size-percent = Percent of the original
batch-size-fit = Inside
batch-pixels = pixels (proportions kept)
batch-px = pixels
batch-size-long = Long side
batch-size-short = Short side
batch-size-width = Width
batch-size-height = Height
batch-size-crop = Exactly, cropped in the middle
batch-size-stretch = Exactly, stretched
batch-size-images-only = Images only: it cannot be chosen while videos are among the selected files.
batch-enlarge = Enlarge smaller files too
batch-filter = Filter
batch-filter-lanczos = Lanczos (sharpest)
batch-filter-catmull = Catmull-Rom (sharp)
batch-filter-gaussian = Gaussian (soft)
batch-filter-bilinear = Bilinear (fast)
batch-filter-nearest = Nearest pixel (pixel art)
batch-where = Where
batch-same-folder = Next to the originals
batch-subfolder = In the subfolder
batch-subfolder-name = converted
batch-keep = The originals are not touched. A name already taken gets " (2)".
batch-nothing = Choose another format, another size or a rotation: as they are, the images would only lose quality.
batch-bad-folder = Write the name of the subfolder (without / or \).
batch-start = Convert
batch-working = Converting
batch-counts = { $n } of { $total } files
batch-stopping = Stopping…
batch-left-out-kind = { $n ->
    [one] 1 selected file is left out: this entry does not work on its kind.
   *[other] { $n } selected files are left out: this entry does not work on their kind.
}
summary-saved = { $n ->
    [one] 1 file saved in **{ $folder }**.
   *[other] { $n } files saved in **{ $folder }**.
}
# All the images in a single PDF (#22).
summary-pdf = { $n ->
    [one] 1 image in the PDF **{ $name }**, saved in **{ $folder }**.
   *[other] { $n } images in the PDF **{ $name }**, saved in **{ $folder }**.
}
# The same with more pages than images: a TIFF of several pages puts them all in.
summary-pdf-pages = { $n ->
    [one] 1 image in the PDF **{ $name }** ({ $pages } pages), saved in **{ $folder }**.
   *[other] { $n } images in the PDF **{ $name }** ({ $pages } pages), saved in **{ $folder }**.
}
summary-pages = { $n ->
    [one] 1 page saved in a file of its own.
   *[other] { $n } pages saved, each in a file of its own.
}
summary-pages-left-out = { $n ->
    [one] 1 page left out.
   *[other] { $n } pages left out.
}
summary-not-done = { $n ->
    [one] 1 file not done: the work was stopped.
   *[other] { $n } files not done: the work was stopped.
}
summary-nothing = No file was saved.
summary-took = It took { $time }.
summary-took-moment = It took less than a second.
summary-sizes = File size: { $before } before, { $after } after ({ $percent }%).
summary-kind = { $n ->
    [one] 1 file of a kind this entry does not work on
   *[other] { $n } files of a kind this entry does not work on
}
summary-format = { $n ->
    [one] 1 file in a format EyeCanSee cannot write; choose another format
   *[other] { $n } files in a format EyeCanSee cannot write; choose another format
}
summary-format-preset = { $n ->
    [one] 1 file in a format EyeCanSee cannot write; Resize > Custom… can save it in another one
   *[other] { $n } files in a format EyeCanSee cannot write; Resize > Custom… can save them in another one
}
summary-same-size = { $n ->
    [one] 1 file already of this size, or smaller and not enlarged
   *[other] { $n } files already of this size, or smaller and not enlarged
}
summary-inside = { $n ->
    [one] 1 animated file, which would keep only its first image in the new file
   *[other] { $n } animated files, which would keep only their first image in the new files
}
summary-no-ffmpeg = { $n ->
    [one] 1 video or audio file, and FFmpeg is missing
   *[other] { $n } videos or audio files, and FFmpeg is missing
}
summary-not-autocad = { $n ->
    [one] 1 drawing that is not an AutoCAD drawing (DWG or DXF)
   *[other] { $n } drawings that are not AutoCAD drawings (DWG or DXF)
}
summary-would-lose = { $n ->
    [one] 1 drawing that would lose a part in the other format
   *[other] { $n } drawings that would lose a part in the other format
}
summary-too-large = { $n ->
    [one] 1 image too large for the memory of this computer, left out
   *[other] { $n } images too large for the memory of this computer, left out
}
summary-meta-left-out = { $n ->
    [one] 1 file saved without part of its metadata, because it is too large for a JPEG file.
   *[other] { $n } files saved without part of their metadata, because it is too large for a JPEG file.
}
summary-meta-group = { $n ->
    [one] 1 file saved without the metadata named in brackets, too large for a JPEG file
   *[other] { $n } files saved without the metadata named in brackets, too large for a JPEG file
}
summary-unread-group = { $n ->
    [one] 1 file saved without some of its metadata, which cannot be read
   *[other] { $n } files saved without some of their metadata, which cannot be read
}
summary-cut-group = { $n ->
    [one] 1 file saved with part of the image: the end of the original is missing
   *[other] { $n } files saved with part of the image: the end of the original is missing
}
summary-frames-left-out = { $n ->
    [one] 1 drawing saved with some images shown only as a frame: too many to draw.
   *[other] { $n } drawings saved with some images shown only as a frame: too many to draw.
}
summary-frames-group = { $n ->
    [one] 1 drawing saved with some images shown only as a frame
   *[other] { $n } drawings saved with some images shown only as a frame
}
summary-pages-group = { $n ->
    [one] 1 page left out, the others of its file saved
   *[other] { $n } pages left out, the others of their files saved
}
summary-errors = { $n ->
    [one] 1 error
   *[other] { $n } errors
}
summary-no-preview = { $n ->
    [one] 1 copy saved without the preview made by the camera (its thumbnail will be a frame of the video)
   *[other] { $n } copies saved without the preview made by the camera (their thumbnails will be frames of the videos)
}
summary-no-audio-tracks = { $n ->
    [one] 1 video saved without the audio tracks that FFmpeg cannot read
   *[other] { $n } videos saved without the audio tracks that FFmpeg cannot read
}
summary-no-subtitles = { $n ->
    [one] 1 video saved without the subtitles that the chosen format cannot hold (MKV can hold them)
   *[other] { $n } videos saved without the subtitles that the chosen format cannot hold (MKV can hold them)
}
summary-no-subtitles-not-mkv = { $n ->
    [one] 1 video saved without the subtitles that the chosen format cannot hold
   *[other] { $n } videos saved without the subtitles that the chosen format cannot hold
}
summary-no-data-tracks = { $n ->
    [one] 1 video saved without the camera's data tracks, which the chosen format cannot hold (MP4 and MOV can hold them)
   *[other] { $n } videos saved without the camera's data tracks, which the chosen format cannot hold (MP4 and MOV can hold them)
}
summary-data-tracks-not-written = { $n ->
    [one] 1 video saved without the camera's data tracks, which could not be written
   *[other] { $n } videos saved without the camera's data tracks, which could not be written
}
summary-open-folder = Open the folder
summary-open-covered = First close the page open over the thumbnails.
drawing-title = Export drawing
drawing-start = Export
drawing-side = Long side
drawing-pixels = pixels
drawing-side-hint = The drawing is drawn again at this size, so it stays sharp even when large.
drawing-svg-hint = A drawing that stays sharp at any zoom, which browsers and graphics programs open. Layers and blocks are not kept.
drawing-cad-hint = The whole drawing in the other AutoCAD format, in the version it was saved with: layers, blocks, layouts and styles. Each file is read back and compared with the original: if anything would be lost, it is not saved and the summary says so.
batch-skip-format = { $detail }: EyeCanSee cannot write its format; choose another format.
batch-skip-same-size = { $detail }: already of this size, or smaller and not enlarged; no copy made.
batch-skip-too-large = { $detail }: it would need more than half of the memory of this computer; left out.
# $size: "65535 × 65535", the one asked for.
batch-skip-copy-too-large = { $name }: the copy would be { $size } pixels, more than the maximum of about 537 million; left out.
batch-skip-inside = { $detail }: animated; the new file would have only the first image.
# Pages of a TIFF; $detail: the page, "scan (page 3).tif".
batch-page-not-made = { $detail } cannot be converted: the new TIFF was not made, because this page would be missing from it.
# $detail: the file.
batch-pages-cut = { $detail }: the file is incomplete or damaged and not all its pages can be read. The new TIFF was not made.
batch-pages-cut-some = { $detail }: the file is incomplete or damaged. Only the pages that can be read were saved.
batch-pages-not-joined = { $detail }: its pages cannot be put together in a new TIFF.
# The same two for a PDF (#22). $detail: the page, or the file.
batch-page-not-in-pdf = { $detail } cannot be read, so its file is in no PDF: a page would be missing.
batch-pages-cut-pdf = { $detail }: the file is incomplete or damaged and not all its pages can be read. None of them is in a PDF.
# The single PDF of all the images was not made (#22). $detail: its name; in the last, why.
batch-pdf-too-large = The PDF **{ $detail }** was not made: it would be larger than 1 GB. Choose fewer images, a smaller size or a lower quality.
batch-pdf-nothing = The PDF **{ $detail }** was not made: none of the images could be put in it.
batch-pdf-not-made = The PDF was not made. { $detail }
batch-failed = { $detail }
batch-failed-other = unexpected error
batch-failed-unreadable = the file is damaged or cannot be read
# A conversion's FFmpeg that ended with an error and wrote nothing about it (a crash, or stopped
# from outside); $code is its exit code, "none" when it has none.
ffmpeg-stopped-silent = { $code ->
    [none] FFmpeg stopped without saying why.
   *[other] FFmpeg stopped without saying why (exit code { $code }).
}
batch-turn = Rotate and flip
batch-turn-none = No rotation
batch-turn-cw = 90° clockwise
batch-turn-180 = 180°
batch-turn-ccw = 90° anticlockwise
batch-turn-order = First the flips, then the rotation.
batch-format-options = { $format } options
batch-other = In another folder, also on another device
batch-browse = Browse…
batch-other-hint = A folder of this computer, or an address as in the address bar (mtp://…, sftp://…). It must exist.
pick-title = Choose the folder
pick-use = Use this folder
pick-home = Home folder
pick-up = Parent folder
pick-empty = No subfolders
batch-no-dest = Choose the other folder.
batch-not-folder = { $detail } is a file, not a folder.
menu-slideshow = Slideshow
opt-tab-slideshow = Slideshow
opt-tab-video = Video
opt-tab-editor = Editor
opt-tab-resize = Resize
opt-resize-intro = The sizes of Resize, in the right-click menu of the thumbnails and in Tools. Each one makes copies next to the originals, in their format and with their metadata, the size in the name ("photo (1920 px).jpg").
opt-resize-name = Name
opt-resize-remove = Remove
opt-resize-add = Add
opt-resize-reset = Restore the original ones
opt-edit-after = After saving:
opt-edit-after-stay = Stay in the editor
opt-edit-after-back = Go back to where you were (thumbnails or viewer)
opt-edit-after-grid = Go back to the thumbnails
opt-edit-after-hint = Applies after every save from the editor (Save copy, Update copy, Overwrite the original…). The editor can stay open, to go on editing. Or it closes once the file is written: you go back to where you opened it, or always to the thumbnails, with the saved image selected or shown.
opt-edit-main = Main save button (also Ctrl + S):
opt-edit-main-overwrite = Overwrite the original
opt-edit-main-hint = The command not chosen stays in the menu of the arrow next to the button. Where the original cannot be overwritten (a new image, HEIC, RAW…) the main button is Save copy.
opt-engine = Video engine (libmpv) and FFmpeg to use
opt-engine-hint = Videos are played by the video engine (libmpv) and converted by FFmpeg. They can be the ones already on the computer, or the ones EyeCanSee downloads once. Automatic chooses by itself: it uses the computer's when they are recent enough (libmpv 1.109, FFmpeg 4.3) and can play phone videos (H.264 and HEVC), otherwise the downloaded ones. For FFmpeg it also picks the downloaded one when that lets the graphics card do more of the work.
opt-engine-system-recent = Automatic: the best for this computer
opt-engine-system = Always the system's, whatever its version
opt-engine-downloaded = Always the downloaded one
opt-engine-restart = A change applies the next time EyeCanSee starts.
opt-engine-mpv = Video engine now: { $what }
opt-engine-ffmpeg = FFmpeg now: { $what }
engine-system = the system's, { $version }
engine-downloaded = the downloaded one, { $version }
engine-missing = none found; EyeCanSee offers to download it when a video needs it
engine-too-old = the system's is too old ({ $found }, at least { $required } is needed); EyeCanSee offers to download one when a video needs it
engine-lacks = the system's ({ $found }) cannot read { $missing }, which phones record in; the download is offered when a video needs it
engine-system-only = none found, and in the Options you chose the system's only
opt-show-secs = Each image stays for
opt-show-fade = Transition between images
opt-show-loop = Start again after the last image
fade-none = None (straight cut)
fade-cross = Crossfade
fade-black = Fade through black
fade-slide = Slide
fade-zoom = Zoom and fade
show-hint = Esc, double click: end | Space: pause | ← →, Page Up, Page Down: previous and next image
show-paused = Paused (Space to resume)
show-skipped = File skipped: { $name } (it cannot be opened)
show-none-readable = Slideshow stopped: none of its files can be opened.
menu-new-folder = New folder…
menu-new-folder-in = New folder inside…
key-new-folder = Ctrl + Shift + N
key-batch = Ctrl + B
key-duplicates = Ctrl + D
key-bookmarks = Ctrl + Shift + D
menu-bookmarks = Bookmarks
bm-title = Bookmarks
bm-empty = No bookmarks yet.
bm-empty-configure = No bookmarks yet: open a folder and click the star next to the address bar.
bm-add-folder = + Add current folder
bm-add-image = + Add this image
bm-already = Already among the bookmarks.
bm-one-only = Bookmarks are added one folder at a time.
bm-star-folder = Add this folder to the bookmarks
bm-star-image = Add this image to the bookmarks
bm-configure = Configure…
bm-added = "{ $name }" added to the bookmarks.
bm-removed = "{ $name }" removed from the bookmarks.
bm-name-hint = Name
bm-edit = Change name and address
bm-address = Address
bm-done = Done
bm-up = Move up
bm-down = Move down
bm-remove = Remove from the bookmarks
bm-file = Saved in { $path }.
bm-missing-place = **{ $name }** cannot be opened: **{ $address }** does not exist any more, or it is on a disk that is not connected.

    The bookmark stays: connect the disk and try again, or remove the bookmark in **Bookmarks > Configure…**.
bm-missing-phone = **{ $name }** cannot be opened: its phone is not connected (**{ $address }**).

    The bookmark stays: connect the phone, choose "File transfer" on it and try again, or remove the bookmark in **Bookmarks > Configure…**.
tb-more = More operations
tb-off-nothing = Select a file or a folder first.
tb-off-viewer = Not in the viewer: go back to the grid.
tb-off-paste = Nothing to paste: Copy or Cut first.
tb-off-paste-here = Nothing can be pasted here (a trash, a phone's list of storage areas, or a copy already under way).
tb-off-folder = No folder can be made here (a trash, a phone's list of storage areas).
tb-off-no-picture = Select one or more images first.
tb-off-save = Nothing to save: rotate the image in the viewer first.
tb-off-one-picture = Select one image first.
tb-off-busy = Another job is already under way: wait for it to end.
tb-off-batch = Select images, videos or audio files first.
tb-off-no-folder = Open a folder first.
off-no-picture = No image among the selected files.
off-no-video = No video among the selected files.
off-no-model = No 3D model among the selected files.
off-no-drawing = No CAD drawing among the selected files.
off-no-played = No image or video among the selected files.
off-no-converted = No image, video or audio file among the selected files.
off-copy-meta-no-video = This is for videos: photos already have their metadata inside the file.
off-no-kind = None of the selected files is of a kind this entry works on.
off-edit-picture = Edit image and Rotate and crop work on images only.
off-edit-video = Videos are rotated with Rotate 90° and Rotate 180°, not in the editor: Edit image and Rotate and crop work on images only.
off-video-no-rotation = Only MP4, MOV, MKV and WebM videos can be rotated this way: rotate the others with Convert…
off-video-convert = AVI, MPEG and the other videos that keep no rotation are flipped and rotated with Convert…
off-no-turned = Select one or more images or videos first.
off-turn-kind = Only images and videos can be rotated.
off-flip-kind = Only images can be flipped.
skip-not-picture = { $detail }: not an image.
skip-not-video = { $detail }: not a video.
skip-not-drawing = { $detail }: not a CAD drawing.
skip-not-played = { $detail }: neither an image nor a video.
skip-not-converted = { $detail }: not an image, a video or an audio file.
skip-folder = { $detail }: a folder.
tb-off-trash = Not in the trash.
off-empty = This folder is empty.
off-top = This is already the top folder.
off-not-viewer = Only in the viewer.
off-copy-image-audio = An audio file has no image to copy.
off-copy-image-busy = Wait: the previous image is still being prepared.
off-copy-frame-wait = The frame can be copied once the video has opened in the viewer.
off-copy-image-pdf = Not for PDFs: select the text and copy it with Ctrl + C.
off-save-as-pdf = Save as… does not work on PDFs.
off-no-show = No image or video in this folder.
off-no-file = Select one or more files first.
off-save-model = A 3D model cannot be saved over its file. Use Save as… for an image of it, or Export as a 3D model… for a copy in another 3D format.
off-save-drawing = A CAD drawing cannot be saved over its file. Use Save as… for an image of the layout shown, or Export drawing… for a copy as an image, SVG, DWG or DXF.
off-save-played = Nothing to save: rotate the video first; audio files are not changed in the viewer.
off-save-as-played = Save as… is for images and for the frames of videos: audio files are converted with Convert… in the grid.
off-save-frame-wait = The frame can be saved once the video has opened in the viewer.
off-undo-remote = Cannot undo: the last copy or move involved a phone or a server.
off-undo-busy = Wait for the copy, move or undo in progress to finish.
off-clip-empty = Nothing to take out: Copy or Cut first.
off-clip-none-chosen = None of the selected files has been copied or cut.
off-trash-clip = Items in the trash cannot be cut or copied: restore them first.
off-trash-rename = Items in the trash cannot be renamed: restore them first.
off-trash-change = A file in the trash cannot be changed or saved: restore it first.
off-restore = Select an item of the trash first.
new-folder-title = New folder
new-folder-ok = Create
new-folder-name = New folder

batch-video = Videos
batch-video-container = File format
batch-video-codec = Codec
batch-video-copy = Same as the original (no re-encoding)
batch-video-encoder = Encoder
batch-video-hw-note = In green: the graphics card does the work, much faster and lighter on the computer.
batch-video-unavailable = { $codec } (no encoder on this computer)
batch-video-none = This codec cannot be used on this computer.
batch-video-quality = Quality:
batch-video-high = High
batch-video-medium = Medium
batch-video-small = Small file
batch-video-audio = Keep the audio
batch-video-meta = Keep the metadata (date, place, camera)
batch-video-checking = Checking which encoders work on this computer…
batch-video-need-ffmpeg = Converting videos needs FFmpeg, downloaded once: { $size }.
batch-video-download = Download FFmpeg ({ $size })
batch-video-update = Update FFmpeg ({ $size })
batch-video-better-ffmpeg = Here the system's FFmpeg leaves part of the graphics card's work to the processor. The one EyeCanSee downloads ({ $size }) keeps it on the card.
batch-video-old-ffmpeg = The FFmpeg on this computer is too old: { $found }, while EyeCanSee needs at least { $required }. EyeCanSee can download its own, once ({ $size }).
batch-video-lacks-ffmpeg = The FFmpeg on this computer ({ $found }) cannot read { $missing }, which phones record in. EyeCanSee can download its own, which reads them, once ({ $size }).
ffmpeg-ask-title = FFmpeg needed
turn-video-need-ffmpeg = Saving a rotated video needs FFmpeg, which EyeCanSee does not have here yet.
    It is downloaded once ({ $size }); then saving continues.
turn-video-old-ffmpeg = The FFmpeg on this computer is **too old** to save the rotation of an **MKV** or **WebM** video.
    EyeCanSee can **download its own**, once ({ $size }); then saving continues.
heic-need-ffmpeg = Saving a photo as HEIC needs FFmpeg, which EyeCanSee does not have here yet.
    It is downloaded once ({ $size }); then press **Save** or **Convert** again.
batch-video-system-only = FFmpeg is not on this computer, and in the Options you chose to use the system's only.
    Install it, or change the choice under Tools > Options… > Video.
batch-video-not-ready = Choose how to convert the videos.
batch-skip-video = { $detail }: a video, and FFmpeg is missing.
batch-skip-audio = { $detail }: an audio file, and FFmpeg is missing.
batch-sound = Audio files
batch-sound-format = Format
batch-sound-keeps-cover = The tags (title, artist, album…) and the cover are kept.
batch-sound-keeps-tags = The tags (title, artist, album…) are kept; this format has no room for the cover.
batch-sound-not-ready = Choose how to convert the audio files.
drawing-skip-not-autocad = { $detail }: not an AutoCAD drawing (DWG or DXF), so it cannot be saved as one.
drawing-skip-would-lose = { $detail }: in the other format part of the drawing would be lost, so it was not saved.
# What a drawing would lose in the other format, in brackets after its name (`cad_convert::said`).
drawing-lost-totals = { $before } → { $after } elements, { $layouts_before } → { $layouts_after } layouts
drawing-lost-layout = layout { $name }: { $before } → { $after } elements
drawing-lost-layers = { $n ->
    [one] layer { $names }
   *[other] layers { $names }
}
batch-no-audio = { $detail }: the video has no audio.

video-codec-h264 = Plays everywhere: phones, TVs, browsers, old computers. Larger files than HEVC and AV1.
video-codec-hevc = About half the size of H.264 at the same quality; plays on recent phones, TVs and computers.
video-codec-av1 = The smallest files, free of royalties; plays on recent browsers, phones and TVs, not on older devices.
video-codec-vp9 = Free of royalties, for the web (YouTube uses it); smaller than H.264, a little larger than AV1.
video-codec-vp8 = Older web format: only for compatibility with old browsers.
video-codec-mpeg4 = Old format (DivX, Xvid era): for old players only. Large files.
video-codec-prores = For editing programs (Final Cut, DaVinci Resolve): best quality, very large files.
video-codec-copy = Video and audio copied as they are, in seconds and without losing quality; the metadata is written (a dashcam's position too). Rotating and resizing are not possible here.
video-codec-gif = Animated image: no audio, 256 colours, very large files. Only for short clips.
video-enc-nvenc = NVIDIA graphics card: very fast and light on the computer; files a little larger than with the processor at the same quality.
video-enc-qsv = Intel graphics (Quick Sync): fast and light on the computer; files a little larger than with the processor.
video-enc-amf = AMD graphics card: fast and light on the computer; files a little larger than with the processor.
video-enc-mf = Windows' own encoder, on the graphics card when it can: fast; fewer options.
video-enc-vaapi = Graphics card through VA-API (Intel, AMD on Linux): fast and light on the computer; files a little larger.
video-enc-x264 = Processor (x264): the best H.264 for quality and size; slower than the graphics card and keeps the whole processor busy.
video-enc-x265 = Processor (x265): very good quality and small files; slow, keeps the whole processor busy.
video-enc-svtav1 = Processor (SVT-AV1): small files at good speed; the best AV1 for most uses.
video-enc-aom = Processor (libaom, the reference AV1): the smallest files, but very slow.
video-enc-rav1e = Processor (rav1e): AV1, slower than SVT-AV1.
video-enc-vpx = Processor (libvpx): good quality, slow.
video-enc-openh264 = Processor (OpenH264, Cisco): simple H.264, larger files than x264. Often the only H.264 on some Linux systems.
video-enc-plain = Processor (FFmpeg's own encoder).
frames-frame = Frame { $n } / { $total }
frames-page = Page { $n } / { $total }
frames-page-prev = Previous page (Page Up)
frames-page-next = Next page (Page Down)
status-page-mm = { $w } × { $h } mm
frames-too-large = Too large to play here: only the first frame is shown
frames-pages-cut = The file is damaged: some pages may be missing
# In place of a page of a TIFF that cannot be read, {$n} its number.
frames-page-broken =
    Page { $n } cannot be read: it is damaged or written in a way EyeCanSee does not know.
    The other pages can be opened with the arrows below.
motion-play = Play motion (Space)

## Tips at startup (issue #113)
opt-tips = Show a tip at startup
opt-tips-hint = Once a day, when EyeCanSee starts, a window shows one thing it can do, with Back and Next to see the others.
tip-off = Don't show at startup
tip-off-hint = The tips will not appear again. To have them back: Tools > Options… > General > Show a tip at startup.
tip-back = Back
tip-next = Next
tip-count = Tip { $n } of { $of }
tip-guide = Read more in the guide
tip-welcome-title = Welcome to EyeCanSee
tip-welcome-text =
    EyeCanSee shows the photos, videos, 3D models, CAD drawings and PDF documents of a folder as thumbnails, and opens them one at a time. It works the same way on this computer, on disks and USB sticks, on Android phones and on servers.

    On the left, the side panel with your disks, phones and servers; in the middle, the folder as thumbnails; under it, the information about the selected file. **Next** shows the other tips.
tip-help-title = F1 opens the guide where you are
tip-help-text =
    Press **F1** at any time. The guide opens on the page about what you are doing: the editor, a video, a phone, a window. Press **F1** again to close it.

    The field at the top left of the guide searches every page.
tip-right-click-title = Right-click anything
tip-right-click-text =
    A right click on a thumbnail, a folder, an empty space of the grid or the image in the viewer opens a menu with what you can do with it.

    When an entry is greyed out, point at it: it says why it cannot be used. The toolbar buttons do the same.
tip-phone-title = Photos on an Android phone
tip-phone-text =
    1. Connect the phone with its USB cable and unlock it.
    2. In the phone's USB notification choose **File transfer**.
    3. The phone appears at the top left, under Devices: click it.

    You can view, copy, convert and delete its photos and videos without another program.
tip-servers-title = A NAS or a server
tip-servers-text = EyeCanSee opens folders on FTP, FTPS and SFTP servers like the folders of the computer. Type the address in the address bar, for example `sftp://anna@nas.lan/Photos`, or save the server once in **File > Server manager…**: it then opens with one click from the panel on the left.
tip-viewer-title = Looking at photos
tip-viewer-text =
    Double-click a thumbnail, or press **Enter**: the image fills the window.
    - **→** and **←** go to the next and the previous one.
    - The mouse wheel zooms in and out.
    - **Enter** goes back to the grid; so does a double click, unless the Options set it to go to full screen.
    - **F11** shows only the image, at full screen.
tip-video-title = Videos and audio
tip-video-text =
    Videos and audio files play in the viewer.
    - **Space** plays and pauses.
    - **Ctrl + ←** and **Ctrl + →** go 5 seconds back and forward.
    - **↑** and **↓** change the volume, **M** turns the audio off and on.
tip-editor-title = Draw on a photo
tip-editor-text =
    { "**" }Image > Edit image…** (**Ctrl + E**) opens the editor: arrows, text, shapes, highlighter, stamps, filters, crop and rotate. Every addition stays movable until you save.

    { "**" }Save copy** writes a new file beside the original, which stays as it was.
tip-cover-title = Hide a number plate or an address
tip-cover-text =
    In the editor, choose **Cover** (key **B**) and drag over what must be hidden. In the saved file nothing of what was under the box is left.

    Blur and Pixelate are not enough for private text or numbers: they can still be read or reconstructed.
tip-resize-title = Smaller copies in one click
tip-resize-text =
    Select the photos, right-click them and choose **Resize**: Small, Medium, Large or Half. The copies go beside the originals, with their metadata, the size in their names.

    { "**" }Convert…** (**Ctrl + B**) changes the format of many images at once.
tip-convert-video-title = Convert videos
tip-convert-video-text = Videos go through the same **Convert…** window as photos: to change the format, make them smaller, rotate them, or turn a short clip into a GIF. The right-click menu also has **Copy without audio** and **Save the audio to a file**. The work is done by FFmpeg: if the computer does not have it, the window offers to download it.
tip-bookmarks-title = Bookmarks
tip-bookmarks-text = The **star** next to the address bar adds the open folder to the bookmarks: a folder of the computer, of a phone or of a server. To go back there: the **Bookmarks** menu beside it, the **Bookmarks** block at the top of the panel on the left, or **Ctrl + Shift + D**.
tip-metadata-title = Where and when a photo was taken
tip-metadata-text =
    Under the grid, the metadata panel shows the camera, the date the photo was taken, the exposure and the place. **Open on the map** shows the place on OpenStreetMap.

    Each box closes with its ✕ and comes back from **View > Metadata boxes**.
tip-models-title = 3D models and CAD drawings
tip-models-text =
    3D models (STL, OBJ, glTF, FBX, IFC, STEP and more) and CAD drawings (DWG, DXF) appear in the grid with an image of them, and open in the viewer.

    Drag or use the arrows to rotate a model, the mouse wheel to zoom; a drawing moves with a drag, and **Ctrl + L** turns its layers on and off. **M** takes measurements, on models and on drawings.
tip-duplicates-title = Find duplicates
tip-duplicates-text = **Tools > Find duplicates…** (**Ctrl + D**) finds the identical files of a folder, even under another name or in a subfolder, on the computer, a disk, a phone or a server. You choose the copies to delete; one always stays.
tip-trash-title = Deleted by mistake?
tip-trash-text = Files deleted from this computer go to the system trash. Phones and servers have no trash EyeCanSee can use, so EyeCanSee keeps one of its own in each folder. A strip at the top of the folder says so; **Open the trash** lets you restore the files.
tip-details-title = More under the thumbnails
tip-details-text = Under each thumbnail EyeCanSee writes the name, the size in pixels, the file size, the date and, for videos, the duration. Choose what to see in **Tools > Options… > Thumbnails > Under the thumbnails**.
tip-slideshow-title = Slideshow
tip-slideshow-text =
    { "**" }View > Slideshow** shows the photos and videos of the folder one after the other in full screen; with several files selected, only those.

    { "**" }Space** pauses, the arrows go to the next or the previous one, **Esc** ends the slideshow. The time and the transition between images are in **Tools > Options… > Slideshow**.
tip-addons-title = Add-ons
tip-addons-text =
    { "**" }Tools > Options… > Add-ons** lists the parts of EyeCanSee that are downloaded only if you want them: the video engine, FFmpeg to convert videos and save photos as HEIC, the CAD engine, the PDF engine, the OCR engine to recognize text and, on Windows, the additional formats.

    Each one says what it is for, its size and whether it is already on this computer; **Download** or **Update** gets it.
pano-flat = Flat photo
pano-flat-hint = Shows the panorama flat, like any other photo (P).
pano-sphere = 360° view
pano-sphere-hint = Shows the panorama from the inside: drag to look around (P).
tip-pano-title = 360° panoramas
tip-pano-text =
    A 360° panorama, from a drone or a 360° camera, opens in the viewer seen from the inside: drag to look around, zoom with the wheel or **+** and **−**.

    { "**" }P**, or **Flat photo** at the bottom left, shows it flat; **P** again brings back the 360° view.
tip-filter-title = Find a file by its name
tip-filter-text = Type in the grid to go to the first name that starts like that, **↓** and **↑** for the next ones. **Ctrl + I** shows only the files whose name contains what you type, or matches a pattern such as `*.jpg`; **Esc** shows everything again.
tip-drag-title = Drag files onto a folder
tip-drag-text = Drag the selected files onto a folder in the grid or in the side panel, also on a disk, a phone or a server: on the same device they are moved, on another one they are copied. To copy in any case, hold **Ctrl** as you drop the files; to move, **Shift**.
tip-player-title = Speed and chapters
tip-player-text =
    The bar under a video does more than play and pause.
    - The gear sets the speed, from 0.5× to 2×; **Shift + ,** and **Shift + .** too.
    - On a video with chapters, **Ctrl + Page Up** and **Ctrl + Page Down** go to the previous and the next one.
    - **J** and **L** go 10 seconds back and 30 forward; a click on the time shows the time left.

# #322: the letter of each entry of the bar of the menus and of its submenus, underlined while Alt
# is held (Alt + the letter of a menu opens it, the letter of an entry in an open menu chooses it).
# One letter of the entry's text; two entries of the same menu never share one (a test checks it),
# and the entries that change their text (Save as / Save frame as) keep the same letter.
letter-menu-file = F
letter-menu-edit = E
letter-menu-image = I
letter-menu-view = V
letter-menu-bookmarks = B
letter-menu-tools = T
letter-menu-help = H
letter-menu-new-window = W
letter-menu-open-location = E
letter-menu-servers = M
letter-menu-new-folder = F
letter-menu-new-image = I
letter-menu-open-clipboard = C
letter-menu-save = S
letter-menu-save-copy = A
letter-menu-save-frame = A
letter-menu-export-3d = L
letter-menu-export-drawings = X
letter-menu-compare = N
letter-menu-pages-extract = T
letter-menu-pages-remove = V
letter-menu-print = P
letter-menu-restore = O
letter-menu-restore-all = O
letter-menu-rename = R
letter-menu-delete = D
letter-menu-delete-permanent = G
letter-menu-quit = Q
letter-menu-undo = U
letter-menu-undo-move = U
letter-menu-undo-copy = U
letter-menu-undo-save = U
letter-menu-cut = T
letter-menu-copy = C
letter-menu-copy-image = C
letter-menu-copy-frame = C
letter-menu-copy-file = F
letter-menu-paste = P
letter-menu-take-out-chosen = S
letter-menu-take-out-all = E
letter-menu-select-all = A
letter-tf-flip-h = H
letter-tf-flip-v = V
letter-tf-rotate-cw = C
letter-tf-rotate-ccw = A
letter-tf-rotate-180 = R
letter-menu-edit-image = E
letter-menu-edit-pages = E
letter-menu-rotate-crop = P
letter-menu-open-selected = O
letter-menu-back-to-grid = G
letter-menu-full-screen = F
letter-menu-leave-full-screen = F
letter-menu-slideshow = S
letter-menu-next = N
letter-menu-prev = P
letter-menu-first = I
letter-menu-last = L
letter-menu-first-file = I
letter-menu-last-file = L
letter-menu-parent = D
letter-menu-refresh = R
letter-menu-redo-thumbs = T
letter-menu-redo-all-thumbs = A
letter-sort-by = B
letter-show-menu = H
letter-menu-filter = E
letter-menu-layers = Y
letter-menu-layers-pdf = Y
letter-menu-measure = M
letter-menu-meta = X
letter-sort-name = N
letter-sort-date = D
letter-sort-size = S
letter-sort-type = T
letter-sort-desc = O
letter-show-all = M
letter-show-images = I
letter-show-videos = V
letter-show-audio = A
letter-meta-file = F
letter-meta-camera = C
letter-meta-shot = S
letter-meta-image = I
letter-meta-gps = L
letter-meta-info = D
letter-meta-drawing = R
letter-bm-add-image = A
letter-bm-add-folder = A
letter-bm-configure = C
letter-menu-batch = C
letter-menu-resize = R
letter-menu-copy-meta = M
letter-menu-strip-audio = W
letter-menu-extract-audio = S
letter-menu-duplicates = D
letter-menu-desktop-icon = I
letter-menu-options = O
letter-menu-manual = G
letter-menu-check-updates = U
letter-menu-about = A
tip-subtitles-title = Subtitles and languages
tip-subtitles-text =
    A video with subtitles shows them in the language you chose last time, otherwise in the track the file marks as forced or as default, otherwise in the language of EyeCanSee.
    - The subtitles' button picks another track or turns them off; **V** turns them off and on.
    - A `.srt`, `.ass` or `.vtt` file beside the video, with the same name, is a track too.
    - With the audio in two languages, the button beside it picks one.
tip-new-window-title = More than one window
tip-new-window-text =
    Choose **File > New window** for another EyeCanSee window on the folder you are looking at, with its own grid, viewer and editor.
    - Copy an area of an image in one window and paste it into the editor of the other.
    - An image opened from another program appears in the window you used last that is not editing one, or in a new window.
tip-copy-image-title = Copying the image to another program
tip-copy-image-text =
    In the viewer, **Ctrl + C** puts the image on the clipboard, at its full size and turned as you see it: paste it with **Ctrl + V** into an image editor, a document or a chat.
    - On a video it copies the frame shown; on a 3D model or a drawing, the image **Save as…** would make.
    - To copy the file itself, to paste it into a folder: **Edit > Copy file**.
tip-pdf-title = PDF documents
tip-pdf-text =
    PDF documents appear in the grid with their first page and open in the viewer with their pages one under the other.

    The **wheel** scrolls the pages, **Page Down** and **Page Up** go to the start of the next and the previous page; **Ctrl** and the wheel zoom. They are shown by the PDF engine, downloaded once from **Tools > Options… > Add-ons**.
tip-print-title = Printing images and PDFs
tip-print-text =
    Select images and PDF documents in the grid, or open one in the viewer, and press **Ctrl + P** (or **File > Print…**).
    - A window shows each sheet as it will be printed: choose there the scaling, the position, the margin and which sheets to print.
    - You choose the printer, the paper and the copies next, in the system's print window.
tip-rows-title = Your files in rows
tip-rows-text = **View > Details** (**Ctrl + 2**) shows one row per file with name, type, size, resolution and date. Click a column to sort, click again to reverse.
tip-encrypt-title = Encrypt with a password
tip-encrypt-text = Right-click files or folders, then **Encrypt with a password…**: they become a file that opens only with the password.
# Why a PDF's page is not shown, as the PDF engine says (pdf_engine.rs, #396).
pdf-engine-failed = The PDF engine stopped working.
pdf-engine-unsafe = EyeCanSee cannot open PDFs safely on this computer, so it does not open them. The system lacks a protection that the PDF engine needs.
pdf-error-read = The PDF cannot be read.
pdf-error-open = The PDF cannot be opened: it may be damaged, or not a PDF.
pdf-error-password = The PDF is protected by a password.
# The window that asks the password of a PDF that asks one to be opened (PDFPW, #425).
pdf-password-title = Protected PDF
pdf-password-text = It is protected by a password. Type it to open it.
pdf-password-open = Open
pdf-password-wrong = Wrong password.
pdf-error-page = This page is not in the PDF.
pdf-error-timeout = The PDF took too long to answer.
pdf-error-size = The PDF is larger than 1 GB: the PDF engine does not open files this large.
# Why the text of a picture is not read (ocr_engine.rs, #507).
ocr-engine-missing = The OCR engine is missing.
ocr-engine-failed = The OCR engine stopped working.
ocr-language-failed = The file of a language chosen for the OCR is missing or damaged.
ocr-too-large = The image is too large for the OCR.
ocr-timeout = Reading the text of this page took too long.
ocr-no-memory = There is not enough free memory for this: close some programs and try again.
ocr-no-text = No text was found.
ocr-all-have-text = All the pages already have their text.
ocr-pdf-engine-old = OCR needs the new PDF engine: update it from Options > Add-ons.
# In the name of the new PDF: "scan (with text).pdf".
ocr-name-word = with text
# The OCR in the menus, its window and the box in the corner (ocr_app.rs, #507).
menu-ocr = Recognize text…
menu-copy-text = Copy the text
menu-copy-text-other = Copy the text in other languages…
menu-copy-text-area = Copy the text of an area
letter-menu-ocr = T
letter-menu-copy-text = H
letter-menu-copy-text-other = L
letter-menu-copy-text-area = R
ocr-title = Recognize text
ocr-win-title = Recognize text: { $name }
ocr-copy-title = Copy the text: { $name }
ocr-engines = Engines
ocr-languages = Languages of the document
ocr-main-language = Main language:
ocr-add = Add languages…
ocr-to-download = to download, { $size }
ocr-coming = downloading…
ocr-quality = Quality
ocr-pages = Pages
ocr-turn = Turn the rotated pages upright
ocr-skip = Skip the pages that already have text
ocr-page-previous = Previous page
ocr-page-next = Next page
ocr-save = Save
ocr-save-beside = In a new file, next to it
ocr-save-picture = In a new PDF, next to it
ocr-save-replace = In place of the original (goes to the trash)
ocr-save-replace-gone = In place of the original (deleted for good)
# A line more in the question before the original is deleted for good.
ocr-gone-instead = The PDF with the recognized text takes its place.
ocr-start = Recognize
# The button that downloads all that is missing: "Download (12 MB)".
ocr-download = Download ({ $size })
ocr-off-language = Tick at least one language.
ocr-off-one = Select a single file.
ocr-off-kind = Only on a PDF or an image.
ocr-at-page = Page { $n } of { $total }
ocr-at-reading = Reading the text…
ocr-at-making = Making the PDF…
ocr-made = Text recognized: saved in { $name }
ocr-copied = Text copied ({ $languages })
ocr-failed =
    The text of { $name } was not recognized.
    { $detail }
# At the end, with the list of the pages not read under it, and why.
ocr-unread = { $n ->
    [one] **{ $name }** is saved. One page was not read and stayed as it was:
   *[other] **{ $name }** is saved. { $n } pages were not read and stayed as they were:
}
ocr-not-read = **{ $n } pages were not read** and nothing was saved:
ocr-unread-page = Page { $n }: { $detail }
# Under the picture, while the area is drawn.
ocr-area-hint = Drag a box around the text · Esc to cancel
quit-ocr-ask = **A text recognition is still in progress.**

    If you close now, the recognition **is cancelled**. No file is touched.
quit-ocr-no = Keep recognizing
pdf-find-hint = Search the document
pdf-find-count = { $n } of { $total }
pdf-find-searching = Searching… page { $page } of { $pages }
pdf-find-none = No results
pdf-find-stopped = Search stopped: the PDF engine did not answer
pdf-find-too-many = Search stopped: **too many results**
pdf-find-prev = Previous result (Shift + Enter)
pdf-find-next = Next result (Enter)
pdf-find-close = Close the search (Esc)
pdf-find-list-title = Results
pdf-find-list-page = p. { $page }
pdf-layers-old = The PDF engine you have cannot show the layers of this document: it needs to be updated or downloaded again.
pdf-layers-fixed = EyeCanSee cannot change the layers of this document: it is shown with the layers that are on to begin with.
pdf-layers-locked = The author of this document does not allow changing this layer
pdf-page-field-hint = Click to type the page number
pdf-scroll-down = Vertical scroll bar
pdf-scroll-across = Horizontal scroll bar
pdf-strip-show = Show the page thumbnails (F9)
pdf-strip-hide = Hide the page thumbnails (F9)
menu-pdf-strip = Page thumbnails
pdf-no-text = This document has no text to select or search: it may be a scan.
pdf-text-old-engine = The PDF engine you have cannot read the text: update it from Tools > Options… > Add-ons.
pdf-copy-denied = The author of this document does not allow copying its text. To change this: Tools > Options… > PDF.
pdf-copied = Text copied
pdf-copied-to = Text copied up to page { $page }: all of it is too long to copy at once.
pdf-copy-failed = Text not copied: the PDF engine did not answer.
pdf-ctx-copy-text = Copy the text
pdf-ctx-select-all = Select all the text
pdf-select-all-busy = { $pages ->
    [one] Gathering the text of 1 page…
   *[other] Gathering the text of { $pages } pages…
}

# Printing (#385, feature `print`): the messages.
print-off = Only for images: the one open in the viewer, or those selected in the grid
print-off-pdf = Only for images and PDF documents: the one open in the viewer, or those selected in the grid
print-off-editor = Close the editor to print: the image with its changes can be printed after saving it
print-no-portal = This desktop does not offer printing: EyeCanSee prints through the system's print window, which is missing here.
print-no-printer = No printer is installed in Windows.
print-none-in-range = No sheets in that range.
print-under-way = A print is already in progress.
print-nothing = No image to print: select one or more images in the grid.
print-nothing-pdf = No image or PDF document to print: select one or more in the grid.
print-skipped = { $n ->
    [one] 1 file left out: only images are printed.
   *[other] { $n } files left out: only images are printed.
}
print-skipped-pdf = { $n ->
    [one] 1 file left out: only images and PDF documents are printed.
   *[other] { $n } files left out: only images and PDF documents are printed.
}
print-skipped-no-engine = { $n ->
    [one] 1 PDF document left out: the PDF engine is missing.
   *[other] { $n } PDF documents left out: the PDF engine is missing.
}
print-off-denied = The author of this document does not allow printing it. To change this: Tools > Options… > PDF.
print-skipped-denied = { $n ->
    [one] 1 PDF document left out: its author does not allow printing it. To change this: Tools > Options… > PDF.
   *[other] { $n } PDF documents left out: their authors do not allow printing them. To change this: Tools > Options… > PDF.
}
print-skipped-locked = { $n ->
    [one] 1 PDF is protected by a password and was not printed. Open it in the viewer and print it from there.
   *[other] { $n } PDFs are protected by a password and were not printed. Open them in the viewer and print them from there.
}
print-off-empty = This PDF document has no pages: there is nothing to print.
print-skipped-empty = { $n ->
    [one] One PDF document has no pages and was left out.
   *[other] { $n } PDF documents have no pages and were left out.
}
status-print-counting = Preparing to print…
status-preparing-print = { $n ->
    [one] Preparing the page…
   *[other] Preparing { $n } pages…
}
status-printed = { $n ->
    [one] Page handed to the system for printing.
   *[other] { $n } pages handed to the system for printing.
}
print-failed = Cannot print: { $detail }
print-failed-other = Cannot print: the print stopped because of an error.
# Why a print stopped, instead of the sentences of the grid, which name F5 or a button of its own.
print-phone-busy = Another program is using the phone. Open the phone in EyeCanSee, then print again.
print-phone-not-opened = The phone could not be opened. Open it in EyeCanSee, then print again.
print-unreadable = { $n ->
    [one] 1 image or page could not be read and was not printed.
   *[other] { $n } images or pages could not be read and were not printed.
}
print-unreadable-pdf = { $n ->
    [one] 1 image or page could not be read and was not printed.
   *[other] { $n } images or pages could not be read and were not printed.
}

# EyeCanSee's print window (#385, PS4), before the system's.
print-win-title = Print
# Sheet { $n } of { $total }, under its preview; the names of the arrows beside it.
print-win-sheet = Sheet { $n } of { $total }
print-win-previous = Previous sheet
print-win-next = Next sheet
# { $size }: "19 × 12.7 cm"; { $percent }: against the true size.
print-win-size = Printed size: { $size } ({ $percent }%)
print-win-images = Image scaling
print-win-pdfs = PDF scaling
print-win-fill = Fill, cutting the edges
print-win-position = Position
print-win-top-left = Top left
print-win-top = Top
print-win-top-right = Top right
print-win-left = Left
print-win-centre = Centre
print-win-right = Right
print-win-bottom-left = Bottom left
print-win-bottom = Bottom
print-win-bottom-right = Bottom right
print-win-margin-hint = Space left empty on each side, besides the edge the printer cannot reach.
print-win-which = Sheets to print
print-win-all = All ({ $total })
print-win-current = Only the page open in the viewer ({ $n })
print-win-ranges = These:
print-win-ranges-hint = Write the sheets like this: 1-3, 5 (from 1 to { $total }).
print-win-count = { $n ->
    [one] 1 sheet prints.
   *[other] { $n } sheets print.
}
print-win-long = { $n } sheets: getting them ready can be slow and use a lot of memory.
# { $paper }: "A4", or a size, "10 × 15 cm".
print-win-paper =
    The preview is on { $paper } paper.
    You choose the printer and the paper next, in the system's window: on other paper the size can change.

# Encrypting and decrypting with a password (#19).
menu-encrypt = Encrypt with a password…
menu-decrypt = Decrypt…
crypt-off-place = This works only on the disks of this computer: copy the files here first.
crypt-off-choice = Select one encrypted file (.age) first.
crypt-off-sealed = This file is already encrypted.
crypt-off-sealed-some = One of the chosen files is already encrypted.
crypt-title = Encrypt with a password
crypt-one = **"{ $name }"** becomes an encrypted file.
crypt-items = { $n ->
    [one] **1 item** becomes a single encrypted file: names, number and folders cannot be seen from outside.
   *[other] **{ $n } items** become a single encrypted file: names, number and folders cannot be seen from outside.
}
crypt-sidecar-stays = { $n ->
    [one] **{ $names }** stays as it is, not encrypted: it also belongs to a photo you did not choose.
   *[other] **{ $names }** stay as they are, not encrypted: they also belong to photos you did not choose.
}
crypt-name = Name of the encrypted file
crypt-name-seen = Anyone can see this name: change it if it says too much.
crypt-password = Password
crypt-show = Show the password
crypt-weak = This password can be guessed: several unrelated words are better.
crypt-lost = **If you lose the password, these files are lost.** Nobody can get them back, not even EyeCanSee.
crypt-destroy = Destroy the originals
crypt-keep = Keep the originals
crypt-skip-check = Skip the check (files may be damaged)
crypt-skip-check-off = The encrypted file is always checked before the originals are destroyed.
crypt-go = Encrypt
crypt-go-destroy = Encrypt and destroy the originals
crypt-will-platters = They are overwritten and deleted, without going to the trash. Ordinary recovery programs should not find them.
crypt-will-flash = They are overwritten and deleted, without going to the trash. Ordinary recovery programs should not find them, but the disk may keep copies inside that only a laboratory can read.
crypt-will-snapshots = They are deleted, without going to the trash, but it **cannot be guaranteed** that they are gone for good: this disk may keep old copies.
crypt-will-unknown = They are overwritten and deleted, without going to the trash, but it **cannot be guaranteed** that they are gone for good: EyeCanSee does not know this kind of disk.
crypt-no-undo = This cannot be undone.
decrypt-title = Decrypt
decrypt-text = Type the password of **"{ $name }"**.
decrypt-note = The files come back into this folder. The encrypted file stays where it is.
decrypt-go = Decrypt
crypt-at-encrypting = Encrypting **{ $name }**
crypt-at-checking = Checking the encrypted file: **{ $name }**
crypt-at-destroying = Destroying the originals: **{ $name }**
crypt-at-decrypting = Decrypting **{ $name }**
crypt-cancel-destroying = It stops after the current file: those already destroyed do not come back.
crypt-err-title = Files not encrypted
decrypt-err-title = File not decrypted
crypt-untouched = The originals are untouched.
crypt-err-password = Wrong password, or the beginning of the file is damaged.
crypt-err-damaged = The file is damaged or incomplete, about { $where } from its start: nothing was decrypted.
crypt-err-not-age = This is not a file encrypted with age.
crypt-err-newer = This file was encrypted with a newer version of the age format: a newer EyeCanSee is needed.
crypt-err-key = This file opens with a key, not with a password: EyeCanSee cannot decrypt it.
crypt-err-work = Trying the password on this file would take too much memory: it is damaged, or made on purpose to block the computer.
crypt-err-name = It holds a name that leads out of the folder, **"{ $name }"**: nothing was written.
crypt-err-space = There is not enough space: { $needed } needed, { $free } free.
crypt-err-fat = This disk (FAT32) can only hold files smaller than 4 GB. Copy the files to another disk first, or encrypt fewer files at a time.
crypt-err-disk = **"{ $name }"** is another disk or a network folder: the originals there cannot be destroyed together with the others. Keep the originals, or open that disk and encrypt its files from there.
crypt-err-changed = **"{ $name }"** changed while it was being encrypted: close the program that uses it and try again.
crypt-err-check = Read again from the disk, the encrypted file does not match **"{ $name }"**: it was deleted. The disk may have a problem.
crypt-err-nothing = There is nothing to encrypt here: only links, or files that cannot be read.
crypt-err-sealed = **"{ $name }"** is already encrypted.
crypt-err-read = **"{ $name }"** cannot be read: { $reason }
crypt-err-write = The new file cannot be written: { $reason }
crypt-done-title = Files encrypted
crypt-part-title = Partly encrypted
crypt-done = { $n ->
    [one] 1 file encrypted into **"{ $name }"**.
   *[other] { $n } files encrypted into **"{ $name }"**.
}
crypt-taken = **"{ $name }"** was already there and was left as it was: the encrypted file is **"{ $new }"**.
crypt-checked = The encrypted file was read again and compared with the originals: it matches.
crypt-not-checked = The encrypted file **was not checked**.
decrypt-done-title = Files decrypted
decrypt-done = Decrypted into **"{ $name }"**.
decrypt-taken = **"{ $name }"** was already there and was left as it was: the decrypted files are in **"{ $new }"**.
crypt-skipped = { $n ->
    [one] 1 item not encrypted, still readable by anyone:
   *[other] { $n } items not encrypted, still readable by anyone:
}
crypt-skip-link = it is a link
crypt-skip-not-file = it is not a normal file
crypt-skip-name = its name cannot go in an archive
crypt-skip-unreadable = it cannot be read: { $reason }
crypt-gone-platters = { $n ->
    [one] 1 original overwritten and deleted. Ordinary recovery programs should not find it.
   *[other] { $n } originals overwritten and deleted. Ordinary recovery programs should not find them.
}
crypt-gone-flash = { $n ->
    [one] 1 original overwritten and deleted. Ordinary recovery programs should not find it, but the disk may keep copies inside that only a laboratory can read.
   *[other] { $n } originals overwritten and deleted. Ordinary recovery programs should not find them, but the disk may keep copies inside that only a laboratory can read.
}
crypt-gone-windows = An earlier copy may still be in backups, snapshots and Windows restore points: EyeCanSee cannot remove it.
crypt-gone-snapshots = { $n ->
    [one] 1 original deleted, but it **cannot be guaranteed** that it is gone for good: this disk may keep old copies.
   *[other] { $n } originals deleted, but it **cannot be guaranteed** that they are gone for good: this disk may keep old copies.
}
crypt-gone-unknown = { $n ->
    [one] 1 original overwritten and deleted, but it **cannot be guaranteed** that it is gone for good: EyeCanSee does not know this kind of disk.
   *[other] { $n } originals overwritten and deleted, but it **cannot be guaranteed** that they are gone for good: EyeCanSee does not know this kind of disk.
}
crypt-gone-elsewhere = { $n ->
    [one] 1 original deleted, but it **cannot be guaranteed** that it is gone for good: the disk kept it compressed, encrypted by Windows or with empty parts, where overwriting does not help.
   *[other] { $n } originals deleted, but it **cannot be guaranteed** that they are gone for good: the disk kept them compressed, encrypted by Windows or with empty parts, where overwriting does not help.
}
crypt-gone-other-name = { $n ->
    [one] 1 original removed only from here: the same file has another name in another folder, where **anyone can still read it**.
   *[other] { $n } originals removed only from here: the same file has another name in another folder, where **anyone can still read it**.
}
crypt-left = { $n ->
    [one] 1 original not destroyed:
   *[other] { $n } originals not destroyed:
}
crypt-left-changed = it changed after the encryption: it is as you left it, and the encrypted file holds the version before
crypt-left-no-copy = the encrypted file is gone, or it changed: the original is untouched
crypt-left-stopped = you cancelled: it is untouched
crypt-left-not-empty = it still holds something
crypt-left-refused = it is untouched, the system did not let it be destroyed: { $reason }
crypt-left-ruined = it was already overwritten, but not deleted ({ $reason }): **use only the one in the encrypted file**, this one can be deleted.
# The same, of one under its hidden name: it may be partly overwritten.
crypt-hidden-changed = it changed in the meantime
crypt-hidden-no-copy = the encrypted file is gone, or it changed
crypt-hidden-refused = the system did not let it be destroyed: { $reason }
# At a start, the originals of a destruction cut short that are still there (src/crypt_left.rs);
# their paths come under it.
crypt-start-title = { $n ->
    [one] Original not destroyed
   *[other] Originals not destroyed
}
crypt-start-left = { $n ->
    [one] The destruction of the originals was interrupted, and EyeCanSee could not finish it for this file.

    It is still on the disk, not encrypted, under a hidden name:
   *[other] The destruction of the originals was interrupted, and EyeCanSee could not finish it for these files.

    They are still on the disk, not encrypted, under a hidden name:
}
# In that window, before the last line: when the encrypted file is there, and whole.
crypt-start-half = { $n ->
    [one] It may already be partly overwritten: trust only the encrypted file.
   *[other] They may already be partly overwritten: trust only the encrypted file.
}
# The same, when the encrypted file is not there or not whole.
crypt-start-half-alone = { $n ->
    [one] It may already be partly overwritten.
   *[other] They may already be partly overwritten.
}
# When the encrypted file is not there or not whole: before the reason, and alone in the question
# before deleting for good.
# The same window, for those whose turn had not come: under their own names.
crypt-start-unreached = { $n ->
    [one] The destruction of the originals was interrupted before it reached this file.

    It is still on the disk, not encrypted, under its own name:
   *[other] The destruction of the originals was interrupted before it reached these files.

    They are still on the disk, not encrypted, under their own names:
}
# The button that leaves them there for good: nothing is asked again.
crypt-start-keep = { $n ->
    [one] Keep it
   *[other] Keep them
}
crypt-start-only = { $n ->
    [one] It may be the only copy left
   *[other] They may be the only copies left
}
crypt-start-alone = { $n ->
    [one] { "**" }{ crypt-start-only }**: EyeCanSee can no longer find its encrypted file, or that file is not whole. Before deleting it, check that you have the encrypted file and that it opens.
   *[other] { "**" }{ crypt-start-only }**: EyeCanSee can no longer find their encrypted file, or that file is not whole. Before deleting them, check that you have the encrypted file and that it opens.
}
crypt-traces = Thumbnails and data of these files may still be in the cache: empty it in Options.
quit-encrypt-ask = **An encryption is still in progress.**

    If you close now, the encryption **is cancelled**:
    - the originals **stay as they are**
    - no encrypted file **is left half written**
quit-encrypt-no = Keep encrypting
quit-destroy-ask = **The originals are still being destroyed.**

    If you close now, EyeCanSee **finishes the current file** and then closes:
    - those already destroyed **do not come back**: they are in the encrypted file
    - the others **stay as they are**
quit-destroy-no = Keep destroying
# The window's ✕ again, while EyeCanSee waits for the file being destroyed ("quit-save-stuck-yes", "-no").
quit-destroy-stuck-ask = **{ $name }**: the original may stay on the disk half overwritten. The encrypted file has already been checked.
quit-decrypt-ask = **A decryption is still in progress.**

    If you close now, the decryption **is cancelled**:
    - no decrypted file **is left half written**
    - the encrypted file **stays where it is**
quit-decrypt-no = Keep decrypting
crypt-tip = Encrypted file: double-click to decrypt it
status-encrypted = Encrypted files: { $n }
letter-menu-encrypt = E
letter-menu-decrypt = P
# The languages of the text recognition (OCR, `ocr_langs::names`): the names of CLDR and ISO 639, the variant in brackets.
ocr-lang-afr = Afrikaans
ocr-lang-amh = Amharic
ocr-lang-ara = Arabic
ocr-lang-asm = Assamese
ocr-lang-aze = Azerbaijani
ocr-lang-aze-cyrl = Azerbaijani (Cyrillic)
ocr-lang-bel = Belarusian
ocr-lang-ben = Bengali
ocr-lang-bod = Tibetan
ocr-lang-bos = Bosnian
ocr-lang-bre = Breton
ocr-lang-bul = Bulgarian
ocr-lang-cat = Catalan
ocr-lang-ceb = Cebuano
ocr-lang-ces = Czech
ocr-lang-chi-sim = Chinese (Simplified)
ocr-lang-chi-sim-vert = Chinese (Simplified, Vertical)
ocr-lang-chi-tra = Chinese (Traditional)
ocr-lang-chi-tra-vert = Chinese (Traditional, Vertical)
ocr-lang-chr = Cherokee
ocr-lang-cos = Corsican
ocr-lang-cym = Welsh
ocr-lang-dan = Danish
ocr-lang-deu = German
ocr-lang-deu-latf = German (Fraktur)
ocr-lang-div = Dhivehi
ocr-lang-dzo = Dzongkha
ocr-lang-ell = Greek
ocr-lang-eng = English
ocr-lang-enm = Middle English
ocr-lang-epo = Esperanto
ocr-lang-est = Estonian
ocr-lang-eus = Basque
ocr-lang-fao = Faroese
ocr-lang-fas = Persian
ocr-lang-fil = Filipino
ocr-lang-fin = Finnish
ocr-lang-fra = French
ocr-lang-frm = Middle French
ocr-lang-fry = Western Frisian
ocr-lang-gla = Scottish Gaelic
ocr-lang-gle = Irish
ocr-lang-glg = Galician
ocr-lang-grc = Greek (Ancient)
ocr-lang-guj = Gujarati
ocr-lang-hat = Haitian Creole
ocr-lang-heb = Hebrew
ocr-lang-hin = Hindi
ocr-lang-hrv = Croatian
ocr-lang-hun = Hungarian
ocr-lang-hye = Armenian
ocr-lang-iku = Inuktitut
ocr-lang-ind = Indonesian
ocr-lang-isl = Icelandic
ocr-lang-ita = Italian
ocr-lang-ita-old = Italian (Old)
ocr-lang-jav = Javanese
ocr-lang-jpn = Japanese
ocr-lang-jpn-vert = Japanese (Vertical)
ocr-lang-kan = Kannada
ocr-lang-kat = Georgian
ocr-lang-kat-old = Georgian (Old)
ocr-lang-kaz = Kazakh
ocr-lang-khm = Khmer
ocr-lang-kir = Kyrgyz
ocr-lang-kmr = Kurdish (Kurmanji)
ocr-lang-kor = Korean
ocr-lang-kor-vert = Korean (Vertical)
ocr-lang-lao = Lao
ocr-lang-lat = Latin
ocr-lang-lav = Latvian
ocr-lang-lit = Lithuanian
ocr-lang-ltz = Luxembourgish
ocr-lang-mal = Malayalam
ocr-lang-mar = Marathi
ocr-lang-mkd = Macedonian
ocr-lang-mlt = Maltese
ocr-lang-mon = Mongolian
ocr-lang-mri = Māori
ocr-lang-msa = Malay
ocr-lang-mya = Burmese
ocr-lang-nep = Nepali
ocr-lang-nld = Dutch
ocr-lang-nor = Norwegian
ocr-lang-oci = Occitan
ocr-lang-ori = Odia
ocr-lang-pan = Punjabi
ocr-lang-pol = Polish
ocr-lang-por = Portuguese
ocr-lang-pus = Pashto
ocr-lang-que = Quechua
ocr-lang-ron = Romanian
ocr-lang-rus = Russian
ocr-lang-san = Sanskrit
ocr-lang-sin = Sinhala
ocr-lang-slk = Slovak
ocr-lang-slv = Slovenian
ocr-lang-snd = Sindhi
ocr-lang-spa = Spanish
ocr-lang-spa-old = Spanish (Old)
ocr-lang-sqi = Albanian
ocr-lang-srp = Serbian
ocr-lang-srp-latn = Serbian (Latin)
ocr-lang-sun = Sundanese
ocr-lang-swa = Swahili
ocr-lang-swe = Swedish
ocr-lang-syr = Syriac
ocr-lang-tam = Tamil
ocr-lang-tat = Tatar
ocr-lang-tel = Telugu
ocr-lang-tgk = Tajik
ocr-lang-tha = Thai
ocr-lang-tir = Tigrinya
ocr-lang-ton = Tongan
ocr-lang-tur = Turkish
ocr-lang-uig = Uyghur
ocr-lang-ukr = Ukrainian
ocr-lang-urd = Urdu
ocr-lang-uzb = Uzbek
ocr-lang-uzb-cyrl = Uzbek (Cyrillic)
ocr-lang-vie = Vietnamese
ocr-lang-yid = Yiddish
ocr-lang-yor = Yoruba
# The alphabets it reads, after the languages in the list; outside that list, `ocr-alphabet`, as many are called like a language.
ocr-script-arabic = Arabic
ocr-script-armenian = Armenian
ocr-script-bengali = Bengali
ocr-script-canadian-aboriginal = Unified Canadian Aboriginal Syllabics
ocr-script-cherokee = Cherokee
ocr-script-cyrillic = Cyrillic
ocr-script-devanagari = Devanagari
ocr-script-ethiopic = Ethiopic
ocr-script-fraktur = Latin (Fraktur)
ocr-script-georgian = Georgian
ocr-script-greek = Greek
ocr-script-gujarati = Gujarati
ocr-script-gurmukhi = Gurmukhi
ocr-script-hans = Chinese (Simplified)
ocr-script-hans-vert = Chinese (Simplified, Vertical)
ocr-script-hant = Chinese (Traditional)
ocr-script-hant-vert = Chinese (Traditional, Vertical)
ocr-script-hangul = Hangul
ocr-script-hangul-vert = Hangul (Vertical)
ocr-script-hebrew = Hebrew
ocr-script-japanese = Japanese
ocr-script-japanese-vert = Japanese (Vertical)
ocr-script-kannada = Kannada
ocr-script-khmer = Khmer
ocr-script-lao = Lao
ocr-script-latin = Latin
ocr-script-malayalam = Malayalam
ocr-script-myanmar = Myanmar
ocr-script-oriya = Odia
ocr-script-sinhala = Sinhala
ocr-script-syriac = Syriac
ocr-script-tamil = Tamil
ocr-script-telugu = Telugu
ocr-script-thaana = Thaana
ocr-script-thai = Thai
ocr-script-tibetan = Tibetan
ocr-script-vietnamese = Vietnamese
ocr-alphabet = Alphabet: { $name }
