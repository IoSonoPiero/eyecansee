# Stampare

EyeCanSee stampa le immagini e i documenti PDF. La sua finestra **Stampa** mostra ogni foglio come verrà stampato, e lì scegli come va sulla carta e quali fogli stampare. Poi si apre la finestra di stampa del sistema, dove scegli la stampante, la carta e le copie.

![La finestra Stampa](../img/print.webp)

## Cosa si stampa

- **Nel visore**, **File > Stampa…** o **Ctrl + P** stampa l'immagine o il documento PDF mostrato, così come lo vedi: un'immagine con la rotazione mostrata, anche quando non è ancora salvata, e un PDF con i livelli che hai scelto.
- **Nella griglia**, seleziona una o più immagini e documenti PDF, poi **File > Stampa…** o **Ctrl + P**.

Ogni immagine o pagina va su un foglio a parte.

Su Linux, mentre EyeCanSee prepara la stampa, **Esc** la annulla e alla stampante non arriva niente: funziona finché le pagine non sono consegnate al sistema, anche dopo che hai premuto **Stampa** nella finestra del sistema.

Se chiudi EyeCanSee (la ✕ della finestra) mentre prepara una stampa, prima chiede. **Continua la preparazione** (evidenziato, anche **Esc**) la lascia andare avanti. **Chiudi EyeCanSee** annulla la stampa, come **Esc**, e chiude: alla stampante non arriva niente.

Su Windows i fogli vanno alla stampante uno alla volta. Per fermare la stampa annullala dalla coda di stampa del sistema (su Windows 11: **Impostazioni > Bluetooth e dispositivi > Stampanti e scanner**, la stampante, **Apri coda di stampa**): annullando a metà, qualche foglio può uscire lo stesso.

Se chiudi EyeCanSee (la ✕ della finestra) mentre i fogli vanno alla stampante, prima chiede. **Continua la stampa** (evidenziato, anche **Esc**) la lascia andare avanti. **Chiudi EyeCanSee** interrompe la stampa e chiude subito: i fogli già mandati alla stampante possono uscire lo stesso, gli altri non vengono stampati.

## La finestra Stampa

A sinistra c'è il foglio, con l'immagine o la pagina dove verrà stampata; la linea tratteggiata è il bordo a cui arriva la stampante. Sotto leggi la misura sulla carta, e tra parentesi quanto è grande rispetto alla misura vera. Con più di un foglio, le frecce mostrano gli altri.

A destra, nel primo riquadro, scegli come va tutto sui fogli. La scala, la posizione e il margine restano per la stampa successiva.

- **Scala immagini** e **Scala PDF** (ognuna solo quando ci sono immagini, o PDF, da stampare):
  - **Nessuna**: la misura vera, rimpicciolita solo se è più grande della carta. I PDF partono così: un modulo A4 esce della stessa misura. Se la stampante non arriva fino al bordo del foglio, qualche millimetro ai bordi della pagina può non uscire.
  - **Riduci alla zona stampabile**: rimpicciolisce solo ciò che supera il bordo a cui arriva la stampante. Le immagini partono così: l'immagine intera, e una piccola non viene ingrandita.
  - **Adatta alla zona stampabile**: ingrandisce o rimpicciolisce fino al bordo a cui arriva la stampante, senza tagliare niente.
  - **Riempi, tagliando i bordi**: il foglio è pieno, e ciò che esce viene tagliato. **Posizione** dice quale parte resta.
- **Posizione**: al centro, su un lato o in un angolo del foglio.
- **Margine**: lo spazio lasciato vuoto su ogni lato, in millimetri, oltre al bordo che la stampante non raggiunge. Con la scala **Nessuna** non rimpicciolisce l'immagine o la pagina: la sposta soltanto, quando la posizione è su un lato o in un angolo e sul foglio c'è spazio.

Il foglio si gira sempre come l'immagine o la pagina.

Con più di un foglio, il riquadro **Fogli da stampare** lì sotto dice quali:

- **Tutti**.
- **Solo la pagina aperta nel visore**, quando stampi da lì un file con più pagine.
- **Questi**: scrivi i loro numeri, per esempio `1-3, 5`. Sono i numeri sotto il foglio a sinistra, dal primo di tutta la stampa, anche quando ha più file.

Con più di 200 fogli la finestra dice che prepararli può essere lento e usare molta memoria.

**Stampa…** (**Invio**) apre la finestra di stampa del sistema; **Annulla** (**Esc**) chiude la finestra senza stampare. Il foglio mostrato è la carta della tua ultima stampa, A4 la prima volta: se poi scegli un'altra carta, valgono le stesse scelte e la misura può cambiare.

## Da sapere

- Di un'immagine animata il visore stampa il fotogramma mostrato, la griglia il primo.
- Di un TIFF con più pagine, la griglia stampa tutte le pagine, una per foglio; dal visore all'inizio è scelta solo la pagina mostrata, e nella finestra Stampa puoi scegliere le altre. Ogni pagina esce con la sua misura e il suo verso.
- Le miniature dentro un TIFF non contano come pagine. Di un file RAW o DNG si stampa un foglio solo.
- Se una pagina non si può leggere, le altre si stampano lo stesso e un messaggio dice quante mancano. Se il telefono con i file viene scollegato o smette di rispondere, i fogli già letti si stampano, e il messaggio dice perché e quante immagini o pagine non sono state stampate. Lo stesso succede se il telefono torna bloccato.
- I video, i file audio, i modelli 3D e i disegni CAD non si stampano: quando sono tra i file selezionati restano fuori, e la barra di stato dice quanti sono. Per stampare un modello o un disegno, salvalo prima come immagine con **Salva come…** (vedi [Salva come](save-as.md)).
- Un'immagine aperta nell'editor si stampa dopo averla salvata e aver chiuso l'editor.
- I PDF protetti da una password non si stampano dalla griglia, ed EyeCanSee lo dice: aprili nel visore, scrivi la password e stampali da lì.
- Un PDF il cui autore non permette di stamparlo resta fuori, a meno che tu non scelga altrimenti nelle [Opzioni](options.md), nella scheda **PDF**. Anche senza il motore PDF (vedi [Componenti aggiuntivi](components.md)) i documenti PDF restano fuori.
- Un documento PDF senza pagine resta fuori, ed EyeCanSee lo dice.
- Su Linux la finestra di stampa del sistema è quella del desktop: dove il desktop non ne offre una, EyeCanSee lo dice e non stampa.
