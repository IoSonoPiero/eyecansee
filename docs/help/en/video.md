# Playing videos

Videos appear in the grid next to the photos, with a frame of the video as their thumbnail and the ![Video](icon://color-video) icon. They open in the viewer, where they play with audio. Audio files play there too.

![Playing videos](../img/video.webp)

## Playing a video

Double-click a video, or select it and press **Enter**: it opens in the viewer, fitted to the window, and starts playing.

- **Space**, a click on the video, or ![Play](icon://play) / ![Pause](icon://pause) under it play and pause. With **Double click in the viewer** set to **Goes to full screen** in the [Options](options.md), a click plays or pauses after a moment, so that a double click goes to full screen without stopping the video.
- The bar under the video shows the time and the position: drag it, or click a point, to move there. With the pointer over the bar, the time of that point shows before you click. Hold **Shift** while dragging to move ten times more slowly, to reach a precise moment.
- ![10 seconds back](icon://jump-back) and ![30 seconds forward](icon://jump-on), beside ![Play](icon://play), or **J** and **L**, go 10 seconds back and 30 seconds forward. **Ctrl + ←** and **Ctrl + →** go 5 seconds back and forward.
- A video with chapters (an MKV, an MP4, an audio book) has a mark on the timeline at the start of each one, and the name of the chapter under the pointer shows with its time. ![Previous chapter](icon://skip-back) and ![Next chapter](icon://skip-forward), at the ends of the jump buttons, or **Ctrl + Page Up** and **Ctrl + Page Down**, go to the previous and the next chapter: Previous goes back to the start of the chapter you are in, or to the one before when you are in its first 5 seconds. Without chapters the two buttons are not there, and **Ctrl + Page Up** and **Ctrl + Page Down** go to the previous and the next file, as **Page Up** and **Page Down** alone always do.
- ![Speed](icon://settings), at the right of the bar, opens the menu of the speed: 0.5×, 0.75×, **Normal**, 1.25×, 1.5×, 1.75× and 2×. **Shift + ,** and **Shift + .** go one step slower and faster (the keys of , and ., also where Shift turns them into ; and :, as on the Italian keyboard). Away from Normal the speed is written beside the gear; the voices keep their pitch. The time left and the end time follow the speed. Each new file starts at Normal.
- ![Full screen](icon://maximize) at the right end of the bar, or **F11**, shows the video alone on the whole screen, its bar over the frame while the mouse moves; there ![Leave full screen](icon://minimize) goes back to the window. Audio files have no such button.
- A click on the time, or **T**, switches between the time and the length ("0:42 / 2:41:18") and the time left ("−2:40:36"). The choice is kept for the next videos and the next time EyeCanSee starts; at first the length is shown.
- Next to the time, **Ends at 19:43** says at what time of the clock the video ends, once its length is known and it ends within 24 hours.
- In a narrow window the timeline gets shorter first; then the end time and the volume slider make room for it (the ![Mute](icon://volume-2) button stays). The window cannot be made narrower than where every button of the bar still fits.
- **.** and **,** go one frame forward and back, and pause the video there. Going back takes longer, a second or so on a large video: meanwhile the status bar says **Preparing the previous frame…**, and each press is kept, one frame after the other.
- At the end the last frame stays; playing again starts from the beginning.

## Subtitles and the language of the audio

![Subtitles and the language of the audio](../img/video-subtitles.webp)

A video with subtitles shows them over the frame: the subtitle tracks of the file (an MKV, an MP4), and the subtitle files beside the video with the same name, on the computer, a phone or a server: `.srt`, `.ass`, `.ssa` or `.vtt` (for example `film.srt` or `film.it.srt` beside `film.mkv`).

- When the video opens, the subtitles are in the language you chose last time; if the file has none in it, the track the file marks as forced in the language of the audio, or else the one it marks as default; otherwise the one in the language of EyeCanSee; otherwise a subtitle file beside the video. If you turned them off, they stay off.
- ![Subtitles](icon://captions), in the bar after the timeline, opens the menu with **Off** and the tracks, by language and title; while the subtitles are off it is crossed out, ![Subtitles off](icon://captions-off). **V** turns them off and on again, and the status bar says which track is on.
- A file with the audio in two languages or more has ![Audio track](icon://audio-lines) beside it, whose menu chooses the language.
- The choices are kept for the next videos and the next time EyeCanSee starts.
- The buttons are there only when they serve: Subtitles for a video with subtitles, Audio track for two audio tracks or more. Audio files have no Subtitles button.
- The `.SRT` files of DJI drones hold the position and the settings of every frame, not subtitles: they are not offered (EyeCanSee reads them for the [details](metadata.md)).

## Saving a frame as an image

**Ctrl + Shift + S**, ![Save frame as…](icon://file-output) **Save frame as…** in the toolbar, or the same item in the File menu and in the right-click menu, pause the video and open [Save as](save-as.md) with the frame shown, at the video's own size and turned as you see it, with the subtitles when they are on: the **With the subtitles** box under the metadata leaves them out, and the choice stays until EyeCanSee closes. Choose the format, the options and the name there; the name proposed is the video's with the time of the frame (for example `clip 1m02s345.jpg`). Once saved, the viewer stays on the video, paused.

With **Metadata** on **All**, the image keeps what the video says about itself: the camera, the date and time of that frame, and the place (a dashcam's track at that moment, the video's own position, or a drone's starting point). **All but the place** leaves the place out.

**Ctrl + C** (also **Edit > Copy frame**) pauses the video and puts the frame shown on the clipboard, with the subtitles as last chosen in **Save frame as…**.

## Audio

The audio controls are at the right of the bar: ![Mute](icon://volume-2) turns the audio off and ![Unmute](icon://volume-x) on again, and the slider sets the volume from 0 to 100, in steps of 5, with a mark every 10 and the volume written next to it.

- **↑** and **↓**, or the mouse wheel over the video, raise and lower the volume by 5.
- **M** turns the audio off and on.

The volume, and whether the audio is off, are kept for the next videos and the next time EyeCanSee starts. On a video without audio, the two controls are greyed out.

## Moving between files

| Key | What it does |
|---|---|
| →, Page Down | Next file |
| ←, Backspace, Page Up | Previous file |
| Home, End | First, last file |
| Esc | Back to the grid; closes EyeCanSee when **The window's ✕ goes back to the grid** is off in the [Options](options.md) |
| Enter | Back to the grid, even when Esc closes EyeCanSee |
| Double click | Back to the grid, or full screen and back, as set in the [Options](options.md) |
| F11 | Full screen: the video alone, its bar over the frame while the mouse moves |

On a video that cannot play (the video engine not downloaded yet, a damaged file) **Space** goes to the next file, as on a photo, and the mouse wheel, when the [Options](options.md) set it to show the next image, changes file. There the **Keys** button lists only the keys that do something.

**F2** renames the video and **Del** deletes it, as for photos. The **Keys** button in the status bar lists the keys of the player; the keys for files (copy, rename, delete…) are in [Keyboard shortcuts](keyboard.md).

## Audio files

Audio files (for example MP3, M4A, FLAC, Opus) appear in the grid with their cover and the ![Audio](icon://color-audio) icon, or with a note when they have no cover. They play in the viewer with the same bar and the same volume; the cover shows as the image.

A video without a picture, with audio only (for example an MP4 from a recorder), plays in the same way: in place of the picture the viewer shows a note and says **This file has only audio.** There is nothing to rotate and no frame to save or copy, so those commands are off there.

## The video engine

Videos are played by mpv. When EyeCanSee needs its own copy (usually on Windows; on Linux when the system has none, one too old, or one that cannot play H.264 and HEVC, the formats phones record in), the viewer offers to download it the first time you open a video, and a red **Download the video engine** button appears at the top right of the menu bar as soon as the open folder holds a video or an audio file. It is downloaded once. See [Add-ons](components.md).

Until then the thumbnail of a video is the preview stored by the camera, when there is one, or the video icon with ![Download](icon://color-download).

## Good to know

- Videos on a phone or a server are read a piece at a time while they play, even from a phone on Windows. Only a phone that cannot jump into the middle of a file (Windows notices on the first slow read) has its videos copied whole first, with a bar that shows how much has been read.
- A file that cannot be played says why in the middle of the viewer, with the whole message in the bar at the bottom, as for a photo that cannot be opened: **The file is not a video, or it is damaged**, **No frame can be shown: the video is damaged**, or, for a file with audio only, when no audio output can be opened (no audio device, the audio server off), **The audio cannot be heard: EyeCanSee found no working audio output (speakers or headphones)**, or, for a file whose video is in a format the video engine has no decoder for, **The video uses a format the video engine cannot read**. When a phone or a server stops sending the video (unplugged, gone), its own message is shown. While a phone or a server is only slow, the video waits for it, however long it takes; when no data comes for 20 seconds, a message in the middle of the viewer says so. It goes as soon as data comes again, and the video starts; **Enter** goes back to the thumbnails at once.
- A video is rotated as a photo is (see [Rotating and flipping](rotate.md)); **Save frame as…** saves the frame shown. To shrink or convert a video use [Converting videos](convert-video.md).
- The metadata panel shows the details of a selected video: see [File information](metadata.md).
- Which formats play: see [Supported formats](formats.md).
