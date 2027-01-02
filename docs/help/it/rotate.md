# Ruotare e riflettere

Una foto scattata di traverso si può raddrizzare, e un'immagine si può riflettere come in uno specchio. Nel visore vedi prima la modifica e la salvi quando vuoi; nella griglia la modifica viene salvata subito, anche su tante foto insieme.

## I comandi

Sono nel menu **Immagine**, e nel menu del clic destro sotto **Trasforma**:

- ![Rifletti orizzontalmente](icon://square-split-horizontal) **Rifletti orizzontalmente** e ![Rifletti verticalmente](icon://square-split-vertical) **Rifletti verticalmente**;
- **Ruota di 90° in senso orario** (**Ctrl + R**), ![Ruota di 90° in senso orario](icon://rotate-cw-square) nella barra strumenti;
- **Ruota di 90° in senso antiorario** (**Ctrl + Maiusc + R**), ![Ruota di 90° in senso antiorario](icon://rotate-ccw-square) nella barra strumenti;
- **Ruota di 180°**.

Funzionano sulle foto, e le tre rotazioni anche sui video (vedi sotto); su modelli 3D e disegni CAD sono grigi. Per ruotare una foto di un angolo qualsiasi, per esempio per raddrizzare un orizzonte, usa **Immagine > Ruota e ritaglia…**: vedi [Ruotare e ritagliare](editor-crop.md).

## Nel visore

1. Apri la foto e ruotala o riflettila: vedi subito il risultato, e la barra di stato dice **Modificata, non salvata**.
2. **File > Salva** (**Ctrl + S**) la salva sopra l'originale, dopo aver chiesto conferma. **File > Salva come…** (**Ctrl + Maiusc + S**) salva un file nuovo nel formato che scegli, e lascia l'originale com'è (vedi [Salva come](save-as.md)).

**Ctrl + Z** annulla l'ultima rotazione o riflessione non ancora salvata, **Ctrl + Y** (o **Ctrl + Maiusc + Z**) la rifà. Quando la foto torna com'è sul disco, non è più segnata come modificata.

Un **TIFF con più pagine** si ruota una pagina alla volta: la rotazione è della pagina mostrata, e **Salva** cambia solo quella; le altre pagine restano nel file come sono. Anche se passi a un'altra pagina del file con una rotazione non salvata, EyeCanSee chiede prima, allo stesso modo. Se nel frattempo un altro programma ha cambiato le pagine del file, Salva non scrive niente e lo dice.

Se lasci la foto senza salvare (un'altra foto, ritorno alla griglia, il carosello, un segnalibro, un indirizzo scritto nella barra o aperto dal file manager, chiusura di EyeCanSee), EyeCanSee chiede prima: **Salva**, **Salva come…**, **Non salvare**, oppure **Annulla** per restare sulla foto. La finestra dice dove va l'originale, di solito nel cestino, e **Salva** salva subito, poi fa ciò che avevi chiesto. Chiede ancora una conferma solo se l'originale verrebbe eliminato definitivamente, se la foto perde un po' di qualità o se un PSD verrebbe appiattito. Finché la foto non è salvata resti lì; se il salvataggio non riesce, sei ancora sulla foto con le modifiche. Se cambi l'ordinamento o rinomini la foto non la lasci: il visore resta sulla foto, con le sue modifiche.

Salva prima di uscire dalla sessione o di spegnere il computer. Su GNOME la finestra che chiede conferma nomina EyeCanSee, con **Modifiche non salvate**: scegli **Annulla** lì e salva; se vai avanti, le modifiche si perdono (la foto resta com'era). KDE con X11 chiude EyeCanSee senza lasciargli il tempo di chiedere, e una modifica non salvata si perde. Su KDE Plasma, se rispondi **Annulla** per restare sulla foto, annulla l'uscita anche in Plasma: altrimenti dopo due minuti chiude EyeCanSee.

Se il salvataggio è lungo (su un telefono o un server), non devi aspettare: Esc, le frecce o qualsiasi altra cosa lasciano subito la foto, e il salvataggio va avanti da solo, solo su quella foto, anche se apri un altro posto. Se EyeCanSee deve ancora chiederti qualcosa su quella foto, la finestra si apre dove sei in quel momento; lì **Annulla** lascia l'originale com'è, e la rotazione va persa. Finché il salvataggio non finisce non puoi ruotare di nuovo, eliminare, rinominare, spostare o sostituire incollando quella foto, né eliminare, rinominare o spostare la cartella in cui si trova: EyeCanSee ti dice di riprovare quando il salvataggio finisce. Se la scegli insieme ad altre, resta fuori solo lei e le altre vanno avanti. Se EyeCanSee si accorge che nel frattempo la foto è cambiata o sparita, non scrive niente e te lo dice. Se intanto chiudi EyeCanSee (la ✕ della finestra), prima te lo chiede. **Continua il salvataggio** (evidenziato, anche **Esc**) lascia tutto com'è. Se il salvataggio riesce prima che tu risponda, EyeCanSee si chiude da solo. **Chiudi EyeCanSee** annulla un salvataggio che non ha ancora cominciato a scrivere, e l'originale resta com'è; una foto che si sta già scrivendo viene finita, poi EyeCanSee si chiude. Se quel salvataggio non riesce, EyeCanSee resta aperto e dice perché. Se il salvataggio non finisce mai, fai di nuovo clic sulla ✕: **Continua ad aspettare** (evidenziato, anche **Esc**) lascia tutto com'è; **Chiudi lo stesso** chiude subito, e le modifiche non ancora salvate possono andare perse. Verso un telefono può volerci qualche secondo. Vale anche per **Ctrl + S**: se lasci la foto prima che si apra la domanda, la domanda si apre dove sei in quel momento.

Se EyeCanSee si chiude mentre scrive una foto su un disco di questo computer o su una chiavetta (per esempio se manca la corrente), la prossima volta che apri la sua cartella un messaggio con il triangolo di avviso in fondo alla finestra dice che la foto è com'era prima. Lo dice una volta sola, e solo quando EyeCanSee ne è sicuro.

## Nella griglia

Seleziona una o più foto e scegli una rotazione o una riflessione dal menu **Immagine**, dalla barra strumenti o dal menu del clic destro, oppure premi **Ctrl + R** o **Ctrl + Maiusc + R**. Una finestra dice quante foto verranno salvate sopra gli originali e dove vanno gli originali; **Salva** lo fa, **Annulla** (o **Esc**) non fa niente. Qui **Invio** non conferma, così non si sovrascrivono tante foto per sbaglio. Poi le miniature vengono rifatte, e un messaggio con il titolo di ciò che è stato fatto (per esempio **Immagini ruotate**, o **Salvataggio interrotto** se il telefono è stato scollegato o ha smesso di rispondere) dice quante foto sono state salvate. Se alcune sono state saltate, le nomina: le prime dieci, poi quante altre; ![Copia il messaggio](icon://copy) copia il messaggio con tutti i nomi.

Le immagini in un formato che Salva non riscrive (HEIC, RAW…) vengono saltate, e la finestra dice quante sono. Vengono saltati anche i file animati e le foto con una mappa di profondità (i ritratti di alcuni telefoni), perché salvandoci sopra quelle parti andrebbero perse; le foto in movimento dei telefoni vengono ruotate insieme al loro video, e le foto Ultra HDR insieme al loro HDR. Un **TIFF con più pagine** viene ruotato con **tutte le sue pagine**: per ruotarne una sola, apri il file e vai a quella pagina. Viene esclusa anche una foto che si sta ancora salvando (per esempio dopo una rotazione appena fatta). Se si stanno salvando tutte, la finestra lo dice. Quando l'unica foto scelta non si può salvare sopra sé stessa, la finestra spiega perché e propone **Salva come…**, già ruotata.

## Video

Un video si ruota come una foto, nel visore o nella griglia, e si salva sopra l'originale allo stesso modo, con l'originale nel cestino. Nel visore gira subito, e **Ctrl + Z** e **Ctrl + Y** annullano e rifanno una rotazione non ancora salvata, come per una foto. Una volta salvato, resta dov'era: nello stesso punto, in pausa o in riproduzione come prima. Non perde qualità: cambia solo l'indicazione di come mostrarlo, quindi bastano pochi secondi e i metadati restano. Funziona su MP4, MOV, MKV e WebM, e richiede FFmpeg (vedi [Convertire i video](convert-video.md)): se EyeCanSee non ne ha uno da usare, o per un MKV o un WebM ha solo un FFmpeg più vecchio della 6.1, propone di scaricarlo quando salvi. Un video non si può riflettere così: per rifletterlo usa **Converti…**. Sugli altri video (AVI, MPEG…) rotazioni e riflessioni sono grigie (nel menu del clic destro, tutto il sottomenu **Trasforma**): per rifletterli o ruotarli usa **Converti…**. **Ruota e ritaglia…** e **Modifica immagine…** lavorano solo sulle immagini: su un video anche queste due voci sono grigie, e passandoci sopra col mouse si legge perché.

## Salvare sopra l'originale

- L'originale va dove lo manderebbe un'eliminazione, di solito il cestino, così puoi recuperarlo (su Windows con il Cestino spento, la cartella nascosta `.EyeCanSee-trash` accanto al file). Vedi [Eliminare e cestino](delete.md).
- Un JPEG viene ruotato senza perdere qualità quando larghezza e altezza sono multipli di 16 pixel; altrimenti viene risalvato con la qualità che aveva. Anche WebP, AVIF e GIF vengono risalvati, e possono perdere un po' di qualità. La conferma lo dice.
- Un TIFF non viene compresso di nuovo: cambia solo l'indicazione di come va girata l'immagine. Se ha più pagine le tiene tutte.
- I metadati (data, fotocamera, posizione) restano nel file.
- Le foto Ultra HDR dei telefoni tengono il loro HDR, e le foto in movimento il loro video, mostrato ruotato come la foto (il video non viene ricodificato).
- Un'immagine che per essere risalvata chiederebbe più di metà della memoria del computer (per esempio un HEIC, un TIFF a 16 bit o un PNG di centinaia di megapixel, o un TIFF con più pagine più grande di 2 GB, su un computer da 8 GB) non viene salvata subito: una finestra dice quanta memoria le serve e propone **Apri comunque** (il computer può allora rallentare molto, oppure il sistema può chiudere EyeCanSee); la scelta vale per quel file finché EyeCanSee resta aperto. Nella griglia un'immagine così viene lasciata fuori, e il messaggio alla fine la nomina. Per un JPEG ruotato senza perdere qualità EyeCanSee non lo chiede mai: non viene decodificato.
- In una cartella dove salvare sopra un file non è sicuro (per esempio una cartella di rete aperta dall'app File, o un telefono aperto tramite il collegamento del file manager), Salva spiega perché e propone **Salva come…**.
- Se un MKV o un WebM è rovinato e il file nuovo verrebbe più corto, **Salva** lascia l'originale com'è e lo dice.
