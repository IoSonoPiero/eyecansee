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

La barra di stato, in fondo alla finestra, mostra la pagina che occupa più finestra (per esempio Pagina 2 / 14), con la misura di quella pagina in millimetri (per esempio 210 × 297 mm). Le frecce accanto portano all'inizio della pagina precedente e della successiva; per andare a una pagina precisa, clicca sul numero, scrivila e premi **Invio**. Il pulsante **Tasti** nella barra di stato elenca i tasti.

Su un PDF il menu **Visualizza** ha **Prima pagina** e **Ultima pagina** (Inizio, Fine), poi **Primo file** e **Ultimo file** (**Ctrl + Inizio**, **Ctrl + Fine**), e **Miniature delle pagine** (F9).

Tornando a un PDF già guardato, si apre dove l'avevi lasciato, finché EyeCanSee resta aperto.

## Selezionare, copiare e cercare il testo

Il testo si seleziona trascinando o con un doppio clic su una parola, si copia con **Ctrl + C** e si cerca con **Ctrl + F** (senza badare a maiuscole e accenti). Nei documenti fatti solo di scansioni, e in quelli che EyeCanSee apre col motore di scorta, non c'è testo da selezionare o cercare. Il testo arabo ed ebraico può uscire in ordine sbagliato. Se chi ha fatto il documento non permette la copia, EyeCanSee la rispetta, a meno che tu non scelga altrimenti nelle [Opzioni](options.md), nella scheda **PDF**.

Con la ricerca aperta, a destra delle pagine c'è l'elenco di tutti i risultati: un pezzo della frase con la parola trovata in evidenza e il numero della pagina. Un clic su una riga porta a quel risultato. Il riquadro si allarga trascinandone il bordo e si chiude con la ricerca. Una ricerca si ferma dopo 1.000.000 di risultati e dice **Ricerca interrotta: troppi risultati**: i risultati trovati fin lì restano nell'elenco.

## Livelli

Un PDF con livelli (mappe, disegni tecnici) ha nella barra di stato il pulsante **Livelli**: un clic, o **Ctrl + L**, apre a destra l'elenco dei livelli, ognuno con la sua casella. Togli o metti la spunta per nascondere o mostrare un livello; **Tutti accesi** e **Tutti spenti** valgono per tutti. Il file non cambia: la scelta resta finché EyeCanSee è aperto. La ricerca e la selezione trovano anche il testo dei livelli nascosti.

## Documenti PDF con password

Un PDF che chiede una password per aprirsi ha nella griglia un lucchetto al posto della miniatura. Quando lo apri, EyeCanSee chiede la password, e la ricorda solo finché non chiudi EyeCanSee. Il lucchetto resta nella griglia anche dopo la password, così la prima pagina non viene mai salvata tra le miniature.

## Stampare

**Ctrl + P**, o **File > Stampa…**, stampa il documento. La finestra Stampa si apre sulla pagina che stai guardando, con tutte le pagine scelte: lì puoi sceglierne alcune, e come vanno sulla carta. Vedi [Stampare](print.md).

## Da sapere

- Le pagine si disegnano man mano che ci arrivi; una pagina ancora da disegnare mostra un foglio grigio con una rotellina che gira, e una che non si può disegnare dice perché.
- I documenti PDF si possono solo guardare e stampare: per ora non si modificano, non si ruotano e non si salvano in un altro formato.
- I collegamenti dentro un PDF non si possono cliccare. I moduli si vedono con ciò che contengono già, ma non si compilano.
- Il carosello salta i documenti PDF.
- EyeCanSee non diventa il programma che apre i tuoi documenti PDF se non lo scegli tu. Su Windows è nell'elenco **Apri con** di un PDF.
- Su Windows, la prima volta che apri un PDF dopo l'installazione, Windows può chiederti con quale programma aprirlo: il programma predefinito cambia solo se lo scegli lì.
- Su Linux EyeCanSee compare in **Apri con** di un PDF solo se accendi la casella **Apri i documenti PDF con EyeCanSee**, in **Strumenti > Opzioni… > PDF** o al primo avvio: da quel momento i PDF si aprono con EyeCanSee.
