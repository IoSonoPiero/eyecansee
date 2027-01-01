# Segnalibri

I segnalibri riportano con un clic nei posti che usi di più: una cartella di questo computer, un disco, una cartella di un telefono o di un server, oppure una singola foto. Sono comodi per copiare e incollare tra un telefono, un disco e un server.

## Aggiungere un segnalibro

Fai clic sulla ![Aggiungi questa cartella ai segnalibri](icon://star) **stella** accanto alla barra degli indirizzi: la cartella aperta (nel visore, la foto mostrata) diventa un segnalibro. La barra di stato lo conferma per qualche secondo.

Puoi anche usare **Segnalibri > + Aggiungi la cartella corrente** nella barra dei menu (nel visore **+ Aggiungi questa immagine**).

Per aggiungere una cartella senza aprirla, fai clic destro sulla cartella, nella griglia o nell'albero delle cartelle a sinistra, e scegli **Aggiungi questa cartella ai segnalibri**. Funziona su una cartella alla volta: con più elementi selezionati la voce è grigia.

Un segnalibro nuovo prende il nome della cartella o della foto; per la cima di un disco o di un telefono, il nome del dispositivo. Un posto che è già un segnalibro non viene aggiunto due volte: la stella è accesa e la voce del menu è grigia.

## Aprire un segnalibro

![Segnalibri](../img/bookmarks-menu.webp)

- Fai clic su ![Segnalibri](icon://bookmark) **Segnalibri**, la tendina subito dopo la stella, e scegli un segnalibro. Se passi col mouse su un segnalibro, compare il suo indirizzo.
- Oppure usa il menu **Segnalibri** nella barra dei menu.
- Oppure fai clic sul segnalibro nel blocco **Segnalibri**, in cima al pannello a sinistra (vedi [Cartelle e pannello laterale](folders.md)). Il blocco c'è appena hai un segnalibro. Ogni segnalibro ha un'icona che dice dove si trova: una cartella ![Cartella](icon://color-folder), una foto ![Foto](icon://color-picture), un disco o una chiavetta ![Disco](icon://color-disk), un telefono ![Telefono](icon://color-phone) o un server ![Server](icon://color-server). Il segnalibro del posto aperto è evidenziato. **Tab** arriva al blocco dall'ultimo elemento della griglia; **↓** e **↑** passano da un segnalibro all'altro e **Invio** apre quello evidenziato.
- Oppure premi **Ctrl + Maiusc + D**: si apre la tendina; la freccia **Giù** entra nell'elenco e **Invio** apre il segnalibro scelto.

Un segnalibro si apre proprio come se avessi scritto il suo indirizzo nella barra degli indirizzi: un server chiede la sua password o la password principale come al solito, e per una foto ruotata e non salvata EyeCanSee chiede prima cosa fare.

## Togliere un segnalibro

Quando il posto aperto è un segnalibro, la stella è accesa e piena, ![Togli dai segnalibri](icon://star-filled): un clic sulla stella lo toglie. La barra di stato lo conferma.

Nel blocco **Segnalibri** del pannello a sinistra, un clic destro su un segnalibro offre **Apri**, **Configura…** (vedi sotto) e ![Togli dai segnalibri](icon://star-filled) **Togli dai segnalibri**.

Su una cartella che è già un segnalibro, il menu del clic destro offre ![Togli dai segnalibri](icon://star-filled) **Togli dai segnalibri**, con la stella piena, al posto di Aggiungi, che ha quella vuota.

## Configura

**Configura…**, in fondo alla tendina e al menu Segnalibri, e nel menu del clic destro di un segnalibro nel pannello a sinistra, apre l'elenco dei tuoi segnalibri, un riquadro per ciascuno, con il nome e sotto l'indirizzo:

- ![Cambia nome e indirizzo](icon://pencil) cambia il nome e l'indirizzo. **Fatto** o **Invio** chiudono la modifica; senza indirizzo, o con l'indirizzo di un altro segnalibro, **Fatto** è spento. Una password scritta nell'indirizzo non viene conservata.
- ![Sposta su](icon://chevron-up) e ![Sposta giù](icon://chevron-down) spostano il segnalibro più in alto o più in basso nell'elenco (e nel pannello a sinistra).
- ![Togli dai segnalibri](icon://trash) lo toglie.

Le modifiche si salvano quando chiudi la finestra con **Chiudi** o **Esc**.

## Da sapere

- Un segnalibro il cui posto non esiste più, o il cui disco o telefono non è collegato, non viene mai tolto da solo: se lo scegli, EyeCanSee spiega perché non si apre, e il segnalibro resta nell'elenco per quando il dispositivo sarà di nuovo collegato.
- Un segnalibro di una cartella che sul server non esiste più apre invece la cartella del server salvato, o altrimenti quella da cui parte il server.
- I segnalibri sono salvati con le altre impostazioni, in `settings.json`; l'indirizzo di un server viene conservato senza la password.
