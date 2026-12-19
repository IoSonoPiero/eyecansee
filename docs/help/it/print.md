# Stampare

EyeCanSee stampa le immagini e i documenti PDF con la finestra di stampa del sistema, dove scegli la stampante, la carta, le copie e le pagine.

## Cosa si stampa

- **Nel visore**, **File > Stampa…** o **Ctrl + P** stampa l'immagine o il documento PDF mostrato, così come lo vedi: un'immagine con la rotazione mostrata, anche quando non è ancora salvata, e un PDF con i livelli che hai scelto.
- **Nella griglia**, seleziona una o più immagini e documenti PDF, poi **File > Stampa…** o **Ctrl + P**.

Ogni immagine o pagina va su un foglio a parte. Con più di 20 fogli EyeCanSee prima chiede se stamparli tutti; con più di 200 dice anche che prepararli può essere lento e usare molta memoria.

Su Linux, mentre EyeCanSee prepara la stampa, **Esc** la annulla e alla stampante non arriva niente: funziona finché le pagine non sono consegnate al sistema, anche dopo che hai premuto **Stampa**.

Se chiudi EyeCanSee (la ✕ della finestra) mentre prepara una stampa, prima chiede. **Continua la preparazione** (evidenziato, anche **Esc**) la lascia andare avanti. **Chiudi EyeCanSee** annulla la stampa, come **Esc**, e chiude: alla stampante non arriva niente.

Su Windows i fogli vanno alla stampante uno alla volta. Per fermare la stampa annullala dalla coda di stampa del sistema (su Windows 11: **Impostazioni > Bluetooth e dispositivi > Stampanti e scanner**, la stampante, **Apri coda di stampa**): annullando a metà, qualche foglio può uscire lo stesso.

Se chiudi EyeCanSee (la ✕ della finestra) mentre i fogli vanno alla stampante, prima chiede. **Continua la stampa** (evidenziato, anche **Esc**) la lascia andare avanti. **Chiudi EyeCanSee** interrompe la stampa e chiude subito: i fogli già mandati alla stampante possono uscire lo stesso, gli altri non vengono stampati.

## Come va sul foglio

- Il foglio si gira come l'immagine. L'immagine si stampa intera, senza tagliare niente, e una piccola non viene ingrandita per riempire il foglio.
- Un PDF si stampa alla sua misura vera: un modulo A4 esce della stessa misura. Se la stampante non arriva fino al bordo del foglio, qualche millimetro ai bordi della pagina può non uscire: in **Opzioni > PDF**, **Scala di stampa**, scegli **Riduci alla zona stampabile** o **Adatta alla zona stampabile**.

## Da sapere

- Di un'immagine animata il visore stampa il fotogramma mostrato, la griglia il primo.
- Dalla griglia, di un TIFF con più pagine si stampano tutte le pagine, una per foglio; dal visore solo la pagina mostrata. Ogni pagina esce con la sua misura e il suo verso.
- Le miniature dentro un TIFF non contano come pagine. Di un file RAW o DNG si stampa un foglio solo.
- Se una pagina non si può leggere, le altre si stampano lo stesso e un messaggio dice quante mancano.
- I video, i file audio, i modelli 3D e i disegni CAD non si stampano: quando sono tra i file selezionati restano fuori, e la barra di stato dice quanti sono. Per stampare un modello o un disegno, salvalo prima come immagine con **Salva come…** (vedi [Salva come](save-as.md)).
- Un'immagine aperta nell'editor si stampa dopo averla salvata e aver chiuso l'editor.
- I PDF protetti da una password non si stampano dalla griglia, ed EyeCanSee lo dice: aprili nel visore, scrivi la password e stampali da lì.
- Un PDF il cui autore non permette di stamparlo resta fuori, a meno che tu non scelga altrimenti nelle [Opzioni](options.md), nella scheda **PDF**. Anche senza il motore PDF (vedi [Componenti aggiuntivi](components.md)) i documenti PDF restano fuori.
- Un documento PDF senza pagine resta fuori, ed EyeCanSee lo dice.
- Su Linux la finestra di stampa è quella del desktop: dove il desktop non ne offre una, EyeCanSee lo dice e non stampa.
