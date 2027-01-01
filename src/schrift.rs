//! Text mit der Schrift Inter. Buchstaben werden einmal gezeichnet und dann wiederverwendet.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use swash::scale::{Render, ScaleContext, Source};
use swash::shape::ShapeContext;
use swash::zeno::{Format, Vector};
use swash::{CacheKey, FontRef};

/// Deckkraft eines Buchstabens und seine Lage zur Grundlinie
pub struct Maske { pub x: i32, pub y: i32, pub b: i32, pub h: i32, pub a: Vec<u8> }
pub type Zeile = Arc<Vec<(Arc<Maske>, i32, i32)>>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stil { pub px: f32, pub dicke: f32, /** Abstand der Buchstaben in Anteilen der Größe */ pub eng: f32 }
pub const fn stil(px: f32, dicke: f32, eng: f32) -> Stil { Stil { px, dicke, eng } }

type BuchKey = (u16, u32, u32, u8, u8);
pub struct Schrift {
    daten: Vec<u8>,
    key: CacheKey,
    form: ShapeContext,
    malen: ScaleContext,
    buchstaben: HashMap<BuchKey, Arc<Maske>>,
    /// Lage der Buchstaben und Gesamtbreite
    saetze: HashMap<(String, u32, u32, u32), (Arc<Vec<(u16, f32)>>, f32)>,
    zeilen: HashMap<(String, u32, u32, u32, u8, u8), Zeile>,
}
fn suchen() -> Option<PathBuf> {
    // fc-match kennt alle Schriftordner. Ohne Inter liefert es die Standardschrift.
    let aus = std::process::Command::new("fc-match").args(["-f", "%{file}", "Inter:variable=true"]).output().ok()?;
    Some(PathBuf::from(String::from_utf8(aus.stdout).ok()?))
}
impl Schrift {
    pub fn neu() -> Result<Self, String> {
        let fest = PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/share/fonts/Inter-VariableFont_opsz,wght.ttf");
        let datei = if fest.is_file() { fest } else { suchen().ok_or("Keine Schrift gefunden")? };
        let daten = std::fs::read(&datei).map_err(|e| format!("{}: {e}", datei.display()))?;
        let key = FontRef::from_index(&daten, 0).ok_or("Die Schrift ist kaputt")?.key;
        Ok(Schrift { daten, key, form: ShapeContext::new(), malen: ScaleContext::new(), buchstaben: HashMap::new(), saetze: HashMap::new(), zeilen: HashMap::new() })
    }
    fn satz(&mut self, t: &str, s: Stil) -> (Arc<Vec<(u16, f32)>>, f32) {
        let k = (t.to_string(), s.px.to_bits(), s.dicke.to_bits(), s.eng.to_bits());
        if let Some(v) = self.saetze.get(&k) { return v.clone(); }
        let mut font = FontRef::from_index(&self.daten, 0).unwrap();
        font.key = self.key;
        let mut f = self.form.builder(font).size(s.px).variations(&[("wght", s.dicke)]).build();
        f.add_str(t);
        let (mut x, mut aus) = (0., vec![]);
        f.shape_with(|c| for g in c.glyphs { aus.push((g.id, x + g.x)); x += g.advance + s.eng * s.px; });
        let v = (Arc::new(aus), x);
        self.saetze.insert(k, v.clone());
        v
    }
    pub fn breite(&mut self, t: &str, s: Stil) -> f32 { self.satz(t, s).1 }
    /// Höhe über der Grundlinie, auf der eine Zeile der Höhe `zeile` sitzt
    pub fn grundlinie(&self, s: Stil, zeile: f32) -> f32 {
        let m = FontRef::from_index(&self.daten, 0).unwrap().metrics(&[]).scale(s.px);
        (zeile - m.ascent - m.descent) / 2. + m.ascent
    }
    /// Buchstaben für eine Zeile. fx und fy sind Bruchteile eines Pixels in Vierteln.
    pub fn zeile(&mut self, t: &str, s: Stil, fx: u8, fy: u8) -> Zeile {
        let k = (t.to_string(), s.px.to_bits(), s.dicke.to_bits(), s.eng.to_bits(), fx, fy);
        if let Some(z) = self.zeilen.get(&k) { return z.clone(); }
        if self.buchstaben.len() > 3000 { self.buchstaben.clear(); }
        if self.zeilen.len() > 400 { self.zeilen.clear(); self.saetze.clear(); }
        let (satz, _) = self.satz(t, s);
        let mut aus = vec![];
        for (id, x) in satz.iter() {
            let gx = x + fx as f32 / 4.;
            let v = ((gx - gx.floor()) * 4.) as u8 & 3;
            let m = self.buchstabe(*id, s, v, fy);
            if m.b > 0 { aus.push((m, gx.floor() as i32, 0)); }
        }
        let z: Zeile = Arc::new(aus);
        self.zeilen.insert(k, z.clone());
        z
    }
    fn buchstabe(&mut self, id: u16, s: Stil, fx: u8, fy: u8) -> Arc<Maske> {
        let k = (id, s.px.to_bits(), s.dicke.to_bits(), fx, fy);
        if let Some(m) = self.buchstaben.get(&k) { return m.clone(); }
        let mut font = FontRef::from_index(&self.daten, 0).unwrap();
        font.key = self.key;
        let mut sk = self.malen.builder(font).size(s.px).hint(false).variations(&[("wght", s.dicke)]).build();
        let bild = Render::new(&[Source::Outline]).format(Format::Alpha).offset(Vector::new(fx as f32 / 4., -(fy as f32) / 4.)).render(&mut sk, id);
        let m = Arc::new(match bild {
            Some(b) => Maske { x: b.placement.left, y: -b.placement.top, b: b.placement.width as i32, h: b.placement.height as i32, a: b.data },
            None => Maske { x: 0, y: 0, b: 0, h: 0, a: vec![] },
        });
        self.buchstaben.insert(k, m.clone());
        m
    }
    /// Bricht in Zeilen um und gleicht sie an, sodass keine einsam kurz ist.
    pub fn umbrechen(&mut self, t: &str, s: Stil, breite: f32) -> Vec<String> {
        let gierig = |ich: &mut Self, b: f32| {
            let mut zeilen: Vec<String> = vec![];
            for w in t.split(' ') {
                if let Some(z) = zeilen.last_mut() {
                    let neu = format!("{z} {w}");
                    if ich.breite(&neu, s) <= b { *z = neu; continue; }
                }
                zeilen.push(w.to_string());
            }
            zeilen
        };
        let beste = gierig(self, breite);
        let (mut lo, mut hi) = (0., breite);
        for _ in 0..8 {
            let m = (lo + hi) / 2.;
            let z = gierig(self, m);
            if z.len() <= beste.len() && z.iter().all(|z| self.breite(z, s) <= m) { hi = m } else { lo = m }
        }
        gierig(self, hi)
    }
    /// Kürzt mit … auf die Breite
    pub fn kuerzen(&mut self, t: &str, s: Stil, breite: f32) -> String {
        if self.breite(t, s) <= breite { return t.into(); }
        let mut z: Vec<char> = t.chars().collect();
        while z.pop().is_some() {
            let k = format!("{}…", z.iter().collect::<String>().trim_end());
            if self.breite(&k, s) <= breite { return k; }
        }
        String::new()
    }
}
