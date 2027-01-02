#!/usr/bin/env bash
# The demo home of tools/shots.sh: $1 = test files (notes/test-files, the developer's private
# collection: the public zips of the `test-files` release hold other files), $2 = work folder, where it
# makes home/demo, disks/<name> (the contents of the made-up USB stick and external disk),
# settings.json and servers.json. Only files free to show (tools/shots/SOURCES.txt); folders with
# neutral names, servers made up (example.com). $3, if that file is there: the names of folders,
# disks, bookmarks and servers in the language of the pictures (tools/shots/names.<code>.txt).
set -euo pipefail
FILES=$1; WORK=$2; NAMES=${3:-}
D=$WORK/home/demo
H=$D/Pictures/Holiday
mkdir -p "$D"/{Desktop,Downloads,Music,Videos,.cache,.local/share} "$H/Mountains" "$H/Flowers" \
    "$D/Pictures/Phone backup" "$D/Documents/3D models" "$D/Documents/Drawings"
P=$FILES/foto-video
# The 13 photos (not "Ocean waves": no known source), six in two subfolders, and two videos in
# Holiday; three videos in Videos.
for f in "$P"/*.jpg; do cp "$f" "$H/"; done
mv "$H/Denali.jpg" "$H/North Cascades.jpg" "$H/Wilder Kaiser.jpg" "$H/Mountains/"
mv "$H/Apple blossoms.jpg" "$H/Orchid.jpg" "$H/Flowers in a vase.jpg" "$H/Flowers/"
for v in "Bees on flowers" "Flowers" "Earth from space"; do cp "$P/$v.webm" "$D/Videos/"; done
cp "$P/Bees on flowers.webm" "$P/Flowers.webm" "$H/"
# Copies with other names, for Find duplicates: three groups.
n=1
for f in Moth Iceberg Sunset; do cp "$P/$f.jpg" "$D/Pictures/Phone backup/IMG_000$n.jpg"; n=$((n + 1)); done
# The USB stick and the external disk (mounted in the namespace by tools/shots.sh).
S="$WORK/disks/USB STICK"
B=$WORK/disks/BACKUP/Pictures
mkdir -p "$S/Photos" "$S/Documents" "$B" "$WORK/disks/BACKUP/Videos"
n=101
for f in "Lake Sherburne" "North Cascades" "Grand Canyon" "Wilder Kaiser" "Apple blossoms" "Quebec City" Iceberg Moth; do
    cp "$P/$f.jpg" "$S/Photos/IMG_0$n.jpg"; n=$((n + 1))
done
# On the external disk a folder with EyeCanSee's own trash (as phones and servers have), one photo
# in it: the strip of the trash shows there without a phone, and nothing is deleted for it.
for f in Denali "Grand Canyon" Iceberg "Lake Sherburne" Orchid "Quebec City" Sunset Wilderness; do cp "$P/$f.jpg" "$B/"; done
mkdir -p "$B/.EyeCanSee-trash"
cp "$P/Moth.jpg" "$B/.EyeCanSee-trash/"
for m in Avocado Lantern ToyCar; do cp "$FILES/3d/gltf/$m.glb" "$D/Documents/3D models/"; done
# A flat plan of ours (tools/shots/Flat.dxf); the cad scene saves it as DWG with Export drawing.
cp "$(dirname "$0")/Flat.dxf" "$D/Documents/Drawings/"
# A PDF of ours for the pdf scene (#396): four of the Holiday photos on white A4 sheets, no words,
# made with ImageMagick at 150 dpi.
mkdir -p "$WORK/pdf"
n=1
for f in "Quebec City" Denali Orchid Iceberg; do
    magick -size 1240x1754 xc:white \( "$P/$f.jpg" -resize 1040x1500 \) -gravity center -composite "$WORK/pdf/$n.png"
    n=$((n + 1))
done
magick "$WORK"/pdf/{1,2,3,4}.png -units PixelsPerInch -density 150 "$D/Documents/Brochure.pdf"
# A PDF with text for the scene site/pdf (docs/screenshots/pdf.png): a made-up travel booklet written
# in PostScript (tools/shots/travel.ps), with four of the Holiday photos 1400 pixels wide, made into
# an A4 PDF by Ghostscript, which may read only those four files.
mkdir -p "$WORK/travel"
for f in "Quebec City" Iceberg Denali "Lake Sherburne"; do
    magick "$P/$f.jpg" -resize 1400x -quality 88 "$WORK/travel/${f// /_}.jpg"
done
ps=$(realpath "$(dirname "$0")/travel.ps")
out="$(realpath "$D/Documents")/Travel notes.pdf"
(cd "$WORK/travel" && gs -q -sDEVICE=pdfwrite -sPAPERSIZE=a4 --permit-file-read=Quebec_City.jpg \
    --permit-file-read=Iceberg.jpg --permit-file-read=Denali.jpg --permit-file-read=Lake_Sherburne.jpg \
    -o "$out" "$ps")
# A scanned PDF for the scene ocr (#507), in English and in Italian, each scene opens its own: three
# sheets of made-up notes of a made-up garden club, a little crooked as on a scanner, and no text in
# the PDF. Made with ImageMagick at 150 dpi.
mkdir -p "$WORK/scan"
sheet() {  # <picture> <title> <text>
    magick -size 1240x1754 xc:'#fbfaf5' -fill '#26231f' -background none -gravity north \
        \( -font Liberation-Serif-Bold -pointsize 54 -size 940x -gravity west caption:"$2" \) -gravity north -geometry +0+150 -composite \
        \( -font Liberation-Serif -pointsize 34 -interline-spacing 12 -size 940x -gravity west caption:"$3" \) -gravity north -geometry +0+270 -composite \
        -background '#fbfaf5' -rotate 0.7 -gravity center -crop 1240x1754+0+0 +repage -blur 0x0.5 -quality 85 "$1"
}
sheet "$WORK/scan/en1.jpg" "The Green Bench garden club" "Notes of the spring meeting

The tulips along the north wall came out two weeks early. We agreed to move the compost away from the gate, and to paint the bench again before the summer.

Seeds to order: basil, parsley, sunflowers and sweet peas. The watering cans are in the shed, on the second shelf.

The next walk goes up to the lake and back. Bring a hat, a bottle of water and something to share for lunch.

If it rains we meet in the greenhouse, and sort the pots by size."
sheet "$WORK/scan/en2.jpg" "Work for the summer" "Water the beds early in the morning, or after sunset. The tomatoes need a stake each, and the lavender is cut when its flowers fade."
sheet "$WORK/scan/en3.jpg" "Work for the autumn" "Collect the leaves for the compost, and plant the bulbs before the first frost."
sheet "$WORK/scan/it1.jpg" "Il club della Panchina Verde" "Appunti della riunione di primavera

I tulipani lungo il muro a nord sono fioriti con due settimane di anticipo. Abbiamo deciso di spostare il compost lontano dal cancello, e di ridipingere la panchina prima dell'estate.

Semi da ordinare: basilico, prezzemolo, girasoli e piselli odorosi. Gli annaffiatoi sono nel capanno, sul secondo ripiano.

La prossima passeggiata arriva al lago e torna indietro. Portate un cappello, una bottiglia d'acqua e qualcosa da dividere per pranzo.

Se piove ci troviamo nella serra, a mettere in ordine i vasi."
sheet "$WORK/scan/it2.jpg" "Lavori per l'estate" "Annaffiare le aiuole la mattina presto, o dopo il tramonto. Ogni pomodoro ha bisogno di un sostegno, e la lavanda si taglia quando i fiori sbiadiscono."
sheet "$WORK/scan/it3.jpg" "Lavori per l'autunno" "Raccogliere le foglie per il compost, e piantare i bulbi prima della prima gelata."
magick "$WORK"/scan/en{1,2,3}.jpg -units PixelsPerInch -density 150 "$D/Downloads/Scan.pdf"
magick "$WORK"/scan/it{1,2,3}.jpg -units PixelsPerInch -density 150 "$D/Downloads/Scansione.pdf"
# A photo with its real place for the metadata panel: a phone's raw file from raw.pixls.us (CC0),
# above Lake Garda, with the GPS position, altitude and date the phone wrote.
cp "$FILES/formati/RAW/Google - Pixel 6 Pro - 16bit (4-3).dng" "$H/Lake Garda.dng"
# Two 360° panoramas taken by drones, with their Photo Sphere tags (GPano), for the 360° view, both
# from Wikimedia Commons (CC0).
mkdir -p "$D/Pictures/Panoramas"
cp "$FILES/panorami/drone-den-bosch-1-360.jpg" "$D/Pictures/Panoramas/Lake panorama.jpg"
cp "$FILES/panorami/drone-den-bosch-360.jpg" "$D/Pictures/Panoramas/Drone sphere.jpg"
# A video with chapters, for the player's bar (#374): Bees on flowers with six chapters, made with
# ffmpeg (copied, not encoded again), alone in a folder no other scene opens.
mkdir -p "$D/Documents/Lesson"
printf ';FFMETADATA1\n' > "$WORK/chapters.txt"
for i in 0 1 2 3 4 5; do
    printf '[CHAPTER]\nTIMEBASE=1/1000\nSTART=%d\nEND=%d\ntitle=Part %d\n' $((i * 16700)) $(((i + 1) * 16700)) $((i + 1)) >> "$WORK/chapters.txt"
done
ffmpeg -loglevel error -y -i "$P/Bees on flowers.webm" -i "$WORK/chapters.txt" -map 0 -map_metadata 1 -map_chapters 1 -c copy "$D/Documents/Lesson/Bees, in chapters.mkv"
# A video with subtitles in Italian and English and its audio in two languages, for the subtitles
# and the audio tracks (#193): Bees on flowers (copied, not encoded again), with two silent audio
# tracks (the scenes play no sound), alone in a folder no other scene opens.
mkdir -p "$D/Documents/Film"
printf '1\n00:00:00,500 --> 00:01:40,000\nBees at work among the flowers\n' > "$WORK/bees.en.srt"
printf '1\n00:00:00,500 --> 00:01:40,000\nApi al lavoro tra i fiori\n' > "$WORK/bees.it.srt"
ffmpeg -loglevel error -y -i "$P/Bees on flowers.webm" -i "$WORK/bees.it.srt" -i "$WORK/bees.en.srt" \
    -f lavfi -t 101 -i anullsrc=r=48000:cl=stereo -f lavfi -t 101 -i anullsrc=r=48000:cl=stereo \
    -map 0:v -map 3:a -map 4:a -map 1 -map 2 -c:v copy -c:a aac -c:s srt -shortest \
    -metadata:s:a:0 language=ita -metadata:s:a:1 language=eng -metadata:s:s:0 language=ita -metadata:s:s:1 language=eng \
    -disposition:s:0 0 -disposition:s:1 0 "$D/Documents/Film/Bees, with subtitles.mkv"
# A PDF that asks a password to be opened (#425): the locked file of the PDF engine's tests (ours,
# two pages of test text), with a long name, alone in a folder no other scene opens.
mkdir -p "$D/Documents/Contracts"
cp "$(dirname "$0")/../../pdf-engine/src/fixtures/locked-r6.pdf" \
    "$D/Documents/Contracts/Tenancy agreement for the flat in Quebec City, signed by both parties.pdf"
# The folder of the FTP server of the scenes with `ftp-server` (tools/shots.sh): the 13 photos.
mkdir -p "$WORK/ftp/Photos"
cp "$P"/*.jpg "$WORK/ftp/Photos/"
# The made-up phone of the scenes with `virtual-phone` (src/shots.rs): the usual folders of a
# phone, ten photos of the camera with a phone's names, a video in Download.
F=$WORK/phone
mkdir -p "$F/DCIM/Camera" "$F/Documents" "$F/Download" "$F/Movies" "$F/Music" "$F/Pictures"
n=10
for f in Denali "Grand Canyon" Iceberg "Lake Sherburne" Moth Orchid "Quebec City" Sunset Wilderness "Apple blossoms"; do
    cp "$P/$f.jpg" "$F/DCIM/Camera/IMG_20250714_1830$n.jpg"; n=$((n + 3))
done
cp "$P/Bees on flowers.webm" "$F/Download/"
# One date for all, as if copied from the camera after a holiday (the copies a day later).
find "$D" "$WORK/disks" "$WORK/ftp" "$F" -type f -exec touch -d "2025-07-14 18:30" {} +
find "$D/Pictures/Phone backup" -type f -exec touch -d "2025-07-15 09:12" {} +
# Nine photos and three videos (site/video-convert), dated one minute apart in this order, so that
# sorted by date the videos come in the last columns of the grid, beside Convert.
T="$D/Desktop/Trip"
mkdir -p "$T"
m=10
for f in "Lake Sherburne.jpg" "Grand Canyon.jpg" Iceberg.jpg Sunset.jpg "Bees on flowers.webm" \
        "Earth from space.webm" "Quebec City.jpg" Moth.jpg Denali.jpg "Apple blossoms.jpg" Orchid.jpg \
        Flowers.webm; do
    cp "$P/$f" "$T/" && touch -d "2025-07-14 19:$m" "$T/$f"; m=$((m + 1))
done
# The folders too: the details view shows their date.
find "$D" "$WORK/disks" "$WORK/ftp" "$F" -type d -exec touch -d "2025-07-14 18:30" {} +
# The first-start window closed already: started on a folder, it would come over the grid.
cat > "$WORK/settings.json" <<'JSON'
{"check_updates": false, "tips": false, "theme": "dark", "remember_location": false, "window_start": "normal", "meta_collapsed": true,
 "welcome_seen": true, "addons_offered": ["libmpv", "ffmpeg", "occt", "magick", "pdf-engine", "tesseract"], "count_copy": false}
JSON
# The bookmarks, only in the scenes with the line `bookmarks` (tools/shots.sh): with one, the left
# panel has a Bookmarks block at the top (#351), and every other picture of it would change.
cat > "$WORK/bookmarks.json" <<'JSON'
[{"name": "Holiday", "address": "/home/demo/Pictures/Holiday"},
 {"name": "3D models", "address": "/home/demo/Documents/3D models"},
 {"name": "Photo archive", "address": "sftp://demo@photos.example.com/Pictures/"}]
JSON
cat > "$WORK/servers.json" <<'JSON'
[{"name": "Photo archive", "scheme": "sftp", "host": "photos.example.com", "port": 22, "user": "demo", "folder": "Pictures"},
 {"name": "Home NAS", "scheme": "ftp", "host": "nas.example.com", "user": "demo", "folder": ""}]
JSON
# The names in the language of the pictures: folders (the deepest first), then what the settings
# and the servers call them.
if [[ -f $NAMES ]]; then
    while IFS=$'\t' read -r en own; do
        [[ -n $en && -n $own ]] || continue
        find "$D" "$WORK/disks" -depth -type d -name "$en" -execdir mv -T {} "$own" \;
        sed -E -i -e "s,/$en(/|\"),/$own\\1,g" -e "s,\"$en\",\"$own\",g" "$WORK/settings.json" "$WORK/bookmarks.json" "$WORK/servers.json"
    done < "$NAMES"
fi
