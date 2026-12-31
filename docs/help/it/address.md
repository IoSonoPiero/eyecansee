# Barra degli indirizzi e Apri indirizzo

La barra degli indirizzi, nella barra strumenti, mostra dove sei e porta ovunque: una cartella di questo computer, una foto, un telefono o un server.

## La barra degli indirizzi

Fai clic nella barra degli indirizzi, scrivi un indirizzo e premi **Invio**. Puoi scrivere:

- una cartella di questo computer o di un disco, per esempio `/home/anna/Immagini` su Linux o `C:\Users\Anna\Pictures` su Windows;
- una foto, per esempio `/home/anna/Immagini/spiaggia.jpg`: si apre nel [visore](viewer.md), con la sua cartella dietro;
- un server: `ftp://…`, `ftps://…` o `sftp://…`, per esempio `sftp://anna@nas.lan/Foto` o `ftp://nas.lan:2121/Foto` (vedi [Server (FTP e SFTP)](servers.md));
- una cartella di un telefono, come la mostra la barra quando il telefono è aperto: `mtp://…` (vedi [Telefoni Android](phone.md)).

Le virgolette intorno a tutto l'indirizzo, come le mette **Copia come percorso** di Windows, e gli spazi prima o dopo vengono tolti. Su Windows la sola lettera di un disco, come `C:`, apre la cartella principale del disco (`C:\`). Una `~` all'inizio è la tua cartella home: `~/Immagini` apre la cartella Immagini che c'è dentro.

Mentre scrivi l'indirizzo di una cartella di questo computer o di una chiavetta, la barra mostra in grigio, dopo il cursore, il resto della prima cartella il cui nome comincia con ciò che hai scritto dopo l'ultima `/` (su Windows `\`), in ordine di nome: subito dopo la `/` la prima cartella che contiene, e altre lettere restringono la scelta. **Tab** la scrive con una `/` dopo (su Windows `\`, o `/` se hai scritto quella), e subito compare in grigio la prima cartella al suo interno: scrivi le lettere successive, oppure premi di nuovo **Tab** per scendere di un'altra cartella. **Esc** toglie la proposta (un secondo **Esc** esce dalla barra), e **Invio** apre solo ciò che hai scritto. Vengono proposte solo cartelle, e quelle nascoste (il cui nome comincia con un punto) solo dopo che hai scritto il punto. Su Linux maiuscole e minuscole contano, su Windows no. Su telefoni, server e dischi di rete non viene proposto nulla. Senza una proposta, per esempio in una cartella che non contiene cartelle, **Tab** passa al pulsante successivo, come sempre; mentre una cartella lenta (per esempio su una chiavetta) si sta ancora leggendo, **Tab** resta nella barra e aspetta la proposta. Anche un clic altrove esce dalla barra.

Quando cambi cartella, la barra mostra quella nuova. In fondo alla barra ![Copia l'indirizzo](icon://copy) copia l'indirizzo e ![Incolla un indirizzo](icon://clipboard-paste) lo sostituisce con quello copiato, pronto per **Invio**; in una finestra stretta questi due pulsanti vanno su una riga sotto la barra, con l'ordinamento e la dimensione delle miniature. Una password non compare mai nella barra, anche se l'hai scritta lì. Se l'indirizzo non si apre, un messaggio con il triangolo di avviso in fondo alla finestra spiega perché (sparisce quando cambi cartella, o prima con la sua ✕), e la barra torna alla cartella in cui eri. Lo stesso messaggio dice perché una cartella, un telefono, un'immagine o un video non si apre, e se ne va da solo quando si apre; ![Copia il messaggio](icon://copy) lo copia, dettaglio compreso. Quando una finestra chiede cosa fare (la password di un server che ha rifiutato l'accesso, la chiave di un server da confermare, KDE che tiene occupato il telefono), il messaggio è solo in quella finestra, e non in fondo nemmeno dopo **Annulla**.

## Apri indirizzo

**File > Apri indirizzo…** apre una finestra in cui scrivere l'indirizzo di un server un pezzo alla volta, senza ricordare come si scrive.

![Barra degli indirizzi e Apri indirizzo](../img/open-location.webp)

1. Scrivi l'indirizzo intero nel campo in alto, oppure lascialo vuoto e compila i campi sotto. L'indirizzo intero si scrive come nella barra degli indirizzi: anche `~/Immagini`, o tra virgolette.
2. **Protocollo**: FTP, FTPS o SFTP.
3. **Server**: il nome o l'indirizzo del server.
4. **Porta**: solo se non è quella solita (21 per FTP, 22 per SFTP).
5. **Utente** e **Password**. Con FTP, un utente vuoto entra come `anonymous`.
6. **Cartella**: la cartella da aprire (`/` se vuota).
7. **Apri** (o **Invio**) la apre senza salvare nulla; **Salva e apri** salva anche il server con la sua password nella [gestione server](server-manager.md), poi lo apre; **Annulla** (o **Esc**) chiude la finestra.

**Salva e apri** vale solo per un server: per una cartella di questo computer è grigio. Se un server salvato ha già questo accesso (stesso protocollo, server, porta e utente), prende la password che hai scritto e tiene nome, cartella e chiave; altrimenti si aggiunge un server salvato nuovo, col nome del server. Se i server salvati sono protetti da una password principale, EyeCanSee la chiede prima (vedi [Password salvate](passwords.md)).

I campi restano grigi finché il campo in alto contiene qualcosa. Gli spazi prima o dopo un valore, per esempio incollati insieme al valore, vengono tolti, tranne nella password, dove possono farne parte.

## Quando un server chiede la password

Se un server rifiuta l'accesso, Apri indirizzo si apre da solo con l'indirizzo già compilato e, in alto, il motivo del rifiuto: scrivi la password e fai clic su **Apri** per usarla solo questa volta, oppure su **Salva e apri** per tenerla (anche quando la password di un server salvato è cambiata). **Invio** vale **Salva e apri** se il server è tra quelli salvati, altrimenti **Apri**. Succede lo stesso all'avvio quando l'ultima cartella era su un server FTP con un utente che non è tra i server salvati, perché EyeCanSee non conserva quella password.

Per non scrivere la password ogni volta, fai clic su **Salva e apri**, oppure salva il server in **File > Gestione server…**: un indirizzo che corrisponde a un server salvato (stesso protocollo, server, porta e utente), anche scritto nella barra degli indirizzi, usa la sua password e la sua chiave. Vedi [Gestire i server](server-manager.md).

## Avviare EyeCanSee su un indirizzo

EyeCanSee si può avviare con una cartella, una foto o l'indirizzo di un server, per esempio da un altro programma con "Apri con": apre quel posto invece dell'ultima cartella. Se EyeCanSee è già aperto, il posto compare nella finestra di EyeCanSee che hai usato per ultima e in cui non è aperto l'editor né la pagina **Salva come**, o in una finestra nuova quando in ogni finestra è aperto uno dei due; l'immagine che stai modificando resta dov'è (vedi [Per cominciare](start.md), "Più finestre").
