# Aggiornamenti

EyeCanSee può tenersi aggiornato da solo. Come, dipende da come l'hai installato.

## Quali copie si aggiornano da sole

- **Installer di Windows, zip di Windows e AppImage**: EyeCanSee si aggiorna da solo, come spiegato sotto.
- **Microsoft Store**: lo aggiorna lo Store. EyeCanSee chiede allo Store se ha una versione più nuova: se c'è, in alto a destra nella barra dei menu compare un pulsante rosso **Aggiorna nel Microsoft Store**, e facendo clic si apre la pagina di EyeCanSee nello Store, dove lo aggiorni.
- **Flatpak**: si aggiorna con `flatpak update` o con il centro software del sistema (per esempio GNOME Software, Discover o il Gestore aggiornamenti di Linux Mint).
- **Scoop**: si aggiorna con `scoop update eyecansee`. Non ha l'opzione **Controlla gli aggiornamenti all'avvio**.
- **Pacchetto Fedora**: si aggiorna insieme al resto del sistema, con `sudo dnf upgrade` o con il centro software (GNOME Software, Discover). Su Fedora Atomic (Silverblue, Kinoite), dove è sovrapposto con `rpm-ostree`, si aggiorna con `rpm-ostree upgrade` e un riavvio, o con il centro software. Non ha l'opzione **Controlla gli aggiornamenti all'avvio**.

## Come funziona

1. All'avvio EyeCanSee chiede a GitHub, in background, l'ultima versione pubblicata.
2. Se è più nuova, EyeCanSee la scarica e la controlla due volte: con l'impronta SHA-256 che GitHub pubblica (contro uno scaricamento rovinato) e con la firma dello sviluppatore, fatta con una chiave che non lascia mai il suo computer (contro un file che non viene dallo sviluppatore). Un file senza una firma valida non viene mai installato.
3. Quando è pronta, in alto a destra nella barra dei menu compare un pulsante rosso **Installa la … e riavvia**, con il numero della versione nuova.
4. Fai clic: EyeCanSee si chiude, installa la versione nuova e si riapre. Finché non fai clic, non viene installato niente. Se fermi la chiusura (per esempio con **Annulla** quando chiede delle modifiche non salvate), EyeCanSee resta aperto e non viene installato niente: fai di nuovo clic sul pulsante quando vuoi.

Se chiudi EyeCanSee (la ✕ della finestra) mentre scarica da solo un aggiornamento all'avvio, **si chiude subito senza chiedere**: EyeCanSee non viene aggiornato, e l'aggiornamento si scarica di nuovo al prossimo avvio.

Su Windows, se dopo un aggiornamento dalla 0.77 o dalla 0.78 trovi due EyeCanSee (succede con l'installer usato per tutti gli utenti, in una cartella scelta da te), avvia una volta l'installer della versione nuova e scegli **Installa per tutti gli utenti**. Poi togli la seconda copia, **EyeCanSee** in `%LOCALAPPDATA%\Programs\EyeCanSee`, da **Pannello di controllo > Programmi e funzionalità**.

## Controllare a mano

**Aiuto > Controlla gli aggiornamenti** (![Controlla gli aggiornamenti](icon://download)) fa lo stesso controllo quando vuoi e dice com'è andata: che hai l'ultima versione, che una nuova è pronta (allora fai clic sul pulsante rosso), oppure perché questa copia non viene aggiornata da EyeCanSee (Flatpak, pacchetto Fedora, Scoop o una versione di sviluppo). Nella copia del Microsoft Store chiede allo Store. Se il controllo non riesce, dice perché.

Se chiudi EyeCanSee (la ✕ della finestra) mentre scarica un aggiornamento trovato con **Controlla gli aggiornamenti**, prima chiede. **Continua lo scaricamento** (evidenziato, anche **Esc**) lo lascia andare avanti. **Chiudi EyeCanSee** interrompe lo scaricamento e chiude subito: EyeCanSee non viene aggiornato, e l'aggiornamento si scarica di nuovo al prossimo controllo.

## Spegnere il controllo

Togli la spunta a **Controlla gli aggiornamenti all'avvio** in **Strumenti > Opzioni… > Generale**. EyeCanSee cerca allora una versione nuova solo quando scegli **Controlla gli aggiornamenti**. Viene inviata solo la richiesta dell'ultima versione, con ciò che porta ogni scaricamento (il tuo indirizzo IP, nome e versione dell'app): niente sulle tue immagini.

## Contare le copie in uso

Se dici sì, EyeCanSee fa sapere a chi lo sviluppa quante copie sono in uso. Appena dici sì, e poi all'avvio, al massimo una volta al giorno, legge un piccolo file su GitHub: ce n'è uno per ogni versione e tipo di copia (Microsoft Store, installer, zip, AppImage, Flatpak, pacchetto Fedora). Chi sviluppa EyeCanSee vede solo quante volte ogni file è stato letto in tutto. GitHub vede ciò che vede per ogni download: il tuo indirizzo IP, il nome e la versione dell'app. Niente distingue la tua copia dalle altre, e non viene inviato nulla sui tuoi file.

È spento finché non lo accendi. EyeCanSee lo chiede una volta, nella finestra del primo avvio; dopo lo trovi in **Strumenti > Opzioni… > Generale**, **Conta questa copia tra quelle in uso**. Senza rete non succede niente: nessun messaggio e nessuna attesa.
