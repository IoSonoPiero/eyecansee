# Modelli 3D

I modelli 3D compaiono nella griglia insieme alle foto, con un'immagine del modello come miniatura. Nel visore li disegna la scheda video, e puoi girarli e guardarli da ogni lato. Mentre un modello si legge, il visore mostra lo sfondo della vista 3D con un cerchio che gira e **Caricamento del file in corso…**, finché il modello compare.

![Modelli 3D](../img/model-3d.webp)

## Quali modelli

- **STL**, **3MF** e **AMF** (stampa 3D), **OBJ** (con i colori dei suoi materiali, dal file `.mtl` accanto), **PLY** (anche scansioni 3D; le nuvole di punti si vedono a puntini).
- **glTF** (`.glb`, e `.gltf` con i suoi file), **FBX**, **Collada** (`.dae`, `.zae`), **3DS**, **OFF**, **VRML** e **X3D**.
- **IFC**: modelli di edifici (muri, solai, finestre, strutture) nei loro colori.
- **STEP**, **IGES** e **BREP**, i modelli solidi dei programmi CAD meccanici. Hanno bisogno del motore CAD, da scaricare una volta sola: lo propone il primo che apri, e anche il pulsante rosso **Scarica il motore CAD** nella barra dei menu. Fino ad allora la loro miniatura è un cubo ![Modello CAD](icon://color-model) con una freccia di scaricamento. Vedi [Componenti aggiuntivi](components.md). Un assieme STEP diviso in più file si apre intero solo se i file dei pezzi sono nella stessa cartella del file aperto; gli altri pezzi mancano, e la barra di stato lo dice. Lo dicono anche **Salva come…** ed **Esporta come modello 3D…**: il file nuovo non li contiene. Da un telefono o da un server si apre solo l'assieme, senza i pezzi: per vederli copia la cartella sul computer.

Un `.gltf` senza accanto il suo file dei dati (di solito `.bin`) non si apre: il visore dice quale file manca. EyeCanSee legge quel file solo dalla cartella del modello o da una cartella al suo interno: quando il modello lo cerca in una cartella sopra, in un percorso completo o su internet, il visore lo dice e nomina il file. Non si apre nemmeno un modello con i dati interni al file rovinati, o un `.glb` senza il suo blocco di dati, e il visore dice quale dei due casi è. Un `.glb` tagliato, come dopo uno scaricamento o una copia interrotti, non si apre: il visore dice che il file è incompleto e, quando il file dice quanto dovrebbe essere grande, indica quella dimensione e quella che ha davvero.

Un modello con moltissimi triangoli non si apre. EyeCanSee apre i file PLY binari fino a 50 milioni di triangoli; i file STL binari, `.glb`, `.gltf`, 3DS, OFF, Collada, VRML, X3D e FBX fino a 20 milioni; i file OBJ, 3MF, PLY in testo e STL in testo, che per essere letti chiedono più memoria, fino a 10 milioni; i file AMF e IFC fino a 5 milioni. I file del motore CAD (STEP, IGES, BREP) arrivano a 5 milioni. Nei file OBJ, 3MF, AMF, PLY, STL, 3DS e glTF (`.glb`, `.gltf`) i triangoli si contano prima che il modello riempia la memoria, così un file più grande viene rifiutato subito; gli altri formati vengono letti prima che i loro triangoli si possano contare. Una nuvola di punti, i cui punti sono disegnati ciascuno come un piccolo solido, si apre fino a 2,5 milioni di punti da un file PLY in testo e fino a 12,5 milioni da uno binario. Un modello più grande non si apre, e il visore dice quanti triangoli permette il suo formato. Alcuni file rari vengono rifiutati anche sotto il limite del loro formato, perché per leggerli servirebbe troppa memoria: per esempio certi file 3MF, AMF e PLY in testo in cui ogni triangolo ha tre punti suoi invece di condividerli con i vicini. Per questi il visore dice che per aprire il file servirebbe troppa memoria. Nella griglia, al posto della sua miniatura c'è ![Troppo grande per la miniatura](icon://color-model) con la scritta **Troppo grande per la miniatura**.

Il motore CAD (STEP, IGES, BREP) lavora per conto suo e viene fermato se un modello richiede più di 120 secondi (15 secondi per la sua miniatura) o più di 4 GB di memoria: il visore lo dice e tutto il resto continua a funzionare. Nella griglia un modello così ha ![Troppo grande per la miniatura](icon://color-model) con la scritta **Troppo grande per la miniatura**.

L'elenco completo è in [Formati supportati](formats.md).

## Guardare un modello

Fai doppio clic su un modello, oppure selezionalo e premi **Invio**.

| Tasto o mouse | Cosa fa |
|---|---|
| Frecce, o trascinare | Girano il modello (tenendo premuta una freccia continua a girare) |
| **Maiusc + trascinare**, o trascinare col tasto centrale | Spostano il modello nella finestra |
| Rotellina, + e − | Ingrandiscono e rimpiccioliscono |
| 0 | Torna alla vista di partenza |
| M | Misura |
| S | Sezione |
| Pag↓, Spazio | File successivo |
| Pag↑, Backspace | File precedente |
| Inizio, Fine | Primo, ultimo file |
| Esc | Torna alla griglia |
| Doppio clic | Torna alla griglia, oppure schermo intero e ritorno, come scelto nelle [Opzioni](options.md) |
| F11 | Schermo intero: solo il modello |

Qui le frecce girano il modello, quindi non cambiano file. Il pulsante **Tasti** nella barra di stato elenca questi tasti; con la Misura accesa, i tasti della Misura.

In alto a destra gli assi del file (X rosso, Y verde, Z blu) girano col modello, come nei programmi CAD. La barra di stato mostra quanti triangoli ha il modello, l'ingrandimento e, mentre si muove, quanti fotogrammi al secondo vengono disegnati.

## Misurare

**M**, o **Visualizza > Misura**, accende lo strumento Misura: la barra di stato, su un'etichetta gialla che comincia con **Misura**, mostra l'ingombro del modello lungo X, Y e Z, la sua superficie e il suo volume. Il volume c'è solo per un modello chiuso (ogni spigolo condiviso da due triangoli, come deve essere un modello per la stampa 3D) con le facce girate tutte nello stesso verso; altrimenti la barra di stato dice quanti spigoli sono aperti, o quanti spigoli stanno tra facce girate in versi opposti. L'ingombro conta solo i punti dei triangoli: i punti che un file tiene senza disegnarli restano fuori. Un file salvato di nuovo con lo stesso nome viene misurato di nuovo quando si rilegge. Fai clic su due punti del modello per misurarne la distanza, scritta accanto al puntatore e nella barra di stato; un terzo clic ricomincia. Le misure sono nell'unità del file quando il formato o il file la indica (glTF, IFC, X3D e VRML in metri, STEP e IGES in millimetri, 3MF e AMF come dicono); STL, OBJ, PLY e altri non hanno unità, e la barra di stato lo dice, tranne gli STL, OBJ e PLY salvati da EyeCanSee, che la scrivono in cima al file. **Copia** nella barra di stato, o **Ctrl + C**, mette i risultati negli appunti; **Esc** cancella i punti, **Esc** di nuovo o **M** chiudono lo strumento. Trascinare gira ancora il modello.

## Sezione

**S** taglia il modello con un piano, per vederci dentro: ciò che sta oltre il piano non si vede, e dove il piano attraversa il solido è riempito di rosso, così pareti e spessori risaltano. Il piano parte dal centro del modello, attraverso Z per un modello con Z in alto (per un edificio IFC, la pianta del piano che attraversa), altrimenti attraverso Y. La barra di stato mostra l'asse e dove sta il piano, in percentuale (da una faccia del modello all'altra) e come distanza dalla prima faccia. Ha anche un cursore che sposta il piano, con una tacca ogni decimo del modello. Puoi usare anche i tasti:

- **X**, **Y**, **Z**: l'asse che il piano attraversa;
- **Alt** e la rotellina del mouse, **,** e **.**, o il cursore nella barra di stato: spostano il piano;
- **F**: tiene l'altro lato;
- **S** di nuovo: il modello intero.

Mentre il piano si sposta, un rettangolo azzurro trasparente mostra per un attimo dove taglia, poi sparisce. Chiudendo il visore il taglio si toglie: riaperto, il modello torna intero.

**Salva come…** salva il modello con la sua sezione, come si vede. Il riempimento rosso c'è solo per i modelli chiusi (ogni spigolo condiviso da due triangoli, come deve essere un modello per la stampa 3D), in qualunque verso siano girati i loro triangoli: un modello con dei buchi nella superficie non ha un interno noto, quindi il suo taglio resta vuoto e la barra di stato lo dice.

## Cosa si vede

Si vedono i colori scritti nel file e, in molti formati, anche le immagini sulle superfici (texture). Un modello senza colori è grigio chiaro. I materiali dei modelli glTF (anche quelli più vecchi "specular-glossiness") e FBX, e dei modelli OBJ (il loro file `.mtl`), mostrano anche quanto una superficie è lucida o metallica, la luce che emette (una lampada) e i piccoli rilievi di una normal map. Le superfici curve sono morbide e gli spigoli restano netti, anche nei modelli che non salvano queste informazioni.

Un modello glTF che mette una sua parte in più punti della gerarchia, cosa che il formato non permette, mostra quella parte una volta sola, e la barra di stato lo dice. Lo dicono anche **Salva come…** ed **Esporta come modello 3D…**: il file nuovo contiene quella parte una volta sola.

Senza una scheda video che EyeCanSee possa usare, il modello lo disegna il processore, più lentamente: si gira, si ingrandisce, si misura e si taglia allo stesso modo, e ogni vista nuova arriva dopo un momento. Se il modello non si riesce a disegnare, il visore lo dice: girando o ingrandendo la vista si riprova.

## Salvare

- **Ctrl + Maiusc + S**, o **Salva come…** nel menu File o nel menu del clic destro del visore, salva il modello come si vede, come immagine, di almeno 1920 pixel sul lato lungo. Vedi [Salva come](save-as.md).
- **Esporta come modello 3D…** lo salva in un altro formato 3D. Vedi [Esportare i modelli 3D](model-export.md).

Le rotazioni e le riflessioni del menu Immagine non valgono per i modelli: un modello si gira col mouse e con le frecce.
