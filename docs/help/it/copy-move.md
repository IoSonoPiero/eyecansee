# Copiare e spostare

Copia o sposta file e cartelle, con tutto quello che contengono, in un'altra cartella: sullo stesso disco, su un altro disco, su un telefono o su un server, anche da un dispositivo all'altro. Spostare una cartella del telefono sul computer, o foto dal computer a un server, funziona allo stesso modo.

## Copiare o spostare

1. Seleziona i file o le cartelle (vedi [Selezionare i file](selection.md)).
2. Premi **Ctrl + C** per copiarli, oppure **Ctrl + X** per tagliarli (cioè spostarli). Puoi anche fare clic su ![Copia](icon://copy) o ![Taglia](icon://scissors) nella barra strumenti, o usare il menu **Modifica** o il clic destro.
3. Apri la cartella dove devono andare: sul computer, su un disco, su un telefono o su un server (vedi [Cartelle e pannello laterale](folders.md)).
4. Premi **Ctrl + V**, oppure fai clic su ![Incolla](icon://clipboard-paste), oppure scegli **Modifica > Incolla**. Alla fine ciò che hai incollato è selezionato nella cartella (l'ultimo elemento, se sono più di uno).

Per incollare direttamente in una cartella senza aprirla, fai clic destro su di essa (nella griglia o nell'albero) e scegli **Incolla in questa cartella**. Nel visore **Ctrl + C** copia l'immagine negli appunti, per un altro programma (vedi [Il visore](viewer.md)); per copiare il file mostrato usa **Modifica > Copia il file**, e **Ctrl + X** lo taglia. **Ctrl + V** e **Modifica > Incolla** lì non fanno niente: per incollare si torna alla griglia.

## Trascinare su una cartella

Puoi anche trascinare col mouse i file e le cartelle selezionati e lasciarli su una cartella: una cartella della griglia, la cartella superiore (**..**), una cartella dell'albero a sinistra, o un posto del pannello laterale (la home, un disco, un server salvato, l'ultima cartella visitata su un telefono o su un server).

![Foto trascinate su una cartella](../img/drag.webp)

- Comincia a trascinare da una miniatura o dal suo nome. Un elemento non selezionato viene trascinato da solo. Un trascinamento che parte dallo spazio vuoto intorno alle miniature disegna invece il rettangolo di selezione (vedi [Selezionare i file](selection.md)).
- Accanto al puntatore un'etichetta dice quanti elementi stai trascinando e, sopra una cartella, cosa succede se lasci: **Sposta in** o **Copia in** quella cartella, che appare incorniciata.
- Senza tasti gli elementi vengono spostati se la cartella è sullo stesso disco, telefono o server, e copiati se è su un altro dispositivo, come nei file manager. Tieni premuto **Ctrl** per copiare o **Maiusc** per spostare: conta il tasto premuto quando lasci.
- Se tieni il trascinamento per un momento su una cartella chiusa dell'albero, si apre, così puoi raggiungere una cartella al suo interno. Vicino al bordo in alto o in basso la griglia e l'albero scorrono da soli.
- **Esc**, oppure lasciare in un altro punto, annulla il trascinamento.
- Poi va come con **Ctrl + V**: le stesse domande quando un nome c'è già, lo stesso riquadro in basso a destra, lo stesso messaggio alla fine. Quello che hai copiato o tagliato con **Ctrl + C** o **Ctrl + X** resta pronto da incollare.
- Una cartella non accetta elementi mentre c'è un'altra copia, o un annullamento (**Ctrl + Z**), in corso: aspetta che finisca. Non si può lasciare niente su un cestino, sul nome di un telefono (l'elenco delle sue memorie) o su una cartella che si sta trascinando.

## Trascinare verso altri programmi

Su Windows e su Linux puoi trascinare file e cartelle anche fuori dalla finestra di EyeCanSee, in un altro programma, per esempio il file manager, un visualizzatore di immagini o un browser.

- Comincia a trascinare da una miniatura o dal suo nome, come sopra, ed esci dalla finestra tenendo premuto il tasto: da lì continua l'altro programma. Lascia sopra di esso.
- EyeCanSee offre i file solo come **copia**: con quasi tutti i programmi gli originali restano dove sono, anche se lasci su una cartella del file manager sullo stesso disco. Su KDE con X11 decidono Dolphin o la scrivania: quando lasci possono chiederti cosa fare, e **Sposta qui** sposta gli originali. Scegli **Copia qui**, oppure tieni premuto **Ctrl** quando lasci. Se lasci sul cestino nel pannello laterale di Dolphin, gli originali vanno nel cestino, senza domande.
- Escono solo file e cartelle del computer: quelli dei suoi dischi, e quelli di una cartella di rete aperta dal file manager. Da un telefono o da un server, l'etichetta accanto al puntatore e la barra di stato lo dicono: copiali prima sul computer, poi trascinali da lì.
- Su Linux, riportato sopra la finestra di EyeCanSee, torna un trascinamento di EyeCanSee: lascia su una cartella per spostare o copiare lì, come sopra, oppure esci di nuovo dalla finestra verso un altro programma. **Ctrl** e **Maiusc** contano quando lasci; su Wayland, fino ad allora l'etichetta dice cosa succede senza tasti. Su Windows resta il trascinamento degli altri programmi: lasciato sopra EyeCanSee, non succede niente.
- Da altri programmi non si può trascinare niente dentro EyeCanSee.

## Che cosa vedi

- Gli elementi copiati hanno un segno blu ![Copiato](icon://color-copied) nell'angolo della loro casella; quelli tagliati uno arancione con le forbici ![Tagliato](icon://color-cut), e diventano sbiaditi. La barra di stato dice quanti aspettano **Ctrl + V**; la ![Chiudi](icon://x) accanto li toglie tutti dalla copia (vedi sotto, "Correggere la copia").
- Durante la copia un riquadro in basso a destra mostra il file che sta copiando, il nome della cartella di arrivo (passandoci sopra col puntatore si vede il percorso intero), quanti file e quanti dati sono fatti, la percentuale, la velocità degli ultimi secondi e il tempo che manca. Con tante cartelle, prima dice quanti elementi ha trovato guardandoci dentro.
- La cartella di arrivo si riempie mentre la copia va avanti.
- A copia finita il riquadro sparisce. Una copia o uno spostamento durati 10 secondi o più finiscono con un messaggio (**Copia finita** o **Spostamento finito**): quanti file sono andati e dove (una cartella spostata intera, sullo stesso disco o dentro un telefono, conta come cartella), quanti dati in quanto tempo e a che velocità media, e quanti elementi sono stati saltati perché il nome c'era già. Se la cartella di arrivo non è quella aperta, **Apri la cartella** la apre. Se qualcosa è rimasto fuori (tranne il cestino di EyeCanSee, che si conta nel riepilogo), il messaggio si apre anche dopo una copia più breve e, sotto quelle righe, dice che cosa: ogni tipo di elemento sotto il suo titolo in grassetto, con quanti sono e i loro nomi in ordine. Anche uno spostamento più breve che ha copiato dei file ma ha lasciato gli originali dov'erano lo dice, con quanti sono. In tutti e due i casi il titolo è **Copiato in parte** o **Spostato in parte**, con il triangolo di avviso; se non è arrivato proprio niente è **Nessun file copiato** o **Nessun file spostato**. Il messaggio è breve: della cartella di arrivo dice solo il nome, e i file rimasti fuori cominciano dalla cartella copiata (`viaggio/Moth.jpg`); ![Copia il messaggio](icon://copy) copia tutto, con i percorsi interi. Un messaggio troppo lungo per lo schermo scorre con la rotellina; il titolo e i pulsanti restano fermi. Una copia o uno spostamento più brevi senza niente di tutto questo da dire non aprono nessuna finestra. Se una conversione finisce più o meno nello stesso momento (vedi [Convertire](convert.md)), finiscono tutte e due in un solo resoconto, **Lavori finiti**; allora anche una copia senza niente da dire ha lì la sua riga (**Copia finita** con quanti file, o **Copia annullata** con quanti erano fatti prima di **Annulla**). Un messaggio che arriva mentre un altro è aperto aspetta che si chiuda.
- Se su un server sono rimasti fuori dei collegamenti a cartelle (vedi [Limiti noti](limits.md)), alla fine un messaggio dice quanti e li nomina (i primi dieci, poi quanti altri; ![Copia il messaggio](icon://copy) copia tutti i nomi). Un collegamento rimasto fuori non viene copiato; in uno spostamento non viene nemmeno cancellato: se ne va solo ciò che è stato copiato, quindi il collegamento resta dov'era, insieme alle cartelle che lo contengono.
- Un file che non si riesce a leggere (un server che smette di inviarlo, un file sparito nel frattempo) resta fuori e la copia continua con gli altri. Alla fine il messaggio nomina i file non copiati, o non spostati, ciascuno col motivo in breve, quando si conosce (![Copia il messaggio](icon://copy) copia il motivo completo); in uno spostamento restano dov'erano, con le loro cartelle. Se non si raggiunge più la sorgente stessa (un server sparito, un telefono scollegato), la copia si ferma lì, e un messaggio con il triangolo di avviso (**Copia interrotta**) dice quanti file erano stati copiati e perché si è fermata.

## Correggere la copia

- Hai copiato un file per sbaglio: clic destro su quel file, **Non copiare più questo file** (**Non tagliare più questo file** se l'hai tagliato; su una cartella **Non copiare più questa cartella**). Toglie solo quello, anche se gli altri sono ancora selezionati. Gli altri restano pronti da incollare.
- Per toglierne più insieme: selezionali (clic sul primo, **Ctrl + clic** sugli altri), clic destro su uno di loro, **Non copiare più i 5 selezionati** (la voce dice quanti sono). C'è anche **Modifica > Non copiare più i selezionati**, oppure **Ctrl + Maiusc + C** nella griglia: toglie i file selezionati che hanno il segno, e non fa niente se nessuno lo ha.
- Per lasciar perdere tutto: la ![Chiudi](icon://x) nella barra di stato, **Esc** nella griglia o nel pannello a sinistra, o **Modifica > Non copiare più niente**. Se la casella delle lettere o il filtro sono aperti, **Esc** chiude prima quelli.
- Col puntatore sulla scritta della barra di stato vedi da quale cartella vengono i file. Un singolo file si toglie nella sua cartella, dove si vede il segno.
- Togliere dalla copia non tocca i file: restano dove sono. I file rimasti vanno negli appunti al posto di quelli di prima, così **Ctrl + V** incolla proprio i file col segno.
- Quando togli tutto, EyeCanSee svuota anche gli appunti, così nemmeno il gestore di file incolla quei file; se nel frattempo hai copiato altro in un altro programma, gli appunti restano com'erano.

## Quando un nome c'è già

Se nella destinazione c'è già un elemento con lo stesso nome, EyeCanSee chiede che cosa fare:

- **Sostituisci**: il file che c'è viene sostituito. Sui dischi di questo computer va nel cestino (su Windows con il Cestino spento, la cartella nascosta `.EyeCanSee-trash` accanto al file; vedi [Eliminare e cestino](delete.md)), e, se annulli l'incolla, torna; telefoni e server non hanno un cestino, quindi lì viene eliminato. Per una cartella il pulsante è **Unisci**: il suo contenuto va nella cartella che c'è già, e i file con lo stesso nome vengono sostituiti allo stesso modo.
- **Salta**: questo elemento non viene copiato.
- **Tieni entrambi**: quello nuovo diventa "nome (2)".
- **Annulla**: non viene incollato niente.

Su Windows, sui dischi FAT ed exFAT, sui telefoni, su un server SFTP che non distingue le maiuscole e su un server FTP che non le distingue o non sa dirlo, un nome che differisce solo per le maiuscole ("IMG_001.JPG" e "img_001.jpg") è lo stesso nome, ed EyeCanSee chiede; **Sostituisci** tiene il nome che c'è già. Altrove i due sono nomi diversi, ma **Tieni entrambi** non dà mai un nome che differisce solo per le maiuscole da uno che c'è già.

Con più elementi in questa situazione, spunta **Fai lo stesso per tutti gli altri nomi già presenti** per rispondere una volta sola.

Su Linux, in una cartella aperta tramite il collegamento del file manager (gvfs, per esempio una cartella di rete aperta dall'app File, o un telefono quando il collegamento diretto non riesce, vedi [Telefoni Android](phone.md)), **Sostituisci** e **Unisci** non ci sono, e la finestra dice perché: lì sostituire un file può far perdere l'originale. Scegli **Tieni entrambi** o **Salta**; anche uno spostamento lì li tiene entrambi.

## Annullare

**Annulla** nel riquadro ferma la copia. I file già copiati restano; il file in corso non resta scritto a metà. Quando si copia verso un telefono, Annulla aspetta la fine del file in corso, perché un telefono che riceve mezzo file smette di rispondere.

Se chiudi EyeCanSee (la ✕ della finestra) durante una copia o uno spostamento, prima chiede (**Chiudere EyeCanSee?**), e la finestra dice cosa succede ai file. **Continua la copia** (**Continua lo spostamento** in uno spostamento; evidenziato, anche **Esc**) lascia andare avanti la copia, ed EyeCanSee resta aperto quando finisce. **Chiudi EyeCanSee** la annulla come **Annulla**, ed EyeCanSee si chiude appena si è fermata: verso un telefono, dopo la fine del file in corso. In uno spostamento gli originali non ancora tolti restano dove erano.

## Annullare uno spostamento o una copia

**Ctrl + Z** nella griglia o nel pannello a sinistra, oppure **Modifica > Annulla lo spostamento** (**Annulla la copia** dopo una copia), annulla l'ultimo spostamento o l'ultima copia di file, fatti trascinando o con **Ctrl + C**, **Ctrl + X** e **Ctrl + V**.

- Annullare uno spostamento rimette i file e le cartelle nella cartella da cui venivano, con i loro nomi. Se lo spostamento aveva lasciato una cartella al suo posto per un nome che finisce con uno spazio, annullarlo manda nel cestino le copie dei suoi file.
- Annullare una copia manda le copie nel cestino (vedi [Eliminare e cestino](delete.md)); gli originali restano dove sono.
- Si annulla solo l'ultimo spostamento o l'ultima copia, e una volta sola. Resta pronto anche se intanto apri altre cartelle.
- Solo tra cartelle dei dischi di questo computer, dischi esterni compresi. Dopo uno spostamento o una copia con un telefono o un server, o con una cartella aperta tramite il file manager (gvfs), **Annulla** è spento, e il suo suggerimento dice perché.
- Un elemento cambiato, rinominato o tolto dopo lo spostamento o la copia resta com'è; lo stesso per un elemento la cui cartella di partenza contiene ora un altro elemento con lo stesso nome. Una cartella conta come cambiata quando dentro è stato aggiunto, tolto o cambiato qualcosa. Un messaggio alla fine li elenca (i primi dieci, poi quanti altri; ![Copia il messaggio](icon://copy) copia tutti i nomi, con i percorsi interi). Se non resta fuori niente, la barra di stato dice quanti elementi sono stati rimessi a posto o mandati nel cestino.
- In una cartella unita a una già presente (**Unisci**) si annulla solo ciò che lo spostamento o la copia ha portato: ciò che c'era prima resta.
- Anche un file che ne ha sostituito un altro (**Sostituisci**) viene annullato, e il file sostituito torna dal cestino al suo posto. Se il file che l'ha sostituito resta com'è, o il file sostituito non è più nel cestino, resta dov'è, e il messaggio lo elenca.
- Rimettere a posto da un altro disco copia di nuovo i file: dopo un attimo un riquadro in basso a destra mostra a che punto è, e **Annulla** lo ferma. Ciò che non è ancora stato rimesso a posto si può annullare ancora con **Ctrl + Z**. Se chiudi EyeCanSee (la ✕ della finestra) mentre rimette a posto, prima chiede. **Continua l'annullamento** (evidenziato, anche **Esc**) lo lascia andare avanti. **Chiudi EyeCanSee** lo ferma come **Annulla**, ed EyeCanSee si chiude appena si è fermato: ciò che non è ancora stato rimesso a posto resta dov'è e non si può più annullare. Se un disco non risponde e l'annullamento non si ferma entro 40 secondi, EyeCanSee si chiude lo stesso: l'elemento che stava ricopiando resta, nascosto, accanto al suo posto, come ".nome.eyecansee-back" (mai col suo nome, dove sembrerebbe intero), e il registro di diagnosi, se è acceso (vedi [Opzioni](options.md)), lo nomina.
- Nel visore **Ctrl + Z** annulla le rotazioni e le riflessioni non salvate (vedi [Ruotare e riflettere](rotate.md)).
- Dopo un **Salva** delle pagine di un PDF (vedi [Documenti PDF](pdf.md)), **Ctrl + Z** nella griglia, o **Modifica > Annulla il salvataggio**, annulla quello: l'originale torna dal cestino, e la versione salvata ci va al suo posto.

## Da sapere

- Il file `.xmp` di una foto (il suo "sidecar", vedi [Informazioni sul file](metadata.md)) va insieme alla foto, anche da un dispositivo all'altro: con **Tieni entrambi** prende il nome nuovo della foto ("IMG_0001 (2).CR2" con "IMG_0001 (2).CR2.xmp"), con **Sostituisci** sostituisce quello che c'è. Un nome occupato nella destinazione solo da un file `.xmp` conta come un nome che c'è già. Annullando a metà, una foto non resta mai senza il suo file `.xmp` nella cartella da cui partiva.
- Ogni copia o taglio si incolla una volta sola: per incollare di nuovo, copia di nuovo.
- Se nel frattempo copi qualcos'altro in un altro programma, **Ctrl + V** e Incolla non incollano più gli elementi copiati in EyeCanSee. EyeCanSee se ne accorge al primo **Ctrl + V** (o Incolla), o quando copi un'immagine o un fotogramma nel visore: i segni e la scritta nella barra di stato spariscono.
- Incollate nella cartella da cui vengono, le copie diventano "nome (2)"; uno spostamento non fa niente. Vale anche quando a quella cartella si arriva da un collegamento, o la si apre come un'altra sorgente: su questo computer, o sullo stesso server SFTP. Dove EyeCanSee non può saperlo (lo stesso server aperto via SFTP e via FTP), uno spostamento con **Sostituisci** o **Unisci** che sostituirebbe un elemento con sé stesso si ferma prima di scrivere o cancellare qualcosa, e lo dice.
- Una copia che non riesce, per esempio perché il disco è pieno, non lascia niente scritto a metà: il file in corso viene tolto, e un file che stava sostituendo resta com'era. Per questo motivo, mentre un file viene sostituito, sul disco serve spazio per tutte e due le versioni.
- Su questo computer il file vecchio va nel cestino solo quando quello nuovo è completo, e quello nuovo prende il suo posto con i permessi e gli attributi di quello vecchio. Se il cestino rifiuta il file vecchio, quel file non viene sostituito e resta com'era, quello incollato resta dov'era, e il resto viene incollato: il messaggio alla fine elenca i file non sostituiti, e perché. Un file raggiunto da un collegamento, con più di un nome (hard link), o in una cartella dove non si può creare niente di nuovo non va nel cestino: il contenuto nuovo viene scritto dentro di esso, come prima, così il collegamento e gli altri nomi lo mostrano. Un file in sola lettura non viene sostituito, e il messaggio lo dice.
- Uno spostamento sullo stesso disco cambia solo il posto, all'istante. Tra dispositivi diversi EyeCanSee prima copia tutto e cancella gli originali solo quando la copia è riuscita; gli originali non vanno nel cestino. Si cancella solo ciò che è stato copiato, file per file, poi ogni cartella rimasta vuota, e il riquadro dice quanti file sono stati tolti; con **Annulla** si ferma lì, e ciò che non è stato tolto resta dove era. Quello che arriva in una cartella mentre la cartella viene spostata (una foto scattata intanto col telefono) resta dove era, con la sua cartella, e un messaggio alla fine lo nomina (i primi dieci, poi quanti altri; ![Copia il messaggio](icon://copy) copia tutti i nomi). Un collegamento a una cartella dentro una cartella spostata da questo computer o da un server SFTP viene tolto, dopo che è stato copiato ciò a cui porta; la cartella a cui porta resta.
- Le copie dentro lo stesso telefono le fa il telefono stesso, tranne i file di 32 MB o più tra la memoria interna e la scheda di memoria e, su Windows, i file molto grandi copiati dentro una memoria: quelli passano da questo computer, con una vera barra di avanzamento, e ci vuole spazio libero sul computer. Una copia dentro una memoria del telefono tiene EyeCanSee in attesa, con una finestra al centro, finché il telefono non ha finito, e lì con **Annulla** la copia si ferma dopo il file in corso (vedi [Telefoni Android](phone.md)).
- Una cartella non si può incollare dentro sé stessa, nemmeno passando da un collegamento o da un'altra sorgente su questo computer o sullo stesso server SFTP. Non si può incollare niente in un cestino o nell'elenco delle memorie di un telefono, e gli elementi dentro un cestino non si possono copiare.
- Una cartella spostata si porta dietro il suo cestino di EyeCanSee (vedi [Eliminare e cestino](delete.md)); una copia lo lascia fuori, e il riepilogo alla fine lo conta tra gli elementi saltati. EyeCanSee non distingue il suo cestino da una tua cartella con lo stesso nome, `.EyeCanSee-trash`: una copia lascia fuori anche quella.
