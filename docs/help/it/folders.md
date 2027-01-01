# Cartelle e pannello laterale

Il pannello a sinistra della finestra porta in ogni posto che EyeCanSee sa aprire: i tuoi segnalibri, le cartelle di questo computer, i tuoi dischi e telefoni, e i server salvati. Puoi allargarlo o stringerlo trascinandone il bordo destro.

![Cartelle e pannello laterale](../img/side-panel.webp)

## Le parti del pannello

- **Segnalibri**: i tuoi segnalibri, nell'ordine di **Segnalibri > Configura…**. Un clic ne apre uno, il clic destro offre **Apri**, **Configura…** e **Togli dai segnalibri**. Questa parte compare solo quando hai un segnalibro. Vedi [Segnalibri](bookmarks.md).
- **Dispositivi**: i dischi, le chiavette, le schede SD ![Disco](icon://color-disk) e i telefoni Android ![Telefono](icon://color-phone) collegati al computer. Questa parte compare solo quando c'è qualcosa di collegato. Vedi [Dischi e chiavette](devices.md) e [Telefoni Android](phone.md).
- **Rete**: le cartelle condivise della rete (un NAS, un altro computer) che questo computer raggiunge, e su Windows quelle aperte di recente col loro indirizzo ![Server](icon://color-server). Questa parte compare solo quando contiene qualcosa. Vedi [Dischi e chiavette](devices.md).
- **Server**: i server salvati in **File > Gestione server…** ![Server](icon://color-server). Vedi [Server (FTP e SFTP)](servers.md).
- **Questo computer**: l'albero delle cartelle di questo computer. Qui ci sono anche i dischi interni del computer ![Disco interno](icon://color-internal-disk): vedi [Dischi e chiavette](devices.md).

## Aprire una cartella

Fai clic sul nome di una cartella: la griglia mostra cosa contiene, e nell'albero la cartella si apre e mostra le sue sottocartelle. La piccola freccia davanti a una cartella la apre o la chiude senza cambiare la cartella mostrata nella griglia. Le sottocartelle si leggono solo quando apri la cartella, così telefoni e server restano veloci.

Quando cambi cartella in un altro modo (dalla griglia, dalla barra degli indirizzi o da un segnalibro), l'albero si apre fino a quella cartella e la evidenzia.

## Dispositivi e server

- Un clic su un dispositivo lo apre. Su Linux un disco che il sistema non ha ancora aperto ha il nome sbiadito: un clic lo apre.
- Con un clic su un server salvato EyeCanSee si collega e apre la sua cartella. Il clic destro offre **Chiudi connessione** e **Modifica…**. Se i server salvati sono protetti da una password principale, il pannello mostra **Sblocca i server salvati…** finché non la scrivi (vedi [Password salvate](passwords.md)).
- Se torni su un telefono o su un server con un clic nel pannello, dopo essere stato in un altro posto, EyeCanSee apre l'ultima cartella in cui eri lì. La ricorda finché EyeCanSee resta aperto, o finché non chiudi la connessione del server (per un server salvato, solo se quella cartella è dentro la cartella del server). Se quella cartella non c'è più, apre la prima cartella, come la prima volta. Il pannello mostra quella cartella sotto il nome del telefono, del server o del disco ![Cartella](icon://color-folder), come fa **Questo computer** sotto la tua home: un clic ti riporta lì. Ogni cartella condivisa del blocco **Rete** fa lo stesso con l'ultima cartella che hai aperto al suo interno. Il telefono, il server o il disco aperto mostra invece sotto il suo nome le sue cartelle, fino a quella in cui sei.
- Un clic su una chiavetta o su un disco esterno nel pannello apre l'ultima cartella in cui eri lì, se c'è ancora; altrimenti la sua radice.
- Mentre è aperto un telefono o un server, **Questo computer** mostra la tua cartella home ![Home](icon://color-home) e l'ultima cartella del computer in cui eri (con un server o un telefono aperto direttamente, anche le unità del computer): un clic ti riporta lì.

## Il menu del clic destro su una cartella

Il clic destro su una cartella dell'albero offre **Apri**, **Nuova cartella qui dentro…**, **Taglia**, **Copia**, **Incolla in questa cartella** (quando hai copiato qualcosa), **Aggiungi questa cartella ai segnalibri** (vedi [Segnalibri](bookmarks.md)), **Trova duplicati…**, **Cifra con una password…** (vedi [Cifrare file e cartelle](encrypt.md)), **Rinomina…**, **Elimina…** ed **Elimina definitivamente…**. Vedi [Copiare e spostare](copy-move.md), [Rinominare e nuove cartelle](rename.md), [Eliminare e cestino](delete.md) e [Trovare i duplicati](duplicates.md).

La cartella principale di un disco, di un telefono o di un server, e le memorie di un telefono, non si possono rinominare né eliminare; possono diventare segnalibri.

## Tasti

Nell'albero delle cartelle:

| Tasto | Cosa fa |
|---|---|
| Giù, Su | Cartella successiva, precedente |
| Destra | Apre la cartella; se è già aperta, va alla sua prima sottocartella |
| Sinistra | Chiude la cartella; se è già chiusa, va alla cartella superiore |
| Backspace | Cartella superiore |

Tra i dispositivi: **Giù** e **Su** cambiano dispositivo (Giù su un dispositivo aperto entra nella sua prima cartella), **Destra** e **Sinistra** lo aprono e lo chiudono, **Invio** lo apre nella griglia.

**Tab** fa il giro delle parti della finestra: nella griglia passa all'elemento successivo, e dall'ultimo ai segnalibri, se ci sono, poi ai dispositivi e alle cartelle di rete; tra questi al successivo, e dall'ultimo all'albero; dall'albero esce in un colpo solo, qualunque cartella sia selezionata (nell'albero ci si muove con le frecce): passa al riquadro di un lavoro in corso, se c'è, altrimenti torna subito alla griglia. **Maiusc + Tab** fa il giro al contrario: dall'albero passa subito all'ultima cartella di rete, o senza cartelle di rete all'ultimo dispositivo, o senza dispositivi all'ultimo segnalibro. Arrivando nell'albero, è selezionata la cartella aperta nella griglia, e l'albero non si muove. La parte che riceve i tasti ha una cornice sottile, e la sua selezione è blu pieno; nelle altre parti la selezione è più tenue.
