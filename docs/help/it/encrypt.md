# Cifrare file e cartelle

**Cifra con una password…**, nel menu del tasto destro, chiude file e cartelle in un file che si apre solo con la password. Funziona sui dischi di questo computer; il file cifrato si copia poi dove vuoi, anche su un telefono o un server. Se la voce è grigia, un altro lavoro sui file è in corso: aspetta che finisca.

![La finestra Cifra con una password](../img/encrypt.webp)

- Un file da solo diventa, per esempio, `foto.jpg.age`: il nome si vede, il contenuto no.
- Una cartella, o più file insieme, diventano un solo file che finisce per `.zip.age`: da fuori non si vedono nemmeno i nomi.
- Una foto porta con sé il suo file `.xmp`, dove programmi come Lightroom, darktable e digiKam tengono voti e modifiche: sono due file, quindi diventano un `.zip.age`. Se quel file vale anche per un'altra foto che non hai scelto, resta dov'è, in chiaro, e la finestra lo dice.

Per riaprirlo: **Decifra…**, o doppio clic. I file sono nel formato aperto **age**: si aprono anche senza EyeCanSee, con i programmi gratuiti `age` e `rage`.

## La password

**Se la perdi, i file sono persi**: nessuno può recuperarli. Conservala in un gestore di password. Una lunga, di parole senza legame tra loro, è più sicura di una corta e complicata.

## Gli originali

Con **Distruggi gli originali** EyeCanSee rilegge dal disco il file cifrato, lo confronta con gli originali e solo allora li sovrascrive e li cancella, senza passare dal cestino. Non si può annullare. I collegamenti non si cifrano e non si toccano, e nemmeno ciò a cui portano.

- Finché il lavoro non è finito, le altre voci che usano o cambiano i file, come Incolla, Elimina e Converti, sono spente. Guardare le foto si può.
- Se dentro una cartella scelta c'è un altro disco o una cartella di rete, EyeCanSee non distrugge niente e lo dice: tieni gli originali, oppure apri quel disco e cifra i suoi file da lì.

## Gli originali si possono recuperare?

Dipende dal disco, e la finestra lo dice prima:

- **Dischi rigidi tradizionali (a piatti)**: i normali programmi di recupero non ritrovano i file.
- **SSD, chiavette e schede SD**: i normali programmi di recupero non ritrovano i file, ma dentro i chip possono restare copie che solo un laboratorio può leggere.
- **btrfs e ZFS**: il disco può tenere copie vecchie, soprattutto con gli snapshot. EyeCanSee cancella i file, ma non può garantire altro.

EyeCanSee toglie anche le sue miniature e i dati dei file distrutti. **Non può togliere** le copie fatte da altri: backup, snapshot e punti di ripristino, copie nel cloud, versioni finite nel cestino in passato, i file temporanei e le copie fatte da altri programmi che li hanno aperti, miniature ed elenchi dei file recenti del sistema.

Se i file sono davvero riservati, la protezione migliore è un disco cifrato per intero (BitLocker su Windows, LUKS su Linux), e cifrare i file **prima** di copiarli su chiavette, telefoni e server.
