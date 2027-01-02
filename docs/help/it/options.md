# Opzioni

Le opzioni cambiano come EyeCanSee si avvia, il suo aspetto, come passa da un'immagine all'altra, come elimina, come mostra il carosello, come riproduce i video, come salva l'editor e se scrive un registro di diagnosi.

## Aprire le opzioni

Scegli **Strumenti > Opzioni…** (![Opzioni…](icon://settings)); nell'editor, che non ha la barra dei menu, **Opzioni…** sta in fondo al menu della freccia accanto a Salva copia ([Salvare un'immagine modificata](editor-save.md)). La finestra è divisa in schede: **Generale**, **Aspetto**, **Visore**, **Carosello**, **Video**, **PDF**, **OCR**, **Editor**, **Ridimensiona**, **Eliminazione**, **Miniature**, **Diagnosi** e **Componenti aggiuntivi**, in colonna a sinistra. Passando sopra molte opzioni compare una breve spiegazione. **Esc** o la ✕ della finestra la chiudono.

Ogni modifica viene salvata subito in `settings.json`: in `~/.config/eyecansee` su Linux e in `%APPDATA%\eyecansee` su Windows. È un file di testo che puoi anche modificare a mano. Se EyeCanSee non riesce a leggerlo (per esempio perché è stato salvato in UTF-16 o non è JSON valido), il file viene messo da parte come `settings.json.bad` ed EyeCanSee parte con le impostazioni predefinite. Se il file non si può mettere da parte, oppure c'è ma non si riesce ad aprirlo (per esempio mentre un altro programma lo tiene aperto), EyeCanSee parte con le impostazioni predefinite, lascia il file com'è e te lo dice in fondo alla finestra: le modifiche che fai valgono finché non lo chiudi, poi si perdono. Se invece riesce a leggerlo ma non conosce uno dei valori, quell'impostazione prende il valore predefinito e le altre restano; una copia del file com'era va in `settings.json.bad`.

Su Windows **Strumenti > Crea icona sul desktop**, appena sopra **Opzioni…**, mette un'icona di EyeCanSee sul desktop. Se c'è già un'icona che avvia questa copia, la voce è grigia e, col mouse sopra, dice perché. La copia del Microsoft Store riceve un'icona come quella trascinata da Start; la disinstallazione della copia dell'installer toglie anche l'icona creata da questa voce, mentre quella della copia del Microsoft Store lascia la sua icona sul desktop, da cancellare a mano.

![Opzioni](../img/options.webp)

## Generale

- **Riapri l'ultima cartella all'avvio** (accesa): quando EyeCanSee parte senza una cartella, per esempio dal menu delle applicazioni, apre la cartella che stavi guardando alla chiusura. Se quella cartella non esiste più, o il suo disco o telefono non è collegato, apre la tua cartella home. Un server salvato si apre con la sua password salvata; un server FTP con un utente non salvato apre **File > Apri indirizzo…** con tutto compilato tranne la password.
- **Ricorda fin dove eri arrivato in ogni cartella** (spenta): tornando in una cartella già vista, la griglia riparte da dove l'avevi lasciata. Vale finché EyeCanSee resta aperto.
- **Mostra un suggerimento all'avvio** (accesa): una volta al giorno, all'avvio di EyeCanSee, una finestra mostra una cosa che il programma sa fare (vedi [Per cominciare](start.md)). Si spegne anche da **Non mostrare più all'avvio** in quella finestra.
- **Finestra all'avvio**: **Dimensione normale**, **Massimizzata** (riempie lo schermo lasciando visibili le barre del sistema) o **Dimensione che aveva alla chiusura** (il valore predefinito; se era massimizzata, si riapre massimizzata; al primo avvio una dimensione non c'è ancora, e la finestra si apre alla dimensione normale). Su Windows la finestra non massimizzata si apre al centro dell'area libera del suo schermo, sopra la barra delle applicazioni, e più piccola se non ci sta.
- **Lingua**: **Come il sistema** (inglese se la lingua del sistema non c'è) o una delle lingue elencate, ognuna scritta nella sua lingua. La modifica vale subito, anche per questa guida.
- **Tempo per il doppio clic** (0,3 secondi): quanto tempo hai per fare il secondo clic, da 0,2 a 0,6 secondi. Aumentalo se i tuoi doppi clic non vengono riconosciuti. La modifica vale subito, in tutto EyeCanSee. Con **Doppio clic nel visore** impostato su **Va a schermo intero**, un clic su un video aspetta questo tempo prima di mettere in pausa o riprodurre.
- **Controlla gli aggiornamenti all'avvio** (accesa): vedi [Aggiornamenti](updates.md). Non compare nel Flatpak, nel pacchetto Fedora né nella copia installata con Scoop, aggiornati dal sistema; nella copia del Microsoft Store chiede allo Store.
- **Conta questa copia tra quelle in uso** (spenta): vedi [Aggiornamenti](updates.md).
- **Rendi EyeCanSee predefinito…** (solo su Windows): apre la pagina di EyeCanSee in **Impostazioni > App > App predefinite** di Windows, dove scegli i tipi di file che EyeCanSee apre. Su Windows 10 si apre la pagina generale **App predefinite**: scegli **Configura le impostazioni predefinite in base all'app**, poi **EyeCanSee**, poi **Gestisci**. Windows lascia fare questa scelta solo a te: EyeCanSee non la cambia mai da solo. La copia dell'installer e quella del Microsoft Store compaiono lì con tutti i tipi che EyeCanSee apre. La copia zip non scrive nulla nel sistema, quindi Windows non la elenca: il pulsante spiega come sceglierla da un file, con **Apri con > Scegli un'altra app**, poi **Scegli un'app nel PC**, il file **eyecansee.exe** nella sua cartella, e **Sempre**. Fa lo stesso per una copia installata la cui registrazione è stata tolta da Windows. La prima volta che EyeCanSee si avvia, la copia dell'installer e quella dello Store mostrano lo stesso pulsante in una pagina sua.

La copia dell'installer aggiunge anche **Apri con EyeCanSee** al menu del clic destro sui file che EyeCanSee apre, qualunque programma li apra di solito: su Windows 11 sta sotto **Mostra altre opzioni**. La disinstallazione di EyeCanSee toglie la voce e toglie EyeCanSee dalle App predefinite.

## Aspetto

- **Colori**: **Come il sistema** (chiari o scuri come il sistema, e lo seguono quando cambia), **Chiari** o **Scuri**. La modifica vale subito.
- **Ammorbidisci le immagini mostrate sotto il 100%** (accesa): un'immagine mostrata più piccola dei suoi pixel viene filtrata, così i bordi restano lisci e i dettagli fini (erba, capelli, righe sottili) non diventano grana o strisce; nel visore, nel carosello, nell'editor e nelle miniature. Spenta, le immagini si vedono come fino alla versione 0.76, un po' più nitide ma con scalini e grana. Sopra il 100% non cambia nulla. La modifica vale subito. Sotto, il filtro: **Preciso** (predefinito), quasi senza disegni falsi sui dettagli più fini, ma con più lavoro per la scheda video; **Veloce**, il più leggero per la scheda video, ma su motivi molto fitti possono restare disegni appena visibili che nell'immagine non ci sono; **Morbido**, come Preciso, ma con meno aloni intorno ai bordi e un po' meno nitido.
- **Grafica: disegna con** (solo su Windows): **DirectX 12** (predefinito) o **Vulkan**, i due modi in cui EyeCanSee può disegnare sulla scheda video. Con DirectX 12 la schermata non lampeggia entrando a schermo intero (F11, carosello). Vulkan è quello usato da EyeCanSee fino alla versione 0.76: da scegliere se con DirectX 12 immagini o video non si vedono bene. La modifica vale dal prossimo avvio di EyeCanSee. Se un avvio con Vulkan si interrompe prima di mostrare la finestra (un driver della scheda video che chiude EyeCanSee), l'avvio successivo torna da solo a DirectX 12, lo rimette qui e lo dice. Se la scheda video non sa disegnare nemmeno con DirectX 12, EyeCanSee disegna senza la scheda, più lentamente, e all'avvio in cui se ne accorge dice di aggiornare il driver; scegliendo Vulkan qui si riprova la scheda (vedi [Scheda video](limits.md)).

## Visore

- **Dopo l'ultima immagine ricomincia dalla prima** (spenta): andando indietro dalla prima immagine, mostra l'ultima. Spenta: il visore si ferma alla prima e all'ultima immagine.
- **La ✕ della finestra torna alla griglia** (accesa): la ✕ in alto a destra fa come Esc, un passo alla volta: prima chiude l'editor, poi il visore, poi EyeCanSee. Spenta, la ✕ chiude EyeCanSee anche dal visore e dall'editor, e lo stesso fa **Esc** nel visore (dalla versione 0.78; a schermo intero il primo Esc esce dallo schermo intero, e tenere premuto Esc non chiude EyeCanSee); con modifiche non salvate chiede una volta sola se salvarle. Esc nell'editor chiude comunque solo l'editor, e **Invio** nel visore torna sempre alla griglia.
- **Rotellina del mouse nel visore**: **Ingrandisce e rimpicciolisce** (predefinita) oppure **Mostra l'immagine successiva o precedente**. Tenendo premuto Ctrl, la rotellina ingrandisce sempre. Quando mostra l'immagine successiva, cambia file anche su un file che il visore non può mostrare: un PDF o un video il cui motore non è ancora scaricato, o un file rovinato.
- **Doppio clic nel visore**: **Torna alla griglia** (predefinita) oppure **Va a schermo intero**: allora a schermo intero un altro doppio clic torna alla finestra, come Esc. Mentre misuri, il doppio clic serve alla misura.
- **Ingrandimento massimo nel visore** (2000% come valore predefinito): fin dove la rotellina e **+** possono ingrandire un'immagine. A 100% un pixel dell'immagine occupa un pixel dello schermo (per un disegno SVG più piccolo di 2048 pixel, uno dei 2048 pixel a cui viene disegnato).

## Carosello

- **Ogni immagine resta per** un certo numero di secondi (5 come valore predefinito).
- **Passaggio tra le immagini**: **Nessuno (stacco netto)**, **Dissolvenza incrociata** (predefinito), **Dissolvenza al nero**, **Scorrimento**, **Zoom e dissolvenza**.
- **Ricomincia dopo l'ultima immagine** (accesa).

Vedi [Carosello](slideshow.md).

## Video

**Motore video (libmpv) e FFmpeg da usare**: libmpv riproduce i video, FFmpeg li converte. Quelli del sistema sono, su Linux, i pacchetti della distribuzione, meglio integrati con la scheda video; su Windows, una copia accanto al programma.

- **Automatica: il migliore per questo computer** (predefinita): quelli del sistema quando sono abbastanza recenti e sanno riprodurre H.264 e HEVC, i formati in cui registrano i telefoni, altrimenti quelli scaricati; per FFmpeg anche quello scaricato quando fa fare più lavoro alla scheda video.
- **Sempre di sistema, qualunque versione sia**: non si scarica niente.
- **Sempre quello scaricato**.

La scheda mostra anche quali sono in uso adesso, con le loro versioni. Le modifiche valgono dal prossimo avvio di EyeCanSee. Vedi [Componenti aggiuntivi](components.md).

## PDF

**App predefinita**

- **Apri i documenti PDF con EyeCanSee** (su Linux, con il motore PDF scaricato): il doppio clic su un PDF apre EyeCanSee. La casella mostra quello che fa adesso il sistema, anche quando hai scelto un altro programma da un'altra parte. Se la togli, i PDF tornano al programma di prima. C'è nel pacchetto Fedora, nella copia installata con `install-linux.sh` e nel Flatpak; nell'AppImage solo se l'hai aggiunta al menu delle applicazioni.

**Divieti del documento**

- **Rispetta il divieto di stampa, quando il PDF lo chiede** (accesa): un PDF il cui autore non permette di stamparlo non si stampa. Nel visore **File > Stampa…** è grigia e dice perché; nella griglia il PDF resta fuori dalla stampa e la barra di stato lo dice, e se sono scelti solo PDF così la finestra di stampa non si apre. Spenta: si stampa lo stesso.
- **Rispetta il divieto di copiare il testo, quando il PDF lo chiede** (accesa): il testo di un PDF il cui autore non permette di copiarlo si seleziona e si cerca, ma **Ctrl + C** non copia nulla e la barra di stato dice perché. Spenta: si copia lo stesso.
- **Rispetta il divieto di modifica, quando il PDF lo chiede** (accesa): le pagine di un PDF il cui autore non permette di modificarlo si guardano in **Modifica pagine…**, ma non si ruotano, non si spostano, non si tolgono e non si estraggono, e una riga in cima dice perché. Spenta: si modificano lo stesso. Vedi [Documenti PDF](pdf.md).
- La password per aprire un PDF non è uno di questi divieti: serve sempre.

**Rotellina del mouse**

- Su un [documento PDF](pdf.md) la rotellina scorre sempre le pagine; **Ctrl** + rotellina ingrandisce.

Come vanno le pagine sulla carta si sceglie nella finestra Stampa: vedi [Stampare](print.md).

## OCR

Le lingue per riconoscere il testo nelle immagini e nei PDF scansionati: qui si scaricano, si aggiornano e si tolgono, ognuna in due versioni, **Veloce** e **Migliore**. **Cerca una lingua…** mostra solo quelle che corrispondono a ciò che scrivi. Vedi [Riconoscere il testo (OCR)](ocr.md).

## Editor

- **Pulsante principale di salvataggio (anche Ctrl + S)**: **Salva copia** (predefinito) o **Sovrascrivi l'originale**. L'altro resta nel menu della freccia accanto; anche **Salva** nella domanda alla chiusura segue la stessa scelta. Dove l'originale non si può sovrascrivere (HEIC, RAW…) il pulsante principale è Salva copia.
- **Dopo il salvataggio**: cosa succede dopo **Salva copia**, **Aggiorna copia** o **Sovrascrivi l'originale…**. **Resta nell'editor** (predefinito): l'editor resta aperto per continuare a modificare. **Torna dov'eri (miniature o visore)**: l'editor si chiude appena il file è scritto; se l'avevi aperto dalla griglia, la griglia seleziona l'immagine salvata; se l'avevi aperto dal visore, il visore la mostra. **Torna alle miniature**: l'editor si chiude e torni sempre alle miniature con l'immagine salvata selezionata, anche se l'avevi aperto dal visore.

Vedi [Salvare un'immagine modificata](editor-save.md).

## Ridimensiona

Le misure di **Ridimensiona**, nel menu del clic destro sulle miniature e in **Strumenti** (vedi [Convertire e ridimensionare le immagini](convert.md)). Quelle predefinite sono **Piccola** (lato lungo 1280 px), **Media** (lato lungo 1920 px), **Grande** (lato lungo 2560 px) e **Metà** (50%).

Ogni riga è una misura: il suo **Nome** (può restare vuoto: il menu mostra allora solo la misura), il tipo (**Percentuale dell'originale**, **Entro**, **Lato lungo**, **Lato corto**, **Larghezza**, **Altezza**, **Misura esatta, tagliata al centro**, **Misura esatta, deformata**) e i pixel o la percentuale. ![Togli](icon://x) la toglie, **Aggiungi** ne aggiunge una, **Rimetti quelle di partenza** rimette le quattro misure iniziali. Finché non le cambi, i loro nomi seguono la lingua di EyeCanSee.

## Eliminazione

- **Elimina definitivamente i file di questo computer, senza cestino (pericoloso)** (spenta): i file eliminati non si possono recuperare.
- **Eliminare su telefoni e server (non hanno un cestino)**: **Sposta nella cartella nascosta .EyeCanSee-trash accanto al file** (predefinita) oppure **Elimina definitivamente**.

Vedi [Eliminare e cestino](delete.md).

## Miniature

- **Sotto le miniature**: cosa viene scritto sotto ogni miniatura. **Nome**, **Dimensioni in pixel**, **Peso**, **Data**, **Durata** e **Numero e revisione del disegno**, tutte spuntate in modo predefinito. Dimensioni e peso stanno su una riga ("1920 × 1080 · 350 KB"; per un disegno DWG o DXF prima il suo numero e la revisione, "A-101 rev. C · 350 KB", dal cartiglio o altrimenti dal titolo e dal numero di revisione del disegno), la data e la durata di video e audio sulla riga sotto; con le miniature piccole resta solo il nome. La data è quella dello scatto, se il file la dice, altrimenti quella di modifica del file: passandoci sopra col mouse, un suggerimento dice quale delle due ("Scattata il…" o "Ultima modifica: …"). Dimensioni e data di scatto vengono lette da ogni foto e conservate insieme alla sua miniatura, così la volta dopo arrivano subito, anche da telefoni e server. Le dimensioni, la data di registrazione e la durata di un video o di un file audio vengono lette una volta, come le legge il riquadro File, e conservate allo stesso modo; il suggerimento sulla sua data dice "Registrato il…".
- **Pulizia della cache delle miniature** (spenta): una volta a ogni avvio, per ogni indirizzo che apri, toglie le miniature delle immagini eliminate e rifà quelle delle immagini cambiate; poi toglie le miniature che non usi da più tempo finché la cache sta entro il **Limite della cache** (1024 MB come valore predefinito). Le cartelle che non si trovano o non si raggiungono vengono saltate, così un disco scollegato o un NAS spento non perdono le loro miniature.
- **Svuota la cache delle miniature…**: elimina tutte le miniature salvate, dopo una conferma che dice quante sono e quanto spazio si libera. Le tue immagini non vengono toccate: le miniature della cartella aperta vengono rifatte subito, le altre quando apri la loro cartella.
- **Spazio per le copie dei file aperti da telefoni e server** (2 GB come valore predefinito), in **MB** o **GB**: un'immagine, un modello 3D o un disegno aperto da un telefono o da un server viene tenuto su questo computer, e riaperto da lì finché non è cambiato (vedi [Dischi e chiavette](devices.md)). Quando le copie riempiono lo spazio, si eliminano quelle che non apri da più tempo; quelle delle immagini aperte in quel momento restano fino alla chiusura di EyeCanSee, anche oltre lo spazio. Con 0 nessuna copia resta dopo la chiusura di EyeCanSee. Cambiando l'unità lo spazio resta lo stesso (2 GB diventano 2048 MB).
- **Elimina le copie…**: elimina tutte le copie, dopo una conferma che dice quante sono e quanto spazio si libera. I file sui telefoni e sui server non vengono toccati: si scaricano di nuovo la volta dopo che li apri. Una copia che non si riesce a eliminare resta contata nella conferma, non si apre più, ed EyeCanSee riprova a eliminarla la volta dopo e quando lo chiudi.

## Diagnosi

- **Scrivi un registro di diagnosi, dal prossimo avvio** (spento): ogni avvio di EyeCanSee scrive poi ciò che fa in un file suo, `eyecansee-<data>_<ora>.log`, con in testa la versione, il sistema e la scheda video, e gli errori che incontra, e ciò che riceve dalla tastiera e dal mouse: i tasti premuti, con Ctrl, Alt e Maiusc, i clic e la rotellina. Un tasto che scrive un carattere ha il suo nome solo in una scorciatoia con Ctrl o Alt: altrimenti, solo quanti caratteri. Allegalo quando segnali un problema. Il registro contiene i nomi delle cartelle e dei file che apri, gli indirizzi e i nomi utente dei tuoi server e i numeri di serie dei tuoi telefoni: leggilo prima di allegarlo a una segnalazione pubblica. Un file che arriva a 5 MB continua in uno nuovo, e si tengono solo i 10 file più recenti: i più vecchi si cancellano. Un avvio che passa soltanto un file all'EyeCanSee già aperto non scrive nessun registro. Ogni riga comincia coi secondi dall'avvio e col numero del processo che l'ha scritta: ogni finestra di EyeCanSee è un processo a sé.
- **Apri la cartella dei registri**: la cartella nel file manager. È `logs` nella cartella dei dati di EyeCanSee: `~/.local/share/eyecansee/logs` su Linux, `%LOCALAPPDATA%\eyecansee\logs` su Windows.

La scheda dice anche in quale file scrive questa sessione. Se è impostata la variabile d'ambiente `EYECANSEE_LOG`, decide lei dove va il registro (`1` sull'uscita degli errori, altrimenti il file che nomina) e l'interruttore è grigio.

Altre due variabili d'ambiente aiutano quando la scheda video disegna male, dal prossimo avvio di EyeCanSee: con `EYECANSEE_NO_GPU_3D=1` i modelli 3D li disegna il processore invece della scheda video, come su un computer senza una scheda video che EyeCanSee può usare (vedi [Modelli 3D](model-3d.md)); con `WGPU_POWER_PREF=low` EyeCanSee disegna sulla scheda video integrata di un computer che ne ha due, invece che su quella più veloce.

## Componenti aggiuntivi

I componenti di EyeCanSee che si scaricano solo se li vuoi (il motore video, FFmpeg, il motore CAD, il motore PDF, il motore OCR e, su Windows, i formati aggiuntivi), una scheda ciascuno, con a cosa serve, quanto pesa e dove si trova: **Scaricato**, **Già presente su questo computer** (quello del sistema, quando va bene), una versione vecchia scaricata, che non viene usata finché non la aggiorni, o l'avanzamento mentre scarica. **Scarica** o **Aggiorna** avvia lo stesso scaricamento dei pulsanti rossi, ed EyeCanSee usa il componente appena arriva. Vedi [Componenti aggiuntivi](components.md).
