//! Flüssige Übergänge: Ein Cursor beginnt als der Pfeil und fließt in seine eigene Form.
//!
//! KWin spielt einen Cursor bei jedem Wechsel vom ersten Bild an ab. Das letzte Bild steht danach einen Tag lang.
//! Gemischt werden die Abstände zum Rand, nicht die Bilder. Dadurch verformt sich der Umriss, statt zu überblenden.
use crate::xcursor::*;

pub const BILDER: usize = 16;
const MS: u32 = 9;
/// Nur die nächstliegenden bekommen den Übergang, sonst werden die Dateien riesig
const GROESSEN: [u32; 4] = [24, 32, 48, 64];

type P4 = [f32; 4];
struct Raster<T> { b: usize, h: usize, v: Vec<T> }

trait Mischbar: Copy { const NULL: Self; fn plus(self, o: Self, f: f32) -> Self; }
impl Mischbar for f32 { const NULL: f32 = 0.; #[inline(always)] fn plus(self, o: f32, f: f32) -> f32 { self + o * f } }
impl Mischbar for P4 { const NULL: P4 = [0.; 4]; #[inline(always)] fn plus(self, o: P4, f: f32) -> P4 { [self[0] + o[0] * f, self[1] + o[1] * f, self[2] + o[2] * f, self[3] + o[3] * f] } }

impl<T: Mischbar> Raster<T> {
    fn aus(b: usize, h: usize, mut f: impl FnMut(usize, usize) -> T) -> Self {
        let mut v = Vec::with_capacity(b * h);
        for y in 0..h { for x in 0..b { v.push(f(x, y)); } }
        Raster { b, h, v }
    }
    /// Zwischen vier Punkten gemittelt, außerhalb gilt `aussen`
    #[inline(always)]
    fn bei(&self, x: f32, y: f32, aussen: T) -> T {
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as i32, y0 as i32);
        let p = |x: i32, y: i32| if x < 0 || y < 0 || x as usize >= self.b || y as usize >= self.h { aussen } else { self.v[y as usize * self.b + x as usize] };
        T::NULL.plus(p(x0, y0), (1. - fx) * (1. - fy)).plus(p(x0 + 1, y0), fx * (1. - fy)).plus(p(x0, y0 + 1), (1. - fx) * fy).plus(p(x0 + 1, y0 + 1), fx * fy)
    }
}
fn weichgezeichnet(r: &Raster<f32>, sigma: f32) -> Raster<f32> {
    let n = (sigma * 4.).ceil() as i32;
    let mut kern: Vec<f32> = (-n..=n).map(|i| (-(i * i) as f32 / (2. * sigma * sigma)).exp()).collect();
    let summe: f32 = kern.iter().sum();
    kern.iter_mut().for_each(|k| *k /= summe);
    let spiegel = |i: i32, n: usize| { let m = n as i32 - 1; let i = i.abs(); (if i > m { 2 * m - i } else { i }).clamp(0, m) as usize };
    let quer = Raster::aus(r.b, r.h, |x, y| {
        let zeile = &r.v[y * r.b..][..r.b];
        if x as i32 >= n && x + (n as usize) < r.b { zeile[x - n as usize..].iter().zip(&kern).map(|(a, k)| a * k).sum() }
        else { kern.iter().enumerate().map(|(i, k)| k * zeile[spiegel(x as i32 + i as i32 - n, r.b)]).sum() }
    });
    let mut aus = Raster { b: r.b, h: r.h, v: vec![0.; r.b * r.h] };
    for y in 0..r.h {
        for (i, k) in kern.iter().enumerate() {
            let q = &quer.v[spiegel(y as i32 + i as i32 - n, r.h) * r.b..][..r.b];
            for (a, q) in aus.v[y * r.b..][..r.b].iter_mut().zip(q) { *a += q * k; }
        }
    }
    aus
}
/// Genauer Abstand jedes Punktes zum nächsten, für den `da` gilt (Felzenszwalb und Huttenlocher)
fn abstaende(b: usize, h: usize, da: impl Fn(usize) -> bool) -> Vec<f32> {
    const WEIT: f32 = 1e12;
    fn zeile(f: &[f32], aus: &mut [f32]) {
        let (mut v, mut z, mut k) = (vec![0usize; f.len()], vec![0f32; f.len() + 1], 0);
        (z[0], z[1]) = (-WEIT, WEIT);
        for q in 1..f.len() {
            loop {
                let p = v[k];
                let s = ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2 * (q - p)) as f32;
                if s <= z[k] && k > 0 { k -= 1; continue; }
                if s > z[k] { k += 1; }
                v[k] = q;
                z[k] = if k == 0 { -WEIT } else { s };
                z[k + 1] = WEIT;
                break;
            }
        }
        k = 0;
        for (q, a) in aus.iter_mut().enumerate() {
            while z[k + 1] < q as f32 { k += 1; }
            let d = q as f32 - v[k] as f32;
            *a = d * d + f[v[k]];
        }
    }
    let mut feld: Vec<f32> = (0..b * h).map(|i| if da(i) { 0. } else { 1e8 }).collect();
    let (mut ein, mut aus) = (vec![0.; h], vec![0.; h]);
    for x in 0..b {
        for y in 0..h { ein[y] = feld[y * b + x]; }
        zeile(&ein, &mut aus);
        for y in 0..h { feld[y * b + x] = aus[y]; }
    }
    let mut aus = vec![0.; b];
    for y in 0..h {
        zeile(&feld[y * b..][..b], &mut aus);
        feld[y * b..][..b].copy_from_slice(&aus);
    }
    feld.iter().map(|d| d.sqrt()).collect()
}

/// Ein Cursor k-fach vergrößert: Farbe, Abstand zum Rand (innen negativ), dessen Steigung, Schwerpunkt und Ausdehnung
struct Feld { farbe: Raster<P4>, abstand: Raster<f32>, steigung: Raster<P4>, mitte: [f32; 2], kasten: [f32; 4], punkt: [f32; 2] }
fn feld(s: &Stufe, k: usize) -> Feld {
    let kf = k as f32;
    let rand = 8 * k;
    let (b, h) = (s.bild.b * k + 2 * rand, s.bild.h * k + 2 * rand);
    let roh = Raster { b: s.bild.b, h: s.bild.h, v: s.bild.px.iter().map(|p| [p >> 16 & 255, p >> 8 & 255, p & 255, p >> 24].map(|v| v as f32)).collect::<Vec<P4>>() };
    let farbe = Raster::aus(b, h, |x, y| {
        if x < rand || y < rand || x >= b - rand || y >= h - rand { return [0.; 4]; }
        let m = |v: usize, n: usize| (((v - rand) as f32 + 0.5) / kf - 0.5).clamp(0., (n - 1) as f32);
        roh.bei(m(x, roh.b), m(y, roh.h), [0.; 4])
    });
    // Hohle Formen zählen als gefüllt, sonst reißt ihr dünner Umriss unterwegs auf: von außen fluten, der Rest ist innen.
    let mut aussen = vec![false; b * h];
    let mut stapel = vec![0usize];
    while let Some(i) = stapel.pop() {
        if aussen[i] || farbe.v[i][3] > 60. { continue; }
        aussen[i] = true;
        if i % b > 0 { stapel.push(i - 1); }
        if i % b + 1 < b { stapel.push(i + 1); }
        if i >= b { stapel.push(i - b); }
        if i + b < b * h { stapel.push(i + b); }
    }
    if aussen.iter().all(|a| *a) { aussen[h / 2 * b + b / 2] = false; }
    let (zu, weg) = (abstaende(b, h, |i| !aussen[i]), abstaende(b, h, |i| aussen[i]));
    let abstand = Raster { b, h, v: zu.iter().zip(&weg).map(|(a, b)| a - b).collect() };
    let glatt = weichgezeichnet(&abstand, kf * 0.6);
    let steigung = Raster::aus(b, h, |x, y| {
        let p = |x: usize, y: usize| glatt.v[y * b + x];
        let (x0, x1, y0, y1) = (x.saturating_sub(1), (x + 1).min(b - 1), y.saturating_sub(1), (y + 1).min(h - 1));
        [(p(x1, y) - p(x0, y)) / (x1 - x0) as f32, (p(x, y1) - p(x, y0)) / (y1 - y0) as f32, 0., 0.]
    });
    let (mut sx, mut sy, mut n, mut kasten) = (0f64, 0f64, 0f64, [f32::MAX, f32::MAX, 0., 0.]);
    for i in (0..b * h).filter(|i| !aussen[*i]) {
        let (x, y) = ((i % b) as f32, (i / b) as f32);
        (sx, sy, n) = (sx + x as f64, sy + y as f64, n + 1.);
        kasten = [kasten[0].min(x), kasten[1].min(y), kasten[2].max(x), kasten[3].max(y)];
    }
    Feld { farbe, abstand, steigung, mitte: [(sx / n) as f32, (sy / n) as f32], kasten, punkt: [(s.hx as usize * k + rand) as f32, (s.hy as usize * k + rand) as f32] }
}
/// Mittlere Farbe je Abstand zum Rand: außen Schatten, dann Kontur, innen Füllung. Ein Eintrag je Punkt, ab -40 k.
fn profil(f: &Feld, k: usize) -> Vec<P4> {
    let n = 80 * k + 1;
    let (mut summe, mut zahl) = (vec![[0.; 4]; n], vec![0f32; n]);
    for (c, d) in f.farbe.v.iter().zip(&f.abstand.v) {
        let i = ((d + 40. * k as f32).round().max(0.) as usize).min(n - 1);
        summe[i] = summe[i].plus(*c, 1.);
        zahl[i] += 1.;
    }
    let da: Vec<usize> = (0..n).filter(|i| zahl[*i] > 0.).collect();
    (0..n).map(|i| {
        let r = da.partition_point(|d| *d < i);
        let wert = |j: usize| P4::NULL.plus(summe[j], 1. / zahl[j]);
        match (r.checked_sub(1).map(|l| da[l]), da.get(r)) {
            (_, Some(&b)) if b == i => wert(i),
            (Some(a), Some(&b)) => { let u = (i - a) as f32 / (b - a) as f32; P4::NULL.plus(wert(a), 1. - u).plus(wert(b), u) }
            (Some(a), None) => wert(a),
            (None, Some(&b)) => wert(b),
            (None, None) => P4::NULL,
        }
    }).collect()
}
fn sanft(x: f32) -> f32 { let x = x.clamp(0., 1.); x * x * (3. - 2. * x) }

/// Füllung und Rand eines Cursors, dazu, wo der Rand außen und innen aufhört, als Abstand zum Umriss
#[derive(Clone, Copy)]
struct Zug { fuell: P4, rand: P4, aussen: f32, innen: f32 }
/// None, wenn der Cursor nicht nur aus Rand und Füllung besteht, etwa bei Schatten und Verläufen
fn zug(profil: &[P4], k: usize, groesse: f32) -> Option<Zug> {
    let (kf, null) = (k as f32, 40 * k);
    let tief = ((groesse * 0.16 * kf) as usize).clamp(k, null);
    let fuell = profil[null - tief];
    if fuell[3] < 200. { return None; }
    let weit = |c: &P4| (0..4).map(|i| (c[i] - fuell[i] * c[3] / fuell[3]).powi(2)).sum::<f32>();
    let r = *profil[null - tief..null + k].iter().max_by(|a, b| weit(a).total_cmp(&weit(b)))?;
    let rand = if weit(&r) < 900. { fuell } else { r.map(|v| (v * fuell[3] / r[3].max(1.)).min(255.)) };
    let punkt = |a: &P4, b: &P4| (0..4).map(|i| a[i] * b[i]).sum::<f32>();
    let (ff, rr, fr) = (punkt(&fuell, &fuell), punkt(&rand, &rand), punkt(&fuell, &rand));
    let nenner = ff * rr - fr * fr;
    let (mut aussen, mut innen, mut rest) = (-(tief as f32), -(tief as f32), 0f32);
    for c in &profil[null - tief..null + 4 * k] {
        // Wie viel Füllung und wie viel Rand in dieser Tiefe steckt
        let (cf, cr) = (punkt(c, &fuell), punkt(c, &rand));
        let (f, r) = if nenner > ff * rr * 0.01 { (((cf * rr - cr * fr) / nenner).clamp(0., 1.), ((cr * ff - cf * fr) / nenner).clamp(0., 1.)) } else { ((cf / ff).clamp(0., 1.), 0.) };
        rest = rest.max((0..4).map(|i| (c[i] - f * fuell[i] - r * rand[i]).abs()).fold(0., f32::max));
        aussen += (f + r).min(1.);
        innen += f;
    }
    (rest < 40.).then_some(Zug { fuell, rand, aussen, innen })
}
fn packen(px: &[P4]) -> Vec<u32> {
    px.iter().map(|c| { let c = c.map(|v| v.round().clamp(0., 255.) as u32); c[3] << 24 | c[0].min(c[3]) << 16 | c[1].min(c[3]) << 8 | c[2].min(c[3]) }).collect()
}
/// Zwei Formen, zwischen denen es fließt. Alles relativ zum Klickpunkt, der bleibt unter der Maus stehen.
pub struct Paar { a: Feld, b: Feld, pa: Vec<P4>, pb: Vec<P4>, k: usize, lo: [f32; 2], breit: usize, hoch: usize }
impl Paar {
    /// k: so fein wird gerechnet, als Vielfaches der Bildpunkte
    pub fn neu(von: &Stufe, nach: &Stufe, k: usize) -> Paar {
        let (a, b) = (feld(von, k), feld(nach, k));
        let kf = k as f32;
        let ecke = |i: usize, mehr: f32| [0, 1].map(|j| { let (p, q) = (a.kasten[i + j] - a.punkt[j], b.kasten[i + j] - b.punkt[j]); ((if i == 0 { p.min(q) } else { p.max(q) }) / kf).floor() + mehr });
        let (lo, ru) = (ecke(0, -3.), ecke(2, 4.));
        let (pa, pb) = (profil(&a, k), profil(&b, k));
        Paar { a, b, pa, pb, k, lo, breit: (ru[0] - lo[0]) as usize, hoch: (ru[1] - lo[1]) as usize }
    }
    /// Ein Bild unterwegs, u von 0 bis 1
    pub fn unterwegs(&self, u: f32) -> Stufe {
        let e = u * u * (3. - 2. * u);
        // Feinheiten wie Finger nur am Anfang und am Ende
        self.bild(e, 6. * e * (1. - e), 1. - sanft(e / 0.3), sanft((e - 0.6) / 0.4))
    }
    /// Die Form, die dauerhaft zwischen beiden liegt. Ihr Rand wird neu gezogen, überall gleich dick und ohne Zacken.
    pub fn gemischt(&self, e: f32) -> Stufe {
        let Paar { a, b, pa, pb, lo, .. } = self;
        let (k, kf, breit, hoch) = (self.k, self.k as f32, self.breit, self.hoch);
        let (fb, fh) = (breit * k, hoch * k);
        let groesse = [a, b].map(|f| (f.kasten[2] - f.kasten[0]).max(f.kasten[3] - f.kasten[1])).into_iter().fold(0., f32::max) / kf;
        let m = [0, 1].map(|j| (1. - e) * (a.mitte[j] - a.punkt[j]) + e * (b.mitte[j] - b.punkt[j]));
        let ort = |f: &Feld, i: usize| ((i % fb) as f32 + lo[0] * kf - m[0] + f.mitte[0], (i / fb) as f32 + lo[1] * kf - m[1] + f.mitte[1]);
        let hole = |f: &Feld| -> Vec<f32> { (0..fb * fh).map(|i| { let (x, y) = ort(f, i); f.abstand.bei(x, y, 40. * kf) }).collect() };
        let (da, db) = (hole(a), hole(b));
        let roh = Raster { b: fb, h: fh, v: da.iter().zip(&db).map(|(p, q)| (1. - e) * p + e * q).collect() };
        let roh = weichgezeichnet(&roh, kf * (0.3 + groesse * 0.1 * e * (1. - e)));
        // Gemischte Abstände sind keine Abstände mehr, daher noch einmal vom neuen Umriss aus gemessen.
        let (zu, weg) = (abstaende(fb, fh, |i| roh.v[i] <= 0.), abstaende(fb, fh, |i| roh.v[i] > 0.));
        let d = weichgezeichnet(&Raster { b: fb, h: fh, v: zu.iter().zip(&weg).map(|(p, q)| p - q).collect() }, kf * 0.7);
        let ende = sanft((e - 0.42) / 0.16);
        // Der Rand wird scharf gezogen, seine Breite liegt wie die Form zwischen beiden.
        let zuege = zug(pa, k, groesse).zip(zug(pb, k, groesse));
        // So tief reicht der Rand bei a, bei b und in der Mischung, bei a und b mit Luft für Kerben, in deren Ecken er dicker ist.
        let tief = zuege.map_or([0.; 3], |(p, q)| [p.innen * 1.7, q.innen * 1.7, p.innen + (q.innen - p.innen) * e]).map(|t| (-t / kf).max(groesse * 0.055));
        let zug = zuege.map(|(p, q)| { let m = |a: f32, b: f32| a + (b - a) * e; let f = |a: P4, b: P4| std::array::from_fn(|i| m(a[i], b[i])); Zug { fuell: f(p.fuell, q.fuell), rand: f(p.rand, q.rand), aussen: m(p.aussen, q.aussen), innen: m(p.innen, q.innen) } });
        let mut px = vec![P4::NULL; breit * hoch];
        for i in 0..fb * fh {
            let t = (d.v[i] + 40. * kf).clamp(0., 80. * kf);
            let (t0, tf) = (t as usize, t.fract());
            let p = |t: usize| P4::NULL.plus(pa[t], 1. - e).plus(pb[t], e);
            let mut c = match &zug {
                Some(z) => { let an = |bis: f32| (bis - d.v[i] + 0.5).clamp(0., 1.); let (a, f) = (an(z.aussen), an(z.innen)); P4::NULL.plus(z.fuell, f).plus(z.rand, (a - f).max(0.)) }
                None => P4::NULL.plus(p(t0), 1. - tf).plus(p((t0 + 1).min(80 * k)), tf),
            };
            // Finger und andere Linien kommen von den beiden selbst, aber nur innerhalb des Rands.
            let drin = |d: f32, tief: f32| sanft((-d / kf - tief) / (groesse * 0.03));
            let innen = drin(d.v[i], tief[2]);
            if innen > 0. {
                let (mut fein, mut anteil) = (P4::NULL, 0.);
                for (f, da, n, tief) in [(a, &da, 1. - ende, tief[0]), (b, &db, ende, tief[1])] {
                    if n == 0. { continue; }
                    let (x, y) = ort(f, i);
                    let (s, weg) = (f.steigung.bei(x, y, P4::NULL), d.v[i].min(roh.v[i]) - da[i]);
                    let (x, y) = (x + weg * s[0], y + weg * s[1]);
                    // Liegt die Stelle beim Original am Rand, gehört sie nicht ins Innere.
                    let n = n * innen * drin(f.abstand.bei(x, y, 40. * kf), tief);
                    fein = fein.plus(f.farbe.bei(x, y, P4::NULL), n);
                    anteil += n;
                }
                c = fein.plus(c, 1. - anteil);
            }
            let z = &mut px[i / fb / k * breit + i % fb / k];
            *z = z.plus(c, 1. / (k * k) as f32);
        }
        Stufe { bild: Bild { b: breit, h: hoch, px: packen(&px) }, hx: -lo[0] as i32, hy: -lo[1] as i32, ms: 0 }
    }
    /// e: wie weit es ist, glatt: wie weich der Umriss wird, in Bildpunkten, anfang und ende: wie viel von den Feinheiten beider zu sehen ist
    fn bild(&self, e: f32, glatt: f32, anfang: f32, ende: f32) -> Stufe {
        let Paar { a, b, pa, pb, k, lo, breit, hoch } = self;
        let (k, breit, hoch, kf) = (*k, *breit, *hoch, *k as f32);
        // Der Schwerpunkt wandert mit, so überlappen sich beide immer.
        let m = [0, 1].map(|j| (1. - e) * (a.mitte[j] - a.punkt[j]) + e * (b.mitte[j] - b.punkt[j]));
        let ort = |f: &Feld, x: usize, y: usize| (x as f32 + lo[0] * kf - m[0] + f.mitte[0], y as f32 + lo[1] * kf - m[1] + f.mitte[1]);
        let weit = 40. * kf;
        let hole = |f: &Feld| Raster::aus(breit * k, hoch * k, |x, y| { let (x, y) = ort(f, x, y); f.abstand.bei(x, y, weit) });
        let (da, db) = (hole(a), hole(b));
        // Unterwegs wird der Umriss weichgezeichnet. So fließt er wie ein Tropfen und bekommt keine Zacken.
        let ziel = Raster { b: breit * k, h: hoch * k, v: da.v.iter().zip(&db.v).map(|(p, q)| (1. - e) * p + e * q).collect() };
        let ziel = weichgezeichnet(&ziel, 0.01 + glatt * kf);
        // Feinheiten werden dort geholt, wo der Abstand zum Rand gleich ist.
        let mut px = vec![P4::NULL; breit * hoch];
        for y in 0..hoch * k {
            for x in 0..breit * k {
                let j = y * breit * k + x;
                let t = (ziel.v[j] + weit).clamp(0., 80. * kf);
                let (t0, tf) = (t as usize, t.fract());
                let t1 = (t0 + 1).min(80 * k);
                let p = |t: usize| P4::NULL.plus(pa[t], 1. - e).plus(pb[t], e);
                let mut c = P4::NULL.plus(P4::NULL.plus(p(t0), 1. - tf).plus(p(t1), tf), 1. - anfang - ende);
                for (f, d, staerke) in [(a, &da, anfang), (b, &db, ende)] {
                    if staerke == 0. { continue; }
                    let (fx, fy) = ort(f, x, y);
                    let weg = ziel.v[j] - d.v[j];
                    let s = f.steigung.bei(fx, fy, P4::NULL);
                    c = c.plus(f.farbe.bei(fx + weg * s[0], fy + weg * s[1], P4::NULL), staerke);
                }
                let z = &mut px[y / k * breit + x / k];
                *z = z.plus(c, 1. / (k * k) as f32);
            }
        }
        let px = packen(&px);
        Stufe { bild: Bild { b: breit, h: hoch, px }, hx: -lo[0] as i32, hy: -lo[1] as i32, ms: MS }
    }
}
/// Die Zwischenbilder von `von` nach `nach`. ab überspringt den Anfang.
fn fliessen(von: &Stufe, nach: &Stufe, k: usize, ab: f32) -> Vec<Stufe> {
    let p = Paar::neu(von, nach, k);
    (1..BILDER).map(|i| p.unterwegs(ab + (1. - ab) * i as f32 / BILDER as f32)).collect()
}
/// Mischt zwei stehende Cursor in jeder Größe
pub fn mischen(a: &Satz, b: &Satz, anteil: f32) -> Vec<(u32, Stufe)> {
    a.iter().map(|(&g, s)| (g, Paar::neu(steht(s), steht(&b[&naechste(b, g)]), ((120. / g as f32).round() as usize).clamp(2, 8)).gemischt(anteil))).collect()
}
/// Woraus der Pfeil entsteht: er selbst, klein und rundlich an seiner Spitze
fn tropfen(s: &Stufe) -> Stufe {
    const K: f32 = 0.62;
    let roh = Raster { b: s.bild.b, h: s.bild.h, v: s.bild.px.iter().map(|p| p.to_le_bytes().map(|v| v as f32)).collect::<Vec<P4>>() };
    let px = Raster::aus(roh.b, roh.h, |x, y| roh.bei((x as f32 - s.hx as f32) / K + s.hx as f32, (y as f32 - s.hy as f32) / K + s.hy as f32, P4::NULL));
    Stufe { bild: Bild { b: roh.b, h: roh.h, px: px.v.iter().map(|c| u32::from_le_bytes(c.map(|v| v.round() as u8))).collect() }, ..*s }
}
/// Baut vor den Cursor `ziel` den Übergang vom Pfeil. `pfeil` ist None, wenn `ziel` selbst der Pfeil ist.
pub fn mit_uebergang(pfeil: Option<&Satz>, ziel: &Satz) -> Vec<(u32, Stufe)> {
    let fluessig = GROESSEN.map(|g| naechste(ziel, g));
    let mut alle = vec![];
    for (&g, bilder) in ziel {
        let ende = steht(bilder);
        let mut ms = 0;
        if fluessig.contains(&g) {
            let k = ((120. / g as f32).round() as usize).clamp(2, 8);
            let reihe = match pfeil {
                None => fliessen(&tropfen(ende), ende, k, 0.35),
                Some(p) => fliessen(steht(&p[&naechste(p, g)]), ende, k, 0.),
            };
            alle.extend(reihe.into_iter().map(|s| (g, s)));
            ms = STEHT;
        }
        alle.push((g, Stufe { ms, ..ende.clone() }));
    }
    alle
}
