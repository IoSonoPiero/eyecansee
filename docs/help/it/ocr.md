# Riconoscere il testo (OCR)

Legge le parole di un PDF scansionato o di un'immagine. Un PDF scansionato diventa cercabile: le pagine si vedono come prima, e il testo si seleziona, si copia e si cerca. Da un'immagine puoi fare un PDF con il testo, oppure copiare solo le parole.

Tutto avviene sul tuo computer: i documenti, le immagini e il testo letto non vengono mandati a nessuno. Internet serve solo per scaricare il motore OCR e le lingue.

![La finestra Riconosci il testo](../img/ocr.webp)

## Rendere cercabile un PDF scansionato

1. Seleziona il PDF nella griglia, oppure aprilo nel visore.
2. Scegli **Strumenti > Riconosci il testo…**, oppure la stessa voce nel menu del tasto destro.
3. La prima volta la finestra elenca che cosa manca (motori e lingue) e quanto pesa: spunta le lingue del documento e premi **Scarica**. Poi si vedono le pagine.
4. Fai le tue scelte a destra e premi **Riconosci** (**Invio**).

A sinistra c'è l'anteprima del documento: le frecce lì sotto passano da una pagina all'altra. Le scelte della finestra restano per la volta dopo.

Mentre EyeCanSee legge, un riquadro in basso a destra dice a che pagina è, e intanto puoi continuare a usare il programma. **Annulla** ferma tutto, e non viene salvato niente. Alla fine la barra di stato dice il nome del PDF salvato; il suo testo si seleziona, si copia e si cerca come in ogni altro PDF (vedi [Documenti PDF](pdf.md)).

Se chiudi EyeCanSee (la ✕ della finestra) mentre legge, prima chiede. **Continua il riconoscimento** (evidenziato, anche **Esc**) lo lascia andare avanti. **Chiudi EyeCanSee** lo annulla, e nessun file viene toccato.

## Le scelte della finestra

**Lingue del documento**

- Spunta le lingue in cui è scritto il documento, anche più di una. L'elenco mostra quelle che hai già.
- **Aggiungi lingue…** apre **Opzioni > OCR**. Quando torni, le lingue che hai scaricato lì sono già spuntate.
- **Lingua principale** compare con due o più lingue spuntate: scegli quella della maggior parte del testo.

**Qualità**

- **Veloce**, la scelta di partenza: file piccoli da scaricare, lettura più rapida.
- **Migliore**: file più grandi, lettura più lunga.
- Se hai tutte le lingue spuntate in una sola delle due qualità, la finestra passa da sola a quella. Se la qualità la scegli tu, resta la tua.

**Pagine**

- **Ruota le pagine girate** (accesa): le pagine lette che sono di lato o capovolte vengono messe nel verso giusto.
- **Salta le pagine che hanno già testo** (accesa): quelle pagine restano come sono. Una scansione che di scritto ha solo il numero di pagina o un timbro viene letta lo stesso. Se togli la spunta vengono lette tutte le pagine, e le parole che c'erano già non si ripetono.

**Salva**

- **In un file nuovo, accanto**: da `scansione.pdf` nasce `scansione (con testo).pdf`, nella stessa cartella. L'originale non cambia. Se alla fine è ancora aperto nel visore, al suo posto si apre il file nuovo, alla stessa pagina e con lo stesso zoom.
- **Al posto dell'originale (va nel Cestino)**: il PDF con il testo prende il nome e il posto dell'originale. **Ctrl + Z** subito dopo, nella griglia o con quel PDF aperto, riporta l'originale, come dopo il **Salva** di **Modifica pagine…** (vedi [Documenti PDF](pdf.md)). Se nelle [Opzioni](options.md) hai scelto di eliminare definitivamente, qui c'è scritto **Al posto dell'originale (viene eliminato per sempre)**, e prima di cominciare EyeCanSee chiede conferma.

## Salvare un'immagine come PDF con il testo

**Riconosci il testo…** su un'immagine, per esempio la foto di un foglio, crea un PDF accanto: da `foglio.jpg` nasce `foglio.pdf`. L'immagine resta al suo posto. Un TIFF con più pagine diventa un solo PDF con tutte le sue pagine.

Un file nuovo non prende mai il posto di uno già presente: se il nome è già preso, viene aggiunto " (2)".

## Copiare il testo di un'immagine

- **Di tutta l'immagine**: **Modifica > Copia il testo**, oppure la stessa voce nel menu del tasto destro, nella griglia e nel visore.
- **Di una parte**: nel visore scegli **Copia il testo di un riquadro**, negli stessi menu, e trascina un riquadro intorno al testo. **Esc** annulla.

Il testo va negli appunti, e la barra di stato dice **Testo copiato**, con le lingue usate. Sono le lingue e la qualità scelte l'ultima volta; la prima volta una piccola finestra te le chiede.

Per cambiarle c'è **Copia il testo in altre lingue…**, negli stessi menu: la piccola finestra si apre con le lingue usate già spuntate, e **Copia il testo** rilegge la stessa immagine. Nel visore, dopo **Copia il testo di un riquadro**, rilegge lo stesso riquadro.

Di un TIFF con più pagine il visore copia il testo della pagina mostrata, la griglia quello della prima.

## Le lingue: Opzioni > OCR

In **Strumenti > Opzioni… > OCR** ogni lingua ha una riga e due versioni, **Veloce** e **Migliore**. Puoi averne una o tutte e due.

![La scheda OCR delle Opzioni](../img/options-ocr.webp)

| Nella casella | Un clic |
|---|---|
| Una freccia e il peso | Scarica quella versione |
| La percentuale e ![Annulla](icon://x) | Annulla lo scaricamento |
| ![Scaricata](icon://check) | Ce l'hai già: un clic la toglie |
| ![Aggiorna](icon://refresh-cw), accanto a ![Scaricata](icon://check) | C'è un file più nuovo: un clic la aggiorna |

- **Cerca una lingua…**: scrivi una parte del nome, e restano solo le lingue che corrispondono.
- In cima, sotto **Scaricate**, ci sono le lingue che hai; sotto **Altre lingue** tutte le altre.
- In fondo, sotto **Non trovi la lingua? Scegli l'alfabeto**, ci sono gli alfabeti: Latino, Cirillico, Arabo e altri. Un alfabeto legge le lingue scritte con quelle lettere. Nella finestra **Riconosci il testo** si chiama, per esempio, **Alfabeto: Latino**.
- Uno scaricamento va avanti anche se chiudi le Opzioni.

## Il motore OCR

Il motore che legge il testo è un componente aggiuntivo. Lo propone la finestra **Riconosci il testo** la prima volta. Quando manca, o ce n'è uno più nuovo, una riga in cima a **Opzioni > OCR** lo scarica o lo aggiorna. Per un PDF serve anche il motore PDF, che la finestra scarica insieme.

Dove vanno i file, e come si toglie il motore, è scritto in [Componenti aggiuntivi](components.md).
