# Salva come

Salva un'immagine come file nuovo, nel formato e nella cartella che scegli: per esempio una foto HEIC del telefono come JPEG, o un PNG come WebP più leggero. Prima di salvare vedi esattamente come sarà il file nuovo e quanto pesa. L'originale non viene mai toccato.

Salva come lavora su **una** immagine, così come la vedi, con le modifiche non ancora salvate. Per tante immagini insieme, così come sono sul disco, c'è [Convertire e ridimensionare](convert.md).

## Aprire la pagina

- Nella griglia seleziona un'immagine e fai clic su ![Salva come…](icon://file-output) nella barra strumenti, oppure premi **Ctrl + Maiusc + S**, oppure scegli **File > Salva come…**, oppure fai clic destro sull'immagine e scegli **Salva come…**.
- Anche nel visore premi **Ctrl + Maiusc + S**, o usa le stesse voci di menu. Se nel visore hai ruotato o riflesso l'immagine, viene salvata così.
- Anche un modello 3D o un disegno CAD si possono salvare come immagine. Nel visore, così come si vedono: un modello di almeno 1920 pixel sul lato lungo, un disegno con il layout che stai guardando. Dalla griglia, un modello dalla sua vista iniziale a 1920 × 1440 pixel, e un disegno intero. Se sono selezionati anche altri file, **Salva come…** è segnato con **\*** e lavora sull'unica immagine, modello o disegno tra questi. **Ctrl + S** e **File > Salva** salvano sopra l'originale, cosa che un modello o un disegno non permettono: lì sono grigi, e passando col mouse su **Salva** compare cosa usare invece.
- Nel visore di un video, **Salva il fotogramma come…** (anche **Ctrl + Maiusc + S**) lo mette in pausa e apre questa pagina con il fotogramma mostrato: vedi [Riprodurre i video](video.md). Il fotogramma non ha un file suo, quindi il peso su disco e la percentuale non compaiono.
- Nell'editor, **Salva come…** apre questa pagina con l'immagine modificata (vedi [Salvare un'immagine modificata](editor-save.md)). Chiudendola senza salvare (**Annulla**, **Esc** o la ✕ della finestra) torni all'editor, con le modifiche.

![Salva come](../img/save-as.webp)

## Che cosa mostra la pagina

La pagina occupa tutta la finestra. L'immagine è grande a sinistra, divisa da una linea: a sinistra della linea c'è l'originale, a destra l'immagine convertita, nello stesso punto. Sotto l'immagine ci sono il formato, le dimensioni in pixel e il peso su disco dell'originale; quelli dell'immagine convertita stanno in alto a destra, nel riquadro **Convertita**, con il peso scritto in grande e la sua percentuale dell'originale. Le dimensioni in pixel dell'immagine convertita sono quelle del file che verrà scritto: scambiate dopo un quarto di giro nel visore, ridotte per un'icona. Un'immagine nuova dell'editor non ha ancora un file, quindi il suo peso su disco e la percentuale non compaiono.

La parte a destra della linea è il file vero: ogni volta che cambi un'opzione, EyeCanSee rifà il file e lo mostra. Mentre lavora, il peso dice "Calcolo della dimensione in corso…" e **Salva** aspetta: così il peso che vedi è sempre quello del file che otterrai. Per un PDF vedi l'immagine che va sulla pagina, senza i margini intorno.

Un'immagine riflessa o ruotata nel visore si vede così da tutte e due le parti della linea, perché le due corrispondano; sotto l'immagine resta il peso su disco dell'originale, con quello che ha fatto il visore, per esempio "ruotata di 90° in senso orario nel visore". Dopo un quarto di giro anche la misura scritta sotto l'immagine è quella dell'immagine ruotata, la stessa del riquadro **Convertita**: "4000 × 3000 pixel · ruotata di 90° in senso orario nel visore".

Trascina la linea, dal suo pomello o da un altro suo punto, per vedere più originale o più immagine convertita; un doppio clic la riporta a metà. Dalla tastiera raggiungila con **Tab** (viene dopo la casella **100%**): **←** e **→** la spostano un poco alla volta, con **Maiusc** di più, **Inizio** e **Fine** la portano ai bordi. Se per un formato non c'è l'anteprima, o la conversione non riesce, si vede l'originale intero, senza la linea.

Sotto il riquadro **Convertita** ci sono **Formato**, con i metadati, e le opzioni del formato scelto; in fondo **Dove**, con la cartella e il nome del file nuovo, poi **Salva** e **Annulla**. Cambiando formato, opzioni o nome, l'immagine, i campi e i pulsanti restano dove sono; in una finestra bassa le opzioni scorrono. Se qualcosa non riesce, il motivo compare sopra la parte bassa dell'immagine.

Spunta **100%** per vedere i pixel veri. Poi trascina l'immagine: l'originale e quella convertita si spostano insieme e la linea resta ferma, così porti un dettaglio sotto la linea e lo confronti.

## Salvare

1. Scegli il **Formato**: i più usati sono in cima all'elenco, gli altri sotto la riga, in ordine alfabetico. La pagina si apre sul formato dell'ultima immagine salvata da qui finché EyeCanSee resta aperto; la prima volta su JPEG. Il PDF non viene ricordato: dopo un PDF la pagina si apre sul formato che avevi usato prima. Un'immagine nuova dell'editor si apre sempre su PNG. Un'immagine troppo grande per quel formato (WebP tiene al massimo 16383 pixel per lato, JPEG 65500, GIF e TGA 65535) si apre su JPEG o PNG come la prima volta. Le opzioni del formato partono come descritto qui sotto.
2. Se vuoi, cambia le sue opzioni (vedi sotto).
3. Controlla la cartella in **Cartella**: all'inizio è quella dell'originale. Se il percorso è lungo si vedono le ultime cartelle; passandoci sopra col puntatore si vede tutto. Per salvare altrove fai clic su **Sfoglia…** e scegli un'altra cartella, anche su un altro dispositivo: un telefono, un disco o un server salvato, come in [Convertire e ridimensionare le immagini](convert.md). **Invio** o **Usa questa cartella** la sceglie, **Esc** o **Annulla** tiene la cartella che avevi. Finché una cartella condivisa non ha risposto, **Salva** la aspetta.
4. Controlla il nome in **Nome del file** e fai clic su **Salva**.

Se il nome è già preso in quella cartella, viene aggiunto " (2)" e la pagina lo dice prima che tu salvi. Se il nome viene preso mentre la pagina è aperta (da un altro programma, o da un altro computer su un server o in una cartella condivisa), il file nuovo prende comunque " (2)", e il file che c'è già resta com'è. Dopo il salvataggio la pagina si chiude.

Al nome che scrivi viene aggiunta l'estensione del formato, anche dopo un punto che fa parte del nome: con **JPEG** scelto, "Mare 12.30" diventa "Mare 12.30.jpg". Se il nome finisce con l'estensione di un altro formato immagine (per esempio "foto.png" con **JPEG** scelto), resta come l'hai scritto e la pagina lo dice sotto il nome. Puoi salvare lo stesso: il file prende il nome che hai scritto e il formato che hai scelto.

Se l'avevi aperta dal visore, il visore mostra poi il file nuovo, già ruotato o riflesso come l'avevi lasciato. Per mostrare un PDF gli serve il [motore PDF](components.md), e se non c'è ancora propone di scaricarlo; per salvare il PDF non serve. L'originale resta com'è sul disco: non è più segnato come modificato e la chiusura non chiede niente. Se hai salvato in un'altra cartella, il visore resta sull'originale, che torna a mostrarsi com'è sul disco, e un messaggio dice dov'è il file nuovo. Se chiudi la pagina senza salvare, o il salvataggio non riesce, il visore resta com'era, rotazioni comprese. Lo stesso vale se la apri dall'editor aperto dal visore: appena il file è salvato l'editor si chiude, e il visore fa come qui sopra.

**Annulla**, accanto a **Salva**, chiude la pagina senza salvare, come **Esc** o la ✕ della finestra: dall'editor torni all'editor, altrimenti dove l'avevi aperta. Mentre il file viene scritto è grigio.

Se chiudi EyeCanSee (la ✕ della finestra) mentre il file viene scritto, prima chiede, e la pagina resta aperta. **Continua il salvataggio** (evidenziato, anche **Esc**) lascia tutto com'è. Se il salvataggio riesce prima che tu risponda, EyeCanSee si chiude da solo. **Chiudi EyeCanSee** interrompe il salvataggio e si chiude: il file a metà viene tolto dalla cartella o dal server in cui andava, e l'originale resta com'è. Se il server non risponde, EyeCanSee si chiude lo stesso, entro 40 secondi, e il file a metà può restare lì. Un telefono deve invece ricevere il file intero: lì EyeCanSee si chiude appena il file è salvato. Se il salvataggio verso un telefono non finisce mai, fai di nuovo clic sulla ✕: **Continua ad aspettare** (evidenziato, anche **Esc**) lascia tutto com'è; **Chiudi lo stesso** chiude subito, e il file nuovo può restare a metà. Verso un telefono può volerci qualche secondo. Se la pagina è aperta dall'editor, l'editor chiede poi cosa fare delle modifiche non salvate.

Il file nuovo prende il suo nome solo quando è completo. Se EyeCanSee viene chiuso a forza prima, resta solo un file nascosto, ed EyeCanSee lo toglie da solo al prossimo avvio (vedi [Copiare e spostare](copy-move.md)). Sui server FTP e nelle cartelle aperte tramite gvfs può restare mezzo file con il suo nome.

## Formati e opzioni

| Formato | Opzioni |
|---|---|
| JPEG | Qualità, Dettaglio del colore, Progressivo, Compressione ottimizzata, Codifica aritmetica, JPEG senza perdita |
| PNG | Livello di compressione (da 0 a 9), Filtro |
| WebP | Con perdita (Qualità, Bordi dei colori più nitidi) o Senza perdita (Quasi senza perdita); Cura della compressione |
| AVIF | Qualità, Qualità della trasparenza (per le immagini con trasparenza), Velocità, 10 bit per colore, RGB dentro il file |
| HEIC | Qualità, 10 bit per colore |
| TIFF | Compressione (Nessuna, LZW, Deflate veloce, normale o massima, PackBits), Predittore orizzontale |
| PDF | Pagina (A4, A3, Letter, Grande come l'immagine); Con perdita (Qualità, Dettaglio del colore) o Senza perdita |
| GIF | Qualità della riduzione dei colori (al massimo 256 colori) |
| TGA | Compresso (RLE) |
| BMP, Farbfeld, ICO, OpenEXR, PNM, QOI, Radiance HDR | nessuna |

- Per un originale JPEG vengono proposti la sua qualità e il suo dettaglio del colore, letti dal file; altrimenti qualità 90 e dettaglio Un quarto (4:2:0).
- Un **PDF** ha l'immagine su una pagina girata come l'immagine, al centro, con margini di 1 cm e mai ingrandita; la pagina **Grande come l'immagine** non ha margini. Quanto è grande l'immagine sulla pagina è scritto in [Formati supportati](formats.md).
- Sotto le opzioni una riga dice quando il file nuovo tiene esattamente gli stessi pixel ("Senza perdita"), o quando ha 8 bit per colore e l'originale ne ha di più.
- Codifica aritmetica e JPEG senza perdita fanno file più piccoli o identici, ma molti programmi non li aprono.
- Le HEIC le scrive FFmpeg, con il suo codificatore HEVC (x265, o kvazaar, che scrive solo a 8 bit): EyeCanSee non ne ha uno suo, per i brevetti di HEVC. Quando sul computer non c'è un FFmpeg che sappia scriverle, l'elenco mostra **HEIC (serve FFmpeg)**, in grigio: se la scegli si apre **Serve FFmpeg**, dove **Scarica FFmpeg** lo scarica una volta sola (vedi [Componenti aggiuntivi](components.md)); appena c'è, HEIC viene scelta. Con **Sempre di sistema, qualunque versione sia** in **Strumenti > Opzioni… > Video**, e un FFmpeg di sistema che non sa scrivere HEVC, non si può scegliere; passandoci sopra si legge il perché. **10 bit per colore** è grigia quando quell'FFmpeg scrive solo a 8 bit.

## File con più pagine

Per un TIFF con più pagine qui si vede quella che stavi guardando nel visore, o la prima se apri Salva come dalla griglia. Il file nuovo può averle tutte o solo quella:

- Con il formato **TIFF** o **PDF** c'è una casella, **Tutte le pagine**, con il loro numero, già spuntata: il file nuovo ha tutte le pagine, ognuna salvata con le opzioni e i metadati che hai scelto; in un PDF ognuna sta su una pagina sua, girata come lei. La rotazione fatta nel visore vale solo per la pagina mostrata. Il peso a destra è quello della sola pagina mostrata, e la scritta lo dice: "Pagina 1 di 3: 200 KB su disco. Vengono salvate tutte."
- Senza la spunta, o con un altro formato, viene salvata solo la pagina mostrata, a piena qualità, e c'è scritto quale.
- Se una pagina non si legge, o chiede più memoria di quanta ne può usare un'immagine, non viene salvato nessun file, e c'è scritto quale pagina è: non esce mai un file con meno pagine senza dirtelo. Togli la spunta a **Tutte le pagine** per salvare la pagina mostrata.

Per avere un JPEG o un PNG di ogni pagina usa [Convertire e ridimensionare](convert.md). Dopo aver salvato tutte le pagine dal visore, il visore mostra il file nuovo dalla prima pagina.

## Metadati

**Metadati** dice quali metadati dell'originale restano nel file nuovo, e parte da **Tutti (EXIF, XMP, IPTC, profilo colore)**: la fotocamera, la data dello scatto, il luogo (GPS), autore, copyright, descrizioni, parole chiave, il profilo colore e la risoluzione (punti per pollice). Le altre due scelte servono per una copia da condividere:

- **Tutti tranne il luogo (senza posizione GPS)**: gli stessi senza il luogo dello scatto: la posizione GPS (con altitudine e direzione), e città, regione, paese e località scritti nell'XMP o nell'IPTC.
- **Nessuno (solo il profilo colore)**: solo il profilo colore, che serve all'immagine per mostrare i colori giusti.

Ogni volta che la pagina si apre, la scelta riparte da **Tutti**.

- Solo JPEG, PNG, WebP, AVIF, HEIC, TIFF e PDF possono contenere metadati. BMP contiene solo la risoluzione: con BMP al posto dell'elenco c'è una casella, **Mantieni i metadati (solo la risoluzione)**, che si può cambiare quando l'originale ha una risoluzione. Con un altro formato, o se l'originale non ne ha, è grigia; passandoci sopra si legge il perché.
- La **risoluzione** (per esempio i 600 dpi di una scansione) fa parte dei metadati: con **Nessuno** il file si salva senza, anche quando l'originale non ha altro.
- L'orientamento viene messo dritto, perché i pixel salvati sono già ruotati, e le dimensioni scritte dentro sono quelle dell'immagine nuova.
- Restano fuori: le piccole anteprime che le fotocamere mettono nel file e il video della foto in movimento, che il file nuovo non ha; le impostazioni di Lightroom e Camera Raw di un RAW, che EyeCanSee non usa quando lo sviluppa. Quelle delle altre foto restano, segnate come già applicate, anche con **Tutti tranne il luogo**; con **Nessuno** vanno via, come la nota del produttore.
- Una foto modificata nell'editor, o ritagliata da Converti, conserva i metadati elencati in [Salvare un'immagine modificata](editor-save.md).
- Un JPEG contiene al massimo 64 KB di EXIF e 64 KB di IPTC, e un XMP più grande solo se si può dividere: un EXIF troppo grande perde prima la miniatura dell'originale e poi, se serve, la nota del produttore, così la fotocamera, la data e il luogo restano. Ciò che non ci sta nemmeno così resta fuori, e una riga gialla sotto le opzioni dice quale parte.
- Una foto **Ultra HDR** del telefono resta HDR se la salvi in JPEG con i metadati, anche dall'editor: la sua parte HDR viene ruotata, ritagliata e coperta insieme alla foto. Anche senza il luogo resta HDR. In un altro formato, o con **Nessuno**, perde l'HDR, e la pagina te lo dice prima di salvare.
- Un'immagine **OpenEXR**, **Radiance HDR** o **PFM** conserva ciò che è più luminoso del bianco se la salvi in OpenEXR o Radiance HDR, anche ruotata. In un altro formato, o modificata nell'editor, ciò che è più luminoso del bianco viene reso meno luminoso, e la pagina te lo dice prima di salvare.

## Da sapere

- JPEG, Radiance HDR e un PDF con perdita non hanno la trasparenza: le parti trasparenti diventano bianche. La pagina lo dice.
- Un'icona (ICO) contiene al massimo 256 × 256 pixel: un'immagine più grande viene ridotta. La pagina lo dice.
- Un'immagine animata (GIF, WebP, APNG, AVIF) viene salvata come un'immagine sola: dal visore il fotogramma che si sta guardando, a piena qualità; dalla griglia il primo. Se il visore mostra solo il primo, come per un AVIF, viene salvato quello. La pagina lo dice.
- Un modello glTF che mette una sua parte più volte nella gerarchia, cosa che il formato non permette, mostra quella parte una volta sola: il file nuovo la contiene una volta sola, e la pagina lo dice.
- Un'immagine più lunga di 65500 pixel su un lato va in un PDF solo con **Senza perdita**: altrimenti la pagina dice che è troppo grande.
- Un PDF può arrivare a 1 GB. Se risulta più grande non viene creato, e la pagina lo dice: scegli una qualità più bassa, o salva meno pagine.
- Un'immagine che, letta tutta, chiederebbe più di metà della memoria del computer non viene aperta subito: una finestra dice quanta memoria le serve e propone **Apri comunque** (il computer può allora rallentare molto, oppure il sistema può chiudere EyeCanSee). La scelta vale per quel file finché EyeCanSee resta aperto. **Annulla** è la scelta predefinita (anche con **Invio** ed **Esc**) e chiude la pagina.
- Solo JPEG, PNG, WebP, AVIF, TIFF, BMP, GIF, QOI e i file PSD (appiattiti) si possono anche riscrivere sopra l'originale dopo una rotazione (vedi [Ruotare e riflettere](rotate.md)); gli altri formati solo da questa pagina.
- Per un PDF in cui il testo dell'immagine si seleziona e si cerca, usa **Strumenti > Riconosci il testo…** (vedi [Riconoscere il testo (OCR)](ocr.md)).
- La tabella di ogni formato con le sue opzioni è in [Formati supportati](formats.md).
