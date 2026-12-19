# Gestire i server

La gestione server tiene i server che usi, con la loro password o chiave, così si aprono con un clic dal pannello a sinistra, come un disco.

## Aprirla

Scegli **File > Gestione server…** (![Gestione server…](icon://server)). Se i server salvati sono protetti da una password principale, EyeCanSee la chiede prima (vedi [Password salvate](passwords.md)).

![Gestire i server](../img/server-manager.webp)

## La finestra

- In alto, il riquadro della password principale: dice se l'elenco dei server è cifrato (vedi [Password salvate](passwords.md)).
- A sinistra, i server salvati; sotto di loro **Nuovo server** svuota i campi per uno nuovo.
- A destra, i campi del server scelto: **Nome** (se è vuoto, si usa il nome del server), **Protocollo** (FTP, FTPS o SFTP), **Server**, **Porta**, **Utente**, **Password** e **Cartella**. Per SFTP anche **File della chiave** (**Sfoglia…** apre la finestra del sistema nella cartella `~/.ssh`, o nella tua home se non c'è) e **Passphrase della chiave**.
- In fondo, il file in cui sono salvati i server.

## I pulsanti

- **Salva e connetti**: salva il server e lo apre.
- **Salva**: salva le modifiche, o aggiunge il server nuovo.
- **Elimina**: chiede "Eliminare … dai server salvati?" al posto dei pulsanti; **Elimina** lo toglie, **Annulla** lo tiene.
- **Chiudi** (o **Esc**): chiude la finestra.

Mentre i campi di una nuova password principale sono aperti (**Imposta una password principale…** o **Cambia la password principale…**), **Salva e connetti**, **Salva** ed **Elimina** sono grigi: prima salva o annulla la nuova password principale.

## Come entra un server salvato

Un server salvato entra **solo** con la password e la chiave salvate qui, mai con l'agente SSH o con le chiavi del sistema in `~/.ssh`. Se la chiave non si apre (passphrase sbagliata, file mancante), l'accesso non riesce e la gestione server si apre su quel server per correggerlo. Il messaggio compare dentro la finestra, sopra i campi di quel server, finché non lo salvi; non compare anche nella barra in fondo. Se la gestione server era già aperta, il messaggio chiede di correggere la chiave in **File > Gestione server…**.

Anche un indirizzo che corrisponde a un server salvato (stesso protocollo, server, porta e utente), scritto nella barra degli indirizzi o riaperto all'avvio, usa la sua password e la sua chiave.

## La sezione Server del pannello

Ogni server salvato compare nel pannello a sinistra, nella sezione **Server** sotto i dispositivi, con l'icona ![Server](icon://color-server).

- Un clic lo apre nella sua **Cartella** salvata, ogni volta; senza cartella, in quella da cui parte il server (di solito la tua cartella home sul server).
- Clic destro: **Chiudi connessione** (se è aperto, torni alla tua cartella home; non durante una copia): la cartella in cui eri lì viene dimenticata e non compare più sotto il suo nome. **Modifica…** apre la gestione server su quel server.
- Con un server o un telefono aperto, il pannello mostra anche **Questo computer**, con la tua cartella home e l'ultima cartella del computer in cui eri.

## Da sapere

- Un server si salva anche da **File > Apri indirizzo…** con **Salva e apri**, per esempio quando un server rifiuta l'accesso e chiede la password: un server salvato con lo stesso accesso prende la password nuova e tiene il resto (vedi [Barra degli indirizzi e Apri indirizzo](address.md)).
- Senza password principale, password e passphrase vengono salvate in chiaro: la prima volta che salvi un server, qui o con **Salva e apri**, EyeCanSee ti avvisa una volta. Vedi [Password salvate](passwords.md).
- Se il file dei server c'è ma non si legge (per esempio senza il permesso di leggerlo, o rovinato da una modifica a mano), la sezione **Server** del pannello mostra **Il file dei server non si legge…**, che apre la gestione server, e la finestra lo dice in rosso al posto dell'elenco. EyeCanSee non scrive niente al suo posto: correggilo o spostalo, poi riapri la finestra.
- La porta si può lasciare vuota: FTP usa la 21, SFTP la 22.
- Gli spazi prima o dopo un valore (per esempio incollati insieme al valore) vengono tolti quando salvi il server, tranne in password e passphrase, dove possono farne parte.
- Dal pannello puoi copiare e incollare tra server, computer, dischi e telefoni come tra due cartelle (vedi [Copiare e spostare](copy-move.md)).
