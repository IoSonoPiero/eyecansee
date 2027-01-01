# Riprodurre i video

I video compaiono nella griglia insieme alle foto, con un fotogramma del video come miniatura e il simbolo ![Video](icon://color-video). Si aprono nel visore, dove partono con l'audio. Lì si ascoltano anche i file audio.

![Riprodurre i video](../img/video.webp)

## Guardare un video

Fai doppio clic su un video, oppure selezionalo e premi **Invio**: si apre nel visore, adattato alla finestra, e parte.

- **Spazio**, un clic sul video, oppure ![Riproduci](icon://play) / ![Pausa](icon://pause) sotto il video, avviano e mettono in pausa. Con **Doppio clic nel visore** impostato su **Va a schermo intero** nelle [Opzioni](options.md), un clic avvia o mette in pausa dopo un attimo, così un doppio clic va a schermo intero senza fermare il video.
- La barra sotto il video mostra il tempo e il punto in cui sei: trascinala, o fai clic su un punto, per andare lì. Col puntatore sopra la barra, il tempo di quel punto compare prima del clic. Tieni premuto **Maiusc** mentre trascini per muoverti dieci volte più piano, e arrivare a un momento preciso.
- ![10 secondi indietro](icon://jump-back) e ![30 secondi avanti](icon://jump-on), accanto a ![Riproduci](icon://play), oppure **J** e **L**, vanno indietro di 10 secondi e avanti di 30. **Ctrl + ←** e **Ctrl + →** vanno indietro e avanti di 5 secondi.
- Un video con i capitoli (un MKV, un MP4, un audiolibro) ha un segno sulla barra del tempo all'inizio di ognuno, e col puntatore sopra la barra compare il nome del capitolo insieme al tempo. ![Capitolo precedente](icon://skip-back) e ![Capitolo successivo](icon://skip-forward), ai lati dei pulsanti dei salti, oppure **Ctrl + Pag↑** e **Ctrl + Pag↓**, vanno al capitolo precedente e a quello successivo: Precedente torna all'inizio del capitolo in cui sei, o a quello prima se sei nei suoi primi 5 secondi. Senza capitoli i due pulsanti non ci sono, e **Ctrl + Pag↑** e **Ctrl + Pag↓** vanno al file precedente e successivo, come fanno sempre **Pag↑** e **Pag↓** da soli.
- ![Velocità](icon://settings), a destra nella barra, apre il menu della velocità: 0,5×, 0,75×, **Normale**, 1,25×, 1,5×, 1,75× e 2×. **Maiusc + ,** e **Maiusc + .** la abbassano e la alzano di un passo (sono i tasti della virgola e del punto, che con Maiusc scrivono ; e :). Fuori da Normale la velocità è scritta accanto all'ingranaggio; le voci non cambiano tono. Il tempo che manca e l'ora di fine seguono la velocità. Ogni file nuovo parte a Normale.
- ![Schermo intero](icon://maximize) in fondo a destra nella barra, oppure **F11**, mostra il video da solo su tutto lo schermo, con la barra sopra l'immagine mentre muovi il mouse; lì ![Esci dallo schermo intero](icon://minimize) torna alla finestra. I file audio non hanno questo pulsante.
- Un clic sul tempo, oppure **T**, passa dal tempo con la durata ("0:42 / 2:41:18") al tempo che manca ("−2:40:36"), e viceversa. La scelta resta per i video successivi e per il prossimo avvio di EyeCanSee; all'inizio si vede la durata.
- Accanto al tempo, **Finisce alle 19:43** dice a che ora finisce il video, appena se ne conosce la durata e finisce entro 24 ore.
- In una finestra stretta prima si accorcia la barra del tempo; poi l'ora di fine e il cursore del volume le fanno posto (il pulsante ![Silenzia](icon://volume-2) resta). La finestra non si stringe oltre il punto in cui tutti i pulsanti della barra ci stanno ancora.
- **.** e **,** vanno avanti e indietro di un fotogramma, e mettono in pausa il video lì. Tornare indietro richiede più tempo, anche un secondo su un video grande: intanto la barra di stato dice **Preparo il fotogramma precedente…**, e ogni pressione viene ricordata, un fotogramma dopo l'altro.
- Alla fine resta l'ultimo fotogramma; se lo fai ripartire, il video riparte dall'inizio.

## Sottotitoli e lingua dell'audio

![Sottotitoli e lingua dell'audio](../img/video-subtitles.webp)

Un video con i sottotitoli li mostra sopra l'immagine: le tracce di sottotitoli del file (un MKV, un MP4) e i file di sottotitoli accanto al video con lo stesso nome, sul computer, su un telefono o su un server: `.srt`, `.ass`, `.ssa` o `.vtt` (per esempio `film.srt` o `film.it.srt` accanto a `film.mkv`).

- Quando il video si apre, i sottotitoli sono nella lingua che hai scelto l'ultima volta; se il file non ce l'ha, nella traccia che il file segna come forzata nella lingua dell'audio, oppure in quella che segna come predefinita; altrimenti in quella nella lingua di EyeCanSee; altrimenti in un file di sottotitoli accanto al video. Se li hai spenti, restano spenti.
- ![Sottotitoli](icon://captions), nella barra dopo la barra del tempo, apre il menu con **Spenti** e le tracce, per lingua e titolo; mentre i sottotitoli sono spenti è barrato, ![Sottotitoli spenti](icon://captions-off). **V** li spegne e li riaccende, e la barra di stato dice quale traccia è accesa.
- Un file con l'audio in due lingue o più ha accanto ![Traccia audio](icon://audio-lines), il cui menu sceglie la lingua.
- Le scelte restano per i video successivi e per il prossimo avvio di EyeCanSee.
- I pulsanti ci sono solo quando servono: Sottotitoli per un video con i sottotitoli, Traccia audio con due tracce audio o più. I file audio non hanno il pulsante Sottotitoli.
- I file `.SRT` dei droni DJI contengono la posizione e le impostazioni di ogni fotogramma, non sottotitoli: non vengono proposti (EyeCanSee li legge per i [dati del file](metadata.md)).

## Salvare un fotogramma come immagine

**Ctrl + Maiusc + S**, ![Salva il fotogramma come…](icon://file-output) **Salva il fotogramma come…** nella barra strumenti, o la stessa voce nel menu File e nel menu del clic destro, mettono in pausa il video e aprono [Salva come](save-as.md) con il fotogramma mostrato, alle dimensioni del video e ruotato come lo vedi, con i sottotitoli se sono accesi: la casella **Con i sottotitoli** sotto i metadati li toglie, e la scelta resta fino alla chiusura di EyeCanSee. Lì scegli formato, opzioni e nome; il nome proposto è quello del video con il tempo del fotogramma (per esempio `clip 1m02s345.jpg`). Dopo il salvataggio il visore resta sul video, in pausa.

Con **Metadati** su **Tutti** l'immagine tiene ciò che il video dice di sé: la fotocamera, la data e l'ora di quel fotogramma e il luogo (la traccia della dashcam in quel momento, la posizione scritta nel video o il punto di partenza di un drone). **Tutti tranne il luogo** lascia fuori il luogo.

**Ctrl + C** (anche **Modifica > Copia il fotogramma**) mette in pausa il video e mette negli appunti il fotogramma mostrato, coi sottotitoli come scelto l'ultima volta in **Salva il fotogramma come…**.

## Audio

I comandi dell'audio sono a destra della barra: ![Silenzia](icon://volume-2) toglie l'audio e ![Riattiva l'audio](icon://volume-x) lo rimette, e il cursore regola il volume da 0 a 100, di cinque in cinque, con una tacca ogni 10 e il volume scritto accanto.

- **↑** e **↓**, o la rotellina del mouse sul video, alzano e abbassano il volume di 5.
- **M** toglie e rimette l'audio.

Il volume e l'audio spento restano per i video successivi e alla prossima apertura di EyeCanSee. Su un video senza audio i due comandi sono grigi.

## Passare da un file all'altro

| Tasto | Cosa fa |
|---|---|
| →, Pag↓ | File successivo |
| ←, Backspace, Pag↑ | File precedente |
| Inizio, Fine | Primo, ultimo file |
| Esc | Torna alla griglia; chiude EyeCanSee quando **La ✕ della finestra torna alla griglia** è spenta nelle [Opzioni](options.md) |
| Invio | Torna alla griglia, anche quando Esc chiude EyeCanSee |
| Doppio clic | Torna alla griglia, oppure schermo intero e ritorno, come scelto nelle [Opzioni](options.md) |
| F11 | Schermo intero: solo il video, con la sua barra sopra l'immagine finché si muove il mouse |

Su un video che non si può riprodurre (il motore video non ancora scaricato, un file rovinato) **Spazio** passa al file successivo, come su una foto, e la rotellina, quando nelle [Opzioni](options.md) mostra l'immagine successiva, cambia file. Lì il pulsante **Tasti** elenca solo i tasti che fanno qualcosa.

**F2** rinomina il video e **Canc** lo elimina, come per le foto. Il pulsante **Tasti** nella barra di stato elenca i tasti del lettore; i tasti dei file (copia, rinomina, elimina…) sono in [Scorciatoie da tastiera](keyboard.md).

## File audio

I file audio (per esempio MP3, M4A, FLAC, Opus) compaiono nella griglia con la loro copertina e il simbolo ![Audio](icon://color-audio), oppure con una nota se non hanno copertina. Il visore li riproduce con la stessa barra e lo stesso volume; la copertina si vede come immagine.

Un video senza immagini, con solo l'audio (per esempio un MP4 di un registratore), si ascolta allo stesso modo: al posto dell'immagine il visore mostra una nota e scrive **Questo file contiene solo audio.** Non c'è niente da ruotare e nessun fotogramma da salvare o copiare, quindi quei comandi lì sono spenti.

## Il motore video

I video li riproduce mpv. Quando EyeCanSee ha bisogno di una copia sua (di solito su Windows; su Linux quando il sistema non ce l'ha, ne ha una troppo vecchia o una che non sa riprodurre H.264 e HEVC, i formati in cui registrano i telefoni), il visore propone di scaricarla la prima volta che apri un video, e in alto a destra nella barra dei menu compare il pulsante rosso **Scarica il motore video** appena la cartella aperta contiene un video o un file audio. Si scarica una volta sola. Vedi [Componenti aggiuntivi](components.md).

Fino ad allora la miniatura di un video è l'anteprima salvata dalla videocamera, quando c'è, oppure il simbolo del video con ![Download](icon://color-download).

## Da sapere

- I video su un telefono o su un server si leggono un pezzo alla volta mentre scorrono, anche da un telefono su Windows. Solo da un telefono che non permette di saltare in mezzo a un file (Windows se ne accorge alla prima lettura lenta) i video vengono prima copiati per intero, con una barra che mostra quanto ne è stato letto.
- Un file che non si riproduce dice perché in mezzo al visore, con il messaggio intero nella barra in fondo, come per una foto che non si apre: **Il file non è un video, o è rovinato**, **Non si può mostrare nessun fotogramma: il video è rovinato**, oppure, per un file di solo audio, quando non si può aprire nessuna uscita audio (nessuna scheda audio, il server dell'audio spento), **L'audio non si sente: EyeCanSee non ha trovato un'uscita audio che funziona (casse o cuffie)**, oppure, per un video la cui immagine è in un formato che il motore video non sa decodificare, **Il video usa un formato che il motore video non sa leggere**. Quando un telefono o un server smette di mandare il video (staccato, sparito), si vede il suo messaggio. Finché un telefono o un server è solo lento, il video lo aspetta, per tutto il tempo che serve; quando per 20 secondi non arrivano dati, un messaggio in mezzo al visore lo dice. Sparisce appena i dati tornano ad arrivare, e il video parte; **Invio** torna subito alle miniature.
- Un video si ruota come una foto (vedi [Ruotare e riflettere](rotate.md)); **Salva il fotogramma come…** salva il fotogramma mostrato. Per rimpicciolire o convertire un video usa [Convertire i video](convert-video.md).
- Il pannello dei metadati mostra i dati di un video selezionato: vedi [Informazioni sul file](metadata.md).
- Quali formati si riproducono: vedi [Formati supportati](formats.md).
