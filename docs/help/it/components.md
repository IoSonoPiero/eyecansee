# Componenti aggiuntivi

Alcuni componenti di EyeCanSee sono grandi e non servono a tutti, quindi non sono nel pacchetto: EyeCanSee li scarica la prima volta che servono, una volta sola, dopo avertelo chiesto.

## I componenti

| Componente | A che cosa serve | Quando viene proposto |
|---|---|---|
| Motore video (libmpv) | Riprodurre video e file audio | Quando la cartella aperta contiene un video o un file audio e sul computer non c'è una libmpv utilizzabile (su Windows, di solito la prima volta) |
| FFmpeg | Convertire i video, salvare le foto in HEIC | Nella finestra Converti, quando sul computer non c'è un FFmpeg utilizzabile; in Salva come e Converti, quando si sceglie HEIC e nessun FFmpeg del computer sa scriverla |
| Motore CAD (Open CASCADE) | Aprire i modelli STEP, IGES e BREP | Quando la cartella aperta contiene uno di questi file |
| Motore PDF (PDFium) | Vedere e stampare i [documenti PDF](pdf.md) | Quando la cartella aperta contiene un PDF |
| Motore OCR (Tesseract) | [Riconoscere il testo](ocr.md) nelle immagini e nei PDF scansionati | Quando scegli **Riconosci il testo…** o **Copia il testo** |
| Formati aggiuntivi (ImageMagick), solo su Windows | Aprire i formati che legge solo ImageMagick (PSB, XCF, DPX e gli altri in [Formati](formats.md)) e i file che il loro lettore non riesce ad aprire, e salvare un PSD sopra sé stesso | Quando un file ne ha bisogno |

Su Linux ImageMagick fa parte del pacchetto: i formati aggiuntivi lì non si scaricano mai. EyeCanSee usa libmpv e FFmpeg del sistema quando sono abbastanza recenti (libmpv 1.109, cioè mpv 0.33, e FFmpeg 4.3 o più recenti). EyeCanSee propone di scaricarli solo se mancano o sono troppo vecchi, oppure se non sanno riprodurre H.264 e HEVC, i formati in cui registrano i telefoni. I pacchetti di Fedora, per esempio, non hanno nessuno dei due formati. Un FFmpeg così sa comunque copiare video e audio come sono, senza scaricare niente.

## Scaricarne uno

- **Motore video**: in alto a destra nella barra dei menu compare il pulsante rosso **Scarica il motore video**, con il suo peso; lo propone anche il visore, la prima volta che apri un video. Fino ad allora, nella griglia, i video e i file audio mostrano il loro simbolo (il pulsante play, una nota) con una freccia di scaricamento. Dopo lo scaricamento, di solito i video partono subito; se il motore non riesce ad avviarsi, il pulsante diventa **Riavvia EyeCanSee**.
- **FFmpeg**: la finestra Converti mostra **Scarica FFmpeg**, con il suo peso, e una barra mentre scarica (vedi [Convertire i video](convert-video.md)). Se scegli **HEIC (serve FFmpeg)** come formato, in Salva come o Converti, si apre **Serve FFmpeg** con lo stesso pulsante; appena FFmpeg c'è, HEIC viene scelta (vedi [Salva come](save-as.md)).
- **Motore CAD**: in alto a destra nella barra dei menu compare il pulsante rosso **Scarica il motore CAD**, con il suo peso. Fino ad allora quei modelli mostrano un cubo con una freccia di scaricamento, e da un telefono o da un server non viene letto niente per fare la loro miniatura. Appena è scaricato, le miniature e il modello aperto nel visore compaiono da soli.
- **Motore PDF**: in alto a destra nella barra dei menu compare il pulsante rosso **Scarica il motore PDF**, con il suo peso; lo propone anche il visore, quando apri un PDF. Fino ad allora, nella griglia, i documenti PDF mostrano un simbolo rosso **PDF** con una freccia di scaricamento. Appena è scaricato, le miniature e il PDF aperto nel visore compaiono da soli.
- **Motore OCR**: lo elenca la finestra di **Riconosci il testo…** e di **Copia il testo**, con il suo peso e quello delle lingue spuntate; **Scarica** li scarica tutti insieme. Si scarica anche da **Opzioni > OCR** (vedi [Riconoscere il testo (OCR)](ocr.md)).
- **Formati aggiuntivi** (Windows): su un file che ne ha bisogno il visore mostra **Scarica i formati aggiuntivi**, con il loro peso, e in alto a destra nella barra dei menu compare un pulsante rosso con le stesse parole finché la cartella aperta contiene file che solo loro aprono, o dopo che Salva di un PSD ruotato ha detto che mancano. Fino ad allora quei file mostrano nella griglia un'immagine con una freccia di scaricamento, e da un telefono o da un server non viene letto niente per fare la loro miniatura. Se un'immagine di un formato comune (JPEG, PNG, PSD) è rovinata e non si apre, EyeCanSee mostra l'errore come sempre. Sotto c'è il pulsante per scaricare i formati aggiuntivi, come ultimo tentativo. Appena sono scaricati, le miniature e l'immagine aperta nel visore compaiono da sole. Un file che ancora non si apre dice allora il perché.

Passando sopra un pulsante rosso si legge che cos'è il componente e quanto pesa.

Se chiudi EyeCanSee (la ✕ della finestra) mentre scarica un componente, prima chiede. **Continua lo scaricamento** (evidenziato, anche **Esc**) lo lascia andare avanti. **Chiudi EyeCanSee** ferma lo scaricamento e chiude subito.

## Al primo avvio e nelle opzioni

La prima volta che EyeCanSee si avvia, la prima pagina è quella in cui scegli la lingua e i colori. Su Windows la pagina dopo chiede se vuoi un'icona di EyeCanSee sul desktop: scegli **Sì**, che la crea subito, oppure **No**, che toglie anche l'icona appena creata con **Sì**, e poi **Avanti**. Se premi **Avanti** prima di rispondere, la pagina resta e dice **Scegli Sì o No.** Poi una pagina elenca i componenti, una scheda ciascuno, con a cosa serve e quanto pesa. Niente è spuntato: fai clic sulle schede di quelli che vuoi e premi **Scarica**, oppure lasciali e vai avanti. Quando questa è l'ultima pagina, il pulsante che chiude la finestra è **Salta**, oppure **Fine** dopo **Scarica**. Se avvii EyeCanSee la prima volta aprendo una foto, la finestra aspetta: compare la prima volta che torni alla griglia, mai sopra la foto.

Dopo i componenti può esserci un'altra pagina, **App predefinita**:

- Su Windows, nella copia dell'installer e in quella del Microsoft Store, **Rendi EyeCanSee predefinito…** apre la pagina di EyeCanSee nelle App predefinite di Windows (vedi [Opzioni](options.md)). Con il motore PDF spuntato o già scaricato, la pagina ricorda di scegliere lì anche .pdf.
- Su Linux la pagina c'è solo con il motore PDF spuntato o già scaricato, e solo se i PDF non si aprono già con EyeCanSee. Spunta **Apri i documenti PDF con EyeCanSee** e premi **Fine** nell'ultima pagina: da quel momento il doppio clic su un PDF apre EyeCanSee. La casella all'inizio è spenta, e la scelta vale solo quando il motore PDF è scaricato: se lo scaricamento non riesce, se chiudi EyeCanSee prima che finisca, o se esci con **Salta** o con **Esc**, i PDF continuano ad aprirsi col programma di prima.

L'ultima pagina, **Mi dici che lo usi?**, chiede se contare questa copia tra quelle in uso (vedi [Aggiornamenti](updates.md)). La casella è spenta: lasciarla così, **Salta** ed **Esc** vogliono dire no. Viene chiesto una volta sola.

Se chiudi la finestra mentre alcune schede sono spuntate ma non scaricate, da qualunque pagina, EyeCanSee prima chiede: **Scarica e chiudi**, **Chiudi senza scaricare**, oppure **Indietro** per tornare alla pagina in cui eri. **Scarica e chiudi** li scarica nella finestra, ognuno con la sua barra, e chiude la finestra da solo quando sono arrivati tutti. Uno scaricamento che non riesce dice il perché nella sua scheda, che resta spuntata: premi **Scarica** per riprovare, oppure chiudi la finestra. Ogni scaricamento mostra l'avanzamento nella sua scheda e continua anche a finestra chiusa: se poi non riesce, lo dice un messaggio in basso, e puoi riprovare da **Strumenti > Opzioni… > Componenti aggiuntivi**. Un componente già presente su questo computer ha un segno verde.

Dopo un aggiornamento la finestra torna da sola quando la versione nuova di EyeCanSee porta un componente nuovo, o una versione più nuova di un componente che hai scaricato e usi. Mostra solo quelli e dice perché si è aperta. Il suo pulsante è **Aggiorna** invece di **Scarica** quando propone solo versioni più nuove. Dopo **Salta** non viene più chiesto per quella versione. Quando spunti il motore PDF ed è nuovo, segue la pagina **App predefinita**, come al primo avvio. Torna anche una volta per **Mi dici che lo usi?**, se non l'hai ancora vista. Se avvii EyeCanSee aprendo una foto, la finestra aspetta: compare la prima volta che torni alla griglia, mai sopra la foto.

La stessa lista è sempre in **Strumenti > Opzioni… > Componenti aggiuntivi**, con **Scarica** o **Aggiorna** su ogni componente, e **Annulla** mentre scarica (vedi [Opzioni](options.md)). Ognuno mostra la sua versione accanto al nome: **Motore video 1.1**, **FFmpeg 9.1**, **Motore CAD 2.0**, **Motore PDF 1.2**, **Motore OCR 1.0** e, su Windows, **Formati aggiuntivi 1.1**.

## Dove vanno

Ogni componente viene dalle release di EyeCanSee su GitHub. La sua impronta SHA-256 è scritta dentro il programma, quindi un file diverso viene rifiutato, e non viene tenuto niente se lo scaricamento non è completo e controllato. I componenti vanno nella cartella dei dati dell'app:

- Linux: `~/.local/share/eyecansee/components`
- Flatpak: `~/.var/app/<id dell'applicazione>/data/eyecansee/components`
- Windows: `%LOCALAPPDATA%\eyecansee\components` (la copia del Microsoft Store ha una cartella sua, `components-store`)

Le lingue del motore OCR vengono dalle stesse release e vanno lì dentro, in `tessdata`. Le loro impronte SHA-256 sono in un elenco firmato: anche qui un file diverso viene rifiutato.

## Da sapere

- Quali libmpv e FFmpeg usare, quelli del sistema o quelli scaricati, si sceglie in **Strumenti > Opzioni… > Video** (vedi [Opzioni](options.md)). La modifica vale dal prossimo avvio di EyeCanSee.
- Quando una versione nuova di EyeCanSee ha bisogno di un componente più nuovo, lo chiede di nuovo: i pulsanti dicono allora **Aggiorna il motore video**, **Aggiorna il motore CAD**, **Aggiorna il motore PDF**, **Aggiorna i formati aggiuntivi** o **Aggiorna FFmpeg**, e quello vecchio viene tolto quando il nuovo è arrivato.
- Su Windows, disinstallando EyeCanSee si tolgono anche i componenti scaricati.
- Per togliere un componente, chiudi EyeCanSee ed elimina la sua cartella: viene proposto di nuovo quando serve.
