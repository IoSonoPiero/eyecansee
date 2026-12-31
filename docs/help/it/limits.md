# Limiti noti

Che cosa EyeCanSee non fa ancora, o fa solo in parte.

## Immagini

- Le immagini più grandi di 8192 pixel per lato vengono mostrate ridotte; la barra di stato dice comunque le loro dimensioni. I disegni SVG vengono disegnati a 2048 pixel sul lato lungo, senza le immagini che prendono da altri file (quelle dentro il disegno si vedono).
- Le immagini più grandi di circa 537 milioni di pixel (larghezza × altezza) non si aprono, e nemmeno i file di GIMP (XCF) i cui livelli insieme li superano: il visore dice le loro dimensioni. Una foto vera da 300 megapixel si apre.
- Un'immagine che richiede più di metà della memoria del computer non ha la miniatura. Il visore, Salva come e l'editor la aprono solo con **Apri comunque**, una scelta che vale finché EyeCanSee resta aperto (vedi [Guardare le immagini](viewer.md)). Converti e Ridimensiona la lasciano fuori e lo dicono nel riepilogo. Il salvataggio di una rotazione sopra l'originale (**Salva**, vedi [Ruotare e riflettere](rotate.md)) chiede lo stesso, o la lascia fuori se parte dalla griglia; un JPEG ruotato senza perdere qualità non viene decodificato, quindi per un JPEG così la domanda non compare mai.
- Le immagini HDR (EXR, HDR, PFM) vengono mostrate senza tone mapping e possono sembrare sovraesposte.
- Le sequenze AVIF mostrano nel visore solo il primo fotogramma (GIF, PNG e WebP animati vengono riprodotti).
- Di un file Photoshop il visore mostra solo l'immagine unita, non i livelli.
- Le foto Ultra HDR vengono mostrate come foto normali, anche su uno schermo che supporta l'HDR ([#124](https://github.com/IoSonoPiero/eyecansee/issues/124)).
- EyeCanSee salva una foto presa da un HEIC a 10 bit o HDR (come una foto HDR di iPhone) come foto a 8 bit senza HDR: le immagini ausiliarie, come la mappa di guadagno e la mappa di profondità, si perdono.
- EyeCanSee non sa salvare file JPEG XL, e salva in HEIC solo tramite FFmpeg (quello del sistema o quello che scarica una volta sola): vedi [Formati supportati](formats.md).
- EyeCanSee salva come PNG un SVG modificato nell'editor delle immagini ([#56](https://github.com/IoSonoPiero/eyecansee/issues/56)).
- Le foto RAW convertite non mantengono la nota del produttore, cioè i dati propri del produttore della fotocamera.
- Di un file di GIMP (XCF) convertito EyeCanSee mantiene solo il profilo colore: GIMP salva EXIF, XMP e IPTC in una forma sua, che non viene letta.
- Un TIFF con un nome da RAW (per esempio `.nef` o `.dng`) è trattato come un RAW: Salva non lo riscrive, e la rotazione dalla griglia lo salta.
- I file Sigma X3F (sensori Foveon) non si aprono.
- I file della Phase One P40+ si aprono a piena risoluzione solo dove ImageMagick sa leggerli (il pacchetto per Fedora); nell'AppImage e nel Flatpak si vede la loro anteprima piccola.
- Un file Canon CR3 o CRM di una fotocamera che `rawler` non conosce ancora non si apre, su nessun sistema: questi file non vengono mai passati a ImageMagick. Secondo gli elenchi delle fotocamere restano fuori le foto della EOS R1 e della EOS Ra, e i file CRM di quasi tutte le macchine (non provato con file veri).
- Un'immagine compressa per intero con gzip o bzip2 non si apre, qualunque nome abbia: nemmeno i file compressi vengono passati a ImageMagick. Va prima estratta. I disegni SVGZ si aprono.
- I file della Sony DSC-F828 (SRF) si aprono con una forte dominante ciano: la fotocamera ha un sensore a quattro colori.
- **Copiare un'immagine negli appunti**: in una sessione X11 un'immagine più grande di circa 16 MB (come PNG) non può andare negli appunti, ed EyeCanSee lo dice; salvala con **Salva come…** e apri il file nell'altro programma. Su Wayland e su Windows questo limite non c'è, tranne che per le copie fatte dall'editor su GNOME: lì gli altri programmi ricevono al massimo circa 16 MB, e una copia più grande si incolla solo in EyeCanSee. Su Linux l'immagine resta negli appunti dopo la chiusura di EyeCanSee solo se il desktop se ne tiene una copia (GNOME sì). Su Wayland l'immagine va negli appunti solo mentre la finestra di EyeCanSee è in primo piano. Aspetta **Immagine copiata** nella barra di stato prima di passare all'altro programma: se passi prima, lì incolli quello che c'era già negli appunti, e l'immagine arriva solo quando torni su EyeCanSee, al posto di ciò che hai copiato nel frattempo.
- Sotto il 100% un'immagine con una trama regolare di righe larghe due pixel o più può mostrare delle bande a certi ingrandimenti (righe di due pixel tra il 40% e il 48%), come con qualunque ridimensionamento Lanczos-3; le righe larghe un pixel diventano un grigio uniforme.

## Video

- EyeCanSee disegna i fotogrammi dei video con il processore: in 4K a 60 fotogrammi al secondo un computer lento può perderne ([#17](https://github.com/IoSonoPiero/eyecansee/issues/17)).
- **Copia senza audio** e **Converti…** non portano nel file nuovo tutte le tracce del video: che cosa resta fuori è scritto in [Convertire i video](convert-video.md).
- EyeCanSee non porta la traccia dati dei droni Parrot in un video convertito né in una copia senza audio.

## Navigare

- I file e le cartelle nascosti (il cui nome inizia con un punto, o su Windows con l'attributo "nascosto") non vengono mostrati. Una cartella nascosta che apri tu (per esempio dalla barra degli indirizzi) compare nell'albero delle cartelle finché ci sei dentro.
- Un file o una cartella il cui nome non è UTF-8 valido (su Linux, per esempio creato da un vecchio programma o copiato da un vecchio disco) compare con � al posto dei caratteri che non si possono leggere, ma non si può aprire, copiare né convertire: rinominalo nel file manager.
- Le modifiche fatte su un server da altri programmi si vedono solo dopo **F5**.
- **Schermi a tocco**: trascinare il dito sulla griglia non sposta i file e non fa ancora scorrere. Per scorrere usa la barra a destra; per spostare i file usa il mouse oppure Taglia e Incolla.

## Telefoni

- Su Windows, subito dopo che sul telefono si scatta una foto o si elimina un file, il driver di Windows può smettere di parlare con il telefono per circa sei minuti. Staccare il cavo e ricollegarlo lo sblocca subito. Di più in [Windows smette di parlare con il telefono](https://github.com/IoSonoPiero/eyecansee/blob/main/docs/phone-stall.it.md).
- Su GNOME, se EyeCanSee viene ucciso mentre legge un telefono, il telefono può uscire dalla modalità di trasferimento file: scegli di nuovo **Trasferimento file** sul telefono.
- A volte un telefono non risponde a una richiesta per molto tempo (visto su Windows, eliminando file appena creati). La barra di stato lo dice, con i secondi e il file, ed EyeCanSee riprende da solo appena il telefono risponde.
- Mentre un telefono scrive un file grande, le sue cartelle e miniature aspettano che la scrittura finisca; la barra di stato lo dice finché quel telefono è aperto (vedi [Telefoni Android](phone.md)).
- Un telefono aperto tramite il collegamento del file manager è più lento di quello diretto: nelle cartelle con centinaia di file circa una miniatura al secondo.
- Le foto eliminate dalla Galleria Xiaomi vanno nel cestino privato della Galleria, che EyeCanSee non vede.

## Dischi e server

- Su Linux, sui dischi **NTFS** (per esempio un disco esterno usato anche con Windows) l'app File (Nautilus) non riesce a ripristinare i file dal cestino, nemmeno quelli che ha eliminato lei. I file però sono ancora nel cestino e si ripristinano dal terminale: `gio trash --list` mostra che cosa c'è, `gio trash --restore "<indirizzo trash:/// di quella riga>"` lo rimette a posto.
- In una cartella dove non si possono creare file nuovi, EyeCanSee scrive sopra il file stesso: se viene chiuso a forza o manca la corrente in quel momento, il file si può rovinare.
- Su Windows i CD e i DVD non compaiono nel pannello: aprili con **File > Apri indirizzo…**.
- Su Linux i dischi USB cifrati e i dischi ZFS non hanno una riga nel pannello: aprili dall'albero delle cartelle o dalla barra degli indirizzi.
- Copia da un telefono o da un server: un elemento con un nome che qui nessun file può avere (un nome con `/`, `\`, `..`, un'unità come `C:` o caratteri di controllo, che porterebbe fuori dalla cartella in cui si incolla) viene lasciato fuori, e la copia finisce con un messaggio che lo nomina (i primi dieci, poi quanti altri; ![Copia il messaggio](icon://copy) copia tutti i nomi). Una cartella spostata che contiene un elemento così resta dov'era: i suoi file vengono copiati, non spostati, e il messaggio lo dice. Succede lo stesso a un nome che finisce con uno spazio, anche copiando da un disco del computer. Su Windows succede lo stesso a un nome che Windows non può scrivere, e che un telefono o un server accettano: uno con `:` o con uno di `< > " | ? *`, uno che finisce con un punto o uno spazio, o un nome che Windows tiene per i suoi dispositivi, come `CON`, `NUL` o `COM1`, anche con un'estensione (`NUL.jpg`).
- FTPS: un server che vuole che la connessione dei dati riprenda la sessione TLS di quella di controllo potrebbe non mandare mai i dati.
- SFTP: ProxyJump e ProxyCommand di `~/.ssh/config` non sono supportati.
- Un **Salva come…**, una conversione o un'esportazione interrotti da una chiusura forzata possono lasciare, sui server FTP e nelle cartelle aperte tramite il file manager (gvfs), un file tronco con il suo nome vero.
- Su un server FTP che non elenca i file nascosti, dopo **Chiudi lo stesso** l'originale può restare nascosto sul server: il suo nome comincia con un punto e finisce con `.eyecansee-old`.
- Se EyeCanSee viene chiuso a forza, o si stacca il telefono, tra una foto copiata con **Tieni entrambi** e il suo file `.xmp`, rifare la copia non rimette insieme i due. Nessuna foto va persa.
- Se EyeCanSee viene chiuso a forza tra una foto incollata con **Sostituisci** e il suo file `.xmp`, la foto nuova ha accanto il file `.xmp` vecchio finché non rifai la copia.
- Su pochi dischi insoliti (alcuni file system FUSE senza collegamenti fisici), se EyeCanSee viene chiuso a forza proprio mentre un file nuovo prende il suo nome, con quel nome può restare un file vuoto. Il file intero è accanto, nascosto: il suo nome comincia con un punto e contiene `.eyecansee-paste-`. Rinominalo per riaverlo.
- Copia di una cartella da un server: su FTP un collegamento a una cartella resta fuori, perché FTP non dice dove porta; su SFTP si copia solo se porta fuori dalle cartelle già copiate, mai alla cartella stessa, a una cartella sopra o a una dentro. In uno spostamento un collegamento rimasto fuori resta dov'era, con le cartelle che lo contengono. A fine copia un messaggio dice quanti collegamenti sono rimasti fuori, e li nomina (vedi [Copiare e spostare](copy-move.md)).
- Su un server FTP i cui elenchi dei file non distinguono un collegamento a una cartella da una cartella (elenchi senza le righe "." e "..", di un server diverso da vsftpd, pyftpdlib, SFTPGo (quello delle Storage Box di Hetzner) o dal server FTP dei NAS Synology; uno di questi è il server FTP di Windows, IIS): **Elimina definitivamente** su una cartella e **Svuota il cestino…** si fermano alla prima cartella che non si può controllare, e una cartella spostata verso un altro dispositivo viene copiata ma resta sul server; a fine spostamento il messaggio dice quanti file sono stati copiati ma non spostati, e nomina le cartelle vuote rimaste lì. Il messaggio dice il nome della cartella. Eliminare lì potrebbe svuotare la cartella a cui porta un collegamento. **Trova duplicati…** non cerca nelle sottocartelle che non si possono controllare, e dice quante sono. Su un server così la copia di una cartella porta anche i file delle cartelle a cui portano i suoi collegamenti.
- Alcuni server FTP (ProFTPD con `ShowSymlinks off`) non mettono negli elenchi dei file un collegamento rotto, cioè uno che non porta da nessuna parte. Lì **Svuota il cestino…** non può eliminarlo: elimina tutto il resto, e il messaggio dice il nome della cartella rimasta nel cestino.
- Su FTP un nome con uno spazio all'inizio, o un collegamento il cui nome contiene " -> ", si potrebbe confondere con un altro nome negli elenchi dei file: **Elimina definitivamente** e **Svuota il cestino…** si fermano alla cartella che lo contiene, senza eliminare niente lì, e una cartella con un nome così, spostata verso un altro dispositivo, resta sul server. Il messaggio dice il nome.

## Modelli 3D e disegni CAD

- **Modelli 3D**: c'è una sola luce e non si riflette nessun ambiente, quindi i metalli sembrano meno lucidi di quanto sono. In Collada, 3DS, 3MF, VRML e X3D si usano solo il colore di base e la sua immagine. I file glTF 1.0 e VRML 1.0 non si aprono. Le animazioni non vengono riprodotte: i modelli si vedono nella posa di riposo. I testi in VRML e X3D usano un carattere del sistema. Un modello compresso (3MF, AMF e Collada zippati, `.wrz`, `.x3dz`, glTF compresso) che si espande a più di 100 volte la sua dimensione (oltre i primi 16 MB), o in tutto a più di 2 GB, non si apre: i modelli veri si comprimono da 5 a 10 volte. Non si apre nemmeno un modello che ripete le stesse parti così tante volte che leggerlo richiederebbe troppo tempo, ed EyeCanSee lo dice.
- I **disegni CAD** si vedono dall'alto: i solidi 3D non vengono disegnati, le finestre mostrano il modello dall'alto e tagliato al loro rettangolo, i tratteggi troppo fitti per vederli appaiono come un riempimento chiaro, un tipo di linea troppo fine per l'ingrandimento attuale viene disegnato continuo, i testi di cui non si trova il carattere SHX usano un carattere del sistema, e un'immagine collegata al disegno il cui file non è accanto al disegno appare come un riquadro con una croce.

## Documenti PDF

- Di un PDF si modificano solo le pagine: si ruotano, si spostano, si tolgono, si copiano in un file nuovo (**Modifica pagine…**, vedi [Documenti PDF](pdf.md)). Il testo e le immagini dentro non si modificano, e per ora un PDF non si salva in un altro formato.
- Sui collegamenti dentro un PDF non si può fare clic. I moduli si vedono con ciò che contengono già, ma non si compilano.
- Nei PDF fatti solo di scansioni non c'è testo da selezionare o cercare.
- I file PDF più grandi di 1 GB non si aprono.
- I livelli di un PDF con password non si possono cambiare: si vede con quelli accesi di partenza.
- In un PDF protetto da una password o dall'autore, o fatto male, quello che era scritto nei campi dei moduli di una pagina lasciata fuori può restare: EyeCanSee lo dice prima di salvare.

## Desktop Linux

- Su GNOME, e su KDE con X11, uscire dalla sessione o spegnere chiude EyeCanSee senza chiedere: una rotazione o una modifica non ancora salvata si perde. La foto resta com'era.
- Su KDE Plasma, se scegli **Annulla** in EyeCanSee mentre la sessione si sta chiudendo, Plasma la chiude comunque dopo due minuti, a meno che la annulli anche lì.
- Su KDE con X11, **Sposta qui** in Dolphin o sul desktop sposta gli originali trascinati fuori da EyeCanSee.

## Windows

- Se EyeCanSee si chiude da solo a ogni avvio, prima di mostrare la finestra, può essere il driver Vulkan della scheda video a fermarlo (visto con un driver Intel). EyeCanSee disegna con DirectX 12, a meno che in **Strumenti > Opzioni… > Aspetto** sia scelto Vulkan, e dalla versione 0.78 un avvio con Vulkan che si interrompe prima di mostrare la finestra fa tornare da solo l'avvio successivo a DirectX 12 (vedi [Opzioni](options.md)). Con una versione precedente, o se ancora non parte, basta una di queste: impostare la variabile d'ambiente `WGPU_BACKEND` a `dx12` (cercare "variabili d'ambiente" nel menu Start e aggiungerla alle variabili del proprio account) e avviare di nuovo EyeCanSee; togliere la riga `"graphics": "vulkan"` da `settings.json` (`%APPDATA%\eyecansee\settings.json` per lo zip e l'installer); per la copia del Microsoft Store, **Impostazioni > App > App installate > EyeCanSee > Opzioni avanzate > Reimposta**, che toglie anche tutte le impostazioni e le miniature di EyeCanSee.
- Se il driver della scheda video chiude EyeCanSee e la scheda non sa disegnare nemmeno con DirectX 12 (dalla versione 0.78), EyeCanSee disegna senza la scheda video, con il disegno software di Windows: tutto funziona, ma più lentamente, soprattutto le immagini grandi, i video e i modelli 3D. Lo dice all'avvio in cui se ne accorge; dopo, **Aiuto > Informazioni su EyeCanSee** mostra il processore come scheda video in uso. Aggiorna il driver dal sito del produttore del PC (per un portatile o un PC già assemblato) o della scheda video (Intel, AMD, NVIDIA), poi scegli **Vulkan** in **Strumenti > Opzioni… > Aspetto** per riprovare la scheda; se dopo un aggiornamento la scheda disegna con DirectX 12, EyeCanSee torna da solo a usarla. Se la finestra non si può aprire affatto, un messaggio di Windows dice di aggiornare il driver.
- Se hai installato EyeCanSee per tutti gli utenti in una cartella scelta da te (non in Programmi) con la 0.77 o la 0.78, l'aggiornamento automatico di quelle versioni fa una seconda copia solo per il tuo utente. Avvia una volta l'installer della versione nuova e scegli **Installa per tutti gli utenti**, poi togli la seconda copia, **EyeCanSee** in `%LOCALAPPDATA%\Programs\EyeCanSee`, da **Pannello di controllo > Programmi e funzionalità** (Impostazioni > App ne mostra una sola delle due).
- Quando si disinstalla la copia del Microsoft Store, l'icona che aveva messo sul desktop (dalla finestra del primo avvio o con **Strumenti > Crea icona sul desktop**) resta lì: Windows toglie ciò che sta nel pacchetto dello Store e i dati dell'app, non i file che l'app ha scritto altrove. L'icona va cancellata a mano.
- Quando incolli un file con **Sostituisci** su uno che appartiene a un altro account (per esempio creato da un programma avviato come amministratore), il file nuovo appartiene al tuo account: Windows non lascia che un programma assegni un file a qualcun altro senza i diritti di amministratore. Il contenuto è giusto.

## Scheda video

- **Aiuto > Informazioni su EyeCanSee** mostra la scheda video con cui EyeCanSee disegna: il nome, il tipo (scheda dedicata, scheda integrata o, senza scheda, il processore), il modo in cui disegna (Vulkan, OpenGL, DirectX 12) e il driver. **Copia (per segnalare un problema)** la mette negli appunti, da incollare quando ci segnali un problema. Se dice *processore*, tutto è più lento del dovuto: aggiorna il driver della scheda video (su Linux i pacchetti Mesa della tua distribuzione, o il driver NVIDIA).
- Senza una scheda dedicata EyeCanSee disegna con quella integrata, dalla versione 0.78 anche quando Vulkan c'è solo come disegno software e la scheda disegna con OpenGL; prima poteva disegnare col processore.
- Su Linux, se EyeCanSee non riesce proprio ad aprire la sua finestra, dalla versione 0.78 lo dice un messaggio, con l'errore, nella finestra del desktop (zenity su GNOME, kdialog su KDE); senza nessuno dei due, il messaggio è scritto solo nel terminale. Non sempre la colpa è del driver della scheda video: con una scheda NVIDIA e il driver di NVIDIA, forzare OpenGL (la variabile d'ambiente `WGPU_BACKEND=gl`) non dà nessuna finestra, un limite della libreria grafica che EyeCanSee usa: avvia EyeCanSee senza quella variabile. Senza una sessione grafica (per esempio in un terminale raggiunto via SSH) non c'è nessuna finestra da aprire. Negli altri casi aggiorna i driver della scheda video con gli aggiornamenti della tua distribuzione (i pacchetti Mesa, o il driver NVIDIA).
