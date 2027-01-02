# Convertire e ridimensionare le immagini

Converte tante immagini insieme: in un altro formato, più piccole o più grandi, ruotate o riflesse, nella stessa cartella, in una sottocartella o in un'altra cartella, anche su un altro dispositivo. Gli originali non cambiano: i file nuovi vanno accanto a loro o dove scegli tu.

Converti lavora sui file selezionati nella griglia, così come sono sul disco, tutti con le stesse regolazioni. Per una sola immagine, così come la vedi nel visore o nell'editor, col nome che scegli, c'è [Salva come](save-as.md).

I video passano dalla stessa finestra: vedi [Convertire i video](convert-video.md).

## Avviare la conversione

1. Nella griglia seleziona le immagini (vedi [Selezionare i file](selection.md)). Se non hai selezionato niente, vale l'immagine su cui sta il cursore.
2. Fai clic su ![Converti…](icon://scaling) nella barra strumenti, oppure scegli **Strumenti > Converti…** (**Ctrl + B**), oppure fai clic destro su uno dei file selezionati e scegli **Converti…**. La finestra si apre sul formato, con le dimensioni **Invariate** e senza rotazione né riflessione; **Ridimensiona > Personalizzata…** la apre sulle dimensioni (vedi più sotto).
3. Fai le tue scelte nella finestra e premi **Converti**. Ogni parte ha il suo riquadro: **Formato**, **Rotazione e riflessioni**, **Dimensioni**, **Dove**, e uno per i video o per i file audio quando ce ne sono.

La finestra lavora su foto, video e file audio (vedi [Convertire i video](convert-video.md)). Gli altri file selezionati (modelli 3D, disegni CAD) restano fuori: la finestra dice quanti sono, il riepilogo finale quali. Non funziona dal visore, e si fa una conversione alla volta.

![Convertire e ridimensionare le immagini](../img/convert.webp)

## Ridimensionare con un clic

Per fare solo delle copie più piccole delle foto, senza la finestra: fai clic destro sui file selezionati, oppure apri **Strumenti**, e scegli **Ridimensiona** e una delle sue misure: **Piccola (lato lungo 1280 px)**, **Media (lato lungo 1920 px)**, **Grande (lato lungo 2560 px)** o **Metà (50%)**. Le misure le puoi cambiare in **Strumenti > Opzioni… > Ridimensiona** (vedi [Opzioni](options.md)).

Il lavoro parte subito su tutte le immagini scelte, con lo stesso riquadro e **Annulla** descritti più sotto e il riepilogo finale. Le copie vanno accanto agli originali, nel loro formato e con i loro metadati (una foto **Ultra HDR** resta Ultra HDR), con la misura nel nome: `foto (1920 px).jpg`, `foto (50%).jpg`. Un nome già presente prende " (2)". Per le immagini che hanno già quella misura, o sono più piccole (non vengono mai ingrandite), non si fa nessuna copia, e il messaggio le elenca: così ridimensionare di nuovo una copia non crea `foto (1920 px) (1920 px).jpg`. Quelle in un formato che Salva non sa scrivere (HEIC, RAW…) restano fuori, e il messaggio dice perché. Restano fuori anche video, modelli 3D, disegni CAD e file audio, e il messaggio li elenca: se tra i file scelti ce ne sono, **Ridimensiona** è segnata con **\***; se non c'è nessuna immagine, è grigia.

**Ridimensiona > Personalizzata…** apre questa finestra sulle immagini, sulla rotazione e sulle dimensioni. Qui la finestra si chiama **Ridimensiona** e il suo pulsante è **Ridimensiona**; il formato è **Uguale all'originale** e le copie vanno accanto agli originali. Riparte dalla misura e dalla rotazione dell'ultima Personalizzata… (i valori predefiniti sono **Lato lungo** 1920 px, senza rotazione); **Converti…** invece riparte sempre da **Invariate**, senza rotazione né riflessione. Come con le misure qui sopra, le copie delle immagini davvero ridimensionate hanno la misura nel nome (quelle solo ruotate o riflesse dicono cosa è stato fatto), in qualunque formato e dovunque vadano:

| Dimensioni | Nome della copia |
|---|---|
| Lato lungo, Lato corto, Larghezza o Altezza di 600 px | `foto (600 px).jpg` |
| Entro 800 × 600 | `foto (800x600).jpg` |
| Percentuale dell'originale, 50 | `foto (50%).jpg` |
| Misura esatta 800 × 600, tagliata o deformata | `foto (800x600).jpg` |
| Invariate, ruotata (riflessa o no) | `foto (ruotata).jpg` |
| Invariate, solo riflessa | `foto (riflessa).jpg` |

Con una misura e una rotazione, il nome dice solo la misura. Un'immagine lasciata alla sua misura (già più piccola di quella chiesta, non ingrandita) tiene il suo nome: in un altro formato cambia solo l'estensione, `foto.png`. Un nome già presente prende " (2)" dopo: `foto (600 px) (2).jpg`, `foto (ruotata) (2).jpg`.

## Formato

- **Uguale all'originale**: ogni immagine resta nel suo formato (un JPEG resta JPEG, con la qualità che aveva). Le immagini in un formato che Salva non sa scrivere (HEIC, RAW…) restano fuori.
- Uno dei formati di [Salva come](save-as.md), nello stesso ordine, anche HEIC quando FFmpeg sa scriverla. Le sue opzioni sono sotto **Opzioni JPEG** (con il nome del formato scelto): fai clic sul titolo per aprirle. Lì c'è anche **Metadati**: tutti, tutti tranne il luogo, o nessuno tranne il profilo colore, come in [Salva come](save-as.md).
- **PDF** crea un PDF per ogni immagine, o uno solo per tutte (vedi "Un solo PDF" più sotto).
- Le foto **Ultra HDR** dei telefoni restano HDR solo in JPEG. Se tra i file ci sono dei JPEG e scegli un altro formato, la finestra ti avvisa.

## Un solo PDF

Per mettere più immagini in un PDF, una per pagina:

1. Seleziona le immagini nella griglia. Vanno nel PDF nell'ordine della griglia, in qualunque ordine tu le selezioni: per cambiarlo, prima ordina la griglia (vedi [La griglia](grid.md)).
2. In **Converti…** scegli il formato **PDF** e spunta **Tutte in un solo PDF** (all'inizio non è spuntata; c'è quando le immagini sono più di una).
3. **Nome del PDF** è il nome della cartella: cambialo se vuoi. ".pdf" si aggiunge da solo.
4. Scegli la pagina e la qualità sotto **Opzioni PDF**, come in [Salva come](save-as.md), poi dove va il PDF, e fai clic su **Converti**.

Da sapere:

- Un **TIFF con più pagine** mette nel PDF tutte le sue pagine, una dopo l'altra. Se una non si legge non entra niente di quel TIFF, e il riepilogo dice quale pagina è.
- Un'immagine che non si legge, o animata, resta fuori: il PDF si fa con le altre, e il riepilogo dice quali mancano.
- I video e i file audio scelti insieme alle immagini non entrano nel PDF: ognuno viene convertito in un file suo. I PDF scelti insieme restano fuori, e il riepilogo li elenca.
- Il PDF si scrive alla fine, quando tutte le sue pagine sono pronte: se annulli, o se prima di allora scolleghi il telefono o il disco con le immagini, non c'è nessun PDF.
- Il PDF può arrivare a 1 GB. Se risulta più grande non viene creato, e il riepilogo lo dice: scegli meno immagini, dimensioni più piccole o una qualità più bassa.

## Rotazione e riflessioni

Questa parte è chiusa quando si apre la finestra, e la sua riga dice cosa è scelto: **Nessuna rotazione**, oppure per esempio **Rifletti orizzontalmente, 90° in senso orario**. Fai clic sulla riga per aprirla, e di nuovo per chiuderla.

- **Nessuna rotazione**, **90° in senso orario**, **180°** o **90° in senso antiorario**.
- **Rifletti orizzontalmente** e **Rifletti verticalmente**. Con anche una rotazione, prima si riflette e poi si ruota.
- Le foto JPEG solo ruotate, nel loro formato, vengono ruotate senza perdere qualità quando le loro dimensioni lo permettono, come fa Salva.

## Dimensioni

Scegli il tipo di misura dall'elenco; accanto ci sono i numeri da scrivere per quel tipo, se ne ha.

- **Invariate**.
- **Percentuale dell'originale** (50 % come valore predefinito).
- **Entro** un riquadro di pixel (1920 × 1080 come valore predefinito): ogni immagine diventa grande quanto entra nel riquadro, con le sue proporzioni, dopo la rotazione.
- **Lato lungo**, **Lato corto**, **Larghezza** o **Altezza** di tanti pixel, con le proporzioni: un lato lungo di 1920 porta le foto orizzontali e quelle verticali a 1920 pixel sul loro lato più lungo.
- **Misura esatta, tagliata al centro**: esattamente la misura scritta; ciò che non entra nelle proporzioni viene tagliato in parti uguali dai due lati. Un'immagine ritagliata conserva i metadati elencati in [Salvare un'immagine modificata](editor-save.md).
- **Misura esatta, deformata**: esattamente la misura scritta, con l'immagine allungata o schiacciata.
- Se tra i file selezionati ci sono dei video, si possono scegliere solo **Invariate**, **Percentuale dell'originale** ed **Entro**: le altre misure valgono solo per le immagini, e nell'elenco sono grigie.
- **Ingrandisci anche i file più piccoli**, che compare quando è scelta una misura: spenta in modo predefinito, così le immagini già più piccole della misura chiesta restano come sono (con una misura esatta, nessun lato diventa più grande di quello dell'originale). Con il formato **Uguale all'originale**, per un'immagine che verrebbe uguale all'originale non si fa nessuna copia, e il messaggio la elenca.
- **Filtro**, che compare anche lui quando è scelta una misura, per le immagini: dice come si calcolano i pixel nuovi. Si sceglie tra **Lanczos** (il più nitido, quello predefinito), **Catmull-Rom**, **Gaussiano** (morbido), **Bilineare** (veloce), **Pixel più vicino** (tiene i bordi netti della pixel art).

Quando non cambierebbe niente (stesso formato, stesse dimensioni, nessuna rotazione), **Converti** (o **Ridimensiona**) resta spento e una riga rossa lo dice: le immagini perderebbero solo qualità.

## Dove

- **Accanto agli originali**.
- **Nella sottocartella**, col nome che scrivi ("convertite" come nome predefinito). Se non c'è viene creata, e viene tolta di nuovo se non ci è stato salvato niente (lavoro annullato subito, o nessun file che si potesse convertire).
- **In un'altra cartella, anche su un altro dispositivo**: scrivi una cartella o un indirizzo come nella barra degli indirizzi (`mtp://…` per un telefono, `sftp://…` per un server), oppure premi **Sfoglia…**; il campo e il pulsante compaiono quando scegli questa voce. La finestra di scelta mostra a sinistra la cartella home, i dischi, i telefoni collegati e i server salvati: fai clic su una cartella per entrarci, poi **Usa questa cartella**. Un server salvato si apre nella cartella da cui parte, come nella griglia. ![Nuova cartella](icon://folder-plus) accanto all'indirizzo crea lì una cartella nuova: una piccola finestra ne chiede il nome, come **Nuova cartella** nella griglia ("Nuova cartella" già scritto e selezionato); scrivi quello che vuoi, poi **Invio** o **Crea**. La finestra di scelta entra poi nella cartella nuova. Se la cartella è condivisa e non ha ancora risposto, il lavoro parte quando risponde.

Un nome già presente prende " (2)": nessun file viene mai sovrascritto. Così puoi, per esempio, convertire le foto del telefono direttamente in una cartella del computer.

La finestra ricorda le scelte che confermi finché EyeCanSee resta aperto. **Annulla** (o **Esc**) dimentica quelle fatte da quando si è aperta: la volta dopo si riapre com'era prima.

## Mentre lavora

Un riquadro in basso a destra mostra quanti file sono pronti, una barra e il file in lavorazione, con **Annulla**. Intanto puoi continuare a usare EyeCanSee. Annulla ferma il lavoro appena può: l'immagine in corso non viene salvata, quelle già fatte restano. Su un telefono, prima finisce l'immagine che sta inviando.

Se chiudi EyeCanSee (la ✕ della finestra) mentre lavora, prima chiede. **Continua la conversione** (evidenziato, anche **Esc**) lascia andare avanti il lavoro. **Chiudi EyeCanSee** lo annulla come **Annulla**: i file già finiti restano, nessun file resta a metà, ed EyeCanSee si chiude appena il lavoro si è fermato. Mentre fa un solo PDF di tutte le immagini, il PDF non viene creato. Per i video vedi [Convertire i video](convert-video.md).

Il file nuovo prende il suo nome solo quando è completo. Se EyeCanSee viene chiuso a forza prima, resta solo un file nascosto, ed EyeCanSee lo toglie da solo al prossimo avvio (vedi [Copiare e spostare](copy-move.md)). Sui server FTP e nelle cartelle aperte tramite gvfs può restare mezzo file con il suo nome.

Alla fine un riepilogo, con il nome del comando come titolo (o ciò che si è fermato, per esempio **Conversione interrotta** o **Ridimensionamento interrotto**, se il telefono o il disco è stato scollegato, o il telefono ha smesso di rispondere) e il triangolo di avviso se qualcosa è rimasto fuori, dice:

- con **Tutte in un solo PDF**, quante immagini ci sono dentro, quante pagine ha quando sono di più (un TIFF con più pagine), come si chiama e dov'è, o perché non è stato creato;
- quanti file sono stati salvati e in quale cartella (il nome); quanti sono stati salvati in JPEG senza una parte dei loro metadati (EXIF, XMP, IPTC o il profilo colore, ICC) troppo grande per starci, ciascuno elencato in un gruppo con quella parte tra parentesi; quanti non sono stati fatti, se hai fermato il lavoro o se il telefono o il disco è stato scollegato (un numero zero non compare);
- per i TIFF con più pagine, quante pagine sono state salvate ognuna in un file suo, e quali non è stato possibile salvare, con il motivo: il numero dei file è sempre quello degli originali;
- quanto tempo ci è voluto e, se sono stati salvati dei file, il loro peso su disco prima e dopo, con la percentuale;
- i file rimasti fuori, contati e divisi per motivo (un altro tipo di file, un formato che EyeCanSee non sa scrivere, già di quella misura, animati, troppo grandi per la memoria di questo computer, FFmpeg mancante, un errore), ogni gruppo con i nomi dei suoi file, in ordine. Un gruppo di più di cinque file è chiuso: fai clic sulla sua riga per aprirlo. Se il riepilogo è lungo, scorre; il titolo e i pulsanti restano fermi. ![Copia il messaggio](icon://copy) a destra dei pulsanti copia il riepilogo con il percorso intero della cartella e tutti i file rimasti fuori, anche quelli dei gruppi chiusi.
- dopo questi, per **Copia senza audio**, le copie salvate senza l'anteprima della videocamera, che non si è potuta scrivere (vedi [Convertire i video](convert-video.md)).

**Apri la cartella** mostra le miniature della cartella in cui sono andati i file, su questo computer, su un telefono o su un server; c'è solo se qualcosa è stato salvato in un'altra cartella, non in quella che stai guardando, ed è grigio mentre una pagina (l'editor, Salva come, il carosello o i duplicati) copre le miniature. **Chiudi**, **Invio** o **Esc** chiudono il riepilogo.

Quando una copia o uno spostamento finisce mentre questo riepilogo è aperto, o finisce con qualcosa da dire mentre il lavoro va avanti, il resoconto è uno solo, **Lavori finiti**, con una parte per ogni lavoro, nell'ordine in cui sono finiti: **Invio** o **Esc** lo chiudono tutto. Il suo **Apri la cartella** mostra la cartella della conversione; se la conversione non ne ha, quella di una copia andata in una cartella che non è sullo schermo. Un messaggio che arriva mentre un altro è aperto aspetta che si chiuda.

## Da sapere

- Le immagini animate restano fuori: il file nuovo terrebbe solo la prima immagine.
- Un **TIFF con più pagine** salvato come TIFF, o solo ridimensionato o girato, dà un file con tutte le sue pagine, ognuna con i suoi metadati; se viene solo girato, niente viene compresso di nuovo. Ridimensionando secondo un lato, le pagine che ci stanno già restano com'erano. Se una pagina non si legge il nuovo TIFF non viene creato, e il riepilogo dice quale pagina è.
- Salvato come **PDF** dà anche lui un file con tutte le sue pagine, o nessuno se una pagina non si legge.
- In un altro formato ogni pagina dà un file suo, con il numero nel nome: "scan.tif" dà "scan (pagina 1).jpg", "scan (pagina 2).jpg" e così via. Una pagina che non si legge è elencata nel riepilogo, e le altre vengono salvate. Se fermi il lavoro a metà, le pagine già salvate restano.
- Un'immagine che, letta tutta o mentre viene ridimensionata, chiederebbe più di metà della memoria del computer (per esempio un HEIC, un TIFF a 16 bit o un JPEG XL di centinaia di megapixel, su un computer da 8 GB) resta fuori, senza domande: il riepilogo la elenca. Non resta fuori un'immagine che hai scelto di aprire comunque da quando EyeCanSee è partito (nel visore, nell'editor, in Salva come o salvando una rotazione), né un JPEG solo ruotato o riflesso senza perdere qualità, che non viene decodificato. Di un file più grande di 32 MB si legge solo l'inizio, quando lì sono scritte le dimensioni dell'immagine.
- Una foto in movimento del telefono tiene il suo video solo se viene soltanto ruotata e resta JPEG; altrimenti il file nuovo contiene solo la foto, e il video resta nell'originale.
- Funziona su tutte le sorgenti: computer, dischi, telefoni e server.
- Nella finestra **Invio** avvia la conversione (quando non stai scrivendo in un campo) ed **Esc** annulla.
