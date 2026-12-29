# Supported formats

What EyeCanSee opens, and what it can save. Everything here works the same on Linux and on Windows, except where a line says otherwise. The containers, codecs and encoders for converting videos are listed in [video formats](https://github.com/IoSonoPiero/eyecansee/blob/main/docs/video-formats.md).

## Opening

### Images

| Format | Extensions | Read with |
|---|---|---|
| JPEG | jpg, jpeg, jfif, jpe | libjpeg-turbo, `image` |
| MPO, JPS (multi-picture and stereo: the first image) | mpo, jps | `image` |
| PNG (animated: played in the viewer) | png, apng | `image` |
| WebP (animated: played in the viewer) | webp | `image` |
| GIF (animated: played in the viewer) | gif | `image` |
| BMP | bmp | `image` |
| TIFF (several pages: paged through in the viewer, all of them in a new TIFF) | tif, tiff | `image` |
| ICO, CUR | ico, cur | `image` |
| TGA | tga | `image` |
| QOI | qoi | `image` |
| PNM | pbm, pgm, ppm, pnm, pam | `image` |
| OpenEXR | exr | `image` |
| Radiance HDR | hdr | `image` |
| Farbfeld | ff | `image` |
| HEIC, HEIF | heic, heif, hif | libheif with libde265 |
| AVIF (sequence: the first frame) | avif | libheif with dav1d |
| JPEG XL | jxl | `jxl-oxide` |
| SVG | svg, svgz | `resvg` |
| Photoshop (the merged image) | psd | `psd` |
| JPEG 2000 | jp2, j2k, j2c, jpf, jpx | `hayro-jpeg2000` |
| DDS | dds | `image-extras` |
| OpenRaster | ora | `image-extras` |
| PCX | pcx | `image-extras` |
| SGI | sgi, rgb, rgba, bw | `image-extras` |
| WBMP, XBM, XPM, OTB | wbmp, xbm, xpm, otb | `image-extras` |
| Apple icon | icns | `image-extras` |
| Photoshop large document | psb | ImageMagick |
| GIMP | xcf | ImageMagick |
| Sun raster | ras, sun | ImageMagick |
| PICT | pict, pct | ImageMagick |
| MIFF | miff | ImageMagick |
| MNG, JNG | mng, jng | ImageMagick |
| DPX, Cineon | dpx, cin | ImageMagick |
| FITS | fits | ImageMagick |
| PFM | pfm | ImageMagick |
| PGX, WPG, VIFF, VICAR | pgx, wpg, viff, vicar | ImageMagick |
| XWD (only with the Fedora package, not in the AppImage, the Flatpak or on Windows) | xwd | ImageMagick |

Photos are turned upright using their EXIF orientation. The extension is only a hint: a file with the wrong one (for example an iPhone HEIC photo renamed to `.jpg`) is recognised from its content. A file the reader of its format cannot read is tried once more with ImageMagick, which also opens the PSD files the built-in reader does not handle. On Windows ImageMagick is the **Additional formats** add-on, downloaded the first time a file needs it (see [Add-ons](components.md)). What the viewer does not do yet (AVIF sequences, Photoshop layers, HDR) is in [Known limits](limits.md).

### Camera RAW

3FR, ARI, ARW, CR2, CR3, CRM, CRW, DCR, DCS, DNG, ERF, FFF, IIQ, KDC, MEF, MOS, MRW, NEF, NRW, ORF, ORI, PEF, QTK, RAF, RAW, RW2, RWL, SR2, SRF and SRW files are read with `rawler`, and tested with real files from Canon, Nikon, Sony, Fujifilm, Olympus, Panasonic and Google cameras, and a Samsung Galaxy phone. EyeCanSee develops the sensor data; when the result comes out as a single flat colour (as with the DNG files of some Samsung Galaxy phones), it shows the full-size preview stored in the file instead. Photos are shown upright, also the portrait ones of old Canon cameras (CRW, such as the EOS 300D), which record the rotation only in Canon's own data. A RAW file from a camera `rawler` does not know yet (such as the Phase One P40+) is developed by ImageMagick where it was built with LibRaw (as in the Fedora package); otherwise only the small preview inside the file is shown. Canon CR3 and CRM files are the exception: only `rawler` reads them, and they are never handed to ImageMagick.

### Videos and audio

Played by the video engine (see [Playing videos](video.md)):

- **Videos**: MP4, M4V, MOV, MKV, WebM, AVI, WMV, MPG and MPEG, MTS and M2TS, 3GP, FLV, OGV, and INSV and LRV from action cameras.
- **Audio**: M4A, MP3, Opus, Ogg and OGA, FLAC, WAV, MKA, AMR, AC-3 and E-AC-3, AAC, WMA.

### 3D models

Shown in the grid as an image and in the viewer in 3D, drawn by the graphics card (see [3D models](model-3d.md)).

| Format | Extensions | Read with |
|---|---|---|
| STL (binary and text) | stl | `stl_io` |
| OBJ (the colours and images of its materials, `.mtl`, or the colours of its vertices) | obj | `tobj` |
| PLY (text and binary, triangle strips, vertex colours; point clouds as dots) | ply | `ply-rs-bw` |
| glTF 2.0 (GLB, and .gltf with its data inside or in the files next to it; triangles, strips, fans, lines and points; also compressed with Draco or meshopt, or quantized) | glb, gltf | `gltf`, `draco-oxide`, `meshopt` |
| 3MF (components, Production extension, colours and images) | 3mf | `zip`, `roxmltree` |
| IFC 2x3, 4 and 4.3 (building models; spaces and nearly invisible parts left out) | ifc | `ifc-lite` |
| FBX (binary and text, material and vertex colours, images) | fbx | `ufbx` |
| STEP, IGES, BREP (solids of mechanical CAD programs, colours, assemblies) | step, stp, iges, igs, brep, brp | Open CASCADE 8.0.2 |
| Collada (also zipped; skinned meshes in their rest pose) | dae, zae | `roxmltree` |
| 3DS (3D Studio, material colours and images) | 3ds | EyeCanSee |
| OFF and COFF | off | EyeCanSee |
| AMF (also zipped, constellations, colours) | amf | `roxmltree` |
| VRML 97 and X3D (XML and classic, also gzipped; inlined files next to it; line and point sets, texts) | wrl, wrz, x3d, x3dv, x3dz, x3dvz | EyeCanSee, `roxmltree` |

STEP, IGES and BREP need the CAD engine, an add-on downloaded once (7.5 MB on Windows, 10.7 MB on Linux): see [Add-ons](components.md). It reads each model on its own and is stopped after a time or past a memory limit: see [3D models](model-3d.md).

### CAD drawings

Seen from above (the model space, and the layouts with **L**) and shown as an image, redrawn sharp at every zoom level (see [CAD drawings](cad.md)).

| Format | Extensions | Read with |
|---|---|---|
| DWG (R13 to 2018 and later; line types, weights, hatch patterns, layouts, SHX fonts) | dwg | `acadrust`, `encoding_rs` |
| DXF (text and binary, R12 to 2018 and later; line types, weights, hatch patterns, layouts, SHX fonts) | dxf | `acadrust`, `encoding_rs` |
| HP-GL and HP-GL/2 plot files (also inside PCL; pens, widths, line types, user units, arcs, labels) | plt, hpgl, hpg, hgl | EyeCanSee |

### PDF documents

Shown with their pages one under the other (see [PDF documents](pdf.md)).

| Format | Extensions | Read with |
|---|---|---|
| PDF (also with a password; layers, text to select and search) | pdf | PDFium, with `hayro` as the backup engine |

PDF documents need the PDF engine, an add-on downloaded once (7.0 MB on Windows, 6.9 MB on Linux): see [Add-ons](components.md).

## Saving images

**Save as…** and **Convert…** write these formats, with the same choices on Linux and Windows: all the encoders are part of the program, except HEIC's (see [Save as](save-as.md)).

| Format | Options | Lossless | Keeps metadata | Written with |
|---|---|:-:|:-:|---|
| JPEG | quality 1–100; colour detail 4:4:4, 4:2:2, 4:2:0 or greys only; progressive; optimised Huffman tables; arithmetic coding; lossless JPEG | lossless mode | ✓ | libjpeg-turbo |
| PNG | compression level 0–9; filter (adaptive, none, Sub, Up, Average, Paeth) | ✓ | ✓ | `image` |
| WebP | lossy (quality 1–100, sharper colour edges) or lossless (near-lossless 0–100); effort 0–6 | lossless mode | ✓ | libwebp |
| AVIF | quality 1–100; transparency quality 1–100; speed 1–10; 8 or 10 bits per channel; RGB or YCbCr inside the file | – | ✓ | ravif (rav1e) |
| HEIC | quality 1–100; 8 or 10 bits per channel | – | ✓ | libheif, with the HEVC encoder of FFmpeg (x265 or kvazaar) |
| TIFF | compression: none, LZW, Deflate (fast, normal, maximum), PackBits; horizontal predictor | ✓ | ✓ | `tiff` |
| BMP | – | ✓ | resolution only | `image` |
| GIF | colour reduction quality 1–30 (at most 256 colours) | – | – | `image` |
| QOI | – | ✓ | – | `image` |
| ICO | – (at most 256 × 256 pixels: larger images are reduced) | up to 256 × 256 | – | `image` |
| TGA | RLE compression | ✓ | – | `image` |
| PNM | – (PPM, PGM or, with transparency, PAM; 8 or 16 bits) | ✓ | – | `image` |
| OpenEXR | – (32-bit float) | ✓ | – | `image` |
| Radiance HDR | – | – | – | `image` |
| Farbfeld | – (16 bits per channel) | ✓ | – | `image` |
| PDF (the image on a page) | page: A4, A3, Letter or as large as the image; lossy (quality 1–100, colour detail as in a JPEG) or lossless (8 or 16 bits per channel) | lossless mode | ✓ | `pdf-writer` |

- JPEG and Radiance HDR have no transparency: transparent parts are laid on white. Arithmetic coding makes smaller files and lossless JPEG makes exact copies, but many programs cannot open either of them.
- In a PDF the page is turned like the image, which is centred within margins of 1 cm (none on a page as large as the image) and never enlarged past its natural size: its resolution, between 96 and 300 dpi, or 96 dpi without one. A lossy PDF holds a JPEG, with transparent parts on white; a lossless one keeps the transparency. An image with only pure black and pure white is always saved without loss, one bit per pixel. Saving a PDF does not need the [PDF engine](components.md); viewing it does.
- After a turn, **Save** writes back over the original only JPEG (also named `.jfif` or `.jpe`), PNG, WebP, AVIF, TIFF, BMP, GIF and QOI, and PSD files (see [Rotating and flipping](rotate.md)): an ICO holds several sizes, OpenEXR and HDR more than what is shown.
- HEIC is written by FFmpeg, the system's or the one EyeCanSee downloads once: the program has no HEVC encoder of its own, because of the patents (see [Save as](save-as.md)).
- A photo saved from a 10-bit or HDR HEIC (such as an iPhone HDR photo) becomes an 8-bit photo without HDR and loses the auxiliary images, such as the HDR gain map and the depth map ([#388](https://github.com/IoSonoPiero/eyecansee/issues/388)).
- A 16-bit image stays at 16 bits per channel in a TIFF, but a grey one with transparency becomes 8-bit colour there; a PNG keeps it as it is.
- EyeCanSee does not write JPEG XL (no encoder in the program yet).

## Metadata in saved images

The metadata (EXIF, XMP, IPTC, colour profile) can be kept in JPEG, PNG, WebP, AVIF, HEIC, TIFF and PDF; BMP keeps only the resolution.

- A photo changed in the editor, or cropped by Convert, keeps the metadata listed in [Saving an edited image](editor-save.md).
- **EXIF** is carried over from JPEG, PNG, WebP, TIFF, HEIC, AVIF, JPEG XL, PSD and the RAW files of every maker (tested on 49 cameras; Kodak KDC files give only part of theirs). From RAW files the camera, lens, shot, GPS, author and copyright fields go in, not the maker note (the camera maker's own data), whose offsets point into the original file. From JPEG, PNG and WebP files the maker note goes into JPEG, PNG, WebP and AVIF copies; from HEIC, AVIF and JPEG XL files, and in TIFF copies, it goes in when it does not depend on its place in the file (Apple, Google, Fujifilm, Nikon, Olympus, OM System) and is left out for the other makers (Samsung, Xiaomi, Canon, Sony…). The tags that describe the RAW data itself (sensor, strips, previews, DNG calibration) are left out.
- In a JPEG the EXIF and the IPTC must each fit in 64 KB. An EXIF too large loses first the thumbnail of the original, then if needed the maker note, so that the camera, the date and the place stay; an XMP too large is split (see below). What does not fit even so is left out, and Save as, the summary of Convert and the editor's save window say which part.
- The **colour profile** comes from JPEG, PNG, WebP, TIFF, GIF, HEIC, AVIF, JPEG XL and PSD; from a JPEG XL even when it only names its colour space (Adobe RGB, for example), not when that is plain sRGB. A RAW file gets the sRGB profile of the pixels EyeCanSee develops from it (from the CC0 Compact ICC Profiles by Clinton Ingram). It goes into the copy only when it describes the colours of the pixels written: the CMYK profile of a CMYK JPEG, whose pixels become RGB, is left out, as is a greyscale profile in a colour file or a colour profile in a JPEG with **Greys only**.
- **XMP and IPTC** (author, copyright, licence, descriptions, keywords) are kept in JPEG, PNG and TIFF; WebP and AVIF have no place for IPTC, so its fields go into the XMP. They are read from JPEG, PNG, WebP, TIFF, HEIC, AVIF, PSD and PSB, and the XMP also from JPEG XL, from RAW files and from the `.xmp` file beside a photo, which replaces the XMP inside a RAW photo and adds to the XMP of other photos (see [Image information](metadata.md)). The sizes and orientation in the XMP are updated and the thumbnails stored by cameras and Photoshop are left out. In a JPEG an XMP larger than 64 KB (a phone's, with its large maker notes) is split the way Photoshop and exiftool do it, a main part and an "extended" one, and read back whole. The Lightroom and Camera Raw settings stay, marked as already applied, as Lightroom does when it exports a photo: Lightroom and Camera Raw then do not apply them a second time. From RAW files and their `.xmp` files they are left out, as darktable's history is, since EyeCanSee develops the photo without them.
- A **PDF** keeps them for each image: a lossy one inside its JPEG, as in a JPEG file; a lossless one (an image in pure black and white always is) in its XMP, where the date, the camera, the lens, the shot, the place, the author, the description, the copyright and the comment of the EXIF are written again. The maker note and the tags XMP has no name for stay out, and a program that reads only the EXIF does not find these.
- The **texts of a PNG** (title, author, description, copyright, comment, and the other texts that programs write in it, such as the settings of an image generator) and its colour information without a profile (gamma, primaries, sRGB, cICP) stay as they were in a PNG copy; in JPEG, WebP, AVIF, TIFF and PDF the title, author, description, copyright and comment go into the XMP. The **comment** of a JPEG stays in a JPEG and goes into the XMP of the other formats, like the comment of a GIF. With **None (only the colour profile)** the texts and comments are left out; the colour information stays, as the profile does.
- The less common formats read through ImageMagick give the EXIF, XMP, IPTC and colour profile ImageMagick finds in them (the profile only when it is RGB, like the pixels written); GIMP files (XCF) only their colour profile, since GIMP keeps the rest in a form of its own.
- The EXIF orientation is set to upright, since the saved pixels are already turned.
- The **resolution** (for example 600 dpi, or dots per centimetre) and its unit are kept from any original that has one (JPEG, PNG, TIFF, BMP, PSD, and the EXIF of WebP, HEIC, AVIF, JPEG XL and RAW files) in JPEG, PNG, TIFF, WebP, AVIF and BMP, even when the image is resized: the pixels change, the resolution stays that of the original. An original without a resolution gives a file without one, and so does saving with **Metadata** on **None** (for a BMP, without **Keep the metadata (resolution only)**; see [Save as](save-as.md)).

## Saving videos, 3D models and drawings

- **Videos**: MP4, MKV, WebM, MOV, AVI and GIF, through FFmpeg (see [Converting videos](convert-video.md) and the [video formats](https://github.com/IoSonoPiero/eyecansee/blob/main/docs/video-formats.md)).
- **3D models**: STL, OBJ, PLY and glTF (GLB), keeping as much of the original as the format holds; animations, cameras and lights are not kept, and images larger than 2048 pixels are saved at 2048 (see [Exporting 3D models](model-export.md)).
- **CAD drawings**: as images or SVG (the model space, drawn again at the size chosen), and DWG to DXF or the other way round (the whole drawing; a file that would lose part of the drawing is not saved) (see [CAD drawings](cad.md)).
