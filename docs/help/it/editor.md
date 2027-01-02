# Modificare un'immagine

L'editor è una pagina a sé dove disegni su un'immagine, copri i dati sensibili, aggiungi filtri, la ruoti e la ritagli. Il file originale non cambia mai, a meno che tu non scelga di sovrascriverlo.

![Modificare un'immagine](../img/editor.webp)

## Aprire l'editor

- **Immagine > Modifica immagine…** (**Ctrl + E**), il pulsante ![Modifica immagine](icon://square-pen) nella barra degli strumenti, oppure **Modifica immagine…** nel menu del clic destro.
- **Immagine > Ruota e ritaglia…** apre la stessa pagina con lo strumento del ritaglio già scelto. Vedi [Ruotare e ritagliare](editor-crop.md).
- **File > Nuova immagine…** (**Ctrl + N**) apre un'immagine vuota nell'editor. Vedi [Nuova immagine](new-image.md).
- **File > Apri dagli appunti** apre nell'editor un'immagine copiata in un altro programma. Vedi [Nuova immagine](new-image.md).

L'editor lavora su un'immagine alla volta. Con più immagini selezionate queste voci sono spente; per girare più immagini insieme usa [Ruotare e riflettere](rotate.md) o [Convertire e ridimensionare le immagini](convert.md). Sono spente anche per un'immagine animata, nella griglia come nel visore, perché si salverebbe solo la prima immagine.

Un **TIFF con più pagine** si modifica una pagina alla volta: dal visore la pagina mostrata, dalla griglia la prima. La barra di stato dice quale, per esempio **Pagina 1 di 5**. Per modificare un'altra pagina chiudi l'editor, vai a quella pagina nel visore e aprilo di nuovo. Il file salvato ha tutte le pagine: vedi [Salvare un'immagine modificata](editor-save.md).

Un'immagine che, letta tutta, chiederebbe più di metà della memoria del computer (per esempio un HEIC, un TIFF a 16 bit o un JPEG XL di centinaia di megapixel, su un computer da 8 GB) non viene aperta subito: una finestra dice quanta memoria le serve e propone **Apri comunque**. Se la apri comunque, il computer può rallentare molto, oppure il sistema può chiudere EyeCanSee. La scelta vale per quel file finché EyeCanSee resta aperto (vedi [Guardare le immagini](viewer.md)). **Annulla** è la scelta predefinita (anche con **Invio** ed **Esc**) e chiude l'editor.

## La pagina

- **Strumenti** (la colonna a sinistra): un pulsante per strumento, due per riga, poi ![Ruota di 90° in senso antiorario](icon://rotate-ccw-square) e ![Ruota di 90° in senso orario](icon://rotate-cw-square), ![Ridimensiona](icon://scaling) e ![Filtri](icon://wand-sparkles). Lo strumento in uso è evidenziato. Passando sopra un pulsante vedi il nome e il tasto; su un pulsante spento anche il perché. In una finestra troppo bassa per la colonna, la colonna scorre con la rotellina.
- La colonna si può staccare: trascinala dai puntini in cima, o fai clic sul pulsante accanto, e diventa un piccolo pannello sopra l'immagine, che sposti dai puntini dove ti è comodo; resta sempre dentro l'editor. In un editor troppo basso per il pannello, si mostra come colonna a sinistra finché non c'è di nuovo posto, poi torna dov'era. In una finestra troppo bassa per la colonna degli strumenti, il pulsante accanto ai puntini è grigio: ingrandisci la finestra per staccare la colonna. Riportala al bordo sinistro, o fai clic sul pulsante accanto ai puntini, per riattaccarla. La volta dopo l'editor si apre con la colonna dove l'hai lasciata.
- **Barra delle proprietà** (in alto): ![Annulla](icon://undo-2) e ![Ripeti](icon://redo-2), poi lo stile dell'oggetto selezionato, o del prossimo che lo strumento disegnerà; con lo strumento del ritaglio, i comandi del ritaglio. Vedi [Colori, linee e contagocce](editor-colors.md). A destra: ![Copia](icon://copy), ![Chiudi](icon://x) e **Salva copia** (o **Sovrascrivi…**, cioè Sovrascrivi l'originale…, se scelto nelle [Opzioni](options.md)) con la sua freccia ![Altri modi di salvare](icon://chevron-down).
- **Barra di stato** (in basso): il nome del file, la pagina che si modifica di un TIFF che ne ha più di una, la misura del risultato in pixel, un breve suggerimento sullo strumento, l'ingrandimento con il suo cursore e il pulsante **Tasti**. Mentre l'editor lavora a qualcosa in sottofondo (ridimensionare l'immagine, copiare la zona scelta, preparare un'immagine incollata o un salvataggio), la barra di stato dice a che cosa, in giallo.

## Gli strumenti

| Strumento | Tasto | Pagina |
|---|---|---|
| ![Seleziona](icon://mouse-pointer-2) Seleziona | V | questa pagina |
| ![Zona](icon://square-dashed) Zona | M | [Selezionare un'area](editor-marquee.md) |
| ![Freccia](icon://move-up-right) Freccia | A | [Linee e frecce](editor-lines.md) |
| ![Linea](icon://slash) Linea | L | [Linee e frecce](editor-lines.md) |
| ![Mano libera](icon://pencil) Mano libera | P | [Penna, evidenziatore e forme](editor-draw.md) |
| ![Rettangolo](icon://square) Rettangolo | R | [Penna, evidenziatore e forme](editor-draw.md) |
| ![Ellisse](icon://ellipse) Ellisse | E | [Penna, evidenziatore e forme](editor-draw.md) |
| ![Evidenziatore](icon://highlighter) Evidenziatore | H | [Penna, evidenziatore e forme](editor-draw.md) |
| ![Riflettore](icon://spotlight) Riflettore | S | [Lente e riflettore](editor-lens.md) |
| ![Testo](icon://type) Testo | T | [Testo, fumetti e passi](editor-text.md) |
| ![Fumetto](icon://message-circle) Fumetto | U | [Testo, fumetti e passi](editor-text.md) |
| ![Passaggi numerati](icon://list-ordered) Passaggi numerati | N | [Testo, fumetti e passi](editor-text.md) |
| ![Timbri](icon://stamp) Timbri | K | [Timbri](editor-stamps.md) |
| ![Lente](icon://search) Lente | Z | [Lente e riflettore](editor-lens.md) |
| ![Copertura](icon://eye-off) Copertura | B | [Coprire parti dell'immagine](editor-cover.md) |
| ![Ruota e ritaglia](icon://crop) Ruota e ritaglia | C | [Ruotare e ritagliare](editor-crop.md) |

I tasti degli strumenti sono lettere sole, senza Ctrl. Mentre scrivi in un campo non fanno niente.

## Selezionare e cambiare gli oggetti

Tutto ciò che disegni resta un oggetto a sé fino al salvataggio: puoi spostarlo, cambiarne lo stile o eliminarlo in qualsiasi momento.

1. Scegli ![Seleziona](icon://mouse-pointer-2) **Seleziona** (V).
2. Fai clic su un oggetto per selezionarlo. La barra delle proprietà mostra il suo stile: cambialo lì.
3. Trascina l'oggetto per spostarlo. Trascina un angolo o un capo per ridimensionarlo; tieni premuto Maiusc per mantenere le proporzioni di un riquadro. Un pezzo incollato mantiene le proporzioni senza Maiusc, e Maiusc le libera (vedi [Selezionare un'area](editor-marquee.md)).
4. Trascina la maniglia tonda sopra l'oggetto selezionato per ruotarlo intorno al suo centro; tieni premuto **Maiusc** per girarlo a scatti di 15°. Il suo angolo è anche nella barra delle proprietà, da -180° a 180°, da scrivere o trascinare. Ruotano tutti gli oggetti: le linee e le frecce intorno al loro punto di mezzo (anche curve), i fumetti con la coda, i numeri di passaggio (un numero rimasto storto dopo aver ruotato l'immagine si raddrizza così) e tutti i filtri. Un tratto a mano libera non ha un angolo nella barra delle proprietà: si gira solo con la maniglia, e con Maiusc a scatti di 15° da dove era.
5. Premi **Canc**, o fai clic su ![Elimina](icon://trash) nella barra delle proprietà, per toglierlo.

Da sapere:

- Con uno strumento di disegno, un clic seleziona solo un oggetto del suo tipo (una freccia con Freccia, un numero con Passaggi numerati). Altrove lo strumento fa il suo lavoro, anche sopra altri oggetti.
- Gli angoli e la maniglia tonda dell'oggetto selezionato si trascinano con qualsiasi strumento. Su un oggetto ruotato gli angoli girano con l'oggetto.
- Una forma, una linea o un fumetto disegnati interamente sulla zona scura intorno all'immagine non restano: resta solo ciò che arriva sull'immagine.
- Un rettangolo o un'ellisse senza riempimento si prende dal bordo, non dall'interno vuoto.
- Filtri, evidenziatori e riflettori stanno sotto gli altri oggetti: un clic li prende solo dove non c'è nient'altro.
- Gli oggetti stanno uno sopra l'altro nell'ordine in cui li disegni. Con un oggetto selezionato, ![Porta in primo piano](icon://to-front) **Porta in primo piano** e ![Porta dietro](icon://to-back) **Porta dietro** nella barra delle proprietà lo mettono sopra tutti gli altri o sotto; ognuno è un passo di Annulla. Filtri, evidenziatori e riflettori stanno sempre sotto gli altri oggetti, quindi non hanno questi pulsanti.
- Cambiare strumento deseleziona l'oggetto (tranne quando scegli Seleziona).

## Copiare e duplicare un oggetto

- Con un oggetto selezionato, **Ctrl + C** copia l'oggetto, non tutta l'immagine, e **Ctrl + V** lo incolla un po' più in basso a destra; ogni volta che incolli di nuovo, la copia va un po' più in là. L'oggetto copiato si incolla anche in un'altra immagine aperta dopo nell'editor: nello stesso punto se ci sta tutto, altrimenti al centro, della stessa misura in pixel.
- **Ctrl + D** duplica l'oggetto selezionato, un po' più in basso a destra.
- La copia resta selezionata, con lo strumento Seleziona scelto, così la trascini subito dove vuoi. Ogni copia è un passo di Annulla. Un numero di passaggio copiato prende il numero seguente.
- Subito dopo averlo disegnato un oggetto è selezionato, quindi **Ctrl + C** copia quell'oggetto. Per copiare tutta l'immagine usa il pulsante ![Copia](icon://copy) **Copia**, oppure premi Esc per deselezionare l'oggetto e poi **Ctrl + C**.
- L'oggetto copiato non va negli appunti: si incolla solo in EyeCanSee. Una copia di tutta l'immagine o di una zona fatta dopo, anche nel visore, prende il suo posto: **Ctrl + V** incolla l'ultima cosa copiata. Se dopo aver copiato l'oggetto passi a un altro programma e quando torni negli appunti c'è un'immagine copiata in un altro programma, **Ctrl + V** incolla quell'immagine, anche se l'avevi copiata prima dell'oggetto.
- Mentre scrivi un testo, **Ctrl + C** e **Ctrl + V** copiano e incollano le lettere, e **Ctrl + D** non fa niente.

## Annullare e ripetere

![Annulla](icon://undo-2) **Annulla** (**Ctrl + Z**) e ![Ripeti](icon://redo-2) **Ripeti** (**Ctrl + Y** o **Ctrl + Maiusc + Z**) vanno avanti e indietro tra tutte le modifiche, rotazione e ritaglio compresi. Mentre scrivi in un campo di testo, **Ctrl + Z** annulla ciò che hai scritto in quel campo. L'editor tiene le ultime 1.000 modifiche, meno quando contengono immagini incollate grandi: le più vecchie se ne vanno per prime, e un passo indietro c'è sempre.

## Ridimensionare l'immagine

![Ridimensiona](icon://scaling) **Ridimensiona** (**Ctrl + Alt + I**) cambia la dimensione dell'immagine, per esempio per rimpicciolire una schermata annotata da mettere in un documento.

1. Fai clic su ![Ridimensiona](icon://scaling) **Ridimensiona**. La finestra mostra la dimensione attuale del risultato.
2. Scrivi la nuova larghezza o altezza, in **pixel** o **per cento** della dimensione attuale. Con **Mantieni le proporzioni** acceso (predefinito), l'altro lato segue.
3. Scegli il **Filtro**, se vuoi: Lanczos (il più nitido) per rimpicciolire, Catmull-Rom per ingrandire, a meno che tu non ne scelga un altro. **Pixel più vicino** tiene i bordi netti della pixel art.
4. Fai clic su **Ridimensiona** (o Invio).

Ciò che hai disegnato segue l'immagine: frecce, riquadri, testi e gli spessori delle linee crescono o calano con l'immagine, e così il ritaglio. Poi gli strumenti lavorano in pixel della nuova dimensione.

Da sapere:

- **Annulla** (**Ctrl + Z**) riporta l'immagine alla dimensione che aveva, in un passo. Ridimensionare di nuovo riparte sempre dall'originale, così l'immagine non perde qualità due volte.
- Con l'immagine ruotata di un angolo (vedi [Ruotare e ritagliare](editor-crop.md)) le proporzioni restano quelle: cambiandole verrebbe deformata.
- La nuova dimensione va nei metadati del file salvato, con la fotocamera, la data, il luogo e il resto elencato in [Salvare un'immagine modificata](editor-save.md). Una foto Ultra HDR resta HDR.
- Al massimo 20000 pixel per lato e 200 megapixel in tutto (o la misura della foto, se è più grande). Per ridimensionare molte immagini insieme usa [Convertire e ridimensionare le immagini](convert.md).

## Muoversi nell'immagine

- Rotellina del mouse (o **Ctrl + rotellina**): ingrandisce intorno al puntatore.
- **+** e **−**: ingrandiscono intorno al centro. **0** o un doppio clic: tutto in vista.
- Nella barra di stato, fai clic sulla percentuale e scrivine un'altra (per esempio **37** e **Invio**; **Esc** la lascia com'era), oppure trascina il cursore accanto, con le tacche su zoom tondi (10%, 25%, 50%, 100%, 200%…), come nel [visore](viewer.md).
- Trascina col tasto destro o centrale per spostare la vista. Con Seleziona, anche trascinare su un punto vuoto sposta la vista.
- I pulsanti ![Ingrandisci](icon://zoom-in) e ![Riduci](icon://zoom-out) sono nella barra di stato.

## Tasti

Il pulsante **Tasti** nella barra di stato elenca i tasti e i movimenti del mouse dell'editor in gruppi con un titolo, in due colonne: sotto **Adesso** quelli dello strumento in uso, poi quelli di tutti gli strumenti (**Strumenti**, **Vista**, **Modifiche**, **File**). Passaci sopra per vedere l'elenco, o fai clic per tenerlo aperto.

- ![Copia](icon://copy) **Copia** (o **Ctrl + C** senza un oggetto selezionato) mette negli appunti tutto il risultato, a piena grandezza, da incollare in un altro programma. Con Zona copia solo la zona scelta. Con un oggetto selezionato **Ctrl + C** copia l'oggetto (vedi sopra).
- **Ctrl + D** duplica l'oggetto selezionato.
- **Ctrl + R** e **Ctrl + Maiusc + R** girano l'immagine di un quarto a destra o a sinistra.
- **Ctrl + Alt + I** apre Ridimensiona.
- **Esc** fa una cosa alla volta: ferma il contagocce o un trascinamento (ciò che il trascinamento ha fatto torna com'era: l'oggetto dov'era, la vista com'era; ciò che hai fatto prima resta), finisce il testo che stai scrivendo, toglie la selezione dalla zona o dall'oggetto. Quando non c'è più niente da fermare, chiude la pagina.

## Chiudere

![Chiudi](icon://x) **Chiudi**, la ✕ della finestra o Esc chiudono la pagina. Con modifiche non salvate EyeCanSee chiede prima cosa fare: **Salva** (il salvataggio principale: una copia, come Salva copia, a meno che nelle Opzioni sia scelto Sovrascrivi; la pagina si chiude appena il file è scritto), **Salva come…** o **Non salvare**; **Annulla** torna alla pagina. Vedi [Salvare un'immagine modificata](editor-save.md). Con **La ✕ della finestra torna alla griglia** spenta nelle [Opzioni](options.md), la ✕ della finestra chiude anche EyeCanSee, dopo la stessa domanda.

## Telefoni e server

Un'immagine su un telefono o su un server si modifica in una copia su questo computer, e la barra di stato lo dice. Quando salvi, il risultato viene rimandato lì. Vedi [Salvare un'immagine modificata](editor-save.md).
