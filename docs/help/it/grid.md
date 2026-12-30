# La griglia delle miniature

La griglia mostra cosa c'è nella cartella aperta: prima la cella ![..](icon://color-up) **..**, che sale di un livello (non in cima a un disco, a un telefono o a un server), poi le sottocartelle, poi i file come miniature.

## Cosa si vede nella griglia

- ![Cartella](icon://color-folder) Le **cartelle**, in ordine di nome (di data quando i file sono ordinati per data).
- Le **foto**, ognuna nella sua casella con il nome sotto.
- I **video**, con un fotogramma del video e il simbolo ![Video](icon://color-video) nell'angolo. Vedi [Riprodurre i video](video.md).
- I **file audio**, con la loro copertina e il simbolo ![Audio](icon://color-audio), oppure con una nota musicale se non hanno copertina.
- I **modelli 3D** e i **disegni CAD**, con un'immagine del modello o del disegno. Vedi [Modelli 3D](model-3d.md) e [Disegni CAD](cad.md).
- I **documenti PDF**, con la loro prima pagina, o un lucchetto quando chiedono una password. Vedi [Documenti PDF](pdf.md).
- I **file cifrati** (`.age`), con un lucchetto: un doppio clic chiede la password e li decifra. Vedi [Cifrare file e cartelle](encrypt.md).
- I **TIFF con più pagine**, con la prima pagina e il numero di pagine in un quadratino in basso a destra. Per i file su un telefono o su un server EyeCanSee non scarica un file intero solo per contare: una miniatura fatta da una versione precedente può restare senza numero finché non apri il file.

Tieni il mouse fermo su un file per vederne i dettagli, in due colonne: il nome intero con l'estensione (quello sotto la miniatura può essere tagliato), il peso, la data del file e, quando i suoi metadati sono già stati letti, le dimensioni in pixel. Su una cartella compare il suo nome.

Un cerchio che gira vuol dire che la miniatura è ancora in preparazione. Il simbolo ![Download](icon://color-download) vuol dire che per mostrare quel file bisogna prima scaricare un componente (vedi [Componenti aggiuntivi](components.md)). I file e le cartelle nascosti non si vedono. Una cartella vuota dice "In questa cartella non c'è niente da mostrare".

I file che hai copiato o tagliato portano il simbolo ![Copiati](icon://color-copied) o ![Tagliati](icon://color-cut) finché non li incolli, e quelli tagliati sono sbiaditi (vedi [Copiare e spostare](copy-move.md)). Una cartella in cui hai eliminato qualcosa su un telefono o su un server ha in alto una striscia con **Apri il cestino** (vedi [Eliminare e cestino](delete.md)).

## Muoversi

- Un clic seleziona un elemento. Un doppio clic, o **Invio**, lo apre: una cartella mostra il suo contenuto, un file si apre nel [visore](viewer.md).
- **Backspace**, ![Cartella superiore](icon://arrow-up) **Cartella superiore** nella barra strumenti, o un doppio clic sulla cella **..** salgono di un livello. Viene selezionata la cartella da cui vieni.
- Le **frecce** spostano la selezione; **Inizio** e **Fine** vanno al primo e all'ultimo elemento. Dal primo elemento, la freccia a sinistra arriva alla cella **..**.
- **Tab** passa all'elemento successivo; dall'ultimo passa al pannello laterale. Vedi [Cartelle e pannello laterale](folders.md).

Entrando in una cartella non è selezionato niente: la prima freccia che premi seleziona il primo elemento.

## Ordine dei file

La tendina accanto alla barra degli indirizzi sceglie l'ordine: **Nome**, **Data di modifica**, **Dimensione** o **Tipo** (l'estensione del file). Il pulsante accanto inverte l'ordine: ![Ordine crescente](icon://arrow-up-narrow-wide) **Ordine crescente** o ![Ordine decrescente](icon://arrow-down-wide-narrow) **Ordine decrescente**. Le stesse scelte sono in **Visualizza > Ordina per**.

Le cartelle vengono sempre prima. Sono in ordine di nome, oppure di data quando scegli **Data di modifica**, nella stessa direzione dei file; le cartelle senza data (alcuni telefoni e server non la danno) vanno dopo le altre, in ordine di nome. I nomi sono ordinati senza distinguere maiuscole e minuscole e con i numeri secondo il loro valore: `foto2` viene prima di `foto10`, e `foto.jpg` prima di `foto (2).jpg`. A parità di data, dimensione o tipo, i file sono in ordine di nome. Ordinando per data, i file senza data vanno in fondo. EyeCanSee si ricorda la scelta.

## La vista a dettagli

![Vista a dettagli](icon://list) accanto al pulsante dell'ordine, **Visualizza > Dettagli** o **Ctrl + 2** mostrano una riga per ogni cartella e file, con una miniatura piccola e cinque colonne: **Nome**, **Tipo**, **Dimensione**, **Risoluzione** (le dimensioni in pixel di foto e video) e **Data di modifica**. ![Vista a griglia](icon://layout-grid), **Visualizza > Griglia** o **Ctrl + 1** tornano alle miniature. La scelta vale per tutte le cartelle, anche al prossimo avvio.

- Un clic sul titolo di una colonna mette i file in quell'ordine, crescente; un altro clic lo inverte. La freccia accanto al titolo dice quale ordine c'è: è lo stesso della tendina, e vale anche per il visore.
- **Risoluzione** ordina i file per numero di pixel, con quelli senza risoluzione in fondo nei due versi e le cartelle per nome. Quest'ordine non è nella tendina: vale per la cartella aperta, finché non ne scegli un altro o non cambi cartella. In una cartella grande i file non ancora letti restano in fondo: le righe non si spostano da sole, fai un altro clic o premi **F5** per metterli al loro posto.
- La risoluzione compare man mano che i file vengono letti. Resta vuota quando un file non ne ha una, e quando per saperla bisognerebbe leggere il file intero.
- In una finestra stretta il nome tiene il suo posto e le colonne spariscono una alla volta: prima **Tipo**, poi **Risoluzione**, **Data di modifica** e **Dimensione**.
- Selezione, trascinamento, menu del clic destro, filtro e tasti sono gli stessi della griglia. Per trascinare dei file, parti dalla miniatura o dal nome; dal resto della riga si disegna il rettangolo che seleziona.

## Quali file mostrare

**Visualizza > Mostra** (anche nel menu del clic destro su uno spazio vuoto della griglia) sceglie cosa mostra la griglia:

- **Immagini, video e audio** (predefinito): tutto.
- **Solo immagini**: foto, modelli 3D, disegni CAD e documenti PDF, senza video, audio e file cifrati.
- **Solo video** o **Solo audio**.

La scelta vale per tutte le cartelle finché non la cambi. La barra di stato conta a parte immagini (anche i modelli 3D e i disegni CAD), documenti PDF, file cifrati, file audio e video.

## Trovare un file dal nome

**Scrivi** nella griglia: una piccola casella in basso dice **Vai a:** con ciò che hai scritto, e la selezione va alla prima cartella o al primo file il cui nome comincia così, dopo quello selezionato. Maiuscole e minuscole non contano, e nemmeno gli accenti (`perche` trova `Perché`), e **\*** vale per lettere qualsiasi (`*mare` trova `Vacanze al mare.jpg`).

- **↓** e **↑** vanno al nome successivo e al precedente che corrisponde, ripartendo da capo in fondo alla cartella.
- **Backspace** toglie l'ultima lettera; **Invio** apre ciò che è selezionato; **Esc** chiude la casella e lascia la selezione dov'è.
- Quando nessun nome corrisponde, le lettere diventano rosse e la selezione non si muove. La casella si chiude da sola dopo 5 secondi senza tasti, e la lettera dopo comincia una ricerca nuova.

**Ctrl + I**, o **Visualizza > Filtra…**, mostra solo le cartelle e i file il cui nome **contiene** ciò che scrivi nel campo sopra la griglia (`mare`), o che **corrispondono** quando c'è un **\*** (`*.jpg`: i nomi che finiscono con `.jpg`; `IMG_*`: quelli che cominciano con `IMG_`). La griglia segue mentre scrivi. **Invio** o **↓** tornano alla griglia col filtro acceso, e **Ctrl + I** di nuovo al campo. La barra di stato dice che il filtro è acceso e quanti elementi mostra (**Filtro "mare": 3 su 40**).

Col filtro acceso il visore, il carosello e **Ctrl + A** vedono solo i file mostrati, e un file che il filtro nasconde non è più selezionato. **Esc**, o il pulsante ![Chiudi](icon://x) in fondo al campo, lo chiude e mostra di nuovo tutto; lo stesso aprendo un'altra cartella, o un'immagine che il filtro nasconde (dalla barra dell'indirizzo, o dalla pagina dei duplicati). Per il filtro la cartella non viene riletta, quindi è veloce anche su telefoni e server; **F5** lo mantiene.

## Grandezza delle miniature

Il cursore in fondo a destra nella barra strumenti, accanto a ![Dimensione miniature](icon://image), ingrandisce o rimpicciolisce le miniature, in sette misure da 64 a 256 pixel: si ferma su ciascuna, segnata da una tacca sotto, e la misura è scritta accanto. Le celle si allargano su tutta la larghezza della griglia. Nella vista a dettagli le miniature hanno una misura sola e il cursore è grigio.

Sotto ogni miniatura ci sono il nome, le dimensioni in pixel e il peso, e la data, con la durata di video e file audio; in **Strumenti > Opzioni… > Miniature > Sotto le miniature** scegli quali vedere, tutte spuntate in modo predefinito (vedi [Opzioni](options.md)). Con le miniature piccole resta solo il nome.

## Miniature

EyeCanSee prepara prima la miniatura del file selezionato, poi quelle visibili nella finestra, poi le altre della cartella. Le miniature restano salvate su disco, così la volta dopo la cartella si apre subito; una miniatura viene rifatta quando il suo file cambia. Le foto grandi (RAW, HEIC, PSD, TIFF a 16 bit) occupano molta più memoria dei JPEG mentre se ne fa la miniatura: EyeCanSee ne prepara insieme solo quante ne stanno in un quarto della memoria del computer, così le loro miniature arrivano più lentamente, e una molto grande viene preparata da sola. Le miniature delle foto più piccole non aspettano dietro una grande: passano prima finché c'è posto, e dopo qualche secondo tocca alla grande. Una foto che chiederebbe più della metà della memoria del computer non ha la miniatura, e di un file più grande di 32 MB EyeCanSee legge solo l'inizio, quando basta per capirlo: al suo posto c'è ![Troppo grande per la miniatura](icon://color-picture) con la scritta **Troppo grande per la miniatura**. Il visore la apre solo se scegli **Apri comunque** (vedi [Guardare le immagini](viewer.md)).

Se una miniatura sembra sbagliata, fai clic destro sul file (o su più file selezionati) e scegli **Rifai le miniature**: vale per ogni tipo di file, anche per un file audio, la cui miniatura è la sua copertina. **Visualizza > Rifai tutte le miniature della cartella** (**Maiusc + F5**) le rifà tutte. Lo spazio che le miniature occupano su disco si regola nelle [Opzioni](options.md).

## Aggiornare

**F5**, oppure ![Aggiorna](icon://refresh-cw) **Aggiorna** nella barra strumenti, rilegge la cartella. Una cartella di questo computer si aggiorna da sola quando un altro programma vi aggiunge, elimina o rinomina dei file; una cartella di rete (per esempio di un NAS) viene anche riletta ogni pochi secondi mentre la finestra di EyeCanSee è in primo piano, perché ciò che un altro computer vi cambia non sempre viene segnalato; su un server premi **F5**. Se un altro programma elimina, rinomina o sposta la cartella aperta di questo computer, si apre la prima cartella sopra che esiste ancora, e la barra di stato lo dice.

## Il menu del clic destro

- Su un **file**: le azioni che funzionano su quel file, come Apri, Carosello, Modifica immagine…, Converti…, Ridimensiona, Cifra con una password… (vedi [Cifrare file e cartelle](encrypt.md)), Taglia, Copia, Rinomina… ed Elimina…. Con più file selezionati, il menu agisce su tutti (vedi [Selezionare i file](selection.md)).
- Su una **cartella**: Apri, Nuova cartella qui dentro…, Taglia, Copia, Incolla in questa cartella, Aggiungi questa cartella ai segnalibri (vedi [Segnalibri](bookmarks.md)), Trova duplicati…, Cifra con una password…, Rinomina…, Elimina…, Elimina definitivamente….
- Su uno **spazio vuoto**: Incolla (quando hai copiato qualcosa), Seleziona tutto, Nuova cartella…, Cartella superiore, Aggiorna, Mostra e Trova duplicati….

Una voce segnata con **\*** funziona solo su una parte dei file selezionati (per esempio Converti… sulle foto e sui video tra quelli scelti, Ridimensiona sulle foto; anche le cartelle selezionate insieme ai file restano fuori); una riga in fondo al menu lo dice. Una voce che non funziona su nessuno resta al suo posto, grigia: tieni il mouse sopra per leggere il perché (per esempio "Nessuna immagine tra i file selezionati").

## La barra di stato

In fondo alla finestra: quante cartelle, immagini, video e file audio ci sono nella cartella, e nome, peso e data del file selezionato (di una cartella, il nome). Con più elementi selezionati dice quanti sono e quanto pesano i loro file. Dopo Copia o Taglia ricorda di premere **Ctrl + V**. A destra, **Tasti** elenca i tasti della griglia mentre ci passi sopra, o finché non ci fai clic di nuovo: a gruppi (Spostarsi, Selezionare e cercare, File, Immagini, Altro) in due colonne, con i tasti della casella delle lettere mentre è aperta. Con la tastiera nel pannello a sinistra elenca solo i tasti che lì fanno qualcosa. In cima, sotto **Adesso**, i tasti di ciò che è aperto in quel momento (la guida, le Opzioni, un lavoro in corso, una finestra che chiede, la barra degli indirizzi mentre ci scrivi). Il trascinamento e tutti gli altri tasti sono in [Scorciatoie da tastiera](keyboard.md).
