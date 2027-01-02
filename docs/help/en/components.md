# Add-ons

Some add-ons of EyeCanSee are large and not everybody needs them, so they are not in the package: EyeCanSee downloads them the first time they are needed, once, after asking you.

## The add-ons

| Add-on | What it is for | When it is offered |
|---|---|---|
| Video engine (libmpv) | Playing videos and audio files | When the open folder holds a video or an audio file and the computer has no usable libmpv (on Windows, usually the first time) |
| FFmpeg | Converting videos, saving photos as HEIC | In the Convert window, when the computer has no usable FFmpeg; in Save as and Convert, when HEIC is chosen and no FFmpeg on the computer can write it |
| CAD engine (Open CASCADE) | Opening STEP, IGES and BREP models | When the open folder holds one of those files |
| PDF engine (PDFium) | Viewing and printing [PDF documents](pdf.md) | When the open folder holds a PDF |
| OCR engine (Tesseract) | [Recognizing the text](ocr.md) in images and scanned PDFs | When you choose **Recognize text…** or **Copy the text** |
| Additional formats (ImageMagick), on Windows only | Opening the formats only ImageMagick reads (PSB, XCF, DPX and the others in [Formats](formats.md)) and the files their own reader cannot open, and saving a PSD over itself | When a file needs them |

On Linux, ImageMagick is part of the package: the additional formats are never downloaded there. EyeCanSee uses the system's libmpv and FFmpeg when they are recent enough (libmpv 1.109, that is mpv 0.33, and FFmpeg 4.3 or later). The download is offered only when they are missing or too old, or when they cannot play H.264 and HEVC, the formats phones record in. Fedora's own packages, for example, lack both. Such an FFmpeg can still copy videos and their audio as they are, with no download.

## Downloading one

- **Video engine**: a red **Download the video engine** button appears at the top right of the menu bar, with its size; the viewer offers it too, the first time a video is opened. Until then, in the grid, videos and audio files show their symbol (a play button, a note) with a download arrow. Once it is downloaded, videos usually play at once; if the engine cannot start, the button becomes **Restart EyeCanSee**.
- **FFmpeg**: the Convert window shows **Download FFmpeg**, with its size, and a bar while it downloads (see [Converting videos](convert-video.md)). Choosing **HEIC (needs FFmpeg)** as the format, in Save as or Convert, opens **FFmpeg needed** with the same button; once FFmpeg is there, HEIC is chosen (see [Save as](save-as.md)).
- **CAD engine**: a red **Download the CAD engine** button appears at the top right of the menu bar, with its size. Until then those models show a cube with a download arrow, and nothing is read from a phone or a server to make their thumbnail. Once it is downloaded, the thumbnails, and the model open in the viewer, appear by themselves.
- **PDF engine**: a red **Download the PDF engine** button appears at the top right of the menu bar, with its size; the viewer offers it too, when a PDF is opened. Until then, in the grid, PDF documents show a red **PDF** sign with a download arrow. Once it is downloaded, the thumbnails, and the PDF open in the viewer, appear by themselves.
- **OCR engine**: the window of **Recognize text…** and of **Copy the text** lists it, with its size and that of the languages ticked; **Download** downloads them all together. It can also be downloaded from **Options > OCR** (see [Recognizing text (OCR)](ocr.md)).
- **Additional formats** (Windows): the viewer shows **Download the additional formats**, with its size, on a file that needs them, and a red button with the same words appears at the top right of the menu bar while the open folder holds files only they open, or after Save of a turned PSD has said they are missing. Until then those files show an image with a download arrow in the grid, and nothing is read from a phone or a server to make their thumbnail. If an image in a common format (JPEG, PNG, PSD) is damaged and does not open, EyeCanSee shows the error as usual. Below it is the button to download the additional formats, as a last attempt. Once they are downloaded, the thumbnails, and the image open in the viewer, appear by themselves. A file that still does not open then says why.

Point at a red button to see what the add-on is and how large it is.

If you close EyeCanSee (the window's ✕) while an add-on is being downloaded, it asks first. **Keep downloading** (highlighted, **Esc** too) lets it go on. **Close EyeCanSee** stops the download and closes at once.

## At the first start and in the options

The first time EyeCanSee starts, the first page is where you choose the language and the colours. On Windows, the next page asks whether you want an EyeCanSee icon on the desktop: choose **Yes**, which makes it at once, or **No**, which also removes the icon **Yes** has just made, and then **Next**. **Next** pressed before an answer stays on the page and says **Choose Yes or No.** Then a page lists the add-ons, one card each, with what it is for and its size. Nothing is ticked: click the cards of the ones you want and press **Download**, or leave them all and go on. When this is the last page, the button that closes the window is **Skip**, or **Done** after **Download**. If you start EyeCanSee for the first time by opening a photo, the window waits: it appears the first time you go back to the grid, never over the photo.

After the add-ons there can be one more page, **Default app**:

- On Windows, in the copy from the installer and in the one from the Microsoft Store, **Make EyeCanSee the default…** opens EyeCanSee in Default apps in Windows Settings (see [Options](options.md)). With the PDF engine ticked or already downloaded, the page reminds you to choose .pdf there as well.
- On Linux, the page is there only with the PDF engine ticked or already downloaded, and only if PDFs do not open with EyeCanSee yet. Tick **Open PDF documents with EyeCanSee** and press **Done** on the last page: from then on a double click on a PDF opens EyeCanSee. The box is off at first, and the choice is made only once the PDF engine is downloaded: if the download fails, if you close EyeCanSee before it ends, or if you leave with **Skip** or **Esc**, PDFs go on opening with the program of before.

The last page, **Will you tell me that you use it?**, asks whether to count this copy among those in use (see [Updates](updates.md)). The box is off: leaving it off, **Skip** and **Esc** mean no. It is asked only once.

If you close the window while some cards are ticked but not downloaded, from any page, EyeCanSee asks first: **Download and close**, **Close without downloading**, or **Back** to return to the page you were on. **Download and close** downloads them in the window, each with its bar, and closes the window by itself once they have all arrived. A download that fails says why in its card, which stays ticked: press **Download** to try again, or close the window. Each download shows its progress in its card and goes on even after the window is closed: if it then fails, a message at the bottom says so, and you can try again from **Tools > Options… > Add-ons**. An add-on already on this computer has a green mark.

After an update, the window comes back by itself when the new version of EyeCanSee brings a new add-on, or a newer version of an add-on you downloaded and use. It shows only those and says why it opened. Its button is **Update** instead of **Download** when it offers only newer versions. **Skip** does not ask again for that version. When you tick the PDF engine and it is new, the **Default app** page follows, as at the first start. It also comes back once for **Will you tell me that you use it?**, if you have not seen it yet. If you start EyeCanSee by opening a photo, the window waits: it appears the first time you go back to the grid, never over the photo.

The same list is always in **Tools > Options… > Add-ons**, with **Download** or **Update** on each add-on, and **Cancel** while it downloads (see [Options](options.md)). Each one shows its version next to its name: **Video engine 1.1**, **FFmpeg 9.1**, **CAD engine 2.0**, **PDF engine 1.2**, **OCR engine 1.0**, and on Windows **Additional formats 1.1**.

## Where they go

Each add-on comes from EyeCanSee's own releases on GitHub. Its SHA-256 fingerprint is written inside the program, so a different file is refused, and nothing is kept unless the download is complete and checked. Add-ons go into the app's data folder:

- Linux: `~/.local/share/eyecansee/components`
- Flatpak: `~/.var/app/<application id>/data/eyecansee/components`
- Windows: `%LOCALAPPDATA%\eyecansee\components` (the copy from the Microsoft Store has its own folder, `components-store`)

The languages of the OCR engine come from the same releases and go in there, in `tessdata`. Their SHA-256 fingerprints are in a signed list: here too, a different file is refused.

## Things to know

- Which libmpv and FFmpeg to use, the system's or the downloaded ones, is chosen in **Tools > Options… > Video** (see [Options](options.md)). The change applies the next time EyeCanSee starts.
- When a new version of EyeCanSee needs a newer add-on, it asks again: the buttons then say **Update the video engine**, **Update the CAD engine**, **Update the PDF engine**, **Update the additional formats** or **Update FFmpeg**, and the old one is removed once the new one is there.
- On Windows, uninstalling EyeCanSee also removes the downloaded add-ons.
- To remove an add-on, close EyeCanSee and delete its folder: it is offered again when needed.
