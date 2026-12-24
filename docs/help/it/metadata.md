# Informazioni sul file

Sotto la griglia, il pannello dei metadati mostra quello che si sa del file selezionato: il nome e il peso, e quello che la fotocamera o il telefono ci hanno scritto dentro (quando, con quale fotocamera, dove).

![Informazioni sul file](../img/metadata-panel.webp)

## I riquadri

- **File**: nome, peso (anche in byte), data del file e dimensioni in pixel, e per un TIFF con più pagine quante sono. C'è per ogni file, anche senza metadati. Gli stessi dettagli compaiono tenendo il mouse fermo su un file nella griglia (vedi [La griglia delle miniature](grid.md)).
- **Fotocamera**: marca, modello, obiettivo e software.
- **Scatto**: data dello scatto, esposizione, diaframma, ISO, lunghezza focale e flash. La data dello scatto viene letta allo stesso modo della didascalia (vedi Descrizione qui sotto): anche una foto senza EXIF la mostra, se c'è nel suo IPTC o XMP (solo il giorno, se non dicono l'ora).
- **Immagine**: formato, larghezza e altezza, colore e bit per canale, spazio colore. Per una foto RAW sono quelli dell'immagine che EyeCanSee ne sviluppa (ritagliata come dice la fotocamera); un disegno SVG ha le sue dimensioni e niente colore né bit. Larghezza e altezza sono quelle dell'immagine come la vedi: una foto scattata in verticale è più alta che larga, anche quando il file la tiene coricata.
- **Posizione**: coordinate GPS e altitudine, con **Apri sulla mappa**, che apre il posto su OpenStreetMap nel browser.
- **Descrizione**: quello che è stato scritto sulla foto: titolo, didascalia, parole chiave, valutazione (da 1 a 5, o scartata), etichetta colore, autore e copyright. I programmi possono scrivere didascalia, autore, copyright e parole chiave in più posti (EXIF, IPTC e XMP): EyeCanSee li legge tutti e, se sono diversi, segue le linee guida del Metadata Working Group: prima l'EXIF, poi l'XMP, poi l'IPTC, ma prima l'IPTC quando dopo l'ha cambiato un programma che conosce solo l'IPTC. Titolo, valutazione ed etichetta colore vengono dall'XMP. Quello che una fotocamera scrive da sola compare così com'è, per esempio "OLYMPUS DIGITAL CAMERA" come didascalia.
- **Disegno**: solo per i disegni DWG e DXF, che hanno il riquadro File e questo. Le proprietà del disegno scritte nel file (titolo, oggetto, autore, parole chiave, commenti, numero di revisione, proprietà personalizzate, come le scrive il comando DWGPROPS di AutoCAD), poi sotto **Cartiglio** gli attributi del cartiglio coi loro nomi (per esempio DWG_NO, REV, DATA, SCALA): quelli del blocco con più attributi compilati nel primo layout che ne ha uno, o nello spazio modello per un disegno senza layout.

## Le foto e i loro file .xmp

Lightroom, Camera Raw, darktable e digiKam tengono quello che imposti su una foto (valutazione, etichetta, parole chiave, titolo, posizione) in un piccolo file accanto, con lo stesso nome e l'estensione `.xmp`, un "sidecar": sempre per una foto RAW, dentro la quale non scrivono, e per qualunque foto con darktable, o con digiKam se impostato così. EyeCanSee lo legge per ogni foto: i riquadri Descrizione e Posizione mostrano quello che contiene, e il riquadro dice da quale file arriva.

- **I nomi**: `IMG_0001.CR2.xmp` (darktable, digiKam) e `IMG_0001.xmp` (Lightroom, Camera Raw, digiKam "compatibile con i programmi commerciali"). Se ci sono tutti e due vale il primo, che non può essere di un altro file.
- **Di chi è `IMG_0001.xmp`**: del file di cui nomina l'estensione, se la nomina (Lightroom lo fa); altrimenti della foto RAW con quel nome, se c'è (Lightroom considera un JPEG scattato insieme a un RAW parte del RAW); altrimenti della foto con quel nome. Con due foto con quel nome (per esempio IMG_0001.CR2 e IMG_0001.NEF) è di **tutte e due**: eliminarne, rinominarne o spostarne una lo lascia dov'è, per l'altra, e copiarne una ne porta con sé **una copia**.
- **Con l'XMP dentro la foto**: il file .xmp di una foto RAW vale al posto dell'XMP interno, come in Lightroom; per le altre foto i due si sommano, e dove dicono tutti e due qualcosa vale il file .xmp, come in digiKam. La sua didascalia, l'autore, il copyright, le parole chiave e la data dello scatto valgono al posto di quelli della foto (EXIF, IPTC o XMP), e la sua posizione al posto di quella della fotocamera.

Quando converti una foto o la salvi in un altro formato, quello che il file .xmp contiene va nel file nuovo, così la copia lo tiene da sola (per una foto RAW la posizione va anche nel suo EXIF). Lo stesso vale per una copia soltanto girata senza perdere qualità, e per una foto del telefono con HDR, che resta HDR. Le impostazioni di sviluppo di Lightroom, Camera Raw e darktable nel file .xmp restano fuori: non sono nei pixel che EyeCanSee scrive. Con **Metadati** su **Tutti tranne il luogo** restano fuori anche la sua posizione e i luoghi, e con **Nessuno** nel file nuovo non va niente (vedi [Salva come](save-as.md)).

I file .xmp non compaiono nella griglia e seguono la loro foto: quando la copi, la sposti, la rinomini o la elimini, e quando la ripristini dal cestino di EyeCanSee. Vedi [Copiare e spostare](copy-move.md).

Un riquadro dice "Nessun dato" quando il file non ha niente per quel riquadro, e "Questo file non contiene metadati" quando il file non ha nessun metadato.

## Video

Per un video il pannello mostra, quando il file li contiene: marca e modello del telefono o della videocamera (e la versione di Android), data e ora della ripresa, durata, fotogrammi al secondo, dimensioni, formato video e audio, bit rate, e il posto in cui è stato girato. Alcune dashcam tengono la traccia GPS in un file accanto ai video: allora il pannello mostra dove parte il video, l'altitudine e la velocità media e massima durante il video. Vedi [Riprodurre i video](video.md). Questi dati li legge il motore video, anche per i file audio: senza il motore, il pannello mostra solo il riquadro File e, accanto, una nota che lo dice e spiega come scaricarlo (vedi [Componenti aggiuntivi](components.md)).

## Mostrare e nascondere i riquadri

- Ogni riquadro si chiude con la sua ![Chiudi](icon://x) e si riapre da **Visualizza > Riquadri dei metadati**.
- ![Metadati: mostra o nascondi i riquadri](icon://info) nella barra strumenti chiude tutti i riquadri se ce n'è almeno uno aperto, altrimenti li riapre tutti.
- ![Comprimi il pannello](icon://chevron-down) a destra della barra del titolo del pannello, o un clic sulla barra stessa, riduce il pannello alla sola barra, o lo riapre. Finché il pannello è compresso, i metadati non vengono letti.
- Il pannello parte alto un quarto della finestra e resta così da un file all'altro: quello che non ci sta scorre con la rotellina. Trascinandone il bordo superiore diventa più alto o più basso, fino a metà finestra; quando la finestra cambia dimensione occupa sempre la stessa parte della finestra.

EyeCanSee si ricorda quali riquadri sono aperti, se il pannello è compresso e la sua altezza.

## Da sapere

- Il pannello segue il file selezionato nella griglia; nel visore non c'è. La barra di stato del visore mostra la data dello scatto se i metadati sono già stati letti nella griglia (vedi [Guardare le immagini](viewer.md)).
- Per un TIFF con più pagine i riquadri hanno i dati di una sola pagina, e il riquadro File dice quale: l'ultima mostrata dal visore, o la prima se il file non è stato aperto.
- Per leggere i metadati EyeCanSee rilegge le parti del file in cui stanno (tutto il file quando è piccolo), quindi su un telefono o su un server ci vuole un attimo. Per un quarto di secondo il pannello mostra ancora i dati del file selezionato prima, così non lampeggia quando la risposta è veloce; poi i riquadri si svuotano e dicono "Lettura…" finché i dati non arrivano. Una volta letti restano salvati con le miniature e la volta dopo compaiono subito, finché il file non cambia.
- Quando converti o salvi una foto, i suoi metadati, risoluzione (dpi) compresa, restano nel file nuovo, se il formato li sa contenere. Vedi [Salva come](save-as.md).
