# Formati supportati

Che cosa apre EyeCanSee, e che cosa sa salvare. Tutto funziona allo stesso modo su Linux e su Windows, tranne dove una riga dice altro. Contenitori, codifiche e codificatori per convertire i video sono elencati nei [formati video](https://github.com/IoSonoPiero/eyecansee/blob/main/docs/video-formats.md) (in inglese).

## Aprire

### Immagini

| Formato | Estensioni | Letto con |
|---|---|---|
| JPEG | jpg, jpeg, jfif, jpe | libjpeg-turbo, `image` |
| MPO, JPS (più immagini e stereo: la prima immagine) | mpo, jps | `image` |
| PNG (animato: riprodotto nel visore) | png, apng | `image` |
| WebP (animato: riprodotto nel visore) | webp | `image` |
| GIF (animato: riprodotto nel visore) | gif | `image` |
| BMP | bmp | `image` |
| TIFF (più pagine: sfogliate nel visore, tutte in un nuovo TIFF) | tif, tiff | `image` |
| ICO, CUR | ico, cur | `image` |
| TGA | tga | `image` |
| QOI | qoi | `image` |
| PNM | pbm, pgm, ppm, pnm, pam | `image` |
| OpenEXR | exr | `image` |
| Radiance HDR | hdr | `image` |
| Farbfeld | ff | `image` |
| HEIC, HEIF | heic, heif, hif | libheif con libde265 |
| AVIF (sequenza: il primo fotogramma) | avif | libheif con dav1d |
| JPEG XL | jxl | `jxl-oxide` |
| SVG | svg, svgz | `resvg` |
| Photoshop (l'immagine unita) | psd | `psd` |
| JPEG 2000 | jp2, j2k, j2c, jpf, jpx | `hayro-jpeg2000` |
| DDS | dds | `image-extras` |
| OpenRaster | ora | `image-extras` |
| PCX | pcx | `image-extras` |
| SGI | sgi, rgb, rgba, bw | `image-extras` |
| WBMP, XBM, XPM, OTB | wbmp, xbm, xpm, otb | `image-extras` |
| Icona Apple | icns | `image-extras` |
| Documento grande di Photoshop | psb | ImageMagick |
| GIMP | xcf | ImageMagick |
| Sun raster | ras, sun | ImageMagick |
| PICT | pict, pct | ImageMagick |
| MIFF | miff | ImageMagick |
| MNG, JNG | mng, jng | ImageMagick |
| DPX, Cineon | dpx, cin | ImageMagick |
| FITS | fits | ImageMagick |
| PFM | pfm | ImageMagick |
| PGX, WPG, VIFF, VICAR | pgx, wpg, viff, vicar | ImageMagick |
| XWD (solo col pacchetto per Fedora, non nell'AppImage, nel Flatpak né su Windows) | xwd | ImageMagick |

Le foto vengono raddrizzate secondo il loro orientamento EXIF. L'estensione è solo un indizio: un file con quella sbagliata (per esempio una foto HEIC dell'iPhone rinominata `.jpg`) viene riconosciuto dal contenuto. Un file che il lettore del suo formato non riesce a leggere viene riprovato con ImageMagick, che apre anche i PSD che il lettore interno non gestisce. Su Windows ImageMagick è il componente **Formati aggiuntivi**, scaricato la prima volta che un file ne ha bisogno (vedi [Componenti aggiuntivi](components.md)). Che cosa il visore non fa ancora (sequenze AVIF, livelli dei file Photoshop, HDR) è in [Limiti noti](limits.md).

### RAW delle fotocamere

I file 3FR, ARI, ARW, CR2, CR3, CRM, CRW, DCR, DCS, DNG, ERF, FFF, IIQ, KDC, MEF, MOS, MRW, NEF, NRW, ORF, ORI, PEF, QTK, RAF, RAW, RW2, RWL, SR2, SRF e SRW si leggono con `rawler` e sono stati provati con file veri di fotocamere Canon, Nikon, Sony, Fujifilm, Olympus, Panasonic e Google e di un telefono Samsung Galaxy. EyeCanSee sviluppa i dati del sensore; quando il risultato esce di un solo colore uniforme (come con i DNG di alcuni telefoni Samsung Galaxy), mostra invece l'anteprima a piena grandezza salvata nel file. Le foto si vedono dritte, anche quelle verticali delle vecchie Canon (CRW, come la EOS 300D), che annotano la rotazione solo nei dati propri di Canon. Un RAW di una fotocamera che `rawler` non conosce ancora (come la Phase One P40+) viene sviluppato da ImageMagick dove è compilato con LibRaw (come nel pacchetto di Fedora); altrimenti si vede solo la piccola anteprima dentro il file. Fanno eccezione i file Canon CR3 e CRM: li legge solo `rawler`, e non vengono mai passati a ImageMagick.

### Video e audio

Riprodotti dal motore video (vedi [Riprodurre i video](video.md)):

- **Video**: MP4, M4V, MOV, MKV, WebM, AVI, WMV, MPG e MPEG, MTS e M2TS, 3GP, FLV, OGV, e INSV e LRV delle action cam.
- **Audio**: M4A, MP3, Opus, Ogg e OGA, FLAC, WAV, MKA, AMR, AC-3 ed E-AC-3, AAC, WMA.

### Modelli 3D

Mostrati nella griglia come immagine e nel visore in 3D, disegnati dalla scheda video (vedi [Modelli 3D](model-3d.md)).

| Formato | Estensioni | Letto con |
|---|---|---|
| STL (binario e testo) | stl | `stl_io` |
| OBJ (i colori e le immagini dei suoi materiali, `.mtl`, o i colori dei vertici) | obj | `tobj` |
| PLY (testo e binario, strisce di triangoli, colori dei vertici; nuvole di punti come puntini) | ply | `ply-rs-bw` |
| glTF 2.0 (GLB, e .gltf con i dati dentro o nei file accanto; triangoli, strisce, ventagli, linee e punti; anche compresso con Draco o meshopt, o quantizzato) | glb, gltf | `gltf`, `draco-oxide`, `meshopt` |
| 3MF (componenti, estensione Production, colori e immagini) | 3mf | `zip`, `roxmltree` |
| IFC 2x3, 4 e 4.3 (modelli di edifici; spazi e parti quasi invisibili lasciati fuori) | ifc | `ifc-lite` |
| FBX (binario e testo, colori dei materiali e dei vertici, immagini) | fbx | `ufbx` |
| STEP, IGES, BREP (solidi dei programmi CAD meccanici, colori, assiemi) | step, stp, iges, igs, brep, brp | Open CASCADE 8.0.2 |
| Collada (anche compresso in zip; maglie con scheletro nella posa di riposo) | dae, zae | `roxmltree` |
| 3DS (3D Studio, colori e immagini dei materiali) | 3ds | EyeCanSee |
| OFF e COFF | off | EyeCanSee |
| AMF (anche compresso in zip, costellazioni, colori) | amf | `roxmltree` |
| VRML 97 e X3D (XML e classico, anche compressi con gzip; file inclusi accanto; insiemi di linee e di punti, testi) | wrl, wrz, x3d, x3dv, x3dz, x3dvz | EyeCanSee, `roxmltree` |

STEP, IGES e BREP richiedono il motore CAD, un componente aggiuntivo da scaricare una volta sola (7,5 MB su Windows, 10,7 MB su Linux): vedi [Componenti aggiuntivi](components.md). Legge ogni modello per conto suo e viene fermato dopo un certo tempo o oltre un limite di memoria: vedi [Modelli 3D](model-3d.md).

### Disegni CAD

Visti dall'alto (lo spazio modello, e i layout con **L**) e mostrati come immagine, ridisegnata nitida a ogni ingrandimento (vedi [Disegni CAD](cad.md)).

| Formato | Estensioni | Letto con |
|---|---|---|
| DWG (da R13 a 2018 e successivi; tipi di linea, spessori, tratteggi, layout, font SHX) | dwg | `acadrust`, `encoding_rs` |
| DXF (testo e binario, da R12 a 2018 e successivi; tipi di linea, spessori, tratteggi, layout, font SHX) | dxf | `acadrust`, `encoding_rs` |
| File di stampa HP-GL e HP-GL/2 (anche dentro PCL; penne, spessori, tipi di linea, unità utente, archi, etichette) | plt, hpgl, hpg, hgl | EyeCanSee |

### Documenti PDF

Mostrati con le pagine una sotto l'altra (vedi [Documenti PDF](pdf.md)).

| Formato | Estensioni | Letto con |
|---|---|---|
| PDF (anche con password; livelli, testo da selezionare e cercare) | pdf | PDFium, con `hayro` come motore di scorta |

I documenti PDF hanno bisogno del motore PDF, un componente che si scarica una volta sola (7,0 MB su Windows, 6,9 MB su Linux): vedi [Componenti aggiuntivi](components.md).

## Salvare le immagini

**Salva come…** e **Converti…** scrivono questi formati, con le stesse scelte su Linux e su Windows: tutti i codificatori fanno parte del programma, tranne quello delle HEIC (vedi [Salva come](save-as.md)).

| Formato | Opzioni | Senza perdita | Mantiene i metadati | Scritto con |
|---|---|:-:|:-:|---|
| JPEG | qualità 1–100; dettaglio del colore 4:4:4, 4:2:2, 4:2:0 o solo grigi; progressivo; tabelle di Huffman ottimizzate; codifica aritmetica; JPEG senza perdita | modalità senza perdita | ✓ | libjpeg-turbo |
| PNG | livello di compressione 0–9; filtro (adattivo, nessuno, Sub, Up, Media, Paeth) | ✓ | ✓ | `image` |
| WebP | con perdita (qualità 1–100, bordi dei colori più nitidi) o senza perdita (quasi senza perdita 0–100); impegno 0–6 | modalità senza perdita | ✓ | libwebp |
| AVIF | qualità 1–100; qualità della trasparenza 1–100; velocità 1–10; 8 o 10 bit per canale; RGB o YCbCr dentro il file | – | ✓ | ravif (rav1e) |
| HEIC | qualità 1–100; 8 o 10 bit per canale | – | ✓ | libheif, con il codificatore HEVC di FFmpeg (x265 o kvazaar) |
| TIFF | compressione: nessuna, LZW, Deflate (veloce, normale, massima), PackBits; predittore orizzontale | ✓ | ✓ | `tiff` |
| BMP | – | ✓ | solo la risoluzione | `image` |
| GIF | qualità della riduzione dei colori 1–30 (al massimo 256 colori) | – | – | `image` |
| QOI | – | ✓ | – | `image` |
| ICO | – (al massimo 256 × 256 pixel: le immagini più grandi vengono ridotte) | fino a 256 × 256 | – | `image` |
| TGA | compressione RLE | ✓ | – | `image` |
| PNM | – (PPM, PGM o, con la trasparenza, PAM; 8 o 16 bit) | ✓ | – | `image` |
| OpenEXR | – (virgola mobile a 32 bit) | ✓ | – | `image` |
| Radiance HDR | – | – | – | `image` |
| Farbfeld | – (16 bit per canale) | ✓ | – | `image` |
| PDF (l'immagine su una pagina) | pagina: A4, A3, Letter o grande come l'immagine; con perdita (qualità 1–100, dettaglio del colore come in un JPEG) o senza perdita (8 o 16 bit per canale) | modalità senza perdita | ✓ | `pdf-writer` |

- JPEG e Radiance HDR non hanno la trasparenza: le parti trasparenti vengono appoggiate sul bianco. La codifica aritmetica dà file più piccoli e il JPEG senza perdita copie identiche, ma molti programmi non sanno aprire né gli uni né le altre.
- In un PDF la pagina è girata come l'immagine, che sta al centro con margini di 1 cm (nessuno sulla pagina grande come l'immagine) e non viene mai ingrandita oltre la sua misura naturale: la sua risoluzione, tra 96 e 300 dpi, o 96 dpi se non ne ha una. Un PDF con perdita contiene un JPEG, con le parti trasparenti sul bianco; uno senza perdita mantiene la trasparenza. Un'immagine con solo nero puro e bianco puro viene sempre salvata senza perdita, un bit per pixel. Per salvare un PDF non serve il [motore PDF](components.md); per vederlo sì.
- Dopo una rotazione, **Salva** riscrive sopra l'originale solo JPEG (anche con estensione `.jfif` o `.jpe`), PNG, WebP, AVIF, TIFF, BMP, GIF e QOI, e i file PSD (vedi [Ruotare e riflettere](rotate.md)): un ICO contiene più dimensioni, OpenEXR e HDR più di quello che si vede.
- Le HEIC le scrive FFmpeg, quello del sistema o quello che EyeCanSee scarica una volta sola: il programma non ha un suo codificatore HEVC, per i brevetti (vedi [Salva come](save-as.md)).
- Una foto salvata da una HEIC a 10 bit o HDR (come le foto HDR dell'iPhone) diventa una foto a 8 bit senza HDR e perde le immagini ausiliarie, come la mappa di guadagno HDR e la mappa di profondità ([#388](https://github.com/IoSonoPiero/eyecansee/issues/388)).
- In un TIFF un'immagine a 16 bit resta a 16 bit per canale, ma una in grigio con la trasparenza diventa a colori a 8 bit; un PNG la mantiene com'è.
- EyeCanSee non scrive JPEG XL (nel programma non c'è ancora un codificatore).

## Metadati nelle immagini salvate

I metadati (EXIF, XMP, IPTC, profilo colore) si possono mantenere in JPEG, PNG, WebP, AVIF, HEIC, TIFF e PDF; BMP mantiene solo la risoluzione.

- Una foto modificata nell'editor, o ritagliata da Converti, conserva i metadati elencati in [Salvare un'immagine modificata](editor-save.md).
- L'**EXIF** passa da JPEG, PNG, WebP, TIFF, HEIC, AVIF, JPEG XL, PSD e dai RAW di ogni marca (provato su 49 fotocamere; i Kodak KDC danno solo una parte del loro). Dai RAW passano i campi di fotocamera, obiettivo, scatto, GPS, autore e copyright, non la nota del produttore (i dati propri della marca), i cui riferimenti puntano dentro il file originale. Da JPEG, PNG e WebP la nota passa nelle copie JPEG, PNG, WebP e AVIF; da HEIC, AVIF e JPEG XL, e nelle copie TIFF, passa quando non dipende dalla sua posizione nel file (Apple, Google, Fujifilm, Nikon, Olympus, OM System) e resta fuori per le altre marche (Samsung, Xiaomi, Canon, Sony…). I tag che descrivono i dati RAW stessi (sensore, strisce, anteprime, calibrazione DNG) restano fuori.
- In un JPEG l'EXIF e l'IPTC devono stare ciascuno in 64 KB. Un EXIF troppo grande perde prima la miniatura dell'originale, poi se serve la nota del produttore, così la fotocamera, la data e il luogo restano; un XMP troppo grande si divide (vedi sotto). Ciò che non ci sta nemmeno così resta fuori, e Salva come, il riepilogo di Converti e la finestra di salvataggio dell'editor dicono quale parte.
- Il **profilo colore** viene da JPEG, PNG, WebP, TIFF, GIF, HEIC, AVIF, JPEG XL e PSD; da un JPEG XL anche quando nomina soltanto il suo spazio colore (per esempio Adobe RGB), non quando è il semplice sRGB. Un RAW riceve il profilo sRGB dei pixel che EyeCanSee ne sviluppa (dai Compact ICC Profiles CC0 di Clinton Ingram). Va nella copia solo se descrive i colori dei pixel scritti: il profilo CMYK di un JPEG CMYK, i cui pixel diventano RGB, resta fuori, come un profilo in scala di grigi in un file a colori o un profilo a colori in un JPEG con **Solo grigi**.
- **XMP e IPTC** (autore, copyright, licenza, descrizioni, parole chiave) si mantengono in JPEG, PNG e TIFF; WebP e AVIF non hanno posto per l'IPTC, quindi i suoi campi vanno nell'XMP. Si leggono da JPEG, PNG, WebP, TIFF, HEIC, AVIF, PSD e PSB, e l'XMP anche da JPEG XL, dai RAW e dal file `.xmp` accanto a una foto, che per una foto RAW sostituisce l'XMP che c'è dentro e per le altre si aggiunge a quello (vedi [Informazioni sul file](metadata.md)). Dimensioni e orientamento nell'XMP vengono aggiornati e le miniature salvate da fotocamere e Photoshop restano fuori. In un JPEG un XMP più grande di 64 KB (quello di un telefono, con le sue grandi note del produttore) si divide come fanno Photoshop ed exiftool, una parte principale e una "estesa", e si rilegge intero. Le impostazioni di Lightroom e Camera Raw restano, segnate come già applicate, come fa Lightroom quando esporta una foto: così Lightroom e Camera Raw non le applicano una seconda volta. Dai RAW e dai loro file `.xmp` restano fuori, come la cronologia di darktable, perché EyeCanSee sviluppa la foto senza di esse.
- Un **PDF** li mantiene per ogni immagine: quello con perdita dentro il suo JPEG, come in un file JPEG; quello senza perdita (un'immagine in solo bianco e nero puro lo è sempre) nel suo XMP, dove si riscrivono la data, la fotocamera, l'obiettivo, lo scatto, il luogo, l'autore, la descrizione, il copyright e il commento dell'EXIF. La nota del produttore e i tag per cui l'XMP non ha un nome restano fuori, e un programma che legge solo l'EXIF non trova questi dati.
- I **testi di un PNG** (titolo, autore, descrizione, copyright, commento, e gli altri che i programmi ci scrivono, come le impostazioni di un generatore di immagini) e le sue informazioni sul colore senza profilo (gamma, primari, sRGB, cICP) restano come erano in una copia PNG; in JPEG, WebP, AVIF, TIFF e PDF titolo, autore, descrizione, copyright e commento vanno nell'XMP. Il **commento** di un JPEG resta in un JPEG e va nell'XMP degli altri formati, come il commento di un GIF. Con **Nessuno (solo il profilo colore)** testi e commenti restano fuori; le informazioni sul colore restano, come il profilo.
- I formati meno comuni letti tramite ImageMagick danno l'EXIF, l'XMP, l'IPTC e il profilo colore che ImageMagick ci trova (il profilo solo se è RGB, come i pixel scritti); i file di GIMP (XCF) solo il loro profilo colore, perché GIMP tiene il resto in una forma sua.
- L'orientamento EXIF viene messo dritto, perché i pixel salvati sono già ruotati.
- La **risoluzione** (per esempio 600 dpi, o punti per centimetro) e la sua unità passano da ogni originale che ne ha una (JPEG, PNG, TIFF, BMP, PSD, e l'EXIF di WebP, HEIC, AVIF, JPEG XL e RAW) a JPEG, PNG, TIFF, WebP, AVIF e BMP, anche quando l'immagine viene ridimensionata: i pixel cambiano, la risoluzione resta quella dell'originale. Un originale senza risoluzione dà un file senza, e così anche il salvataggio con **Metadati** su **Nessuno** (per un BMP, senza **Mantieni i metadati (solo la risoluzione)**; vedi [Salva come](save-as.md)).

## Salvare video, modelli 3D e disegni

- **Video**: MP4, MKV, WebM, MOV, AVI e GIF, tramite FFmpeg (vedi [Convertire i video](convert-video.md) e i [formati video](https://github.com/IoSonoPiero/eyecansee/blob/main/docs/video-formats.md), in inglese).
- **Modelli 3D**: STL, OBJ, PLY e glTF (GLB), con tutto ciò che il formato sa contenere dell'originale; animazioni, telecamere e luci non si mantengono, e le immagini più grandi di 2048 pixel si salvano a 2048 (vedi [Esportare i modelli 3D](model-export.md)).
- **Disegni CAD**: come immagini o SVG (lo spazio modello, ridisegnato alla dimensione scelta), e da DWG a DXF o il contrario (tutto il disegno; un file che perderebbe una parte del disegno non viene salvato) (vedi [Disegni CAD](cad.md)).
