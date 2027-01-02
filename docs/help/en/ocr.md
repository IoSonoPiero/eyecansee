# Recognizing text (OCR)

Reads the words in a scanned PDF or in an image. A scanned PDF becomes searchable: the pages look as before, and their text can be selected, copied and searched. From an image you can make a PDF with its text, or copy just the words.

Everything happens on your computer: the documents, the images and the text read are not sent to anyone. The Internet is used only to download the OCR engine and the languages.

![The Recognize text window](../img/ocr.webp)

## Making a scanned PDF searchable

1. Select the PDF in the grid, or open it in the viewer.
2. Choose **Tools > Recognize text…**, or the same entry in the right-click menu.
3. The first time, the window lists what is missing (engines and languages) and its size: tick the languages of the document and press **Download**. Then the pages appear.
4. Make your choices on the right and press **Recognize** (**Enter**).

On the left is the preview of the document: the arrows under it go from one page to the next. The choices in the window are kept for the next time.

While EyeCanSee reads, a box at the bottom right says which page it is on, and you can go on using the program. **Cancel** stops everything, and nothing is saved. At the end the status bar says the name of the PDF saved; its text can be selected, copied and searched as in any other PDF (see [PDF documents](pdf.md)).

If you close EyeCanSee (the window's ✕) while it reads, it asks first. **Keep recognizing** (highlighted, **Esc** too) lets it go on. **Close EyeCanSee** cancels it, and no file is touched.

## The choices in the window

**Languages of the document**

- Tick the languages the document is written in, more than one if you need. The list shows the ones you already have.
- **Add languages…** opens **Options > OCR**. When you come back, the languages you downloaded there are already ticked.
- **Main language** appears with two or more languages ticked: choose the one most of the text is in.

**Quality**

- **Fast**, the one chosen at first: small files to download, quicker reading.
- **Best**: larger files, longer reading.
- If you have all the ticked languages in only one of the two qualities, the window switches to that one by itself. If you choose the quality yourself, your choice stays.

**Pages**

- **Turn the rotated pages upright** (on): the pages read that lie on a side or upside down are turned the right way.
- **Skip the pages that already have text** (on): those pages stay as they are. A scan whose only text is a page number or a stamp is read all the same. Unticked, all the pages are read, and the words that were already there are not repeated.

**Save**

- **In a new file, next to it**: `scan.pdf` gives `scan (with text).pdf`, in the same folder. The original does not change. If it is still open in the viewer at the end, the new file opens in its place, on the same page and at the same zoom.
- **In place of the original (goes to the trash)**: the PDF with the text takes the name and the place of the original. **Ctrl + Z** right after, in the grid or with that PDF open, brings the original back, as after **Save** in **Edit pages…** (see [PDF documents](pdf.md)). If you chose permanent deletion in the [Options](options.md), this says **In place of the original (deleted for good)**, and EyeCanSee asks you to confirm before it starts.

## Saving an image as a PDF with its text

**Recognize text…** on an image, for example the photo of a sheet of paper, makes a PDF next to it: `sheet.jpg` gives `sheet.pdf`. The image stays where it is. A TIFF with several pages becomes a single PDF with all its pages.

A new file never takes the place of one already there: if the name is taken, " (2)" is added.

## Copying the text of an image

- **Of the whole image**: **Edit > Copy the text**, or the same entry in the right-click menu, in the grid and in the viewer.
- **Of a part of it**: in the viewer choose **Copy the text of an area**, in the same menus, and drag a box around the text. **Esc** cancels.

The text goes on the clipboard, and the status bar says **Text copied**, with the languages used. They are the languages and the quality chosen the last time; the first time, a small window asks you for them.

To change them there is **Copy the text in other languages…**, in the same menus: the small window opens with the languages used already ticked, and **Copy the text** reads the same image again. In the viewer, after **Copy the text of an area**, it reads the same area again.

Of a TIFF with several pages, the viewer copies the text of the page shown, the grid that of the first one.

## The languages: Options > OCR

In **Tools > Options… > OCR** each language has a row and two versions, **Fast** and **Best**. You can have one or both.

![The OCR tab of the Options](../img/options-ocr.webp)

| In the cell | A click |
|---|---|
| An arrow and the size | Downloads that version |
| The percentage and ![Cancel](icon://x) | Cancels the download |
| ![Downloaded](icon://check) | You already have it: a click removes it |
| ![Update](icon://refresh-cw), next to ![Downloaded](icon://check) | There is a newer file: a click updates it |

- **Search for a language…**: type a part of the name, and only the languages that match remain.
- At the top, under **Downloaded**, are the languages you have; under **Other languages**, all the others.
- At the bottom, under **Can't find the language? Choose the alphabet**, are the alphabets: Latin, Cyrillic, Arabic and others. An alphabet reads the languages written with those letters. In the **Recognize text** window it is called, for example, **Alphabet: Latin**.
- A download goes on even if you close the Options.

## The OCR engine

The engine that reads the text is an add-on. The **Recognize text** window offers it the first time. When it is missing, or there is a newer one, a row at the top of **Options > OCR** downloads or updates it. A PDF needs the PDF engine too, which the window downloads along with it.

Where the files go, and how to remove the engine, is in [Add-ons](components.md).
