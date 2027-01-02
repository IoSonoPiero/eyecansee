# Salvare un'immagine modificata

L'editor non cambia mai l'originale se non lo chiedi. Il pulsante principale, **Salva copia**, scrive un file nuovo accanto all'originale. In **Strumenti > Opzioni… > Editor** (vedi [Opzioni](options.md)) puoi rendere pulsante principale **Sovrascrivi l'originale…** e far chiudere l'editor dopo il salvataggio.

## Salva copia

**Salva copia** (**Ctrl + S**) fa una copia accanto all'originale:

- Il nome è quello dell'originale con "(modificata)", per esempio `spiaggia (modificata).jpg`; "(modificata 2)" se quel nome è già preso.
- Il formato è quello dell'originale quando EyeCanSee sa scriverlo (JPEG, PNG, WebP, AVIF, TIFF, BMP, GIF, QOI). Altrimenti è un PNG se l'immagine ha trasparenza o viene da un file OpenEXR, Radiance HDR o PFM, e un JPEG negli altri casi (per esempio un HEIC, un RAW o un PSD).
- Prima di scrivere, una finestra mostra il nome della copia e cosa perde, se perde qualcosa: compressa di nuovo con una piccola perdita, 8 bit per colore invece di più, ciò che è più luminoso del bianco, reso meno luminoso, il video di una foto in movimento, una mappa di profondità, altri dati che un telefono mette dopo la foto, l'EXIF, l'XMP o l'IPTC troppo grandi per un JPEG. **Salva** la scrive; **Annulla** torna indietro.
- Nella stessa finestra, **Metadati** sceglie quali metadati dell'originale restano nella copia: **Tutti** (predefinito), **Tutti tranne il luogo** (senza posizione GPS, città, regione o paese: per una foto da condividere) o **Nessuno** (solo il profilo colore), come in [Salva come](save-as.md). La pagina ricorda la scelta per i salvataggi successivi, Sovrascrivi compreso, finché non si chiude. Una copia senza tutti i metadati viene sempre ricodificata, anche quando l'immagine è solo ruotata; una foto **Ultra HDR** resta HDR se salvata senza il luogo, ma non con **Nessuno**: la finestra lo dice. Se l'immagine ha un riquadro di copertura e la foto contiene il luogo dello scatto, una riga gialla sotto **Tutti** lo dice.

L'originale resta com'è. La pagina resta aperta, così puoi continuare; intanto il visore dietro la pagina, e il titolo della finestra, restano sull'immagine che stai modificando. Quando la chiudi, la griglia seleziona l'ultimo file salvato e il visore lo mostra: la copia, o l'originale se l'hai sovrascritto dopo la copia.

Nelle Opzioni, **Dopo il salvataggio** può chiudere la pagina appena il file è scritto (in modo predefinito **Resta nell'editor**). Con **Torna dov'eri** la griglia seleziona la copia se avevi aperto l'editor dalla griglia, il visore la mostra se l'avevi aperto dal visore; con **Torna alle miniature** torni sempre alle miniature con la copia selezionata. Vale anche per **Sovrascrivi l'originale…** e **Aggiorna copia**. Un salvataggio che non riesce lascia la pagina aperta, come sotto.

Se un salvataggio non riesce, un messaggio con il triangolo di avviso in fondo alla finestra dice perché in parole semplici (per esempio che la cartella è in sola lettura o il disco è pieno), e la pagina resta aperta con le modifiche. Nella cartella non resta niente scritto a metà: una copia nuova che non ci sta viene tolta, e una copia che si stava aggiornando resta com'era. Il messaggio sparisce quando chiudi la pagina, o prima con la sua ✕.

## Aggiorna copia

Dopo che la prima copia è stata scritta il pulsante diventa **Aggiorna copia**. Riscrive la stessa copia, sempre partendo dall'originale con tutte le modifiche, così niente viene compresso due volte. Se la copia è stata cancellata o un altro programma l'ha cambiata, ne fa una nuova e la barra di stato lo dice.

Un salvataggio che non riesce qui non cambia niente: il pulsante resta com'era e le modifiche sono ancora da salvare. Se prima non era stata scritta nessuna copia, il salvataggio successivo ne fa una nuova; se era stata scritta, aggiorna quella.

Il pulsante è spento quando non c'è niente di nuovo da salvare.

## Altri modi di salvare

La freccia ![Altri modi di salvare](icon://chevron-down) accanto a Salva copia ne ha altri due (con Sovrascrivi come pulsante principale, vedi sotto, ha **Salva copia** e **Salva come…**):

- ![Salva come…](icon://file-output) **Salva come…** (**Ctrl + Maiusc + S**): apre [Salva come](save-as.md) con il risultato, per scegliere nome, formato e cartella. L'editor aspetta sotto: appena il file è salvato, si chiude. Se avevi aperto l'editor dal visore, il visore passa poi al file nuovo; se hai salvato in un'altra cartella, resta sull'originale, non più segnato come modificato, e un messaggio dice dov'è il file nuovo. Se chiudi Salva come senza salvare (Annulla, Esc o la ✕ della finestra), anche dopo un salvataggio non riuscito, torni all'editor con le modifiche, ancora da salvare.
- ![Sovrascrivi l'originale…](icon://save) **Sovrascrivi l'originale…**: scrive l'immagine modificata sopra l'originale, dopo una domanda; la domanda dice cosa perde il file nuovo, come per la copia (per esempio il video di una foto in movimento). L'originale va nel cestino, anche quando nelle [Opzioni](options.md) è scelta l'eliminazione definitiva. Se non può andare in un cestino, non viene sovrascritto niente. La pagina resta aperta (a meno che nelle Opzioni **Dopo il salvataggio** dica di tornare indietro: allora si chiude, e le miniature lasciano selezionata l'immagine, o il visore la mostra, secondo la scelta); un secondo Sovrascrivi riparte dall'originale com'era all'apertura e sostituisce ciò che era stato scritto prima, così nel cestino c'è solo il vero originale. Vedi [Eliminare e cestino](delete.md).

Prima di scrivere sopra l'originale, EyeCanSee riguarda il file. Se è cambiato da quando l'hai aperto nell'editor, o dal tuo ultimo Sovrascrivi (un altro programma, o una rotazione salvata dalla griglia), non viene scritto niente e una finestra lo dice: le modifiche restano nell'editor, e **Salva come…** in quella finestra, o **Salva copia**, le mette in un file nuovo. L'originale resta com'è adesso. Vale anche su telefoni e server. Un file con lo stesso contenuto e solo la data nuova si salva come sempre. Un TIFF con più pagine ha le sue regole, più sotto.

Sovrascrivi è spento per un'immagine nuova, per un formato che EyeCanSee non riscrive (HEIC, RAW…), nei posti dove EyeCanSee non scrive mai sopra un file (una cartella aperta tramite il collegamento gvfs del file manager, una copia temporanea fatta da Windows) e finché l'originale stesso si sta ancora salvando (per esempio una rotazione salvata dal visore e ancora in invio a un telefono). Passandoci sopra dice perché.

In fondo allo stesso menu, ![Opzioni…](icon://settings) **Opzioni…** apre le [Opzioni](options.md) senza uscire dall'editor, per esempio per cambiare il pulsante principale di salvataggio (sotto). Finché sono aperte, i tasti dell'editor aspettano.

## Il pulsante principale di salvataggio

In **Strumenti > Opzioni… > Editor**, **Pulsante principale di salvataggio (anche Ctrl + S)** è **Salva copia** (predefinito) o **Sovrascrivi l'originale**. Con Sovrascrivi l'originale:

- il pulsante principale è **Sovrascrivi…** (passandoci sopra si vede il nome intero, Sovrascrivi l'originale…), e **Ctrl + S** sovrascrive, dopo la stessa domanda;
- **Salva copia** (o **Aggiorna copia**) sta nel menu della freccia, con Salva come…;
- anche **Salva** nella domanda alla chiusura sovrascrive.

Dove l'originale non si può sovrascrivere (un formato che EyeCanSee non riscrive, come HEIC o RAW, e i posti elencati sopra) il pulsante principale resta **Salva copia**, e passandoci sopra dice perché. Un'immagine nuova tiene **Salva come…**.

## Cosa conserva il file salvato

- Un JPEG salvato come JPEG mantiene la qualità con cui era stato salvato, così non viene compresso di più. Un'immagine di un altro formato salvata come JPEG viene scritta con qualità 95.
- I metadati dicono la misura nuova e conservano ciò che la foto dice di sé: la fotocamera e l'obiettivo, la data, l'esposizione, il luogo, il titolo, la didascalia, le parole chiave, l'autore e il copyright, con il profilo colore e la risoluzione.
- Una foto Ultra HDR del telefono resta HDR. Il video di una foto in movimento non viene conservato, a meno che tu l'abbia solo girata o riflessa. Non vengono conservati nemmeno una mappa di profondità né le altre immagini o gli altri dati che una foto del telefono può contenere dopo la foto: la finestra prima del salvataggio lo dice.
- Ogni oggetto, filtro e ritaglio viene applicato a piena grandezza.

## Un TIFF con più pagine

L'editor lavora su una pagina del file, e i suoi salvataggi tengono le altre:

- **Salva copia** e **Sovrascrivi l'originale…** scrivono tutte le pagine: quella modificata, e le altre come sono nel file, senza comprimerle di nuovo. La finestra prima del salvataggio dice quale pagina cambia.
- **Salva come…** scrive solo la pagina modificata.
- Una pagina in bianco e nero a 1 bit per pixel (un fax, molte scansioni), una volta modificata, viene salvata in scala di grigi o a colori, e occupa più spazio; una pagina in CMYK, i colori della stampa, viene salvata in RGB. La finestra prima del salvataggio lo dice. Una pagina solo ruotata o riflessa resta com'era, a meno che tu scelga di non tenere tutti i suoi metadati.
- La scelta dei **Metadati** vale per la pagina modificata: le altre tengono i loro, luogo compreso, e la finestra lo dice.
- Se il file cambia mentre la pagina è aperta nell'editor (pagine tolte in un'altra finestra, un altro programma), un salvataggio cerca quella pagina nel file com'è adesso, e lascia le altre come sono adesso. Se la pagina non c'è più, è cambiata, o non si distingue da un'altra uguale, non viene salvato niente ed EyeCanSee lo dice: le modifiche restano nell'editor, e **Salva come…** le scrive in un file nuovo.
- Se apri l'editor mentre il file si sta ancora salvando, la pagina compare quando quel salvataggio finisce.

## Chiudere con modifiche non salvate

Chiudi, la ✕ della finestra o Esc chiedono prima cosa fare:

- **Salva**: il salvataggio principale: una copia, come Salva copia, o sopra l'originale quando è quello il pulsante principale (Salva come… per un'immagine nuova). Dopo la conferma, la pagina si chiude appena il file è scritto. Se il salvataggio non riesce, la pagina resta aperta con le modifiche.
- **Salva come…**: apre la pagina Salva come. La pagina si chiude appena il file è salvato; se chiudi Salva come senza salvare, torni alla pagina con le modifiche.
- **Non salvare**: chiude e dimentica le modifiche.
- **Annulla**: torna alla pagina.

Salva anche prima di uscire dalla sessione o di spegnere il computer: GNOME ti dice nella sua finestra che ci sono modifiche non salvate, KDE con X11 chiude EyeCanSee senza lasciargli il tempo di chiedere (vedi [Ruotare e riflettere](rotate.md)).

## Copiare negli appunti

![Copia](icon://copy) **Copia** (**Ctrl + C**) mette negli appunti tutto il risultato, a piena grandezza, da incollare in un altro programma. Sul disco non viene scritto niente. Con un oggetto selezionato **Ctrl + C** copia invece l'oggetto, per incollarlo nell'editor (vedi [Modificare un'immagine](editor.md)); il pulsante Copia copia sempre il risultato.

Su Linux con Plasma 5 su X11, tieni aperta la finestra di EyeCanSee finché non hai incollato: chiusa la finestra, l'immagine sparisce dagli appunti. Su GNOME l'immagine resta.

Su X11 gli altri programmi non ricevono una copia oltre circa 16 MB, e nemmeno su GNOME, dove gli appunti passano da Xwayland; la barra di stato lo dice. Su Windows questo limite non c'è.

## Telefoni e server

Un'immagine su un telefono o su un server si modifica in una copia su questo computer, e la barra di stato lo dice. Il file nuovo viene prima conservato sul computer, poi inviato. Se l'invio non riesce, resta sul computer e una finestra offre **Riprova**, **Salva come…** e **Apri la cartella**. Finché un file si sta ancora inviando, il salvataggio successivo lo aspetta: Salva è grigio, anche nella domanda alla chiusura, e passandoci sopra dice perché. Vedi [Telefoni Android](phone.md) e [Server (FTP e SFTP)](servers.md).

Se chiudi EyeCanSee prima che il file sia arrivato, al prossimo avvio una finestra elenca le modifiche rimaste su questo computer. **Salva sul telefono** o **Salva sul server** manda il file al suo posto, e **Salva come…** lo salva dove vuoi; con più file i due pulsanti sono **Salva** e **Salva in una cartella…**. **Elimina…** le elimina per sempre, **Più tardi** le lascia per la volta dopo. Se nel frattempo l'originale è cambiato, puoi scegliere **Sostituisci** o **Salva accanto**.

Una foto del telefono aperta da Esplora file su Windows è una copia temporanea fatta da Windows: lì Salva copia apre direttamente la pagina Salva come.
