#!/bin/bash
# Baut den Download: im Container mit altem glibc, damit er auch auf älteren Systemen läuft. Braucht podman.
set -euo pipefail
cd "$(dirname "$0")/.."
fassung=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
name=curz-$fassung-x86_64
bau=${BAU:-$HOME/.cache/curz-bau}
schrift="$HOME/.local/share/fonts/Inter-VariableFont_opsz,wght.ttf"
mkdir -p "$bau/bau"
# Speicher begrenzt, sonst friert ein PC mit 16 GB beim Bauen ein
podman run --rm --memory 3g -v "$PWD":/quelle:ro,z -v "$bau/bau":/bau:Z -w /quelle -e CARGO_TARGET_DIR=/bau/target \
    docker.io/library/rust:1-slim-bookworm cargo build --release --locked -j4
rm -rf "${bau:?}/$name"; mkdir -p "$bau/$name/schrift"
cp -r "$bau/bau/target/release/zeiger" modelle glas icon.svg README.md LICENSE paket/installieren.sh "$bau/$name/"
cp "$schrift" paket/Inter-OFL.txt "$bau/$name/schrift/"
cargo metadata --format-version 1 --locked --filter-platform x86_64-unknown-linux-gnu | python3 -c '
import json, sys, pathlib
texte = {}
for p in json.load(sys.stdin)["packages"]:
    if p["name"] == "zeiger": continue
    wer = "{name} {version} ({license})".format(**p)
    ordner = pathlib.Path(p["manifest_path"]).parent
    funde = [f for f in sorted(ordner.iterdir()) if f.is_file() and f.name.upper().startswith(("LICEN", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE"))]
    for t in [f.read_text(errors="replace").strip() for f in funde] or ["(ohne eigene Lizenzdatei, siehe crates.io)"]: texte.setdefault(t, []).append(wer)
for t, wer in texte.items(): print("=" * 80, *wer, "", t, "", sep="\n")
' > "$bau/$name/LIZENZEN-DRITTER.txt"
if grep -aqF "$HOME" "$bau/$name/zeiger"; then echo "Im Programm steht dein Ordnerpfad" >&2; exit 1; fi
tar -C "$bau" --owner=0 --group=0 --numeric-owner -czf "$bau/$name.tar.gz" "$name"
(cd "$bau" && sha256sum "$name.tar.gz" | tee "$name.tar.gz.sha256")
