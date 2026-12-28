# Roadmap

This page lists what is being worked on and what is decided. It has no dates and promises no version: we do not know when each feature will be ready. What each version brings is in its [release notes](https://github.com/IoSonoPiero/eyecansee/releases).

Everything else is an open idea or request: an [open issue with the enhancement label](https://github.com/IoSonoPiero/eyecansee/issues?q=is%3Aissue+is%3Aopen+label%3Aenhancement+sort%3Areactions-%2B1-desc), here sorted by votes. Vote for the ones you want with a 👍 reaction, or open an issue to ask for something new.

## In progress

Being finished and tested:

- PDF: turn, remove, reorder and extract pages ([#453](https://github.com/IoSonoPiero/eyecansee/issues/453)).
- TIFF files with several pages: edit, turn, save and convert them, extract and remove pages ([#439](https://github.com/IoSonoPiero/eyecansee/issues/439)).
- Save images as PDF, one for each image or all in one ([#22](https://github.com/IoSonoPiero/eyecansee/issues/22)).
- A details view in the grid, with a small thumbnail and columns to sort by ([#449](https://github.com/IoSonoPiero/eyecansee/issues/449)).
- On Linux with X11 too, drag files from the grid to other applications ([#448](https://github.com/IoSonoPiero/eyecansee/issues/448)).
- One look for the messages at the end of a copy, a move or another job, saying clearly when not all was done ([#454](https://github.com/IoSonoPiero/eyecansee/issues/454)).
- Leaving a rotated photo, Save saves at once, usually without a second question ([#455](https://github.com/IoSonoPiero/eyecansee/issues/455)).
- CAD models (STEP, IGES, BREP) read by a program of its own, with a time and memory limit ([#175](https://github.com/IoSonoPiero/eyecansee/issues/175)).

## Planned

Decided, not started yet. The order of the list means nothing.

- Encrypting and decrypting files and folders with a password, in the age format that opens also without EyeCanSee ([#19](https://github.com/IoSonoPiero/eyecansee/issues/19)).
- Save the pages of a PDF as images ([#22](https://github.com/IoSonoPiero/eyecansee/issues/22)).

## Not planned

- Blender .blend files: their layout changes with every Blender version. Export the model from Blender to glTF, FBX or OBJ, which EyeCanSee opens ([#352](https://github.com/IoSonoPiero/eyecansee/issues/352)).
- AI upscaling (Real-ESRGAN and similar): the models are large and their licenses vary. It could come back as an optional download if there is demand.
- Flathub: the Flatpak comes from EyeCanSee's own repository, signed by the developer (https://flatpak.eyecansee.app). Publishing it on Flathub may be considered later.
