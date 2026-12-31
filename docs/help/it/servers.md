# Server (FTP e SFTP)

EyeCanSee apre le cartelle di un server, per esempio un NAS di casa o uno spazio web, tramite FTP, FTPS o SFTP. Una cartella del server funziona come una cartella del computer: l'albero, la griglia e il visore sono gli stessi, e puoi copiare e incollare tra il server, il computer, i dischi e i telefoni.

## Aprire un server

- Scrivi il suo indirizzo nella barra degli indirizzi e premi **Invio**, oppure scegli **File > Apri indirizzo…** e compila protocollo, server, porta, utente, password e cartella (vedi [Barra degli indirizzi e Apri indirizzo](address.md)).
- Oppure salvalo una volta in **File > Gestione server…** e poi aprilo con un clic dalla sezione **Server** del pannello a sinistra (vedi [Gestire i server](server-manager.md)).

Esempi di indirizzi:

```text
ftp://utente@example.com/Foto
ftps://utente@example.com/Foto
sftp://utente@example.com:2222/home/utente/Foto
sftp://mio-nas/
```

L'ultimo è un alias di `~/.ssh/config`. Senza utente, FTP entra come `anonymous`. Un indirizzo senza cartella si apre nella cartella da cui parte il server (di solito la tua cartella home sul server). Le password non compaiono mai nella barra degli indirizzi.

## La prima connessione

- **SFTP**: la prima volta EyeCanSee mostra l'impronta della chiave del server in un riquadro evidenziato. Confrontala lettera per lettera con quella che mostra il server, poi fai clic su **Collegati**; con **Annulla** resti sul server senza collegarti, e **F5** chiede di nuovo. Una volta accettata va in `~/.ssh/known_hosts`, come fa ssh. Un server la cui chiave è cambiata viene rifiutato: qualcuno potrebbe fingersi quel server.
- **FTPS**: il certificato del server viene controllato come fa un browser. Uno che nessuna autorità conosciuta garantisce (capita spesso con i NAS, che se lo fanno da soli) viene mostrato con la sua impronta la prima volta; una volta confermato, EyeCanSee lo ricorda. Se poi il server mostra un altro certificato, la finestra dice che è cambiato, con l'impronta confermata prima e quella nuova, e **Annulla** è evidenziato: qualcuno potrebbe fingersi il server. Confermato, il certificato nuovo prende il posto di quello vecchio.

## Accedere con SFTP

- EyeCanSee legge `~/.ssh/config` come fa ssh (alias, HostName, User, Port, IdentityFile; non ProxyJump), su Linux e su Windows.
- Entra con i file di chiave senza passphrase, oppure con la password. Non usa mai l'agente SSH del sistema. Per una chiave con passphrase, salva il server nella gestione server.
- Una password scritta nell'indirizzo viene provata per prima.
- Se il server rifiuta, si apre **File > Apri indirizzo…** con tutto compilato, pronto per la password; **Salva e apri** la conserva anche tra i server salvati. Il motivo del rifiuto è scritto in alto in quella finestra, e solo lì. Con **Annulla** resti sul server, che mostra in grigio al centro l'inizio del messaggio, e **F5** chiede di nuovo la password.
- Le chiavi RSA funzionano; dopo un accesso con una di esse EyeCanSee consiglia, una volta per server, di passare a una chiave ed25519, il tipo che oggi ssh-keygen crea di serie.

## Lavorare su un server

- Naviga, guarda, copia, sposta, rinomina, elimina e converti come sul computer. Rinomine e spostamenti, cartelle comprese, li fa il server stesso, quindi sono veloci.
- Eliminare sposta il file in una cartella nascosta `.EyeCanSee-trash` accanto al file, a meno che tu non abbia scelto altro nelle opzioni (vedi [Eliminare e cestino](delete.md)).
- Un'immagine modificata viene prima tenuta su questo computer e poi mandata: se l'invio non riesce, l'originale sul server resta com'era, e una finestra propone **Riprova**, **Salva come…** e **Apri la cartella**. Se non salvi, EyeCanSee te la ripropone al prossimo avvio (vedi [Salvare un'immagine modificata](editor-save.md)).
- Un'immagine, un modello 3D o un disegno riaperto si legge dalla sua copia su questo computer finché sul server non è cambiato: non viene scaricato di nuovo (vedi [Dischi e chiavette](devices.md)).
- I video partono mentre vengono letti, un pezzo alla volta, senza essere copiati interi.
- Le modifiche fatte sul server da altri programmi non si vedono da sole: premi **F5**.

## Da sapere

- L'FTP semplice non è cifrato: la password e i file viaggiano in chiaro. Usa FTPS o SFTP quando il server li offre, soprattutto fuori dalla rete di casa.
- Una cartella del server che non esiste più (spostata, eliminata, o riaperta all'avvio) lascia il posto alla cartella del server salvato, o a quella da cui parte il server.
- Se un server SFTP smette di rispondere, EyeCanSee lascia quella connessione, di solito dopo circa 20 secondi di silenzio, e ripete la richiesta su una nuova.
- Se una copia verso un server SFTP si ferma (**Annulla**, un errore, EyeCanSee chiuso con la ✕ della finestra), EyeCanSee toglie subito ciò che aveva scritto del file in corso. Solo se EyeCanSee viene chiuso a forza o il server non è più raggiungibile, quel pezzo può restare nella cartella del server come file nascosto, con `.eyecansee-paste-` nel nome. Resta anche se il server non permette di eliminarlo. Non è un file intero, ed EyeCanSee non lo mostra e non lo toglie: puoi eliminarlo con un programma che mostra i file nascosti. Su un server FTP può restare mezzo file con il suo nome.
- Se un server FTPS accetta la password ma le sue cartelle non si aprono, aprilo con SFTP, se lo offre.
- Se hai chiuso EyeCanSee con **Chiudi lo stesso** durante un salvataggio e l'originale non c'è più, riapri la sua cartella: EyeCanSee gli ridà il suo nome. Su un server FTP che non elenca i file nascosti, cercalo con il file manager del server: il suo nome comincia con un punto e finisce con `.eyecansee-old`. Rinominalo per riaverlo.
- EyeCanSee tiene una connessione per ogni server SFTP, e fino a quattro per ogni server FTP.
- Per chiudere la connessione a un server salvato, fai clic destro su di esso nel pannello e scegli **Chiudi connessione**.
