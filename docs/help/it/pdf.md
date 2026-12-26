# Documenti PDF

I documenti PDF compaiono nella griglia con la loro prima pagina come miniatura, e si aprono nel visore con le pagine una sotto l'altra, come in un lettore di PDF. Li mostra il motore PDF, un componente aggiuntivo che EyeCanSee scarica una volta sola (vedi [Componenti aggiuntivi](components.md)).

![Un documento PDF nel visore](../img/pdf.webp)

## Leggere un PDF

Fai doppio clic su un PDF, oppure selezionalo e premi **Invio**. Si apre con le pagine larghe come la finestra, ma mai oltre il 100%: su uno schermo largo restano dei margini ai lati. Una striscia scura sottile separa una pagina dalla successiva.

| Tasto o mouse | Cosa fa |
|---|---|
| Rotellina, due dita sul touchpad | Scorrono le pagine; in fondo all'ultima pagina si fermano |
| Giù, Su | Scorrono di poco |
| Pag↓, Pag↑ | L'inizio della pagina successiva, della precedente |
| Inizio, Fine | La prima, l'ultima pagina |
| **Ctrl** + rotellina | Ingrandire e rimpicciolire attorno al puntatore |
| + e − | Ingrandire e rimpicciolire attorno al centro della finestra |
| 0 | Torna allo zoom di apertura |
| 1 | 100%: la misura della pagina su uno schermo da 96 punti per pollice. Su uno schermo con i punti più fitti la pagina si vede più piccola che sulla carta |
| Trascinare fuori dal testo | Spostare le pagine |
| →, Spazio | File successivo |
| ←, Backspace | File precedente |
| **Ctrl + Inizio**, **Ctrl + Fine** | Primo, ultimo file |
| F9 | Mostra o nasconde le miniature delle pagine |
| F11 | Schermo intero |
| Esc | Con del testo selezionato toglie la selezione; altrimenti torna alla griglia, o chiude EyeCanSee quando **La ✕ della finestra torna alla griglia** è spenta nelle [Opzioni](options.md) |
| Doppio clic fuori dal testo | Torna alla griglia, oppure schermo intero e ritorno, come scelto nelle [Opzioni](options.md) |

Su un PDF la rotellina scorre sempre le pagine, anche quando nelle [Opzioni](options.md) mostra l'immagine successiva; **Ctrl** e la rotellina ingrandiscono. Senza il motore PDF, dove il visore propone di scaricarlo, la rotellina così impostata cambia file.

La barra di scorrimento a destra mostra dove sei nel documento; trascinala per andare avanti in fretta. Quando le pagine ingrandite sono più larghe della finestra, una seconda barra in basso le sposta di lato.

A sinistra delle pagine c'è una striscia con una miniatura per pagina e il suo numero sotto. La pagina dove sei è evidenziata, e la striscia la segue mentre scorri; la rotellina sopra la striscia scorre solo la striscia. Un clic su una miniatura porta quella pagina in cima alla finestra. Il pulsante accanto al numero della pagina nella barra di stato, **F9** o **Visualizza > Miniature delle pagine** mostrano e nascondono la striscia, ed EyeCanSee se lo ricorda. Un PDF di una sola pagina non ha la striscia; a schermo intero non c'è.

La barra di stato, in fondo alla finestra, mostra la pagina che occupa più finestra (per esempio Pagina 2 / 14), con la misura di quella pagina in millimetri (per esempio 210 × 297 mm). Le frecce accanto portano all'inizio della pagina precedente e della successiva; per andare a una pagina precisa, fai clic sul numero, scrivila e premi **Invio**. Il pulsante **Tasti** nella barra di stato elenca i tasti.

Su un PDF il menu **Visualizza** ha **Prima pagina** e **Ultima pagina** (Inizio, Fine), poi **Primo file** e **Ultimo file** (**Ctrl + Inizio**, **Ctrl + Fine**), e **Miniature delle pagine** (F9).

Tornando a un PDF già guardato, si apre dove l'avevi lasciato, finché EyeCanSee resta aperto.

## Selezionare, copiare e cercare il testo

Il testo si seleziona trascinando o con un doppio clic su una parola, si copia con **Ctrl + C** e si cerca con **Ctrl + F** (senza badare a maiuscole e accenti). Nei documenti fatti solo di scansioni, e in quelli che EyeCanSee apre col motore di scorta, non c'è testo da selezionare o cercare. Il testo arabo ed ebraico può uscire in ordine sbagliato. Se chi ha fatto il documento non permette la copia, EyeCanSee rispetta il divieto, a meno che tu non scelga altrimenti nelle [Opzioni](options.md), nella scheda **PDF**.

Con la ricerca aperta, a destra delle pagine c'è l'elenco di tutti i risultati: un pezzo della frase con la parola trovata in evidenza e il numero della pagina. Un clic su una riga porta a quel risultato. Il riquadro si allarga trascinandone il bordo e si chiude con la ricerca. Una ricerca si ferma dopo 1.000.000 di risultati e dice **Ricerca interrotta: troppi risultati**: i risultati trovati fin lì restano nell'elenco.

## Livelli

Un PDF con livelli (mappe, disegni tecnici) ha nella barra di stato il pulsante **Livelli**: un clic, o **Ctrl + L**, apre a destra l'elenco dei livelli, ognuno con la sua casella. Togli o metti la spunta per nascondere o mostrare un livello; **Tutti accesi** e **Tutti spenti** valgono per tutti. Il file non cambia: la scelta resta finché EyeCanSee è aperto. La ricerca e la selezione trovano anche il testo dei livelli nascosti.

## Documenti PDF con password

Un PDF che chiede una password per aprirsi ha nella griglia un lucchetto al posto della miniatura. Quando lo apri, EyeCanSee chiede la password, e la ricorda solo finché non chiudi EyeCanSee. Il lucchetto resta nella griglia anche dopo la password, così la prima pagina non viene mai salvata tra le miniature.

## Modificare le pagine

**Ctrl + E**, o **Modifica pagine…** nel menu **Immagine** e nel menu del tasto destro, mostra tutte le pagine di un PDF in piccolo, per ruotarle, spostarle e toglierle, o per copiarne alcune in un file nuovo. Il PDF cambia solo quando salvi.

Un clic su una pagina la spunta, un altro clic toglie la spunta; **Maiusc** + clic spunta tutte le pagine fino a quella. Se vieni dal visore, la pagina dove eri è già spuntata. I pulsanti in alto lavorano sulle pagine spuntate:

- **Ruota**: un quarto di giro a destra o a sinistra.
- **Togli**: le pagine spariscono subito, e **Annulla** le riporta. Deve restarne almeno una.
- **Annulla** e **Ripeti**: ogni modifica, una alla volta.
- **Ripristina tutto**: tutte le pagine, non solo quelle spuntate, tornano com'erano quando hai aperto questa schermata, comprese quelle tolte. **Annulla** ti riporta alle tue modifiche.

Per spostare le pagine trascinane una: la linea mostra dove va. Se è spuntata, vanno con lei anche le altre spuntate. Sotto una pagina che ha cambiato posto è scritto quale era nel file. La barra in basso dice il nome del PDF, quante pagine sono spuntate e com'è andato un salvataggio.

**Salva**, in alto a destra, scrive le modifiche sopra il PDF. **Salva come…**, nel menu della freccia ![Altri modi di salvare](icon://chevron-down) accanto a Salva, le mette in un altro file, di cui scegli il nome e la cartella, anche su un altro disco, un telefono o un server: propone il nome del PDF con "(modificato)", nella sua stessa cartella. **Estrai pagine…**, in alto accanto al cestino, copia le pagine spuntate in un file nuovo accanto al PDF, così come le vedi, col nome dato dai loro numeri nel PDF ("scan (pagine 2-4).pdf"). Un file nuovo non prende mai il posto di uno già presente: se il nome è già preso, viene aggiunto " (2)". **Esc** o ![Chiudi](icon://x) torna indietro; con modifiche non salvate prima chiede, e lo stesso fa la ✕ della finestra.

Cosa succede quando salvi:

- **Salva** chiede prima di scrivere, e dice dove va l'originale: nel cestino, come quando lo elimini (vedi [Eliminare e cestino](delete.md)). Il PDF nuovo viene prima preparato e controllato, e solo allora prende il posto dell'originale: se qualcosa va storto, l'originale resta com'era.
- Mentre il PDF nuovo si prepara, una finestra lo dice. Con un PDF grande possono servire fino a due minuti, e intanto gli altri PDF aspettano. **Annulla**, **Esc** o la ✕ della finestra lasciano perdere: non è stato scritto niente.
- Se intanto un altro programma ha cambiato il PDF, non viene salvato niente, e un messaggio lo dice.
- Nella griglia, **Ctrl + Z** subito dopo un **Salva** riporta l'originale e manda nel cestino la versione salvata. Solo sui dischi di questo computer, e solo se il file non è più stato cambiato.
- Su un telefono o un server l'originale viene eliminato o va nella sua cartella cestino, come scelto nelle [Opzioni](options.md). Se l'invio non riesce, l'originale là è intatto e il PDF nuovo resta su questo computer: un messaggio dice dove, e permette di riprovare.
- Con **La ✕ della finestra torna alla griglia** accesa, la ✕ mentre il PDF si sta scrivendo chiude la pagina appena il file è salvato. Per chiudere EyeCanSee, fai di nuovo clic sulla ✕.
- Se chiudi EyeCanSee mentre il PDF si sta scrivendo, prima te lo chiede: **Chiudi EyeCanSee** chiude appena il file è salvato, **Continua il salvataggio** (evidenziato, anche **Esc**) lascia tutto com'è. Se il salvataggio riesce prima che tu risponda, EyeCanSee si chiude da solo. Se il salvataggio non finisce mai, fai di nuovo clic sulla ✕: **Continua ad aspettare** (evidenziato, anche **Esc**) lascia tutto com'è; **Chiudi lo stesso** chiude subito, e le modifiche non ancora salvate possono andare perse. Verso un telefono può volerci qualche secondo.

**Cosa va via con una pagina lasciata fuori**: i suoi campi dei moduli e ciò che c'era scritto, i suoi commenti e collegamenti, e le descrizioni delle sue immagini per chi non può vederle. Di solito nel file nuovo non ci sono più. Un campo che sta anche su una pagina che tieni resta lì, col suo valore.

**Cosa resta**, anche se non si vede più su nessuna pagina:

- I titoli dei segnalibri, anche quelli delle pagine lasciate fuori: non portano più da nessuna parte.
- Ciò che appartiene a tutto il documento: allegati, nomi dei livelli, titolo e autore, e gli script, che possono nominare un campo che non c'è più.
- In un PDF protetto da una password o dal suo autore, in uno fatto male, e in alcuni moduli fatti col sistema XFA di Adobe, ciò che era scritto nei campi. EyeCanSee lo dice prima di salvare.
- In alcuni PDF fatti male, le descrizioni delle immagini e i commenti. EyeCanSee lo dice prima di salvare.

Per dare le pagine a qualcuno senza niente di tutto questo, stampale invece in un PDF nuovo.

| Tasto | Cosa fa |
|---|---|
| Frecce, Inizio, Fine, Pag↑, Pag↓ | Passa da una pagina all'altra |
| Spazio | Mette o toglie la spunta alla pagina |
| **Maiusc + Spazio** | Mette o toglie la spunta a tutte le pagine fino a questa |
| **Ctrl + A** | Spunta tutte le pagine |
| **Ctrl + R**, **Ctrl + Maiusc + R** | Ruota a destra, a sinistra |
| **Ctrl + ←**, **Ctrl + →** | Sposta le pagine spuntate indietro, avanti |
| Canc | Toglie le pagine spuntate |
| **Ctrl + Z** | Annulla |
| **Ctrl + Y**, **Ctrl + Maiusc + Z** | Ripeti |
| **Ctrl + S**, **Ctrl + Maiusc + S** | Salva, Salva come |
| Esc | Chiude |

Alcuni PDF non si possono modificare, e una riga in cima alle pagine dice perché:

- Chi ha fatto il documento non lo permette: EyeCanSee lo rispetta.
- Si apre solo col motore di scorta.
- Il motore PDF che hai è vecchio: aggiornalo da **Strumenti > Opzioni… > Componenti aggiuntivi**.

Un PDF con una firma digitale si può salvare solo come file nuovo, perché una modifica rende la firma non valida. Se il PDF ha una password, prima aprilo e scrivi la password.

## Stampare

**Ctrl + P**, o **File > Stampa…**, stampa il documento. La finestra Stampa si apre sulla pagina che stai guardando, con tutte le pagine scelte: lì puoi sceglierne alcune, e come vanno sulla carta. Vedi [Stampare](print.md).

## Da sapere

- Le pagine si disegnano man mano che ci arrivi; una pagina ancora da disegnare mostra un foglio grigio con un cerchio che gira, e una che non si può disegnare dice perché.
- Di un PDF si modificano solo le pagine (vedi **Modificare le pagine**, sopra): il testo e le immagini dentro non si modificano, e per ora un PDF non si salva in un altro formato.
- I collegamenti dentro un PDF non si possono cliccare. I moduli si vedono con ciò che contengono già, ma non si compilano.
- Il carosello salta i documenti PDF.
- EyeCanSee non diventa il programma che apre i tuoi documenti PDF se non lo scegli tu. Su Windows è nell'elenco **Apri con** di un PDF.
- Su Windows, la prima volta che apri un PDF dopo l'installazione, Windows può chiederti con quale programma aprirlo: il programma predefinito cambia solo se lo scegli lì.
- Su Linux EyeCanSee compare in **Apri con** di un PDF solo se accendi la casella **Apri i documenti PDF con EyeCanSee**, in **Strumenti > Opzioni… > PDF** o al primo avvio: da quel momento i PDF si aprono con EyeCanSee.
