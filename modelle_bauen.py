#!/usr/bin/env python3
"""Zeichnet die mitgelieferten Cursor-Modelle als Farbvorlagen. Das Programm zeiger rechnet danach die Übergänge aus und packt alles nach modelle/.

Start: python3 modelle_bauen.py            Mit --blatt BILD entsteht nur eine Übersicht zum Ansehen.
"""
import json
import os
import struct
import subprocess
import sys
import tempfile
from multiprocessing import Pool
from pathlib import Path

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
import numpy as np
from PIL import Image
from PySide6.QtGui import QGuiApplication

from clean import *

GROESSEN = (24, 32, 48, 64, 96)
MS = 33
ZIEL = Path(__file__).resolve().parent / "modelle"
CLASSIC = pfeil(21, 22.5, .16, (4.2, 25.5), .35)
FENSTER = pfeil(21, 22.5, .13, (3.7, 25), .1)

# Jede Form kommt nur einmal vor, die Farbe wählt man in der App. Reihenfolge wie in der Galerie.
MODELLE = {
    "Classic": Design(CLASSIC, "klassisch", "bogen", laden_speichen),
    "Fenster": Design(FENSTER, "strich", "serif", laden_ring, rand=1.05, r=.1),
    "Soft": Design(pfeil(21.5, 22.5, .16, (4.8, 25.2), 1.6), "glatt", "bogen", laden_punkte, rand=1.4, r=1.2),
    "Flow": Design(pfeil(24, 23, .2, None, .5), "schlank", "serif", laden_bogen, r=.5),
    "Bubble": Design(pfeil(25, 25, .17, None, 2.2), "stufe", "strich", laden_kreis, rand=1.5, r=1.4),
    "Slim": Design(pfeil(24, 19, .2, (3.8, 27.5), .4), "bund", "kreuz", laden_uhr, rand=1.05, fein=True),
    "Kite": Design(pfeil(23, 24, .24, None, .9, 45, (4, 4)), "block", "strich", laden_orbit, fein=True),
    "Delta": Design(pfeil(23, 24, 0, None, 2), "kurz", "kurz", laden_puls, r=1.2),
    "Sichel": Design(sichel(), "schlank", "kugel", laden_doppelbogen, r=.6),
    "Split": Design(geteilt(), "stufe", "kugel", laden_balken, r=.4),
    "Tropfen": Design(tropfen(), "kurz", "kurz", laden_orbit, rand=1.4, r=1.6),
    "Flieger": Design(flieger(), "block", "strich", laden_doppelbogen, r=.6, fein=True),
    "Lang": Design(pfeil(20.5, 20, .22, (3, 28.5), .25), "strich", "kreuz", laden_sanduhr, rand=1.05, r=.2),
    "Breit": Design(pfeil(22.5, 28, .24, None, .8, None, (4, 3)), "klassisch", "fett", laden_balken, rand=1.4, r=.8),
    "Keil": Design(pfeil(26.5, 15.5, 0, None, .8), "bund", "serif", laden_puls, r=.3),
    "Bold": Design(CLASSIC, "glatt", "fett", laden_kuchen, rand=2.1, r=.8),
    "Doppel": Design(pfeil(20.5, 22.5, .16, (4.4, 24.5), .5, None, (6, 3.5)), "klassisch", "serif", laden_ring, rand=1.3, doppelt=True),
    "Kontur": Design(pfeil(22.5, 23.5, .18, (4.8, 26.2), .5), "glatt", "bogen", laden_speichen, hohl=2, rand=1),
    "Glas": Design(pfeil(24, 24.5, .2, None, 1.4), "glatt", "bogen", laden_kuchen, rand=1.5, r=1.2, dicht=.45),
    "Retro": Design(FENSTER, "strich", "serif", laden_sanduhr, r=0, pixel=True),
}

# Unsere Namen und alle Namen, unter denen Programme sie suchen
NAMEN = {
    "default": "left_ptr arrow top_left_arrow", "pointer": "hand1 hand2 pointing_hand", "text": "xterm ibeam",
    "vertical-text": "", "wait": "watch", "progress": "left_ptr_watch half-busy", "crosshair": "cross tcross cell plus",
    "move": "fleur all-scroll size_all", "grab": "openhand", "grabbing": "closedhand dnd-move dnd-none",
    "not-allowed": "forbidden crossed_circle circle no-drop dnd-no-drop", "help": "question_arrow whats_this left_ptr_help",
    "copy": "dnd-copy", "alias": "link dnd-link dnd-ask", "context-menu": "",
    "ew-resize": "e-resize w-resize left_side right_side sb_h_double_arrow h_double_arrow size_hor",
    "ns-resize": "n-resize s-resize top_side bottom_side sb_v_double_arrow v_double_arrow size_ver",
    "nwse-resize": "nw-resize se-resize top_left_corner bottom_right_corner size_fdiag bd_double_arrow",
    "nesw-resize": "ne-resize sw-resize top_right_corner bottom_left_corner size_bdiag fd_double_arrow",
    "col-resize": "split_h", "row-resize": "split_v", "zoom-in": "", "zoom-out": "",
}


def teilnamen():
    """{id: {Form: Name}} für das Pack-Bauen. Was genauso aussieht wie bei einem früheren Modell, steht nicht noch mal zur Wahl."""
    gesehen, teile = set(), {}
    for name, d in MODELLE.items():
        stil = (d.pixel, d.hohl, d.dicht, d.doppelt)
        teile[ident(name)] = {"pfeil": name}
        for form, art in (("hand", d.hand), ("text", d.text), ("warten", d.laden.__name__)):
            if (form, art, stil) not in gesehen:
                gesehen.add((form, art, stil))
                teile[ident(name)][form] = name
    return teile


def ident(name):
    return f"zeiger-{name.lower()}"


def xcursor(bilder):
    """Cursor-Datei aus [(Größe, hotspot_x, hotspot_y, ms, Bild)]"""
    kopf, teile, pos = [], [], 16 + 12 * len(bilder)
    for g, hx, hy, ms, bild in bilder:
        teile.append(struct.pack("<9I", 36, 0xFFFD0002, g, 1, *bild.size, hx, hy, ms) + bild.convert("RGBa").tobytes("raw", "BGRa"))
        kopf.append(struct.pack("<III", 0xFFFD0002, g, pos))
        pos += len(teile[-1])
    return b"Xcur" + struct.pack("<III", 16, 0x10000, len(bilder)) + b"".join(kopf + teile)


def faerben(bild, *farben):
    """Rot wird die erste Farbe, Grün die zweite. Dasselbe macht die App in src/xcursor.rs."""
    roh = np.asarray(bild.convert("RGBA")).copy()
    ziele = np.array([list(bytes.fromhex(f)) for f in farben], np.float32) / 255
    roh[..., :3] = np.clip(np.rint(roh[..., :2].astype(np.float32) @ ziele), 0, 255)
    return Image.fromarray(roh)


def bauen(auftrag):
    name, roh = auftrag
    app = QGuiApplication.instance() or QGuiApplication([])
    saetze = {g: MODELLE[name].satz(g) for g in GROESSEN}
    ordner = Path(roh) / ident(name)
    cursors = ordner / "cursors"
    cursors.mkdir(parents=True)
    (ordner / "index.theme").write_text(f"[Icon Theme]\nName={name}\nComment=Zeiger\nInherits=breeze_cursors\n")
    for cursor, andere in NAMEN.items():
        bilder = []
        for g in GROESSEN:
            reihe, (x, y) = saetze[g][cursor]
            bilder += [(g, x, y, MS if len(reihe) > 1 else 0, b) for b in reihe]
        (cursors / cursor).write_bytes(xcursor(bilder))
        for a in andere.split():
            (cursors / a).symlink_to(cursor)
    del app


def zeile(name):
    """Eine Zeile der Übersicht: schwarz groß und in echter Größe, weiß auf dunkel"""
    app = QGuiApplication.instance() or QGuiApplication([])
    gross, klein = MODELLE[name].satz(96, 5), MODELLE[name].satz(24, 5)
    bild = Image.new("RGB", (2000, 104), "#f2f2f5")
    bild.paste("#1d1d20", (1500, 0, 2000, 104))
    for i, c in enumerate(("default", "pointer", "text", "wait", "progress", "grab", "grabbing", "move", "ew-resize", "nwse-resize", "col-resize", "not-allowed", "help", "copy", "zoom-in")):
        b = faerben(gross[c][0][-1], "000000", "ffffff")
        bild.paste(b, (i * 99 + 4, 4), b)
        if i < 9:
            for farbe, y in ((("ffffff", "1d1d1f"), 14), (("000000", "ffffff"), 60)):
                b = faerben(klein[c][0][-1], *farbe)
                bild.paste(b, (1520 + i * 52, y), b)
    del app
    return bild


if __name__ == "__main__":
    ZIEL.mkdir(exist_ok=True)
    with Pool(8) as gruppe, tempfile.TemporaryDirectory() as roh:
        if "--blatt" in sys.argv:
            zeilen = gruppe.map(zeile, MODELLE, chunksize=1)
            blatt = Image.new("RGB", (2000, 106 * len(zeilen)), "#ffffff")
            for i, z in enumerate(zeilen):
                blatt.paste(z, (0, 106 * i))
            blatt.save(sys.argv[-1])
            sys.exit()
        gruppe.map(bauen, [(name, roh) for name in MODELLE], chunksize=1)
        subprocess.run([ZIEL.parent / "zeiger", "--bauen", roh], check=True)
    (ZIEL / "namen.json").write_text(json.dumps({ident(n): n for n in MODELLE}, ensure_ascii=False, indent=1))
    (ZIEL / "teile.json").write_text(json.dumps(teilnamen(), ensure_ascii=False, indent=1))
