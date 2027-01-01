"""Zeichnet die Cursor: einfarbig, überall gleich dicker Rand, Kanten auf ganzen Pixeln.

Alle Maße liegen auf einem Feld von 32 × 32. Jede Größe wird eigens gerechnet, nicht verkleinert.
"""
import math

import cv2
import numpy as np
from PIL import Image
from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QImage, QPainter, QPainterPath, QPainterPathStroker, QTransform

cv2.setNumThreads(1)  # gerechnet wird schon in mehreren Prozessen


# --- Wege ---------------------------------------------------------------------------

def vieleck(punkte, r=0.0):
    """Geschlossenes Vieleck, dessen Ecken mit Radius r abgerundet sind."""
    w, n = QPainterPath(), len(punkte)
    for i, (x, y) in enumerate(punkte):
        enden = []
        for nx, ny in (punkte[i - 1], punkte[(i + 1) % n]):
            d = math.hypot(nx - x, ny - y)
            k = min(r, d * .48) / d
            enden.append(QPointF(x + (nx - x) * k, y + (ny - y) * k))
        w.lineTo(enden[0]) if i else w.moveTo(enden[0])
        w.quadTo(QPointF(x, y), enden[1])
    w.closeSubpath()
    return w


def strich(*punkte):
    w = QPainterPath(QPointF(*punkte[0]))
    for q in punkte[1:]:
        w.lineTo(*q)
    return w


def kreis(x, y, r):
    w = QPainterPath()
    w.addEllipse(QPointF(x, y), r, r)
    return w


def kasten(x, y, b, h, r=0.0):
    w = QPainterPath()
    w.addRoundedRect(QRectF(x, y, b, h), r, r)
    return w


def dreh(w, grad, x=16, y=16, sx=1.0, sy=None):
    """Dreht und skaliert um den Punkt (x, y)."""
    t = QTransform()
    t.translate(x, y)
    t.rotate(grad)
    t.scale(sx, sx if sy is None else sy)
    t.translate(-x, -y)
    return t.map(w)


def dick(w, breite):
    s = QPainterPathStroker()
    s.setWidth(breite)
    s.setCapStyle(Qt.PenCapStyle.RoundCap)
    s.setJoinStyle(Qt.PenJoinStyle.RoundJoin)
    return s.createStroke(w).simplified()


class Feld:
    """Eine Zielgröße. px(v) rückt ein Maß auf ganze Pixel, halb(v) auf die Pixelmitte."""
    def __init__(self, g, rand):
        self.g, self.s = g, g / 32
        self.fein = max(5, round(480 / g))
        self.rand = max(1, round(rand * self.s * 2) / 2)  # Randbreite in Pixeln

    def px(self, v):
        return round(v * self.s) / self.s

    def breit(self, v):
        """Strichstärke: ganze Pixel, mindestens einer"""
        return max(1, round(v * self.s)) / self.s

    def mitte(self, v, breite):
        """Mittellinie eines Strichs, dessen beide Kanten auf Pixeln liegen"""
        return self.px(v - breite / 2) + breite / 2

    def maske(self, *wege):
        n = self.g * self.fein
        b = QImage(n, n, QImage.Format.Format_Grayscale8)
        b.fill(0)
        p = QPainter(b)
        p.scale(n / 32, n / 32)
        for w in wege:
            w = QPainterPath(w)
            w.setFillRule(Qt.FillRule.WindingFill)
            p.fillPath(w, Qt.GlobalColor.white)
        p.end()
        return np.frombuffer(b.constBits(), np.uint8).reshape(n, b.bytesPerLine())[:, :n] > 127

    def weiten(self, m, r):
        """Maske um r Maßeinheiten wachsen (oder mit negativem r schrumpfen) lassen, rund"""
        d = abs(r) * self.s * self.fein
        if d < .5:
            return m
        if r > 0:
            return cv2.distanceTransform((~m).astype(np.uint8), cv2.DIST_L2, 5) <= d
        return cv2.distanceTransform(m.astype(np.uint8), cv2.DIST_L2, 5) > d

    def kehlen(self, m, r):
        """Rundet einspringende Ecken aus, Spitzen bleiben"""
        return self.weiten(self.weiten(m, r), -r)

    def anteil(self, m):
        return cv2.resize(m.astype(np.float32), (self.g, self.g), interpolation=cv2.INTER_AREA)

    def bild(self, form, farbe, kontur, linien=None, ebenen=None, dicht=1.0, doppelt=False):
        """form: Maske. linien: Maske in Randfarbe auf der Form. dicht: Deckkraft der Füllung.
        ebenen statt form: [{m: Maske, a: Deckkraft, farbe, rand: ja/nein, linien}] von unten nach oben."""
        rgb = lambda c: np.array([int(c[i:i + 2], 16) for i in (1, 3, 5)], np.float32)
        aus = np.zeros((self.g, self.g, 4), np.float32)
        for e in ebenen or [{"m": form, "linien": linien}]:
            m, l = e["m"], e.get("linien")
            aussen = self.anteil(self.weiten(m, self.rand / self.s)) if e.get("rand", True) else self.anteil(m)
            innen = self.anteil(m & ~l if l is not None else m)
            strich_ = aussen - innen
            if doppelt and e.get("rand", True):  # feine Linie in der Füllfarbe ganz außen herum
                ganz = self.anteil(self.weiten(m, (self.rand + max(1, round(self.s * .8))) / self.s))
                aus = np.dstack([rgb(farbe) * (ganz - aussen)[..., None], (ganz - aussen) * 255]) * e.get("a", 1) + aus * (1 - ganz[..., None] * e.get("a", 1))
            teil = np.dstack([rgb(kontur) * strich_[..., None] + rgb(e.get("farbe", farbe)) * (innen * dicht)[..., None], (strich_ + innen * dicht) * 255]) * e.get("a", 1)
            # Wo eine neue Form liegt, verschwindet die darunter, auch wenn die Füllung durchsichtig ist
            aus = teil + aus * (1 - aussen[..., None] * e.get("a", 1))
        return Image.frombuffer("RGBa", (self.g, self.g), np.clip(np.rint(aus), 0, 255).astype(np.uint8).tobytes(), "raw", "RGBa", 0, 1).convert("RGBA")


class Pixelfeld(Feld):
    """Zeichnet alles mit harten Pixeln auf einem groben Raster und vergrößert es ganzzahlig"""
    def __init__(self, g, rand):
        super().__init__(24, rand)
        self.ziel, self.mal = g, {24: 1, 32: 1, 48: 2, 64: 2, 96: 4}[g]
        self.rand = 1

    def anteil(self, m):
        return (super().anteil(m) >= .5).astype(np.float32)

    def weiten(self, m, r):
        if abs(r * self.s - 1) > .01:
            return super().weiten(m, r)
        grob = cv2.resize(m.astype(np.float32), (self.g, self.g), interpolation=cv2.INTER_AREA) >= .5
        kreuz = np.array([[0, 1, 0], [1, 1, 1], [0, 1, 0]], np.uint8)
        return np.kron(cv2.dilate(grob.astype(np.uint8), kreuz), np.ones((self.fein,) * 2, np.uint8)) > 0

    def bild(self, *a, **k):
        b = super().bild(*a, **k)
        aus = Image.new("RGBA", (self.ziel,) * 2)
        aus.paste(b.resize((self.g * self.mal,) * 2, Image.Resampling.NEAREST))
        return aus


# --- Pfeile: symmetrisch um ihre Achse, linke Kante senkrecht --------------------

def pfeil(lang, halb=22.5, kerbe=.0, stiel=None, r=.5, achse=None, ab=(5, 2.5)):
    """lang: Kantenlänge. halb: halber Spitzenwinkel. kerbe: wie tief die Rückseite eingezogen ist, 0 bis 1.
    stiel: (Breite, Länge ab Spitze). achse: Drehung, sonst steht die linke Kante senkrecht."""
    w = math.radians(halb)
    tief, breit = lang * math.cos(w), lang * math.sin(w)
    innen = tief * (1 - kerbe)
    punkte = [(0, 0), (breit, tief)]
    if stiel:
        b = stiel[0] / 2
        y = tief + (innen - tief) * (1 - b / breit)
        punkte += [(b, y), (b, stiel[1]), (-b, stiel[1]), (-b, y)]
    elif kerbe:
        punkte += [(0, innen)]
    punkte += [(-breit, tief)]
    t = math.radians(-(halb if achse is None else achse))
    return lambda f: vieleck([(f.px(ab[0]) + x * math.cos(t) - y * math.sin(t), f.px(ab[1]) + x * math.sin(t) + y * math.cos(t)) for x, y in punkte], r), ab


def gedreht(punkte, halb, ab, f):
    """Punkte (seitlich, entlang der Achse ab der Spitze) an ihren Platz drehen"""
    c, s = math.cos(math.radians(-halb)), math.sin(math.radians(-halb))
    return [(f.px(ab[0]) + x * c - y * s, f.px(ab[1]) + x * s + y * c) for x, y in punkte]


def tropfen(ab=(5, 3), lang=16.5, r=7.2, halb=25.9):
    """Spitze, die hinten in einen Kreis übergeht"""
    def weg(f):
        w = math.asin(r / lang)
        bogen_ = [(r * math.cos(a), lang + r * math.sin(a)) for a in (-w + (math.pi + 2 * w) * i / 40 for i in range(41))]
        return vieleck(gedreht([(0, 0), *bogen_], halb, ab, f), .5)
    return weg, ab


def sichel(ab=(5, 2.5), lang=23.5, halb=24.5, tief=.42):
    """Die Rückseite ist ein weicher Bogen nach innen"""
    def weg(f):
        y, x = lang * math.cos(math.radians(halb)), lang * math.sin(math.radians(halb))
        kurve = [(x * (1 - 2 * i / 30), y - y * tief * 2 * (i / 30) * (1 - i / 30)) for i in range(31)]
        return vieleck(gedreht([(0, 0), *kurve], halb, ab, f), .35)
    return weg, ab


def geteilt(ab=(5, 2.5)):
    """Kopf und Stiel sind durch eine Lücke getrennt"""
    kopf, _ = pfeil(21.5, 22.5, .14, None, .5, None, ab)

    def weg(f):
        w = QPainterPath(kopf(f))
        w.addPath(vieleck(gedreht([(-2.1, 20.4), (2.1, 20.4), (2.1, 26.6), (-2.1, 26.6)], 22.5, ab, f), .5))
        return w
    return weg, ab


def flieger(ab=(4, 4)):
    """Papierflieger: Falz entlang der Mitte. Liefert zusätzlich die Linie"""
    weg, _ = pfeil(24.5, 25, .3, None, .7, 45, ab)
    return weg, ab, lambda f: dick(strich(*gedreht([(0, 8), (0, 24.5 * math.cos(math.radians(25)) * .7)], 45, ab, f)), f.breit(1))


# --- Hände: Finger als gerade Kapseln auf Pixelkanten ----------------------------

def finger(f, links, rechts, oben, unten):
    oben = f.px(oben)
    b = rechts - links
    return dick(strich((links + b / 2, oben + b / 2), (links + b / 2, unten)), b)


def trenner(f, kanten, oben, unten, staerke=.9):
    """Feine Linien zwischen den Fingern"""
    l = f.breit(staerke)
    return [dick(strich((f.mitte(x, l), o), (f.mitte(x, l), unten)), l) for x, o in zip(kanten, oben)]


# Art: (Fingerbreite, Oberkanten, Ballenrundung, Daumen, Linien von/bis)
HAENDE = {
    "klassisch": (3.7, (2.5, 11, 11.8, 13.6), 3.6, 3.9, ((13.8, 14.4, 15.6), 18.8)),
    "schlank": (3.3, (2, 11, 11.8, 13.4), 3.6, 3.5, ((13.6, 14.2, 15.4), 18.4)),
    "glatt": (3.9, (2.5, 11.2, 12, 13.8), 4.2, 4.1, None),
    "strich": (3.7, (2.5, 11, 11.8, 13.2), 2.4, 3.9, ((18.5,) * 3, 24)),
    "stufe": (3.6, (2.5, 12, 12, 12.9), 3, 3.7, None),
    "bund": (3.4, (2, 11, 11.7, 13), 1.6, 3.6, None),  # mit Ärmelbündchen
    "block": (3.6, (2.2, 13, 13, 13), 3.4, 3.8, None),  # Handfläche ohne einzelne Finger
    "kurz": (4.4, (5, 12.4, 13, 14.4), 4.6, 4.5, None),
}


def hand_zeigen(f, art):
    b, oben, ballen, daumen, linien = HAENDE[art]
    b = f.breit(b)
    x = f.px(16.6 - 2 * b + 1.6)
    k = [x + i * b for i in range(5)]
    unten = f.px(29.5)
    teile = [finger(f, k[i], k[i + 1], oben[i], 22) for i in range(4)]
    teile.append(vieleck([(x, 17), (k[4], 17), (k[4], 24), (k[4] - 2.2, unten), (x + 1.4, unten), (x - 1.8, 23.5)], ballen))
    zeh = dick(strich((x - 4.4, 17.2), (x + 1.2, 24)), daumen)
    if art == "block":
        teile[1:4] = [vieleck([(x, 12.6), (k[4], 12.6), (k[4], 24), (x, 24)], 2.6)]
    m = f.kehlen(f.maske(*teile), .25) | f.kehlen(f.maske(teile[0], teile[-1], zeh), 1.3)
    l = f.maske(*trenner(f, k[1:4], linien[0], linien[1])) if linien else None
    if art == "bund":
        h = f.breit(1)
        y = f.mitte(25.4, h)
        l = f.maske(kasten(x - 3, y - h / 2, k[4] - x + 6, h))
    return m, l, (x + b / 2, f.px(oben[0]))


def hand_offen(f, art):
    b, _, ballen, daumen, linien = HAENDE[art]
    b = f.breit(b)
    x = f.px(16.8 - 2 * b + .8)
    k = [x + i * b for i in range(5)]
    oben, unten = (5.5, 3.2, 4, 7), f.px(29)
    teile = [finger(f, k[i], k[i + 1], oben[i], 20) for i in range(4)]
    teile.append(vieleck([(x, 15), (k[4], 15), (k[4], 23), (k[4] - 2.4, unten), (x + 2, unten), (x - 1.4, 22.5)], ballen))
    zeh = dick(strich((x - 4.6, 15.4), (x + 1.2, 23)), daumen)
    m = f.kehlen(f.maske(*teile), .2) | f.kehlen(f.maske(vieleck([(x, 15), (x + b, 15), (x + b, 27), (x + 1, 27)]), teile[4], zeh), 1.2)
    return m, f.maske(*trenner(f, k[1:4], (7.6, 5.6, 8.8), 16))


def hand_zu(f, art):
    b, _, ballen, daumen, linien = HAENDE[art]
    b = f.breit(b)
    x = f.px(16.8 - 2 * b + .4)
    k = [x + i * b for i in range(5)]
    oben, unten = (11.4, 10.2, 10.6, 12), f.px(27.5)
    teile = [finger(f, k[i], k[i + 1], oben[i], 20) for i in range(4)]
    teile.append(vieleck([(x, 16), (k[4], 16), (k[4], 22.5), (k[4] - 2.4, unten), (x + 2, unten), (x - 2, 22.5)], ballen))
    zeh = dick(strich((x - 1.4, 17.6), (x + 1, 22)), daumen)
    m = f.kehlen(f.maske(*teile), .25) | f.kehlen(f.maske(teile[4], zeh), .8)
    return m, f.maske(*trenner(f, k[1:4], (13.4, 12.8, 14), 16.8))


# --- Schreiben -------------------------------------------------------------------

def schreiben(f, art):
    b = f.breit({"fett": 2.6}.get(art, 1.7))
    x, o, u = f.mitte(16, b), f.px(4.5), f.px(27.5)
    h = b / 2
    if art in ("strich", "kurz"):
        b = f.breit(2.4 if art == "strich" else 3.4)
        if art == "kurz":
            o, u = f.px(7.5), f.px(24.5)
        x = f.mitte(16, b)
        return f.maske(dick(strich((x, o + b / 2), (x, u - b / 2)), b)), (x, 16)
    wege = [kasten(x - h, o + h, b, u - o - b)]
    w = f.px(x + 4.3) - x
    for y, r in ((o, 1), (u, -1)):
        if art in ("bogen", "fett"):
            for s in (-1, 1):
                q = QPainterPath(QPointF(x, y + r * 6))
                q.cubicTo(x, y + r * (1.2 + h), x + s * 1.5, y + r * h, x + s * w, y + r * h)
                wege.append(dick(q, b))
        else:
            wege.append(kasten(x - w, y if r > 0 else y - b, 2 * w, b))
    if art == "kugel":  # runde Enden statt Querstrichen
        wege[1:] = [kreis(x, o + 2, 2.1), kreis(x, u - 2, 2.1)]
    if art == "kreuz":
        y = f.px(20)
        wege.append(kasten(x - f.px(2.7), y, 2 * f.px(2.7), b))
    return f.maske(*wege), (x, 16)


# --- Laden: t läuft von 0 bis 1, liefert [(Maske, Deckkraft)] -----------------------

def bogen(r, anfang, laenge, breite, n=60):
    p = [(16 + r * math.sin(2 * math.pi * (anfang + laenge * i / n)), 16 - r * math.cos(2 * math.pi * (anfang + laenge * i / n))) for i in range(n + 1)]
    return dick(strich(*p), breite)


def laden_ring(f, t):
    """Heller Ring, auf dem ein Stück in Farbe läuft"""
    return [{"m": f.maske(bogen(9.3, 0, 1, 3.4)), "farbe": "spur"}, {"m": f.maske(bogen(9.3, t, .3, 3.4)), "rand": False}]


def laden_speichen(f, t):
    return [{"m": f.maske(dreh(dick(strich((16, 5.4), (16, 10)), 2.6), 45 * i)), "a": .2 + .8 * ((i / 8 - t) % 1) ** 1.6} for i in range(8)]


def laden_punkte(f, t):
    def welle(i):
        return .5 - .5 * math.cos(2 * math.pi * (t - i * .16))
    return [{"m": f.maske(kreis(7 + 9 * i, 16, 2.2 + 1.2 * welle(i))), "a": .4 + .6 * welle(i)} for i in range(3)]


def laden_bogen(f, t):
    l = .12 + .55 * (.5 - .5 * math.cos(2 * math.pi * t))
    return [{"m": f.maske(bogen(9.3, 2 * t - l / 2, l, 3.2))}]


def laden_kreis(f, t):
    return [{"m": f.maske(dreh(kreis(16, 6.2, 1.9), 45 * i)), "a": .18 + .82 * ((i / 8 - t) % 1) ** 1.6} for i in range(8)]


def laden_uhr(f, t):
    zeiger = f.maske(dick(dreh(strich((16, 16), (16, 9)), 360 * t), 2), dick(dreh(strich((16, 16), (16, 11)), 120 + 360 * t / 12), 2))
    return [{"m": f.maske(kreis(16, 16, 10.3)), "linien": zeiger}]


def laden_sanduhr(f, t):
    """Sand läuft durch, im letzten Viertel dreht sie sich"""
    lauf, w = min(t / .72, 1), 180 * (max(0, t - .72) / .28) ** 2 * (3 - 2 * max(0, t - .72) / .28)
    glas = vieleck([(9, 5), (23, 5), (23, 9), (17.6, 16), (23, 23), (23, 27), (9, 27), (9, 23), (14.4, 16), (9, 9)], 1)
    y, h = 7.5 + 6.4 * lauf, 24.9 - 6 * lauf
    oben = vieleck([(16 - 5 * (14 - y) / 6.5, y), (16 + 5 * (14 - y) / 6.5, y), (16, 14.5)])
    unten = vieleck([(11.2, 25), (20.8, 25), (16 + 4.8 * (1 - lauf * .75), h), (16 - 4.8 * (1 - lauf * .75), h)])
    return [{"m": f.maske(dreh(glas, w)), "linien": f.maske(dreh(oben, w), dreh(unten, w))}]


def laden_orbit(f, t):
    return [{"m": f.maske(bogen(9.3, 0, 1, 1.5)), "a": .55}, {"m": f.maske(dreh(kreis(16, 6.7, 3.1), 360 * t))}]


def laden_puls(f, t):
    return [{"m": f.maske(bogen(3.5 + 7.5 * u, 0, 1, 2.2)), "a": 1 - u ** 1.5} for u in (t, (t + .5) % 1)] + [{"m": f.maske(kreis(16, 16, 2.6))}]


def laden_balken(f, t):
    hoch = [4.2 + 4.4 * math.sin(2 * math.pi * (t - i * .15)) for i in range(4)]
    return [{"m": f.maske(*[dick(strich((7 + 6 * i, 16 - h / 2 - 1.5), (7 + 6 * i, 16 + h / 2 + 1.5)), 3) for i, h in enumerate(max(.2, 4.4 + v) for v in hoch)])}]


def laden_kuchen(f, t):
    """Scheibe füllt sich und leert sich wieder"""
    a, l = (0, 2 * t) if t < .5 else (2 * t - 1, 2 - 2 * t)
    w = QPainterPath(QPointF(16, 16))
    w.arcTo(QRectF(8, 8, 16, 16), 90 - 360 * a, -360 * max(l, .01))
    w.closeSubpath()
    return [{"m": f.maske(kreis(16, 16, 10.2)), "farbe": "spur"}, {"m": f.maske(w), "rand": False}]


def laden_doppelbogen(f, t):
    return [{"m": f.maske(bogen(10, t, .6, 2.6), bogen(4.6, -t, .55, 2.6))}]


# --- Alles übrige -----------------------------------------------------------------

def doppelpfeil(f, r, schaft=2.6):
    b = f.breit(schaft)
    y = f.mitte(16, b)
    k, h = 7, 5.6
    return vieleck([(3, y), (3 + k, y - h), (3 + k, y - b / 2), (29 - k, y - b / 2), (29 - k, y - h), (29, y),
                    (29 - k, y + h), (29 - k, y + b / 2), (3 + k, y + b / 2), (3 + k, y + h)], r)


def viererpfeil(f, r):
    b = f.breit(2.6)
    m = f.mitte(16, b)
    halb = [(m + b / 2, m - b / 2), (m + b / 2, 8), (m + 4.2, 8), (m, 2.8), (m - 4.2, 8), (m - b / 2, 8)]
    return vieleck([(m + (x - m) * c - (y - m) * s, m + (x - m) * s + (y - m) * c) for c, s in ((1, 0), (0, -1), (-1, 0), (0, 1)) for x, y in halb], r)


def linienpfeil(f):
    """Größe ändern als Linie mit offenen Spitzen"""
    b = f.breit(2)
    y = f.mitte(16, b)
    return [dick(strich((4.5, y), (27.5, y)), b)] + [dick(strich((x + s * 4.6, y - 4.6), (x, y), (x + s * 4.6, y + 4.6)), b) for x, s in ((4, 1), (28, -1))]


def spalte(f, r):
    b = f.breit(1.8)
    a, c = f.mitte(13.6, b), f.mitte(18.4, b)
    return [kasten(x - b / 2, f.px(6), b, f.px(20)) for x in (a, c)] + [vieleck([(3, 16), (9, 11), (9, 21)], r), vieleck([(29, 16), (23, 11), (23, 21)], r)]


class Klein:
    """Dasselbe Feld, aber alles wird verkleinert und verschoben gezeichnet"""
    def __init__(self, f, mass, x=0, y=0):
        self.f, self.t = f, QTransform().translate(x, y).scale(mass, mass)
        self.s = f.s * mass

    def maske(self, *wege):
        return self.f.maske(*[self.t.map(w) for w in wege])

    def breit(self, v):
        return v

    def px(self, v):
        return v

    def mitte(self, v, b):
        return v


KLEIN, ZUSATZ = .8, .5
# Gezeichnet wird mit Platzhaltern: Rot wird später die Farbe, Grün der Rand (src/xcursor.rs, Farbe). SPUR ist ein Gemisch.
FARBE, RAND, SPUR = "#ff0000", "#00ff00", "#4db200"


class Design:
    def __init__(self, pfeil, hand, text, laden, rand=1.25, r=.4, fein=False, dicht=1.0, pixel=False, hohl=0, doppelt=False):
        """fein: dünne Pfeile. dicht: Deckkraft der Füllung. hohl: Strichstärke, wenn nur der Umriss gezeichnet wird"""
        self.farben, self.pfeil, self.hand, self.text, self.laden = (FARBE, RAND), pfeil, hand, text, laden
        self.rand, self.r, self.fein, self.dicht, self.pixel, self.hohl, self.doppelt = rand, r, fein, dicht, pixel, hohl, doppelt

    def satz(self, ziel, bilder=30):
        """{Name: ([Bilder], Klickpunkt in Pixeln)} in der Größe ziel"""
        f = Pixelfeld(ziel, self.rand) if self.pixel else Feld(ziel, self.rand)
        faktor = f.g / 32 * (f.mal if self.pixel else 1)
        weg, punkt, *falz = self.pfeil
        aus = {}

        def malen(m=None, l=None, e=None):
            e = e or [{"m": m, "linien": l}]
            for x in e:
                if x.get("farbe") == "spur":
                    x["farbe"] = SPUR
                if self.hohl and x.get("rand", True) and "farbe" not in x:
                    dicke = f.breit(self.hohl)
                    x["m"] = (x["m"] & ~f.weiten(x["m"], -dicke)) | (x["linien"] & x["m"] if x.get("linien") is not None else False)
                    x["linien"] = None
            return f.bild(None, *self.farben, None, e, self.dicht, self.doppelt)

        def setze(name, bild, ort=(16, 16)):
            aus[name] = (bild if isinstance(bild, list) else [bild], [min(ziel - 1, int(v * faktor + .01)) for v in ort])

        ecke = Klein(f, ZUSATZ, 32 - 32 * ZUSATZ, 32 - 32 * ZUSATZ)
        mini = QTransform().scale(KLEIN, KLEIN)
        klein = lambda: {"m": f.maske(mini.map(weg(f))), "linien": f.maske(mini.map(falz[0](f))) if falz else None}
        spitze = (f.px(punkt[0]) + .5, f.px(punkt[1]) + .5)
        spitze_klein = tuple(v * KLEIN for v in spitze)
        setze("default", malen(f.maske(weg(f)), f.maske(falz[0](f)) if falz else None), spitze)
        m, l, ort = hand_zeigen(f, self.hand)
        setze("pointer", malen(m, l), ort)
        setze("grab", malen(*hand_offen(f, self.hand)))
        setze("grabbing", malen(*hand_zu(f, self.hand)))
        m, ort = schreiben(f, self.text)
        setze("text", malen(m), ort)
        setze("vertical-text", malen(np.rot90(m).copy()), ort)
        setze("wait", [malen(e=self.laden(f, i / bilder)) for i in range(bilder)])
        setze("progress", [malen(e=[klein(), *self.laden(ecke, i / bilder)]) for i in range(bilder)], spitze_klein)
        r = self.r
        quer = linienpfeil(f) if self.fein else [doppelpfeil(f, r)]
        for name, grad in (("ew-resize", 0), ("ns-resize", 90), ("nwse-resize", 45), ("nesw-resize", -45)):
            setze(name, malen(np.rot90(f.maske(*quer)).copy() if grad == 90 else f.maske(*[dreh(w, grad) for w in quer])))
        setze("move", malen(f.maske(viererpfeil(f, r))))
        sp = f.maske(*spalte(f, r))
        setze("col-resize", malen(sp))
        setze("row-resize", malen(np.rot90(sp).copy()))
        setze("not-allowed", malen(f.maske(bogen(10, 0, 1, 3.2), dick(strich((9, 9), (23, 23)), 3.2))))
        b = f.breit(1.7)
        x = f.mitte(16, b)
        setze("crosshair", malen(f.maske(*[dreh(dick(strich((x, x - 11), (x, x - 3.6)), b), 90 * i, x, x) for i in range(4)])), (x, x))

        def mit(*zeichen):
            return malen(e=[klein(), {"m": ecke.maske(*zeichen)}])

        setze("copy", mit(dick(strich((16, 7), (16, 25)), 4.6), dick(strich((7, 16), (25, 16)), 4.6)), spitze_klein)
        fragebogen = QPainterPath(QPointF(10, 10))
        fragebogen.cubicTo(10, 2, 22, 2, 22, 10)
        fragebogen.cubicTo(22, 14, 16, 13.5, 16, 18)
        setze("help", mit(dick(fragebogen, 4.2), kreis(16, 24.6, 2.7)), spitze_klein)
        kurve = QPainterPath(QPointF(8, 25))
        kurve.cubicTo(8, 17, 12, 13, 21, 13)
        setze("alias", mit(dick(kurve, 4.2), dick(strich((17, 6), (24, 13), (17, 20)), 4.2)), spitze_klein)
        setze("context-menu", mit(*[dick(strich((7, y), (25, y)), 3.6) for y in (5.5, 15, 24.5)]), spitze_klein)
        lupe = f.maske(kreis(13.5, 13.5, 8.6), dick(strich((19, 19), (26, 26)), 3.8))
        minus = f.maske(dick(strich((10, 13.5), (17, 13.5)), 2.2))
        setze("zoom-in", malen(lupe, minus | f.maske(dick(strich((13.5, 10), (13.5, 17)), 2.2))), (13.5, 13.5))
        setze("zoom-out", malen(lupe, minus), (13.5, 13.5))
        return aus
