//! Zeichnet die Oberfläche mit dem Prozessor. Jedes Bild ist eine Liste von Dingen. Neu gemalt wird nur, wo sich die Liste geändert hat.
use crate::schrift::Zeile;
use crate::xcursor::{Bild, Farbe, mal, ueber};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct R { pub x: f32, pub y: f32, pub b: f32, pub h: f32 }
pub const fn r(x: f32, y: f32, b: f32, h: f32) -> R { R { x, y, b, h } }
impl R {
    pub fn mitte(&self) -> (f32, f32) { (self.x + self.b / 2., self.y + self.h / 2.) }
    pub fn groesser(&self, d: f32) -> R { r(self.x - d, self.y - d, self.b + 2. * d, self.h + 2. * d) }
    pub fn hat(&self, x: f32, y: f32) -> bool { x >= self.x && y >= self.y && x < self.x + self.b && y < self.y + self.h }
    pub fn um(mx: f32, my: f32, b: f32, h: f32) -> R { r(mx - b / 2., my - h / 2., b, h) }
}
/// Ganze Pixel, x1 und y1 gehören nicht mehr dazu
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct K { pub x0: i32, pub y0: i32, pub x1: i32, pub y1: i32 }
impl K {
    pub fn von(r: R) -> K { K { x0: r.x.floor() as i32, y0: r.y.floor() as i32, x1: (r.x + r.b).ceil() as i32, y1: (r.y + r.h).ceil() as i32 } }
    pub fn schnitt(self, o: K) -> K { K { x0: self.x0.max(o.x0), y0: self.y0.max(o.y0), x1: self.x1.min(o.x1), y1: self.y1.min(o.y1) } }
    pub fn um_beide(self, o: K) -> K { K { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) } }
    pub fn leer(self) -> bool { self.x0 >= self.x1 || self.y0 >= self.y1 }
    pub fn rund(self, n: i32) -> K { K { x0: self.x0 - n, y0: self.y0 - n, x1: self.x1 + n, y1: self.y1 + n } }
    pub fn flaeche(self) -> i64 { if self.leer() { 0 } else { (self.x1 - self.x0) as i64 * (self.y1 - self.y0) as i64 } }
}

/// Rot, Grün, Blau, Deckkraft, jeweils 0 bis 1
pub type F = [f32; 4];
pub const fn hex(v: u32) -> F { [(v >> 16 & 255) as f32 / 255., (v >> 8 & 255) as f32 / 255., (v & 255) as f32 / 255., 1.] }
pub const fn mit(f: F, a: f32) -> F { [f[0], f[1], f[2], f[3] * a] }
pub fn misch(a: F, b: F, t: f32) -> F {
    let d = a[3] + (b[3] - a[3]) * t;
    if d <= 0. { return [0.; 4]; }
    let k = |i: usize| (a[i] * a[3] * (1. - t) + b[i] * b[3] * t) / d;
    [k(0), k(1), k(2), d]
}
#[inline(always)]
fn packen(f: F) -> u32 {
    let a = f[3].clamp(0., 1.);
    let k = |v: f32| (v * a * 255. + 0.5) as u32;
    ((a * 255. + 0.5) as u32) << 24 | k(f[0]) << 16 | k(f[1]) << 8 | k(f[2])
}

#[derive(Clone, PartialEq, Debug)]
pub enum Fuellung {
    Voll(F),
    /// Lichtkegel: Mitte, Radius, Farbe. Läuft nach außen aus.
    Licht(f32, f32, f32, F),
    /// Voll, aber nur innerhalb eines Kreises: Mitte, Radius, Farbe
    Kreis(f32, f32, f32, F),
    /// Von links nach rechts
    Verlauf(Vec<(f32, F)>),
    /// Schräges Schimmern an der Stelle x
    Schimmer(f32, f32, F),
}
#[derive(Clone)]
pub struct BildRef { pub stufen: Arc<Vec<Bild>>, pub farbe: Option<Farbe> }
impl PartialEq for BildRef { fn eq(&self, o: &Self) -> bool { Arc::ptr_eq(&self.stufen, &o.stufen) && self.farbe == o.farbe } }
/// Ein Bild samt Verkleinerungen auf die Hälfte, ein Viertel und so weiter
pub fn stufen(b: Bild) -> Arc<Vec<Bild>> {
    let mut alle = vec![b];
    while alle.last().unwrap().b.max(alle.last().unwrap().h) > 16 {
        let v = alle.last().unwrap();
        let mut k = Bild::neu(v.b.div_ceil(2), v.h.div_ceil(2));
        for y in 0..k.h { for x in 0..k.b {
            let p = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| v.lies((2 * x + i) as i32, (2 * y + j) as i32));
            let s = |n: u32| (p.iter().map(|p| p >> n & 255).sum::<u32>() + 2) / 4 << n;
            k.px[y * k.b + x] = s(24) | s(16) | s(8) | s(0);
        } }
        alle.push(k);
    }
    Arc::new(alle)
}

#[derive(Clone)]
pub enum Ding {
    Flaeche { r: R, rund: f32, f: Fuellung, a: f32 },
    /// Nur der Rand, nach innen gezeichnet
    Ring { r: R, rund: f32, breit: f32, f: Fuellung, a: f32 },
    Schatten { r: R, rund: f32, weich: f32, f: F },
    /// Mitte, Breite und Höhe auf dem Bildschirm, Drehung in Grad. teil: Ausschnitt (Nummer, Anzahl) eines Streifens
    Bild { b: BildRef, mx: f32, my: f32, breit: f32, hoch: f32, grad: f32, a: f32, teil: (usize, usize) },
    Text { z: Zeile, x: i32, y: i32, f: F },
    Strich { p: Vec<(f32, f32)>, breit: f32, f: F },
    /// Milchglas: unscharfer Hintergrund, kräftigere Farben, darüber ein Farbton. linse biegt das Bild an den Kanten.
    Glas { r: R, rund: f32, weich: f32, kraft: f32, f: F, linse: bool, a: f32 },
    /// Weich auslaufender Rand des Fensters
    Saum { r: R, unten: bool, f: F, a: f32 },
    /// Schneidet die runden Ecken des Fensters aus
    Ecken { r: R, rund: f32 },
}
impl PartialEq for Ding {
    fn eq(&self, o: &Self) -> bool {
        use Ding::*;
        match (self, o) {
            (Flaeche { r, rund, f, a }, Flaeche { r: r2, rund: n2, f: f2, a: a2 }) => r == r2 && rund == n2 && f == f2 && a == a2,
            (Ring { r, rund, breit, f, a }, Ring { r: r2, rund: n2, breit: b2, f: f2, a: a2 }) => r == r2 && rund == n2 && breit == b2 && f == f2 && a == a2,
            (Schatten { r, rund, weich, f }, Schatten { r: r2, rund: n2, weich: w2, f: f2 }) => r == r2 && rund == n2 && weich == w2 && f == f2,
            (Bild { b, mx, my, breit, hoch, grad, a, teil }, Bild { b: b2, mx: x2, my: y2, breit: w2, hoch: h2, grad: g2, a: a2, teil: t2 }) => b == b2 && mx == x2 && my == y2 && breit == w2 && hoch == h2 && grad == g2 && a == a2 && teil == t2,
            (Text { z, x, y, f }, Text { z: z2, x: x2, y: y2, f: f2 }) => Arc::ptr_eq(z, z2) && x == x2 && y == y2 && f == f2,
            (Strich { p, breit, f }, Strich { p: p2, breit: b2, f: f2 }) => p == p2 && breit == b2 && f == f2,
            (Glas { r, rund, weich, kraft, f, linse, a }, Glas { r: r2, rund: n2, weich: w2, kraft: k2, f: f2, linse: l2, a: a2 }) => r == r2 && rund == n2 && weich == w2 && kraft == k2 && f == f2 && linse == l2 && a == a2,
            (Saum { r, unten, f, a }, Saum { r: r2, unten: u2, f: f2, a: a2 }) => r == r2 && unten == u2 && f == f2 && a == a2,
            (Ecken { r, rund }, Ecken { r: r2, rund: n2 }) => r == r2 && rund == n2,
            _ => false,
        }
    }
}
impl Ding {
    /// Alles, was das Ding verändern kann
    pub fn kasten(&self) -> K {
        use Ding::*;
        match self {
            Flaeche { r, .. } | Ring { r, .. } | Glas { r, .. } | Saum { r, .. } | Ecken { r, .. } => K::von(*r),
            Schatten { r, weich, .. } => K::von(r.groesser(*weich * 1.5)),
            Bild { mx, my, breit, hoch, grad, .. } => {
                if *grad == 0. { K::von(R::um(*mx, *my, *breit, *hoch)).rund(1) } else { let d = breit.hypot(*hoch); K::von(R::um(*mx, *my, d, d)).rund(1) }
            }
            Text { z, x, y, .. } => z.iter().fold(K { x0: i32::MAX, y0: i32::MAX, x1: i32::MIN, y1: i32::MIN }, |k, (m, dx, dy)| k.um_beide(K { x0: x + dx + m.x, y0: y + dy + m.y, x1: x + dx + m.x + m.b, y1: y + dy + m.y + m.h })),
            Strich { p, breit, .. } => {
                let (a, b) = p.iter().fold(((f32::MAX, f32::MAX), (f32::MIN, f32::MIN)), |(a, b), q| ((a.0.min(q.0), a.1.min(q.1)), (b.0.max(q.0), b.1.max(q.1))));
                K::von(r(a.0, a.1, b.0 - a.0, b.1 - a.1).groesser(breit / 2. + 1.))
            }
        }
    }
    /// So weit über seinen Kasten hinaus liest das Ding den Hintergrund mit
    fn braucht(&self) -> Option<i32> {
        match self { Ding::Glas { weich, linse, .. } => Some(reichweite(*weich, 4) + if *linse { 36 } else { 0 }), Ding::Saum { .. } => Some(reichweite(8., 4)), _ => None }
    }
}
/// Welche Stellen neu gemalt werden müssen, damit aus der alten Liste die neue wird
pub fn aenderungen(alt: &[Ding], neu: &[Ding], ganz: K) -> Vec<K> {
    // Beide Listen nebeneinander durchgehen. Passt es nicht, kam dort etwas dazu, fiel weg oder hat sich geändert.
    let (mut i, mut j, mut weg) = (0, 0, vec![]);
    while i < alt.len() && j < neu.len() {
        if alt[i] == neu[j] { (i, j) = (i + 1, j + 1); continue; }
        let (di, dj) = (1..40).flat_map(|n| (0..=n).map(move |d| (d, n - d))).find(|(d, e)| i + d < alt.len() && j + e < neu.len() && alt[i + d] == neu[j + e]).unwrap_or((1, 1));
        weg.extend(alt[i..i + di].iter().chain(&neu[j..j + dj]).map(|d| d.kasten()));
        (i, j) = (i + di, j + dj);
    }
    weg.extend(alt[i..].iter().chain(&neu[j..]).map(|d| d.kasten()));
    weg.retain_mut(|k| { *k = k.schnitt(ganz); !k.leer() });
    // Im Feld oben ändern sich über hundert Stellen auf einmal, Nachbarn stehen hintereinander. Ohne diesen Durchgang vergliche zusammen() jede mit jeder.
    weg.dedup_by(|n, k| { let u = k.um_beide(*n); let nah = u.flaeche() <= k.flaeche() + n.flaeche() + 4000; if nah { *k = u; } nah });
    zusammen(&mut weg);
    // Was über einer geänderten Stelle den Hintergrund mitliest, ändert sich dort und ein Stück daneben auch.
    for d in neu {
        let Some(rand) = d.braucht() else { continue };
        let k = d.kasten().schnitt(ganz);
        let mehr: Vec<K> = weg.iter().map(|w| w.rund(rand).schnitt(k)).filter(|k| !k.leer()).collect();
        if !mehr.is_empty() { weg.extend(mehr); zusammen(&mut weg); }
    }
    weg
}
/// Fasst Überlappendes und dicht Benachbartes zusammen. Danach überlappt nichts mehr.
fn zusammen(weg: &mut Vec<K>) {
    let mut i = 0;
    while i < weg.len() {
        let mut j = i + 1;
        while j < weg.len() {
            let u = weg[i].um_beide(weg[j]);
            if !weg[i].schnitt(weg[j]).leer() || u.flaeche() <= weg[i].flaeche() + weg[j].flaeche() + 4000 {
                weg[i] = u;
                weg.swap_remove(j);
                // Der größere Kasten kann jetzt auch frühere berühren.
                (i, j) = (0, 1);
            } else { j += 1; }
        }
        i += 1;
    }
}

/// Die Kachel, in die ein Faden malt. k ist ihr Platz auf dem Bildschirm.
struct Blatt { px: Vec<u32>, k: K }
impl Blatt {
    #[inline(always)]
    fn zeile(&mut self, y: i32, x0: i32, x1: i32) -> &mut [u32] {
        let a = ((y - self.k.y0) * (self.k.x1 - self.k.x0) - self.k.x0) as usize;
        &mut self.px[a.wrapping_add(x0 as usize)..a.wrapping_add(x1 as usize)]
    }
}
/// Abstand zum Rand eines abgerundeten Rechtecks, innen negativ
#[inline(always)]
fn abstand(r: &R, rund: f32, x: f32, y: f32) -> f32 {
    let (qx, qy) = ((x - r.x - r.b / 2.).abs() - r.b / 2. + rund, (y - r.y - r.h / 2.).abs() - r.h / 2. + rund);
    let aussen = if qx > 0. && qy > 0. { (qx * qx + qy * qy).sqrt() } else { qx.max(qy).max(0.) };
    aussen + qx.max(qy).min(0.) - rund
}
/// Wie viel des Pixels (x, y) das abgerundete Rechteck bedeckt
#[inline(always)]
fn deckt(r: &R, rund: f32, x: f32, y: f32) -> f32 {
    if rund > 0. { return (0.5 - abstand(r, rund, x + 0.5, y + 0.5)).clamp(0., 1.); }
    let s = |a: f32, l: f32, v: f32| (a + l).min(v + 1.) - a.max(v);
    s(r.x, r.b, x).clamp(0., 1.) * s(r.y, r.h, y).clamp(0., 1.)
}
/// Von wo bis wo Zeile y ganz bedeckt ist, abseits von Ecken und Kanten
#[inline(always)]
fn innen(r: &R, rund: f32, y: i32) -> (i32, i32) {
    let (oben, unten) = (y as f32 - r.y, r.y + r.h - y as f32 - 1.);
    if oben < 1. || unten < 1. { return (0, 0); }
    let d = (rund - oben.min(unten)).max(0.);
    let ein = (rund - (rund * rund - d * d).max(0.).sqrt()).max(0.) + 1.5;
    ((r.x + ein).ceil() as i32, (r.x + r.b - ein).floor() as i32)
}
/// Ruft f(Pixelreihe, erstes x, Deckkraft oder None für „ganz bedeckt“) für alle Stücke des Rechtecks auf.
#[inline(always)]
fn stuecke(bl: &mut Blatt, r: &R, rund: f32, loch: Option<(R, f32)>, mut f: impl FnMut(&mut [u32], i32, i32, Option<f32>)) {
    let rund = rund.min(r.b / 2.).min(r.h / 2.).max(0.);
    let k = K::von(*r).schnitt(bl.k);
    for y in k.y0..k.y1 {
        let (a, b) = innen(r, rund, y);
        let (a, b) = (a.max(k.x0), b.min(k.x1));
        let ganz = if a < b { (a, b) } else { (k.x1, k.x1) };
        for (a, b) in [(k.x0, ganz.0), (ganz.1, k.x1)] {
            for x in a..b {
                let c = deckt(r, rund, x as f32, y as f32);
                if c > 0. { f(bl.zeile(y, x, x + 1), x, y, Some(c)); }
            }
        }
        if ganz.0 < ganz.1 {
            // Das Loch eines Rings bleibt, wie es ist.
            let (a, b) = loch.map_or((0, 0), |(l, lr)| innen(&l, lr.max(0.), y));
            let (a, b) = (a.max(ganz.0), b.min(ganz.1));
            if a >= b { f(bl.zeile(y, ganz.0, ganz.1), ganz.0, y, None); } else {
                if ganz.0 < a { f(bl.zeile(y, ganz.0, a), ganz.0, y, None); }
                if b < ganz.1 { f(bl.zeile(y, b, ganz.1), b, y, None); }
            }
        }
    }
}
fn fuellen(bl: &mut Blatt, r: &R, rund: f32, f: &Fuellung, a: f32, loch: Option<(R, f32)>) {
    let ausser = |x: i32, y: i32| loch.map_or(1., |(l, lr)| 1. - deckt(&l, lr.max(0.), x as f32, y as f32));
    match f {
        Fuellung::Voll(c) => {
            let p = packen(mit(*c, a));
            if p >> 24 == 0 { return; }
            stuecke(bl, r, rund, loch, |z, x, y, d| {
                if loch.is_some() {
                    for (i, q) in z.iter_mut().enumerate() { let n = ausser(x + i as i32, y) * d.unwrap_or(1.); if n > 0. { *q = ueber(mal(p, (n * 255. + 0.5) as u32), *q); } }
                } else if let Some(d) = d { z[0] = ueber(mal(p, (d * 255. + 0.5) as u32), z[0]); }
                else if p >> 24 == 255 { z.fill(p); }
                else { let n = 255 - (p >> 24); for q in z { *q = p + mal(*q, n); } }
            });
        }
        _ => stuecke(bl, r, rund, loch, |z, x0, y, d| for (i, q) in z.iter_mut().enumerate() {
            let x = x0 + i as i32;
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let c = match f {
                Fuellung::Licht(mx, my, rad, c) => { let t = (fx - mx).hypot(fy - my) / rad; if t >= 1. { continue; } mit(*c, 1. - t) }
                Fuellung::Kreis(mx, my, rad, c) => { let t = (rad - (fx - mx).hypot(fy - my) + 0.5).clamp(0., 1.); if t <= 0. { continue; } mit(*c, t) }
                Fuellung::Verlauf(v) => {
                    let t = ((fx - r.x) / r.b).clamp(0., 1.);
                    let i = v.partition_point(|s| s.0 <= t).clamp(1, v.len() - 1);
                    misch(v[i - 1].1, v[i].1, (t - v[i - 1].0) / (v[i].0 - v[i - 1].0))
                }
                Fuellung::Schimmer(sx, breit, c) => { let t = 1. - ((fx + (fy - r.y) * 0.18 - sx) / breit).abs(); if t <= 0. { continue; } mit(*c, t) }
                Fuellung::Voll(c) => *c,
            };
            // Ein wenig Rauschen, sonst sieht man bei sanften Verläufen Stufen.
            let streu = ((x.wrapping_mul(1664525).wrapping_add(y.wrapping_mul(22695477)) as u32 >> 16 & 255) as f32 / 255. - 0.5) / 255.;
            let c = mit(c, a * d.unwrap_or(1.) * ausser(x, y));
            *q = ueber(packen([c[0], c[1], c[2], if c[3] > 0. { (c[3] + streu).max(0.) } else { 0. }]), *q);
        }),
    }
}
fn bild(bl: &mut Blatt, d: &Ding) {
    let Ding::Bild { b, mx, my, breit, hoch, grad, a, teil } = d else { return };
    if *breit < 0.5 || *hoch < 0.5 || *a <= 0. { return; }
    let gross = &b.stufen[0];
    let quelle_b = gross.b as f32 / teil.1 as f32;
    // Verkleinert wird aus der Stufe, die knapp größer ist als das Ziel. Streifen haben keine, da wird gemittelt.
    let kleiner = quelle_b / breit;
    let n = if teil.1 > 1 { 0 } else { (kleiner.max(1.).log2() + 0.25).floor().min((b.stufen.len() - 1) as f32) as usize };
    let s = &b.stufen[n];
    let (qb, qh) = (s.b as f32 / teil.1 as f32, s.h as f32);
    let (sin, cos) = (-grad.to_radians()).sin_cos();
    let (fx, fy) = (qb / breit, qh / hoch);
    let links = teil.0 as f32 * qb;
    let (x_lo, x_hi) = (links as i32, (links + qb) as i32);
    let hol = |x: i32, y: i32| if x < x_lo || x >= x_hi { 0 } else { s.lies(x, y) };
    let deck = (a.min(1.) * 255. + 0.5) as u32;
    let k = d.kasten().schnitt(bl.k);
    let probe = |u: f32, v: f32| {
        let (x0, y0) = (u.floor(), v.floor());
        let (gx, gy) = (((u - x0) * 256.) as u32, ((v - y0) * 256.) as u32);
        let (x, y) = (x0 as i32, y0 as i32);
        let (p, q, r, t) = (hol(x, y), hol(x + 1, y), hol(x, y + 1), hol(x + 1, y + 1));
        if p | q | r | t == 0 { return 0; }
        let (w0, w1, w2, w3) = ((256 - gx) * (256 - gy) >> 8, gx * (256 - gy) >> 8, (256 - gx) * gy >> 8, gx * gy >> 8);
        let rb = ((p & 0xff00ff) * w0 + (q & 0xff00ff) * w1 + (r & 0xff00ff) * w2 + (t & 0xff00ff) * w3) >> 8 & 0xff00ff;
        let ag = ((p >> 8 & 0xff00ff) * w0 + (q >> 8 & 0xff00ff) * w1 + (r >> 8 & 0xff00ff) * w2 + (t >> 8 & 0xff00ff) * w3) & 0xff00ff00;
        rb | ag
    };
    let gemittelt = teil.1 > 1 && kleiner > 1.4;
    for y in k.y0..k.y1 {
        let zeile = bl.zeile(y, k.x0, k.x1);
        for (i, q) in zeile.iter_mut().enumerate() {
            let (dx, dy) = ((k.x0 + i as i32) as f32 + 0.5 - mx, y as f32 + 0.5 - my);
            let (u, v) = ((dx * cos - dy * sin) * fx + qb / 2. + links - 0.5, (dx * sin + dy * cos) * fy + qh / 2. - 0.5);
            if u < links - 1. || v < -1. || u > links + qb || v > qh { continue; }
            let p = if gemittelt {
                let p = [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)].map(|(i, j)| probe(u + i * fx, v + j * fy));
                let s = |n: u32| (p.iter().map(|p| p >> n & 255).sum::<u32>() + 2) / 4 << n;
                s(24) | s(16) | s(8) | s(0)
            } else { probe(u, v) };
            if p == 0 { continue; }
            let p = match &b.farbe { Some(f) => f.auf(p), None => p };
            *q = ueber(if deck < 255 { mal(p, deck) } else { p }, *q);
        }
    }
}
fn strich(bl: &mut Blatt, d: &Ding) {
    let Ding::Strich { p, breit, f } = d else { return };
    let k = d.kasten().schnitt(bl.k);
    let farbe = packen(*f);
    for y in k.y0..k.y1 { for x in k.x0..k.x1 {
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let weit = p.windows(2).map(|w| {
            let ((ax, ay), (bx, by)) = (w[0], w[1]);
            let (dx, dy) = (bx - ax, by - ay);
            let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0., 1.);
            (px - ax - dx * t).hypot(py - ay - dy * t)
        }).fold(f32::MAX, f32::min);
        let c = (breit / 2. - weit + 0.5).clamp(0., 1.) * breit.min(1.);
        if c > 0. { let q = &mut bl.zeile(y, x, x + 1)[0]; *q = ueber(mal(farbe, (c * 255. + 0.5) as u32), *q); }
    } }
}
fn einfach(bl: &mut Blatt, d: &Ding) {
    match d {
        Ding::Flaeche { r, rund, f, a } => fuellen(bl, r, *rund, f, *a, None),
        Ding::Ring { r, rund, breit, f, a } => fuellen(bl, r, *rund, f, *a, Some((r.groesser(-breit), rund - breit))),
        Ding::Schatten { r, rund, weich, f } => {
            let k = d.kasten().schnitt(bl.k);
            let sigma = weich / 2.;
            let rund = rund.min(r.h / 2.);
            // Die Glockenkurve, angenähert über den Abstand zum Rand, einmal vorab für alle Abstände
            let kurve: Vec<u32> = (0..=256).map(|i| { let a = 1. / (1. + (1.7 * (i as f32 / 32. - 4.)).exp()); if a > 0.004 { packen(mit(*f, a)) } else { 0 } }).collect();
            for y in k.y0..k.y1 { for (i, q) in bl.zeile(y, k.x0, k.x1).iter_mut().enumerate() {
                let t = abstand(r, rund, (k.x0 + i as i32) as f32 + 0.5, y as f32 + 0.5) / sigma;
                let c = kurve[((t + 4.) * 32. + 0.5).clamp(0., 256.) as usize];
                if c != 0 { *q = ueber(c, *q); }
            } }
        }
        Ding::Bild { .. } => bild(bl, d),
        Ding::Strich { .. } => strich(bl, d),
        Ding::Text { z, x, y, f } => {
            let farbe = packen(*f);
            for (m, dx, dy) in z.iter() {
                let (x0, y0) = (x + dx + m.x, y + dy + m.y);
                let k = K { x0, y0, x1: x0 + m.b, y1: y0 + m.h }.schnitt(bl.k);
                if k.leer() { continue; }
                for v in k.y0..k.y1 {
                    let maske = &m.a[((v - y0) * m.b + k.x0 - x0) as usize..];
                    for (q, a) in bl.zeile(v, k.x0, k.x1).iter_mut().zip(maske) {
                        match a { 0 => {}, 255 => *q = ueber(farbe, *q), a => *q = ueber(mal(farbe, *a as u32), *q) }
                    }
                }
            }
        }
        Ding::Ecken { r, rund } => {
            let k = bl.k.schnitt(K::von(*r));
            let n = rund.ceil() as i32;
            for y in k.y0..k.y1 {
                if (y as f32) >= r.y + rund && (y as f32) < r.y + r.h - rund { continue; }
                for (a, b) in [(k.x0, k.x1.min(n)), (k.x0.max((r.x + r.b) as i32 - n), k.x1)] { for x in a..b {
                    let c = deckt(r, *rund, x as f32, y as f32);
                    if c < 1. { let q = &mut bl.zeile(y, x, x + 1)[0]; *q = mal(*q, (c * 255. + 0.5) as u32); }
                } }
            }
        }
        _ => {}
    }
}

/// Halbe Breite des Mittelungsfensters
fn fenster(sigma: f32) -> usize { ((sigma * sigma * 4. + 1.).sqrt() / 2. - 0.5).round().max(1.) as usize }
/// So weit holt die Unschärfe ihre Farben, samt dem Weg zwischen zwei verkleinerten Pixeln
fn reichweite(sigma: f32, f: usize) -> i32 { (3 * fenster(sigma / f as f32) * f + 2 * f) as i32 }
/// Zeichnet b × h Pixel unscharf, erst quer, dann hoch, je dreimal gemittelt. Das kommt einer Glockenkurve sehr nahe.
fn unscharf(px: &mut [u32], b: usize, h: usize, sigma: f32) {
    let n = fenster(sigma);
    let m = (65536 / (2 * n + 1) + 1) as u32;
    // SAFETY: Ein u32 besteht aus vier beliebigen Bytes. So rechnet der Prozessor viele Farbwerte auf einmal.
    let px = unsafe { px.align_to_mut::<u8>().1 };
    let z = 4 * b;
    let mut summe = vec![0u16; z];
    let mut weit = vec![0u8; z + 8 * n];
    for zeile in px.chunks_exact_mut(z) { for _ in 0..3 {
        for i in 0..n { weit[4 * i..][..4].copy_from_slice(&zeile[..4]); weit[z + 4 * (n + i)..][..4].copy_from_slice(&zeile[z - 4..]); }
        weit[4 * n..][..z].copy_from_slice(zeile);
        summe.fill(0);
        for i in 0..=2 * n { for (s, w) in summe.iter_mut().zip(&weit[4 * i..]) { *s += *w as u16; } }
        for (q, s) in zeile.iter_mut().zip(&summe) { *q = ((*s as u32 * m) >> 16) as u8; }
    } }
    let mut alt = vec![0u8; z * (n + 1)];
    for _ in 0..3 {
        // Die Summe wandert nach unten: eine Zeile kommt dazu, eine fällt weg. Überschriebene Zeilen merkt sich alt.
        summe.fill(0);
        for i in 0..=2 * n { let y = i.saturating_sub(n).min(h - 1); for (s, w) in summe.iter_mut().zip(&px[y * z..][..z]) { *s += *w as u16; } }
        let erst = px[..z].to_vec();
        for y in 0..h {
            let platz = (y % (n + 1)) * z;
            alt[platz..][..z].copy_from_slice(&px[y * z..][..z]);
            for (q, s) in px[y * z..][..z].iter_mut().zip(&summe) { *q = ((*s as u32 * m) >> 16) as u8; }
            if y + 1 == h { break; }
            let weg = if y >= n { &alt[((y - n) % (n + 1)) * z..][..z] } else { &erst[..] };
            // Die letzte Zeile wird erst ganz am Ende überschrieben, sie darf also mehrmals dazukommen.
            for ((s, w), d) in summe.iter_mut().zip(weg).zip(&px[(y + n + 1).min(h - 1) * z..][..z]) { *s = *s + *d as u16 - *w as u16; }
        }
    }
}
/// Verkleinert einen Ausschnitt des Bildschirms um den Faktor f und zeichnet ihn unscharf.
struct Weich { b: usize, h: usize, f: usize, x: i32, y: i32, px: Vec<u32> }
impl Weich {
    /// None, wenn der Ausschnitt einfarbig ist: dann ändert Unschärfe nichts
    fn neu(bl: &Blatt, k: K, f: usize, sigma: f32) -> Option<Weich> {
        // Am Bildschirm ausgerichtet, nicht an der Kachel. Sonst sähe man deren Kanten.
        let n = f as i32;
        let k = K { x0: k.x0.div_euclid(n) * n, y0: k.y0.div_euclid(n) * n, ..k }.schnitt(bl.k);
        let breit = (bl.k.x1 - bl.k.x0) as usize;
        let zeile = |y: i32| &bl.px[(y - bl.k.y0) as usize * breit + (k.x0 - bl.k.x0) as usize..][..(k.x1 - k.x0) as usize];
        let erst = zeile(k.y0)[0];
        if (k.y0..k.y1).all(|y| zeile(y).iter().fold(0, |s, p| s | (p ^ erst)) == 0) { return None; }
        let (b, h) = (((k.x1 - k.x0) as usize).div_ceil(f), ((k.y1 - k.y0) as usize).div_ceil(f));
        let mut v = Vec::with_capacity(b * h);
        if f == 1 { for y in k.y0..k.y1 { v.extend_from_slice(zeile(y)); } } else {
            let (mut rb, mut ag, mut n) = (vec![0u32; b], vec![0u32; b], vec![0u32; b]);
            for y in 0..h {
                rb.fill(0); ag.fill(0); n.fill(0);
                for j in 0..f { let sy = k.y0 + (y * f + j) as i32; if sy < k.y1 { for (x, s) in zeile(sy).chunks(f).enumerate() { for p in s { rb[x] += p & 0xff00ff; ag[x] += p >> 8 & 0xff00ff; } n[x] += s.len() as u32; } } }
                for x in 0..b { let t = |s: u32| ((s & 0xffff) / n[x]) | (s >> 16) / n[x] << 16; v.push(t(rb[x]) | t(ag[x]) << 8); }
            }
        }
        unscharf(&mut v, b, h, sigma / f as f32);
        Some(Weich { b, h, f, x: k.x0, y: k.y0, px: v })
    }
    /// Die vergrößerte Zeile y ab x0
    fn reihe(&self, y: i32, x0: i32, aus: &mut Vec<u32>, n: usize) {
        aus.clear();
        if self.f == 1 { return aus.extend_from_slice(&self.px[(y - self.y) as usize * self.b + (x0 - self.x) as usize..][..n]); }
        let f = self.f as i32;
        let v = ((y - self.y) * 2 + 1 - f).max(0); // in halben Pixeln
        let (v0, gy) = ((v / (2 * f)) as usize, (v % (2 * f) * 256 / (2 * f)) as u32);
        let z = |v: usize| &self.px[v.min(self.h - 1) * self.b..][..self.b];
        let quer: Vec<u32> = z(v0).iter().zip(z(v0 + 1)).map(|(a, b)| lauf(*a, *b, gy)).collect();
        aus.extend((0..n as i32).map(|i| {
            let u = ((x0 + i - self.x) * 2 + 1 - f).max(0);
            let u0 = (u / (2 * f)) as usize;
            lauf(quer[u0.min(self.b - 1)], quer[(u0 + 1).min(self.b - 1)], (u % (2 * f) * 256 / (2 * f)) as u32)
        }));
    }
    #[inline(always)]
    fn bei(&self, x: f32, y: f32) -> u32 {
        let (u, v) = (((x - self.x as f32) / self.f as f32 - 0.5).clamp(0., (self.b - 1) as f32), ((y - self.y as f32) / self.f as f32 - 0.5).clamp(0., (self.h - 1) as f32));
        let (x0, y0) = (u as usize, v as usize);
        let (gx, gy) = (((u - x0 as f32) * 256.) as u32, ((v - y0 as f32) * 256.) as u32);
        let (x1, y1) = ((x0 + 1).min(self.b - 1), (y0 + 1).min(self.h - 1));
        let (p, q, r, t) = (self.px[y0 * self.b + x0], self.px[y0 * self.b + x1], self.px[y1 * self.b + x0], self.px[y1 * self.b + x1]);
        let (w0, w1, w2) = ((256 - gx) * (256 - gy) >> 8, gx * (256 - gy) >> 8, (256 - gx) * gy >> 8);
        let w3 = 256 - w0 - w1 - w2;
        ((p & 0xff00ff) * w0 + (q & 0xff00ff) * w1 + (r & 0xff00ff) * w2 + (t & 0xff00ff) * w3) >> 8 & 0xff00ff
            | ((p >> 8 & 0xff00ff) * w0 + (q >> 8 & 0xff00ff) * w1 + (r >> 8 & 0xff00ff) * w2 + (t >> 8 & 0xff00ff) * w3) & 0xff00ff00
    }
}
/// n/256 des Wegs von a nach b
#[inline(always)]
fn lauf(a: u32, b: u32, n: u32) -> u32 {
    ((a & 0xff00ff) * (256 - n) + (b & 0xff00ff) * n) >> 8 & 0xff00ff | ((a >> 8 & 0xff00ff) * (256 - n) + (b >> 8 & 0xff00ff) * n) & 0xff00ff00
}
fn entpackt(p: u32) -> F { [(p >> 16 & 255) as f32 / 255., (p >> 8 & 255) as f32 / 255., (p & 255) as f32 / 255., 1.] }
/// n/255 des Wegs von u nach o
#[inline(always)]
fn zwischen(u: u32, o: u32, n: u32) -> u32 { mal(u, 255 - n) + mal(o, n) }

fn glas(bl: &mut Blatt, d: &Ding) {
    let Ding::Glas { r, rund, weich, kraft, f, linse, a } = d else { return };
    let k = K::von(*r).schnitt(bl.k);
    if k.leer() || *a <= 0. { return; }
    let rund = rund.min(r.h / 2.).min(r.b / 2.);
    let w = Weich::neu(bl, K::von(*r).rund(d.braucht().unwrap()).schnitt(bl.k), 4, *weich);
    let ton = packen(*f);
    let einfarbig = bl.zeile(k.y0, k.x0, k.x1)[0];
    let klar = |p: u32| {
        let (pr, pg, pb) = ((p >> 16 & 255) as f32, (p >> 8 & 255) as f32, (p & 255) as f32);
        let grau = 0.213 * pr + 0.715 * pg + 0.072 * pb;
        let s = |v: f32| (grau + (v - grau) * kraft).clamp(0., 255.) as u32;
        ueber(ton, p & 0xff000000 | s(pr) << 16 | s(pg) << 8 | s(pb))
    };
    let Some(w) = w else { return fuellen(bl, r, rund, &Fuellung::Voll(entpackt(klar(einfarbig))), *a, None) };
    let mut reihe = vec![];
    for y in k.y0..k.y1 {
        let n = (k.x1 - k.x0) as usize;
        if *linse {
            // Zum Rand hin wird weiter innen hingeschaut, wie durch dickes, rund geschliffenes Glas.
            reihe.clear();
            let v = y as f32 + 0.5;
            let dy = v - r.y - r.h / 2.;
            reihe.extend((k.x0..k.x1).map(|x| {
                let u = x as f32 + 0.5;
                let dx = u - u.clamp(r.x + rund, (r.x + r.b - rund).max(r.x + rund));
                let weit = (dx * dx + dy * dy).sqrt();
                let m = (1. - (r.h / 2. - weit) / (r.h * 0.42)).max(0.);
                let s = 35. * m * m / weit.max(1.);
                w.bei(u - s * dx, v - s * dy)
            }));
        } else { w.reihe(y, k.x0, &mut reihe, n); }
        for p in &mut reihe { *p = klar(*p); }
        let (a0, b0) = innen(r, rund, y);
        let deck = (a * 255. + 0.5) as u32;
        for ((q, p), x) in bl.zeile(y, k.x0, k.x1).iter_mut().zip(&reihe).zip(k.x0..) {
            let c = if x >= a0 && x < b0 { deck } else { (deckt(r, rund, x as f32, y as f32) * a * 255. + 0.5) as u32 };
            *q = if c == 255 { *p } else { zwischen(*q, *p, c) };
        }
    }
}
/// Vier Stufen Unschärfe, je näher am Rand desto stärker. Alle Verläufe sind weiche S-Kurven, sonst sieht man ihr Ende als Kante.
fn saum(bl: &mut Blatt, d: &Ding) {
    let Ding::Saum { r, unten, f, a } = d else { return };
    let k = K::von(*r).schnitt(bl.k);
    if k.leer() || *a <= 0. { return; }
    fn glatt(t: f32, von: f32, bis: f32) -> f32 { let u = ((t - von) / (bis - von)).clamp(0., 1.); 1. - u * u * u * (u * (u * 6. - 15.) + 10.) }
    let lage = |y: i32| { let t = (y as f32 + 0.5 - r.y) / r.h; if *unten { 1. - t } else { t } };
    for (sigma, fein, von, bis) in [(1., 1, 0.4, 0.96), (2., 2, 0.22, 0.78), (4., 2, 0.06, 0.6), (8., 4, 0., 0.42)] {
        let mut reihe = vec![];
        let zeilen: Vec<i32> = (k.y0..k.y1).filter(|y| glatt(lage(*y), von, bis) > 0.002).collect();
        let (Some(&y0), Some(&y1)) = (zeilen.first(), zeilen.last()) else { continue };
        let Some(w) = Weich::neu(bl, K { y0, y1: y1 + 1, ..k }.rund(reichweite(sigma, fein)).schnitt(bl.k), fein, sigma) else { continue };
        for y in zeilen {
            let n = (glatt(lage(y), von, bis) * a * 255. + 0.5) as u32;
            let z = bl.zeile(y, k.x0, k.x1);
            w.reihe(y, k.x0, &mut reihe, z.len());
            for (q, s) in z.iter_mut().zip(&reihe) { *q = zwischen(*q, *s, n); }
        }
    }
    for y in k.y0..k.y1 {
        let c = packen(mit(*f, 0.94 * glatt(lage(y), -0.08, 0.92) * a));
        for q in bl.zeile(y, k.x0, k.x1) { *q = ueber(c, *q); }
    }
}

/// Malt die Liste an den Stellen neu. Jede Kachel entsteht für sich, samt dem Rand, den Glas und Saum mitlesen. Große Flächen teilen sich mehrere Fäden.
pub fn malen(px: &mut [u32], breit: i32, stellen: &[K], liste: &[Ding]) {
    static KERNE: OnceLock<usize> = OnceLock::new();
    let kerne = *KERNE.get_or_init(|| std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 6));
    let ganz = K { x0: 0, y0: 0, x1: breit, y1: px.len() as i32 / breit };
    let kaesten: Vec<(K, Option<i32>)> = liste.iter().map(|d| (d.kasten(), d.braucht())).collect();
    let mut kacheln = vec![];
    for w in stellen {
        let (n, m) = (((w.x1 - w.x0 + 110) / 220).max(1), ((w.y1 - w.y0 + 120) / 240).max(1));
        for j in 0..m { for i in 0..n {
            let (x, y) = (|i: i32| w.x0 + (w.x1 - w.x0) * i / n, |j: i32| w.y0 + (w.y1 - w.y0) * j / m);
            kacheln.push(K { x0: x(i), y0: y(j), x1: x(i + 1), y1: y(j + 1) });
        } }
    }
    // Die teuersten zuerst, sonst warten am Ende alle auf eine.
    kacheln.sort_by_cached_key(|k| -(k.flaeche() + 8 * kaesten.iter().filter(|d| d.1.is_some()).map(|d| d.0.schnitt(*k).flaeche()).sum::<i64>()));
    static LEINWAND: Mutex<Vec<Vec<u32>>> = Mutex::new(Vec::new());
    let kachel = |w: K, mut px: Vec<u32>| {
        let mut k = w;
        for (kasten, rand) in kaesten.iter().rev() {
            if let Some(rand) = rand { let s = k.schnitt(*kasten); if !s.leer() { k = k.um_beide(s.rund(*rand).schnitt(ganz)); } }
        }
        px.clear();
        px.resize(k.flaeche() as usize, 0);
        let mut bl = Blatt { px, k };
        for (d, (kasten, _)) in liste.iter().zip(&kaesten) {
            if kasten.schnitt(k).leer() { continue; }
            match d { Ding::Glas { .. } => glas(&mut bl, d), Ding::Saum { .. } => saum(&mut bl, d), _ => einfach(&mut bl, d) }
        }
        bl
    };
    let (naechste, ziel) = (AtomicUsize::new(0), Mutex::new(px));
    let los = || {
        let mut leinwand = LEINWAND.lock().unwrap().pop().unwrap_or_default();
        while let Some(w) = kacheln.get(naechste.fetch_add(1, Ordering::Relaxed)) {
            let mut bl = kachel(*w, leinwand);
            let mut px = ziel.lock().unwrap();
            for y in w.y0..w.y1 { px[(y * breit + w.x0) as usize..(y * breit + w.x1) as usize].copy_from_slice(bl.zeile(y, w.x0, w.x1)); }
            leinwand = bl.px;
        }
        LEINWAND.lock().unwrap().push(leinwand);
    };
    let menge: i64 = stellen.iter().map(|k| k.flaeche()).sum();
    let n = if menge > 40_000 { kerne.min(kacheln.len()) } else { 1 };
    std::thread::scope(|s| { for _ in 1..n { s.spawn(los); } los() });
}
