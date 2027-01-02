# Colori, linee e contagocce

La barra delle proprietà, in alto, contiene lo stile di ciò che disegni: colore, spessore, opacità e tipo di tratto. Cambia con lo strumento.

![Colori, linee e contagocce](../img/editor-props.webp)

## Prossimo oggetto o oggetto selezionato

La barra comincia con una di queste due scritte:

- **Prossimo oggetto:** non c'è niente di selezionato. Lo stile vale per il prossimo oggetto che disegni con questo strumento.
- **Oggetto selezionato:** le modifiche vanno all'oggetto selezionato e restano per i prossimi dello stesso tipo.

EyeCanSee ricorda l'ultimo stile di ogni tipo di oggetto, anche dopo la chiusura. Gli spessori restano in proporzione all'immagine, così una linea si vede uguale su una foto piccola e su una grande.

## Colori

- Otto colori pronti: rosso, arancione, giallo, verde, blu, viola, nero e bianco. Quello in uso è cerchiato.
- **Altro colore**: il pulsante dopo di loro apre un selettore di colore. È cerchiato quando il colore in uso non è uno degli otto.
- Rettangoli, ellissi e fumetti hanno due righe: **Bordo:** e **Riempimento:**. Il riempimento può anche mancare (il quadratino bianco barrato di rosso).
- Un fumetto ha anche il colore delle sue **Lettere:**.
- Accanto a ogni colore c'è il suo contagocce.

## Spessore, dimensione e opacità

- **Spessore**: quanto sono grosse linee e bordi, in pixel dell'immagine. Per una lente, 0 vuol dire nessun bordo.
- **Dimensione**: per testi, numeri di passaggio e timbri.
- **Opacità**: dal 5% al 100%. Per un riflettore il cursore si chiama **Intensità**: quanto si scurisce il resto.
- L'evidenziatore e la copertura non hanno spessore: sono grandi quanto li trascini. La copertura non ha opacità: è sempre piena.

## Tratto

Linee, frecce, tratti a mano libera, rettangoli ed ellissi possono essere ![Continuo](icon://line-solid) **Continuo**, ![Tratteggiato](icon://line-dashed) **Tratteggiato** o ![Puntinato](icon://line-dotted) **Puntinato**.

## Il contagocce

![Contagocce](icon://pipette) prende un colore dall'immagine, compreso ciò che ci è disegnato sopra. Il colore preso va a quello che il contagocce ha accanto: il bordo, il riempimento, le lettere di un fumetto, il contorno o lo sfondo di un testo. Se il riempimento manca, il suo contagocce lo accende.

1. Fai clic sul contagocce accanto al colore da cambiare, o premi **I** per il primo della barra.
2. Muoviti sopra l'immagine. Un riquadro accanto al puntatore mostra una lente con i pixel intorno (quello preso è incorniciato), il colore nuovo sopra quello in uso, e i suoi codici esadecimale, RGB e HSL.
3. Scegli **1 px**, **3×3** o **5×5**: un pixel, o la media dei pixel intorno.
4. Fai clic. Il colore va accanto al contagocce acceso, il suo codice esadecimale va negli appunti, e la barra di stato mostra i codici per qualche secondo.

Esc annulla. Con uno strumento di disegno, **Alt + clic** prende subito un colore, per il primo della barra, e lo strumento resta.

## Colori presi

![Colori presi](../img/editor-taken.webp)

Il pulsante dopo i colori mostra l'ultimo colore preso. Aprilo per l'elenco degli ultimi dieci, il più recente in alto; restano anche dopo la chiusura.

- Clic su un valore: lo copia così com'è scritto, esadecimale, RGB o HSL.
- **Bordo**, **Riempimento**, **Lettere**: usano lì il colore. Con un colore solo c'è **Usa**.
- **Svuota** toglie tutti i colori dall'elenco.
- Con la tastiera: **Invio** sul pulsante apre l'elenco, **Tab** e **Maiusc + Tab** passano da una voce all'altra, **Invio** copia il valore o usa il colore, **Esc** chiude l'elenco.

## Colori da qualsiasi punto dello schermo

- **Linux**: il pulsante di un contagocce apre il selettore di colore del sistema, per prendere un colore da qualsiasi punto dello schermo; **Maiusc + I** fa lo stesso per il primo colore della barra. **I** lo prende sull'immagine, con il riquadro.
- **Windows**: il contagocce prende un colore dall'immagine. Per prenderne uno altrove sullo schermo, premi il pulsante del mouse sull'immagine e rilascialo dove c'è il colore; il riquadro mostra il colore sotto il puntatore.

Il contagocce è nella barra solo dove c'è un colore da scegliere: non con Seleziona quando non c'è niente di selezionato, non per un riflettore, un filtro o una zona incollata, non con Ruota e ritaglia.
