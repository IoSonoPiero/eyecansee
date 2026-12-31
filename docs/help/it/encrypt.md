# Cifrare file e cartelle

**Cifra con una password…**, nel menu del tasto destro e nel menu **Strumenti**, chiude file e cartelle in un file che si apre solo con la password. Funziona sui dischi di questo computer; il file cifrato si copia poi dove vuoi, anche su un telefono o un server. Se la voce è grigia, passaci sopra col mouse per vedere perché.

![La finestra Cifra con una password](../img/encrypt.webp)

- Un file da solo diventa, per esempio, `foto.jpg.age`: il nome si vede, il contenuto no.
- Una cartella, o più file insieme, diventano un solo file che finisce per `.zip.age`: da fuori non si vedono nemmeno i nomi.
- Una foto porta con sé il suo file `.xmp`, dove programmi come Lightroom, darktable e digiKam tengono voti e modifiche: sono due file, quindi diventano un `.zip.age`. Se quel file vale anche per un'altra foto che non hai scelto, resta dov'è, in chiaro, e la finestra lo dice.

Per riaprirlo: **Decifra…**, negli stessi menu, o doppio clic. I file sono nel formato aperto **age**: si aprono anche senza EyeCanSee, con i programmi gratuiti `age` e `rage`.

## La password

**Se la perdi, i file sono persi**: nessuno può recuperarli. Conservala in un gestore di password. Una lunga, di parole senza legame tra loro, è più sicura di una corta e complicata.

## Gli originali

Con **Distruggi gli originali** EyeCanSee rilegge dal disco il file cifrato, lo confronta con gli originali e solo allora li sovrascrive e li cancella, senza passare dal cestino. Non si può annullare. I collegamenti non si cifrano e non si toccano, e nemmeno ciò a cui portano.

- Finché il lavoro non è finito, le altre voci che usano o cambiano i file, come Incolla, Elimina e Converti, sono spente. Guardare le foto si può.
- Se dentro una cartella scelta c'è un altro disco o una cartella di rete, EyeCanSee non distrugge niente e lo dice: tieni gli originali, oppure apri quel disco e cifra i suoi file da lì.

## Mentre lavora

Un riquadro in basso a destra mostra l'avanzamento.

- **Annulla** durante una cifratura o una decifratura la ferma: nessun file nuovo resta a metà. Gli originali, o il file cifrato che stavi aprendo, restano come sono.
- **Annulla** durante la distruzione degli originali si ferma dopo il file in corso. Quelli già distrutti non tornano: sono nel file cifrato. Gli altri restano come sono.
- Se la distruzione si interrompe, al prossimo avvio EyeCanSee finisce di distruggere il file a cui stava lavorando, senza chiedere, se il file cifrato c'è ed è integro. Se non può, ti dice che l'originale è rimasto e ti chiede se eliminarlo: quell'originale può essere già sovrascritto in parte, quindi fidati solo del file cifrato, se c'è. Chiede anche per gli originali a cui non era ancora arrivato.

Se intanto chiudi EyeCanSee (la ✕ della finestra), prima te lo chiede. **Continua la cifratura** (**Continua la distruzione** mentre distrugge gli originali, **Continua la decifratura** durante una decifratura; evidenziato, anche con **Esc**) lascia andare avanti il lavoro. **Chiudi EyeCanSee** lo ferma come fa **Annulla**, ed EyeCanSee si chiude appena il lavoro si è fermato. Se la distruzione di un originale non finisce mai, fai di nuovo clic sulla ✕: **Continua ad aspettare** (evidenziato, anche **Esc**) lascia tutto com'è; **Chiudi lo stesso** chiude subito, e quell'originale può restare sul disco sovrascritto a metà. Il file cifrato è già controllato.

## Gli originali si possono recuperare?

Dipende dal disco, e la finestra lo dice prima:

- **Dischi rigidi tradizionali (a piatti)**: i normali programmi di recupero non dovrebbero ritrovare i file. EyeCanSee riconosce questi dischi solo su Linux, e non se sono collegati via USB: negli altri casi la finestra dice quello che dice per gli SSD.
- **SSD, chiavette e schede SD**: i normali programmi di recupero non dovrebbero ritrovare i file, ma dentro i chip possono restare copie che solo un laboratorio può leggere.
- **btrfs e ZFS**: il disco può tenere copie vecchie, soprattutto con gli snapshot. EyeCanSee cancella i file, ma non può garantire altro.
- **Un disco di un tipo che EyeCanSee non conosce**: EyeCanSee sovrascrive e cancella i file, ma non può garantire che siano irrecuperabili.
- **File che il disco tiene compressi, cifrati da Windows o con parti vuote**: lì sovrascrivere non serve. EyeCanSee li cancella, ma non può garantire che siano irrecuperabili.
- **File con un altro nome in un'altra cartella** (collegamenti fisici): EyeCanSee toglie solo quello scelto, e dall'altra parte il file **è ancora in chiaro**. Il riepilogo alla fine lo dice.

EyeCanSee toglie anche le sue miniature e i dati dei file distrutti. **Non può togliere** le copie fatte da altri: backup, snapshot e punti di ripristino, copie nel cloud, versioni finite nel cestino in passato, i file temporanei e le copie fatte da altri programmi che li hanno aperti, miniature ed elenchi dei file recenti del sistema.

Se i file sono davvero riservati, la protezione migliore è un disco cifrato per intero (BitLocker su Windows, LUKS su Linux), e cifrare i file **prima** di copiarli su chiavette, telefoni e server.
