//! Cursor-Dateien lesen und schreiben. Bilder sind überall vormultipliziertes ARGB, genau wie in der Datei und auf dem Bildschirm.
use std::collections::BTreeMap;

pub type Erg<T> = Result<T, String>;

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Bild {
    pub b: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

impl Bild {
    pub fn neu(b: usize, h: usize) -> Self {
        Bild { b, h, px: vec![0; b * h] }
    }
    pub fn lies(&self, x: i32, y: i32) -> u32 {
        if x < 0 || y < 0 || x as usize >= self.b || y as usize >= self.h { 0 } else { self.px[y as usize * self.b + x as usize] }
    }
    /// Kleinstes Rechteck um alles Sichtbare: (x0, y0, x1, y1)
    pub fn rand(&self) -> Option<(usize, usize, usize, usize)> {
        let (mut x0, mut y0, mut x1, mut y1) = (self.b, self.h, 0, 0);
        for (i, p) in self.px.iter().enumerate() {
            if p >> 24 != 0 {
                let (x, y) = (i % self.b, i / self.b);
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
        (x1 > 0).then_some((x0, y0, x1, y1))
    }
    pub fn ausschnitt(&self, (x0, y0, x1, y1): (usize, usize, usize, usize)) -> Bild {
        let mut aus = Bild::neu(x1 - x0, y1 - y0);
        for y in y0..y1 {
            aus.px[(y - y0) * (x1 - x0)..][..x1 - x0].copy_from_slice(&self.px[y * self.b + x0..y * self.b + x1]);
        }
        aus
    }
    /// Legt b über dieses Bild, die linke obere Ecke bei x, y
    pub fn auflegen(&mut self, b: &Bild, x: i32, y: i32) {
        for v in 0..b.h as i32 {
            for u in 0..b.b as i32 {
                let (zx, zy) = (x + u, y + v);
                if zx >= 0 && zy >= 0 && (zx as usize) < self.b && (zy as usize) < self.h {
                    let ziel = &mut self.px[zy as usize * self.b + zx as usize];
                    *ziel = ueber(b.px[v as usize * b.b + u as usize], *ziel);
                }
            }
        }
    }
    /// Gute Verkleinerung und Vergrößerung (Lanczos), rechnet vormultipliziert
    pub fn skaliert(&self, b: usize, h: usize) -> Bild {
        let roh = image::RgbaImage::from_raw(self.b as u32, self.h as u32, self.px.iter().flat_map(|p| p.to_le_bytes()).collect()).unwrap();
        let neu = image::imageops::resize(&roh, b as u32, h as u32, image::imageops::FilterType::Lanczos3);
        let px = neu.pixels().map(|p| { let a = p[3]; u32::from_le_bytes([p[0].min(a), p[1].min(a), p[2].min(a), a]) }).collect();
        Bild { b, h, px }
    }
    pub fn aus_rgba(roh: &image::RgbaImage) -> Bild {
        let px = roh.pixels().map(|p| {
            let m = |k: u8| (k as u32 * p[3] as u32 + 127) / 255;
            (p[3] as u32) << 24 | m(p[0]) << 16 | m(p[1]) << 8 | m(p[2])
        }).collect();
        Bild { b: roh.width() as usize, h: roh.height() as usize, px }
    }
    pub fn als_rgba(&self) -> image::RgbaImage {
        image::RgbaImage::from_raw(self.b as u32, self.h as u32, self.px.iter().flat_map(|p| {
            let a = p >> 24;
            let t = |s: u32| if a == 0 { 0 } else { (((p >> s & 255) * 255 + a / 2) / a).min(255) as u8 };
            [t(16), t(8), t(0), a as u8]
        }).collect()).unwrap()
    }
}

/// Legt eine vormultiplizierte Farbe über eine andere.
#[inline(always)]
pub fn ueber(o: u32, u: u32) -> u32 {
    let n = 255 - (o >> 24);
    if n == 0 { return o; }
    o + mal(u, n)
}
/// Alle vier Kanäle mal n/255
#[inline(always)]
pub fn mal(p: u32, n: u32) -> u32 {
    let rb = (p & 0xff00ff) * n + 0x800080;
    let ag = (p >> 8 & 0xff00ff) * n + 0x800080;
    ((rb + (rb >> 8 & 0xff00ff)) >> 8 & 0xff00ff) | ((ag + (ag >> 8 & 0xff00ff)) & 0xff00ff00)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stufe {
    pub bild: Bild,
    pub hx: i32,
    pub hy: i32,
    pub ms: u32,
}
/// {Größe: Bilder}
pub type Satz = BTreeMap<u32, Vec<Stufe>>;

/// So lange steht das letzte Bild. Daran erkennt man auch, dass die Bilder davor nur der Übergang sind.
pub const STEHT: u32 = 86_400_000;
/// Bewegt sich dauernd, also ein Lade-Cursor
pub fn laeuft(b: &[Stufe]) -> bool {
    b.len() > 1 && b[b.len() - 1].ms < STEHT
}
/// Das Bild, auf dem ein Cursor stehen bleibt
pub fn steht(b: &[Stufe]) -> &Stufe {
    if laeuft(b) { &b[0] } else { &b[b.len() - 1] }
}
pub fn naechste(s: &Satz, g: u32) -> u32 {
    *s.keys().min_by_key(|q| q.abs_diff(g)).unwrap()
}
/// Größte Stufe bis 96 px
pub fn grosse(s: &Satz) -> u32 {
    s.keys().rev().find(|g| **g <= 96).or(s.keys().next()).copied().unwrap()
}

fn zahl(d: &[u8], i: usize) -> Erg<u32> {
    d.get(i..i + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).ok_or("Die Cursor-Datei ist abgeschnitten".into())
}
/// Ruft f(Größe, Anfang des Blocks, Breite, Höhe) für jedes Bild der Datei.
fn bloecke(d: &[u8], mut f: impl FnMut(u32, usize, usize, usize) -> Erg<()>) -> Erg<()> {
    if !d.starts_with(b"Xcur") { return Err("keine Xcursor-Datei".into()); }
    for i in 0..zahl(d, 12)? as usize {
        let (typ, g, pos) = (zahl(d, 16 + 12 * i)?, zahl(d, 20 + 12 * i)?, zahl(d, 24 + 12 * i)? as usize);
        if typ != 0xFFFD0002 { continue; }
        let (b, h) = (zahl(d, pos + 16)? as usize, zahl(d, pos + 20)? as usize);
        if b == 0 || h == 0 || b > 4096 || h > 4096 || d.len() < pos + 36 + b * h * 4 { return Err("Die Cursor-Datei ist kaputt".into()); }
        f(g, pos, b, h)?;
    }
    Ok(())
}
pub fn lesen(d: &[u8]) -> Erg<Satz> {
    let mut s = Satz::new();
    bloecke(d, |g, pos, b, h| {
        let px = d[pos + 36..][..b * h * 4].chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        s.entry(g).or_default().push(Stufe { bild: Bild { b, h, px }, hx: zahl(d, pos + 24)? as i32, hy: zahl(d, pos + 28)? as i32, ms: zahl(d, pos + 32)? });
        Ok(())
    })?;
    if s.is_empty() { Err("Der Cursor ist leer".into()) } else { Ok(s) }
}
pub fn schreiben<'a>(bilder: impl IntoIterator<Item = (u32, &'a Stufe)>) -> Vec<u8> {
    let bilder: Vec<_> = bilder.into_iter().collect();
    let mut kopf: Vec<u32> = vec![u32::from_le_bytes(*b"Xcur"), 16, 0x10000, bilder.len() as u32];
    let mut teil: Vec<u32> = vec![];
    let anfang = 16 + 12 * bilder.len();
    for (g, s) in bilder {
        kopf.extend([0xFFFD0002, g, (anfang + teil.len() * 4) as u32]);
        teil.extend([36, 0xFFFD0002, g, 1, s.bild.b as u32, s.bild.h as u32, s.hx as u32, s.hy as u32, s.ms]);
        teil.extend(&s.bild.px);
    }
    kopf.iter().chain(&teil).flat_map(|z| z.to_le_bytes()).collect()
}

/// Woraus ein Cursor ist. Glas und Blur zeichnet der Zusatz in glas/, ohne ihn sind sie nur durchscheinend.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stoff { Voll, Glas, Blur }
impl Stoff {
    /// Deckkraft von Füllung und Rand in der Cursor-Datei. Der Zusatz rechnet sie zurück (FUELLUNG und RAND in glas.cpp).
    pub fn deckt(self) -> [f32; 2] { if self == Stoff::Voll { [1., 1.] } else { [0.4, 0.85] } }
    /// Deckkraft der vier Punkte oben links, daran erkennt ihn der Zusatz. Im Bild sieht man sie nicht.
    pub fn endung(self) -> &'static str { match self { Stoff::Voll => "", Stoff::Glas => "-glas", Stoff::Blur => "-blur" } }
    fn marke(self) -> Option<[u32; 4]> { match self { Stoff::Voll => None, Stoff::Glas => Some([1, 3, 2, 5]), Stoff::Blur => Some([1, 4, 2, 5]) } }
}
/// Farbe (0 bis 2), Rand (3 bis 5) und wie sehr beide decken (6, 7). Ohne Vorlage ist es ein fremder Cursor: Der behält seine Farben.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Farbe { pub f: [f32; 8], pub stoff: Stoff, pub vorlage: bool }
pub const SCHWARZ: Farbe = Farbe::neu([0., 0., 0., 1., 1., 1.]);
impl Farbe {
    pub const fn neu(c: [f32; 6]) -> Farbe { Farbe { f: [c[0], c[1], c[2], c[3], c[4], c[5], 1., 1.], stoff: Stoff::Voll, vorlage: true } }
    pub fn aus(mut self, s: Stoff) -> Farbe { self.stoff = s; [self.f[6], self.f[7]] = s.deckt(); self }
    /// "rrggbb-rrggbb", bei Glas und Blur mit "-glas" oder "-blur" dahinter
    pub fn lesen(t: &str) -> Erg<Farbe> {
        let (t, stoff) = match t.strip_suffix("-glas") { Some(t) => (t, Stoff::Glas), None => t.strip_suffix("-blur").map_or((t, Stoff::Voll), |t| (t, Stoff::Blur)) };
        let gut = t.len() == 13 && t.bytes().enumerate().all(|(i, c)| if i == 6 { c == b'-' } else { matches!(c, b'0'..=b'9' | b'a'..=b'f') });
        if !gut { return Err("Unbekannte Farbe".into()); }
        Ok(Farbe::neu([0, 2, 4, 7, 9, 11].map(|i| u8::from_str_radix(&t[i..i + 2], 16).unwrap() as f32 / 255.)).aus(stoff))
    }
    pub fn text(&self) -> String {
        let z = self.f.map(|v| (v * 255.).round() as u8);
        format!("{:02x}{:02x}{:02x}-{:02x}{:02x}{:02x}{}", z[0], z[1], z[2], z[3], z[4], z[5], self.stoff.endung())
    }
    /// Färbt einen Punkt einer Vorlage: Rot wird die Farbe, Grün der Rand.
    #[inline(always)]
    pub fn auf(&self, p: u32) -> u32 {
        if p == 0 { return 0; }
        let (fd, rd) = (self.f[6], self.f[7]);
        if !self.vorlage { return mal(p, (fd * 255. + 0.5) as u32); }
        let (mut a, r, g) = (p >> 24, (p >> 16 & 255) as f32 * fd, (p >> 8 & 255) as f32 * rd);
        if fd + rd != 2. { a = ((r + g + 0.5) as u32).min(a); }
        let k = |i: usize| ((r * self.f[i] + g * self.f[i + 3] + 0.5) as u32).min(a);
        a << 24 | k(0) << 16 | k(1) << 8 | k(2)
    }
}
/// Setzt die Marke in die ersten Punkte eines Bildes
pub fn marke(bild: &mut [u8], s: Stoff) {
    if let Some(m) = s.marke() { for (p, m) in bild.chunks_exact_mut(4).zip(m) { p.copy_from_slice(&(m << 24).to_le_bytes()); } }
}
/// Färbt eine ganze Cursor-Datei um, ohne sie neu zu schreiben
pub fn datei_faerben(d: &mut [u8], f: Farbe) -> Erg<()> {
    let mut orte = vec![];
    bloecke(d, |_, pos, b, h| { orte.push((pos + 36, b * h * 4)); Ok(()) })?;
    for (pos, n) in orte {
        for c in d[pos..pos + n].chunks_exact_mut(4) {
            c.copy_from_slice(&f.auf(u32::from_le_bytes((&*c).try_into().unwrap())).to_le_bytes());
        }
        marke(&mut d[pos..pos + n], f.stoff);
    }
    Ok(())
}
