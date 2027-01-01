# Scheda video

EyeCanSee disegna la finestra, le foto e i video con la scheda video del computer. Questa pagina dice quale scheda sta usando, e che cosa fare se EyeCanSee non parte o è lento.

## La scheda in uso

**Aiuto > Informazioni su EyeCanSee** mostra la scheda in uso, se è dedicata o integrata, come ci disegna EyeCanSee (Vulkan, OpenGL o DirectX 12) e il suo driver. **Copia (per segnalare un problema)** lo mette negli appunti, da incollare quando ci segnali un problema.

Se dice **processore (senza scheda video)**, EyeCanSee funziona ma è più lento, soprattutto con le immagini grandi, i video e i modelli 3D. Aggiorna il driver della scheda video:

- su Windows, dal sito del produttore del PC (per un portatile o un PC già assemblato) o della scheda (Intel, AMD, NVIDIA);
- su Linux, con gli aggiornamenti della tua distribuzione (i pacchetti Mesa, o il driver NVIDIA).

Su Windows, dopo l'aggiornamento scegli **Vulkan** in **Strumenti > Opzioni… > Aspetto** per riprovare la scheda. Se ora la scheda disegna con DirectX 12, EyeCanSee torna da solo a usarla.

## Su Windows EyeCanSee si chiude a ogni avvio

Può essere il driver Vulkan della scheda a fermarlo. EyeCanSee disegna con DirectX 12, a meno che nelle [Opzioni](options.md) sia scelto **Vulkan**. Se un avvio con Vulkan si interrompe prima di mostrare la finestra, avvia di nuovo EyeCanSee: torna da solo a DirectX 12.

Se ancora non parte, o hai una versione precedente alla 0.78, fai una di queste cose:

- Cerca "variabili d'ambiente" nel menu Start, aggiungi a quelle del tuo account la variabile `WGPU_BACKEND` con il valore `dx12`, e avvia di nuovo EyeCanSee.
- Con l'installer o lo zip, apri `%APPDATA%\eyecansee\settings.json` e togli la riga `"graphics": "vulkan"`.
- Con la copia del Microsoft Store, scegli **Impostazioni > App > App installate > EyeCanSee > Opzioni avanzate > Reimposta**. Toglie anche le impostazioni e le miniature di EyeCanSee.

Poi aggiorna il driver della scheda, come sopra.

## Su Linux la finestra non si apre

Un messaggio lo dice, con l'errore. Le cose da controllare:

- Aggiorna i driver della scheda video con gli aggiornamenti della tua distribuzione (i pacchetti Mesa, o il driver NVIDIA).
- Con una scheda NVIDIA e il driver di NVIDIA, avvia EyeCanSee senza la variabile d'ambiente `WGPU_BACKEND=gl`.
- Avvia EyeCanSee dal desktop: un terminale raggiunto via SSH non ha uno schermo su cui aprire la finestra.
