#!/bin/bash
# Baut den KWin-Zusatz passend zum installierten KWin, ohne Administratorrechte.
# Nach jedem KWin-Update einmal neu laufen lassen: der alte Zusatz wird dann von KWin nicht mehr geladen.
set -euo pipefail
hier=$(cd "$(dirname "$0")" && pwd)
ziel=$HOME/.local/lib64/qt6/plugins/kwin/effects/plugins
bau=$(mktemp -d); trap 'rm -rf "$bau"' EXIT
mkdir "$bau/kopf"
fassung=$(rpm -q --qf '%{version}-%{release}.%{arch}' kwin-libs)
# Nur Fedoras eigene Quellen und keine Eingabe, sonst wartet dnf unsichtbar auf eine Rückfrage
dnf download -q --repo=fedora --repo=updates --destdir "$bau" "kwin-devel-$fassung" </dev/null
(cd "$bau/kopf" && rpm2cpio "$bau/kwin-devel-$fassung.rpm" | cpio -idm --quiet)
cmake -S "$hier" -B "$bau/bau" -DKOPF="$bau/kopf/usr/include/kwin" >/dev/null
cmake --build "$bau/bau" -j"$(nproc)" >/dev/null
# KWin behält jede geladene Datei bis zum Abmelden im Speicher. Unter neuem Namen lädt es die neue Fassung sofort.
name=zeigerglas-$(date +%Y%m%d-%H%M%S)
mkdir -p "$ziel"
kwin() { busctl --user call org.kde.KWin /Effects org.kde.kwin.Effects "$1" s "$2"; }
for alt in "$ziel"/zeigerglas*.so; do
    [ -e "$alt" ] || continue
    kwin unloadEffect "$(basename "$alt" .so)" >/dev/null || true
    rm "$alt"
done
cp "$bau/bau/zeigerglas.so" "$ziel/$name.so"
kwin loadEffect "$name" >/dev/null || true
echo "Fertig: $ziel/$name.so (KWin $fassung), geladen: $(kwin isEffectLoaded "$name" || true)"
