# Dischi e chiavette

Dischi esterni, chiavette USB e schede di memoria compaiono nel pannello a sinistra appena li colleghi, e funzionano come le cartelle del computer: puoi navigare, guardare, copiare, spostare, eliminare e convertire. I telefoni hanno una pagina loro: [Telefoni Android](phone.md).

## Dove compaiono

- Quando colleghi un disco, una chiavetta USB, una scheda di memoria o un telefono, in alto a sinistra compare il blocco **Dispositivi**, con le sue cartelle da aprire, come nell'albero. I dischi hanno l'icona ![Disco](icon://color-disk), i telefoni ![Telefono](icon://color-phone).
- Sotto **Questo computer** ci sono le cartelle del computer e i suoi dischi interni: su Windows le unità, su Linux il disco del sistema e gli altri dischi montati.
- Fai clic su un dispositivo per aprirlo a destra. Quando lo scolleghi sparisce; se lo stavi guardando, EyeCanSee torna alla tua cartella home.

![Dischi e chiavette](../img/devices.webp)

## Su Linux

- I dischi esterni compaiono ovunque il sistema li monti, anche in `/mnt`.
- Un altro disco dentro il computer, per esempio montato in `/mnt/dati`, ha la sua riga sotto **Questo computer** finché è montato: un clic lo apre. Le parti del sistema (`/boot`, `/home`) non hanno una riga loro: sono nell'albero delle cartelle.
- Una partizione che il sistema non ha montato da solo (per esempio perché ha una sua riga in `/etc/fstab`) compare con il nome sbiadito: un clic la monta e la apre. Se serve, il sistema chiede la tua password.
- Un disco USB cifrato, una volta sbloccato, e un disco ZFS si aprono dall'albero delle cartelle o dalla barra degli indirizzi.
- Fotocamere e iPhone si aprono tramite il collegamento del desktop.

## Su Windows

- Chiavette USB, schede di memoria e dischi collegati via USB compaiono con il nome che hanno in Esplora file, per esempio "Backup (D:)".
- Le unità interne (C: ed eventuali altre) sono sotto **Questo computer**: un clic apre un'altra unità.
- I CD e i DVD non compaiono nel pannello: aprili con **File > Apri indirizzo…**, per esempio `E:\` (vedi [Barra degli indirizzi e Apri indirizzo](address.md)). Le unità di rete sono nel blocco **Rete** (più sotto).
- Chiavette USB, schede di memoria e unità di rete non hanno il Cestino: un file eliminato lì va in una cartella nascosta `.EyeCanSee-trash` accanto al file, che puoi aprire da EyeCanSee (vedi [Eliminare e cestino](delete.md)).

## Cartelle di rete

- Il blocco **Rete**, dopo **Dispositivi**, mostra le cartelle condivise della rete (un NAS, un altro computer) che questo computer raggiunge già, con l'icona ![Server](icon://color-server). C'è solo quando contiene qualcosa.
- Su Linux: le condivisioni montate come cartelle (SMB, NFS, sshfs) e quelle aperte dal desktop, per esempio dall'app File (`smb://…`).
- Su Windows: le unità di rete collegate a una lettera, con il nome che hanno in Esplora file, per esempio `Media (\\nas) (Z:)`.
- Su Windows, una cartella condivisa che apri col suo indirizzo, per esempio `\\nas\Media\Film` nella barra degli indirizzi, resta nel blocco come la sua condivisione (`\\nas\Media`), la più recente in cima, fino a 10. Per toglierne una, fai clic col tasto destro e scegli **Togli dall'elenco**.
- Sotto una cartella condivisa in cui sei già entrato, il pannello mostra l'ultima cartella che hai aperto lì ![Cartella](icon://color-folder), come sotto un disco: un clic ti riporta lì, e puoi trascinarci sopra dei file per copiarli lì.
- Un clic su una riga la apre. Per aggiungere una condivisione, collegala prima dal sistema (Esplora file, l'app File).

## Da sapere

- Se stacchi un disco o una chiavetta mentre sei in una sua cartella, si apre la cartella home e la barra lo dice col suo nome. Un'immagine o un video aperti da lì si chiudono. Se in quel momento era in corso un Salva, un'eliminazione o un altro lavoro, la barra o una finestra dice anche perché si è fermato; per un'eliminazione di più file, anche quanti non sono stati eliminati.
- Una cartella di rete o un server si vedono solo finché rispondono. Se smettono di rispondere mentre sei in una loro cartella (il NAS spento, il Wi-Fi caduto), dopo circa 10 secondi si apre la cartella home e la barra lo dice ("… non si raggiunge: è scollegato o non risponde."): i loro file non restano sullo schermo. Se stavi entrando in una loro cartella da un altro posto, resti dov'eri. Mentre EyeCanSee aspetta, la finestra non si blocca e i tasti sui file non fanno niente. Se entri in una cartella che non hai il permesso di aprire (su un server, un telefono o una cartella di rete), resti nella cartella di prima e la barra lo dice ("Accesso negato a …").
- Le miniature di un dispositivo restano nella cache quando lo scolleghi, così la volta dopo si apre subito.
- Un'immagine, un modello 3D o un disegno aperto da un telefono o da un server viene tenuto nella cartella della cache di EyeCanSee su questo computer, dove solo tu puoi leggerlo. Riaperto quando la sua cartella lo elenca con la stessa dimensione e la stessa data, si legge da lì invece di scaricarlo di nuovo, e nemmeno il salvataggio lo scarica di nuovo. Le copie restano anche dopo la chiusura di EyeCanSee, nello spazio scelto in **Strumenti > Opzioni… > Miniature** (2 GB all'inizio): quando è pieno, se ne vanno prima quelle che non apri da più tempo (vedi [Opzioni](options.md)).
- Le cartelle del computer e dei dischi si aggiornano da sole: i file aggiunti, eliminati o rinominati da un altro programma compaiono e spariscono senza F5. Anche le cartelle di rete, entro pochi secondi, mentre la finestra di EyeCanSee è in primo piano.
- Su Windows, se l'unità di rete in cui sei (per esempio `Z:`) viene collegata a un'altra cartella condivisa mentre EyeCanSee è aperto, entro pochi secondi la griglia mostra la stessa cartella su quella nuova, oppure `Z:\` se lì quella cartella non c'è. Una copia, uno spostamento o un salvataggio già partiti finiscono sulla cartella condivisa di prima; l'immagine o la finestra aperte lì restano su quella finché non le chiudi.
- Su Linux, in una cartella aperta tramite il collegamento del file manager (gvfs, per esempio una cartella di rete aperta dall'app File), EyeCanSee non salva mai sopra un file: lì sostituire un file può far perdere l'originale. Usa **Salva come…**.
- Su Linux, su un disco **NTFS** l'app File non riesce a ripristinare i file dal cestino: [Eliminare e cestino](delete.md) spiega come riaverli.
