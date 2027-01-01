#!/bin/bash
# Installiert Curz nur für dich, ohne Administratorrechte. Weg damit: installieren.sh --entfernen
set -euo pipefail
hier=$(cd "$(dirname "$0")" && pwd)
daten=$HOME/.local/share
ziel=$daten/curz
start=$daten/applications/zeiger.desktop # heißt wie die App-ID, sonst fehlt das Symbol in der Leiste
if [ "${1:-}" = --entfernen ]; then
    zusatz=$HOME/.local/lib64/qt6/plugins/kwin/effects/plugins
    for z in "$zusatz"/zeigerglas*.so; do
        [ -e "$z" ] || continue
        busctl --user call org.kde.KWin /Effects org.kde.kwin.Effects unloadEffect s "$(basename "$z" .so)" >/dev/null 2>&1 || true
        rm "$z"
    done
    rm -rf "$ziel" "$start" "$HOME/.config/plasma-workspace/env/curz.sh" "$HOME/.config/zeiger-ohne-glas"
    echo "Curz ist weg. Deine Cursor in ~/.icons sind noch da."
    exit
fi
[ "$hier" != "$ziel" ] || { echo "Bitte aus dem entpackten Download starten." >&2; exit 1; }
for p in fc-match kwriteconfig6 plasma-apply-cursortheme kdialog gio dbus-send; do
    command -v $p >/dev/null || echo "Hinweis: $p fehlt, ein Teil von Curz geht ohne nicht."
done
mkdir -p "$ziel" "$daten/applications" "$daten/fonts"
# Erst das alte Programm weg: eine laufende Datei lässt sich nicht überschreiben
rm -rf "$ziel/zeiger" "$ziel/modelle" "$ziel/glas" "$ziel/LICENSE"
cp -r "$hier"/{zeiger,modelle,glas,icon.svg,installieren.sh,README.md,LIZENZEN-DRITTER.txt} "$ziel/"
schrift='Inter-VariableFont_opsz,wght.ttf'
[ -e "$daten/fonts/$schrift" ] || cp "$hier/schrift/$schrift" "$daten/fonts/"
cat > "$start" <<ENDE
[Desktop Entry]
Type=Application
Name=Curz
GenericName=Cursor ändern
Comment=Mauszeiger aussuchen, ausprobieren und umstellen
Exec="$ziel/zeiger"
Icon=$ziel/icon.svg
Terminal=false
Categories=Utility;
Keywords=curz;cursor;maus;mauszeiger;
ENDE
echo "Fertig. Curz steht jetzt im Startmenü."
