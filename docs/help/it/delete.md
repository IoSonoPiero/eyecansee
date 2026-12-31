# Eliminare e cestino

Elimina file e cartelle, e li recupera dal cestino. Sul computer i file vanno nel cestino di sistema; telefoni e server non hanno un cestino che EyeCanSee possa usare, così EyeCanSee tiene un cestino suo in ogni cartella in cui elimini qualcosa.

## Eliminare

1. Seleziona i file o le cartelle nella griglia, oppure apri l'immagine nel visore.
2. Premi **Canc**, oppure fai clic su ![Elimina…](icon://trash) nella barra strumenti, oppure scegli **File > Elimina…**, oppure fai clic destro e scegli **Elimina…**. Per eliminare una cartella dell'albero a sinistra, fai clic destro su di essa.
3. Una finestra chiede conferma, con il nome e il peso (con più elementi: quanti sono e il peso delle loro immagini). Il pulsante dice che cosa succede: **Sposta nel cestino**, oppure **Elimina** quando è definitivo.
4. **Invio** conferma, **Esc** annulla. Quando l'eliminazione è definitiva è evidenziato **Annulla**, e anche **Invio** annulla: fai clic su **Elimina**, oppure raggiungilo con **Tab** e premi **Invio**.

Nel visore compare subito l'immagine successiva.

## Eliminare una cartella

Una cartella viene eliminata con tutto quello che contiene. Quando tra gli elementi c'è una cartella, EyeCanSee legge il suo primo livello mentre si apre la finestra, e il pulsante di conferma aspetta un momento. Se la cartella contiene file o cartelle che la griglia non mostra (documenti, file nascosti e simili), che verrebbero eliminati anche loro, la finestra lo dice con un esempio; se la cartella non si riesce a leggere, dice anche questo. Con una cartella, **Invio** annulla, come **Esc**: per eliminare fai clic sul pulsante, oppure raggiungilo con **Tab** e premi **Invio**.

## Dove vanno i file eliminati

- **I file del computer e dei dischi esterni** vanno nel cestino di sistema, da cui si ripristinano con il file manager.
- **Su Windows, chiavette USB, schede di memoria e unità di rete** non hanno il Cestino: lì il file va nella cartella nascosta `.EyeCanSee-trash` accanto al file, come sui telefoni, e la finestra lo dice.
- **Su Windows, con il Cestino spento** per il disco (nelle proprietà del Cestino, o per tutti i dischi da un criterio), Windows eliminerebbe il file per sempre: la finestra chiede come per l'eliminazione definitiva, con **Elimina** in rosso, e dice che il Cestino è spento. Ciò che EyeCanSee stesso mette da parte su quel disco (l'originale di **Salva**, delle rotazioni e di **Sovrascrivi l'originale…** nell'editor, un file sostituito da un incolla, le copie di un incolla annullato) va invece nella cartella nascosta `.EyeCanSee-trash` accanto al file, e le domande di Salva, delle rotazioni e dell'editor lo dicono.
- **Su Windows, un file troppo grande per il Cestino**: è Windows stesso a chiedere se eliminarlo definitivamente. Con **No** il file resta dov'è, e gli altri elementi scelti vengono eliminati lo stesso.
- **Elementi su dischi diversi** (per esempio da **Trova duplicati…**): ognuno va per la sua strada, nel cestino, nella cartella `.EyeCanSee-trash` accanto al file o per sempre, e la finestra lo dice. Se anche uno solo viene eliminato per sempre, la finestra è quella rossa dell'eliminazione definitiva, con quanti sono.
- **Telefoni e server**: in modo predefinito il file va in una cartella nascosta `.EyeCanSee-trash` dentro la sua cartella. In **Strumenti > Opzioni… > Eliminazione** puoi scegliere invece **Elimina definitivamente** (vedi [Opzioni](options.md)).
- **Una cartella di rete che non risponde** (il NAS spento, il Wi-Fi caduto): dopo circa 10 secondi EyeCanSee smette di aspettare e lo dice. Se più tardi il sistema rinuncia all'eliminazione (su Windows anche dopo un minuto), la barra dice che il file non è stato eliminato ("… non è stato eliminato: … non si raggiungeva. Riprova."), o quanti file, se erano più di uno, e il messaggio resta finché non fai altro. Nessuna eliminazione riparte da sola: quando la cartella risponde di nuovo, premi ancora **Canc**.
- Con l'opzione **Elimina definitivamente i file di questo computer, senza cestino (pericoloso)**, i file del computer vengono eliminati per sempre.

**Maiusc + Canc**, oppure **File > Elimina definitivamente…**, elimina per sempre solo quella volta, qualunque cosa dicano le opzioni.

## Più elementi

Con più elementi selezionati, **Canc** li elimina tutti dopo una sola conferma. Se per uno l'eliminazione non riesce, i successivi non vengono eliminati. Mentre un'eliminazione è in corso, la barra di stato lo dice con un cerchio che gira, e non se ne può avviare un'altra: su un telefono una cartella con centinaia di file richiede diversi secondi.

Su Linux, su una chiavetta USB o una scheda di memoria FAT32 o exFAT, il riquadro in basso a destra mostra l'avanzamento, con gli elementi fatti e quanti sono in tutto. **Annulla** ferma l'eliminazione: ciò che è già nel cestino ci resta, il resto resta dov'è.

Se chiudi EyeCanSee (la ✕ della finestra) durante un'eliminazione, o mentre un cestino si svuota, prima chiede. **Continua l'eliminazione** (**Continua lo svuotamento** per un cestino; evidenziato, anche **Esc**) la lascia andare avanti. **Chiudi EyeCanSee** la interrompe e chiude subito: ciò che è già stato eliminato resta eliminato, il resto resta dov'è.

## Il cestino di telefoni e server

Ogni cartella in cui hai eliminato qualcosa su un telefono o su un server (e su una chiavetta USB con Windows) ha il suo cestino.

- Una striscia in cima alla griglia dice **Questa cartella ha un cestino**, con il pulsante **Apri il cestino**.
- Dentro, la striscia dice di quale cartella è il cestino e ha **Ripristina tutto** e **Svuota il cestino…**. Nell'albero delle cartelle a sinistra il cestino è una riga chiamata **Cestino**, sotto la sua cartella, finché ci sei dentro.
- Nel cestino puoi guardare le immagini, ripristinarle (clic destro, **File** o **Modifica** > **Ripristina**: tornano nella cartella che contiene il cestino) o eliminarle per sempre. Lì **Canc** elimina sempre in modo definitivo. Taglia, Copia, Rinomina, le rotazioni, l'editor, Salva e Salva come… sono grigi: prima ripristina l'elemento.
- Clic destro su uno spazio vuoto del cestino: **Ripristina tutto** e **Svuota il cestino…** (tutto eliminato per sempre, dopo una conferma).
- Un cestino rimasto vuoto sparisce insieme alla sua striscia.
- Su un server EyeCanSee elimina definitivamente una cartella solo quando è sicuro che non sia un collegamento a un'altra, i cui file andrebbero persi. Quando un server FTP non lo dice, l'eliminazione si ferma lì e il messaggio nomina la cartella: apri il server con SFTP, se lo offre, ed eliminala da lì.

![Eliminare e cestino](../img/trash-strip.webp)

Se il nome di un elemento da ripristinare è già preso, EyeCanSee chiede: per un file **Sostituisci** o **Tieni entrambi** (quello ripristinato diventa per esempio `foto (2).jpg`); per una cartella **Unisci** o **Tieni entrambi**. Se l'elemento là ha il nome con altre maiuscole ("A.JPG" per "a.jpg"), la domanda lo nomina com'è là, e **Sostituisci** e **Unisci** tengono quel nome. **Annulla** ferma anche il resto di un Ripristina tutto.

Se chiudi EyeCanSee (la ✕ della finestra) mentre ripristina degli elementi, prima chiede. **Continua il ripristino** (evidenziato, anche **Esc**) lo lascia andare avanti. **Chiudi EyeCanSee** lo interrompe e chiude subito: ciò che è già tornato al suo posto resta lì, il resto resta nel cestino.

## Il cestino di Android

Sui telefoni Android, il cestino di una cartella mostra anche le foto e i video che la galleria del telefono ha messo nel suo cestino (file nascosti che Android elimina da solo dopo 30 giorni, come fanno Google Foto e Files di Google). Compaiono con il loro nome vero e si ripristinano come gli altri. **Svuota il cestino…** elimina anche quelli. La Galleria Xiaomi tiene il suo cestino altrove, ed EyeCanSee non lo vede.

## Da sapere

- Il file `.xmp` di una foto (vedi [Informazioni sul file](metadata.md)) si elimina con la foto, nello stesso cestino. Nel cestino di EyeCanSee prende il nome che la foto ha lì ("IMG_0001 (2).CR2" con "IMG_0001 (2).CR2.xmp"), e **Ripristina** lo rimette al suo posto con la foto. Nel cestino di sistema sono due elementi: ripristinali tutti e due con il file manager.
- Non si possono eliminare la cartella principale di un disco, di un telefono o di un server e le memorie di un telefono.
- Una cartella spostata su un altro dispositivo, o unita a una cartella con lo stesso nome, si porta dietro il suo cestino; una copia lo lascia fuori.
- Su Linux, su un disco **NTFS** (per esempio un disco esterno usato anche con Windows), l'app File non riesce a ripristinare i file dal cestino. I file però ci sono, e si ripristinano dal terminale: `gio trash --list` mostra che cosa c'è nel cestino, e `gio trash --restore "<indirizzo trash:/// di quella riga>"` rimette a posto un file.
- In una cartella aperta tramite il collegamento del file manager (su Linux), l'eliminazione segue la scelta per telefoni e server.
