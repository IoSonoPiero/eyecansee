# Rinominare e nuove cartelle

Dà un nome nuovo a un file o a una cartella, e crea cartelle nuove: sul computer, sui dischi, sui telefoni e sui server.

## Rinominare

1. Seleziona il file o la cartella nella griglia, oppure apri l'immagine nel visore.
2. Premi **F2**, oppure fai clic su ![Rinomina…](icon://text-cursor-input) nella barra strumenti, oppure scegli **File > Rinomina…**, oppure fai clic destro e scegli **Rinomina…**. Una cartella dell'albero a sinistra si rinomina dal suo menu del clic destro.
3. Si apre la finestra **Nuovo nome** con il nome vecchio, selezionato senza l'estensione, così puoi scrivere subito quello nuovo.
4. Premi **Invio** o fai clic su **Rinomina**. **Esc** o **Annulla** lasciano tutto com'era.

EyeCanSee controlla il nome mentre scrivi: non può essere vuoto, contenere `/` o `\`, o essere il nome di un altro elemento della stessa cartella. Dove le maiuscole non contano (su Windows, sui dischi FAT ed exFAT, sui telefoni, su un server che non le distingue o non sa dirlo), è preso anche un nome che differisce solo per le maiuscole da quello di un altro elemento ("B.JPG" dove c'è "b.jpg"); altrove, per esempio su un disco Linux, sono due nomi diversi. Cambiare solo le maiuscole dell'elemento stesso ("a.jpg" in "A.JPG") è sempre permesso. Su un telefono o un server, se una rinomina così non finisce e il file o la cartella non riescono nemmeno a riprendere il nome di prima, un messaggio lo dice: sono interi, nello stesso posto, con un nome nascosto scritto nel messaggio. Non può nemmeno essere `.EyeCanSee-trash`, il nome della cartella cestino nascosta di EyeCanSee (vedi [Eliminare e cestino](delete.md)), né, dove le maiuscole non contano, lo stesso nome con altre maiuscole, come `.eyecansee-trash`. In una cartella del computer, su Windows, non può nemmeno essere un nome che Windows non può scrivere: uno con `:` o con uno di `< > " | ? *`, uno che finisce con un punto o uno spazio, o un nome che Windows tiene per i suoi dispositivi, come `CON`, `NUL` o `COM1`. Una riga rossa dice che cosa non va, e Rinomina resta spento finché non lo correggi.

## Da sapere per rinominare

- Rinomina lavora su un elemento alla volta: con più elementi selezionati è spento, e passando sopra il pulsante si legge il perché.
- Se il nome nuovo cambia o toglie l'estensione di un file mostrato nella griglia (per esempio "b.jpg" in "b.jgp" o "b"), una riga sotto il nome avverte che il file non sarà più riconosciuto e non comparirà nella griglia. Un nome nuovo che comincia con un punto (".b.jpg" per un file, ".Album" per una cartella) rende nascosto l'elemento, e una riga dice anche questo. Sono solo avvisi: Rinomina resta attivo.
- Il file `.xmp` di una foto (vedi [Informazioni sul file](metadata.md)) si rinomina insieme alla foto, con lo stesso schema: "IMG_0001.CR2.xmp" o "IMG_0001.xmp" diventano "Mare.CR2.xmp" o "Mare.xmp". Se un altro file ha già il nome che prenderebbe il file `.xmp`, non si rinomina niente e il messaggio dice quale file.
- Non si possono rinominare la cartella principale di un disco, di un telefono o di un server, le memorie di un telefono e gli elementi dentro un cestino.
- Su un server l'elemento lo rinomina il server stesso, anche una cartella, quindi è veloce.

## Nuova cartella

1. Apri la cartella in cui deve andare quella nuova.
2. Premi **Ctrl + Maiusc + N**, oppure fai clic su ![Nuova cartella…](icon://folder-plus) nella barra strumenti, oppure scegli **File > Nuova cartella…**, oppure fai clic destro su uno spazio vuoto della griglia e scegli **Nuova cartella…**.
3. Il nome è già scritto ("Nuova cartella", con " (2)" se è preso) e selezionato: scrivi quello che vuoi.
4. Premi **Invio** o fai clic su **Crea**. La cartella nuova viene selezionata nella griglia.

Per creare una cartella dentro un'altra senza aprirla, fai clic destro su quella cartella (nella griglia o nell'albero) e scegli **Nuova cartella qui dentro…**.

## Da sapere per le nuove cartelle

- Il nome viene controllato come per Rinomina.
- Non si può creare una cartella dentro un cestino, né nell'elenco delle memorie di un telefono: apri prima una delle memorie.
- Nuova cartella è per la griglia: nel visore torna prima alla griglia.
