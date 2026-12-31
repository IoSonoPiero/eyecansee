# Trovare i duplicati

Trova i file identici in una cartella e nelle sue sottocartelle, così puoi eliminare le copie in più e liberare spazio. Identici vuol dire lo stesso contenuto, anche con un altro nome o in un'altra cartella. Le foto ridimensionate, convertite o salvate di nuovo non sono identiche, e non vengono trovate. Funziona su tutte le sorgenti: computer, dischi esterni, telefoni e server.

## Cercare

1. Apri la cartella in cui cercare, oppure fai clic destro su una cartella.
2. Fai clic su ![Trova duplicati…](icon://scan-search) nella barra strumenti, oppure scegli **Strumenti > Trova duplicati…** (**Ctrl + D**), oppure **Trova duplicati…** dal clic destro su una cartella o su uno spazio vuoto della griglia.
3. Scegli se cercare **Anche nelle sottocartelle** (acceso in modo predefinito).
4. Fai clic su **Cerca** (o premi **Invio**; **Esc** annulla).

Una finestra mostra quanti file sono stati esaminati su quelli trovati e quanti dati sono stati letti; **Annulla** ferma la ricerca. Vengono letti e confrontati solo i file con lo stesso peso, quindi sul computer è veloce. Su un telefono ogni file che potrebbe essere una copia viene letto per intero, e ci vuole tempo: la finestra lo dice.

Se chiudi EyeCanSee (la ✕ della finestra) durante la ricerca, prima chiede. **Continua la ricerca** (evidenziato, anche **Esc**) la lascia andare avanti. **Chiudi EyeCanSee** la interrompe e chiude subito: la ricerca legge soltanto, nessun file viene toccato.

Le cartelle del cestino e le cartelle nascoste restano fuori. Una cartella o un file raggiunti di nuovo tramite un collegamento contano una volta sola: sono lo stesso file, non una copia.

Su alcuni server FTP un collegamento a una cartella si presenta uguale a una cartella (vedi [Limiti noti](limits.md)). Lì le sottocartelle che non si possono controllare restano fuori dalla ricerca, perché lo stesso file potrebbe comparire due volte: una riga sopra i risultati dice quante sono. Per cercare in una di loro, aprila e fai partire la ricerca da lì.

Su alcuni server FTP un collegamento a un file si presenta uguale al file, con lo stesso peso e la stessa data. Lì un file con lo stesso contenuto e la stessa data di un altro non è proposto come copia, perché potrebbe essere un collegamento a quello, ed eliminando l'altro si perderebbe l'unico file vero: una riga sopra i risultati dice quanti sono. Le copie con un'altra data sono proposte come sempre.

## I risultati

![Trovare i duplicati](../img/duplicates.webp)

I risultati riempiono la finestra. Ogni gruppo di file identici ha la sua miniatura e una riga per copia, con la data e il percorso dentro la cartella cercata (il percorso completo passandoci sopra col mouse).

- La casella di ogni riga vuol dire **Elimina questa copia**. Anche un clic sul testo della riga mette o toglie la spunta.
- Le copie da eliminare sono sbiadite e barrate; quella che resta dice **Resta**.
- Almeno una copia di ogni gruppo resta sempre: l'ultima casella non spuntata non si può spuntare.
- Fai clic su una miniatura per aprire l'immagine nel visore; **Esc** ti riporta ai risultati.

## Scegliere quale copia resta

All'inizio ogni gruppo tiene la prima copia e segna le altre. **Ordine** decide quale copia è la prima, per tutti i gruppi:

- **Data, dalla più vecchia** (quello predefinito): al minuto, come si vede; a parità di data, prima il percorso più corto.
- **Nome più corto**: le copie di solito hanno qualcosa in più nel nome, come "foto copia.jpg" o "foto (2).jpg", così l'originale resta anche quando le date sono uguali.
- **Percorso**: per cartella e nome, come nella griglia (`foto2` prima di `foto10`).

**Tieni la prima**, **Tieni l'ultima** e **Tienile tutte** segnano tutti i gruppi in una volta; poi puoi cambiare le singole caselle.

## Eliminare

La riga in fondo dice quanti gruppi ci sono, quante copie verranno eliminate e quanto spazio si libera. **Elimina le copie segnate…** chiede conferma e le elimina come fa **Canc**: nel cestino, nel cestino della cartella o per sempre, come scelto nelle opzioni (vedi [Eliminare e cestino](delete.md)). Prima di chiedere, e di nuovo prima di eliminare, EyeCanSee guarda di nuovo i file: un gruppo in cui un file è cambiato o non c'è più dopo la ricerca resta com'è, e una riga sopra i risultati dice quanti sono. Mentre li guarda, la riga in fondo dice **Controllo che i file non siano cambiati…**; se in quel momento chiudi i risultati, non viene eliminato niente. **Chiudi** o **Esc** chiudono i risultati; **Tasti**, lì accanto, elenca i tasti della pagina, in due gruppi (**Copie** e **Altro**).

## Tasti

| Tasto | Azione |
|---|---|
| ↑, ↓ | Passano tra le copie di tutti i gruppi |
| Spazio | Mette o toglie la spunta della copia |
| Esc | Chiude i risultati |

Invio non elimina: lo fa solo il pulsante **Elimina le copie segnate…**.
