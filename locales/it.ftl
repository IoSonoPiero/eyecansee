# EyeCanSee, italiano.

# Nome della lingua scritto in questa lingua, per la scelta nelle Opzioni.
language-name = Italiano

counter = { $n } di { $total }
folder-empty = In questa cartella non c'è niente da mostrare
cannot-load =
    Impossibile aprire { $file }
    { $error }
video-no-mpv = Per i video manca libmpv: installa mpv-libs (Fedora), libmpv2 (Debian, Ubuntu, openSUSE; libmpv1 su Ubuntu 22.04) o mpv (Arch).
video-component-title = Motore video
video-component-restart-needed = Il motore video è scaricato, ma non è stato possibile avviarlo. Di solito basta riavviare EyeCanSee.
video-component-restart = Riavvia EyeCanSee
video-component-ask = Per guardare i video serve il motore video, da scaricare una volta sola: { $size }.
video-component-ask-update = Il motore video che hai è vecchio: aggiornalo per guardare i video ({ $size }).
video-component-button = Scarica il motore video ({ $size })
video-component-update-button = Aggiorna il motore video ({ $size })
video-copying = Lettura dal telefono: { $done } di { $total }
video-component-progress = Scaricamento: { $done } di { $total }
video-component-error = Scaricamento non riuscito: { $error }
video-engine-old = Il motore video di questo computer è troppo vecchio: { $found }, mentre a EyeCanSee serve almeno libmpv { $required }. EyeCanSee può scaricare il suo, una volta sola ({ $size }).
video-engine-lacks = Il motore video di questo computer ({ $found }) non sa riprodurre { $missing }, i formati in cui registrano i telefoni. EyeCanSee può scaricare il suo, che li riproduce, una volta sola ({ $size }).
video-engine-system-only = Su questo computer il motore video (libmpv) non è installato, e nelle Opzioni hai scelto di usare solo quello di sistema.
    Installalo (mpv-libs su Fedora, libmpv2 su Debian e Ubuntu, mpv su Arch), oppure cambia la scelta in Strumenti > Opzioni… > Video.
meta-video-engine = I dati di video e file audio li legge il motore video, che non è installato. Si scarica una volta sola ({ $size }): premi il pulsante «Scarica il motore video» nella barra dei menu, oppure apri il file: EyeCanSee ti propone di scaricarlo.
video-play = Riproduci (Spazio)
video-pause = Pausa (Spazio)
video-mute = Silenzia (M)
video-unmute = Riattiva l'audio (M)
video-volume = Volume { $volume } (frecce su e giù, rotellina del mouse sul video)
video-time-left = Mostra il tempo che manca (T)
video-time-total = Mostra la durata (T)
video-ends-at = Finisce alle { $time }
video-back = 10 secondi indietro (J)
video-on = 30 secondi avanti (L)
video-chapter-back = Capitolo precedente (Ctrl + Pag↑)
video-chapter-on = Capitolo successivo (Ctrl + Pag↓)
video-chapter-number = Capitolo { $n }
video-timeline = Posizione di riproduzione
video-timeline-chapter = { $time } · { $chapter }
video-speed = Velocità
video-speed-normal = Normale
video-speed-tip = Velocità: { $speed } (Maiusc + , e Maiusc + .)
video-full = Schermo intero (F11)
video-leave-full = Esci dallo schermo intero (F11)
video-subtitles = Sottotitoli
video-subtitles-off = Spenti
video-subtitles-tip = Sottotitoli: { $track } (V)
video-subtitles-tip-off = Sottotitoli: spenti (V)
video-subtitles-said = Sottotitoli: { $track }
video-subtitles-said-off = Sottotitoli spenti
video-no-subtitles = Questo video non ha sottotitoli
video-audio-track = Traccia audio
video-audio-track-tip = Traccia audio: { $track }
video-track-number = Traccia { $n }
video-track-forced = { $track } (forzati)
video-track-titled = { $language } · { $title }
lang-it = Italiano
lang-en = Inglese
lang-fr = Francese
lang-de = Tedesco
lang-es = Spagnolo
lang-pt = Portoghese
lang-nl = Olandese
lang-ru = Russo
lang-pl = Polacco
lang-ja = Giapponese
lang-zh = Cinese
lang-ko = Coreano
video-no-audio = Questo video non ha l'audio
video-sound-only = Questo file contiene solo audio.
video-not-video = Il file non è un video, o è rovinato.
video-no-frame = Non si può mostrare nessun fotogramma: il video è rovinato.
video-no-sound = L'audio non si sente: EyeCanSee non ha trovato un'uscita audio che funziona (casse o cuffie).
video-no-decoder = Il video usa un formato che il motore video non sa leggere.
# Gli errori di un fotogramma di un video (una miniatura, la presentazione), dopo "Impossibile aprire" e il nome del file.
video-cannot-play = Il motore video non riesce a riprodurre questo file.
video-still-timeout = Nessun fotogramma del video è arrivato entro 20 secondi.
video-no-picture = Il file non ha un'immagine da mostrare.
# Perché i dati di un video non sono nel pannello dei metadati.
video-info-timeout = I dati del video non sono arrivati entro 20 secondi.
video-cannot-open = Il motore video non riesce ad aprire questo file.
# Perché un video non si apre, non si riproduce o non mostra i suoi dati: il motore video non è partito o non ha preso il file.
video-engine-not-started = Il motore video non è riuscito ad avviarsi.
video-engine-not-loaded = Il motore video non è riuscito ad aprire questo file.
video-frame-back-busy = Preparo il fotogramma precedente…
video-stalled =
    Da 20 secondi non arrivano dati: il telefono o il server non risponde.
    Il video parte appena risponde. Premi Invio per tornare alla griglia.
error-unsupported = EyeCanSee non sa aprire gli indirizzi di tipo **{ $detail }**.
error-no-host = Nell'indirizzo manca il nome del server: **{ $detail }**
error-path = Impossibile aprire **{ $detail }**
error-address-missing = **{ $detail }** non esiste: controlla l'indirizzo.
error-network-unreached = **{ $detail }** non si raggiunge: è scollegato o non risponde.
place-unreached-home = **{ $place }** non si raggiunge: è scollegato o non risponde. Ora è aperta la cartella home.
delete-not-done-unreached = { $n ->
    [one] **{ $name }** non è stato eliminato: **{ $folder }** non si raggiungeva. Riprova.
   *[other] **{ $n } file** non sono stati eliminati: **{ $folder }** non si raggiungeva. Riprova.
}
error-source = Impossibile aprire la cartella: { $detail }
error-detail = { $detail }
error-login = Il server ha rifiutato l'accesso: nome utente o password sbagliati.
error-login-ssh = Il server **{ $detail }** ha rifiutato l'accesso.
    Non ha accettato nessuna delle tue chiavi SSH e non c'è una password, oppure la password è sbagliata.
error-key-failed = La chiave salvata per **{ $detail }** non si apre: la passphrase è sbagliata, oppure il file manca o non è una chiave.
    Correggila in File > Gestione server….
error-key-failed-open = La chiave salvata per **{ $detail }** non si apre: la passphrase è sbagliata, oppure il file manca o non è una chiave.
    Correggila nella Gestione server, aperta su questo server.
error-permission = Permesso negato: { $detail }
error-no-sftp = Il server risponde in SSH ma non ha il servizio SFTP.
    Su un NAS, attiva SFTP nelle sue impostazioni.
error-host-unknown = È la prima volta che questo computer si collega a **{ $detail }**: conferma la sua chiave per collegarti.
error-cert-unknown = Il certificato di **{ $detail }** non è garantito da un'autorità riconosciuta: confermalo per collegarti.
error-ftp-listing-too-big = L'elenco dei file di **{ $detail }** mandato dal server supera 64 MB: EyeCanSee ha smesso di leggerlo.
error-host-changed = La chiave di **{ $detail }** è cambiata: non è quella registrata in ~/.ssh/known_hosts, quindi EyeCanSee non si collega.
    Qualcuno potrebbe fingersi quel server.
    Se il server è stato reinstallato, togli la sua riga vecchia da known_hosts.
error-server-silent = Il server **{ $detail }** non risponde: controlla che sia acceso e raggiungibile, poi riprova.
error-server-cut = Il server ha smesso di inviare **"{ $name }"** prima della fine.
error-server-cut-brief = il server ha smesso di inviarlo prima della fine
error-rename-left = La rinomina non è finita: il file è intero e ora si chiama «{ $name }», nella stessa cartella (è un nome nascosto).
error-rename-left-folder = La rinomina non è finita: la cartella è intera e ora si chiama «{ $name }», nello stesso posto (è un nome nascosto).
error-transfer-lost = La connessione al server si è interrotta durante il trasferimento di **"{ $name }"**: riprova.
error-longer-than-said = **"{ $name }"** è più grande di quanto aveva detto il server ({ $size }): EyeCanSee ha smesso di leggerlo.
error-over-half-memory = Il server non ha detto quanto è grande **"{ $name }"**, e il file supera metà della memoria RAM di questo computer ({ $size }): EyeCanSee ha smesso di leggerlo.
error-file-shrank = **"{ $name }"** è diventato più piccolo mentre veniva letto: forse un altro programma l'ha cambiato.
error-file-grew = **"{ $name }"** è diventato più grande mentre veniva letto: forse un altro programma lo sta ancora scrivendo.
error-file-changed = **"{ $name }"** è cambiato mentre veniva spostato: forse un altro programma l'ha modificato.
error-replace-lost = **"{ $name }"** potrebbe essere rovinato: non è stato possibile né sostituirlo né rimetterlo com'era. Il file di prima è salvo qui: **{ $path }**
error-not-a-link = **"{ $name }"** non è stato tolto: non è più un collegamento a una cartella.
    È rimasto dov'è.
host-ask =
    { "**" }Primo collegamento a { $host }.**

    L'impronta della sua chiave, da confrontare con quella che mostra il server (nelle sue impostazioni, o con ssh-keygen -lf sul server):

    `{ $fingerprint }`

    Se è uguale, premi **Collegati**: EyeCanSee la ricorda in ~/.ssh/known_hosts, come fa ssh.
cert-ask =
    { "**" }Primo collegamento a { $host } (FTPS).**

    Il suo certificato non è garantito da un'autorità riconosciuta (succede con i NAS, che se lo creano da soli).
    L'impronta SHA-256, da confrontare con quella che mostra il server nelle sue impostazioni:

    `{ $fingerprint }`

    Se è uguale, premi **Collegati**: EyeCanSee ricorda il certificato.
cert-changed-ask =
    { "**" }Il certificato di { $host } (FTPS) è cambiato.**

    Non è quello che avevi confermato: qualcuno potrebbe fingersi quel server.
    Se il certificato del server è stato rifatto (il NAS configurato di nuovo, un certificato rinnovato), confronta l'impronta nuova con quella che mostra il server nelle sue impostazioni.

    Prima: `{ $old }`

    Ora: `{ $fingerprint }`

    Se l'impronta nuova è uguale a quella che mostra il server, premi **Collegati**: EyeCanSee ricorda il certificato nuovo al posto di quello vecchio.
host-ok = Collegati
sftp-rsa-key = **{ $host }** aperto con una chiave RSA.

    Funziona. **Le chiavi ed25519 sono quelle che oggi ssh-keygen crea di serie.**
    Meglio passare a una di queste (ssh-keygen -t ed25519).

    Questo avviso compare una volta per server a ogni avvio di EyeCanSee.
error-trash-failed = Non è stato possibile spostare l'originale nel cestino: è rimasto intatto.
# Svuotamento del cestino fermato da un errore (il motivo sulla riga sotto) o dal telefono staccato.
trash-emptying-stopped = Lo svuotamento del cestino si è fermato: i file non eliminati sono ancora nel cestino.
# Svuota il cestino su FTP: una cartella che il server non lascia togliere, o solo il cestino stesso.
error-trash-folder-stays = **{ $detail }** è rimasta nel cestino: contiene qualcosa che il server non mostra, forse un collegamento rotto.
error-trash-stays = Il cestino contiene ancora qualcosa che il server non mostra, forse un collegamento rotto.
# Lo stesso di una cartella fuori dal cestino, eliminata definitivamente: ciò che il server mostrava è stato eliminato.
error-folder-stays = **{ $detail }** non è stata eliminata del tutto: è rimasta la cartella, con dentro qualcosa che il server non mostra, forse un collegamento rotto.
# A folder that an FTP server refuses to delete without saying why.
error-delete-no-reason = Il server ha rifiutato di eliminare **{ $detail }** e non dice perché.
error-replaced-trash = **"{ $name }"** c'era già e non si è potuto spostare nel cestino: non è stato sostituito ed è intatto.
error-replaced-not-back = **"{ $name }"** non si è potuto né sostituire né rimettere al suo posto: è nel cestino.
error-not-found = Non trovato: **{ $detail }**
error-bad-name = Il nome di **"{ $detail }"** ha caratteri che EyeCanSee non sa leggere.
    Rinominalo nel file manager per aprirlo.
error-image-too-large = L'immagine è troppo grande: { $detail } pixel.
    EyeCanSee apre immagini fino a circa 537 milioni di pixel.
view-too-large-title = Immagine troppo grande per la memoria RAM
view-too-large-ask =
    L'immagine ha bisogno di circa { $need } di memoria RAM, più di metà di quella di questo computer ({ $ram }).

    Se la apri comunque, il computer può rallentare molto o EyeCanSee può chiudersi.
view-open-anyway = Apri comunque
error-device-busy =
    EyeCanSee non riesce ad aprire il dispositivo: lo sta usando un altro programma.
    Chiudi il file manager e gli altri programmi che lo usano, poi premi F5.
    Se non basta, scollega il dispositivo, ricollegalo (sul telefono scegli "Trasferimento file") e aprilo prima in EyeCanSee.
error-device-kde-back = KDE ha ripreso il telefono: chiudi Dolphin e premi di nuovo Libera il telefono.
error-device-kde = KDE sta usando il telefono (con il suo servizio kiod).
    Premi F5 per aprirlo comunque in EyeCanSee.
# The -once ones: for a paste or a save that nothing tries again by itself (fault::tried_once).
error-device-busy-once = Un altro programma sta usando il telefono. Apri il telefono in EyeCanSee, poi riprova.
error-use-mount-once = Non è stato possibile aprire il telefono. Aprilo in EyeCanSee, poi riprova.
error-no-device-once = Il dispositivo non è stato trovato: se è collegato, sbloccalo e scegli "Trasferimento file".
error-no-device = { error-no-device-once }
    EyeCanSee riprova da solo ogni 2 secondi.
error-phone-disconnected = Il telefono è stato scollegato.
error-phone-busy =
    Il telefono è occupato con un altro programma, per esempio un'importazione di foto.
    Aspetta che finisca o chiudilo, poi premi F5.
error-phone-timeout = Il telefono ha smesso di rispondere: forse è stato scollegato o bloccato.
error-phone-name-taken = Il telefono ha rifiutato la copia: nella cartella c'è già un file con quel nome.
    Non è cambiato niente.
error-not-ready-once = Il telefono non risponde: sbloccalo e scegli "Trasferimento file" nella sua notifica USB.
error-not-ready = { error-not-ready-once }
    EyeCanSee riprova da solo ogni 2 secondi.
error-use-mount = L'accesso diretto al dispositivo non è riuscito.
settings-unread = Non è stato possibile leggere le tue impostazioni: EyeCanSee è partito con quelle predefinite.
    Il file è rimasto com'era. Le modifiche che fai adesso valgono finché non chiudi EyeCanSee, poi si perdono.
error-no-storage-once = Il dispositivo non mostra nessuna memoria: sbloccalo e scegli "Trasferimento file".
    Se è già scelto, stacca e riattacca il cavo.
error-no-storage = { error-no-storage-once }
    EyeCanSee riprova da solo ogni 2 secondi.

menu-file = File
menu-new-window = Nuova finestra
menu-open-location = Apri indirizzo…
menu-servers = Gestione server…
menu-options = Opzioni…
menu-quit = Esci
menu-edit = Modifica
menu-tools = Strumenti
menu-select-all = Seleziona tutto
key-select-all = Ctrl + A
menu-view = Visualizza
menu-refresh = Aggiorna
menu-back-to-grid = Torna alla griglia
menu-full-screen = Schermo intero
menu-leave-full-screen = Esci dallo schermo intero
menu-help = Aiuto
menu-manual = Guida
help-back = Indietro
help-forward = Avanti
help-contents = Sommario
help-search = Cerca nella guida
help-clear-search = Svuota la ricerca
help-nothing-found = Nessun risultato.
help-previous-match = Risultato precedente
help-next-match = Risultato successivo
menu-copy = Copia
menu-copy-image = Copia l'immagine
menu-copy-frame = Copia il fotogramma
menu-copy-file = Copia il file
menu-undo = Annulla
menu-undo-move = Annulla lo spostamento
menu-undo-copy = Annulla la copia
menu-cut = Taglia
menu-paste = Incolla
menu-paste-into = Incolla in questa cartella
menu-take-out-file = { $cut ->
    [yes] Non tagliare più questo file
   *[no] Non copiare più questo file
}
menu-take-out-folder = { $cut ->
    [yes] Non tagliare più questa cartella
   *[no] Non copiare più questa cartella
}
menu-take-out-n = { $cut ->
    [yes] Non tagliare più i { $n } selezionati
   *[no] Non copiare più i { $n } selezionati
}
menu-take-out-chosen = { $cut ->
    [yes] Non tagliare più i selezionati
   *[no] Non copiare più i selezionati
}
menu-take-out-all = { $cut ->
    [yes] Non tagliare più niente
   *[no] Non copiare più niente
}
key-copy = Ctrl + C
key-cut = Ctrl + X
key-paste = Ctrl + V
key-take-out-chosen = Ctrl + Maiusc + C
key-undo = Ctrl + Z
key-redo = Ctrl + Y
key-pick = I
key-pick-screen = I, Maiusc + I
paste-taken = **"{ $name }"** è già in questa cartella.
paste-skip = Salta
paste-all = Fai lo stesso per tutti gli altri nomi già presenti
paste-gvfs = Qui **non si può sostituire** un file né unire una cartella: questa cartella è aperta tramite il file manager, e lì sostituire un file può far perdere l'originale.
    Scegli **Tieni entrambi** o **Salta**.
transfer-copying = Copia in corso
transfer-moving = Spostamento in corso
transfer-looking = Esamino le cartelle: { $n } elementi trovati
transfer-counts = { $n } di { $total } file, { $done } di { $size }
transfer-to = In **{ $dir }**
transfer-reading-phone = Leggo { $name } dal telefono
transfer-writing-phone = Scrivo { $name } su { $storage }
transfer-stop-at-end = Mi fermo dopo { $name }: il telefono deve riceverlo intero
drag-items = { $n ->
    [one] **1** elemento
   *[other] **{ $n }** elementi
}
drag-move = Sposta in **{ $dir }**
drag-copy = Copia in **{ $dir }**
drag-busy = **C'è una copia in corso**: aspetta che finisca, poi trascina di nuovo.
drag-busy-undo = **C'è un annullamento in corso**: aspetta che finisca, poi trascina di nuovo.
drag-out-local = Questi file non sono sul computer: per trascinarli in un altro programma, **copiali prima sul computer**.
transfer-why-pc = Perché passa dal computer?
# Il titolo della sezione della pagina phone.md della guida che apre `transfer-why-pc`: le stesse parole.
transfer-why-pc-section = File grandi: passano dal computer
# La finestra della copia mentre il telefono copia da solo dentro una memoria (#354).
phone-copy-title = Il telefono sta copiando
phone-copy-counting = Conto i file…
phone-copy-nth = File { $n } di { $total }
phone-copy-for = { $size }, la copia dura da { $time }
phone-copy-total = { $size } in tutto
phone-copy-done = Già copiati { $done } di { $size }
phone-copy-speed = { $speed }/s (misurati sui file grandi già copiati), mancano circa { $time }
phone-copy-notice = Il telefono copia da solo e intanto non risponde: per questo EyeCanSee aspetta.
phone-copy-keep = Non scollegare il telefono.
phone-copy-long = La copia di questo file dura da più di 3 minuti. Il telefono continua finché non ha finito: puoi solo aspettare.
phone-copy-cancel-tip = Il telefono finisce il file in corso, poi EyeCanSee toglie quella copia. I file già copiati restano.
phone-copy-cancel-tip-kept = Il telefono finisce il file in corso, che resta. I file già copiati restano.
phone-copy-cancel-tip-through-pc = Ferma subito la lettura del file dal telefono; un file che si sta già scrivendo sul telefono viene finito e resta. I file già copiati restano.
phone-copy-cancelled = Annullata, aspetto il telefono
phone-copy-leaving = Smetto di aspettare…
phone-copy-through-pc = Questo file è grande e passa da questo computer: la barra mostra a che punto è davvero.
    Se premi Annulla, la lettura si ferma subito; un file che il telefono sta già ricevendo viene finito.
phone-copy-leaving-note = EyeCanSee smette di aspettare. Se il telefono finisce questo file da solo, la copia può restare sul telefono.
phone-copy-cancelled-note = Il telefono finisce questo file, poi EyeCanSee toglie la copia appena fatta.
phone-copy-cancelled-kept-note = Il telefono finisce questo file, che resta.
phone-copy-others = { $n ->
    [one] L'altro file non viene copiato.
   *[other] Gli altri { $n } file non vengono copiati.
}
phone-copy-why = Perché devo aspettare?
# Il titolo della sezione della pagina phone.md della guida che apre `phone-copy-why`: le stesse parole.
phone-copy-why-section = Copie dentro una memoria: il telefono fa da solo
transfer-left = { $percent }%, { $speed }/s, mancano circa { $time }
transfer-removing = Tolgo gli originali
transfer-removed = { $n } di { $total } originali tolti
transfer-summary = { $size } in { $time }, in media { $speed }/s.
transfer-copied = Copia finita
transfer-moved = Spostamento finito
# Titoli di una copia o di uno spostamento che non ha fatto tutto: qualcosa è rimasto fuori, o gli originali sono rimasti dov'erano.
transfer-copied-partly = Copiato in parte
transfer-moved-partly = Spostato in parte
# Gli stessi quando non è arrivato proprio niente.
transfer-copied-none = Nessun file copiato
transfer-moved-none = Nessun file spostato
jobs-report-title = Lavori finiti
transfer-copy-cancelled = Copia annullata
transfer-move-cancelled = Spostamento annullato
transfer-files-copied = { $n ->
    [one] 1 file copiato in **{ $dir }**.
   *[other] { $n } file copiati in **{ $dir }**.
}
transfer-files-moved = { $n ->
    [one] 1 file spostato in **{ $dir }**.
   *[other] { $n } file spostati in **{ $dir }**.
}
transfer-kept-heading = { $n ->
    [one] 1 file non spostato
   *[other] { $n } file non spostati
}
transfer-kept-why = { $n ->
    [one] È stato copiato, ma l'originale è rimasto dov'era.
   *[other] Sono stati copiati, ma gli originali sono rimasti dov'erano.
}
transfer-in-trash-heading = { $n ->
    [one] 1 file sostituito nel cestino
   *[other] { $n } file sostituiti nel cestino
}
transfer-kept-name = { $space ->
    [yes] Motivo: in **{ $folder }** c'è **«{ $name }»**, un nome che comincia con uno spazio.
        Su questo server si può confondere con un altro nome, quindi lì EyeCanSee non elimina niente.
   *[no] Motivo: in **{ $folder }** c'è **«{ $name }»**.
        Su questo server il nome si può confondere con un altro, quindi lì EyeCanSee non elimina niente.
}
transfer-kept-folder = Motivo: il server non dice se **{ $name }** è una cartella o un collegamento a un'altra cartella, quindi EyeCanSee non la elimina.
transfer-empty-heading = { $n ->
    [one] 1 cartella vuota non spostata
   *[other] { $n } cartelle vuote non spostate
}
transfer-empty-why = { $n ->
    [one] È stata copiata, ma l'originale è rimasto dov'era.
   *[other] Sono state copiate, ma gli originali sono rimasti dov'erano.
}
transfer-folders-moved = { $n ->
    [one] 1 cartella spostata in **{ $dir }**.
   *[other] { $n } cartelle spostate in **{ $dir }**.
}
transfer-files-folders-moved = { $files ->
    [one] 1 file
   *[other] { $files } file
} e { $folders ->
    [one] 1 cartella
   *[other] { $folders } cartelle
} spostati in **{ $dir }**.
transfer-skipped = { $n ->
    [one] 1 elemento saltato: il nome c'era già.
   *[other] { $n } elementi saltati: i nomi c'erano già.
}
transfer-trash-skipped = { $n ->
    [one] 1 cartella .EyeCanSee-trash saltata: una copia lascia fuori il cestino di EyeCanSee.
   *[other] { $n } cartelle .EyeCanSee-trash saltate: una copia lascia fuori il cestino di EyeCanSee.
}
transfer-done-before-cancel = { $n } file su { $total } copiati in **{ $dir }** prima dell'annullamento.
transfer-moved-before-cancel = { $n } file su { $total } spostati in **{ $dir }** prima dell'annullamento.
transfer-done-before-error = { $n } file su { $total } copiati in **{ $dir }** prima dell'interruzione.
transfer-moved-before-error = { $n } file su { $total } spostati in **{ $dir }** prima dell'interruzione.
transfer-not-done-after-error = { $n ->
    [one] 1 file non copiato: l'originale è rimasto dov'era.
   *[other] { $n } file non copiati: gli originali sono rimasti dov'erano.
}
transfer-not-moved-after-error = { $n ->
    [one] 1 file non spostato: è rimasto dov'era.
   *[other] { $n } file non spostati: sono rimasti dov'erano.
}
# Lo stesso, sotto i file copiati ma non spostati (transfer-kept-heading): gli altri.
transfer-others-not-moved-after-error = { $n ->
    [one] Un altro file non spostato: è rimasto dov'era.
   *[other] Altri { $n } file non spostati: sono rimasti dov'erano.
}
# Un telefono sparito tra una foto e il suo file .xmp, che non è stato copiato.
transfer-xmp-missing = { $n ->
    [one] Di 1 foto manca il file .xmp: è rimasto dov'era.
   *[other] Di { $n } foto manca il file .xmp: è rimasto dov'era.
}
# Lo stesso, con un file .xmp già lì, non sostituito.
transfer-xmp-old = { $n ->
    [one] Accanto a 1 foto c'è ancora il file .xmp di prima: quello nuovo non è arrivato.
   *[other] Accanto a { $n } foto c'è ancora il file .xmp di prima: quello nuovo non è arrivato.
}
# Annulla dell'ultimo spostamento o copia di file (#377): il suo riquadro, la sua fine.
undo-moving-title = Annullo lo spostamento
undo-copying-title = Annullo la copia
undo-counts = { $n } di { $total } elementi
undo-moved = { $n ->
    [one] 1 elemento rimesso in **{ $dir }**.
   *[other] { $n } elementi rimessi in **{ $dir }**.
}
undo-trashed = { $n ->
    [one] 1 copia spostata nel cestino.
   *[other] { $n } copie spostate nel cestino.
}
undo-partly-title = Annullato in parte
undo-stopped-title = Annullamento fermato
undo-stopped-rest = Il resto si può ancora annullare con **Ctrl + Z**.
undo-changed-heading = { $n ->
    [one] 1 elemento lasciato com'è
   *[other] { $n } elementi lasciati come sono
}
undo-changed-why-move = { $n ->
    [one] È stato cambiato, rinominato o tolto dopo lo spostamento.
   *[other] Sono stati cambiati, rinominati o tolti dopo lo spostamento.
}
undo-changed-why-copy = { $n ->
    [one] È stato cambiato, rinominato o tolto dopo la copia.
   *[other] Sono stati cambiati, rinominati o tolti dopo la copia.
}
undo-taken-heading = { $n ->
    [one] 1 elemento non rimesso al suo posto
   *[other] { $n } elementi non rimessi al loro posto
}
undo-taken-why = { $n ->
    [one] Nella sua cartella c'è già un elemento con quel nome.
   *[other] Nelle loro cartelle ci sono già elementi con quei nomi.
}
undo-failed-heading = { $n ->
    [one] 1 elemento non annullato per un errore
   *[other] { $n } elementi non annullati per un errore
}
undo-in-trash-heading = { $n ->
    [one] 1 file sostituito lasciato nel cestino
   *[other] { $n } file sostituiti lasciati nel cestino
}
undo-in-trash-why = { $n ->
    [one] L'elemento che l'ha sostituito è rimasto com'è.
   *[other] Gli elementi che li hanno sostituiti sono rimasti come sono.
}
undo-gone-heading = { $n ->
    [one] 1 file sostituito non trovato nel cestino
   *[other] { $n } file sostituiti non trovati nel cestino
}
undo-gone-why = { $n ->
    [one] È stato tolto dal cestino, o ripristinato, dopo che hai incollato.
   *[other] Sono stati tolti dal cestino, o ripristinati, dopo che hai incollato.
}
not-replaced-heading = { $n ->
    [one] 1 file non sostituito
   *[other] { $n } file non sostituiti
}
not-replaced-why = { $n ->
    [one] Il file già presente non si è potuto spostare nel cestino: è intatto.
        Il file da incollare è rimasto dov'era.
   *[other] I file già presenti non si sono potuti spostare nel cestino: sono intatti.
        I file da incollare sono rimasti dov'erano.
}
in-clear-title = Cifratura di Windows non mantenuta
in-clear-heading = { $n ->
    [one] 1 file non più cifrato da Windows
   *[other] { $n } file non più cifrati da Windows
}
in-clear-why = { $n ->
    [one] Il file sostituito era cifrato, ma Windows ha rifiutato di cifrare quello nuovo.
   *[other] I file sostituiti erano cifrati, ma Windows ha rifiutato di cifrare quelli nuovi.
}
transfer-copy-stopped = Copia interrotta
transfer-move-stopped = Spostamento interrotto
transfer-links-heading = { $n ->
    [one] 1 collegamento a una cartella saltato
   *[other] { $n } collegamenti a cartelle saltati
}
transfer-links-why = I collegamenti a cartelle non vengono copiati in due casi: su un server FTP, e quando portano all'interno delle cartelle che stai copiando.
transfer-links-why-moved = I collegamenti a cartelle restano dov'erano, con la cartella che li contiene, in due casi: su un server FTP, e quando portano all'interno delle cartelle che stai spostando.
transfer-links-out-heading = { $n ->
    [one] 1 collegamento saltato
   *[other] { $n } collegamenti saltati
}
transfer-links-out-why = { $n ->
    [one] Porta fuori dalla cartella che stai copiando, quindi non viene copiato.
   *[other] Portano fuori dalla cartella che stai copiando, quindi non vengono copiati.
}
transfer-links-out-why-moved = { $n ->
    [one] Porta fuori dalla cartella che stai spostando, quindi resta dov'era, con la cartella che lo contiene.
   *[other] Portano fuori dalla cartella che stai spostando, quindi restano dov'erano, con la cartella che li contiene.
}
notice-guide = Altro nella guida (F1).
error-name-too-long = Il nome è troppo lungo per il telefono: { $detail } caratteri, mentre un telefono ne accetta al massimo 254 (un'emoji conta per due).
    Accorcialo e riprova; sul telefono non è stato scritto niente.
error-phone-name-refused = Il telefono non accetta il nome **"{ $detail }"**: è troppo lungo, finisce con un punto o uno spazio, oppure ha un carattere che un telefono non può scrivere, come ? o :.
    Cambia il nome e riprova; sul telefono non è stato scritto niente.
name-refused-heading = { $n ->
    [one] 1 elemento non copiato per il nome
   *[other] { $n } elementi non copiati per il nome
}
# Lo stesso in uno spostamento.
move-name-refused-heading = { $n ->
    [one] 1 elemento non spostato per il nome
   *[other] { $n } elementi non spostati per il nome
}
name-refused-why = { $n ->
    [one] Il suo nome non si può usare: è rimasto dov'era.
   *[other] I loro nomi non si possono usare: sono rimasti dov'erano.
}
move-left-heading = { $n ->
    [one] 1 elemento non spostato
   *[other] { $n } elementi non spostati
}
move-left-why = { $n ->
    [one] È arrivato durante lo spostamento, o qui non si vede: è rimasto dov'era, con la sua cartella.
   *[other] Sono arrivati durante lo spostamento, o qui non si vedono: sono rimasti dov'erano, con le loro cartelle.
}
copy-failed-heading = { $n ->
    [one] 1 elemento non copiato
   *[other] { $n } elementi non copiati
}
# Lo stesso in uno spostamento.
move-failed-heading = { $n ->
    [one] 1 file non spostato
   *[other] { $n } file non spostati
}
# Lo stesso con almeno una cartella; "one" è una cartella sola.
move-failed-heading-folders = { $n ->
    [one] 1 cartella non spostata
   *[other] { $n } tra file e cartelle non spostati
}
copy-failed-why = { $n ->
    [one] L'originale è rimasto dov'era.
   *[other] Gli originali sono rimasti dov'erano.
}
# Lo stesso quando altri dell'elenco non ci sono più; $n: senza di loro.
copy-failed-others-why = { $n ->
    [one] L'altro originale è rimasto dov'era.
   *[other] Gli altri originali sono rimasti dov'erano.
}
# Dopo, quando tre file di fila non arrivati interi hanno fermato tutto: quelli nemmeno tentati.
copy-stopped-not-whole = { $n ->
    [one] La copia si è fermata dopo tre file di fila non arrivati interi: un altro file non è stato copiato.
   *[other] La copia si è fermata dopo tre file di fila non arrivati interi: altri { $n } file non sono stati copiati.
}
move-stopped-not-whole = { $n ->
    [one] Lo spostamento si è fermato dopo tre file di fila non arrivati interi: un altro file non è stato spostato.
   *[other] Lo spostamento si è fermato dopo tre file di fila non arrivati interi: altri { $n } file non sono stati spostati.
}
list-more = { $n ->
    [one] e un altro
   *[other] e altri { $n }
}
list-more-images = { $n ->
    [one] e un'altra
   *[other] e altre { $n }
}
error-phone-left = Il telefono lavora ancora su **{ $detail }**: EyeCanSee ha smesso di aspettarlo.
    Finché lavora non risponde; se finisce, la copia può restare sul telefono.
error-phone-copy-unseen = Il telefono ha copiato **{ $detail }**, ma ci ha messo più di quanto Windows aspetta, e Windows non mostra la copia. Scollega e ricollega il telefono, poi controlla se la copia c'è: se manca, rifalla.
error-phone-copy-lost = Non si sa se la copia di **{ $detail }** è riuscita: il telefono ci ha messo più di quanto Windows aspetta.
    Aspetta qualche minuto, scollega e ricollega il telefono, poi controlla se la copia c'è: se manca, rifalla.
error-copy-not-made = Il telefono non ha fatto la copia di **{ $detail }**: l'originale non è stato toccato.
error-copy-not-whole = La copia di **{ $detail }** non è arrivata intera: l'originale non è stato toccato.
error-save-not-whole = Il salvataggio di **{ $detail }** non è arrivato intero: l'originale non è stato toccato.
error-pc-space = Non c'è abbastanza spazio libero su questo computer per **{ $detail }**: un file grande, per essere copiato dentro il telefono, passa da questo computer.
    Libera un po' di spazio e riprova.
error-phone-full = Il telefono non ha accettato il file: la memoria è piena, oppure il file è troppo grande per quella memoria (su una scheda di memoria FAT32 un file deve restare sotto i 4 GB).
error-phone-space = Non c'è abbastanza spazio libero sul telefono per **{ $detail }**.
error-phone-not-made = Il telefono non ha creato **"{ $detail }"** e non dice perché. Prova con un altro nome o in un'altra cartella.
error-phone-not-made-brief = il telefono non l'ha creato e non dice perché
error-move-same-item = Spostamento fermato: nella destinazione c'è già **{ $detail }**, ed è lo stesso elemento, raggiunto da un altro indirizzo o da un collegamento.
    È rimasto com'era.
error-move-not-told = Spostamento fermato prima di copiare **{ $detail }**: è rimasto dov'era.
    EyeCanSee non è riuscito a capire se l'elemento da sostituire e l'originale erano la stessa cosa.
error-paste-inside = Una cartella non può andare dentro se stessa: **{ $detail }**
error-cancelled = Annullato.
error-too-deep = Troppe cartelle una dentro l'altra in **{ $detail }**
menu-about = Informazioni su EyeCanSee
menu-meta = Riquadri dei metadati
about-slogan = Foto, video, 3D, CAD e PDF: un programma solo.
about-tagline = Un posto solo per gestire foto, video, modelli 3D, disegni CAD e PDF, ovunque siano.
about-license = Software libero con licenza GNU General Public License, versione 3 o successiva.
about-warranty =
    È distribuito senza alcuna garanzia, nei limiti consentiti dalla legge: lo usi a tuo rischio.
    Puoi copiarlo, condividerlo e modificarlo secondo i termini di questa licenza.
about-license-link = Testo della licenza
about-source = Codice sorgente su GitHub
about-third-party = Realizzato con librerie open source: le loro licenze sono incluse in ogni pacchetto di EyeCanSee.
about-third-party-link = Licenze delle librerie
about-gpu = Scheda video in uso:
about-gpu-copy = Copia (per segnalare un problema)
about-copyright = © 2026-2027 Pierluigi Montinaro
gpu-discrete = scheda dedicata
gpu-integrated = scheda integrata
gpu-virtual = scheda virtuale
gpu-cpu = processore (senza scheda video)
gpu-other = altra scheda
menu-open-selected = Apri
menu-next = Successivo
menu-prev = Precedente
menu-first = Primo
menu-last = Ultimo
menu-first-page = Prima pagina
menu-last-page = Ultima pagina
menu-first-file = Primo file
menu-last-file = Ultimo file
menu-parent = Cartella superiore

key-enter = Invio
key-backspace = Backspace
key-home = Inizio
key-end = Fine
# Su un PDF nel visore, dove Inizio e Fine vanno alla prima e all'ultima pagina (PDF35).
key-ctrl-home = Ctrl + Inizio
key-ctrl-end = Ctrl + Fine

tb-up = Cartella superiore (Backspace)
tb-address-hint = Cartella, ftp://… o sftp://…
tb-address-copy = Copia l'indirizzo
tb-address-paste = Incolla un indirizzo (poi Invio)
tb-thumb-size = Dimensione miniature
tb-thumb-size-fixed = Nella vista a dettagli le miniature hanno una misura sola

status-folders = Cartelle: { $n }
status-images = Immagini: { $n }
status-documents = Documenti: { $n }
status-videos = Video: { $n }
status-audio = Audio: { $n }
status-deleting = Eliminazione in corso: { $n }…
status-file-removed = **{ $name }** è stato rimosso dal dispositivo.
status-folder-gone = La cartella { $name } non c'è più: ora è aperta { $parent }.
delete-phone-busy = Il telefono sta { $what ->
        [move] spostando
       *[other] copiando
    } **{ $name }** ({ $s } s): **{ $button }** si attiva quando ha finito.
quit-phone-title = Il telefono sta ancora lavorando
quit-phone-ask = Il telefono sta { $what ->
        [move] spostando
       *[other] copiando
    } **{ $name }** da solo e non si può fermare. Chiudere EyeCanSee adesso?

    Il telefono può finire questo file da solo: { $later ->
        [removed] in quel caso EyeCanSee toglie la copia la prossima volta che apre il telefono.
        [moved] in quel caso il file si trova nel posto nuovo.
       *[other] in quel caso la copia può restare sul telefono.
    }
quit-phone-yes = Chiudi EyeCanSee
quit-phone-no = Continua ad aspettare
quit-copy-title = Chiudere EyeCanSee?
quit-copy-ask = { $what ->
        [move] { $to ->
                [phone]
                    { "**" }Uno spostamento è ancora in corso.**

                    Se chiudi adesso, lo spostamento **viene interrotto**:
                    - ciò che è già arrivato **resta**
                    - un file che il telefono sta già ricevendo **viene finito e resta**
                    - gli originali non ancora tolti **restano dove erano**

                    EyeCanSee si chiude **appena lo spostamento si è fermato**.
               *[other]
                    { "**" }Uno spostamento è ancora in corso.**

                    Se chiudi adesso, lo spostamento **viene interrotto**:
                    - ciò che è già arrivato **resta**
                    - il file a metà **viene tolto**
                    - gli originali non ancora tolti **restano dove erano**
            }
       *[other] { $to ->
                [phone]
                    { "**" }Una copia è ancora in corso.**

                    Se chiudi adesso, la copia **viene interrotta**:
                    - i file già copiati **restano**
                    - un file che il telefono sta già ricevendo **viene finito e resta**: il telefono deve riceverlo intero

                    EyeCanSee si chiude **appena la copia si è fermata**.
                [removed]
                    { "**" }Una copia è ancora in corso.**

                    Se chiudi adesso, la copia **viene interrotta**:
                    - i file già copiati **restano**
                    - il telefono **finisce il file in corso**, poi EyeCanSee **toglie quella copia**

                    EyeCanSee si chiude **appena la copia si è fermata**.
                [kept]
                    { "**" }Una copia è ancora in corso.**

                    Se chiudi adesso, la copia **viene interrotta**:
                    - i file già copiati **restano**
                    - il telefono **finisce il file in corso**, che **resta**

                    EyeCanSee si chiude **appena la copia si è fermata**.
               *[other]
                    { "**" }Una copia è ancora in corso.**

                    Se chiudi adesso, la copia **viene interrotta**:
                    - i file già copiati **restano**
                    - il file a metà **viene tolto**
            }
    }
quit-convert-title = Chiudere EyeCanSee?
quit-convert-ask = **Una conversione è ancora in corso.**

    Se chiudi adesso, la conversione **viene interrotta**:
    - i file già convertiti **restano**
    - nessun file **resta a metà**
# La stessa, mentre tutte le immagini vanno in un solo PDF (#22): non ne resta niente.
quit-convert-ask-pdf = **Una conversione è ancora in corso.**

    Se chiudi adesso, la conversione **viene interrotta**: il PDF **non viene creato**
quit-convert-ask-copy = **Una copia è ancora in corso.**

    Se chiudi adesso, la copia **viene interrotta**:
    - i file già copiati **restano**
    - il file a metà **viene tolto**
# Under EyeCanSee's name in the desktop's own window, when the user logs out or shuts down: why it asks to wait.
log-out-unsaved = Modifiche non salvate
log-out-saving = Salvataggio di un file in corso
quit-convert-no = Continua la conversione
quit-convert-no-copy = Continua la copia
quit-undo-ask = **Un annullamento è ancora in corso.**

    Se chiudi adesso, l'annullamento **viene interrotto**:
    - ciò che è già stato annullato **resta così**
    - il resto **resta dov'è**, e **non si potrà più annullare**
quit-undo-no = Continua l'annullamento
quit-export-ask = **Un'esportazione è ancora in corso.**

    Se chiudi adesso, l'esportazione **viene interrotta**:
    - i modelli già esportati **restano**
    - nessun file **resta a metà**
quit-export-no = Continua l'esportazione
quit-save-as-ask = { $to ->
        [phone]
            { "**" }Un salvataggio è ancora in corso.**

            Se chiudi adesso, EyeCanSee **si chiude appena il file è salvato**.
        [many]
            { "**" }Il salvataggio di { $n } file è ancora in corso.**

            Se chiudi adesso, EyeCanSee **si chiude appena sono tutti salvati**.
        [mixed]
            { "**" }Alcuni salvataggi sono ancora in corso.**

            Se chiudi adesso:
            - quelli che stanno già scrivendo sull'originale **vengono finiti**, poi EyeCanSee si chiude
            - gli altri **vengono annullati**, e i loro originali **restano come sono**
       *[other]
            { "**" }Un salvataggio è ancora in corso.**

            Se chiudi adesso, il salvataggio **viene interrotto**:
            - l'originale **resta com'è**
            - il file a metà **viene tolto**
    }
quit-save-as-no = Continua il salvataggio
# La ✕ della finestra un'altra volta, mentre EyeCanSee aspetta quel salvataggio.
quit-save-stuck-ask = { $to ->
        [many]
            { "**" }I salvataggi non sono ancora finiti.**

            Se chiudi lo stesso, le modifiche non ancora salvate **possono andare perse** e un file nuovo **può restare a metà**. Gli originali **non si perdono**: se ne manca uno, riapri quella cartella.
        [new]
            { "**" }Il salvataggio non è ancora finito.**

            Se chiudi lo stesso, le modifiche non ancora salvate **possono andare perse** e il file nuovo **può restare a metà**.
       *[one]
            { "**" }Il salvataggio non è ancora finito.**

            Se chiudi lo stesso, le modifiche non ancora salvate **possono andare perse** e il file nuovo **può restare a metà**. L'originale **non si perde**: se manca, riapri quella cartella.
    }
quit-save-stuck-no = Continua ad aspettare
quit-save-stuck-yes = Chiudi lo stesso
quit-delete-ask = **Un'eliminazione è ancora in corso.**

    Se chiudi adesso, l'eliminazione **viene interrotta**:
    - ciò che è già stato eliminato **resta eliminato**
    - il resto **resta dov'è**
quit-delete-no = Continua l'eliminazione
quit-empty-ask = **Il cestino si sta ancora svuotando.**

    Se chiudi adesso, lo svuotamento **viene interrotto**:
    - ciò che è già stato eliminato **resta eliminato**
    - il resto **resta nel cestino**
quit-empty-no = Continua lo svuotamento
quit-print-ask = **Una stampa è ancora in preparazione.**

    Se chiudi adesso, la stampa **viene annullata**: alla stampante non arriva niente.
quit-print-no = Continua la preparazione
quit-duplicates-ask = **Una ricerca dei duplicati è ancora in corso.**

    Se chiudi adesso, la ricerca **viene interrotta**. Nessun file viene toccato.
quit-duplicates-no = Continua la ricerca
quit-download-ask = **Uno scaricamento è ancora in corso.**

    Se chiudi adesso, lo scaricamento **si ferma**.
quit-download-no = Continua lo scaricamento
quit-restore-ask = **Un ripristino dal cestino è ancora in corso.**

    Se chiudi adesso, il ripristino **viene interrotto**:
    - ciò che è già tornato al suo posto **resta lì**
    - il resto **resta nel cestino**
quit-restore-no = Continua il ripristino
quit-print-sheets-ask = **Una stampa è ancora in corso.**

    Se chiudi adesso, la stampa **viene interrotta**:
    - i fogli già mandati alla stampante **possono uscire lo stesso**
    - gli altri **non vengono stampati**
quit-print-sheets-no = Continua la stampa
quit-update-ask = **EyeCanSee sta ancora scaricando un aggiornamento.**

    Se chiudi adesso, lo scaricamento **viene interrotto**: EyeCanSee **non viene aggiornato**, e l'aggiornamento si scarica di nuovo al prossimo controllo.
quit-copy-yes = Chiudi EyeCanSee
quit-copy-no = { $what ->
        [move] Continua lo spostamento
       *[other] Continua la copia
    }
phone-left-removed = { $n ->
    [one] Copia annullata tolta dal telefono: **{ $name }**.
   *[other] **{ $n }** copie annullate tolte dal telefono.
}
phone-left-cut-short = { $n ->
    [one] Copia annullata rimasta a metà sul telefono: **{ $name }**.
   *[other] **{ $n }** copie annullate rimaste a metà sul telefono.
}
phone-left-title = { $n ->
    [one] Copia annullata sul telefono
   *[other] Copie annullate sul telefono
}
status-phone-working = Il telefono sta { $what ->
        [move] spostando
       *[other] copiando
    } { $name } ({ $s } s)…
status-phone-deaf = Il telefono sta scrivendo **{ $name }**: le sue cartelle si aprono quando ha finito.
status-phone-waiting = Il telefono non risponde da { $s } s ({ $name }): aspetto…
status-phone-waiting-open = Il telefono non risponde da { $s } s: aspetto…
status-phone-stalled = Windows non comunica col telefono da { $s } s: di solito si riprende in 5-6 minuti, oppure scollega e ricollega il cavo
phone-stalled =
    { "**" }Windows ha perso il collegamento con il telefono.**

    Di solito si riprende da solo in 5-6 minuti. Se non vuoi aspettare, scollega e ricollega il cavo (poi "Trasferimento file").
    Telefono e file sono a posto.
phone-stalled-upload =
    { "**" }Windows ha perso il collegamento con il telefono.**

    Di solito si riprende da solo in 5-6 minuti. Se non vuoi aspettare, scollega e ricollega il cavo (poi "Trasferimento file").
    Telefono e file sono a posto.

    { "**" }{ $name }** andrà ricopiato.
phone-stalled-why = Perché succede?
phone-stalled-url = https://github.com/IoSonoPiero/eyecansee/blob/main/docs/phone-stall.it.md
status-copied = { $n ->
    [one] 1 elemento copiato: Ctrl + V per incollare
   *[other] { $n } elementi copiati: Ctrl + V per incollare
}
status-cut = { $n ->
    [one] 1 elemento tagliato: Ctrl + V per spostare
   *[other] { $n } elementi tagliati: Ctrl + V per spostare
}
status-taken-out = { $cut ->
    [yes] Non più tagliati: { $n }
   *[no] Non più copiati: { $n }
}
status-clip-from = { $cut ->
    [yes] Da: { $dir }. Clic destro su un file per non tagliarlo più
   *[no] Da: { $dir }. Clic destro su un file per non copiarlo più
}
status-temp-copy = Copia temporanea fatta da Windows, non l'originale: per tenere le modifiche usa Salva come…
status-taken-from-gvfs = Il telefono ora è aperto in EyeCanSee. Per aprirlo nel file manager, chiudi EyeCanSee.
status-through-mount = Il telefono è aperto tramite il file manager, che è più lento
status-marked = Selezionati: { $n } ({ $size })
decimal-separator = ,
date-format = %d/%m/%Y %H:%M
date-day-format = %d/%m/%Y

options-title = Opzioni
opt-remember-location = Riapri l'ultima cartella all'avvio
opt-remember-scroll = Ricorda fin dove eri arrivato in ogni cartella
opt-remember-scroll-hint = Tornando in una cartella già vista, la griglia riparte dal punto in cui l'avevi lasciata invece che dalla prima miniatura. Vale finché EyeCanSee resta aperto.
opt-wrap-around = Dopo l'ultima immagine ricomincia dalla prima
opt-wrap-around-hint = Andando indietro dalla prima immagine, mostra l'ultima.
    Spenta: il visore si ferma alla prima e all'ultima immagine.
opt-close-to-grid = La ✕ della finestra torna alla griglia
opt-close-to-grid-hint = Accesa: la ✕ fa come Esc e chiude una cosa alla volta, prima l'editor, poi il visore, poi EyeCanSee.
    Spenta: la ✕ chiude EyeCanSee anche dal visore e dall'editor; dal visore lo chiude anche Esc (a schermo intero, prima esce dallo schermo intero).
    Se ci sono modifiche non salvate, prima chiede cosa farne.
opt-wheel = Rotellina del mouse nel visore:
opt-wheel-zoom = Ingrandisce e rimpicciolisce
opt-wheel-next = Mostra l'immagine successiva o precedente
opt-wheel-hint = Tenendo premuto Ctrl, la rotellina ingrandisce sempre.
# Options > PDF: a card for each subject, with its title (the first is default-app-title).
opt-pdf-wheel-title = Rotellina del mouse
opt-wheel-pdf = Su un PDF la rotellina scorre sempre le pagine; Ctrl + rotellina ingrandisce.
opt-pdf-rules-title = Divieti del documento
opt-pdf-print-rule = Rispetta il divieto di stampa, quando il PDF lo chiede
opt-pdf-copy-rule = Rispetta il divieto di copiare il testo, quando il PDF lo chiede
opt-pdf-change-rule = Rispetta il divieto di modifica, quando il PDF lo chiede
opt-pdf-rules-about = Alcuni PDF chiedono di non essere stampati, di non essere modificati o di non copiarne il testo. Con la casella spenta EyeCanSee lo fa lo stesso. La password per aprire un PDF serve sempre.
# The scaling of a picture on its sheet, in the print window (`print::window`).
opt-pdf-print-scaling-none = Nessuna
opt-pdf-print-scaling-shrink = Riduci alla zona stampabile
opt-pdf-print-scaling-fit = Adatta alla zona stampabile
opt-double = Doppio clic nel visore:
opt-double-grid = Torna alla griglia
opt-double-full = Va a schermo intero
opt-double-hint = A schermo intero un altro doppio clic torna alla finestra; Esc fa lo stesso.
opt-max-zoom = Ingrandimento massimo nel visore:
opt-max-zoom-hint = Fin dove la rotellina e il tasto + possono ingrandire un'immagine.
    A 100% un pixel dell'immagine occupa un pixel dello schermo.
opt-remember-location-hint = Quando EyeCanSee parte senza una cartella (per esempio dal menu delle applicazioni), apre quella che stavi guardando alla chiusura. Un server salvato si riapre con la sua password salvata; negli altri server può servire riscrivere la password.
opt-cache-maintenance = Pulizia della cache delle miniature
opt-cache-maintenance-hint = Una volta a ogni avvio, per ogni indirizzo aperto: elimina le miniature delle immagini cancellate, rifà quelle delle immagini modificate e tiene la cache entro il limite. Le cartelle che non si trovano o non si raggiungono vengono saltate.
opt-cache-limit = Limite della cache
opt-window = Finestra all'avvio
opt-window-normal = Dimensione normale
opt-window-maximized = Massimizzata
opt-window-remember = Dimensione che aveva alla chiusura
opt-language = Lingua
opt-language-system = Come il sistema
# Options > General: a slider in seconds (#464). In the hint, the names of opt-double and opt-double-full.
opt-double-time = Tempo per il doppio clic:
opt-double-time-hint = Quanto tempo hai per fare il secondo clic. Aumentalo se i tuoi doppi clic non vengono riconosciuti. Vale in tutto EyeCanSee.
    Con "Doppio clic nel visore" impostato su "Va a schermo intero", un clic su un video aspetta questo tempo prima di mettere in pausa o riprodurre.
opt-theme = Colori
opt-theme-system = Come il sistema
opt-theme-light = Chiari
opt-theme-dark = Scuri
opt-smooth = Ammorbidisci le immagini mostrate sotto il 100%
opt-smooth-hint = Rende lisci i bordi e i dettagli fini (erba, capelli, righe sottili) quando un'immagine è mostrata rimpicciolita, nel visore, nel carosello, nell'editor e nelle miniature.
    Spenta: un po' più nitida, ma con scalini e grana.
    Sopra il 100% non cambia nulla.
opt-smooth-halves = Veloce
opt-smooth-halves-hint = Il più leggero per la scheda video.
    Su motivi molto fitti possono restare disegni appena visibili che nell'immagine non ci sono.
opt-smooth-whole = Preciso
opt-smooth-whole-hint = Quasi nessun disegno falso, ma più lavoro per la scheda video, soprattutto con immagini molto rimpicciolite.
opt-smooth-mitchell = Morbido
opt-smooth-mitchell-hint = Come Preciso, ma con meno aloni attorno ai bordi e un po' meno nitido.
opt-graphics = Grafica: disegna con
opt-graphics-hint = Il sistema che EyeCanSee usa per disegnare con la scheda video.
    DirectX 12: lo schermo non lampeggia passando a schermo intero (F11, carosello).
    Vulkan: sceglilo se con DirectX 12 immagini o video non si vedono bene.
opt-graphics-directx12 = DirectX 12
opt-graphics-vulkan = Vulkan
vulkan-failed-title = Vulkan non è partito
vulkan-failed-text = L'ultimo avvio con Vulkan non è arrivato a mostrare la finestra: EyeCanSee ora disegna con DirectX 12.
    Puoi cambiarlo in Strumenti > Opzioni… > Aspetto.
graphics-broken-title = Il driver della scheda video non funziona
graphics-broken-text = Un avvio con Vulkan si è chiuso prima di mostrare la finestra, e la scheda video non sa disegnare con DirectX 12.
    EyeCanSee ora disegna senza la scheda video, più lentamente.
    Aggiorna il driver dal sito del produttore del PC o della scheda video.
    Poi, per riprovare la scheda, scegli Vulkan in Strumenti > Opzioni… > Aspetto.
graphics-no-window = EyeCanSee non è riuscito ad aprire la sua finestra: il driver della scheda video non funziona.
    Aggiornalo dal sito del produttore del PC o della scheda video, poi avvia di nuovo EyeCanSee.
graphics-no-window-linux = EyeCanSee non è riuscito ad aprire la sua finestra con questa scheda video.
    La guida, in Scheda video, dice cosa provare: https://github.com/IoSonoPiero/eyecansee/blob/main/docs/help/it/limits.md

devices = Dispositivi
servers = Server
network = Rete
network-forget = Togli dall'elenco
this-computer = Questo computer
device-mount-hint = Disco non ancora aperto ({ $device }): fai clic per aprirlo
error-mount = Impossibile aprire il disco.
    ({ $detail })
mount-not-allowed = il sistema non ha dato il permesso
opt-purge = Svuota la cache delle miniature…
opt-purge-confirm = Eliminare { $n } miniature ({ $size })?

    Le tue immagini non vengono toccate: le miniature si rifanno quando servono.
opt-purge-yes = Svuota
opt-purge-no = Annulla
opt-copies-hint = Di ogni immagine, modello 3D o disegno aperto da un telefono o da un server si tiene una copia su questo computer. Se lo riapri e non è cambiato, si legge da qui invece di scaricarlo di nuovo. Le copie le puoi leggere solo tu; quando il loro spazio è pieno, si tolgono prima quelle che non apri da più tempo.
opt-copies-space = Spazio per le copie dei file aperti da telefoni e server
opt-unit-mb = MB
opt-unit-gb = GB
opt-copies-empty = Elimina le copie…
opt-copies-empty-confirm = { $n ->
    [one] Eliminare 1 copia ({ $size })?
   *[other] Eliminare { $n } copie ({ $size })?
}

    I file sui telefoni e sui server non vengono toccati: si scaricano di nuovo quando si aprono.

meta-title = Metadati
meta-collapse = Comprimi il pannello
meta-expand = Espandi il pannello
# For screen readers only: the edge of a panel, dragged to make it wider or narrower.
panel-resize = Ridimensiona il pannello
meta-file = File
meta-file-name = Nome
meta-file-size = Dimensione
meta-file-date = Data del file
meta-pixels = Pixel
meta-pages = Pagine
meta-pages-of = { $total } (dati della pagina { $n })
meta-bytes = byte
thousands-separator = .
meta-camera = Fotocamera
meta-shot = Scatto
meta-image = Immagine
meta-gps = Posizione
meta-drawing = Disegno
cad-props-none = Nessuna proprietà né cartiglio in questo disegno
cad-prop-title = Titolo
cad-prop-subject = Oggetto
cad-prop-author = Autore
cad-prop-keywords = Parole chiave
cad-prop-comments = Commenti
cad-prop-revision = Numero di revisione
cad-prop-saved-by = Salvato l'ultima volta da
cad-title-block = Cartiglio
meta-make = Marca
meta-model = Modello
meta-lens = Obiettivo
meta-software = Software
meta-taken = Data dello scatto
meta-exposure = Esposizione
meta-aperture = Diaframma
meta-iso = ISO
meta-focal = Lunghezza focale
meta-flash = Flash
meta-flash-yes = Scattato
meta-flash-no = Non scattato
meta-width = Larghezza
meta-height = Altezza
meta-format = Formato
meta-color = Colore
meta-color-rgb = RGB
meta-color-rgba = RGB con trasparenza
meta-color-gray = Scala di grigi
meta-color-graya = Scala di grigi con trasparenza
meta-depth = Profondità
meta-duration = Durata
meta-fps = Fotogrammi al secondo
meta-video-codec = Video
meta-audio = Audio
# I canali dell'audio di un video, dopo il codec e i kHz: "AAC 48 kHz stereo".
meta-audio-mono = mono
meta-audio-stereo = stereo
meta-audio-channels = { $n } canali
meta-bitrate = Bit rate
meta-color-uncalibrated = Non calibrato
meta-colorspace = Spazio colore
meta-altitude = Altitudine
meta-gps-date = Data GPS
meta-speed-avg = Velocità media
meta-speed-max = Velocità massima
meta-coords = Coordinate
meta-info = Descrizione
meta-xmp-title = Titolo
meta-xmp-caption = Didascalia
meta-xmp-keywords = Parole chiave
meta-xmp-rating = Valutazione
meta-xmp-rejected = Scartata
meta-xmp-label = Etichetta
meta-xmp-creator = Autore
meta-xmp-rights = Copyright
meta-xmp-sidecar = File XMP
meta-label-red = Rosso
meta-label-yellow = Giallo
meta-label-green = Verde
meta-label-blue = Blu
meta-label-purple = Viola
meta-map = Apri sulla mappa
meta-close = Chiudi (si riapre da Visualizza o col pulsante ℹ)
meta-none-selected = Seleziona un file
meta-loading = Lettura…
loading-file = Caricamento del file in corso…
meta-no-exif = Questo file non contiene metadati
meta-empty = Nessun dato
tb-meta = Metadati: mostra o nascondi i riquadri

# The two views of the grid (#449): entries of View, and the button after the order, which says the other one.
view-grid = Griglia
view-details = Dettagli
key-view-grid = Ctrl + 1
key-view-details = Ctrl + 2
view-grid-hint = Vista a griglia (Ctrl + 1)
view-details-hint = Vista a dettagli (Ctrl + 2)
sort-by = Ordina per
sort-name = Nome
sort-date = Data di modifica
sort-size = Dimensione
sort-type = Tipo
sort-desc = Ordine decrescente
show-menu = Mostra
show-all = Immagini, video e audio
show-images = Solo immagini
show-videos = Solo video
show-audio = Solo audio
# #350: the jump to a name typed in the grid, and the filter of Ctrl+I.
menu-filter = Filtra…
key-filter = Ctrl + I
filter-label = Filtro:
filter-hint = Parte del nome, o *.jpg
filter-close = Chiudi il filtro (Esc)
filter-nothing = Niente in questa cartella corrisponde a "{ $text }"
status-filter = Filtro "{ $text }": { $n } su { $total }
jump-box = Vai a:
sort-asc = Ordine crescente
# The details view (#449): the titles of its columns are those of "Sort by", but for this one.
column-resolution = Risoluzione
# The type of a folder, in the column Type.
column-folder = Cartella
# A folder or a disk of the tree, after its name, for screen readers only.
tree-row-open = cartella aperta
tree-row-closed = cartella chiusa

menu-delete = Elimina…
key-delete = Canc
menu-delete-permanent = Elimina definitivamente…
menu-rename = Rinomina…
rename-title = Nuovo nome
rename-ok = Rinomina
rename-bad = Nome non valido
rename-taken = Nella cartella c'è già un elemento con questo nome
rename-unseen = Con questo nome il file non sarà più riconosciuto e non comparirà nella griglia.
rename-hidden = Con questo nome il file diventa nascosto e non comparirà nella griglia.
rename-folder-hidden = Con questo nome la cartella diventa nascosta e non comparirà nella griglia.
error-exists = Esiste già un elemento con questo nome: **{ $detail }**
error-save-temp-copy = Questo file è una copia temporanea fatta da Windows: l'originale è altrove, per esempio sul telefono.
    Usa Salva come…
    ({ $detail })
error-save-gvfs = Questa cartella è aperta tramite il file manager: qui EyeCanSee non salva sopra un file, perché l'originale potrebbe andare perso.
    Usa Salva come…
    ({ $detail })
delete-confirm-dir-trash = Spostare la cartella **"{ $name }"**, con tutto quello che contiene, **nel cestino**?
delete-confirm-dir-folder = Spostare la cartella **"{ $name }"**, con tutto quello che contiene, nel **Cestino di questa cartella** (la cartella nascosta .EyeCanSee-trash)?

    Potrai **ripristinarla** da EyeCanSee con **Apri il cestino**, in cima alla griglia.
delete-confirm-dir-permanent = Eliminare **definitivamente** la cartella **"{ $name }"** e tutto quello che contiene?

    { "**" }Non si può annullare.**
key-shift-delete = Maiusc + Canc
delete-confirm-trash = Spostare **"{ $name }"** ({ $size }) **nel cestino**?
delete-confirm-folder = Spostare **"{ $name }"** ({ $size }) nel **Cestino di questa cartella** (la cartella nascosta .EyeCanSee-trash)?

    Potrai **ripristinarlo** da EyeCanSee con **Apri il cestino**, in cima alla griglia.
delete-confirm-permanent = Eliminare **definitivamente** **"{ $name }"** ({ $size })?

    { "**" }Non si può annullare.**
delete-confirm-many-trash = Spostare **{ $n } elementi nel cestino**?

    File: { $size }.{ $folders }
delete-confirm-many-folder = Spostare **{ $n } elementi** nel **Cestino della loro cartella** (la cartella nascosta .EyeCanSee-trash)?

    File: { $size }.{ $folders }

    Potrai **ripristinarli** da EyeCanSee con **Apri il cestino**, in cima alla griglia.
delete-confirm-many-permanent = Eliminare **definitivamente { $n } elementi**?

    File: { $size }.{ $folders }
    { "**" }Non si può annullare.**
delete-confirm-many-mixed = Spostare **{ $n } elementi nel cestino**? Quelli su un disco senza Cestino (chiavetta USB, scheda di memoria, unità di rete) vanno nel **Cestino della loro cartella** (la cartella nascosta .EyeCanSee-trash).

    File: { $size }.{ $folders }
delete-confirm-many-some-permanent = Eliminare **{ $n } elementi**? **{ $k } vengono eliminati definitivamente**; gli altri vanno nel cestino.

    File: { $size }.{ $folders }
    { "**" }Non si può annullare.**
delete-bin-off-disk = Il Cestino è spento per questo disco.
delete-bin-off-computer = Il Cestino è spento su questo computer.
delete-many-folders = Le cartelle vengono eliminate con tutto quello che contengono.
delete-unseen-found = { $n ->
    [one] Questa cartella contiene
   *[other] La cartella **{ $folder }** contiene
} file o cartelle che EyeCanSee non mostra, per esempio **{ $name }**.
    { $how ->
        [permanent] Verranno eliminati anche quelli
       *[trash] Finiranno nel cestino anche quelli
    }: controllala con il file manager se non sei sicuro.
delete-unseen-failed = Non è stato possibile controllare la cartella: potrebbe contenere file o cartelle che EyeCanSee non mostra.
delete-name-unsure = { $space ->
    [yes] Eliminazione fermata: in **{ $folder }** c'è **«{ $name }»**, un nome che comincia con uno spazio.
        Su questo server si può confondere con un altro nome: c'è il rischio di eliminare qualcos'altro.
   *[no] Eliminazione fermata: in **{ $folder }** c'è **«{ $name }»**.
        Su questo server il nome si può confondere con un altro: c'è il rischio di eliminare qualcos'altro.
}
delete-folder-or-link = Eliminazione fermata: il server non dice se **{ $name }** è una cartella o un collegamento a un'altra cartella.
    Se fosse un collegamento, si eliminerebbero i file di quell'altra cartella.
delete-move-to-trash = Sposta nel cestino
delete-yes = Elimina
delete-no = Annulla
opt-local-permanent = Elimina definitivamente i file di questo computer, senza cestino (pericoloso)
opt-local-permanent-hint = I file eliminati non si possono recuperare. Con l'opzione spenta vanno nel cestino del sistema.
opt-remote-delete = Eliminare su telefoni e server (non hanno un cestino):
opt-remote-delete-folder = Sposta nella cartella nascosta .EyeCanSee-trash accanto al file
opt-remote-delete-permanent = Elimina definitivamente
opt-tab-general = Generale
opt-tab-look = Aspetto
opt-tab-viewer = Visore
opt-tab-pdf = PDF
opt-tab-ocr = OCR
opt-tab-deleting = Eliminazione
opt-tab-thumbnails = Miniature
opt-tab-addons = Componenti aggiuntivi
opt-tab-diagnostics = Diagnosi
opt-log = Scrivi un registro di diagnosi, dal prossimo avvio
opt-log-hint = A ogni avvio EyeCanSee scrive ciò che fa in un file nuovo, nella cartella dei registri: allegalo quando segnali un problema. A 5 MB comincia un file nuovo; si tengono i 10 file più recenti e i più vecchi si cancellano.
opt-log-private = Il registro contiene i nomi delle cartelle e dei file che apri, gli indirizzi e i nomi utente dei tuoi server e i numeri di serie dei tuoi telefoni: leggilo prima di allegarlo a una segnalazione pubblica.
opt-log-variable = La variabile d'ambiente EYECANSEE_LOG è impostata: decide lei dove va il registro, e questo interruttore non ha effetto.
opt-log-now = Questa sessione scrive il registro in { $file }
opt-log-folder = Apri la cartella dei registri
opt-addons-text = Si scaricano solo se li vuoi.
    Ognuno ti viene proposto anche quando serve.
# Options > OCR: the heads of the columns of the languages.
opt-ocr-search = Cerca una lingua…
opt-ocr-language = Lingua
opt-ocr-alphabet = Alfabeto
opt-ocr-fast = Veloce
opt-ocr-best = Migliore
# The two groups of the languages, when some are already here.
opt-ocr-here = Scaricate
opt-ocr-others = Altre lingue
opt-ocr-alphabets = Non trovi la lingua? Scegli l'alfabeto
opt-ocr-needed = Non si può togliere: serve a { $languages }.
# What a cell of the table does, under the pointer and for a screen reader: "Scarica Italiano, Veloce (2,6 MB)".
opt-ocr-download = Scarica { $language }, { $quality } ({ $size })
opt-ocr-remove = Togli { $language }, { $quality }
opt-ocr-update = Aggiorna { $language }, { $quality }
opt-ocr-cancel = Annulla lo scaricamento di { $language }, { $quality }
opt-under-thumbs = Sotto le miniature
opt-under-thumbs-hint = I dati scelti vanno su una riga sotto il nome. Con le miniature piccole resta solo il nome.
opt-under-name = Nome
opt-under-pixels = Dimensioni in pixel
opt-under-pixels-hint = Si leggono da ogni foto quando si fa la sua miniatura e si conservano con lei: la volta dopo compaiono subito.
opt-under-size = Peso
opt-under-date = Data
opt-under-date-hint = Quando la foto è stata scattata, se il file lo dice; altrimenti quando il file è stato modificato. Passando il mouse sulla data, un suggerimento dice quale delle due è.
opt-under-duration = Durata
opt-under-duration-hint = Di video e audio, accanto alla data. Letta una volta da ogni file e conservata con la sua miniatura.
opt-under-drawing = Numero e revisione del disegno
opt-under-drawing-hint = Dei disegni DWG e DXF, prima del peso: dal cartiglio (attributi come DWG_NO o NUMERO, e REV), altrimenti dal titolo e dal numero di revisione del disegno. Letti una volta da ogni disegno e conservati con la sua miniatura.
thumb-pixels = { $w } × { $h }
# After the number of a CAD drawing, under its thumbnail: "A-101 rev. C"
thumb-revision = rev. { $revision }
thumb-taken-on = Scattata il { $date }
thumb-recorded-on = Registrato il { $date }
tip-taken = Scattata
tip-recorded = Registrato
thumb-modified-on = Ultima modifica: { $date }
thumb-too-large = Troppo grande per la miniatura
trash = Cestino
menu-restore = Ripristina
menu-restore-all = Ripristina tutto
menu-empty-trash = Svuota il cestino…
trash-bar-has = Questa cartella ha un cestino
trash-open = Apri il cestino
trash-bar-inside = Cestino della cartella { $folder }
delete-confirm-empty-trash = **Svuotare questo cestino?**

    Tutto quello che contiene viene eliminato **definitivamente**.
    { "**" }Non si può annullare.**
restore-taken = In **"{ $folder }"** c'è già un elemento chiamato **"{ $name }"**.
restore-replace = Sostituisci
restore-keep-both = Tieni entrambi
restore-merge = Unisci
delete-ntfs = Questo è un **disco NTFS**: l'app File (Nautilus) non riesce a ripristinare i file dal cestino di questo disco.
    Il file si può comunque ripristinare: la guida (F1), in Eliminare e cestino, dice come.

opt-check-updates = Controlla gli aggiornamenti all'avvio
opt-check-updates-hint = All'avvio EyeCanSee chiede a GitHub l'ultima versione pubblicata. Se è più nuova la scarica in background e la controlla; la installa solo quando fai clic su "Installa … e riavvia". Vale per le copie Windows (installer e zip) e per l'AppImage. La copia del Microsoft Store chiede invece allo Store, e il pulsante apre la sua pagina.
update-install = Installa la { $version } e riavvia
update-failed = Impossibile installare l'aggiornamento: { $detail }
update-close-others = Chiudi prima le altre finestre di EyeCanSee.
new-window-failed = Impossibile aprire una nuova finestra.
menu-check-updates = Controlla gli aggiornamenti
update-checking = Controllo degli aggiornamenti…
update-latest = EyeCanSee { $version } è l'ultima versione.
update-found = EyeCanSee { $version } è pronto: per installarlo fai clic sul pulsante rosso in alto a destra.
update-found-store = Nel Microsoft Store c'è un EyeCanSee più nuovo.
    Fai clic sul pulsante rosso in alto a destra per aprire la sua pagina e aggiornare.
update-in-store = Aggiorna nel Microsoft Store
update-flatpak = Questa copia è un Flatpak.
    Si aggiorna con flatpak update o con il centro software del sistema.
update-scoop = Questa copia è stata installata con Scoop.
    Si aggiorna con **scoop update eyecansee**, in PowerShell o nel Prompt dei comandi.
update-rpm = Questa copia è il pacchetto Fedora.
    Si aggiorna insieme al resto del sistema, con sudo dnf upgrade o con il centro software (GNOME Software, Discover).
update-rpm-ostree = Questa copia è il pacchetto Fedora, sovrapposto con rpm-ostree su Fedora Atomic (Silverblue, Kinoite).
    Si aggiorna insieme al sistema, con rpm-ostree upgrade e un riavvio, o con il centro software (GNOME Software, Discover).
update-unavailable = Questa copia non viene aggiornata da EyeCanSee.
    Le versioni di sviluppo e le copie compilate dai sorgenti non si aggiornano mai.
update-check-failed = Impossibile controllare gli aggiornamenti: { $detail }
# Dopo "Scaricamento non riuscito:" o "Impossibile controllare gli aggiornamenti:".
download-stalled = dal server non arriva più nulla da un minuto. Riprova più tardi.
download-no-data-folder = questo sistema non ha una cartella per i dati dei programmi
download-no-connection = controlla la connessione a internet.
download-no-answer = il server non risponde.
download-damaged = il file è arrivato rovinato.
download-try-later = riprova più tardi.
download-stopped = lo scaricamento si è fermato all'improvviso
update-no-file = la versione { $tag } non ha un file per questa copia
update-incomplete-file = un file della versione { $tag } è incompleto
update-no-sha = su GitHub manca il codice di controllo (SHA-256) di { $name }
update-no-signature = la versione { $tag } non ha la firma di questo file
update-bad-signature = la firma di { $name } non è valida
update-not-our-key = { $name } non è firmato con una chiave di EyeCanSee
update-signature-other = la firma di { $name } è di un altro file o di un'altra versione
update-no-folder = la cartella del programma non è stata trovata
update-store-own = il Microsoft Store installa da sé i suoi aggiornamenti
menu-redo-thumbs = Rifai le miniature
menu-redo-all-thumbs = Rifai tutte le miniature della cartella
key-shift-f5 = Maiusc + F5
convert-title = Salva come
convert-original = Originale
convert-result = Convertita
convert-working = Conversione in corso…
convert-no-preview = Per questo formato non c'è l'anteprima: il file si può salvare lo stesso.
convert-calculating = Calcolo della dimensione in corso…
convert-error = Impossibile convertire: { $detail }
convert-error-other = Impossibile convertire l'immagine in questo formato.
convert-actual-one = 100% (trascina l'immagine per spostarti)
convert-split = Linea di confronto: a sinistra l'originale, a destra l'immagine convertita. Trascinala, o usa i tasti freccia.
convert-pixels = { $w } × { $h } pixel
convert-frame-at = fotogramma a { $time }
save-frame-subtitles = Con i sottotitoli
convert-turned = { $turn ->
    [cw] ruotata di 90° in senso orario nel visore
    [half] ruotata di 180° nel visore
    [ccw] ruotata di 90° in senso antiorario nel visore
    [flip-h] riflessa orizzontalmente nel visore
    [flip-v] riflessa verticalmente nel visore
    [flip-h-cw] riflessa orizzontalmente e ruotata di 90° in senso orario nel visore
   *[flip-h-ccw] riflessa orizzontalmente e ruotata di 90° in senso antiorario nel visore
}
model-triangles = { $n } triangoli
model-node-again = Una parte del modello è mostrata una volta sola: il file la ripete in un modo che glTF non permette
model-node-again-saved = { $name }: una parte del modello era ripetuta in un modo che glTF non permette; il file nuovo la contiene una volta sola
model-parts-missing = Mancano alcuni pezzi dell'assieme: sono in altri file, che non si sono potuti aprire
model-parts-missing-saved = { $name }: alcuni pezzi dell'assieme sono in altri file, che non si sono potuti aprire; il file nuovo non li contiene
error-gltf-bin-missing = Manca il file con i dati del modello: **{ $detail }**
error-gltf-bin-outside = Il file con i dati del modello non viene letto: EyeCanSee non legge file fuori dalla cartella del modello né da internet.
    { "**" }{ $detail }**
# { $detail }: empty, or the model's name in brackets (Convert).
error-gltf-data-damaged = I dati del modello scritti dentro il file sono rovinati{ $detail }
error-glb-incomplete = Il file è incompleto: manca il blocco con i dati del modello{ $detail }
error-glb-cut = Il file è incompleto{ $detail }
# { $expected }, { $actual }: sizes ("12.4 MB"), the one the file's header gives and the file's.
error-glb-cut-sizes = Il file è incompleto{ $detail }: dovrebbe essere di { $expected } ma è di { $actual }.
    Forse lo scaricamento o la copia si è interrotta: prova a scaricarlo o copiarlo di nuovo.
# A 3D model with more triangles than EyeCanSee opens in its format: { $max } in millions (10, 20, 50), { $format } the kind of file.
# The formats read whole before the cap is met (OFF, Collada, VRML, X3D, FBX, IFC, a binary PLY left to the old parser, the CAD engine's) do not say why.
error-model-too-many-triangles = Il modello ha più di { $max } milioni di triangoli.
    EyeCanSee apre { $format ->
        [obj] i file OBJ
        [three-mf] i file 3MF
        [ply-text] i file PLY in testo
        [ply-binary] i file PLY binari
        [ply-binary-whole] i file PLY binari
        [stl] i file STL
        [stl-text] i file STL in testo
        [glb] i file GLB
        [gltf] i file glTF
        [three-ds] i file 3DS
        [off] i file OFF
        [collada] i file Collada
        [vrml] i file VRML
        [x3d] i file X3D
        [fbx] i file FBX
        [amf] i file AMF
        [ifc] i file IFC
       *[other] i modelli 3D
    } fino a { $max } milioni di triangoli{ $format ->
        [off] .
        [collada] .
        [vrml] .
        [x3d] .
        [fbx] .
        [ply-binary-whole] .
        [ifc] .
        [other] .
       *[read] , per non riempire la memoria del computer.
    }
# A point cloud (PLY) with more points than EyeCanSee opens: { $max } in millions (2.5, 12.5), { $format } the kind of file.
error-model-too-many-points = La nuvola di punti ha più di { $max } milioni di punti.
    EyeCanSee apre { $format ->
        [ply-binary] i file PLY binari
        [ply-binary-whole] i file PLY binari
       *[ply-text] i file PLY in testo
    } fino a { $max } milioni di punti{ $format ->
        [ply-binary-whole] .
       *[read] , per non riempire la memoria del computer.
    }
# The rarer refusals of a model or a drawing too large: { $max } in millions (1, 1.25, 200) where the sentence says "million", else as it is (1000 files, "2 GB" with its unit, 100 times).
error-model-too-many-offered = Il modello ha più di { $max } milioni di punti e triangoli, troppi per aprirlo.
error-model-too-many-lines = Il modello ha più di { $max } milioni di linee e punti, troppi per aprirlo.
error-model-too-many-placed = Il modello ripete le sue parti più di { $max } { $max ->
        [one] milione
       *[other] milioni
    } di volte, troppe per aprirlo.
error-model-too-many-inlined = Il modello include altri file più di { $max } volte, troppe per aprirlo.
error-model-unpacks-too-large = Decompresso, il file occuperebbe più di { $max }, troppo per aprirlo.
error-model-unpacks-too-many-times = Decompresso, il file sarebbe più di { $max } volte più grande, troppo per aprirlo.
error-drawing-too-many-points = Il disegno ha più di { $max } milioni di punti, troppi per aprirlo.
error-drawing-too-many-entities = Il disegno ha più di { $max } milioni di elementi, troppi per aprirlo.
error-drawing-too-many-placed = Il disegno ripete i suoi blocchi più di { $max } { $max ->
        [one] milione
       *[other] milioni
    } di volte, troppe per aprirlo.
# A model refused before the cap of its triangles, because reading it would take too much memory (the tree of a 3MF or an AMF, the rows of a PLY in text, the data a glTF makes from nothing): no number.
error-model-needs-too-much-memory = Per aprire il file servirebbe troppa memoria.
# A model that places the same parts so many times that reading them again would take too long: no number.
error-model-takes-too-long = Il modello ripete le sue parti così tante volte che aprirlo richiederebbe troppo tempo.
# A model not exported as GLB: the file cannot be larger than 4 GB.
error-model-glb-too-large = Il nuovo GLB sarebbe troppo grande: al massimo 4 GB.
# Un modello STEP, IGES o BREP su cui il motore CAD, un programma a parte, ha lavorato più del suo tempo: è stato fermato (#175). $seconds: 120 nel visore, 15 per una miniatura.
error-model-timeout = Il motore CAD ci ha messo troppo con questo modello ed è stato fermato (dopo { $seconds } secondi).
# Un modello STEP, IGES o BREP che chiedeva più memoria di quella che il motore CAD può prendere (4 GB): è stato fermato (#175).
error-model-memory = Il modello richiede più memoria di quella che il motore CAD può usare.
# Un modello 3D, di qualunque formato, con sole linee e punti, o vuoto.
error-model-no-surfaces = Il modello non ha superfici da mostrare.
# Un modello BREP con uno spigolo o una superficie senza fine, o un modello di qualunque formato coi punti troppo lontani per essere disegnati.
error-model-endless = Il modello ha parti che vanno all'infinito: EyeCanSee non può mostrarlo.
# Un modello 3D o un disegno DWG in una versione del formato che non viene letta (glTF 1.0, VRML 1.0, OFF a quattro dimensioni o binari, DWG prima di R13).
error-model-version = Il file è in una versione del formato che EyeCanSee non sa leggere.
# Un disegno DXF, DWG o HP-GL con niente nello spazio modello, o solo con cose che non si disegnano.
error-drawing-empty = Nel disegno non c'è niente che EyeCanSee possa mostrare.
# Un disegno DWG che chiede una password per aprirsi.
error-drawing-protected = Il disegno è protetto da una password: EyeCanSee non può aprirlo.
# A few words after a file's name in the list of a message ("a.gltf: manca il file a.bin"): no capital, no full stop.
error-gltf-bin-missing-brief = manca il file { $detail }
error-gltf-bin-outside-brief = i dati sono fuori dalla cartella del modello ({ $detail })
error-gltf-data-damaged-brief = i dati scritti dentro il file sono rovinati
error-glb-incomplete-brief = manca il blocco con i dati
error-glb-cut-brief = il file è incompleto
error-glb-cut-sizes-brief = il file è incompleto
error-model-too-many-triangles-brief = più di { $max } milioni di triangoli
error-model-too-many-points-brief = più di { $max } milioni di punti
error-model-too-many-offered-brief = più di { $max } milioni di punti e triangoli
error-model-too-many-lines-brief = più di { $max } milioni di linee e punti
error-model-too-many-placed-brief = parti ripetute più di { $max } { $max ->
        [one] milione
       *[other] milioni
    } di volte
error-model-too-many-inlined-brief = altri file inclusi più di { $max } volte
error-model-unpacks-too-large-brief = decompresso, più di { $max }
error-model-unpacks-too-many-times-brief = decompresso, più di { $max } volte più grande
error-drawing-too-many-points-brief = più di { $max } milioni di punti
error-drawing-too-many-entities-brief = più di { $max } milioni di elementi
error-drawing-too-many-placed-brief = blocchi ripetuti più di { $max } { $max ->
        [one] milione
       *[other] milioni
    } di volte
error-model-needs-too-much-memory-brief = troppa memoria per aprirlo
error-model-takes-too-long-brief = parti ripetute troppe volte
error-model-glb-too-large-brief = il nuovo GLB sarebbe troppo grande: al massimo 4 GB
error-model-timeout-brief = lettura troppo lunga
error-model-memory-brief = richiede troppa memoria
error-model-no-surfaces-brief = nessuna superficie da mostrare
error-model-endless-brief = parti che vanno all'infinito
error-model-version-brief = versione del formato non leggibile
error-drawing-empty-brief = niente da mostrare
error-drawing-protected-brief = protetto da una password
# The keys of the viewer, under the status bar: a list for each group, with its title (`keys_list::group_title`); a `-print` list is the one before with Ctrl + P (#385).
hint-image-files = →, Spazio, Pag↓: successiva | ←, Backspace, Pag↑: precedente | Inizio, Fine: prima, ultima | Pag↓, Pag↑ su un TIFF con più pagine: pagina successiva, precedente
hint-image-zoom = Rotellina, + e −: zoom (Ctrl + rotellina se la rotellina cambia immagine) | Trascinare: spostare un'immagine ingrandita | 0: adatta alla finestra | 1: 100%
hint-image-edit = Ctrl + R, Ctrl + Maiusc + R: ruota a destra, a sinistra | Ctrl + Z: annulla una rotazione non salvata | Ctrl + Y, Ctrl + Maiusc + Z: ripete la rotazione | Ctrl + E: modifica immagine | Ctrl + S, Ctrl + Maiusc + S: salva, salva come | Ctrl + C: copia l'immagine, per incollarla in un altro programma
hint-image-view = Spazio su un'animazione: mette in pausa e riprende | Spazio su una foto in movimento: riproduce il video | P su un panorama a 360°: vista a 360° | F11: schermo intero | F1: guida | Doppio clic: { $double } | Invio: torna alla griglia | Esc: indietro, o chiude EyeCanSee come la ✕ della finestra
hint-image-edit-print = Ctrl + R, Ctrl + Maiusc + R: ruota a destra, a sinistra | Ctrl + Z: annulla una rotazione non salvata | Ctrl + Y, Ctrl + Maiusc + Z: ripete la rotazione | Ctrl + E: modifica immagine | Ctrl + S, Ctrl + Maiusc + S: salva, salva come | Ctrl + P: stampa | Ctrl + C: copia l'immagine, per incollarla in un altro programma
hint-pano-files = →, Spazio, Pag↓: successiva | ←, Backspace, Pag↑: precedente | Inizio, Fine: prima, ultima
hint-pano-zoom = Trascinare: guardarsi intorno | Rotellina, + e −: zoom (Ctrl + rotellina se la rotellina cambia immagine) | 0: vista di partenza | 1: 100% al centro
hint-pano-edit = Ctrl + R, Ctrl + Maiusc + R: ruota a destra, a sinistra (si vede piatta) | Ctrl + E: modifica immagine | Ctrl + S, Ctrl + Maiusc + S: salva, salva come | Ctrl + C: copia l'immagine, per incollarla in un altro programma
hint-pano-view = P: foto piatta | F11: schermo intero | F1: guida | Doppio clic: { $double } | Invio: torna alla griglia | Esc: indietro, o chiude EyeCanSee come la ✕ della finestra
hint-pano-edit-print = Ctrl + R, Ctrl + Maiusc + R: ruota a destra, a sinistra (si vede piatta) | Ctrl + E: modifica immagine | Ctrl + S, Ctrl + Maiusc + S: salva, salva come | Ctrl + P: stampa | Ctrl + C: copia l'immagine, per incollarla in un altro programma
hint-video-play = Spazio, clic: mette in pausa e riprende | Ctrl + ← →: 5 secondi indietro, avanti | J, L: 10 secondi indietro, 30 avanti | Ctrl + Pag↑, Pag↓: capitolo precedente, successivo (file, se il video non ne ha) | Punto, virgola: un fotogramma avanti, indietro | Maiusc + virgola, punto: più lento, più veloce | T: tempo che manca o durata
hint-video-volume = ↑ ↓, rotellina: volume | M: toglie e rimette l'audio | V: mostra e nasconde i sottotitoli
hint-video-turn = Ctrl + R, Ctrl + Maiusc + R: ruota a destra, a sinistra | Ctrl + Z: annulla una rotazione non salvata | Ctrl + Y, Ctrl + Maiusc + Z: ripete la rotazione | Ctrl + S: salva la rotazione | Ctrl + Maiusc + S: salva il fotogramma come immagine | Ctrl + C: copia il fotogramma, per incollarlo in un altro programma
hint-media-files = →, Pag↓: successivo | ←, Backspace, Pag↑: precedente | Inizio, Fine: primo, ultimo
hint-viewer-leave = F11: schermo intero | F1: guida | Doppio clic: { $double } | Invio: torna alla griglia | Esc: indietro, o chiude EyeCanSee come la ✕ della finestra
hint-audio-play = Spazio, clic: mette in pausa e riprende | Ctrl + ← →: 5 secondi indietro, avanti | J, L: 10 secondi indietro, 30 avanti | Ctrl + Pag↑, Pag↓: capitolo precedente, successivo (file, se non ne ha) | Maiusc + virgola, punto: più lento, più veloce | T: tempo che manca o durata
hint-audio-volume = ↑ ↓, rotellina: volume | M: toglie e rimette l'audio
hint-pdf-pages = Rotellina, due dita sul touchpad: scorrere | ↓, ↑: scorrere di poco | Pag↓, Pag↑: pagina successiva, precedente | Inizio, Fine: prima, ultima pagina
hint-pdf-pages-print = Rotellina, due dita sul touchpad: scorrere | ↓, ↑: scorrere di poco | Pag↓, Pag↑: pagina successiva, precedente | Inizio, Fine: prima, ultima pagina | Ctrl + P: stampa
hint-pdf-zoom = Ctrl + rotellina, + e −: zoom | Trascinare fuori dal testo: spostare | 0: pagina intera | 1: 100%
hint-pdf-text = Trascinare sul testo: selezionare | Doppio clic su una parola: selezionarla | Ctrl + A: tutto il testo | Ctrl + C: copia il testo selezionato | Ctrl + F: cerca
hint-pdf-view = F9: mostra o nasconde le miniature delle pagine | Ctrl + L: livelli | F11: schermo intero | F1: guida | Doppio clic fuori dal testo: { $double } | Invio: torna alla griglia | Esc: indietro, o chiude EyeCanSee come la ✕ della finestra
hint-pdf-files = →, Spazio: file successivo | ←, Backspace: file precedente | Ctrl + Inizio, Ctrl + Fine: primo, ultimo file
hint-model-turn = Frecce o trascinare: ruotare | Maiusc + trascinare, trascinare col tasto centrale: spostare | Rotellina, + e −: zoom | 0: vista di partenza
hint-model-section = S: mette e toglie la sezione | X, Y, Z: asse della sezione | Punto, virgola o Alt + rotellina: sposta la sezione | F: l'altro lato della sezione
hint-viewer-measure = M: misura | Ctrl + Maiusc + S: salva come immagine | Ctrl + C: copia l'immagine, per incollarla in un altro programma
hint-model-files = Spazio, Pag↓: successivo | Backspace, Pag↑: precedente | Inizio, Fine: primo, ultimo
hint-cad-zoom = Rotellina, + e −: zoom (Ctrl + rotellina se la rotellina cambia file) | Trascinare: spostare | 0: tutto il disegno | 1: 100%
hint-cad-layers = Ctrl + L: livelli | N, Maiusc + N: differenza successiva, precedente di un confronto
hint-cad-files = →, Spazio, Pag↓: successivo | ←, Backspace, Pag↑: precedente | Inizio, Fine: primo, ultimo
hint-cad-layouts-layers = L, Maiusc + L: layout successivo, precedente | Ctrl + L: livelli | N, Maiusc + N: differenza successiva, precedente di un confronto
hint-cad-layouts-files = →, Spazio, Pag↓: file successivo | ←, Backspace, Pag↑: file precedente | Inizio, Fine: primo, ultimo file
hint-measure-cad-points = Clic: un punto, agganciato a estremi, punti medi, centri e incroci | D: distanza | A: area | G: angolo | Invio, doppio clic: chiude un'area | Backspace: toglie l'ultimo punto | Ctrl + C: copia i risultati | Esc: cancella i punti, poi chiude la misura | M: chiude la misura
hint-measure-cad-files = →, ←, Spazio, Pag↓, Pag↑, Inizio, Fine: altri file
hint-measure-cad-view = Ctrl + L, N, Maiusc + N, Ctrl + Maiusc + S, F11, F1: come sempre
hint-measure-cad-layouts = L, Maiusc + L: layout successivo, precedente
hint-measure-3d-points = Clic su due punti: la loro distanza | Backspace: toglie l'ultimo punto | Ctrl + C: copia i risultati | Esc: cancella i punti, poi chiude la misura | M: chiude la misura
hint-measure-3d-section = S, X, Y, Z, F, punto, virgola e Alt + rotellina: la sezione, come sempre
hint-measure-3d-files = Spazio, Pag↓, Pag↑, Inizio, Fine: altri file
hint-measure-3d-view = Ctrl + Maiusc + S, F11, F1: come sempre | Invio: torna alla griglia
menu-layers = Livelli del disegno
menu-layers-pdf = Livelli del documento
key-layers = Ctrl + L
cad-layers-title = Livelli
cad-layers-close = Chiudi il riquadro dei livelli (Ctrl + L)
cad-layers-off = Solo per un disegno DWG o DXF aperto nel visore, con qualcosa disegnato sui suoi livelli
cad-layers-count = { $shown } di { $total } visibili
cad-layers-search = Cerca
cad-layers-all-on = Tutti accesi
cad-layers-all-off = Tutti spenti
cad-layers-all-hint = Vale per i livelli dell'elenco: tutti, o solo quelli trovati dalla ricerca
cad-layers-none = Nessun livello con questo nome
menu-measure = Misura
menu-compare = Confronta disegni
compare-off = Scegli due disegni CAD nella griglia per confrontarli
compare-reading = Confronto dei disegni in corso…
compare-failed =
    Non è stato possibile confrontare i disegni
    { $error }
compare-both = In tutti e due
compare-only = Solo in { $name }
compare-status = Confrontato con { $name }: { $n ->
    [one] 1 differenza
   *[other] { $n } differenze
} (N: la successiva)
compare-units = ⚠ Unità diverse: { $first } in { $a }, { $second } in { $b }. Confrontati così come sono, senza conversione.
compare-no-unit = nessuna unità
model-not-drawn = **Non è stato possibile disegnare il modello.** Gira o ingrandisci la vista per riprovare.
measure-off = Solo per un disegno CAD o un modello 3D nel visore
measure-title = Misura
measure-distance = Distanza
measure-area = Area
measure-angle = Angolo
measure-perimeter = Perimetro
measure-hint-distance = fai clic su due punti; si agganciano a estremi, punti medi, centri e incroci
measure-hint-area = fai clic sugli angoli; Invio o un doppio clic chiudono la forma
measure-hint-angle = fai clic su un punto, sul vertice, poi su un punto dell'altro lato
measure-hint-3d = fai clic su due punti del modello per misurarne la distanza
measure-measuring = Misura del modello in corso…
measure-size = Ingombro (X × Y × Z)
measure-surface = Superficie
measure-volume = Volume
measure-open = non calcolabile: il modello non è chiuso ({ $n } spigoli aperti)
measure-flipped = non calcolabile: alcune facce sono girate al contrario ({ $n } spigoli)
measure-no-unit = il file non dice l'unità di misura
measure-copy = Copia
section-title = Sezione
section-flip = Altro lato
section-keys = Alt + rotellina, virgola, punto: sposta · X, Y, Z: asse · F: altro lato · S: togli
section-open = non riempita: il modello non è chiuso
cad-model = Modello
cad-units = unità
cad-pictures-left-out = Alcune immagini del disegno non sono mostrate: troppe da disegnare
keys-button = Tasti
keys-group-now = Adesso
keys-group-move = Spostarsi
keys-group-select = Selezionare e cercare
keys-group-files = File
keys-group-images = Immagini
keys-group-other = Altro
keys-group-other-images = Altre immagini
keys-group-zoom-move = Zoom e spostare
keys-group-edit = Ruotare, modificare e salvare
keys-group-leave = Vista e uscire
keys-group-pages = Pagine
keys-group-text = Testo
keys-group-other-files = Altri file
keys-group-playback = Riproduzione
keys-group-volume = Volume e sottotitoli
keys-group-turn-save = Ruotare e salvare
keys-group-turn-zoom = Ruotare e zoom
keys-group-section = Sezione
keys-group-measure-save = Misura e salvare
keys-group-layers = Livelli, layout e confronto
keys-group-tools = Strumenti
keys-group-view = Vista
keys-group-changes = Modifiche
keys-group-file = File
keys-group-frame = Fotogramma
keys-group-copies = Copie
menu-export-3d = Esporta come modello 3D…
status-exported = Salvato come { $name }
model-export-title = Esporta come modello 3D
model-export-count = { $n ->
    [one] 1 modello 3D scelto.
   *[other] { $n } modelli 3D scelti.
}
model-export-format = Formato:
model-export-where = Ogni copia va accanto al suo modello, con lo stesso nome; un nome già presente prende " (2)".
model-export-ok = Esporta
model-export-done-title = Esportazione finita
model-export-partly-title = Esportato in parte
model-export-none-title = Nessun modello esportato
model-export-cancelled = Esportazione annullata
# Anche di un disegno. Fermata perché il telefono è stato scollegato o non risponde, come transfer-copy-stopped.
model-export-stopped = Esportazione interrotta
# A STEP assembly: some of its parts are in files of their own, missing or on a phone or a server.
model-export-parts-heading = { $n ->
    [one] 1 modello esportato senza alcuni dei suoi pezzi
   *[other] { $n } modelli esportati senza alcuni dei loro pezzi
}
model-export-parts-why = Sono in altri file, che non si sono potuti aprire.
model-export-pictures-heading = { $n ->
    [one] 1 modello esportato senza le sue immagini
   *[other] { $n } modelli esportati senza le loro immagini
}
model-export-pictures-why = { $n ->
    [one] Il suo nuovo formato non sa contenere immagini: i loro colori sono stati messi sul modello. glTF (GLB) e OBJ le tengono.
   *[other] Il loro nuovo formato non sa contenere immagini: i loro colori sono stati messi sui modelli. glTF (GLB) e OBJ le tengono.
}
model-export-surfaces-heading = { $n ->
    [one] 1 modello esportato senza tutti i suoi materiali
   *[other] { $n } modelli esportati senza tutti i loro materiali
}
model-export-surfaces-why = { $n ->
    [one] Il suo nuovo formato non sa contenere tutti i dettagli dei suoi materiali (quanto sono lisci o metallici, il rilievo, le ombre nelle pieghe, la luce propria). glTF (GLB) tiene tutto.
   *[other] Il loro nuovo formato non sa contenere tutti i dettagli dei loro materiali (quanto sono lisci o metallici, il rilievo, le ombre nelle pieghe, la luce propria). glTF (GLB) tiene tutto.
}
model-export-smaller-heading = { $n ->
    [one] 1 modello esportato con immagini più piccole
   *[other] { $n } modelli esportati con immagini più piccole
}
model-export-smaller-why = { $n ->
    [one] EyeCanSee riduce a 2048 pixel le immagini più grandi e le salva così.
   *[other] EyeCanSee riduce a 2048 pixel le immagini più grandi e le salva così.
}
model-export-left-out-heading = { $n ->
    [one] 1 modello esportato senza alcune delle sue immagini
   *[other] { $n } modelli esportati senza alcune delle loro immagini
}
model-export-left-out-why = { $n ->
    [one] Ha più di 64 immagini: EyeCanSee legge le prime 64 e salva quelle.
   *[other] Hanno più di 64 immagini: EyeCanSee legge le prime 64 e salva quelle.
}
model-export-solids-heading = { $n ->
    [one] 1 modello esportato con punti e linee trasformati in triangoli
   *[other] { $n } modelli esportati con punti e linee trasformati in triangoli
}
model-export-solids-why = { $n ->
    [one] Nel file nuovo, al posto di ogni punto e di ogni linea c'è una piccola forma fatta di triangoli.
        Si vede come prima, ma un programma per le nuvole di punti non lo apre più come una nuvola.
   *[other] Nei file nuovi, al posto di ogni punto e di ogni linea c'è una piccola forma fatta di triangoli.
        Si vedono come prima, ma un programma per le nuvole di punti non li apre più come nuvole.
}
model-export-running = Esportazione dei modelli 3D
model-export-counts = Modello { $n } di { $total }
model-export-files = { $n ->
    [one] 1 modello esportato.
   *[other] { $n } modelli esportati.
}
model-export-before-cancel = { $n ->
    [one] 1 modello su { $total } esportato prima dell'annullamento.
   *[other] { $n } modelli su { $total } esportati prima dell'annullamento.
}
model-export-failed-heading = { $n ->
    [one] 1 modello non esportato
   *[other] { $n } modelli non esportati
}
model-export-again-heading = { $n ->
    [one] 1 modello esportato con una modifica
   *[other] { $n } modelli esportati con una modifica
}
model-export-again-why = { $n ->
    [one] Ripeteva una sua parte in un modo che glTF non permette: nel file nuovo c'è una volta sola.
   *[other] Ripetevano una loro parte in un modo che glTF non permette: nei file nuovi c'è una volta sola.
}
# The window of Export, when models already read have more triangles than EyeCanSee opens in the format chosen: { $n } of them, { $all } yes when they are all the models chosen, { $max } the cap in millions, { $format } the format ("OBJ").
model-export-beyond = { $n ->
    [one] { $all ->
        [yes] Il modello ha
       *[no] Uno dei modelli ha
    }
   *[other] { $n } dei modelli hanno
} più di { $max } milioni di triangoli: EyeCanSee non potrà aprire { $n ->
    [one] il nuovo file { $format }. Puoi esportarlo lo stesso.
   *[other] i nuovi file { $format }. Puoi esportarli lo stesso.
}
model-export-beyond-heading = { $n ->
    [one] 1 modello esportato in un file che EyeCanSee non potrà aprire
   *[other] { $n } modelli esportati in file che EyeCanSee non potrà aprire
}
model-export-beyond-why = { $n ->
    [one] Ha più triangoli di quanti EyeCanSee ne possa aprire in quel formato.
   *[other] Hanno più triangoli di quanti EyeCanSee ne possa aprire in quel formato.
}
hint-edit-select = Clic: seleziona un oggetto | Trascinare: lo sposta | Trascinare un angolo o un capo: ridimensiona (Maiusc mantiene le proporzioni di un riquadro; un pezzo incollato le mantiene da solo, e Maiusc le libera) | Trascinare la maniglia tonda sopra l'oggetto: lo ruota (Maiusc: a scatti di 15°) | Doppio clic su un testo o un fumetto: cambia il testo | I, Maiusc + I: contagocce, su un oggetto con un colore | Canc: elimina | Esc: toglie la selezione dell'oggetto, poi chiude l'editor
hint-edit-marquee = Trascinare: sceglie una zona | Maiusc + trascinare: un quadrato | Ctrl + C: copia la zona | Ctrl + X: la taglia | Ctrl + V: incolla come oggetto | Clic o Esc: toglie la selezione della zona (Esc di nuovo: chiude l'editor)
hint-edit-arrow = Trascinare: disegna | Trascinare il punto di mezzo: curva | Trascinare un capo: lo sposta | Trascinare la maniglia tonda: ruota (Maiusc: a scatti di 15°) | I, Maiusc + I: contagocce sull'immagine, sullo schermo | Alt + clic: prende un colore, lo strumento resta | Canc: elimina | Esc: toglie la selezione, poi chiude l'editor
hint-edit-line = Trascinare: disegna | Trascinare il punto di mezzo: curva | Trascinare un capo: lo sposta | Trascinare la maniglia tonda: ruota (Maiusc: a scatti di 15°) | I, Maiusc + I: contagocce sull'immagine, sullo schermo | Alt + clic: prende un colore, lo strumento resta | Canc: elimina | Esc: toglie la selezione, poi chiude l'editor
hint-edit-pen = Trascinare: disegna | Trascinare un angolo: allarga | Trascinare la maniglia tonda: ruota (Maiusc: a scatti di 15° da dove era) | I, Maiusc + I: contagocce sull'immagine, sullo schermo | Alt + clic: prende un colore, lo strumento resta | Canc: elimina | Esc: toglie la selezione, poi chiude l'editor
hint-edit-rect = Trascinare: disegna | Maiusc + trascinare: un quadrato | Trascinare un angolo: ridimensiona (Maiusc: stesse proporzioni) | Trascinare la maniglia tonda: ruota (Maiusc: a scatti di 15°) | I, Maiusc + I: contagocce sull'immagine, sullo schermo | Alt + clic: prende un colore, lo strumento resta | Canc: elimina | Esc: toglie la selezione, poi chiude l'editor
hint-edit-ellipse = Trascinare: disegna | Maiusc + trascinare: un cerchio | Trascinare un angolo: ridimensiona (Maiusc: stesse proporzioni) | Trascinare la maniglia tonda: ruota (Maiusc: a scatti di 15°) | I, Maiusc + I: contagocce sull'immagine, sullo schermo | Alt + clic: prende un colore, lo strumento resta | Canc: elimina | Esc: toglie la selezione, poi chiude l'editor
hint-edit-highlight = Trascinare: evidenzia | Maiusc + trascinare: un quadrato | Trascinare un angolo: ridimensiona (Maiusc: stesse proporzioni) | Trascinare la maniglia tonda: ruota (Maiusc: a scatti di 15°) | I, Maiusc + I: contagocce sull'immagine, sullo schermo | Alt + clic: prende un colore, lo strumento resta | Canc: elimina | Esc: toglie la selezione, poi chiude l'editor
hint-edit-spotlight = Trascinare: illumina una zona | Maiusc + trascinare: un quadrato o un cerchio | Trascinare un angolo: ridimensiona (Maiusc: stesse proporzioni) | Trascinare la maniglia tonda: ruota (Maiusc: a scatti di 15°) | Canc: elimina | Esc: toglie la selezione, poi chiude l'editor
hint-edit-text = Clic: mette un testo da scrivere | Invio: a capo | Doppio clic su un testo: lo cambia | Trascinare la maniglia tonda: ruota (Maiusc: a scatti di 15°) | I, Maiusc + I: contagocce sull'immagine, sullo schermo | Alt + clic: prende un colore, lo strumento resta | Canc: elimina il testo (quando non lo stai scrivendo) | Esc: finisce il testo, poi chiude l'editor
hint-edit-bubble = Trascinare: disegna un fumetto, poi scrivi il testo | Invio: a capo | Trascinare la punta della coda: la orienta | Trascinare un angolo: ridimensiona (Maiusc: stesse proporzioni) | Trascinare la maniglia tonda: ruota (Maiusc: a scatti di 15°) | Doppio clic: cambia il testo | I, Maiusc + I: contagocce sull'immagine, sullo schermo | Alt + clic: prende un colore, lo strumento resta | Canc: elimina | Esc: finisce il testo, poi chiude l'editor
hint-edit-step = Clic: numero seguente | Trascinare un angolo: ridimensiona (Maiusc: stesse proporzioni) | Trascinare la maniglia tonda: ruota (Maiusc: a scatti di 15°) | I, Maiusc + I: contagocce sull'immagine, sullo schermo | Alt + clic: prende un colore, lo strumento resta | Canc: elimina | Esc: toglie la selezione, poi chiude l'editor
hint-edit-stamp = Clic: mette il timbro | Trascinare un angolo: ridimensiona | Trascinare la maniglia tonda: ruota (Maiusc: a scatti di 15°) | I, Maiusc + I: contagocce sull'immagine, sullo schermo | Alt + clic: prende un colore, lo strumento resta | Canc: elimina | Esc: toglie la selezione, poi chiude l'editor
hint-edit-lens = Trascinare: disegna una lente | Maiusc + trascinare: un quadrato o un cerchio | Trascinare un angolo: ridimensiona (Maiusc: stesse proporzioni) | Trascinare la maniglia tonda: ruota (Maiusc: a scatti di 15°) | I, Maiusc + I: contagocce sull'immagine, sullo schermo | Alt + clic: prende un colore, lo strumento resta | Canc: elimina | Esc: toglie la selezione, poi chiude l'editor
hint-edit-cover = Trascinare: copre | Maiusc + trascinare: un quadrato | Trascinare un angolo: ridimensiona (Maiusc: stesse proporzioni) | Trascinare la maniglia tonda: ruota (Maiusc: a scatti di 15°) | I, Maiusc + I: contagocce sull'immagine, sullo schermo | Alt + clic: prende un colore, lo strumento resta | Canc: elimina | Esc: toglie la selezione, poi chiude l'editor
hint-edit-crop = Trascinare un lato o un angolo: ritaglia | Trascinare la maniglia tonda sopra il ritaglio, o appena fuori da un angolo: ruota l'immagine (Maiusc: a scatti di 15°) | Trascinare dentro: sposta il ritaglio | Trascinare più lontano: sposta la vista | Maiusc + rotellina: ruota di 0,1° | Doppio clic: tutta l'immagine in vista | Invio: applica | Esc: chiude l'editor
hint-edit-tools = V, M, A, L, P, R, E, H, S, T, U, N, K, Z, B, C: gli strumenti | Tab, Maiusc + Tab: i pulsanti della barra e degli strumenti
hint-edit-view = Rotellina, + e −: zoom | 0: tutta l'immagine | Trascinare col tasto destro o centrale: sposta la vista (con Ritaglia: qualunque tasto, fuori dal ritaglio)
hint-edit-changes = Ctrl + Z: annulla | Ctrl + Y, Ctrl + Maiusc + Z: ripeti | Ctrl + R, Ctrl + Maiusc + R: ruota a destra, a sinistra | Ctrl + Alt + I: ridimensiona | Ctrl + C, Ctrl + V: copia l'oggetto selezionato o il risultato, incolla l'oggetto o un'immagine (con Zona: vedi Adesso) | Ctrl + D: duplica l'oggetto selezionato
hint-edit-file = Ctrl + S, Ctrl + Maiusc + S: salva, salva come | F1: guida
hint-grid-move = Frecce: sposta | Inizio, Fine: primo, ultimo | Invio: apre | Backspace: cartella superiore
hint-grid-tab = Tab, Maiusc + Tab: elemento successivo, precedente, poi i segnalibri, i dispositivi, le cartelle di rete e le cartelle a sinistra
hint-grid-select = Maiusc + frecce, Maiusc + Inizio, Maiusc + Fine: allarga la selezione | Ctrl + A: seleziona tutto | Lettere: va al nome che comincia così (* per lettere qualsiasi) | Ctrl + I: filtro, solo i nomi che corrispondono | Esc: chiude la casella "Vai a", poi il filtro, poi non copia più niente
hint-grid-letters = ↓ ↑ con la casella "Vai a" aperta: nome successivo, precedente che corrisponde | Backspace con la casella aperta: toglie una lettera
hint-grid-files = Ctrl + C, Ctrl + X, Ctrl + V: copia, taglia, incolla | Ctrl + Maiusc + C: non copia più i selezionati | Ctrl + Z: annulla l'ultimo spostamento o copia di file, o l'ultimo Salva delle pagine di un PDF | F2: rinomina | Ctrl + Maiusc + N: nuova cartella | Canc: elimina | Maiusc + Canc: elimina definitivamente
hint-grid-images = Ctrl + R, Ctrl + Maiusc + R: ruota a destra, a sinistra | Ctrl + E: modifica immagine | Ctrl + Maiusc + S: salva come | Ctrl + B: converti | Ctrl + D: trova duplicati | Ctrl + N: nuova immagine
# With printing built in (#385, feature `print`): the lists above with Ctrl + P.
hint-grid-images-print = Ctrl + R, Ctrl + Maiusc + R: ruota a destra, a sinistra | Ctrl + E: modifica immagine | Ctrl + Maiusc + S: salva come | Ctrl + B: converti | Ctrl + P: stampa | Ctrl + D: trova duplicati | Ctrl + N: nuova immagine
hint-grid-other = Ctrl + Maiusc + D: segnalibri | Ctrl + 1, Ctrl + 2: griglia, dettagli | F5: rilegge la cartella | Maiusc + F5: rifà le miniature | F11: schermo intero | F1: guida
# With the keyboard in the panel on the left, only the keys that work there (#384): the block's own, then those of the grid.
hint-grid-tree = ↓ ↑ → ← nelle cartelle a sinistra: successiva, precedente, apre, chiude | Backspace: cartella superiore
hint-grid-bookmarks = ↓ ↑: segnalibro successivo, precedente | Invio: apre
hint-grid-devices = ↓ ↑: dispositivo successivo, precedente | → ←: mostra, nasconde le sue cartelle | Invio: apre
hint-grid-network = ↓ ↑: cartella di rete successiva, precedente | Invio: apre
hint-grid-panel-find = Ctrl + I: filtro, solo i nomi che corrispondono | Esc: chiude il filtro, poi non copia più niente
hint-grid-panel-files = Ctrl + V: incolla | Ctrl + Z: annulla l'ultimo spostamento o copia di file, o l'ultimo Salva delle pagine di un PDF | Ctrl + Maiusc + N: nuova cartella
hint-grid-panel-images = Ctrl + D: trova duplicati | Ctrl + N: nuova immagine
hint-dup-copies = ↑ ↓: passa da una copia all'altra | Spazio: spunta o toglie la spunta | Clic su un'immagine: la apre nel visore (Esc torna qui, con le spunte)
hint-dup-other = Tab, Maiusc + Tab: i pulsanti della pagina | F1: guida | Esc: chiude (Invio non elimina)
hint-jobs = F6, poi Invio: annulla un lavoro (F6 di nuovo: il successivo)
hint-phone-left = F6, poi Invio: chiude il riquadro della copia annullata sul telefono
hint-help-open = F1: chiude la guida | Esc due volte di seguito: la chiude, se il puntatore o la tastiera sono nella guida, o se la guida è sopra una finestra
hint-options-open = Esc: chiude le Opzioni
hint-asking = Invio: risponde alla finestra aperta | Esc: la chiude
hint-address = Invio: apre l'indirizzo | Tab: scrive la cartella proposta in grigio | Esc: toglie la proposta, poi esce dalla barra
hint-pdf-find = Invio, Maiusc + Invio: risultato successivo, precedente | Esc: chiude la ricerca
hint-pdf-selected = Esc: toglie la selezione del testo
hint-print-wait = Esc: annulla la stampa
keys-double-grid = torna alla griglia
keys-double-full = entra ed esce dallo schermo intero
cad-engine-title = Motore CAD
cad-engine-ask = Per aprire i modelli CAD (STEP, IGES, BREP) serve il motore CAD, da scaricare una volta sola: { $size }.
cad-engine-ask-update = Il motore CAD che hai è vecchio: aggiornalo per aprire i modelli STEP, IGES e BREP ({ $size }).
cad-engine-button = Scarica il motore CAD ({ $size })
cad-engine-update-button = Aggiorna il motore CAD ({ $size })
cad-engine-missing = Manca il motore CAD.
cad-engine-missing-brief = manca il motore CAD
pdf-engine-missing = Manca il motore PDF.
magick-ask = Per aprire questo file servono i formati aggiuntivi, da scaricare una volta sola: { $size }.
magick-ask-update = I formati aggiuntivi che hai sono vecchi: aggiornali per aprire questo file ({ $size }).
magick-button = Scarica i formati aggiuntivi ({ $size })
magick-update-button = Aggiorna i formati aggiuntivi ({ $size })
magick-missing = Mancano i formati aggiuntivi.
magick-missing-brief = mancano i formati aggiuntivi
addon-video = Motore video
addon-video-about = Riproduce video e file audio.
addon-ffmpeg = FFmpeg
addon-ffmpeg-about = Converte i video, salva i video ruotati e le foto in HEIC.
addon-cad = Motore CAD
addon-cad-about = Apre i modelli 3D dei programmi CAD (STEP, IGES, BREP).
addon-magick = Formati aggiuntivi
addon-magick-about = Apre formati meno comuni, come PSB (Photoshop) e XCF (GIMP).
# PDF engine (#396, feature `pdf`).
addon-pdf = Motore PDF
addon-pdf-about = Mostra le pagine dei documenti PDF.
# OCR engine (#507).
addon-ocr = Motore OCR
addon-ocr-about = Legge il testo nelle immagini e nei PDF scansionati.
# In the viewer, on a PDF without the PDF engine (pdf_view.rs): its download.
pdf-engine-title = Motore PDF
pdf-engine-ask = Per vedere i documenti PDF serve il motore PDF, da scaricare una volta sola: { $size }.
pdf-engine-ask-update = Il motore PDF che hai è vecchio: aggiornalo per vedere i documenti PDF ({ $size }).
pdf-engine-button = Scarica il motore PDF ({ $size })
pdf-engine-update-button = Aggiorna il motore PDF ({ $size })
addon-download = Scarica
addon-update = Aggiorna
addon-downloaded = Scaricato.
addon-older = Hai una versione vecchia: finché non la aggiorni non viene usata.
addon-on-system = Già presente su questo computer: { $version }.
addon-system-only = Non si scarica: in Opzioni > Video hai scelto "Sempre di sistema".
first-start-welcome = Benvenuto in EyeCanSee
first-start-welcome-text = Scegli la lingua e i colori.
first-start-welcome-later = In Strumenti > Opzioni… puoi cambiarli quando vuoi.
first-start-addons = Componenti aggiuntivi
first-start-addons-text = Sono grandi e non servono a tutti.
    Spunta quelli che vuoi scaricare adesso.
first-start-addons-later = Gli altri ti vengono proposti quando servono.
    Li trovi tutti in Strumenti > Opzioni… > Componenti aggiuntivi.
first-start-addons-why = { $what ->
    [update] { $n ->
        [one] C'è una versione nuova di un componente che hai scaricato.
            Spuntalo se vuoi aggiornarlo adesso.
       *[other] Ci sono versioni nuove di { $n } componenti che hai scaricato.
            Spunta quelli che vuoi aggiornare adesso.
    }
    [both] Ci sono componenti nuovi e versioni nuove di quelli che hai scaricato.
        Spunta quelli che vuoi scaricare adesso.
   *[new] { $n ->
        [one] C'è un componente nuovo.
            Spuntalo se vuoi scaricarlo adesso.
       *[other] Ci sono { $n } componenti nuovi.
            Spunta quelli che vuoi scaricare adesso.
    }
}
first-start-addons-alone-later = Trovi tutti i componenti in Strumenti > Opzioni… > Componenti aggiuntivi.
first-start-count = { $n } di { $of }
first-start-back = Indietro
first-start-next = Avanti
first-start-skip = Salta
first-start-download = Scarica
first-start-done = Fine
first-start-leave = { $n ->
    [one] Hai scelto 1 componente ma non l'hai scaricato.
   *[other] Hai scelto { $n } componenti ma non li hai scaricati.
}
first-start-leave-download = Scarica e chiudi
first-start-leave-close = Chiudi senza scaricare
# In the bar: downloads that failed after the window was closed; $names, the add-ons.
first-start-failed = Scaricamento non riuscito: { $names }. Puoi riprovare da Strumenti > Opzioni… > Componenti aggiuntivi.

# The count of the copies in use (#443, copy_count.rs), only of who says yes: the last page of the
# first-start window, then the box in Options > General.
count-copy-title = Mi dici che lo usi?
count-copy-text =
    EyeCanSee è gratuito, senza pubblicità e senza account. In cambio ti chiedo una cosa sola: farmi sapere che lo usi.

    Se dici sì, conto una copia in più. Non so chi sei, e puoi smettere quando vuoi dalle Opzioni.
count-copy-yes = Sì, conta questa copia
count-copy-how = Come funziona: una volta al giorno il programma legge un piccolo file su GitHub, che vede il tuo indirizzo IP come per ogni download.
count-copy-privacy = Informativa sulla privacy (in inglese)
opt-count-copy = Conta questa copia tra quelle in uso
opt-count-copy-hint = Quando metti la spunta e poi all'avvio, al massimo una volta al giorno, EyeCanSee legge un piccolo file su GitHub (ce n'è uno per ogni versione e tipo di copia: Microsoft Store, AppImage, Flatpak…). Noi vediamo solo quante volte ogni file è stato letto in tutto; GitHub vede il tuo indirizzo IP, come per ogni download. Non cambia il controllo degli aggiornamenti.

# The desktop icon on Windows (#210): Tools menu, first-start window, messages.
menu-desktop-icon = Crea icona sul desktop
desktop-icon-title = Icona sul desktop
desktop-icon-question = Vuoi EyeCanSee sul desktop, per avviarlo con un doppio clic?
desktop-icon-yes = Sì
desktop-icon-no = No
desktop-icon-choose = Scegli Sì o No.
desktop-icon-done = L'icona è sul desktop.
desktop-icon-later = Con Strumenti > Crea icona sul desktop puoi crearla quando vuoi.
desktop-icon-failed = Non è stato possibile creare l'icona.
desktop-icon-not-removed = Non è stato possibile togliere l'icona.
desktop-icon-made = L'icona **{ $name }** è sul desktop.
desktop-icon-there = Sul desktop c'è già un'icona che avvia EyeCanSee.
# EyeCanSee come app predefinita su Windows (#325): Opzioni > Generale, finestra del primo avvio, messaggio.
default-app-title = App predefinita
default-app-text =
    Windows lascia solo a te la scelta dell'app che apre ogni tipo di file.
    Il pulsante apre la pagina di EyeCanSee nelle App predefinite di Windows: lì scegli i tipi di file che EyeCanSee deve aprire.
# …-w10: su Windows 10, dove il pulsante apre la pagina generale App predefinite.
default-app-text-w10 =
    Windows lascia solo a te la scelta dell'app che apre ogni tipo di file.
    Il pulsante apre le App predefinite di Windows. Lì scegli **Configura le impostazioni predefinite in base all'app**, poi **EyeCanSee**, poi **Gestisci**, e infine i tipi di file che deve aprire.
default-app-button = Rendi EyeCanSee predefinito…
default-app-hint = Apre la pagina di EyeCanSee nelle App predefinite di Windows, dove scegli i tipi di file che apre. Windows lascia fare questa scelta solo a te.
default-app-hint-w10 = Apre le App predefinite di Windows. Lì scegli **Configura le impostazioni predefinite in base all'app**, poi **EyeCanSee**, poi **Gestisci**. Windows lascia fare questa scelta solo a te.
default-app-later = Puoi farlo quando vuoi da Strumenti > Opzioni… > Generale.
default-app-opened = Le Impostazioni di Windows sono aperte su EyeCanSee: scegli lì i tipi, poi torna qui.
default-app-opened-w10 = Le Impostazioni di Windows sono aperte sulle App predefinite. Scegli **Configura le impostazioni predefinite in base all'app**, poi **EyeCanSee**, poi **Gestisci**, e infine i tipi. Alla fine torna qui.
default-app-failed = Non è stato possibile aprire le Impostazioni di Windows.
default-app-pdf = Apri i documenti PDF con EyeCanSee
default-app-pdf-text = Se vuoi, i PDF si aprono con EyeCanSee quando fai doppio clic.
default-app-pdf-later = Puoi cambiare quando vuoi da Strumenti > Opzioni… > PDF.
default-app-pdf-too = Per aprire con EyeCanSee anche i PDF, scegli lì anche .pdf.
default-app-pdf-failed = Non è stato possibile cambiare l'app che apre i documenti PDF.
default-app-bad-address = L'indirizzo non si può aprire: { $uri }
default-app-unknown-copy = Windows non conosce questa copia
default-app-explain =
    Questa copia di EyeCanSee **non è registrata in Windows**: la copia zip non scrive nulla nel sistema.
    Per aprire un tipo di file con EyeCanSee, fai clic destro su un file di quel tipo e scegli **Apri con > Scegli un'altra app**.
    Poi **Scegli un'app nel PC**, **eyecansee.exe** in **{ $folder }**, e **Sempre**.
    Altro nella guida (F1).
default-app-explain-gone =
    Questa copia di EyeCanSee **non è registrata in Windows**: la sua registrazione manca.
    Per rimetterla, installa di nuovo EyeCanSee.
    Per aprire un tipo di file con EyeCanSee, fai clic destro su un file di quel tipo e scegli **Apri con > Scegli un'altra app**.
    Poi **Scegli un'app nel PC**, **eyecansee.exe** in **{ $folder }**, e **Sempre**.
    Altro nella guida (F1).
convert-file-size = { $size } su disco
convert-ratio = { $percent }% dell'originale
convert-named = { $name }:
convert-format = Formato
convert-quality = Qualità
convert-speed = Velocità
convert-speed-hint = Una velocità più bassa dà un file più piccolo, con la stessa qualità.
convert-lossless = Senza perdita: gli stessi pixel dell'originale.
convert-gif = Al massimo 256 colori.
convert-keep-meta = Mantieni i metadati (EXIF, XMP, IPTC, profilo colore)
meta-keep = Metadati
meta-keep-hint = Quali metadati dell'originale restano nel file nuovo. "Tutti tranne il luogo" toglie la posizione GPS e città, regione e paese, per una foto da condividere; "Nessuno" tiene solo il profilo colore, che serve all'immagine per avere i colori giusti.
meta-keep-all = Tutti (EXIF, XMP, IPTC, profilo colore)
meta-keep-no-place = Tutti tranne il luogo (senza posizione GPS)
meta-keep-nothing = Nessuno (solo il profilo colore)
# The image has a cover box and the photo records where it was taken (#359).
edit-place-kept =
    Questa foto contiene il luogo dello scatto.
    Scegli "Tutti tranne il luogo" per toglierlo.
convert-keep-density = Mantieni i metadati (solo la risoluzione)
convert-ultra-hdr-lost = Questa foto è Ultra HDR: resta HDR solo se la salvi in JPEG e mantieni i metadati.
convert-over-white = Ciò che nell'originale è **più luminoso del bianco** viene reso meno luminoso.
convert-first-only = Questa immagine è animata: viene salvato solo il fotogramma mostrato.
convert-one-page = Questo file ha { $total } pagine: viene salvata solo la pagina { $n }.
convert-all-pages = Tutte le pagine ({ $total })
# «Tutte le pagine» spuntata: prima di Salva si fa solo quella mostrata, quindi il peso è il suo.
convert-page-size = Pagina { $n } di { $total }: { $size } su disco. Vengono salvate tutte.
convert-page-failed = La pagina { $detail } non si può convertire, quindi non è stato salvato niente. Togli la spunta a Tutte le pagine per salvare solo la pagina mostrata.
convert-pages-too-large = Salvare tutte le pagine chiederebbe più di metà della memoria di questo computer, quindi non è stato salvato niente. Togli la spunta a Tutte le pagine per salvare solo la pagina mostrata.
convert-no-meta = L'originale non ha metadati.
convert-meta-unsupported = Questo formato non può contenere metadati.
convert-meta-density-only = Questo formato mantiene solo la risoluzione (dpi), se l'originale ce l'ha.
# Between the last two names of a list ("EXIF e XMP").
list-and = e
convert-meta-too-large = Il file nuovo sarà salvato senza i dati { $parts } dell'originale, perché sono troppo grandi per un file JPEG.
# In Save as and in the question of the editor's Save: a picture file cut short that opens all the same.
save-end-missing = A questo file manca la fine: nel file nuovo ci sarà la parte dell'immagine che si vede.
# In the same places: a block of metadata that cannot be read, and that the new file goes without.
save-meta-unread = Una parte dei metadati di questa foto non si legge: nel file nuovo non ci sarà.
convert-folder = Cartella
convert-name = Nome del file
convert-save = Salva
convert-cancel = Annulla
convert-exists = Esiste già un elemento con questo nome: il file nuovo verrà salvato come { $name }.
convert-other-ext = Il nome finisce in .{ $ext }, ma il file sarà in formato { $format }.
convert-saved-elsewhere-title = Immagine salvata
convert-saved-elsewhere = Salvata come **{ $path }**.

    L'immagine mostrata è l'originale, com'è sul disco.
convert-chroma = Dettaglio del colore
convert-chroma-full = Pieno (4:4:4)
convert-chroma-half = Metà (4:2:2)
convert-chroma-quarter = Un quarto (4:2:0)
convert-chroma-grey = Solo grigi
convert-progressive = Progressivo (si vede prima sfocato mentre si carica)
convert-optimize = Compressione ottimizzata (più piccolo, stessa qualità)
convert-arithmetic = Codifica aritmetica (più piccolo, ma molti programmi non lo aprono)
convert-jpeg-lossless = JPEG senza perdita (molti programmi non lo aprono)
convert-png-level = Livello di compressione (0 = nessuna)
convert-png-filter = Filtro
convert-filter-adaptive = Adattivo
convert-filter-average = Media
convert-none = Nessuna
convert-lossy = Con perdita
convert-lossless-mode = Senza perdita
convert-near-lossless = Quasi senza perdita (100 = spento)
convert-sharp-yuv = Bordi dei colori più nitidi (più lento)
convert-effort = Cura della compressione
convert-alpha-quality = Qualità della trasparenza
convert-ten-bit = 10 bit per colore
convert-heic-needs-ffmpeg = HEIC (serve FFmpeg)
convert-heic-system-only = L'FFmpeg di sistema non sa salvare in HEIC. In Strumenti > Opzioni… > Video si può scegliere quello scaricato da EyeCanSee.
error-heic-too-large = Questa immagine è troppo grande per HEIC (al massimo circa 142 milioni di pixel).
error-heic-no-ffmpeg = Nessun FFmpeg su questo computer sa salvare in HEIC.
convert-avif-rgb = RGB dentro il file (per la grafica, più grande)
convert-compression = Compressione
convert-deflate-fast = Deflate, veloce
convert-deflate-best = Deflate, massima
convert-predictor = Predittore orizzontale (più piccolo con LZW e Deflate)
convert-gif-quality = Qualità della riduzione dei colori
convert-tga-rle = Compresso (RLE; qualche vecchio programma non lo apre)
convert-ico-reduced = Un'icona contiene al massimo 256 × 256 pixel: l'immagine viene ridotta.
convert-on-white = Questo formato non ha la trasparenza: le parti trasparenti diventano bianche.
convert-pdf-on-white = Con perdita le parti trasparenti diventano bianche. Senza perdita restano trasparenti.
# A picture saved as PDF (#22): the page it goes on; A4, A3 and Letter are written so.
convert-pdf-page = Pagina
convert-pdf-paper-image = Grande come l'immagine
pdf-save-too-large = Questa immagine è troppo grande per un PDF con queste opzioni.
menu-image = Immagine
menu-transform = Trasforma
tf-flip-h = Rifletti orizzontalmente
tf-flip-v = Rifletti verticalmente
tf-rotate-cw = Ruota di 90° in senso orario
tf-rotate-ccw = Ruota di 90° in senso antiorario
tf-rotate-180 = Ruota di 180°
menu-rotate-crop = Ruota e ritaglia…
# The copy an edit saves next to the original: "photo (edited).jpg".
edit-copy-word = modificata
rc-rotation = Rotazione
rc-reset = Torna a 0°
rc-straighten = Raddrizza
rc-straighten-hint = Traccia una linea lungo l'orizzonte, o lungo qualcosa di verticale: l'immagine ruota per metterla dritta.
rc-one-only = "Modifica immagine" e "Ruota e ritaglia" lavorano su un'immagine alla volta. Per ruotarne più di una insieme usa le voci qui sopra o Converti…
rename-one-only = Rinomina lavora su un file alla volta.
rc-rotation-hint = Puoi anche trascinare la maniglia tonda sopra il ritaglio, o appena fuori da un suo angolo; con Maiusc ruota a scatti di 15°. Maiusc + rotellina sull'immagine: 0,1° alla volta.
rc-crop = Ritaglio
rc-free = Proporzioni libere
rc-original = Come l'originale
rc-custom = Personalizzate
rc-swap = Scambia larghezza e altezza
rc-inside = Senza angoli vuoti
rc-inside-hint = Il ritaglio più grande senza angoli vuoti.
rc-whole = Tutta l'immagine
rc-whole-hint = Tutta l'immagine ruotata, con gli angoli vuoti riempiti.
rc-empty = Angoli vuoti
rc-transparent = Trasparenti
rc-color = Colore
rc-jpeg-white = Il JPEG non ha la trasparenza: con Salva gli angoli vuoti diventano bianchi.
rc-save = Salva
rc-save-hint = Salva una copia accanto all'originale, col suo nome e "(modificata)"; l'originale resta com'è.
rc-save-as-hint = Salva il risultato in un file nuovo, nel formato che scegli; l'originale resta com'è.
rc-close = Chiudi
rc-discard = Non salvare
rc-leave = Le modifiche a **{ $name }** non sono salvate.

    { "**" }Salva** le scrive sopra l'originale.
    { "**" }Salva come…** crea un file nuovo.
    { "**" }Non salvare** le perde.
# As rc-leave, when the original goes to a trash: Save asks nothing more.
rc-leave-trash = Le modifiche a **{ $name }** non sono salvate.

    { "**" }Salva** le scrive sopra l'originale, che va nel cestino.
    { "**" }Salva come…** crea un file nuovo.
    { "**" }Non salvare** le perde.
rc-leave-folder = Le modifiche a **{ $name }** non sono salvate.

    { "**" }Salva** le scrive sopra l'originale, che va nel Cestino di questa cartella.
    { "**" }Salva come…** crea un file nuovo.
    { "**" }Non salvare** le perde.
menu-edit-image = Modifica immagine…
key-edit = Ctrl + E
edit-tool-select = Seleziona
edit-tool-arrow = Freccia
edit-tool-line = Linea
edit-tool-pen = Mano libera
edit-tool-rect = Rettangolo
edit-tool-ellipse = Ellisse
edit-tool-highlight = Evidenziatore
edit-tool-spotlight = Riflettore
edit-tool-text = Testo
edit-tool-stamp = Timbri
edit-tool-lens = Lente
edit-tool-bubble = Fumetto
edit-tool-step = Passaggi numerati
edit-tool-cover = Copertura
edit-tool-crop = Ruota e ritaglia
edit-save-copy = Salva copia
edit-update-copy = Aggiorna copia
edit-update-hint = Salva di nuovo la copia di prima, con tutte le modifiche; se non c'è più o un altro programma l'ha cambiata, ne fa una nuova.
edit-update-confirm = **{ $copy }** viene riscritta con le modifiche.

    L'originale resta com'è.
edit-overwrite-again = **{ $name }** è già stato sovrascritto: ora viene riscritto con tutte le modifiche.
    L'originale resta nel cestino.
edit-copy-gone = La copia salvata prima non c'è più o è stata cambiata da un altro programma: ne è stata fatta una nuova.
edit-off-sending = Il salvataggio di prima è ancora in corso.
edit-overwrite-busy = Un salvataggio di **{ $name }** è ancora in corso.
    Potrai sovrascriverlo appena quel salvataggio finisce.
edit-save-more = Altri modi di salvare
edit-off-unchanged = Nessuna modifica da salvare.
edit-off-preparing = L'immagine è ancora in preparazione.
edit-off-undo = Niente da annullare.
edit-off-redo = Niente da ripetere.
edit-off-copying = La copia negli appunti è in corso.
edit-zoom-in = Ingrandisci
edit-zoom-out = Riduci
edit-col-red = Rosso
edit-col-orange = Arancione
edit-col-yellow = Giallo
edit-col-green = Verde
edit-col-blue = Blu
edit-col-purple = Viola
edit-col-black = Nero
edit-col-white = Bianco
edit-col-other = Altro colore
edit-tip-select = Clic su un oggetto per selezionarlo, trascinalo per spostarlo.
edit-tip-draw = Trascina sull'immagine per disegnare (con Maiusc un quadrato o un cerchio); trascina il punto di mezzo di una linea o di una freccia per curvarla.
edit-tip-text = Clic sull'immagine dove va il testo.
edit-tip-stamp = Scegli un timbro nella barra, poi clic sull'immagine per metterlo.
edit-stamp-check = Spunta
edit-stamp-cross = Croce
edit-stamp-warning = Avviso
edit-stamp-info = Informazione
edit-stamp-question = Domanda
edit-stamp-star = Stella
edit-stamp-thumbs-up = Pollice in su
edit-stamp-thumbs-down = Pollice in giù
edit-stamp-heart = Cuore
edit-stamp-smile = Sorriso
edit-stamp-grin = Risata
edit-stamp-frown = Faccia triste
edit-stamp-circle-check = Spunta nel cerchio
edit-stamp-circle-x = Croce nel cerchio
edit-stamp-exclamation = Punto esclamativo
edit-stamp-ban = Divieto
edit-stamp-plus = Più
edit-stamp-minus = Meno
edit-stamp-up = Freccia su
edit-stamp-down = Freccia giù
edit-stamp-left = Freccia a sinistra
edit-stamp-right = Freccia a destra
edit-stamp-flag = Bandiera
edit-stamp-pin = Luogo
edit-stamp-target = Bersaglio
edit-stamp-idea = Idea
edit-stamp-bell = Campanella
edit-stamp-lock = Lucchetto chiuso
edit-stamp-unlock = Lucchetto aperto
edit-stamp-eye = Guarda
edit-stamp-clock = Orologio
edit-stamp-calendar = Calendario
edit-stamp-mail = Posta
edit-stamp-phone = Telefono
edit-stamp-home = Casa
edit-stamp-camera = Fotocamera
edit-stamp-person = Persona
edit-stamp-people = Persone
edit-stamp-award = Medaglia
edit-stamp-trophy = Trofeo
edit-stamp-crown = Corona
edit-stamp-verified = Verificato
edit-stamp-shield = Sicuro
edit-stamp-bookmark = Segnalibro
edit-stamp-gift = Regalo
edit-stamp-party = Festa
edit-stamp-rocket = Razzo
edit-stamp-fire = Fuoco
edit-stamp-bolt = Fulmine
edit-stamp-sparkles = Scintille
edit-stamp-sun = Sole
edit-stamp-moon = Luna
edit-stamp-cloud = Nuvola
edit-stamp-coffee = Caffè
edit-stamp-car = Auto
edit-stamp-plane = Aereo
edit-stamp-hand = Mano
edit-stamp-more = Altri timbri
edit-tip-spotlight = Trascina sull'immagine sopra ciò che deve risaltare: il resto si scurisce (con più riflettori restano chiari tutti); con Maiusc un quadrato o un cerchio.
edit-intensity = Intensità
edit-tip-lens = Trascina sull'immagine per disegnare una lente: mostra più grande la parte che copre; con Maiusc un quadrato o un cerchio.
edit-zoom = Ingrandimento:
edit-lens-objects = Ingrandisci anche gli oggetti
edit-lens-objects-hint = La lente ingrandisce anche gli oggetti disegnati prima (quelli disegnati dopo le restano sopra). Coperture e filtri si vedono sempre.
edit-round = Rotonda
edit-square = Quadrata
edit-tip-bubble = Trascina sull'immagine per disegnare un fumetto, poi scrivine il testo; trascina la punta della coda per orientarla.
edit-bubble-rounded = Arrotondato
edit-bubble-oval = Ovale
edit-bubble-square = Squadrato
edit-bubble-cloud = Pensiero (nuvola)
edit-bubble-shout = Urlo
edit-letters = Lettere:
edit-tip-step = Clic sull'immagine per mettere il numero seguente; puoi cambiarlo nella barra.
edit-step-number = Numero
edit-tip-cover = Trascina sopra ciò che va nascosto: nel file salvato non ne resta niente.
edit-tip-crop = Trascina lati e angoli per ritagliare; la maniglia tonda, o appena fuori da un angolo, per ruotare.
rc-apply = Applica
rc-apply-hint = Torna allo strumento di prima, con il risultato ritagliato. Ctrl + Z annulla il ritaglio.
rc-reset-off = L'angolo è già 0°.
rc-swap-off = Con proporzioni libere o 1:1 non c'è niente da scambiare.
rc-color-off = Scegli prima Colore.
edit-head-filled = Punta piena
edit-head-open = Punta aperta
edit-head-double = Punta ai due capi
edit-head-dot = Pallino
# The list of the fonts, for a screen reader only.
edit-font = Carattere
edit-font-default = Predefinito
edit-font-hint = Passa sopra un font nell'elenco per vederlo sul testo; scegline uno con un clic.
# I contagocce, uno per colore: { $name } è uno dei nomi qui sotto.
edit-pick = { $name }: prende un colore da qualsiasi punto dello schermo, con il selettore del sistema (questo pulsante o Maiusc + I). Il tasto I lo prende dall'immagine, disegni compresi
edit-pick-other = { $name }: prende un colore da qualsiasi punto dello schermo, con il selettore del sistema
edit-pick-image = { $name }: prendi un colore dall'immagine
edit-pick-name = Contagocce
edit-pick-border = Contagocce del bordo
edit-pick-fill = Contagocce del riempimento
edit-pick-letters = Contagocce delle lettere
edit-pick-outline = Contagocce del contorno
edit-pick-back = Contagocce dello sfondo
edit-picked = Colore preso: { $codes } (codice copiato negli appunti)
edit-pick-size = Un pixel, o la media dei pixel intorno
# I colori presi con i contagocce: l'elenco, i valori da copiare, i pulsanti che usano un colore.
edit-taken = Colori presi
edit-taken-none = Nessun colore preso
edit-taken-hint = Clic su un valore: lo copia
edit-taken-copy = Copia { $value }
edit-taken-copied = Copiato: { $value }
edit-taken-clear = Svuota
edit-use = Usa
edit-use-border = Usa per il bordo
edit-use-fill = Usa per il riempimento
edit-use-letters = Usa per le lettere
edit-use-outline = Usa per il contorno
edit-use-back = Usa per lo sfondo
# Uguali in ogni lingua oggi (audit 5.16): il tasto di Chiudi, le misure del contagocce, l'ingrandimento della lente.
key-esc = Esc
edit-pick-one = 1 px
edit-pick-three = 3×3
edit-pick-five = 5×5
edit-lens-times = { $zoom }×
edit-pick-screen-busy = Scegli il punto dello schermo nella finestra del sistema.
edit-pick-failed = Impossibile prendere il colore dallo schermo: con il tasto I puoi prenderlo dall'immagine.
    ({ $detail })
edit-pick-no-answer = il sistema non ha risposto
edit-pick-no-colour = il sistema non ha mandato un colore
edit-pick-not-here = su questo sistema non si può
edit-result-failed = Non è stato possibile creare l'immagine modificata: { $detail }
edit-result-failed-alone = Non è stato possibile creare l'immagine modificata.
edit-tip-pick = Clic sull'immagine per prenderne il colore; Esc annulla.
edit-props-next = Prossimo oggetto:
edit-props-next-hint = Colore, spessore e opacità valgono per il prossimo oggetto che disegni con questo strumento. Per cambiare un oggetto già disegnato, selezionalo.
edit-props-selected = Oggetto selezionato:
edit-props-selected-hint = Le modifiche vanno all'oggetto selezionato e restano per i prossimi dello stesso tipo.
edit-border = Bordo:
edit-fill = Riempimento:
edit-fill-none = Nessun riempimento
edit-tool-marquee = Zona
edit-tip-marquee = Trascina sull'immagine per scegliere una zona; Ctrl + C la copia, Ctrl + X la taglia, Ctrl + V la incolla come oggetto.
edit-copy-part = Copia la zona
edit-cut-part = Taglia la zona
edit-paste-part = Incolla
edit-off-no-marquee = Prima scegli una zona trascinando sull'immagine.
edit-off-no-clip = Niente da incollare: prima copia o taglia una zona.
edit-paste-none = Negli appunti non c'è un'immagine.
edit-paste-too-big = Non incollata: l'immagine è di { $w } × { $h } pixel, e l'editor ne accetta al massimo { $max } per lato e { $mp } megapixel in tutto.
edit-crop-max = Il ritaglio non può essere più grande: al massimo { $w } × { $h } pixel, e { $mp } megapixel in tutto.
edit-copy-too-large = Copia troppo grande per gli altri programmi ({ $size }, massimo 16 MB): si può incollare solo qui, con Ctrl + V.
status-image-copying = Preparo l'immagine per gli appunti…
status-image-copied = Immagine copiata: Ctrl + V la incolla in un altro programma.
status-frame-copied = Fotogramma copiato: Ctrl + V lo incolla in un altro programma.
image-copy-x11-too-large = Immagine non copiata: è troppo grande per gli appunti di questo desktop ({ $size }, al massimo 16 MB). Si può salvare con Salva come… e aprire il file nell'altro programma.
image-copy-memory = Immagine non copiata: servirebbe circa { $need } di memoria RAM, più di metà di quella di questo computer ({ $ram }).
image-copy-failed = Immagine non copiata: { $detail }
image-copy-failed-other = Immagine non copiata: la copia negli appunti non è riuscita.
edit-part-copied = Zona copiata: Ctrl + V la incolla come oggetto, anche in un altro programma.
edit-part-copied-reduced = Copiata ridotta a 8000 pixel sul lato lungo.
edit-object-copied = Copiato l'oggetto, non tutta l'immagine: Ctrl + V lo incolla.
edit-filters = Filtri
edit-tools-grip = Trascina per spostare gli strumenti; lasciali sul bordo sinistro per riattaccarli
edit-tools-detach = Stacca gli strumenti
edit-tools-attach = Riattacca gli strumenti al bordo sinistro
edit-tools-no-room = Non c'è posto per staccarli: ingrandisci la finestra
edit-filters-part = Sulla zona scelta:
edit-filters-whole = Su tutta l'immagine (per una zona sola, sceglila prima con Zona):
edit-filter-blur = Sfoca
edit-filter-pixelate = Pixel grossi
edit-filter-sharpen = Nitidezza
edit-filter-gray = Bianco e nero
edit-filter-sepia = Seppia
edit-filter-brightness = Luminosità
edit-filter-contrast = Contrasto
edit-filter-done = Fatto
edit-filter-done-hint = Il filtro è già applicato: resta così e finisce nel file con Salva copia. Un clic sul filtro lo riapre per modificarlo.
edit-filter-amount = Intensità
edit-filter-not-cover = Per testi o numeri riservati usa Copertura (B): Sfoca e Pixel grossi non li nascondono davvero.
edit-text-curve = Su una curva
edit-text-curve-hint = Il testo segue una linea: trascina il punto di mezzo per curvarla, i capi per allungarla o ruotarla.
edit-outline = Contorno
edit-outline-hint = Una linea intorno alle lettere, per leggerle su qualsiasi foto.
edit-text-back = Sfondo
edit-text-back-hint = Un riquadro dietro le lettere (su una curva: una fascia lungo tutta la sua linea).
edit-margin = Margine
edit-corners = Angoli
menu-new-image = Nuova immagine…
key-new-image = Ctrl + N
menu-open-clipboard = Apri dagli appunti
clip-open-name = Immagine incollata
clip-open-title = Apri dagli appunti
clip-open-none = Negli appunti non c'è un'immagine.
    Copiane prima una in un altro programma (una schermata, un'immagine da una pagina web), poi scegli di nuovo Apri dagli appunti.
new-title = Nuova immagine
new-name = Nuova immagine
new-size = Dimensione
new-custom = Personalizzata
new-width-height = Larghezza × Altezza
new-swap = Scambia larghezza e altezza
new-dpi = Risoluzione
new-dpi-off = La risoluzione serve per le misure in millimetri, centimetri o pollici.
new-background = Sfondo
new-white = Bianco
new-transparent = Trasparente
new-colour = Colore
new-pixels = { $w } × { $h } pixel
new-too-big = { $w } × { $h } pixel, { $mp } megapixel: un'immagine nuova può avere al massimo { $max } megapixel.
new-create = Crea
# Uguali in ogni lingua oggi (audit 4.16): unità scritte dopo un numero. Misure e risoluzione di Nuova immagine, fotogrammi al secondo di un video o di un modello 3D, secondi della presentazione, pixel, altitudine, velocità, bit rate e audio del pannello dei metadati.
unit-px = px
unit-mm = mm
unit-cm = cm
unit-in = in
unit-dpi = dpi
unit-fps = fps
unit-seconds = s
unit-khz = kHz
unit-mbits = Mbit/s
unit-kmh = km/h
unit-m = m
# Uguali in ogni lingua oggi (audit 1.18): dimensioni dei file, minuti e ore di un tempo che manca.
unit-kb = KB
unit-mb = MB
unit-gb = GB
unit-minutes = min
unit-hours = h
# The same in every language today (audit 1.18): percent and degrees of the editor's fields and sliders.
unit-percent = %
unit-degrees = °
new-letter = Lettera
new-legal = Legale
new-square = Quadrata
new-story = Verticale per le storie
edit-new-off = È un'immagine nuova: non c'è ancora un file da sovrascrivere. Usa Salva come…
edit-undo = Annulla
edit-redo = Ripeti
edit-resize = Ridimensiona
edit-resize-hint = Cambia la dimensione dell'immagine in pixel; ciò che hai disegnato la segue. Ctrl + Z annulla il ridimensionamento.
key-edit-resize = Ctrl + Alt + I
resize-title = Ridimensiona l'immagine
resize-now = Ora
resize-size = Nuova dimensione
resize-pixels = { $w } × { $h } pixel
resize-unit-pixels = pixel
resize-percent = per cento
resize-keep = Mantieni le proporzioni
resize-keep-off = L'immagine è stata ruotata: cambiando le proporzioni verrebbe deformata.
resize-result = Il risultato sarà
resize-same = È la dimensione che l'immagine ha già.
resize-too-big = Troppo grande: al massimo { $max } pixel per lato e { $mp } megapixel in tutto.
resize-apply = Ridimensiona
edit-copy = Copia
edit-copied = Il risultato è negli appunti.
edit-width = Spessore
edit-size = Dimensione
edit-opacity = Opacità
edit-solid = Continuo
edit-dashed = Tratteggiato
edit-dotted = Puntinato
edit-delete = Elimina
edit-turn-hint = Di quanto è ruotato l'oggetto. Puoi anche trascinare la maniglia tonda sopra l'oggetto; con Maiusc ruota a scatti di 15°.
edit-patch-ccw = Ruota il pezzo di 90° in senso antiorario
edit-patch-cw = Ruota il pezzo di 90° in senso orario
edit-patch-flip-h = Rifletti il pezzo orizzontalmente
edit-patch-flip-v = Rifletti il pezzo verticalmente
edit-patch-width = Larghezza
edit-patch-height = Altezza
edit-patch-keep-hint = Larghezza e altezza cambiano insieme, qui e trascinando un angolo. Tieni premuto Maiusc mentre trascini un angolo per cambiarle separatamente.
edit-patch-front = Porta in primo piano
edit-patch-back = Porta dietro
edit-select-hint = Seleziona un oggetto per cambiarlo, o scegli uno strumento.
edit-text-hint = Fai clic sull'immagine dove va il testo, poi scrivilo qui.
edit-animated = **{ $name }** non si può modificare: è animata, e si salverebbe solo la prima immagine.
edit-animated-off = Questa immagine è animata: si salverebbe solo la prima immagine.
# The editor on a page of a TIFF of several: in the status bar, then in the questions of its saves.
edit-page = Pagina { $page } di { $total }
edit-copy-pages = La copia ha tutte le { $total } pagine: solo la pagina **{ $page }** è modificata, le altre restano come sono.
edit-page-1-bit = La pagina è in **bianco e nero a 1 bit** per pixel (come un fax): una volta modificata viene salvata in scala di grigi o a colori, e occupa più spazio.
edit-page-cmyk = La pagina è in **CMYK**, i colori della stampa: una volta modificata viene salvata in RGB.
# Under the choice of the metadata, when not all of it.
edit-pages-keep = Le altre pagine tengono tutti i loro metadati.
# Not saved: the TIFF was written meanwhile, and the page edited is not found in it for sure.
edit-page-changed = **{ $detail }** nel frattempo è cambiato, e la pagina aperta qui non c'è più com'era: non è stato salvato niente. Con Salva come… puoi tenerla, con le tue modifiche, in un file nuovo.
edit-overwrite = Sovrascrivi l'originale…
edit-overwrite-short = Sovrascrivi…
edit-overwrite-hint = Scrive l'immagine modificata sopra l'originale, dopo aver chiesto conferma; l'originale va nel cestino, anche quando nelle Opzioni è scelta l'eliminazione definitiva.
edit-overwrite-yes = Sovrascrivi
edit-save-confirm = Una copia di **{ $name }** viene salvata accanto all'originale come **{ $copy }**.

    L'originale resta com'è.
edit-loss-lossy = La copia viene **compressa di nuovo** e può perdere un po' di qualità.
edit-loss-8bit = La copia ha **8 bit per colore**, meno dell'originale: le sfumature più fini restano solo nell'originale.
edit-loss-hdr = La copia è un PNG a 16 bit: ciò che nell'originale è **più luminoso del bianco** viene reso meno luminoso.
edit-loss-ultra-hdr = La copia non è più **Ultra HDR**: la parte HDR resta solo nell'originale.
edit-loss-video = La copia non ha il **video**: la foto in movimento resta solo nell'originale.
edit-loss-pictures = La copia contiene solo la foto: la **mappa di profondità** o le altre immagini che l'originale contiene restano solo nell'originale.
edit-loss-other = La copia contiene solo la foto: gli **altri dati** che il file originale contiene restano solo nell'originale.
edit-loss-meta = La copia è un JPEG senza i dati **{ $parts }** dell'originale, perché sono troppo grandi per un file JPEG.
edit-overwrite-trash = **{ $name }** viene sostituito dall'immagine modificata.

    L'originale va **nel cestino**.
edit-overwrite-folder = **{ $name }** viene sostituito dall'immagine modificata.

    L'originale va nel **Cestino di questa cartella** (la cartella nascosta .EyeCanSee-trash), da cui si ripristina con **Apri il cestino**.
edit-over-loss-lossy = Il file nuovo viene **compresso di nuovo** e può perdere un po' di qualità.
edit-over-loss-8bit = Il file nuovo ha **8 bit per colore**, l'originale di più.
edit-over-loss-hdr = Il file nuovo ha 16 bit per colore: ciò che nell'originale è **più luminoso del bianco** viene tagliato.
edit-over-loss-ultra-hdr = Il file nuovo non è più **Ultra HDR**: la parte HDR si perde.
edit-over-loss-video = Il file nuovo non ha il **video**: la foto in movimento diventa una foto ferma.
edit-over-loss-pictures = Il file nuovo contiene solo la foto: la **mappa di profondità** o le altre immagini che l'originale contiene non vengono tenute.
edit-over-loss-other = Il file nuovo contiene solo la foto: gli **altri dati** che il file originale contiene non vengono tenuti.
edit-over-loss-meta = Il file nuovo è un JPEG senza i dati **{ $parts }** dell'originale, perché sono troppo grandi per un file JPEG.
edit-leave = Le modifiche a **{ $name }** non sono salvate.

    { "**" }Salva** crea una copia accanto all'originale.
    { "**" }Salva come…** crea un file nuovo dove vuoi.
    { "**" }Non salvare** le perde.
edit-leave-over = Le modifiche a **{ $name }** non sono salvate.

    { "**" }Salva** le scrive sopra l'originale, che va nel cestino.
    { "**" }Salva come…** crea un file nuovo dove vuoi.
    { "**" }Non salvare** le perde.
edit-leave-new = L'immagine nuova **{ $name }** non è ancora salvata.

    Con **Salva** o **Salva come…** scegli dove salvarla e in quale formato.
    { "**" }Non salvare** la perde.
edit-temp-copy = Copia temporanea fatta da Windows: scegli dove salvarla, perché Windows potrebbe cancellare ciò che salvi accanto.
edit-remote-phone = L'immagine si modifica in una copia su questo computer: Salva manda il risultato al telefono.
edit-remote-server = L'immagine si modifica in una copia su questo computer: Salva manda il risultato al server.
edit-open-later = { $name } si apre quando chiudi l'editor.
key-rotate-cw = Ctrl + R
key-rotate-ccw = Ctrl + Maiusc + R
menu-save = Salva
key-save = Ctrl + S
menu-save-copy = Salva come…
menu-save-frame = Salva il fotogramma come…
key-save-copy = Ctrl + Maiusc + S
# Printing (#385, feature `print`).
menu-print = Stampa…
key-print = Ctrl + P
save-confirm-trash = Salvare le modifiche sopra **{ $name }**?

    L'originale va **nel cestino**.
save-confirm-folder = Salvare le modifiche sopra **{ $name }**?

    L'originale va nel **Cestino di questa cartella** (la cartella nascosta .EyeCanSee-trash), da cui si ripristina con **Apri il cestino**.
save-confirm-permanent = Salvare le modifiche sopra **{ $name }**?

    L'originale viene eliminato **definitivamente**.
save-yes = Salva
save-failed = Impossibile salvare.
    { $detail }
# The same, once the picture is no longer on the screen.
save-failed-name = Impossibile salvare { $name }.
    { $detail }
## Estrai pagine… e Togli pagine… di un TIFF (src/pages_page.rs, #439)
menu-pages-extract = Estrai pagine…
menu-pages-remove = Togli pagine…
pages-extract-title = Estrai pagine
pages-remove-title = Togli pagine
pages-extract-what = Spunta le pagine di **{ $name }** da copiare in un file nuovo. L'originale resta com'è.
pages-choose-remove = Spunta le pagine da togliere da **{ $name }**.
pages-extract-ok = Estrai
pages-remove-ok = Togli…
pages-all = Tutte
pages-none = Nessuna
pages-page = Pagina { $n }
pages-unreadable = Non si può leggere
pages-chosen = Pagine spuntate: { $n } di { $total }
pages-shift-hint = Maiusc + clic spunta tutte le pagine fino a quella su cui fai clic.
# Il nome del file nuovo: { $name }.
pages-new-file = File nuovo: { $name }
# Nel nome del file nuovo, tra parentesi: { $n } pagine; { $pages } quali, come "2-4, 7", quando { $known } è yes.
pages-new-name = { $known ->
    [yes] { $n ->
        [one] pagina { $pages }
       *[other] pagine { $pages }
    }
   *[no] { $n } pagine
}
pages-extracted = Pagine salvate in { $name }
pages-none-chosen = Spunta almeno una pagina.
pages-file-changed = **{ $detail }** nel frattempo è cambiato: non è stato tolto niente. Riaprilo e scegli le pagine.
# La domanda di Togli: { $n } pagine se ne vanno, { $pages } quali, { $left } restano nel file { $name }.
pages-remove-what = { $n ->
    [one] Togliere la pagina **{ $pages }** da **{ $name }**?
   *[other] Togliere **{ $n } pagine** ({ $pages }) da **{ $name }**?
}
pages-remove-left = { $left ->
    [one] Nel file resta **1 pagina**.
   *[other] Nel file restano **{ $left } pagine**.
}
pages-remove-trash = L'originale, con tutte le sue pagine, va **nel cestino**.
pages-remove-folder = L'originale, con tutte le sue pagine, va nel **Cestino di questa cartella** (la cartella nascosta .EyeCanSee-trash), da cui si ripristina con **Apri il cestino**.
pages-remove-permanent = L'originale viene eliminato **definitivamente**: le pagine tolte non si recuperano.
pages-remove-yes = { $n ->
    [one] Togli 1 pagina
   *[other] Togli { $n } pagine
}
pages-too-large = Questo file è troppo grande per la memoria di questo computer: qui non si possono estrarre né togliere pagine.
pages-off-choose = Seleziona un solo TIFF con più pagine.
pages-off-kind = Solo per un TIFF con più pagine.
pages-off-one = Questo file ha una pagina sola.
pages-off-temp = Questa è una copia temporanea fatta da Windows: prima copia il file in una cartella del computer.
pages-off-here = Qui un file non si può sostituire senza rischi. Usa Estrai pagine… e spunta le pagine da tenere.
## Pagine di un PDF: la schermata con tutte (src/pdf_pages.rs)
menu-edit-pages = Modifica pagine…
pdfpages-remove = Togli le pagine spuntate
pdfpages-was = era la pagina { $n }
pdfpages-turned = ruotata di { $degrees }° in senso orario
pdfpages-number-was = { $n } (era { $was })
pdfpages-moving = { $n ->
    [one] Sposta { $n } pagina
   *[other] Sposta { $n } pagine
}
pdfpages-signed = Questo PDF ha una firma digitale, che una modifica renderebbe non valida. Con Salva come… ed Estrai pagine… le modifiche vanno in un file nuovo.
pdfpages-denied = Chi ha fatto questo documento non permette di modificarlo. Per farlo lo stesso: Strumenti > Opzioni… > PDF.
pdfpages-backup-engine = Questo PDF si apre solo col motore di scorta: le sue pagine si possono guardare e stampare, non modificare.
pdfpages-old-engine = Il motore PDF che hai non sa modificare le pagine: aggiornalo da Strumenti > Opzioni… > Componenti aggiuntivi.
pdfpages-choose-one = Seleziona un solo PDF.
pdfpages-password = Questo PDF ha una password: prima aprilo e scrivi la password.
hint-pages-choose = Frecce, Inizio, Fine, Pag↑, Pag↓: spostarsi | Spazio: mette o toglie la spunta | Maiusc + Spazio: mette o toglie la spunta fino a questa | Ctrl + A: le spunta tutte
hint-pages-edit = Ctrl + R, Ctrl + Maiusc + R: ruota a destra, a sinistra | Ctrl + ←, Ctrl + →: sposta le pagine spuntate indietro, avanti | Canc: le toglie | Ctrl + Z: annulla | Ctrl + Y, Ctrl + Maiusc + Z: ripete
hint-pages-file = Ctrl + S, Ctrl + Maiusc + S: salva, salva come | Tab, Maiusc + Tab: i pulsanti della schermata | F1: guida | Esc: chiude
keys-edit-pages = modifica pagine
# F1 lì apre la guida alla sezione con questo titolo: com'è scritto in docs/help/it/pdf.md.
pdfpages-help-section = Modificare le pagine

## Pagine di un PDF: Salva, Salva come, Estrai (src/pdf_pages/save.rs)
# Mentre il motore PDF fa il file nuovo; sotto, dopo qualche secondo.
pdfpages-making = Preparo il PDF nuovo…
pdfpages-making-about = Con un PDF grande possono servire fino a due minuti, e intanto gli altri PDF aspettano. **{ $name }** non è stato toccato.
# Nella domanda di Salva, poi pages-remove-left: { $n } pagine tolte.
pdfpages-save-removed = { $n ->
    [one] Viene tolta **1 pagina**.
   *[other] Vengono tolte **{ $n } pagine**.
}
# Nella domanda di Salva, Salva come ed Estrai, quando il PDF ha un modulo e qualche pagina resta fuori.
pdfpages-form = Questo PDF contiene un modulo che EyeCanSee non riesce a ripulire. Ciò che è scritto nei campi delle pagine lasciate fuori **resta dentro il file nuovo**, anche se non si vede più.
# As pdfpages-form, when the pages or the tags (descriptions of the pictures…) of the PDF cannot be followed; after it when both are said.
pdfpages-words = Questo PDF è fatto in un modo che EyeCanSee non riesce a ripulire. Le descrizioni delle immagini e i commenti delle pagine lasciate fuori **possono restare dentro il file nuovo**, anche se non si vedono più.
# Nel nome del file nuovo di Salva come: "scan (modificato).pdf".
pdfpages-copy-word = modificato
# Nella barra di stato.
pdfpages-saved = { $name } salvato.
pdfpages-saved-undo = { $name } salvato. Ctrl + Z annulla il salvataggio.
# Perché Salva e Salva come sono spenti.
pdfpages-nothing = Non è cambiato niente.
pdfpages-too-large = Questo PDF è troppo grande per la memoria di questo computer: qui non si possono salvare le modifiche alle pagine né estrarre pagine.
pdfpages-too-many = Troppe modifiche in una volta sola per il motore PDF. Annulla le ultime finché Salva non funziona, salva, poi fai le altre.
# Al posto di kept-title, kept-failed-phone e kept-failed-server, per un PDF.
pdfpages-kept-title = PDF non salvato
pdfpages-kept-phone = **{ $name }** non è stato salvato sul telefono.

    { $error }

    Il PDF nuovo resta su questo computer, in questa cartella, finché non viene salvato sul telefono:

    { $folder }
pdfpages-kept-server = **{ $name }** non è stato salvato sul server.

    { $error }

    Il PDF nuovo resta su questo computer, in questa cartella, finché non viene salvato sul server:

    { $folder }
# Annulla di un salvataggio (src/file_undo/saved.rs).
menu-undo-save = Annulla il salvataggio
undo-saving-title = Annullo il salvataggio
off-undo-save-remote = Non si può annullare: l'ultimo salvataggio era su un telefono o un server.
off-undo-save-gone = Non si può annullare: l'originale dell'ultimo salvataggio è stato eliminato definitivamente.
undo-save-done = **{ $name }** è tornato com'era prima del salvataggio. La versione salvata è nel cestino.
undo-save-changed = **{ $name }** è rimasto com'è: è stato cambiato, rinominato o tolto dopo il salvataggio.
undo-save-gone = **{ $name }** è rimasto com'è: l'originale non è più nel cestino.
undo-save-failed = Il salvataggio di **{ $name }** non è stato annullato: il file è come l'hai salvato.
undo-save-not-back = **"{ $name }"** non si è potuto rimettere al suo posto: l'originale e la versione salvata sono nel cestino.
undo-save-one-left = **"{ $name }"** non si è potuto rimettere al suo posto: nel cestino c'è solo una delle due versioni.
undo-save-none-left = **"{ $name }"** non si è potuto rimettere al suo posto: nel cestino non c'è nessuna delle due versioni.

## Pagine di un PDF: errori del motore (src/pdf_engine/write.rs)
pdf-error-write = Il motore PDF non è riuscito a fare il PDF nuovo. L'originale è rimasto com'era.

## Pagine di un TIFF (src/tiff_file.rs, #439)
tiff-error-not-tiff = Il file non è un TIFF.
tiff-error-cut = Il file è incompleto o danneggiato: non si riescono a leggere tutte le pagine.
tiff-error-no-such-page = Il file non ha la pagina { $detail }.
tiff-error-no-pages = Nel file deve restare almeno una pagina.
tiff-error-unsupported = Questo TIFF è scritto in un modo insolito, che EyeCanSee non può cambiare senza perdere qualcosa.
tiff-error-byte-order = Queste pagine sono scritte in due modi diversi e non possono stare nello stesso TIFF.
tiff-error-too-large = Il nuovo TIFF sarebbe troppo grande.
tiff-error-check = Il file nuovo, riletto, non è intero: l'originale è rimasto com'era.
## Errors said plainly (src/fault.rs). $known is "yes" when the file's name is known, then in $name.
fault-denied = { $known ->
    [yes] Accesso negato a **"{ $name }"**: il file o la cartella sono protetti e non hai il permesso di leggerli o cambiarli.
   *[no] Accesso negato: il file o la cartella sono protetti e non hai il permesso di leggerli o cambiarli.
}
fault-read-only = { $known ->
    [yes] Il disco o la cartella sono in sola lettura: lì non si può scrivere **"{ $name }"**.
   *[no] Il disco o la cartella sono in sola lettura: lì non si può scrivere nulla.
}
fault-no-space = { $known ->
    [yes] Sul disco non c'è più spazio per **"{ $name }"**: libera un po' di spazio e riprova.
   *[no] Sul disco non c'è più spazio: libera un po' di spazio e riprova.
}
fault-no-space-replace = { $known ->
    [yes] Sul disco non c'è abbastanza spazio per sostituire **"{ $name }"**: durante la sostituzione serve spazio per una seconda copia del file.
        Libera un po' di spazio e riprova.
   *[no] Sul disco non c'è abbastanza spazio per sostituire il file: durante la sostituzione serve spazio per una sua seconda copia.
        Libera un po' di spazio e riprova.
}
fault-too-large = { $known ->
    [yes] **"{ $name }"** è troppo grande per questo disco: alcuni dischi, come le chiavette FAT32, accettano solo file più piccoli di 4 GB.
   *[no] Il file è troppo grande per questo disco: alcuni dischi, come le chiavette FAT32, accettano solo file più piccoli di 4 GB.
}
fault-not-found = { $known ->
    [yes] **"{ $name }"** non c'è più: forse è stato spostato, rinominato o eliminato.
   *[no] Il file o la cartella non ci sono più: forse sono stati spostati, rinominati o eliminati.
}
fault-exists = { $known ->
    [yes] Lì c'è già un elemento chiamato **"{ $name }"**.
   *[no] Lì c'è già un elemento con questo nome.
}
fault-in-use = { $known ->
    [yes] **"{ $name }"** è aperto in un altro programma: chiudi quel programma e riprova.
   *[no] Il file è aperto in un altro programma: chiudi quel programma e riprova.
}
fault-bad-name = { $known ->
    [yes] Il nome **"{ $name }"** non è accettato lì: è troppo lungo o ha caratteri che questo disco non permette.
   *[no] Il nome non è accettato lì: è troppo lungo o ha caratteri che questo disco non permette.
}
fault-unplugged = { $known ->
    [yes] **"{ $name }"**: il disco è stato scollegato.
   *[no] Il disco è stato scollegato.
}
fault-trash-link = { $known ->
    [yes] **"{ $name }"**: il cestino di questo disco è un collegamento, non una cartella.
   *[no] Il cestino di questo disco è un collegamento, non una cartella.
}
# As the sentences above, in a few words after a file's name in the list of a message.
fault-denied-brief = accesso negato
fault-read-only-brief = disco o cartella in sola lettura
fault-no-space-brief = sul disco non c'è più spazio
fault-no-space-replace-brief = sul disco non c'è abbastanza spazio
fault-too-large-brief = troppo grande per questo disco
fault-not-found-brief = non c'è più
fault-exists-brief = lì c'è già un elemento con questo nome
fault-in-use-brief = aperto in un altro programma
fault-bad-name-brief = nome non accettato lì
fault-unplugged-brief = il disco è stato scollegato
fault-trash-link-brief = il cestino di questo disco è un collegamento, non una cartella
## Titles of the message and confirmation windows.
save-title = Salva sopra l'originale
save-not-possible = Impossibile salvare sopra l'originale
leave-title = Modifiche non salvate
kept-title = Immagine non salvata
kept-saved-title = Copia salvata
file-removed-title = File rimosso
phone-stalled-title = Il telefono non risponde
bm-missing-title = Segnalibro non disponibile
taken-title = Nome già usato
delete-title-trash = Sposta nel cestino
delete-title-permanent = Elimina definitivamente
delete-title-empty = Svuota il cestino
kiod-title = Telefono occupato da KDE
host-title = Nuovo server SSH
cert-title = Nuovo server FTPS
cert-changed-title = Certificato FTPS cambiato
sftp-rsa-title = Meglio cambiare questa chiave RSA
edit-overwrite-title = Sovrascrivi l'originale
dup-ask-title = Trova duplicati
vault-plain-title = Server salvati in chiaro
vault-rewritten-title = File dei server scritto di nuovo
# $error: perché, poi kept-original-phone o kept-original-server, tranne quando un file o una cartella lì non si trova.
kept-failed-phone = **{ $name }** non è stato salvato sul telefono.

    { $error }

    L'immagine modificata resta su questo computer, in questa cartella, finché non viene salvata sul telefono:

    { $folder }
kept-failed-server = **{ $name }** non è stato salvato sul server.

    { $error }

    L'immagine modificata resta su questo computer, in questa cartella, finché non viene salvata sul server:

    { $folder }
kept-original-phone = L'originale sul telefono è intatto.
kept-original-server = L'originale sul server è intatto.
kept-retry = Riprova
kept-open-folder = Apri la cartella
kept-saved = Salvata come **{ $path }**.
# The changed versions left on this computer by an earlier start (src/kept/start_ui.rs).
kept-start-phone = **{ $name }** non è ancora salvato sul telefono.

    La versione modificata è su questo computer, l'originale sul telefono è intatto.

    Con **Più tardi** resta qui: EyeCanSee te la ripropone al prossimo avvio.
kept-start-server = **{ $name }** non è ancora salvato sul server.

    La versione modificata è su questo computer, l'originale sul server è intatto.

    Con **Più tardi** resta qui: EyeCanSee te la ripropone al prossimo avvio.
# Where the file goes, under its name.
kept-start-place-phone = Telefono, { $folder }
kept-start-save-phone = Salva sul telefono
kept-start-save-server = Salva sul server
kept-start-later = Più tardi
kept-start-delete = La versione modificata di **{ $name }** viene eliminata **definitivamente**.

    L'originale non viene toccato.
kept-start-delete-many = Le versioni modificate di **{ $n } file** vengono eliminate **definitivamente**.

    Gli originali non vengono toccati.
kept-start-changed-title = Originale cambiato
kept-start-changed = **L'originale di { $name } è cambiato** dopo la tua modifica.

    { "**" }Sostituisci** mette la tua versione al suo posto: i cambiamenti fatti all'originale si perdono.

    { "**" }Salva accanto** crea **{ $copy }** e lascia l'originale com'è.
kept-start-unknown = **EyeCanSee non sa se l'originale di { $name } è cambiato** dopo la tua modifica.

    { "**" }Sostituisci** mette la tua versione al suo posto: i cambiamenti fatti all'originale si perdono.

    { "**" }Salva accanto** crea **{ $copy }** e lascia l'originale com'è.
# After one of the two above: where the original replaced goes.
kept-start-goes-folder = L'originale va nel **Cestino di questa cartella** (la cartella nascosta .EyeCanSee-trash), da cui si ripristina con **Apri il cestino**.
kept-start-goes-permanent = L'originale viene eliminato **definitivamente**.
kept-start-beside = Salva accanto
kept-start-gone = **{ $name }** non c'è nella cartella.

    { "**" }Salva** lo crea con la tua versione.
kept-start-many = **{ $n } file** non sono ancora salvati sul telefono o sul server.

    Le versioni modificate sono su questo computer, gli originali sono intatti.
kept-start-later-text = Con **Più tardi** restano qui: EyeCanSee te le ripropone al prossimo avvio.
kept-start-folder = Salva in una cartella…
kept-start-done-title = Salvato
kept-start-done-phone = **{ $name }** è stato salvato sul telefono.
kept-start-done-server = **{ $name }** è stato salvato sul server.
kept-start-done-many = **{ $n } file salvati** al loro posto.
# $list: a line for each file, its name and the error.
kept-start-failed = { $k ->
    [one] **1 file su { $n } non salvato.**

    { $list }

    Resta su questo computer: EyeCanSee te lo ripropone al prossimo avvio.
   *[other] **{ $k } file su { $n } non salvati.**

    { $list }

    Restano su questo computer: EyeCanSee te li ripropone al prossimo avvio.
}
kept-start-folder-done = **{ $n } file** salvati in **{ $folder }**.
status-modified = Modificata, non salvata
status-saving = Salvataggio in corso…
status-preparing = Preparo il salvataggio…
edit-working-resize = Ridimensiono l'immagine…
edit-working-copy = Copio la zona scelta…
edit-working-paste = Preparo l'immagine incollata…
zoom-field-hint = Zoom: clic per scrivere una percentuale, poi Invio (Esc annulla)
zoom-slider-hint = Zoom: trascina per ingrandire o rimpicciolire l'immagine
batch-turn-confirm = { $what ->
    [videos] { $n ->
        [one] **1 video** verrà ruotato e salvato sopra l'originale.
       *[other] Fino a **{ $n } video** verranno ruotati e salvati sopra gli originali.
    }
    [mixed] Fino a **{ $n } immagini e video** verranno modificati e salvati sopra gli originali.
   *[other] { $n ->
        [one] **1 immagine** verrà modificata e salvata sopra l'originale.
       *[other] Fino a **{ $n } immagini** verranno modificate e salvate sopra gli originali.
    }
}
batch-originals-trash = Gli originali vanno **nel cestino**.
batch-originals-folder = Gli originali vanno nel **Cestino di questa cartella** (la cartella nascosta .EyeCanSee-trash), da cui si ripristinano con **Apri il cestino**.
batch-originals-permanent = Gli originali vengono eliminati **definitivamente**.
batch-lossy = I JPEG con i lati multipli di 16 pixel vengono ruotati senza perdere qualità.
    Gli altri JPEG, i WebP, gli AVIF e i GIF vengono compressi di nuovo e possono perdere un po' di qualità.
batch-skipped = { $n ->
    [one] **1 immagine** viene saltata: Salva non riscrive i file in questo formato (HEIC, RAW…).
   *[other] **{ $n } immagini** vengono saltate: Salva non riscrive i file in questo formato (HEIC, RAW…).
}
batch-none = Nessuna di queste **{ $n } immagini** si può salvare sopra l'originale: Salva non riscrive i file in questo formato (HEIC, RAW…).

    Aprile una alla volta e usa **Salva come…**.
# A turn or a flip from the grid of images and videos all still being saved: { $n } of them, { $name } the name of the one.
batch-busy = { $n ->
    [one] Un salvataggio di **{ $name }** è ancora in corso.

        Riprova appena quel salvataggio finisce.
   *[other] Il salvataggio di questi **{ $n } file** è ancora in corso.

        Riprova appena quel salvataggio finisce.
}
batch-save-as-hint = Con **Salva come…** la salvi già ruotata in un file nuovo, nel formato che scegli.
    L'originale resta com'è.
status-saving-n = { $n ->
    [one] Salvataggio di 1 file…
   *[other] Salvataggio di { $n } file…
}
save-lossy = Questa immagine viene **compressa di nuovo** e può perdere un po' di qualità.
    Un JPEG viene ruotato senza perdita solo quando i lati sono multipli di 16 pixel; i WebP con perdita, gli AVIF e i GIF vengono sempre compressi di nuovo.
save-animated = Le modifiche non si possono salvare sopra **{ $detail }**.
    È un'immagine animata: salvandoci sopra resterebbe solo il primo fotogramma.
# Under the question of Save, and of Overwrite in the editor, on a TIFF of several pages.
save-one-page = Cambierà solo la pagina **{ $page }** di { $total }: le altre resteranno come sono.
# In the error bar, once, as a folder is opened again: the rest of a change cut short was taken away.
save-cut-short = { $n ->
    [one] L'ultima modifica a { $name } non è stata completata.
        Il file è com'era prima.
   *[other] L'ultima modifica a { $n } file non è stata completata.
        I file sono com'erano prima.
}
# Not saved: the file of several pages (a TIFF, a PDF) was written meanwhile by another program.
save-file-changed = **{ $detail }** nel frattempo è cambiato, e forse le sue pagine non sono più le stesse: non è stato salvato niente.
# The same for a file without pages: any photo, a TIFF or a PDF of one page.
save-changed-meanwhile = **{ $detail }** nel frattempo è cambiato: non è stato salvato niente.
save-extra = Le modifiche non si possono salvare sopra **{ $detail }**.
    Contiene anche il video di una foto in movimento o una mappa di profondità, che andrebbero persi.
save-temp-copy = Qui non si può **salvare sopra l'originale**: questa è una copia temporanea che Windows ha fatto aprendo il file da un telefono o da un altro dispositivo.
    Salvarci sopra cambierebbe solo la copia, che Windows può cancellare.
    Usa **Salva come…** per tenere le modifiche.
save-gvfs = Qui non si può **salvare sopra l'originale**.
    Questa cartella è su un telefono, una fotocamera o una cartella di rete collegati dal sistema, dove sostituire un file può far perdere l'originale.
save-no-rename = Qui non si può **salvare sopra l'originale**.
    Su questo server un file non si può sostituire.
save-video-no-rotation = { $detail }: così si ruotano solo i video MP4, MOV, MKV e WebM. Per ruotarlo usa Converti…
batch-turn-videos = I **video** non perdono qualità: cambia solo l'indicazione di come mostrarli, in pochi secondi.
off-video-flip = Un video qui si può solo ruotare: per rifletterlo usa Converti…
batch-animated = Le immagini **animate**, le **foto in movimento** e le foto con una **mappa di profondità** (i ritratti di alcuni telefoni) vengono saltate: salvandoci sopra quelle parti andrebbero perse.
    Le foto Ultra HDR vengono ruotate insieme alla loro mappa HDR, e al loro video se sono anche foto in movimento.
# Turning or flipping from the grid, with TIFFs among the images.
batch-pages = In un TIFF con più pagine cambiano **tutte le pagine**.
batch-skipped-heading = { $n ->
    [one] 1 immagine saltata
   *[other] { $n } immagini saltate
}
batch-skipped-why = { $n ->
    [one] È animata, è una foto in movimento o ha una mappa di profondità: Salva non la riscrive.
   *[other] Sono animate, sono foto in movimento o hanno una mappa di profondità: Salva non le riscrive.
}
batch-skipped-format = Salva non riscrive i file in questo formato (HEIC, RAW…).
# Le immagini girate dalla griglia, o l'audio salvato in un file, fermati perché il telefono è stato scollegato o non risponde.
batch-done-stopped = Salvataggio interrotto
# $op is the id of the menu item of the change (tf-…).
batch-done-title = { $what ->
    [videos] { $n ->
        [one] Video ruotato
       *[other] Video ruotati
    }
    [mixed] Immagini e video ruotati
   *[other] { $op ->
        [tf-flip-h] { $n ->
            [0] Nessun file salvato
            [one] Immagine riflessa
           *[other] Immagini riflesse
        }
        [tf-flip-v] { $n ->
            [0] Nessun file salvato
            [one] Immagine riflessa
           *[other] Immagini riflesse
        }
       *[other] { $n ->
            [0] Nessun file salvato
            [one] Immagine ruotata
           *[other] Immagini ruotate
        }
    }
}
batch-done = { $what ->
    [videos] { $n ->
        [one] 1 video è stato { $op ->
            [tf-rotate-cw] ruotato di 90° in senso orario
            [tf-rotate-ccw] ruotato di 90° in senso antiorario
           *[other] ruotato di 180°
        } e salvato sopra l'originale.
       *[other] { $n } video sono stati { $op ->
            [tf-rotate-cw] ruotati di 90° in senso orario
            [tf-rotate-ccw] ruotati di 90° in senso antiorario
           *[other] ruotati di 180°
        } e salvati sopra gli originali.
    }
    [mixed] { $n } file (immagini e video) sono stati { $op ->
        [tf-rotate-cw] ruotati di 90° in senso orario
        [tf-rotate-ccw] ruotati di 90° in senso antiorario
       *[other] ruotati di 180°
    } e salvati sopra gli originali.
   *[other] { $n ->
        [0] Nessun file è stato salvato.
        [one] 1 immagine è stata { $op ->
            [tf-flip-h] riflessa orizzontalmente
            [tf-flip-v] riflessa verticalmente
            [tf-rotate-cw] ruotata di 90° in senso orario
            [tf-rotate-ccw] ruotata di 90° in senso antiorario
           *[other] ruotata di 180°
        } e salvata sopra l'originale.
       *[other] { $n } immagini sono state { $op ->
            [tf-flip-h] riflesse orizzontalmente
            [tf-flip-v] riflesse verticalmente
            [tf-rotate-cw] ruotate di 90° in senso orario
            [tf-rotate-ccw] ruotate di 90° in senso antiorario
           *[other] ruotate di 180°
        } e salvate sopra gli originali.
    }
}
save-psd-flatten = **Questo PSD verrà appiattito**: livelli, testi, effetti e maschere si perdono, resta solo l'immagine come si vede.
    Per non perderli usa **Salva come…**, che lascia il PSD com'è.
batch-psd-flatten = I PSD con più livelli, testi o effetti vengono **appiattiti**: resta solo l'immagine come si vede.
save-format = Le modifiche non si possono salvare sopra **{ $name }**.
    Salva non riscrive i file in questo formato (HEIC, RAW…).
save-as-hint = Con **Salva come…** la salvi in un file nuovo, nel formato che scegli.
    L'originale resta com'è.
notice-close = Chiudi
notice-copy = Copia il messaggio

## File > Apri indirizzo
addr-title = Apri indirizzo
addr-or = oppure compila i campi:
addr-protocol = Protocollo
addr-host = Server
addr-port = Porta
addr-user = Utente
addr-user-hint = anonimo
addr-password = Password
addr-folder = Cartella
addr-bad-port = La porta deve essere un numero da 1 a 65535.
addr-open = Apri
addr-save-open = Salva e apri
addr-save-open-hint = Salva anche il server con la sua password in File > Gestione server. Se c'è già con lo stesso utente, la sua password viene aggiornata.
addr-save-open-local = Questo indirizzo non è un server: non si può salvare.
addr-name = Nome
addr-key = File della chiave
addr-key-hint = ~/.ssh/id_ed25519
addr-passphrase = Passphrase della chiave
srv-disconnect = Chiudi connessione
srv-edit = Modifica…
# Sotto il campo delle finestre che chiedono una password (un PDF, i server salvati): quanto dura.
password-note = EyeCanSee la ricorda solo finché non lo chiudi.
vault-unlock-title = Server salvati
vault-unlock-text = Sono cifrati con la password principale. Scrivila per usarli.
vault-unlock = Sblocca
vault-unlock-row = Sblocca i server salvati…
vault-wrong = Password sbagliata.
vault-unreadable = Il file dei server non si legge: { $detail }
vault-no-random = il sistema non ha dato numeri casuali
vault-encrypt-failed = cifratura non riuscita
vault-damaged-header = è rovinato
vault-not-vault = non è un file cifrato di EyeCanSee
vault-on = 🔒 Password principale attiva: l'elenco dei server è cifrato.
vault-on-hint = Ogni modifica viene scritta subito, cifrata. EyeCanSee chiede la password una volta per finestra, al primo server che apri, e la ricorda finché la finestra resta aperta.
vault-off = Nessuna password principale: password e passphrase sono salvate in chiaro.
vault-off-hint =
    Chiunque possa leggere i tuoi file può leggere anche queste password.
    Imposta una password principale per cifrare l'elenco dei server.
vault-set = Imposta una password principale…
vault-change = Cambia la password principale…
vault-remove = Togli la password principale…
vault-remove-warning = Senza la password principale il file dei server torna in chiaro: chiunque possa leggere i tuoi file può leggere anche password e passphrase.
vault-remove-yes = Toglila e salva in chiaro
vault-new = Nuova password principale
vault-again = Scrivila di nuovo
vault-strength-0 = Molto debole
vault-strength-1 = Debole
vault-strength-2 = Discreta
vault-strength-3 = Forte
vault-strength-4 = Molto forte
vault-too-weak = Non abbastanza forte: usa una password più lunga, per esempio più parole senza legame tra loro.
vault-different = Le due password sono diverse.
vault-forget = Se la dimentichi, i server salvati non si recuperano: conservala in un gestore di password.
vault-save = Salva la password principale
vault-rewritten-text = Il file cifrato dei server salvati non c'era più. EyeCanSee lo ha scritto di nuovo, cifrato con la stessa password principale, con i server che questa finestra ricordava.
vault-plain-warning =
    Le password e le passphrase dei tuoi server sono scritte **in chiaro**, cioè leggibili, nel file dei server.

    { "**" }Chiunque possa leggere i tuoi file può leggere anche queste password.**

    Per proteggerle imposta una **password principale**: si trova in alto, in File > Gestione server…

    Questo avviso compare una volta sola.
srv-title = Gestione server
srv-new = Nuovo server
srv-connect = Salva e connetti
srv-save = Salva
srv-master-first = Prima salva o annulla la nuova password principale.
srv-delete = Elimina
srv-close = Chiudi
srv-empty = Nessun server salvato: compila i campi e premi Salva.
srv-file = Salvati in { $path }, password in chiaro.
srv-file-vault = Salvati cifrati in { $path }.
srv-delete-ask = Eliminare "{ $name }" dai server salvati?
srv-save-failed = Impossibile salvare i server.
    { $detail }
srv-locked = I server salvati sono bloccati: sbloccali con la password principale.
srv-read-back = Il file dei server non è stato scritto bene: riprova.
srv-unreadable = Il file dei server non si legge: non è stato scritto niente al suo posto.
# Gestione server e pannello, quando servers.json c'è ma non si legge.
srv-unreadable-list = Il file dei server non si legge: resta com'è. Correggilo o spostalo, poi riapri questa finestra.
srv-unreadable-row = Il file dei server non si legge…
kiod-ask = KDE tiene occupato il telefono con il suo servizio kiod, quello che Dolphin usa per i telefoni.

    Per aprire il telefono, EyeCanSee deve chiudere quel servizio.
    KDE lo riavvia da solo, ma **dimentica le password delle cartelle di rete** (Samba, SFTP…) aperte in Dolphin e le chiederà di nuovo al prossimo accesso.

    Questo **non dipende da EyeCanSee**: KDE tiene i telefoni e quelle password nello stesso servizio, e non permette di liberare solo il telefono.

    Premi **Libera il telefono** per continuare.
kiod-ok = Libera il telefono
kiod-ask-flatpak =
    Il telefono è occupato da un servizio di KDE, ed EyeCanSee in versione Flatpak non può liberarlo da solo.

    Chiudi Dolphin e premi **Libera il telefono**: EyeCanSee chiude quel servizio, che KDE riavvia quando serve.

    - Si perdono le password non salvate delle cartelle di rete.
    - Le copie in corso in Dolphin si interrompono, ma si riprendono con Riprova.
kiod-free = Libera il telefono

# Trova duplicati
menu-duplicates = Trova duplicati…
dup-ask = Cercare i file identici in **{ $folder }**?

    Identici vuol dire lo stesso contenuto, anche con un altro nome.
dup-sub = Anche nelle sottocartelle
dup-phone = Sul telefono ci vuole tempo: ogni file che potrebbe essere una copia viene letto per intero.
dup-search = Cerca
dup-searching = Ricerca dei file identici…
dup-progress = Esaminati { $n } file su { $m }, { $size } letti
dup-title = Duplicati in { $folder }
dup-order = Ordine
dup-by-date = Data, dalla più vecchia
dup-by-name = Nome più corto
dup-by-path = Percorso
dup-keep-first = Tieni la prima
dup-keep-last = Tieni l'ultima
dup-keep-all = Tienile tutte
dup-group = { $n } copie identiche, { $size } ciascuna
dup-stays = Resta
dup-mark = Elimina questa copia
dup-last-one = Almeno una copia resta
dup-view = Apri nel visore
dup-summary = Gruppi: { $groups }. Copie da eliminare: { $n }, spazio liberato { $size }.
dup-checking = Controllo che i file non siano cambiati…
dup-closed-checking = La pagina è stata chiusa durante il controllo: non è stato eliminato niente.
dup-delete = Elimina le copie segnate…
dup-none = Nessun duplicato in questa cartella.
# Su un server FTP che non distingue un collegamento a una cartella da una cartella.
dup-left-out = { $n ->
    [one] 1 sottocartella è rimasta fuori dalla ricerca: non si riesce a capire se è una cartella o un collegamento a una cartella.
   *[other] { $n } sottocartelle sono rimaste fuori dalla ricerca: non si riesce a capire se sono cartelle o collegamenti a cartelle.
} Attraverso un collegamento lo stesso file comparirebbe due volte.
# Su un server FTP che mostra un collegamento a un file come se fosse il file.
dup-untold = { $n ->
    [one] 1 file non è proposto come copia: non si riesce a capire se è una copia o un collegamento a un altro file.
   *[other] { $n } file non sono proposti come copie: non si riesce a capire se sono copie o collegamenti a un altro file.
} Eliminando il file a cui porta un collegamento, si perderebbe l'unico file vero.
dup-changed = { $n ->
    [one] 1 gruppo lasciato com'è
   *[other] { $n } gruppi lasciati come sono
}: un file è cambiato o non c'è più dopo la ricerca. Cerca di nuovo i duplicati.
menu-batch = Converti…
menu-batch-about = Tutti i file selezionati nella griglia, insieme, così come sono sul disco: stesso formato e stesse regolazioni per tutti, ognuno col suo nome. Serve anche per ridimensionare, e vale anche per video e disegni.
menu-save-copy-about = Una sola immagine, quella aperta o selezionata, così come la vedi: con le rotazioni non salvate e il lavoro dell'editor; di un video, il fotogramma mostrato. Scegli tu nome, formato e cartella, con l'anteprima.
menu-print-about = L'immagine aperta nel visore, o le immagini selezionate nella griglia, così come le vedi: con la rotazione mostrata. Ogni immagine o pagina va su un foglio a parte. Prima scegli come vanno sul foglio e quali stampare, poi stampante, carta e copie nella finestra di stampa del sistema.
menu-print-about-pdf = L'immagine o il documento PDF aperto nel visore, o le immagini e i documenti PDF selezionati nella griglia, così come li vedi: con la rotazione mostrata. Ogni immagine o pagina va su un foglio a parte. Prima scegli come vanno sul foglio e quali stampare, poi stampante, carta e copie nella finestra di stampa del sistema.
menu-resize = Ridimensiona
menu-resize-custom = Personalizzata…
batch-title-resize = Ridimensiona
batch-title-resize-stopped = Ridimensionamento interrotto
batch-working-resize = Ridimensionamento in corso
batch-start-resize = Ridimensiona
batch-title-copy-meta = Copia con i metadati
batch-start-copy = Copia
batch-working-copy = Copia in corso
# In the name of the file of each page of a TIFF: "scan (pagina 3).jpg".
batch-page = pagina
batch-tag-rotated = ruotata
batch-tag-flipped = riflessa
preset-small = Piccola
preset-medium = Media
preset-large = Grande
preset-half = Metà
preset-desc-percent = { $a }%
preset-desc-fit = entro { $a } × { $b } px
preset-desc-long = lato lungo { $a } px
preset-desc-short = lato corto { $a } px
preset-desc-width = larghezza { $a } px
preset-desc-height = altezza { $a } px
preset-desc-crop = esattamente { $a } × { $b } px, tagliata
preset-desc-stretch = esattamente { $a } × { $b } px, deformata
menu-export-drawings = Esporta disegno…
menu-partial = * Solo su una parte dei file selezionati
menu-partial-hint = Le voci con * lavorano solo sui file dei tipi per cui sono fatte (per esempio Converti… su foto e video); gli altri file selezionati vengono esclusi.
menu-copy-meta = Copia con i metadati…
menu-strip-audio = Copia senza audio…
menu-extract-audio = Salva l'audio in un file…
batch-title = Converti
# Converti fermato perché il telefono è stato scollegato o non risponde, come transfer-copy-stopped.
batch-title-stopped = Conversione interrotta
batch-title-strip = Copia senza audio
batch-title-extract = Salva l'audio in un file
batch-strip-hint = Crea un video nuovo, uguale all'originale ma senza audio, nello stesso formato. L'originale non viene toccato. Immagini, sottotitoli, capitoli e metadati vengono copiati così come sono, senza perdere qualità.
batch-extract-hint = Salva l'audio del video in un file a parte. Il video non viene toccato. Ogni traccia audio viene copiata così com'è in un file suo, senza perdere qualità e con i metadati; il tipo di file dipende dall'audio (AAC diventa .m4a, Opus .opus, MP3 .mp3, FLAC .flac). Per un altro formato usa Converti…
batch-audio-not-ready = FFmpeg non è ancora pronto.
batch-images = { $n ->
    [one] **1 file** in **{ $folder }**.
   *[other] **{ $n } file** in **{ $folder }**.
}
batch-same-format = Uguale all'originale
batch-same-format-hint = Ogni immagine resta nel suo formato (un JPEG resta JPEG, con la qualità che aveva). I formati che EyeCanSee non sa scrivere (HEIC, RAW…) vengono esclusi.
batch-ultra-hdr-lost = Se tra le foto ce ne sono in Ultra HDR, in questo formato perdono l'HDR: solo JPEG lo tiene.
# In PDF, con più di un'immagine (#22): tutte in un file, e il campo del suo nome.
batch-one-pdf = Tutte in un solo PDF
batch-one-pdf-name = Nome del PDF
batch-size = Dimensioni
batch-size-same = Invariate
batch-size-percent = Percentuale dell'originale
batch-size-fit = Entro
batch-pixels = pixel (proporzioni mantenute)
batch-px = pixel
batch-size-long = Lato lungo
batch-size-short = Lato corto
batch-size-width = Larghezza
batch-size-height = Altezza
batch-size-crop = Misura esatta, tagliata al centro
batch-size-stretch = Misura esatta, deformata
batch-size-images-only = Solo per le immagini: non si può scegliere se tra i file selezionati ci sono dei video.
batch-enlarge = Ingrandisci anche i file più piccoli
batch-filter = Filtro
batch-filter-lanczos = Lanczos (il più nitido)
batch-filter-catmull = Catmull-Rom (nitido)
batch-filter-gaussian = Gaussiano (morbido)
batch-filter-bilinear = Bilineare (veloce)
batch-filter-nearest = Pixel più vicino (pixel art)
batch-where = Dove
batch-same-folder = Accanto agli originali
batch-subfolder = Nella sottocartella
batch-subfolder-name = convertite
batch-keep = Gli originali non vengono toccati. Un nome già presente prende " (2)".
batch-nothing = Scegli un altro formato, altre dimensioni o una rotazione: senza cambiare niente, le immagini perderebbero solo qualità.
batch-bad-folder = Scrivi il nome della sottocartella (senza / né \).
batch-start = Converti
batch-working = Conversione in corso
batch-counts = { $n } di { $total } file
batch-stopping = Mi fermo…
batch-left-out-kind = { $n ->
    [one] 1 file selezionato è escluso: questa voce non lavora su quel tipo di file.
   *[other] { $n } file selezionati sono esclusi: questa voce non lavora su quei tipi di file.
}
summary-saved = { $n ->
    [one] 1 file salvato in **{ $folder }**.
   *[other] { $n } file salvati in **{ $folder }**.
}
# Tutte le immagini in un solo PDF (#22).
summary-pdf = { $n ->
    [one] 1 immagine nel PDF **{ $name }**, salvato in **{ $folder }**.
   *[other] { $n } immagini nel PDF **{ $name }**, salvato in **{ $folder }**.
}
# Lo stesso con più pagine che immagini: un TIFF a più pagine le mette tutte.
summary-pdf-pages = { $n ->
    [one] 1 immagine nel PDF **{ $name }** ({ $pages } pagine), salvato in **{ $folder }**.
   *[other] { $n } immagini nel PDF **{ $name }** ({ $pages } pagine), salvato in **{ $folder }**.
}
summary-pages = { $n ->
    [one] 1 pagina salvata in un file suo.
   *[other] { $n } pagine salvate, ognuna in un file suo.
}
summary-pages-left-out = { $n ->
    [one] 1 pagina esclusa.
   *[other] { $n } pagine escluse.
}
summary-not-done = { $n ->
    [one] 1 file non fatto: il lavoro è stato fermato.
   *[other] { $n } file non fatti: il lavoro è stato fermato.
}
summary-nothing = Nessun file è stato salvato.
summary-took = { $n ->
    [one] Ci è voluto { $time }.
   *[other] Ci sono voluti { $time }.
}
summary-took-moment = Ci è voluto meno di un secondo.
summary-sizes = Peso dei file: { $before } prima, { $after } dopo ({ $percent }%).
summary-kind = { $n ->
    [one] 1 file di un tipo su cui questa voce non lavora
   *[other] { $n } file di un tipo su cui questa voce non lavora
}
summary-format = { $n ->
    [one] 1 file in un formato che EyeCanSee non sa scrivere; scegli un altro formato
   *[other] { $n } file in un formato che EyeCanSee non sa scrivere; scegli un altro formato
}
summary-format-preset = { $n ->
    [one] 1 file in un formato che EyeCanSee non sa scrivere; Ridimensiona > Personalizzata… può salvarlo in un altro
   *[other] { $n } file in un formato che EyeCanSee non sa scrivere; Ridimensiona > Personalizzata… può salvarli in un altro
}
summary-same-size = { $n ->
    [one] 1 file già di questa misura, o più piccolo e non ingrandito
   *[other] { $n } file già di questa misura, o più piccoli e non ingranditi
}
summary-inside = { $n ->
    [one] 1 file animato, che nel file nuovo avrebbe solo la prima immagine
   *[other] { $n } file animati, che nei file nuovi avrebbero solo la prima immagine
}
summary-no-ffmpeg = { $n ->
    [one] 1 video o file audio, e manca FFmpeg
   *[other] { $n } video o file audio, e manca FFmpeg
}
summary-not-autocad = { $n ->
    [one] 1 disegno che non è un disegno AutoCAD (DWG o DXF)
   *[other] { $n } disegni che non sono disegni AutoCAD (DWG o DXF)
}
summary-would-lose = { $n ->
    [one] 1 disegno che nell'altro formato perderebbe una parte
   *[other] { $n } disegni che nell'altro formato perderebbero una parte
}
summary-too-large = { $n ->
    [one] 1 immagine troppo grande per la memoria di questo computer, esclusa
   *[other] { $n } immagini troppo grandi per la memoria di questo computer, escluse
}
summary-meta-left-out = { $n ->
    [one] 1 file salvato senza una parte dei suoi metadati, perché sono troppo grandi per un file JPEG.
   *[other] { $n } file salvati senza una parte dei loro metadati, perché sono troppo grandi per un file JPEG.
}
summary-meta-group = { $n ->
    [one] 1 file salvato senza i metadati indicati tra parentesi, troppo grandi per un file JPEG
   *[other] { $n } file salvati senza i metadati indicati tra parentesi, troppo grandi per un file JPEG
}
summary-unread-group = { $n ->
    [one] 1 file salvato senza una parte dei metadati, che non si legge
   *[other] { $n } file salvati senza una parte dei metadati, che non si legge
}
summary-cut-group = { $n ->
    [one] 1 file salvato con una parte dell'immagine: all'originale manca la fine
   *[other] { $n } file salvati con una parte dell'immagine: all'originale manca la fine
}
summary-frames-left-out = { $n ->
    [one] 1 disegno salvato con alcune immagini solo come cornice: troppe da disegnare.
   *[other] { $n } disegni salvati con alcune immagini solo come cornice: troppe da disegnare.
}
summary-frames-group = { $n ->
    [one] 1 disegno salvato con alcune immagini solo come cornice
   *[other] { $n } disegni salvati con alcune immagini solo come cornice
}
summary-pages-group = { $n ->
    [one] 1 pagina esclusa, le altre del suo file salvate
   *[other] { $n } pagine escluse, le altre dei loro file salvate
}
summary-errors = { $n ->
    [one] 1 errore
   *[other] { $n } errori
}
summary-no-preview = { $n ->
    [one] 1 copia salvata senza l'anteprima fatta dalla fotocamera (la sua miniatura sarà un fotogramma del video)
   *[other] { $n } copie salvate senza l'anteprima fatta dalla fotocamera (le loro miniature saranno fotogrammi dei video)
}
summary-no-audio-tracks = { $n ->
    [one] 1 video salvato senza le tracce audio che FFmpeg non sa leggere
   *[other] { $n } video salvati senza le tracce audio che FFmpeg non sa leggere
}
summary-no-subtitles = { $n ->
    [one] 1 video salvato senza i sottotitoli che il formato scelto non può contenere (in MKV passano)
   *[other] { $n } video salvati senza i sottotitoli che il formato scelto non può contenere (in MKV passano)
}
summary-no-subtitles-not-mkv = { $n ->
    [one] 1 video salvato senza i sottotitoli che il formato scelto non può contenere
   *[other] { $n } video salvati senza i sottotitoli che il formato scelto non può contenere
}
summary-no-data-tracks = { $n ->
    [one] 1 video salvato senza le tracce di dati della fotocamera, che il formato scelto non può contenere (in MP4 e MOV passano)
   *[other] { $n } video salvati senza le tracce di dati della fotocamera, che il formato scelto non può contenere (in MP4 e MOV passano)
}
summary-data-tracks-not-written = { $n ->
    [one] 1 video salvato senza le tracce di dati della fotocamera, che non si sono potute scrivere
   *[other] { $n } video salvati senza le tracce di dati della fotocamera, che non si sono potute scrivere
}
summary-open-folder = Apri la cartella
summary-open-covered = Chiudi prima la pagina aperta sopra le miniature.
drawing-title = Esporta disegno
drawing-start = Esporta
drawing-side = Lato lungo
drawing-pixels = pixel
drawing-side-hint = Il disegno viene ridisegnato a questa misura, quindi resta nitido anche grande.
drawing-svg-hint = Un disegno che resta nitido a ogni ingrandimento, che si apre nei browser e nei programmi di grafica. Livelli e blocchi non vengono conservati.
drawing-cad-hint = Tutto il disegno nell'altro formato AutoCAD, nella versione in cui era salvato: livelli, blocchi, layout e stili. Ogni file viene riletto e confrontato con l'originale: un file che perderebbe qualcosa non viene salvato, e il riepilogo lo dice.
batch-skip-format = { $detail }: EyeCanSee non sa scrivere il suo formato; scegli un altro formato.
batch-skip-same-size = { $detail }: ha già questa misura, o è più piccola e non viene ingrandita; nessuna copia.
batch-skip-too-large = { $detail }: chiederebbe più di metà della memoria di questo computer; esclusa.
# $size: "65535 × 65535", quella chiesta.
batch-skip-copy-too-large = { $name }: la copia sarebbe di { $size } pixel, più del massimo di circa 537 milioni; esclusa.
batch-skip-inside = { $detail }: animata; il file nuovo avrebbe solo la prima immagine.
# Pages of a TIFF; $detail: the page, "scan (pagina 3).tif".
batch-page-not-made = { $detail } non si può convertire: il nuovo TIFF non è stato creato, perché gli mancherebbe questa pagina.
# $detail: the file.
batch-pages-cut = { $detail }: il file è incompleto o danneggiato e non si riescono a leggere tutte le pagine. Il nuovo TIFF non è stato creato.
batch-pages-cut-some = { $detail }: il file è incompleto o danneggiato. Sono state salvate solo le pagine che si riescono a leggere.
batch-pages-not-joined = { $detail }: le sue pagine non si possono riunire in un nuovo TIFF.
# Le stesse due per un PDF (#22). $detail: la pagina, o il file.
batch-page-not-in-pdf = { $detail } non si riesce a leggere, quindi il suo file non è stato messo in un PDF: mancherebbe una pagina.
batch-pages-cut-pdf = { $detail }: il file è incompleto o danneggiato e non si riescono a leggere tutte le pagine. Nessuna è stata messa in un PDF.
# Il PDF unico di tutte le immagini non è stato creato (#22). $detail: il suo nome; nell'ultima, il perché.
batch-pdf-too-large = Il PDF **{ $detail }** non è stato creato: sarebbe più grande di 1 GB. Scegli meno immagini, dimensioni più piccole o una qualità più bassa.
batch-pdf-nothing = Il PDF **{ $detail }** non è stato creato: non è stato possibile metterci nessuna immagine.
batch-pdf-not-made = Il PDF non è stato creato. { $detail }
batch-failed = { $detail }
batch-failed-other = errore imprevisto
batch-failed-unreadable = il file è rovinato o non si legge
# L'FFmpeg di una conversione che è finito con un errore senza scrivere niente (un crash, o fermato
# da fuori); $code è il suo codice di uscita, "none" quando non ce l'ha.
ffmpeg-stopped-silent = { $code ->
    [none] FFmpeg si è fermato senza dire perché.
   *[other] FFmpeg si è fermato senza dire perché (codice { $code }).
}
batch-turn = Rotazione e riflessioni
batch-turn-none = Nessuna rotazione
batch-turn-cw = 90° in senso orario
batch-turn-180 = 180°
batch-turn-ccw = 90° in senso antiorario
batch-turn-order = Prima le riflessioni, poi la rotazione.
batch-format-options = Opzioni { $format }
batch-other = In un'altra cartella, anche su un altro dispositivo
batch-browse = Sfoglia…
batch-other-hint = Una cartella di questo computer, oppure un indirizzo come nella barra degli indirizzi (mtp://…, sftp://…). Deve esistere.
pick-title = Scegli la cartella
pick-use = Usa questa cartella
pick-home = Cartella home
pick-up = Cartella superiore
pick-empty = Nessuna sottocartella
batch-no-dest = Scegli l'altra cartella.
batch-not-folder = { $detail } è un file, non una cartella.
menu-slideshow = Carosello
opt-tab-slideshow = Carosello
opt-tab-video = Video
opt-tab-editor = Editor
opt-tab-resize = Ridimensiona
opt-resize-intro = Le misure di Ridimensiona, nel menu del clic destro sulle miniature e in Strumenti. Ognuna crea delle copie accanto agli originali, nel loro formato e con i loro metadati, con la misura nel nome ("foto (1920 px).jpg").
opt-resize-name = Nome
opt-resize-remove = Togli
opt-resize-add = Aggiungi
opt-resize-reset = Rimetti quelle di partenza
opt-edit-after = Dopo il salvataggio:
opt-edit-after-stay = Resta nell'editor
opt-edit-after-back = Torna dov'eri (miniature o visore)
opt-edit-after-grid = Torna alle miniature
opt-edit-after-hint = Vale dopo ogni salvataggio dall'editor (Salva copia, Aggiorna copia, Sovrascrivi l'originale…). L'editor può restare aperto, per continuare a modificare. Oppure si chiude appena il file è scritto: torni dove l'avevi aperto, o sempre alle miniature, con l'immagine salvata selezionata o mostrata.
opt-edit-main = Pulsante principale di salvataggio (anche Ctrl + S):
opt-edit-main-overwrite = Sovrascrivi l'originale
opt-edit-main-hint = Il comando non scelto resta nel menu della freccia accanto al pulsante. Dove l'originale non si può sovrascrivere (un'immagine nuova, HEIC, RAW…) il pulsante principale è Salva copia.
opt-engine = Motore video (libmpv) e FFmpeg da usare
opt-engine-hint = I video li riproduce il motore video (libmpv) e li converte FFmpeg. Il motore e FFmpeg possono essere quelli già presenti sul computer oppure quelli che EyeCanSee scarica una volta sola. Automatica sceglie da sola: usa quelli del computer se sono abbastanza recenti (libmpv 1.109, FFmpeg 4.3) e leggono i video dei telefoni (H.264 e HEVC), altrimenti quelli scaricati. Per FFmpeg sceglie quello scaricato anche quando fa lavorare di più la scheda video.
opt-engine-system-recent = Automatica: il migliore per questo computer
opt-engine-system = Sempre di sistema, qualunque versione sia
opt-engine-downloaded = Sempre quello scaricato
opt-engine-restart = Le modifiche valgono dal prossimo avvio di EyeCanSee.
opt-engine-mpv = Motore video adesso: { $what }
opt-engine-ffmpeg = FFmpeg adesso: { $what }
engine-system = di sistema, { $version }
engine-downloaded = quello scaricato, { $version }
engine-missing = non trovato; EyeCanSee propone di scaricarlo quando un video ne ha bisogno
engine-too-old = quello di sistema è troppo vecchio ({ $found }, serve almeno { $required }); EyeCanSee propone di scaricarne uno quando un video ne ha bisogno
engine-lacks = quello di sistema ({ $found }) non sa leggere { $missing }, che i telefoni usano per registrare; EyeCanSee propone di scaricarne uno quando un video ne ha bisogno
engine-system-only = non trovato, e nelle Opzioni hai scelto solo quello di sistema
opt-show-secs = Ogni immagine resta per
opt-show-fade = Passaggio tra le immagini
opt-show-loop = Ricomincia dopo l'ultima immagine
fade-none = Nessuno (stacco netto)
fade-cross = Dissolvenza incrociata
fade-black = Dissolvenza al nero
fade-slide = Scorrimento
fade-zoom = Zoom e dissolvenza
show-hint = Esc, doppio clic: esci | Spazio: pausa | ← →, Pag↑, Pag↓: immagine precedente e successiva
show-paused = In pausa (Spazio per continuare)
show-skipped = File saltato: { $name } (non si apre)
show-none-readable = Carosello fermato: nessuno dei suoi file si apre.
menu-new-folder = Nuova cartella…
menu-new-folder-in = Nuova cartella qui dentro…
key-new-folder = Ctrl + Maiusc + N
key-batch = Ctrl + B
key-duplicates = Ctrl + D
key-bookmarks = Ctrl + Maiusc + D
menu-bookmarks = Segnalibri
bm-title = Segnalibri
bm-empty = Ancora nessun segnalibro.
bm-empty-configure = Ancora nessun segnalibro: apri una cartella e fai clic sulla stella accanto alla barra degli indirizzi.
bm-add-folder = + Aggiungi la cartella corrente
bm-add-image = + Aggiungi questa immagine
bm-already = È già tra i segnalibri.
bm-one-only = I segnalibri si aggiungono una cartella alla volta.
bm-star-folder = Aggiungi questa cartella ai segnalibri
bm-star-image = Aggiungi questa immagine ai segnalibri
bm-configure = Configura…
bm-added = "{ $name }" aggiunto ai segnalibri.
bm-removed = "{ $name }" tolto dai segnalibri.
bm-name-hint = Nome
bm-edit = Cambia nome e indirizzo
bm-address = Indirizzo
bm-done = Fatto
bm-up = Sposta su
bm-down = Sposta giù
bm-remove = Togli dai segnalibri
bm-file = Salvati in { $path }.
bm-missing-place = **{ $name }** non si apre: **{ $address }** non esiste più, oppure è su un disco non collegato.

    Il segnalibro resta: collega il disco e riprova, oppure togli il segnalibro in **Segnalibri > Configura…**.
bm-missing-phone = **{ $name }** non si apre: il telefono non è collegato (**{ $address }**).

    Il segnalibro resta: collega il telefono, scegli "Trasferimento file" sul telefono e riprova, oppure togli il segnalibro in **Segnalibri > Configura…**.
tb-more = Altre operazioni
tb-off-nothing = Seleziona prima un file o una cartella.
tb-off-viewer = Non nel visore: torna alla griglia.
tb-off-paste = Niente da incollare: prima Copia o Taglia.
tb-off-paste-here = Qui non si può incollare (cestino, elenco delle memorie di un telefono, o una copia è già in corso).
tb-off-folder = Qui non si può creare una cartella (cestino, elenco delle memorie di un telefono).
tb-off-no-picture = Seleziona prima una o più immagini.
tb-off-save = Niente da salvare: prima ruota l'immagine nel visore.
tb-off-one-picture = Seleziona prima una sola immagine.
tb-off-busy = Un altro lavoro è già in corso: aspetta che finisca.
tb-off-batch = Seleziona prima immagini, video o file audio.
tb-off-no-folder = Apri prima una cartella.
off-no-picture = Nessuna immagine tra i file selezionati.
off-no-video = Nessun video tra i file selezionati.
off-no-model = Nessun modello 3D tra i file selezionati.
off-no-drawing = Nessun disegno CAD tra i file selezionati.
off-no-played = Nessuna immagine o video tra i file selezionati.
off-no-converted = Nessuna immagine, video o file audio tra i file selezionati.
off-copy-meta-no-video = Serve per i video: le foto hanno già i loro metadati dentro il file.
off-no-kind = Nessuno dei file selezionati è di un tipo su cui questa voce lavora.
off-edit-picture = Modifica immagine e Ruota e ritaglia lavorano solo sulle immagini.
off-edit-video = I video si ruotano con Ruota di 90° e Ruota di 180°, non nell'editor: Modifica immagine e Ruota e ritaglia lavorano solo sulle immagini.
off-video-no-rotation = Solo i video MP4, MOV, MKV e WebM si ruotano così: gli altri si ruotano con Converti…
off-video-convert = I video AVI, MPEG e gli altri che non conservano la rotazione si riflettono e si ruotano con Converti…
off-no-turned = Seleziona prima una o più immagini o video.
off-turn-kind = Si ruotano solo immagini e video.
off-flip-kind = Si riflettono solo le immagini.
skip-not-picture = { $detail }: non è un'immagine.
skip-not-video = { $detail }: non è un video.
skip-not-drawing = { $detail }: non è un disegno CAD.
skip-not-played = { $detail }: non è né un'immagine né un video.
skip-not-converted = { $detail }: non è un'immagine, un video o un file audio.
skip-folder = { $detail }: è una cartella.
tb-off-trash = Non nel cestino.
off-empty = Questa cartella è vuota.
off-top = Questa è già la cartella più in alto.
off-not-viewer = Solo nel visore.
off-copy-image-audio = Un file audio non ha un'immagine da copiare.
off-copy-image-busy = Aspetta: l'immagine di prima è ancora in preparazione.
off-copy-frame-wait = Il fotogramma si può copiare quando il video si è aperto nel visore.
off-copy-image-pdf = Sui PDF no: seleziona il testo e copialo con Ctrl + C.
off-save-as-pdf = Salva come… non lavora sui PDF.
off-no-show = Nessuna immagine o video in questa cartella.
off-no-file = Seleziona prima uno o più file.
off-save-model = Un modello 3D non si salva sopra il suo file. Usa Salva come… per farne un'immagine, o Esporta come modello 3D… per una copia in un altro formato 3D.
off-save-drawing = Un disegno CAD non si salva sopra il suo file. Usa Salva come… per un'immagine del layout mostrato, o Esporta disegno… per una copia come immagine, SVG, DWG o DXF.
off-save-played = Niente da salvare: prima ruota il video; i file audio non si modificano nel visore.
off-save-as-played = Salva come… è per le immagini e per i fotogrammi dei video: i file audio si convertono con Converti… nella griglia.
off-save-frame-wait = Il fotogramma si può salvare quando il video si è aperto nel visore.
off-undo-remote = Non si può annullare: l'ultima copia o l'ultimo spostamento riguardava un telefono o un server.
off-undo-busy = Aspetta la fine della copia, dello spostamento o dell'annullamento in corso.
off-clip-empty = Niente da togliere: prima Copia o Taglia.
off-clip-none-chosen = Nessuno dei file selezionati è stato copiato o tagliato.
off-trash-clip = Gli elementi del cestino non si tagliano né si copiano: prima ripristinali.
off-trash-rename = Gli elementi del cestino non si rinominano: prima ripristinali.
off-trash-change = Un file del cestino non si modifica né si salva: prima ripristinalo.
off-restore = Seleziona prima un elemento del cestino.
new-folder-title = Nuova cartella
new-folder-ok = Crea
new-folder-name = Nuova cartella

batch-video = Video
batch-video-container = Formato del file
batch-video-codec = Codifica
batch-video-copy = Uguale all'originale (senza ricodifica)
batch-video-encoder = Codificatore
batch-video-hw-note = In verde: lavora la scheda video, molto più veloce e senza appesantire il computer.
batch-video-unavailable = { $codec } (nessun codificatore su questo computer)
batch-video-none = Su questo computer questa codifica non si può usare.
batch-video-quality = Qualità:
batch-video-high = Alta
batch-video-medium = Media
batch-video-small = File piccolo
batch-video-audio = Mantieni l'audio
batch-video-meta = Mantieni i metadati (data, posizione, fotocamera)
batch-video-checking = Controllo quali codificatori funzionano su questo computer…
batch-video-need-ffmpeg = Per convertire i video serve FFmpeg, da scaricare una volta sola: { $size }.
batch-video-download = Scarica FFmpeg ({ $size })
batch-video-update = Aggiorna FFmpeg ({ $size })
batch-video-better-ffmpeg = Qui l'FFmpeg di sistema lascia al processore una parte del lavoro della scheda video. Quello che scarica EyeCanSee ({ $size }) lo lascia alla scheda.
batch-video-old-ffmpeg = L'FFmpeg di questo computer è troppo vecchio: { $found }, mentre a EyeCanSee serve almeno { $required }. EyeCanSee può scaricare il suo, una volta sola ({ $size }).
batch-video-lacks-ffmpeg = L'FFmpeg di questo computer ({ $found }) non sa leggere { $missing }, che i telefoni usano per registrare. EyeCanSee può scaricare il suo, che sa farlo, una volta sola ({ $size }).
ffmpeg-ask-title = Serve FFmpeg
turn-video-need-ffmpeg = Un video ruotato lo salva FFmpeg, che EyeCanSee qui non ha ancora.
    Si scarica una volta sola ({ $size }); poi il salvataggio prosegue.
turn-video-old-ffmpeg = L'FFmpeg di questo computer è **troppo vecchio** per salvare la rotazione di un video **MKV** o **WebM**.
    EyeCanSee può **scaricare il suo**, una volta sola ({ $size }); poi il salvataggio prosegue.
heic-need-ffmpeg = Una foto in HEIC la salva FFmpeg, che EyeCanSee qui non ha ancora.
    Si scarica una volta sola ({ $size }); poi premi di nuovo **Salva** o **Converti**.
batch-video-system-only = FFmpeg su questo computer non c'è, e nelle Opzioni hai scelto di usare solo quello di sistema.
    Installalo, oppure cambia la scelta in Strumenti > Opzioni… > Video.
batch-video-not-ready = Scegli come convertire i video.
batch-skip-video = { $detail }: è un video e manca FFmpeg.
batch-skip-audio = { $detail }: è un file audio e manca FFmpeg.
batch-sound = File audio
batch-sound-format = Formato
batch-sound-keeps-cover = I tag (titolo, artista, album…) e la copertina restano.
batch-sound-keeps-tags = I tag (titolo, artista, album…) restano; questo formato non ha posto per la copertina.
batch-sound-not-ready = Scegli come convertire i file audio.
drawing-skip-not-autocad = { $detail }: non è un disegno AutoCAD (DWG o DXF), quindi non si può salvare come tale.
drawing-skip-would-lose = { $detail }: nell'altro formato una parte del disegno andrebbe persa, quindi non è stato salvato.
# What a drawing would lose in the other format, in brackets after its name (`cad_convert::said`).
drawing-lost-totals = { $before } → { $after } elementi, { $layouts_before } → { $layouts_after } layout
drawing-lost-layout = layout { $name }: { $before } → { $after } elementi
drawing-lost-layers = { $n ->
    [one] livello { $names }
   *[other] livelli { $names }
}
batch-no-audio = { $detail }: il video non ha audio.

video-codec-h264 = Si apre ovunque: telefoni, TV, browser, computer vecchi. File più grandi di HEVC e AV1.
video-codec-hevc = Circa metà del peso di H.264 a parità di qualità; si apre su telefoni, TV e computer recenti.
video-codec-av1 = I file più piccoli, senza royalty; si apre su browser, telefoni e TV recenti, non sui dispositivi vecchi.
video-codec-vp9 = Senza royalty, per il web (lo usa YouTube); più piccolo di H.264, un po' più grande di AV1.
video-codec-vp8 = Formato web vecchio: solo per i browser vecchi.
video-codec-mpeg4 = Formato vecchio (epoca DivX, Xvid): solo per lettori vecchi. File grandi.
video-codec-prores = Per i programmi di montaggio (Final Cut, DaVinci Resolve): qualità massima, file molto grandi.
video-codec-copy = Video e audio copiati così come sono, in pochi secondi e senza perdere qualità; i metadati vengono scritti (anche la posizione delle dashcam). Qui non si può ruotare né ridimensionare.
video-codec-gif = Immagine animata: niente audio, 256 colori, file molto grandi. Solo per spezzoni brevi.
video-enc-nvenc = Scheda video NVIDIA: molto veloce e non appesantisce il computer; file un po' più grandi che con il processore a parità di qualità.
video-enc-qsv = Grafica Intel (Quick Sync): veloce e non appesantisce il computer; file un po' più grandi che con il processore.
video-enc-amf = Scheda video AMD: veloce e non appesantisce il computer; file un po' più grandi che con il processore.
video-enc-mf = Il codificatore di Windows, sulla scheda video quando può: veloce; meno opzioni.
video-enc-vaapi = Scheda video tramite VA-API (Intel, AMD su Linux): veloce e non appesantisce il computer; file un po' più grandi.
video-enc-x264 = Processore (x264): il miglior H.264 per qualità e peso; più lento della scheda video e impegna tutto il processore.
video-enc-x265 = Processore (x265): qualità molto buona e file piccoli; lento, impegna tutto il processore.
video-enc-svtav1 = Processore (SVT-AV1): file piccoli a buona velocità; il miglior AV1 per quasi tutti gli usi.
video-enc-aom = Processore (libaom, l'AV1 di riferimento): i file più piccoli, ma molto lento.
video-enc-rav1e = Processore (rav1e): AV1, più lento di SVT-AV1.
video-enc-vpx = Processore (libvpx): buona qualità, lento.
video-enc-openh264 = Processore (OpenH264, di Cisco): H.264 semplice, file più grandi di x264. Su alcuni Linux è l'unico H.264 che c'è.
video-enc-plain = Processore (codificatore interno di FFmpeg).
frames-frame = Fotogramma { $n } / { $total }
frames-page = Pagina { $n } / { $total }
frames-page-prev = Pagina precedente (Pag↑)
frames-page-next = Pagina successiva (Pag↓)
status-page-mm = { $w } × { $h } mm
frames-too-large = Troppo grande da riprodurre qui: si vede solo il primo fotogramma
frames-pages-cut = Il file è danneggiato: forse mancano delle pagine
# In place of a page of a TIFF that cannot be read, {$n} its number.
frames-page-broken =
    La pagina { $n } non si può leggere: è danneggiata o scritta in un modo che EyeCanSee non conosce.
    Le altre pagine si aprono con le frecce qui sotto.
motion-play = Riproduci il movimento (Spazio)

## Suggerimenti all'avvio (issue #113)
opt-tips = Mostra un suggerimento all'avvio
opt-tips-hint = Una volta al giorno, all'avvio di EyeCanSee, una finestra mostra una cosa che il programma sa fare, con Indietro e Avanti per vedere le altre.
tip-off = Non mostrare più all'avvio
tip-off-hint = I suggerimenti non compariranno più. Per riaverli: Strumenti > Opzioni… > Generale > Mostra un suggerimento all'avvio.
tip-back = Indietro
tip-next = Avanti
tip-count = Suggerimento { $n } di { $of }
tip-guide = Leggi di più nella guida
tip-welcome-title = Ti diamo il benvenuto in EyeCanSee
tip-welcome-text =
    EyeCanSee mostra le foto, i video, i modelli 3D, i disegni CAD e i documenti PDF di una cartella come miniature, e li apre uno alla volta. Funziona allo stesso modo su questo computer, su dischi e chiavette USB, sui telefoni Android e sui server.

    A sinistra il pannello con dischi, telefoni e server; al centro la cartella in miniature; sotto, le informazioni sul file selezionato. **Avanti** mostra gli altri suggerimenti.
tip-help-title = F1 apre la guida dove sei
tip-help-text =
    Premi **F1** in qualunque momento. La guida si apre sulla pagina di quello che stai facendo: l'editor, un video, un telefono, una finestra. Premi di nuovo **F1** per chiuderla.

    Il campo in alto a sinistra della guida cerca in tutte le pagine.
tip-right-click-title = Clic destro su qualunque cosa
tip-right-click-text =
    Un clic destro su una miniatura, una cartella, uno spazio vuoto della griglia o l'immagine nel visore apre un menu con quello che puoi farci.

    Se una voce è grigia, passaci sopra col puntatore: dice perché non si può usare. Lo fanno anche i pulsanti della barra.
tip-phone-title = Le foto di un telefono Android
tip-phone-text =
    1. Collega il telefono col cavo USB e sbloccalo.
    2. Nella notifica USB del telefono scegli **Trasferimento file**.
    3. Il telefono compare in alto a sinistra, sotto Dispositivi: fai clic.

    Puoi guardare, copiare, convertire ed eliminare foto e video senza altri programmi.
tip-servers-title = Un NAS o un server
tip-servers-text = EyeCanSee apre le cartelle dei server FTP, FTPS e SFTP come quelle del computer. Scrivi l'indirizzo nella barra degli indirizzi, per esempio `sftp://anna@nas.lan/Foto`, oppure salva il server una volta in **File > Gestione server…**: poi si apre con un clic dal pannello a sinistra.
tip-viewer-title = Guardare le foto
tip-viewer-text =
    Doppio clic su una miniatura, oppure **Invio**: la foto riempie la finestra.
    - **→** e **←** passano alla successiva e alla precedente.
    - La rotellina del mouse ingrandisce e rimpicciolisce.
    - **Invio** torna alla griglia; anche un doppio clic, se nelle Opzioni non è impostato per andare a schermo intero.
    - **F11** mostra solo la foto, a tutto schermo.
tip-video-title = Video e audio
tip-video-text =
    I video e i file audio si riproducono nel visore.
    - **Spazio** avvia e mette in pausa.
    - **Ctrl + ←** e **Ctrl + →** vanno indietro e avanti di 5 secondi.
    - **↑** e **↓** cambiano il volume, **M** toglie e rimette l'audio.
tip-editor-title = Disegnare su una foto
tip-editor-text =
    { "**" }Immagine > Modifica immagine…** (**Ctrl + E**) apre l'editor: frecce, testo, forme, evidenziatore, timbri, filtri, ritaglio e rotazione. Ogni aggiunta resta spostabile finché non salvi.

    { "**" }Salva copia** scrive un file nuovo accanto all'originale, che resta com'era.
tip-cover-title = Nascondere una targa o un indirizzo
tip-cover-text =
    Nell'editor scegli **Copertura** (tasto **B**) e trascina sopra ciò che va nascosto. Nel file salvato non resta niente di quello che c'era sotto il riquadro.

    Sfoca e Pixel grossi non bastano per testi o numeri sensibili: si possono ancora leggere o ricostruire.
tip-resize-title = Copie più piccole con un clic
tip-resize-text =
    Seleziona le foto, fai clic destro e scegli **Ridimensiona**: Piccola, Media, Grande o Metà. Le copie vanno accanto agli originali, con i loro metadati e la misura nel nome.

    { "**" }Converti…** (**Ctrl + B**) cambia il formato di molte immagini insieme.
tip-convert-video-title = Convertire i video
tip-convert-video-text = I video passano dalla stessa finestra **Converti…** delle foto: per cambiare formato, rimpicciolirli, ruotarli o fare una GIF di uno spezzone breve. Nel menu del clic destro ci sono anche **Copia senza audio** e **Salva l'audio in un file**. Il lavoro lo fa FFmpeg: se il computer non ce l'ha, la finestra propone di scaricarlo.
tip-bookmarks-title = Segnalibri
tip-bookmarks-text = La **stella** accanto alla barra degli indirizzi aggiunge ai segnalibri la cartella aperta: del computer, di un telefono o di un server. Per tornarci: il menu **Segnalibri** lì accanto, il blocco **Segnalibri** in cima al pannello a sinistra, oppure **Ctrl + Maiusc + D**.
tip-metadata-title = Dove e quando è stata scattata una foto
tip-metadata-text =
    Sotto la griglia, il pannello dei metadati mostra la fotocamera, la data dello scatto, l'esposizione e il luogo. **Apri sulla mappa** mostra il luogo su OpenStreetMap.

    Ogni riquadro si chiude con la sua ✕ e torna da **Visualizza > Riquadri dei metadati**.
tip-models-title = Modelli 3D e disegni CAD
tip-models-text =
    I modelli 3D (STL, OBJ, glTF, FBX, IFC, STEP e altri) e i disegni CAD (DWG, DXF) compaiono nella griglia con la loro immagine e si aprono nel visore.

    Trascina o usa le frecce per ruotare un modello, la rotellina per ingrandire; un disegno si sposta trascinandolo, e **Ctrl + L** ne accende e spegne i livelli. Con **M** prendi le misure, sui modelli e sui disegni.
tip-duplicates-title = Trovare i duplicati
tip-duplicates-text = **Strumenti > Trova duplicati…** (**Ctrl + D**) trova i file identici di una cartella, anche con un altro nome o in una sottocartella, sul computer, su un disco, su un telefono o su un server. Scegli tu le copie da eliminare; una resta sempre.
tip-trash-title = Eliminato per sbaglio?
tip-trash-text = I file eliminati da questo computer vanno nel cestino di sistema. Telefoni e server non hanno un cestino che EyeCanSee possa usare: EyeCanSee ne tiene uno suo in ogni cartella. Una striscia in cima alla cartella lo dice; con **Apri il cestino** puoi ripristinare i file.
tip-details-title = Più dati sotto le miniature
tip-details-text = Sotto ogni miniatura EyeCanSee scrive il nome, le dimensioni in pixel, il peso del file, la data e, per i video, la durata. Scegli cosa vedere in **Strumenti > Opzioni… > Miniature > Sotto le miniature**.
tip-slideshow-title = Carosello
tip-slideshow-text =
    { "**" }Visualizza > Carosello** mostra le foto e i video della cartella uno dopo l'altro a schermo intero; con più file selezionati, solo quelli.

    { "**" }Spazio** mette in pausa, le frecce passano alla foto successiva o alla precedente, **Esc** chiude il carosello. Il tempo e il passaggio tra le immagini si scelgono in **Strumenti > Opzioni… > Carosello**.
tip-addons-title = Componenti aggiuntivi
tip-addons-text =
    { "**" }Strumenti > Opzioni… > Componenti aggiuntivi** elenca le parti di EyeCanSee che si scaricano solo se le vuoi: il motore video, FFmpeg per convertire i video e salvare le foto in HEIC, il motore CAD, il motore PDF, il motore OCR per riconoscere il testo e, su Windows, i formati aggiuntivi.

    Ognuna dice a cosa serve, quanto pesa e se è già su questo computer; **Scarica** o **Aggiorna** la prende.
pano-flat = Foto piatta
pano-flat-hint = Mostra il panorama piatto, come ogni altra foto (P).
pano-sphere = Vista a 360°
pano-sphere-hint = Mostra il panorama da dentro: trascina per guardarti intorno (P).
tip-pano-title = Panorami a 360°
tip-pano-text =
    Un panorama a 360°, da un drone o da una fotocamera a 360°, si apre nel visore visto da dentro: trascina per guardarti intorno, ingrandisci con la rotellina o con **+** e **−**.

    { "**" }P**, o **Foto piatta** in basso a sinistra, lo mostra piatto; di nuovo **P** e torna la vista a 360°.
tip-filter-title = Trovare un file dal nome
tip-filter-text = Scrivi nella griglia per andare al primo nome che comincia così, **↓** e **↑** per i successivi. **Ctrl + I** mostra solo i file il cui nome contiene ciò che scrivi, o corrisponde a uno schema come `*.jpg`; **Esc** mostra di nuovo tutto.
tip-drag-title = Trascina i file su una cartella
tip-drag-text = Trascina i file selezionati su una cartella della griglia o del pannello laterale, anche su un disco, un telefono o un server: sullo stesso dispositivo vengono spostati, su un altro vengono copiati. Per copiare in ogni caso tieni premuto **Ctrl** mentre lasci i file; per spostare, **Maiusc**.
tip-player-title = Velocità e capitoli
tip-player-text =
    La barra sotto un video non serve solo ad avviarlo e fermarlo.
    - L'ingranaggio cambia la velocità, da 0,5× a 2×; anche **Maiusc + ,** e **Maiusc + .**
    - Su un video con i capitoli, **Ctrl + Pag↑** e **Ctrl + Pag↓** vanno al precedente e al successivo.
    - **J** e **L** vanno indietro di 10 secondi e avanti di 30; un clic sul tempo mostra il tempo che manca.

# #322: the letter of each entry of the bar of the menus and of its submenus, underlined while Alt
# is held (Alt + the letter of a menu opens it, the letter of an entry in an open menu chooses it).
# One letter of the entry's text; two entries of the same menu never share one (a test checks it),
# and the entries that change their text (Save as / Save frame as) keep the same letter.
letter-menu-file = F
letter-menu-edit = M
letter-menu-image = I
letter-menu-view = V
letter-menu-bookmarks = S
letter-menu-tools = T
letter-menu-help = A
letter-menu-new-window = U
letter-menu-open-location = Z
letter-menu-servers = G
letter-menu-new-folder = N
letter-menu-new-image = M
letter-menu-open-clipboard = A
letter-menu-save = S
letter-menu-save-copy = C
letter-menu-save-frame = C
letter-menu-export-3d = O
letter-menu-export-drawings = D
letter-menu-compare = F
letter-menu-pages-extract = I
letter-menu-pages-remove = P
letter-menu-print = T
letter-menu-restore = P
letter-menu-restore-all = P
letter-menu-rename = R
letter-menu-delete = L
letter-menu-delete-permanent = V
letter-menu-quit = E
letter-menu-undo = A
letter-menu-undo-move = A
letter-menu-undo-copy = A
letter-menu-undo-save = A
letter-menu-cut = T
letter-menu-copy = C
letter-menu-copy-image = C
letter-menu-copy-frame = C
letter-menu-copy-file = F
letter-menu-paste = I
letter-menu-take-out-chosen = S
letter-menu-take-out-all = O
letter-menu-select-all = E
letter-tf-flip-h = O
letter-tf-flip-v = V
letter-tf-rotate-cw = R
letter-tf-rotate-ccw = A
letter-tf-rotate-180 = U
letter-menu-edit-image = M
letter-menu-edit-pages = M
letter-menu-rotate-crop = T
letter-menu-open-selected = A
letter-menu-back-to-grid = G
letter-menu-full-screen = S
letter-menu-leave-full-screen = S
letter-menu-slideshow = C
letter-menu-next = V
letter-menu-prev = P
letter-menu-first = I
letter-menu-last = U
letter-menu-first-file = I
letter-menu-last-file = U
letter-menu-parent = E
letter-menu-refresh = O
letter-menu-redo-thumbs = N
letter-menu-redo-all-thumbs = T
letter-sort-by = D
letter-show-menu = R
letter-menu-filter = F
letter-menu-layers = L
letter-menu-layers-pdf = L
letter-menu-measure = M
letter-menu-meta = Q
letter-sort-name = N
letter-sort-date = D
letter-sort-size = I
letter-sort-type = T
letter-sort-desc = O
letter-show-all = M
letter-show-images = I
letter-show-videos = V
letter-show-audio = A
letter-meta-file = F
letter-meta-camera = C
letter-meta-shot = S
letter-meta-image = I
letter-meta-gps = P
letter-meta-info = D
letter-meta-drawing = G
letter-bm-add-image = A
letter-bm-add-folder = A
letter-bm-configure = C
letter-menu-batch = C
letter-menu-resize = R
letter-menu-copy-meta = M
letter-menu-strip-audio = A
letter-menu-extract-audio = S
letter-menu-duplicates = D
letter-menu-desktop-icon = I
letter-menu-options = O
letter-menu-manual = G
letter-menu-check-updates = C
letter-menu-about = I
tip-subtitles-title = Sottotitoli e lingue
tip-subtitles-text =
    Un video con i sottotitoli li mostra nella lingua che hai scelto l'ultima volta, altrimenti nella traccia che il file segna come forzata o come predefinita, altrimenti nella lingua di EyeCanSee.
    - Il pulsante dei sottotitoli sceglie un'altra traccia o li spegne; **V** li spegne e li riaccende.
    - Anche un file `.srt`, `.ass` o `.vtt` accanto al video, con lo stesso nome, è una traccia.
    - Con l'audio in due lingue, il pulsante accanto ne sceglie una.
tip-new-window-title = Più finestre
tip-new-window-text =
    Scegli **File > Nuova finestra** per un'altra finestra di EyeCanSee sulla cartella che stai guardando, con la sua griglia, il suo visore e il suo editor.
    - Copia una zona di una foto in una finestra e incollala nell'editor dell'altra.
    - Una foto aperta da un altro programma compare nell'ultima finestra usata in cui non stai modificando un'immagine, o in una finestra nuova.
tip-copy-image-title = Copiare l'immagine in un altro programma
tip-copy-image-text =
    Nel visore **Ctrl + C** mette l'immagine negli appunti, nelle sue dimensioni reali e ruotata come la vedi: incollala con **Ctrl + V** in un programma di grafica, in un documento o in una chat.
    - Su un video copia il fotogramma mostrato; su un modello 3D o un disegno, l'immagine che farebbe **Salva come…**.
    - Per copiare il file stesso, da incollare in una cartella: **Modifica > Copia il file**.
tip-pdf-title = Documenti PDF
tip-pdf-text =
    I documenti PDF compaiono nella griglia con la loro prima pagina e si aprono nel visore con le pagine una sotto l'altra.

    La **rotellina** scorre le pagine, **Pag↓** e **Pag↑** vanno all'inizio della pagina successiva e della precedente; **Ctrl** e la rotellina ingrandiscono. Li mostra il motore PDF, da scaricare una volta sola da **Strumenti > Opzioni… > Componenti aggiuntivi**.
tip-print-title = Stampare immagini e PDF
tip-print-text =
    Seleziona immagini e documenti PDF nella griglia, o aprine uno nel visore, e premi **Ctrl + P** (o **File > Stampa…**).
    - Una finestra mostra ogni foglio come verrà stampato: lì scegli la scala, la posizione, il margine e quali fogli stampare.
    - Stampante, carta e copie le scegli dopo, nella finestra di stampa del sistema.
tip-rows-title = I file in righe
tip-rows-text = **Visualizza > Dettagli** (**Ctrl + 2**) mostra una riga per file con nome, tipo, dimensione, risoluzione e data. Un clic su una colonna ordina, un altro inverte.
tip-encrypt-title = Cifra con una password
tip-encrypt-text = Tasto destro su file o cartelle, poi **Cifra con una password…**: diventano un file che si apre solo con la password.
# Why a PDF's page is not shown, as the PDF engine says (pdf_engine.rs, #396).
pdf-engine-failed = Il motore PDF ha smesso di funzionare.
pdf-engine-unsafe = Su questo computer EyeCanSee non può aprire i PDF in modo sicuro, quindi non li apre. Al sistema manca una protezione che serve al motore PDF.
pdf-error-read = Non si riesce a leggere il PDF.
pdf-error-open = Il PDF non si apre: forse è rovinato, o non è un PDF.
pdf-error-password = Il PDF è protetto da una password.
# La finestrella che chiede la password di un PDF che ne chiede una per aprirsi (PDFPW, #425).
pdf-password-title = PDF protetto
pdf-password-text = È protetto da una password. Scrivila per aprirlo.
pdf-password-open = Apri
pdf-password-wrong = Password sbagliata.
pdf-error-page = Questa pagina non c'è nel PDF.
pdf-error-timeout = Il PDF ci ha messo troppo a rispondere.
pdf-error-size = Il PDF è più grande di 1 GB: il motore PDF non apre file così grandi.
# Perché il testo di un'immagine non si legge (ocr_engine.rs, #507).
ocr-engine-missing = Manca il motore OCR.
ocr-engine-failed = Il motore OCR ha smesso di funzionare.
ocr-language-failed = Il file di una lingua scelta per l'OCR manca o è danneggiato.
ocr-too-large = L'immagine è troppo grande per l'OCR.
ocr-timeout = La lettura del testo di questa pagina ci ha messo troppo.
ocr-no-memory = Non c'è abbastanza memoria libera: chiudi qualche programma e riprova.
ocr-no-text = Non è stato trovato nessun testo.
ocr-all-have-text = Tutte le pagine hanno già il testo.
ocr-pdf-engine-old = Per l'OCR serve il motore PDF nuovo: aggiornalo da Opzioni > Componenti aggiuntivi.
# In the name of the new PDF: "scansione (con testo).pdf".
ocr-name-word = con testo
# The OCR in the menus, its window and the box in the corner (ocr_app.rs, #507).
menu-ocr = Riconosci il testo…
menu-copy-text = Copia il testo
menu-copy-text-other = Copia il testo in altre lingue…
menu-copy-text-area = Copia il testo di un riquadro
letter-menu-ocr = T
letter-menu-copy-text = L
letter-menu-copy-text-other = G
letter-menu-copy-text-area = R
ocr-title = Riconosci il testo
ocr-win-title = Riconosci il testo: { $name }
ocr-copy-title = Copia il testo: { $name }
ocr-engines = Motori
ocr-languages = Lingue del documento
ocr-main-language = Lingua principale:
ocr-add = Aggiungi lingue…
ocr-to-download = da scaricare, { $size }
ocr-coming = in scaricamento…
ocr-quality = Qualità
ocr-pages = Pagine
ocr-turn = Ruota le pagine girate
ocr-skip = Salta le pagine che hanno già testo
ocr-page-previous = Pagina precedente
ocr-page-next = Pagina seguente
ocr-save = Salva
ocr-save-beside = In un file nuovo, accanto
ocr-save-picture = In un PDF nuovo, accanto
ocr-save-replace = Al posto dell'originale (va nel Cestino)
ocr-save-replace-gone = Al posto dell'originale (viene eliminato per sempre)
# A line more in the question before the original is deleted for good.
ocr-gone-instead = Al suo posto resta il PDF con il testo riconosciuto.
ocr-start = Riconosci
# The button that downloads all that is missing: "Scarica (12 MB)".
ocr-download = Scarica ({ $size })
ocr-off-language = Spunta almeno una lingua.
ocr-off-one = Seleziona un solo file.
ocr-off-kind = Solo su un PDF o un'immagine.
ocr-at-page = Pagina { $n } di { $total }
ocr-at-reading = Lettura del testo…
ocr-at-making = Creazione del PDF…
ocr-made = Testo riconosciuto: salvato in { $name }
ocr-copied = Testo copiato ({ $languages })
ocr-failed =
    Il testo di { $name } non è stato riconosciuto.
    { $detail }
# At the end, with the list of the pages not read under it, and why.
ocr-unread = { $n ->
    [one] **{ $name }** è salvato. Una pagina non è stata letta ed è rimasta com'era:
   *[other] **{ $name }** è salvato. { $n } pagine non sono state lette e sono rimaste com'erano:
}
ocr-not-read = **{ $n } pagine non sono state lette** e non è stato salvato niente:
ocr-unread-page = Pagina { $n }: { $detail }
# Under the picture, while the area is drawn.
ocr-area-hint = Trascina un riquadro intorno al testo · Esc per annullare
quit-ocr-ask = **Un riconoscimento del testo è ancora in corso.**

    Se chiudi adesso, il riconoscimento **viene annullato**. Nessun file viene toccato.
quit-ocr-no = Continua il riconoscimento
pdf-find-hint = Cerca nel documento
pdf-find-count = { $n } di { $total }
pdf-find-searching = Cerco… pagina { $page } di { $pages }
pdf-find-none = Nessun risultato
pdf-find-stopped = Ricerca interrotta: il motore PDF non ha risposto
pdf-find-too-many = Ricerca interrotta: **troppi risultati**
pdf-find-prev = Risultato precedente (Maiusc + Invio)
pdf-find-next = Risultato successivo (Invio)
pdf-find-close = Chiudi la ricerca (Esc)
pdf-find-list-title = Risultati
pdf-find-list-page = pag. { $page }
pdf-layers-old = Il motore PDF che hai non sa mostrare i livelli di questo documento: va aggiornato o scaricato di nuovo.
pdf-layers-fixed = EyeCanSee non riesce a cambiare i livelli di questo documento: lo mostra con quelli accesi di partenza.
pdf-layers-locked = Chi ha fatto questo documento non permette di cambiare questo livello
pdf-page-field-hint = Fai clic per scrivere il numero della pagina
pdf-scroll-down = Barra di scorrimento verticale
pdf-scroll-across = Barra di scorrimento orizzontale
pdf-strip-show = Mostra le miniature delle pagine (F9)
pdf-strip-hide = Nascondi le miniature delle pagine (F9)
menu-pdf-strip = Miniature delle pagine
pdf-no-text = In questo documento non c'è testo da selezionare o cercare: forse è una scansione.
pdf-text-old-engine = Il motore PDF che hai non sa leggere il testo: aggiornalo da Strumenti > Opzioni… > Componenti aggiuntivi.
pdf-copy-denied = Chi ha fatto questo documento non permette di copiarne il testo. Per farlo lo stesso: Strumenti > Opzioni… > PDF.
pdf-copied = Testo copiato
pdf-copied-to = Testo copiato fino a pagina { $page }: tutto intero è troppo lungo da copiare in una volta.
pdf-copy-failed = Testo non copiato: il motore PDF non ha risposto.
pdf-ctx-copy-text = Copia il testo
pdf-ctx-select-all = Seleziona tutto il testo
pdf-select-all-busy = { $pages ->
    [one] Raccolgo il testo di 1 pagina…
   *[other] Raccolgo il testo di { $pages } pagine…
}

# Printing (#385, feature `print`): the messages.
print-off = Solo per le immagini: quella aperta nel visore, o quelle selezionate nella griglia
print-off-pdf = Solo per le immagini e i documenti PDF: quello aperto nel visore, o quelli selezionati nella griglia
print-off-editor = Chiudi l'editor per stampare: l'immagine con le modifiche si stampa dopo averla salvata
print-no-portal = Questo desktop non offre la stampa: EyeCanSee stampa con la finestra di stampa del sistema, che qui manca.
print-no-printer = In Windows non è installata nessuna stampante.
print-none-in-range = Nessun foglio in quell'intervallo.
print-under-way = C'è già una stampa in corso.
print-nothing = Nessuna immagine da stampare: seleziona una o più immagini nella griglia.
print-nothing-pdf = Nessuna immagine o documento PDF da stampare: selezionane uno o più nella griglia.
print-skipped = { $n ->
    [one] 1 file lasciato fuori: si stampano solo le immagini.
   *[other] { $n } file lasciati fuori: si stampano solo le immagini.
}
print-skipped-pdf = { $n ->
    [one] 1 file lasciato fuori: si stampano solo le immagini e i documenti PDF.
   *[other] { $n } file lasciati fuori: si stampano solo le immagini e i documenti PDF.
}
print-skipped-no-engine = { $n ->
    [one] 1 documento PDF lasciato fuori: manca il motore PDF.
   *[other] { $n } documenti PDF lasciati fuori: manca il motore PDF.
}
print-off-denied = Chi ha fatto questo documento non permette di stamparlo. Per farlo lo stesso: Strumenti > Opzioni… > PDF.
print-skipped-denied = { $n ->
    [one] 1 documento PDF lasciato fuori: chi l'ha fatto non permette di stamparlo. Per farlo lo stesso: Strumenti > Opzioni… > PDF.
   *[other] { $n } documenti PDF lasciati fuori: chi li ha fatti non permette di stamparli. Per farlo lo stesso: Strumenti > Opzioni… > PDF.
}
print-skipped-locked = { $n ->
    [one] 1 PDF è protetto da una password e non è stato stampato. Aprilo nel visore e stampalo da lì.
   *[other] { $n } PDF sono protetti da una password e non sono stati stampati. Aprili nel visore e stampali da lì.
}
print-off-empty = Questo documento PDF non ha pagine: non c'è niente da stampare.
print-skipped-empty = { $n ->
    [one] Un documento PDF non ha pagine ed è stato lasciato fuori.
   *[other] { $n } documenti PDF non hanno pagine e sono stati lasciati fuori.
}
status-print-counting = Preparo la stampa…
status-preparing-print = { $n ->
    [one] Preparo la pagina…
   *[other] Preparo { $n } pagine…
}
status-printed = { $n ->
    [one] Pagina consegnata al sistema per la stampa.
   *[other] { $n } pagine consegnate al sistema per la stampa.
}
print-failed = Impossibile stampare: { $detail }
print-failed-other = Impossibile stampare: la stampa si è interrotta per un errore.
# Why a print stopped, instead of the sentences of the grid, which name F5 or a button of its own.
print-phone-busy = Un altro programma sta usando il telefono. Apri il telefono in EyeCanSee, poi stampa di nuovo.
print-phone-not-opened = Non è stato possibile aprire il telefono. Aprilo in EyeCanSee, poi stampa di nuovo.
print-unreadable = { $n ->
    [one] 1 immagine o pagina non si è potuta leggere e non è stata stampata.
   *[other] { $n } immagini o pagine non si sono potute leggere e non sono state stampate.
}
print-unreadable-pdf = { $n ->
    [one] 1 immagine o pagina non si è potuta leggere e non è stata stampata.
   *[other] { $n } immagini o pagine non si sono potute leggere e non sono state stampate.
}

# EyeCanSee's print window (#385, PS4), before the system's.
print-win-title = Stampa
# Sheet { $n } of { $total }, under its preview; the names of the arrows beside it.
print-win-sheet = Foglio { $n } di { $total }
print-win-previous = Foglio precedente
print-win-next = Foglio successivo
# { $size }: "19 × 12,7 cm"; { $percent }: against the true size.
print-win-size = Misura stampata: { $size } ({ $percent }%)
print-win-images = Scala immagini
print-win-pdfs = Scala PDF
print-win-fill = Riempi, tagliando i bordi
print-win-position = Posizione
print-win-top-left = In alto a sinistra
print-win-top = In alto
print-win-top-right = In alto a destra
print-win-left = A sinistra
print-win-centre = Al centro
print-win-right = A destra
print-win-bottom-left = In basso a sinistra
print-win-bottom = In basso
print-win-bottom-right = In basso a destra
print-win-margin-hint = Spazio lasciato vuoto su ogni lato, oltre al bordo che la stampante non raggiunge.
print-win-which = Fogli da stampare
print-win-all = Tutti ({ $total })
print-win-current = Solo la pagina aperta nel visore ({ $n })
print-win-ranges = Questi:
print-win-ranges-hint = Scrivi i fogli così: 1-3, 5 (da 1 a { $total }).
print-win-count = { $n ->
    [one] Si stampa 1 foglio.
   *[other] Si stampano { $n } fogli.
}
print-win-long = { $n } fogli: la preparazione può essere lenta e usare molta memoria.
# { $paper }: "A4", or a size, "10 × 15 cm".
print-win-paper =
    L'anteprima è su carta { $paper }.
    Stampante e carta si scelgono dopo, nella finestra del sistema: con un'altra carta la misura può cambiare.

# Cifrare e decifrare con una password (#19).
menu-encrypt = Cifra con una password…
menu-decrypt = Decifra…
crypt-off-place = Si può fare solo sui dischi di questo computer: copia prima i file qui.
crypt-off-choice = Seleziona prima un solo file cifrato (.age).
crypt-off-sealed = Questo file è già cifrato.
crypt-off-sealed-some = Tra i file scelti ce n'è uno già cifrato.
crypt-title = Cifra con una password
crypt-one = **"{ $name }"** diventa un file cifrato.
crypt-items = { $n ->
    [one] **1 elemento** diventa un solo file cifrato: da fuori non si vedono nomi, numero e cartelle.
   *[other] **{ $n } elementi** diventano un solo file cifrato: da fuori non si vedono nomi, numero e cartelle.
}
crypt-sidecar-stays = { $n ->
    [one] **{ $names }** resta in chiaro: vale anche per una foto che non hai scelto.
   *[other] **{ $names }** restano in chiaro: valgono anche per foto che non hai scelto.
}
crypt-name = Nome del file cifrato
crypt-name-seen = Il nome resta visibile a tutti: se dice troppo, cambialo.
crypt-password = Password
crypt-show = Mostra la password
crypt-weak = Questa password si può indovinare: meglio più parole senza legame tra loro.
crypt-lost = **Se perdi la password, questi file sono persi.** Nessuno può recuperarli, nemmeno EyeCanSee.
crypt-destroy = Distruggi gli originali
crypt-keep = Tieni gli originali
crypt-skip-check = Salta la verifica (rischio di file rovinati)
crypt-skip-check-off = Prima di distruggere gli originali il file cifrato si verifica sempre.
crypt-go = Cifra
crypt-go-destroy = Cifra e distruggi gli originali
crypt-will-platters = Vengono sovrascritti e cancellati, senza passare dal cestino. I normali programmi di recupero non dovrebbero ritrovarli.
crypt-will-flash = Vengono sovrascritti e cancellati, senza passare dal cestino. I normali programmi di recupero non dovrebbero ritrovarli, ma dentro il disco possono restare copie che solo un laboratorio può leggere.
crypt-will-snapshots = Vengono cancellati, senza passare dal cestino, ma **non si può garantire** che siano irrecuperabili: questo disco può tenerne copie vecchie.
crypt-will-unknown = Vengono sovrascritti e cancellati, senza passare dal cestino, ma **non si può garantire** che siano irrecuperabili: EyeCanSee non conosce questo tipo di disco.
crypt-no-undo = Non si può annullare.
decrypt-title = Decifra
decrypt-text = Scrivi la password di **"{ $name }"**.
decrypt-note = I file tornano in questa cartella. Il file cifrato resta dov'è.
decrypt-go = Decifra
crypt-at-encrypting = Cifratura di **{ $name }**
crypt-at-checking = Verifica del file cifrato: **{ $name }**
crypt-at-destroying = Distruzione degli originali: **{ $name }**
crypt-at-decrypting = Decifratura di **{ $name }**
crypt-cancel-destroying = Si ferma dopo il file in corso: quelli già distrutti non tornano.
crypt-err-title = File non cifrati
decrypt-err-title = File non decifrato
crypt-untouched = Gli originali sono intatti.
crypt-err-password = Password sbagliata, oppure l'inizio del file è rovinato.
crypt-err-damaged = Il file è rovinato o incompleto, a circa { $where } dall'inizio: non è stato decifrato niente.
crypt-err-not-age = Questo non è un file cifrato con age.
crypt-err-newer = Questo file è stato cifrato con una versione più nuova del formato age: serve un EyeCanSee più recente.
crypt-err-key = Questo file si apre con una chiave, non con una password: EyeCanSee non può decifrarlo.
crypt-err-work = Per provare la password questo file chiede troppa memoria: è rovinato, o fatto apposta per bloccare il computer.
crypt-err-name = Dentro c'è un nome che porta fuori dalla cartella, **"{ $name }"**: non è stato scritto niente.
crypt-err-space = Non c'è abbastanza spazio: servono { $needed }, liberi { $free }.
crypt-err-fat = Questo disco (FAT32) tiene solo file più piccoli di 4 GB. Copia prima i file su un altro disco, o cifra meno file alla volta.
crypt-err-disk = **"{ $name }"** è un altro disco o una cartella di rete: lì gli originali non si possono distruggere insieme agli altri. Tieni gli originali, oppure apri quel disco e cifra i suoi file da lì.
crypt-err-changed = **"{ $name }"** è cambiato durante la cifratura: chiudi il programma che lo usa e riprova.
crypt-err-check = Riletto dal disco, il file cifrato non è uguale a **"{ $name }"**: è stato cancellato. Il disco può avere un problema.
crypt-err-nothing = Qui non c'è niente che si possa cifrare: solo collegamenti, o file che non si possono leggere.
crypt-err-sealed = **"{ $name }"** è già cifrato.
crypt-err-read = **"{ $name }"** non si può leggere: { $reason }
crypt-err-write = Il file nuovo non si può scrivere: { $reason }
crypt-done-title = File cifrati
crypt-part-title = Cifratura fatta in parte
crypt-done = { $n ->
    [one] 1 file cifrato in **"{ $name }"**.
   *[other] { $n } file cifrati in **"{ $name }"**.
}
crypt-taken = **"{ $name }"** c'era già ed è rimasto com'era: il file cifrato è **"{ $new }"**.
crypt-checked = Il file cifrato è stato riletto e confrontato con gli originali: è uguale.
crypt-not-checked = Il file cifrato **non è stato verificato**.
decrypt-done-title = File decifrati
decrypt-done = Decifrato in **"{ $name }"**.
decrypt-taken = **"{ $name }"** c'era già ed è rimasto com'era: i file decifrati sono in **"{ $new }"**.
crypt-skipped = { $n ->
    [one] 1 elemento non cifrato, rimasto in chiaro:
   *[other] { $n } elementi non cifrati, rimasti in chiaro:
}
crypt-skip-link = è un collegamento
crypt-skip-not-file = non è un file normale
crypt-skip-name = il nome non si può mettere in un archivio
crypt-skip-unreadable = non si può leggere: { $reason }
crypt-gone-platters = { $n ->
    [one] 1 originale sovrascritto e cancellato. I normali programmi di recupero non dovrebbero ritrovarlo.
   *[other] { $n } originali sovrascritti e cancellati. I normali programmi di recupero non dovrebbero ritrovarli.
}
crypt-gone-flash = { $n ->
    [one] 1 originale sovrascritto e cancellato. I normali programmi di recupero non dovrebbero ritrovarlo, ma dentro il disco possono restare copie che solo un laboratorio può leggere.
   *[other] { $n } originali sovrascritti e cancellati. I normali programmi di recupero non dovrebbero ritrovarli, ma dentro il disco possono restare copie che solo un laboratorio può leggere.
}
crypt-gone-windows = Una copia di prima può essere ancora nei backup, negli snapshot e nei punti di ripristino di Windows: EyeCanSee non può toglierla.
crypt-gone-snapshots = { $n ->
    [one] 1 originale cancellato, ma **non si può garantire** che sia irrecuperabile: questo disco può tenerne copie vecchie.
   *[other] { $n } originali cancellati, ma **non si può garantire** che siano irrecuperabili: questo disco può tenerne copie vecchie.
}
crypt-gone-unknown = { $n ->
    [one] 1 originale sovrascritto e cancellato, ma **non si può garantire** che sia irrecuperabile: EyeCanSee non conosce questo tipo di disco.
   *[other] { $n } originali sovrascritti e cancellati, ma **non si può garantire** che siano irrecuperabili: EyeCanSee non conosce questo tipo di disco.
}
crypt-gone-elsewhere = { $n ->
    [one] 1 originale cancellato, ma **non si può garantire** che sia irrecuperabile: il disco lo teneva compresso, cifrato da Windows o con parti vuote, e lì sovrascrivere non serve.
   *[other] { $n } originali cancellati, ma **non si può garantire** che siano irrecuperabili: il disco li teneva compressi, cifrati da Windows o con parti vuote, e lì sovrascrivere non serve.
}
crypt-gone-other-name = { $n ->
    [one] 1 originale tolto solo da qui: lo stesso file ha un altro nome in un'altra cartella, dove **è ancora in chiaro**.
   *[other] { $n } originali tolti solo da qui: lo stesso file ha un altro nome in un'altra cartella, dove **è ancora in chiaro**.
}
crypt-left = { $n ->
    [one] 1 originale non distrutto:
   *[other] { $n } originali non distrutti:
}
crypt-left-changed = è cambiato dopo la cifratura: è come l'hai lasciato, e nel file cifrato c'è la versione di prima
crypt-left-no-copy = il file cifrato non c'è più, o è cambiato: l'originale è intatto
crypt-left-stopped = hai annullato: è intatto
crypt-left-not-empty = contiene ancora qualcosa
crypt-left-refused = è intatto, il sistema non l'ha lasciato distruggere: { $reason }
crypt-left-ruined = è già stato sovrascritto, ma non cancellato ({ $reason }): **usa solo quello nel file cifrato**, questo si può eliminare.
# The same, of one under its hidden name: it may be partly overwritten.
crypt-hidden-changed = nel frattempo è cambiato
crypt-hidden-no-copy = il file cifrato non c'è più, o è cambiato
crypt-hidden-refused = il sistema non l'ha lasciato distruggere: { $reason }
# At a start, the originals of a destruction cut short that are still there (src/crypt_left.rs);
# their paths come under it.
crypt-start-title = { $n ->
    [one] Originale non distrutto
   *[other] Originali non distrutti
}
crypt-start-left = { $n ->
    [one] La distruzione degli originali si era interrotta, ed EyeCanSee non ha potuto finirla per questo file.

    È ancora sul disco, non cifrato, con un nome nascosto:
   *[other] La distruzione degli originali si era interrotta, ed EyeCanSee non ha potuto finirla per questi file.

    Sono ancora sul disco, non cifrati, con un nome nascosto:
}
# In that window, before the last line: when the encrypted file is there, and whole.
crypt-start-half = { $n ->
    [one] Può essere già sovrascritto in parte: fidati solo del file cifrato.
   *[other] Possono essere già sovrascritti in parte: fidati solo del file cifrato.
}
# The same, when the encrypted file is not there or not whole.
crypt-start-half-alone = { $n ->
    [one] Può essere già sovrascritto in parte.
   *[other] Possono essere già sovrascritti in parte.
}
# When the encrypted file is not there or not whole: before the reason, and alone in the question
# before deleting for good.
# The same window, for those whose turn had not come: under their own names.
crypt-start-unreached = { $n ->
    [one] La distruzione degli originali si era interrotta prima di arrivare a questo file.

    È ancora sul disco, non cifrato, col suo nome:
   *[other] La distruzione degli originali si era interrotta prima di arrivare a questi file.

    Sono ancora sul disco, non cifrati, col loro nome:
}
# The button that leaves them there for good: nothing is asked again.
crypt-start-keep = { $n ->
    [one] Tienilo
   *[other] Tienili
}
crypt-start-only = { $n ->
    [one] Potrebbe essere l'unica copia rimasta
   *[other] Potrebbero essere le uniche copie rimaste
}
crypt-start-alone = { $n ->
    [one] { "**" }{ crypt-start-only }**: EyeCanSee non trova più il suo file cifrato, oppure non è integro. Prima di eliminarla, controlla di avere il file cifrato e che si apra.
   *[other] { "**" }{ crypt-start-only }**: EyeCanSee non trova più il loro file cifrato, oppure non è integro. Prima di eliminarle, controlla di avere il file cifrato e che si apra.
}
crypt-traces = Miniature e dati di questi file possono essere rimasti nella cache: svuotala in Opzioni.
quit-encrypt-ask = **Una cifratura è ancora in corso.**

    Se chiudi adesso, la cifratura **viene annullata**:
    - gli originali **restano come sono**
    - nessun file cifrato **resta a metà**
quit-encrypt-no = Continua la cifratura
quit-destroy-ask = **La distruzione degli originali è ancora in corso.**

    Se chiudi adesso, EyeCanSee **finisce il file in corso** e poi si chiude:
    - quelli già distrutti **non tornano**: sono nel file cifrato
    - gli altri **restano come sono**
quit-destroy-no = Continua la distruzione
# The window's ✕ again, while EyeCanSee waits for the file being destroyed ("quit-save-stuck-yes", "-no").
quit-destroy-stuck-ask = **{ $name }**: l'originale può restare sul disco sovrascritto a metà. Il file cifrato è già controllato.
quit-decrypt-ask = **Una decifratura è ancora in corso.**

    Se chiudi adesso, la decifratura **viene annullata**:
    - nessun file decifrato **resta a metà**
    - il file cifrato **resta dov'è**
quit-decrypt-no = Continua la decifratura
crypt-tip = File cifrato: doppio clic per decifrarlo
status-encrypted = File cifrati: { $n }
letter-menu-encrypt = F
letter-menu-decrypt = E
# The languages of the text recognition (OCR, `ocr_langs::names`): the names of CLDR and ISO 639, the variant in brackets.
ocr-lang-afr = Afrikaans
ocr-lang-amh = Amarico
ocr-lang-ara = Arabo
ocr-lang-asm = Assamese
ocr-lang-aze = Azerbaigiano
ocr-lang-aze-cyrl = Azerbaigiano (cirillico)
ocr-lang-bel = Bielorusso
ocr-lang-ben = Bengalese
ocr-lang-bod = Tibetano
ocr-lang-bos = Bosniaco
ocr-lang-bre = Bretone
ocr-lang-bul = Bulgaro
ocr-lang-cat = Catalano
ocr-lang-ceb = Cebuano
ocr-lang-ces = Ceco
ocr-lang-chi-sim = Cinese (semplificato)
ocr-lang-chi-sim-vert = Cinese (semplificato, verticale)
ocr-lang-chi-tra = Cinese (tradizionale)
ocr-lang-chi-tra-vert = Cinese (tradizionale, verticale)
ocr-lang-chr = Cherokee
ocr-lang-cos = Corso
ocr-lang-cym = Gallese
ocr-lang-dan = Danese
ocr-lang-deu = Tedesco
ocr-lang-deu-latf = Tedesco (gotico)
ocr-lang-div = Divehi
ocr-lang-dzo = Dzongkha
ocr-lang-ell = Greco
ocr-lang-eng = Inglese
ocr-lang-enm = Inglese (1100-1500)
ocr-lang-epo = Esperanto
ocr-lang-est = Estone
ocr-lang-eus = Basco
ocr-lang-fao = Faroese
ocr-lang-fas = Persiano
ocr-lang-fil = Filippino
ocr-lang-fin = Finlandese
ocr-lang-fra = Francese
ocr-lang-frm = Francese (1400-1600)
ocr-lang-fry = Frisone occidentale
ocr-lang-gla = Gaelico scozzese
ocr-lang-gle = Irlandese
ocr-lang-glg = Galiziano
ocr-lang-grc = Greco (antico)
ocr-lang-guj = Gujarati
ocr-lang-hat = Creolo haitiano
ocr-lang-heb = Ebraico
ocr-lang-hin = Hindi
ocr-lang-hrv = Croato
ocr-lang-hun = Ungherese
ocr-lang-hye = Armeno
ocr-lang-iku = Inuktitut
ocr-lang-ind = Indonesiano
ocr-lang-isl = Islandese
ocr-lang-ita = Italiano
ocr-lang-ita-old = Italiano (antico)
ocr-lang-jav = Giavanese
ocr-lang-jpn = Giapponese
ocr-lang-jpn-vert = Giapponese (verticale)
ocr-lang-kan = Kannada
ocr-lang-kat = Georgiano
ocr-lang-kat-old = Georgiano (antico)
ocr-lang-kaz = Kazako
ocr-lang-khm = Khmer
ocr-lang-kir = Kirghiso
ocr-lang-kmr = Curdo (kurmanji)
ocr-lang-kor = Coreano
ocr-lang-kor-vert = Coreano (verticale)
ocr-lang-lao = Lao
ocr-lang-lat = Latino
ocr-lang-lav = Lettone
ocr-lang-lit = Lituano
ocr-lang-ltz = Lussemburghese
ocr-lang-mal = Malayalam
ocr-lang-mar = Marathi
ocr-lang-mkd = Macedone
ocr-lang-mlt = Maltese
ocr-lang-mon = Mongolo
ocr-lang-mri = Maori
ocr-lang-msa = Malese
ocr-lang-mya = Birmano
ocr-lang-nep = Nepalese
ocr-lang-nld = Olandese
ocr-lang-nor = Norvegese
ocr-lang-oci = Occitano
ocr-lang-ori = Odia
ocr-lang-pan = Punjabi
ocr-lang-pol = Polacco
ocr-lang-por = Portoghese
ocr-lang-pus = Pashto
ocr-lang-que = Quechua
ocr-lang-ron = Rumeno
ocr-lang-rus = Russo
ocr-lang-san = Sanscrito
ocr-lang-sin = Singalese
ocr-lang-slk = Slovacco
ocr-lang-slv = Sloveno
ocr-lang-snd = Sindhi
ocr-lang-spa = Spagnolo
ocr-lang-spa-old = Spagnolo (antico)
ocr-lang-sqi = Albanese
ocr-lang-srp = Serbo
ocr-lang-srp-latn = Serbo (latino)
ocr-lang-sun = Sundanese
ocr-lang-swa = Swahili
ocr-lang-swe = Svedese
ocr-lang-syr = Siriaco
ocr-lang-tam = Tamil
ocr-lang-tat = Tataro
ocr-lang-tel = Telugu
ocr-lang-tgk = Tagico
ocr-lang-tha = Thailandese
ocr-lang-tir = Tigrino
ocr-lang-ton = Tongano
ocr-lang-tur = Turco
ocr-lang-uig = Uiguro
ocr-lang-ukr = Ucraino
ocr-lang-urd = Urdu
ocr-lang-uzb = Uzbeco
ocr-lang-uzb-cyrl = Uzbeco (cirillico)
ocr-lang-vie = Vietnamita
ocr-lang-yid = Yiddish
ocr-lang-yor = Yoruba
# The alphabets it reads, after the languages in the list; outside that list, `ocr-alphabet`, as many are called like a language.
ocr-script-arabic = Arabo
ocr-script-armenian = Armeno
ocr-script-bengali = Bengalese
ocr-script-canadian-aboriginal = Sillabario aborigeno canadese unificato
ocr-script-cherokee = Cherokee
ocr-script-cyrillic = Cirillico
ocr-script-devanagari = Devanagari
ocr-script-ethiopic = Etiope
ocr-script-fraktur = Gotico
ocr-script-georgian = Georgiano
ocr-script-greek = Greco
ocr-script-gujarati = Gujarati
ocr-script-gurmukhi = Gurmukhi
ocr-script-hans = Cinese (semplificato)
ocr-script-hans-vert = Cinese (semplificato, verticale)
ocr-script-hant = Cinese (tradizionale)
ocr-script-hant-vert = Cinese (tradizionale, verticale)
ocr-script-hangul = Hangul
ocr-script-hangul-vert = Hangul (verticale)
ocr-script-hebrew = Ebraico
ocr-script-japanese = Giapponese
ocr-script-japanese-vert = Giapponese (verticale)
ocr-script-kannada = Kannada
ocr-script-khmer = Khmer
ocr-script-lao = Lao
ocr-script-latin = Latino
ocr-script-malayalam = Malayalam
ocr-script-myanmar = Birmano
ocr-script-oriya = Odia
ocr-script-sinhala = Singalese
ocr-script-syriac = Siriaco
ocr-script-tamil = Tamil
ocr-script-telugu = Telugu
ocr-script-thaana = Thaana
ocr-script-thai = Thailandese
ocr-script-tibetan = Tibetano
ocr-script-vietnamese = Vietnamita
ocr-alphabet = Alfabeto: { $name }
