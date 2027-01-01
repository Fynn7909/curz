//! Die Oberfläche: Zustand, Anordnung, Bewegung und Bedienung. Kennt weder Fenster noch Bildschirm, liefert nur eine Liste von Dingen zum Malen.
use crate::arbeit::{Anlass, Auftrag, Meldung, Streifen};
use crate::bewegung::*;
use crate::kern::{Glas, Design, FORMEN, GROESSEN, Lauf, REGLER, Regler, naechste_groesse};
use crate::malen::*;
use crate::schrift::{Schrift, Stil, stil};
use crate::uebergang::Paar;
use crate::xcursor::{Bild, Farbe, SCHWARZ, Stoff, Stufe};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;

const FARBEN: [(&str, u32); 12] = [("Schwarz", 0x000000), ("Graphit", 0x3a3a3c), ("Grau", 0x8e8e93), ("Silber", 0xc7c7cc), ("Weiß", 0xffffff), ("Creme", 0xf3ead8), ("Beige", 0xd9c3a0), ("Camel", 0xb08d62), ("Braun", 0x6f4e37), ("Espresso", 0x3b2a20), ("Salbei", 0x7d8870), ("Nachtblau", 0x1f2a44)];
const SCHRITTE: [(&str, &str, &str); 5] = [
    ("Pfeil", "Welcher Pfeil soll es sein?", "Den siehst du fast immer. Größe ändern und Verschieben kommen passend dazu."),
    ("Hand", "Und wenn du was anklicken kannst?", "Die Hand kommt auf Knöpfen und Links."),
    ("Schreiben", "Womit willst du schreiben?", "Der kommt in Textfeldern."),
    ("Laden", "Was siehst du beim Laden?", "Der läuft, solange dein PC beschäftigt ist."),
    ("Farbe", "Welche Farbe bekommt dein Pack?", "So sieht alles zusammen aus."),
];
/// Woraus der Cursor sein kann, außer wie gewohnt: Name und was man daran einstellt
const STOFFE: [(Stoff, &str, [&str; 4]); 2] = [
    (Stoff::Glas, "Liquid Glass", ["Deckkraft", "Brechung", "Glanz", "Rand"]),
    (Stoff::Blur, "Blur", ["Deckkraft", "Unschärfe", "Glanz", "Rand"]),
];
/// Was am Ende auf dem Tisch liegt: Name, Form, von welchem gewählten Teil, Bild
const FINALE: [(&str, &str, usize, &str); 12] = [
    ("Pfeil", "pfeil", 0, "pfeil"), ("Hand", "hand", 1, "hand"), ("Schreiben", "text", 2, "text"), ("Laden", "warten", 3, "warten"),
    ("Pfeil mit Laden", "pfeil", 0, "pfeil"), ("Greifen", "pfeil", 0, "greifen"), ("Festhalten", "pfeil", 0, "halten"), ("Verschieben", "pfeil", 0, "schieben"),
    ("Breite ändern", "pfeil", 0, "breite"), ("Höhe ändern", "pfeil", 0, "breite"), ("Größe ändern", "pfeil", 0, "ecke"), ("Verboten", "pfeil", 0, "verboten"),
];
/// Abstand der Cursor im Feld oben
const GITTER: f32 = 66.;
/// Blickrichtung eines normalen Mauspfeils in Grad
const PFEIL_RICHTUNG: f32 = -112.5;
const KARTE_H: f32 = 304.;
const LUECKE: f32 = 20.;

#[derive(Clone, PartialEq, Debug)]
pub enum Ziel {
    Hero, Griff, Fenster(usize), Licht, Farbknopf, Farben, Tupfer(bool, usize), Regler(bool, usize),
    Auto, Stoff(usize), StoffKnopf(usize), StoffFeld, StoffZu, StoffRegler(usize, usize),
    Menue, MenueTat(usize), Neu, PackStart, Karte(String), Mini(String, usize), Weg(String), Teil(String), Final(usize),
    /// Die Testfläche: öffnen, daneben, ihr Grund, Link/Text/Laden, schließen, Design nehmen
    Testen(String), TestAus, TestGrund, TestFeld(usize), TestZu, TestNehmen,
    /// Mischen: auf und zu, zweites Design, Regler
    TestMischen, TestMit(String), TestMix,
    /// Hinweis auf das Glas: alles dahinter, einrichten, ohne weiter
    HinweisGrund, HinweisLos, HinweisOhne,
    Dock, Groesse(usize), Zurueck, Schritt(usize), Abbrechen, Benutzen,
}
struct Treffer { r: R, z: Ziel, an: bool }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Form { Pfeil, Hand, Kante(u8) }
/// Was der Mauszeiger gerade zeigen soll
#[derive(Clone, PartialEq)]
pub enum Zeiger { System(Form), Eigen { b: BildRef, teil: (usize, usize), hx: i32, hy: i32 } }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Befehl { Ziehen, Kante(u8), Klein, Gross, Zu, Dialog, Aussehen(bool), Einrichten, OhneGlas }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Taste { Tab, TabZurueck, Los, Weg, Links, Rechts, Hoch, Runter, Entfernen, SeiteHoch, SeiteRunter, Anfang, Ende }

#[derive(Clone, Copy)]
struct Ton { dunkel: f32, grund: F, flaeche: F, karte: F, tinte: F, leise: F, blau: F }
impl Ton {
    /// dunkel: 0 ist hell, 1 ist dunkel, dazwischen blendet es über
    fn neu(dunkel: f32) -> Ton {
        let f = |h: u32, d: u32| misch(hex(h), hex(d), dunkel);
        Ton { dunkel, grund: f(0xffffff, 0x0b0b0c), flaeche: f(0xf5f5f7, 0x1a1a1c), karte: f(0xf5f5f7, 0x3b3b3e), tinte: f(0x1d1d1f, 0xf5f5f7), leise: f(0x6a6a6f, 0xa1a1a6), blau: f(0x0071e3, 0x2997ff) }
    }
    /// Farbe und Deckkraft für hell und für dunkel
    fn w(&self, hell: u32, ha: f32, dunkel: u32, da: f32) -> F { misch(mit(hex(hell), ha), mit(hex(dunkel), da), self.dunkel) }
}
/// Verschiebung, Größe und Deckkraft für alles, was darin gemalt wird. weich: Text darf zwischen den Pixeln stehen.
#[derive(Clone, Copy)]
struct T { s: f32, x: f32, y: f32, a: f32, weich: bool }
const FEST: T = T { s: 1., x: 0., y: 0., a: 1., weich: false };
impl T {
    fn p(&self, x: f32, y: f32) -> (f32, f32) { (x * self.s + self.x, y * self.s + self.y) }
    fn r(&self, q: R) -> R { let (x, y) = self.p(q.x, q.y); r(x, y, q.b * self.s, q.h * self.s) }
    fn um(self, mx: f32, my: f32, s: f32) -> T { if s == 1. { self } else { T { s: self.s * s, x: self.x + self.s * mx * (1. - s), y: self.y + self.s * my * (1. - s), weich: true, ..self } } }
    fn schieb(self, x: f32, y: f32) -> T { T { x: self.x + x * self.s, y: self.y + y * self.s, weich: self.weich || x != 0. || y != 0., ..self } }
    fn matt(self, a: f32) -> T { T { a: self.a * a, ..self } }
}
#[derive(Default)]
struct Maler { liste: Vec<Ding>, treffer: Vec<Treffer> }
impl Maler {
    fn flaeche(&mut self, t: T, q: R, rund: f32, f: F) { self.fuell(t, q, rund, Fuellung::Voll(f)); }
    fn fuell(&mut self, t: T, q: R, rund: f32, f: Fuellung) { if t.a > 0. { self.liste.push(Ding::Flaeche { r: t.r(q), rund: rund * t.s, f, a: t.a }); } }
    fn ring(&mut self, t: T, q: R, rund: f32, breit: f32, f: F) { if t.a * f[3] > 0. { self.liste.push(Ding::Ring { r: t.r(q), rund: rund * t.s, breit, f: Fuellung::Voll(f), a: t.a }); } }
    fn schatten(&mut self, t: T, q: R, rund: f32, weich: f32, f: F) { if t.a * f[3] > 0. { self.liste.push(Ding::Schatten { r: t.r(q), rund: rund * t.s, weich, f: mit(f, t.a) }); } }
    fn strich(&mut self, t: T, p: &[(f32, f32)], breit: f32, f: F) { if t.a > 0. { self.liste.push(Ding::Strich { p: p.iter().map(|q| t.p(q.0, q.1)).collect(), breit: breit * t.s, f: mit(f, t.a) }); } }
    /// Bild, das in ein Quadrat der Seite `kante` passt und nie größer wird als es ist (fest: immer genau so hoch)
    fn bild(&mut self, t: T, b: &BildRef, teil: (usize, usize), mx: f32, my: f32, kante: f32, grad: f32, fest: bool) {
        let (bb, bh) = (b.stufen[0].b as f32 / teil.1 as f32, b.stufen[0].h as f32);
        let s = if fest { kante / bh } else { (kante / bb.max(bh)).min(1.) } * t.s;
        let (mx, my) = t.p(mx, my);
        if t.a > 0. { self.liste.push(Ding::Bild { b: b.clone(), mx, my, breit: bb * s, hoch: bh * s, grad, a: t.a, teil }); }
    }
    fn ziel(&mut self, t: T, q: R, z: Ziel, an: bool) { self.treffer.push(Treffer { r: t.r(q), z, an }); }
}

/// Bewegungszustand einer Karte
#[derive(Clone)]
struct Karte { licht: Ueb, bild: Ueb, druck: Ueb, wahl: Ueb, text: Ueb, weg: Ueb, da: Ueb, huelle: Ueb, platz: Platz, maus: (f32, f32), klick: (f32, f32), loescht: bool }
impl Karte {
    fn neu() -> Karte { Karte { licht: Ueb::neu(0.), bild: Ueb::neu(1.), druck: Ueb::neu(1.), wahl: Ueb::neu(0.), text: Ueb::neu(0.), weg: Ueb::neu(0.6), da: Ueb::neu(0.), huelle: Ueb::neu(0.), platz: Platz::neu(), maus: (0., 0.), klick: (142., 152.), loescht: false } }
}
struct Eintrag { key: String, id: Option<String> }
/// Ein Cursor im Feld oben. nah: wie dicht die Maus ist, 0 bis 1
struct Nadel { x: f32, y: f32, winkel: f32, tempo: f32, nah: f32 }
/// Die losgelassene Datei: fliegt mit dem Schwung der Maus zum Knopf. Beim Ziehen zeichnet der Desktop das Bild selbst.
struct Anhaenger { x: Feder, y: Feder, r: Feder, s: Feder, flug: Option<f32>, geht: bool, bild: Option<BildRef>, da: bool }
impl Anhaenger {
    fn neu(x: f32, y: f32) -> Self { Anhaenger { x: Feder::neu(x, 420., 0.8), y: Feder::neu(y, 420., 0.8), r: Feder::neu(0., 130., 0.22), s: Feder { ziel: 1., ..Feder::neu(0.8, 260., 0.5) }, flug: None, geht: false, bild: None, da: false } }
}
struct Palette { hsl: [f32; 3], farbe: Farbe, ring: [Ueb; 12], gross: [Ueb; 12], knauf: [Ueb; 2] }
impl Palette {
    fn neu() -> Self { Palette { hsl: [0.; 3], farbe: SCHWARZ, ring: [Ueb::neu(0.); 12], gross: [Ueb::neu(1.); 12], knauf: [Ueb::neu(1.); 2] } }
    fn zeigen(&mut self, nun: f64, f: Farbe, neu_rechnen: bool) {
        self.farbe = f;
        if neu_rechnen { self.hsl = zu_hsl([f.f[0], f.f[1], f.f[2]]); }
        for (i, (_, h)) in FARBEN.iter().enumerate() { self.ring[i].zu(nun, (mit_rand(*h).f[..6] == f.f[..6]) as u8 as f32, 200., SCHUB); }
    }
}
/// Farbe, die in die nächste fließt
struct Fluss { von: [f32; 8], ziel: Farbe, start: f64 }
impl Fluss {
    fn jetzt(&self, nun: f64) -> Farbe {
        let e = 1. - (1. - ((nun - self.start) as f32 / 0.32).clamp(0., 1.)).powi(3);
        Farbe { f: std::array::from_fn(|i| self.von[i] + (self.ziel.f[i] - self.von[i]) * e), ..self.ziel }
    }
    fn zu(&mut self, nun: f64, f: Farbe, sofort: bool) { *self = Fluss { von: if sofort { f.f } else { self.jetzt(nun).f }, ziel: f, start: nun }; }
}
struct Bau { wahl: [Option<String>; 4], farbe: Farbe, baut: bool }
struct Einzug { dateien: Vec<PathBuf>, plaetze: Vec<String>, getan: usize, gestartet: bool }
#[derive(Clone, PartialEq)]
struct Stand { id: String, px: u32, farbe: Farbe }
enum Spaeter { Weiter(usize, u32), KnopfZurueck }
struct Griff { start: f32, mitte: f32, ziel: f32, geschoben: bool }
/// Die Farbwahl klappt aus ihrem Knopf heraus: erst runter, dann rüber, damit sie die Fensterknöpfe nicht verdeckt.
struct Klappe { offen: bool, oben: Ueb, rechts: Ueb, mass: Ueb, schild: Ueb, inhalt: Ueb }
/// Die beiden Pillen links neben der Farbwahl. offen: wessen Einstellungen zu sehen sind, weite: wie weit sie aufgegangen sind
struct Stoffe { auto: bool, schalter: Ueb, regler: Regler, offen: Option<usize>, welche: usize, weite: Ueb, innen: Ueb, zuletzt: usize, zieht: Option<(usize, usize)>, da: [Ueb; 2], wahl: [Ueb; 2], druck: [Ueb; 2], knopf: [Ueb; 2], knauf: [Ueb; 4] }
/// Testfläche für ein Design. text: Anfang und Ende der Markierung in Zeichen, balken: 0 bis 1, darüber bleibt er kurz voll stehen
struct Test { id: String, offen: bool, da: Ueb, von: (f32, f32), klicks: u32, text: Option<(usize, usize)>, balken: f32, licht: [Ueb; 2], mix: Mix, maus: Fluessig, vorschau: Fluessig }
/// Das zweite Design im Test und wie weit es dorthin geht. paare und fertig merken sich Gerechnetes, je Form und Größe.
struct Mix { offen: bool, mit: Option<String>, anteil: f32, auf: Ueb, da: Ueb, knopf: Ueb, reihe: usize, farbe: Farbe, paare: HashMap<(usize, u32), Paar>, fertig: HashMap<(usize, u32), (f32, Stufe)> }
/// Zeigt immer eine Form und fließt von dort, wo sie gerade ist, in die nächste.
#[derive(Default)]
struct Fluessig { was: Option<(usize, Option<String>)>, zeigt: Option<(Stufe, Arc<Vec<Bild>>)>, flug: Option<(Paar, f64)>, ruht_seit: f64 }
impl Fluessig {
    const DAUER: f64 = 0.19;
    fn fliesst(&self, nun: f64) -> bool { self.flug.as_ref().is_some_and(|f| nun - f.1 < Self::DAUER) }
    /// was: welche Form. Ändert es sich, beginnt ein Übergang, sonst gilt ziel sofort.
    fn zeig(&mut self, nun: f64, was: (usize, Option<String>), ziel: Stufe, k: usize, ruhig: bool) {
        if self.was.as_ref() != Some(&was) {
            self.was = Some(was);
            self.flug = self.zeigt.as_ref().filter(|_| !ruhig).map(|z| (Paar::neu(&z.0, &ziel, k), nun));
            self.ruht_seit = if self.flug.is_some() { nun + Self::DAUER } else { nun };
        }
        let jetzt = match &self.flug { Some((p, seit)) if nun - seit < Self::DAUER => p.unterwegs(((nun - seit) / Self::DAUER) as f32), _ => { self.flug = None; ziel } };
        if self.zeigt.as_ref().is_none_or(|z| z.0.bild != jetzt.bild) { let b = Arc::new(vec![jetzt.bild.clone()]); self.zeigt = Some((jetzt, b)); }
    }
}
/// Sagt vor dem ersten Start, was das Glas braucht. laeuft: das Terminal ist schon auf.
struct Hinweis { offen: bool, laeuft: bool, da: Ueb }
const TESTTEXT: &str = "Markier mich mal.";
struct Menue { id: String, offen: bool, da: Ueb, gross: Ueb, x: f32, y: f32, zeile: Ueb, zeile_da: Ueb, von: (f32, f32) }

pub struct Ui {
    pub b: f32, pub h: f32, pub voll: bool, pub ruhig: bool,
    ton: Ton, nun: f64, dt: f32, wach: Cell<bool>,
    schrift: RefCell<Schrift>, auftrag: Sender<Auftrag>, pub befehle: Vec<Befehl>,
    designs: HashMap<String, Design>, bilder: HashMap<(String, String), Arc<Vec<Bild>>>, streifen: HashMap<Streifen, Option<Arc<Vec<Bild>>>>,
    galerie: Vec<Eintrag>, karten: HashMap<String, Karte>, lauf_nr: usize, geladen: bool, start: f64,
    stand: Stand, gespeichert: Stand, verlauf: Vec<Stand>, farbe: Farbe, status: String, nr: u32,
    fluss: Fluss, packfluss: Fluss, palette: Palette, packpalette: Palette,
    bau: Option<Bau>, bau_nr: u32, schritt: usize, schritt_seit: f64, richtung: f32, bau_status: Option<String>,
    roll: f32, roll_ziel: f32, saum: Ueb,
    maus: Option<(f32, f32)>, unter: Option<Ziel>, druck: Option<Ziel>, zieh_start: Option<(f32, f32)>, rechts: Option<String>,
    fokus: Option<Ziel>, treffer: Vec<Treffer>, regler: Option<(bool, usize)>,
    hero: Vec<Nadel>, hero_ids: Vec<String>, hero_mass: (f32, f32), lettern: Vec<[Feder; 2]>, nacht: Ueb, licht_f: Ueb,
    zug: [[Feder; 2]; 3], kachel: Platz, haelt: bool, naehe: f32, zieht: Option<(f32, f32)>, anhaenger: Vec<Anhaenger>, hero_platz: Platz, pack_platz: Platz,
    neu_status: String, knopf: Ueb, balken: Ueb, neu_druck: Ueb, einzug: Option<Einzug>, warteschlange: Vec<Vec<PathBuf>>,
    fenster_x: Ueb, fenster_da: Ueb, fenster_s: Ueb, fenster_f: [Ueb; 3], knopf_druck: HashMap<u8, Ueb>,
    klappe: Klappe, stoffe: Stoffe, menue: Option<Menue>, test: Option<Test>, pub glas: Glas, hinweis: Option<Hinweis>,
    pille: [(Ueb, Ueb); 2], pille_s: Ueb, griff: Option<Griff>, welle: [Vec<(Feder, Feder)>; 2], dock_licht: Ueb, dock_da: Ueb, dock_maus: (f32, f32), pfeil_dreh: Ueb, bau_an: Ueb,
    schritt_f: [[Ueb; 5]; 2],
    probe: Option<(Ziel, f64)>, spaeter: Vec<(f64, Spaeter)>,
}

pub fn mit_rand(v: u32) -> Farbe { mit_rand3([v >> 16 & 255, v >> 8 & 255, v & 255].map(|k| k as f32 / 255.)) }
/// Helle Farben bekommen einen dunklen Rand, dunkle einen weißen. So sieht man den Cursor überall.
fn mit_rand3([r, g, b]: [f32; 3]) -> Farbe {
    let k = if 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.7 { [29. / 255., 29. / 255., 31. / 255.] } else { [1.; 3] };
    Farbe::neu([r, g, b, k[0], k[1], k[2]])
}
fn zu_hsl([r, g, b]: [f32; 3]) -> [f32; 3] {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (d, l) = (max - min, (max + min) / 2.);
    let h = if d == 0. { 0. } else if max == r { (g - b) / d + 6. } else if max == g { (b - r) / d + 2. } else { (r - g) / d + 4. };
    [h * 60. % 360., if d == 0. { 0. } else { d / (1. - (2. * l - 1.).abs()) }, l]
}
fn von_hsl([h, s, l]: [f32; 3]) -> [f32; 3] {
    [0., 8., 4.].map(|n| { let k = (n + h / 30.) % 12.; ((l - s * l.min(1. - l) * (k - 3.).min(9. - k).clamp(-1., 1.)) * 255.).round() / 255. })
}
/// Setzt weich ein
fn sanft(n: f32) -> f32 { let n = n.clamp(0., 1.); n * n * (3. - 2. * n) }

const NAME: Stil = stil(16., 600., -0.015);
const KNOPF: Stil = stil(15., 600., 0.);
const SCHALTER: Stil = stil(15., 550., 0.);
const KLEIN14: Stil = stil(14., 400., 0.);
const KLEIN13: Stil = stil(13., 400., 0.);

impl Ui {
    pub fn neu(auftrag: Sender<Auftrag>, dunkel: bool, ruhig: bool) -> Result<Ui, String> {
        let stand = Stand { id: String::new(), px: 24, farbe: SCHWARZ };
        let fluss = || Fluss { von: SCHWARZ.f, ziel: SCHWARZ, start: 0. };
        Ok(Ui {
            b: 1280., h: 900., voll: false, ruhig, ton: Ton::neu(dunkel as u8 as f32), nun: 0., dt: 0., wach: Cell::new(true),
            schrift: RefCell::new(Schrift::neu()?), auftrag, befehle: vec![], designs: HashMap::new(), bilder: HashMap::new(), streifen: HashMap::new(),
            galerie: vec![], karten: HashMap::new(), lauf_nr: 0, geladen: false, start: -1.,
            stand: stand.clone(), gespeichert: stand, verlauf: vec![], farbe: SCHWARZ, status: String::new(), nr: 0,
            fluss: fluss(), packfluss: fluss(), palette: Palette::neu(), packpalette: Palette::neu(),
            bau: None, bau_nr: 0, schritt: 0, schritt_seit: -10., richtung: 0., bau_status: None, roll: 0., roll_ziel: 0., saum: Ueb::neu(0.),
            maus: None, unter: None, druck: None, zieh_start: None, rechts: None, fokus: None, treffer: vec![], regler: None, hero: vec![], hero_ids: vec![], hero_mass: (0., 0.), lettern: vec![], nacht: Ueb::neu(dunkel as u8 as f32), licht_f: Ueb::neu(0.),
            zug: [0., 0., 1.].map(|w| [Feder::neu(w, 1100., 1.); 2]), kachel: Platz::neu(), haelt: false, naehe: 0., zieht: None, anhaenger: vec![], hero_platz: Platz::neu(), pack_platz: Platz::neu(),
            neu_status: "Oder zieh ein Bild oder Cursor-Paket hierher.".into(), knopf: Ueb::neu(0.), balken: Ueb::neu(0.), neu_druck: Ueb::neu(1.), einzug: None, warteschlange: vec![],
            fenster_x: Ueb::neu(0.), fenster_da: Ueb::neu(0.), fenster_s: Ueb::neu(0.5), fenster_f: [Ueb::neu(0.); 3], knopf_druck: HashMap::new(),
            klappe: Klappe { offen: false, oben: Ueb::neu(0.), rechts: Ueb::neu(0.), mass: Ueb::neu(0.), schild: Ueb::neu(1.), inhalt: Ueb::neu(0.) }, menue: None, test: None, glas: Glas::Laeuft, hinweis: None,
            stoffe: Stoffe { auto: false, schalter: Ueb::neu(0.), regler: REGLER, offen: None, welche: 0, weite: Ueb::neu(0.), innen: Ueb::neu(0.), zuletzt: 0, zieht: None, da: [Ueb::neu(0.); 2], wahl: [Ueb::neu(0.); 2], druck: [Ueb::neu(1.); 2], knopf: [Ueb::neu(0.); 2], knauf: [Ueb::neu(1.); 4] },
            pille: [(Ueb::neu(0.), Ueb::neu(0.)); 2], pille_s: Ueb::neu(0.), griff: None, welle: [vec![], vec![]], dock_licht: Ueb::neu(0.), dock_da: Ueb::neu(0.), dock_maus: (0., 0.), pfeil_dreh: Ueb::neu(0.), bau_an: Ueb::neu(0.3),
            schritt_f: [[Ueb::neu(0.); 5]; 2], probe: None, spaeter: vec![],
        })
    }
    pub fn wecken(&mut self) { self.wach.set(true); }
    pub fn dunkel(&mut self, d: bool) { let ms = self.ms(320.); self.nacht.zu(self.nun, d as u8 as f32, ms, SANFT); self.wach.set(true); }
    fn w(&self, u: &Ueb) -> f32 { if u.laeuft(self.nun) { self.wach.set(true); } u.wert(self.nun) }
    fn ms(&self, ms: f32) -> f32 { if self.ruhig { 0. } else { ms } }
    fn breite(&self, t: &str, s: Stil) -> f32 { self.schrift.borrow_mut().breite(t, s) }
    /// Text in eine Zeile der Höhe `zeile`. lage: 0 links, 0.5 mittig, 1 rechts von x
    fn text(&self, m: &mut Maler, t: T, s: &str, st: Stil, x: f32, y: f32, zeile: f32, lage: f32, f: F) {
        let a = t.a * f[3];
        if a <= 0.003 || s.is_empty() { return; }
        let mut sch = self.schrift.borrow_mut();
        let gx = x - if lage > 0. { sch.breite(s, st) * lage } else { 0. };
        let (px, py) = t.p(gx, y + sch.grundlinie(st, zeile));
        let st = if t.s == 1. { st } else { Stil { px: (st.px * t.s * 8.).round().max(8.) / 8., ..st } };
        let viertel = |v: f32| { let q = (v * 4.).round() as i32; (q.div_euclid(4), q.rem_euclid(4) as u8) };
        let ((ix, fx), (iy, fy)) = (viertel(px), if t.weich { viertel(py) } else { (py.round() as i32, 0) });
        m.liste.push(Ding::Text { z: sch.zeile(s, st, fx, fy), x: ix, y: iy, f: mit(f, t.a) });
    }
    fn bildref(&self, id: &str, form: &str) -> Option<BildRef> {
        let farbe = self.farbe_fuer(id, self.farbe_jetzt());
        Some(BildRef { stufen: self.bilder.get(&(id.to_string(), form.to_string()))?.clone(), farbe })
    }
    /// Mitgelieferte Modelle färbt man ganz um. Fremde Cursor behalten ihre Farben, können aber auch Glas sein.
    fn farbe_fuer(&self, id: &str, f: Farbe) -> Option<Farbe> {
        if self.designs.get(id)?.modell { Some(f) } else { (f.f[6] < 1.).then_some(Farbe { vorlage: false, ..f }) }
    }
    fn farbe_jetzt(&self) -> Farbe { self.farbe_von(self.bau.is_some()) }
    fn farbe_von(&self, pack: bool) -> Farbe {
        let f = if pack { &self.packfluss } else { &self.fluss };
        if self.nun - f.start < 0.33 { self.wach.set(true); }
        self.durchsichtig(f.jetzt(self.nun))
    }
    /// So deckt der Cursor in der App, etwas kräftiger als eingestellt: Hier liegt nichts dahinter, was sich biegen könnte.
    fn durchsichtig(&self, mut f: Farbe) -> Farbe {
        let i = STOFFE.iter().position(|s| s.0 == f.stoff).unwrap_or(self.stoffe.zuletzt);
        let (z, [voll, _]) = (self.stoffe.regler[i], Stoff::Glas.deckt());
        let wie_sehr = ((1. - f.f[6]) / (1. - voll)).clamp(0., 1.);
        f.f[6] = 1. - wie_sehr * (0.7 - 0.7 * z[0]);
        f.f[7] = 1. - wie_sehr * (0.4 - 0.4 * z[3]);
        f
    }
    /// Ein Streifen aus Einzelbildern. Fehlt er noch, wird er im Hintergrund geholt.
    fn streifen(&mut self, id: &str, form: &str, g: u32) -> Option<(BildRef, Lauf)> {
        let d = self.designs.get(id)?;
        let lauf = d.laeufe.get(&(form.to_string(), g))?.clone();
        let key: Streifen = (id.to_string(), form.to_string(), g);
        let farbe = self.farbe_fuer(id, self.bau.as_ref().map_or(self.farbe, |b| b.farbe));
        match self.streifen.get(&key) {
            Some(Some(s)) => Some((BildRef { stufen: s.clone(), farbe }, lauf)),
            Some(None) => None,
            None => { let _ = self.auftrag.send(Auftrag::Streifen(key.clone(), d.ordner.join(format!("{form}-{g}.png")))); self.streifen.insert(key, None); None }
        }
    }

    // ---- Anordnung ---------------------------------------------------------------------------

    fn hero_h(&self) -> f32 { (self.h * 0.78).min(736.).max(480.).round() }
    /// Linke Kante, obere Kante (im Dokument), Spalten, Kartenbreite
    fn raster(&self, klein: f32) -> (f32, f32, usize, f32) {
        let b = self.b.min(1248.) - 48.;
        let n = (((b + LUECKE) / (klein + LUECKE)).floor() as usize).max(1);
        ((self.b - b) / 2., self.hero_h() + 40., n, (b - LUECKE * (n - 1) as f32) / n as f32)
    }
    /// Platz in der Galerie, 0 ist „Eigenes Pack“
    fn platz(&self, i: usize) -> R {
        let (x, y, n, b) = self.raster(272.);
        r(x + (i % n) as f32 * (b + LUECKE), y + (i / n) as f32 * (KARTE_H + LUECKE), b, KARTE_H)
    }
    fn teile(&self) -> Vec<String> {
        let Some(form) = FORMEN.get(self.schritt) else { return vec![] };
        self.galerie.iter().filter_map(|e| e.id.as_ref()).filter(|id| self.designs.get(*id).is_some_and(|d| d.teile.contains_key(*form))).cloned().collect()
    }
    fn bau_kopf(&self) -> (Vec<String>, Stil, f32) {
        let st = stil((self.b * 0.044).clamp(32., 52.).round(), 650., -0.04);
        let z = self.schrift.borrow_mut().umbrechen(SCHRITTE[self.schritt].1, st, self.b.min(1248.) - 48.);
        let h = z.len() as f32 * (st.px * 1.08).round();
        (z, st, h)
    }
    fn finale_raster(&self) -> (f32, f32, f32, usize, f32, bool) {
        let (x, _, _, _) = self.raster(272.);
        let b = self.b - 2. * x;
        let oben = 112. + self.bau_kopf().2 + 9.6 + 24. + 32.;
        let schmal = self.b <= 960.;
        let breite = if schmal { b } else { b - 40. - self.palette_b() };
        let n = if schmal { ((b + 14.4) / (112. + 14.4)).floor().max(1.) as usize } else { 4 };
        (x, oben, breite, n, (breite - 14.4 * (n - 1) as f32) / n as f32, schmal)
    }
    fn palette_b(&self) -> f32 { (self.b * 0.8).min(304.) }
    const PALETTE_H: f32 = 212.;
    /// So viel kommt im Farbmenü für den Schalter darunter dazu
    const AUTO_H: f32 = 42.;
    fn inhalt_h(&self) -> f32 {
        if self.bau.is_some() {
            let h = if self.schritt == 4 {
                let (_, oben, _, n, _, schmal) = self.finale_raster();
                oben + (12usize.div_ceil(n)) as f32 * (147. + 14.4) + if schmal { 26. + Self::PALETTE_H } else { 0. } + 144.
            } else {
                let (_, _, n, _) = self.raster(208.);
                112. + self.bau_kopf().2 + 65.6 + self.teile().len().div_ceil(n) as f32 * (224. + LUECKE) - LUECKE + 144.
            };
            return h.max(self.h) + if h > self.h { 128. } else { 0. };
        }
        let reihe = (self.galerie.len() + 1).div_ceil(self.raster(272.).2) as f32;
        self.hero_h() + 40. + (reihe * (KARTE_H + LUECKE) - LUECKE).max(self.h * 0.6) + 128.
    }
    fn roll_max(&self) -> f32 { (self.inhalt_h() - self.h).max(0.) }
    fn rollen_zu(&mut self, y: f32, sofort: bool) {
        self.roll_ziel = y.clamp(0., self.roll_max()).round();
        if sofort || self.ruhig { self.roll = self.roll_ziel; }
        self.klappe_zu_menue();
        self.wach.set(true);
    }
    fn hero_text(&self) -> (Vec<String>, Stil, Vec<String>, Stil) {
        let st = stil((self.b * 0.064).clamp(44., 84.).round(), 650., -0.045);
        let sp = stil(20., 400., -0.012);
        let mut s = self.schrift.borrow_mut();
        let breit = (self.b - 48.).min(688.);
        // „neuen Cursor aus.“ bleibt zusammen, solange der Platz reicht
        let mut kopf = vec!["Such dir einen".to_string(), "neuen Cursor aus.".to_string()];
        if kopf.iter().any(|z| s.breite(z, st) > breit) { kopf = s.umbrechen("Such dir einen neuen Cursor aus.", st, breit); }
        let satz = if self.geladen && self.galerie.is_empty() { "Füg unten deine eigenen Cursor hinzu. Mit einem Klick benutzt sie dein ganzer PC." } else { "Fahr über ein Design und probier es aus. Mit einem Klick benutzt es dein ganzer PC." };
        let p = s.umbrechen(satz, sp, breit.min(496.));
        (kopf, st, p, sp)
    }
    /// Mitte des Knopfs „Cursor hinzufügen“ samt Fläche darum, im Dokument, an seinem festen Platz
    fn neu_r(&self) -> (R, f32) {
        let (k, st, p, _) = self.hero_text();
        let text = k.len() as f32 * (st.px * 1.02).round() + 24. + p.len() as f32 * 28.;
        let zeilen = self.status_zeilen().len() as f32;
        let h = 4. + 35.2 + 44. + 11.2 + zeilen * 19.6;
        let oben = (self.hero_h() - text - 16. - h) / 2.;
        let b = self.status_zeilen().iter().map(|z| self.breite(z, KLEIN14)).fold(208., f32::max) + 55.2;
        (R::um(self.b / 2., oben + text + 16. + h / 2., b, h), oben)
    }
    fn status_zeilen(&self) -> Vec<String> { self.schrift.borrow_mut().umbrechen(&self.neu_status, KLEIN14, (self.b - 100.).min(384.)) }

    // ---- Designs -----------------------------------------------------------------------------

    fn zeige(&mut self, s: impl Into<String>) { self.status = s.into(); self.wach.set(true); }
    fn anwenden(&mut self, id: &str, px: u32, merken: bool) {
        let wunsch = Stand { id: id.into(), px, farbe: self.farbe };
        if wunsch == self.stand || id.is_empty() { return; }
        self.nr += 1;
        if merken && self.designs.contains_key(&self.stand.id) { self.verlauf.push(self.stand.clone()); }
        self.stand = wunsch.clone();
        self.zeige("Wird umgestellt");
        let _ = self.auftrag.send(Auftrag::Anwenden(self.nr, wunsch.id, px, wunsch.farbe, merken));
    }
    fn farbe_zeigen(&mut self, f: Farbe, sofort: bool) {
        self.farbe = f;
        self.fluss.zu(self.nun, f, sofort || self.ruhig);
        self.palette.zeigen(self.nun, f, true);
    }
    /// fertig ist false, solange ein Regler noch gezogen wird.
    fn farbe_gewaehlt(&mut self, pack: bool, f: Farbe, fertig: bool, neu_rechnen: bool) {
        let (nun, sofort) = (self.nun, self.ruhig || !neu_rechnen);
        if pack {
            self.packpalette.zeigen(nun, f, neu_rechnen);
            self.packfluss.zu(nun, f, sofort);
            if let Some(b) = &mut self.bau { b.farbe = f; }
            return;
        }
        let neuer_stoff = f.stoff != self.farbe.stoff;
        self.farbe = f;
        self.palette.zeigen(nun, f, neu_rechnen);
        self.fluss.zu(nun, f, sofort);
        if !fertig { return; }
        let _ = self.auftrag.send(Auftrag::Farbe(f));
        let (id, px) = (self.stand.id.clone(), self.stand.px);
        if neuer_stoff || self.designs.get(&id).is_some_and(|d| d.modell) { self.anwenden(&id, px, true); }
    }
    pub fn meldung(&mut self, m: Meldung) {
        self.wach.set(true);
        match m {
            Meldung::Streifen(k, b) => { if let Some(b) = b { self.streifen.insert(k, Some(Arc::new(vec![b]))); } }
            Meldung::Angewendet(nr, id, px, farbe, merken, erg) => {
                let wunsch = Stand { id, px, farbe };
                match erg {
                    Ok(()) => { self.gespeichert = wunsch; if nr == self.nr { self.zeige("Aktiv auf deinem PC"); } }
                    Err(f) if nr == self.nr => {
                        self.stand = self.gespeichert.clone();
                        self.farbe_zeigen(self.stand.farbe, false);
                        if merken { self.verlauf.pop(); }
                        self.zeige(format!("Ging nicht: {f}"));
                    }
                    Err(_) => {}
                }
            }
            Meldung::Fortschritt(n) => if let Some(z) = &mut self.einzug {
                z.getan = n;
                let t = n as f32 / (z.dateien.len() * 2) as f32;
                self.balken.zu(self.nun, t, 420., AUS);
            },
            Meldung::Zustand(z, bilder, anlass) => self.zustand(z, bilder, anlass),
        }
    }
    fn zustand(&mut self, z: crate::kern::Zustand, bilder: Vec<((String, String), Bild)>, anlass: Anlass) {
        for (k, b) in bilder { self.bilder.insert(k, stufen(b)); }
        let erst = !self.geladen;
        let sichtbar: Vec<String> = z.designs.iter().filter(|d| d.eigen || d.modell).map(|d| d.id.clone()).collect();
        // Für Designs, auf die man mit „Zurück“ noch kommen kann, bleiben die alten Angaben da.
        for d in z.designs { self.designs.insert(d.id.clone(), d); }
        self.stand = Stand { id: z.aktiv, px: naechste_groesse(z.groesse), farbe: if erst { z.farbe } else { self.farbe } };
        self.gespeichert = self.stand.clone();
        if erst { self.stoffe.regler = z.regler; self.stoffe.auto = z.auto; self.farbe_zeigen(z.farbe, true); }
        self.geladen = true;
        let mut weiter = None;
        let mut fuer: HashMap<String, String> = HashMap::new();
        let mut ausrutscher = vec![];
        match &anlass {
            Anlass::Start => self.zeige("Aktiv auf deinem PC"),
            Anlass::Weg(id, Ok(())) => { self.verlauf.retain(|v| v.id != *id); while self.verlauf.last() == Some(&self.stand) { self.verlauf.pop(); } self.zeige("Liegt im Papierkorb."); }
            Anlass::Weg(id, Err(f)) => {
                let nun = self.nun;
                if let Some(e) = self.galerie.iter().find(|e| e.id.as_ref() == Some(id)) {
                    let k = self.karten.get_mut(&e.key).unwrap();
                    k.loescht = false; k.platz.s.ziel = 1.; k.da.zu(nun, 1., 180., SANFT); k.platz.stoss(1100., 0.);
                }
                self.zeige(format!("Löschen ging nicht: {f}"));
            }
            Anlass::Pack(Ok(id)) => { self.zeige("Aktiv auf deinem PC"); self.bau_zu(); weiter = Some(id.clone()); }
            Anlass::Mix(Ok(id)) => { self.zeige("Aktiv auf deinem PC"); weiter = Some(id.clone()); }
            Anlass::Mix(Err(f)) => self.zeige(format!("Mischen ging nicht: {f}")),
            Anlass::Pack(Err(f)) => { self.bau_status = Some(format!("Ging nicht: {f}")); if let Some(b) = &mut self.bau { b.baut = false; } }
            Anlass::Dazu(alle) => {
                let e = self.einzug.take();
                let plaetze = e.map(|e| e.plaetze).unwrap_or_default();
                let mut n = 0;
                for (i, (datei, erg)) in alle.iter().enumerate() {
                    match erg {
                        Ok(ids) => { n += ids.len(); if let (Some(id), Some(p)) = (ids.first(), plaetze.get(i)) { fuer.insert(id.clone(), p.clone()); } }
                        Err(f) => ausrutscher.push(format!("{datei}: {f}")),
                    }
                }
                self.neu_status = if !ausrutscher.is_empty() { ausrutscher.join(" ") } else if n == 1 { "Ist drin. Klick ihn an.".into() } else { format!("{n} Cursor sind drin.") };
                self.spaeter.push((self.nun + 0.35, Spaeter::KnopfZurueck));
            }
        }
        self.umordnen(!erst && matches!(anlass, Anlass::Dazu(_)), |ich| {
            let nun = ich.nun;
            for (id, p) in &fuer {
                if let Some(e) = ich.galerie.iter_mut().find(|e| e.key == *p) { e.id = Some(id.clone()); }
                if let Some(k) = ich.karten.get_mut(p) { k.huelle.zu(nun, 0., 420., AUS); }
            }
            ich.galerie.retain(|e| e.id.as_ref().is_some_and(|id| sichtbar.contains(id)));
            let mut neu: Vec<Eintrag> = vec![];
            for id in &sichtbar {
                match ich.galerie.iter().position(|e| e.id.as_ref() == Some(id)) {
                    Some(i) => neu.push(ich.galerie.remove(i)),
                    None => {
                        let mut k = Karte::neu();
                        k.da.zu(nun, 1., if ich.ruhig { 0. } else { 300. }, AUS);
                        ich.lauf_nr += 1;
                        let key = format!("k{}", ich.lauf_nr);
                        ich.karten.insert(key.clone(), k);
                        neu.push(Eintrag { key, id: Some(id.clone()) });
                    }
                }
            }
            ich.galerie = neu;
            let da: Vec<String> = ich.galerie.iter().map(|e| e.key.clone()).collect();
            ich.karten.retain(|k, _| !k.starts_with('k') || da.contains(k));
        });
        self.hero_bauen();
        if !ausrutscher.is_empty() {
            self.rollen_zu(0., false); // dort steht, was nicht ging
            if !self.ruhig { self.kachel.stoss(1100., 0.); }
        }
        if let Some(id) = weiter { let px = self.stand.px; self.anwenden(&id, px, true); }
        if matches!(anlass, Anlass::Dazu(_)) { if let Some(d) = (!self.warteschlange.is_empty()).then(|| self.warteschlange.remove(0)) { self.hinzufuegen(d); } }
    }
    /// Jeder Buchstabe der Überschrift mit linker Kante, Oberkante der Zeile und Breite, im Dokument
    fn kopf_lettern(&self) -> Vec<(String, f32, f32, f32)> {
        let (kopf, st, _, _) = self.hero_text();
        let (oben, h) = (self.neu_r().1, (st.px * 1.02).round());
        let mut aus = vec![];
        for (j, z) in kopf.iter().enumerate() {
            let links = self.b / 2. + st.eng * st.px / 2. - self.breite(z, st) / 2.;
            for (i, c) in z.char_indices() {
                let (a, e) = (self.breite(&z[..i], st), self.breite(&z[..i + c.len_utf8()], st));
                aus.push((c.to_string(), links + a, oben + j as f32 * h, e - a));
            }
        }
        aus
    }
    /// Verteilt das Feld neu: ein Raster über die ganze Breite, in der Mitte bleibt der Text frei.
    fn hero_bauen(&mut self) {
        let (b, h) = (self.b, self.hero_h());
        self.hero_ids = self.galerie.iter().filter_map(|e| e.id.clone()).collect();
        self.hero_mass = (b, h);
        let (n, m) = (((b - 24.) / GITTER).floor() as i32, (h / GITTER).floor() as i32);
        let platz = |i: i32, n: i32, weit: f32| weit / 2. + (i as f32 - (n - 1) as f32 / 2.) * GITTER;
        let (kopf, st, satz, sp) = self.hero_text();
        let (knopf, oben) = self.neu_r();
        // Je Textzeile ihre eigene Breite, damit das Feld sich eng um den Text legt
        let mut frei = vec![r(b - 262., 0., 262., 40.), R::um(b / 2., knopf.y + knopf.h / 2., knopf.b, knopf.h)];
        let (mut y, zeile) = (oben, (st.px * 1.02).round());
        for z in &kopf { frei.push(r((b - self.breite(z, st)) / 2., y, self.breite(z, st), zeile)); y += zeile; }
        y += 24.;
        for z in &satz { frei.push(r((b - self.breite(z, sp)) / 2., y, self.breite(z, sp), 28.)); y += 28.; }
        self.hero = (0..m).flat_map(|j| (0..n).map(move |i| (i, j))).map(|(i, j)| (platz(i, n, b), platz(j, m, h)))
            .filter(|(x, y)| !frei.iter().any(|q| q.groesser(34.).hat(*x, *y)))
            .map(|(x, y)| Nadel { x, y, winkel: f32::NAN, tempo: 0., nah: 0. }).collect();
        if self.hero_ids.is_empty() { self.hero.clear(); }
        self.wach.set(true);
    }
    /// Ändert die Galerie und lässt alles von der alten an die neue Stelle federn. Neues springt aus dem Knopf oder wächst an seinem Platz.
    fn umordnen(&mut self, aus_knopf: bool, aendern: impl FnOnce(&mut Self)) {
        let orte = |ich: &Self| -> HashMap<String, (f32, f32)> {
            let mut m: HashMap<String, (f32, f32)> = ich.galerie.iter().enumerate().map(|(i, e)| (e.key.clone(), ich.platz(i + 1).mitte())).collect();
            m.insert("neu".into(), ich.neu_r().0.mitte());
            m.insert("text".into(), (0., ich.neu_r().1));
            m
        };
        let erst = self.galerie.is_empty();
        let alt = orte(self);
        let roll = self.roll;
        aendern(self);
        self.roll_ziel = self.roll_ziel.min(self.roll_max());
        self.roll = self.roll.min(self.roll_max());
        if self.ruhig || erst { return; }
        let neu = orte(self);
        let versatz = self.roll - roll;
        for (k, n) in &neu {
            let p = match k.as_str() { "neu" => &mut self.kachel, "text" => &mut self.hero_platz, _ => match self.karten.get_mut(k) { Some(k) => &mut k.platz, None => continue } };
            match alt.get(k) {
                Some(a) => { if (a.0, a.1) != *n || versatz != 0. { p.x.wert += a.0 - n.0; p.y.wert += a.1 - n.1 + versatz; } }
                None if aus_knopf => { let q = alt["neu"]; (p.x.wert, p.y.wert, p.s.wert) = (q.0 - n.0, q.1 - n.1 + versatz, 0.25); }
                None => p.s.wert = 0.86,
            }
        }
    }
    pub fn hinzufuegen(&mut self, dateien: Vec<PathBuf>) {
        if dateien.is_empty() { return; }
        if self.einzug.is_some() { self.warteschlange.push(dateien); return; }
        self.neu_status = if dateien.len() == 1 { format!("{} wird hinzugefügt", dateien[0].file_name().unwrap_or_default().to_string_lossy()) } else { format!("{} Dateien werden hinzugefügt", dateien.len()) };
        self.balken = Ueb::neu(0.);
        let d = self.ms(420.);
        self.knopf.zu(self.nun, 1., d, SCHUB);
        self.einzug = Some(Einzug { dateien, plaetze: vec![], getan: 0, gestartet: false });
        self.wach.set(true);
    }
    /// Die Dateien sind im Knopf gelandet: Plätze freihalten und loslegen
    fn einzug_los(&mut self) {
        let Some(e) = &mut self.einzug else { return };
        e.gestartet = true;
        let n = e.dateien.len();
        let _ = self.auftrag.send(Auftrag::Hinzu(e.dateien.clone()));
        let mut keys = vec![];
        for _ in 0..n { self.lauf_nr += 1; keys.push(format!("k{}", self.lauf_nr)); }
        self.einzug.as_mut().unwrap().plaetze = keys.clone();
        self.umordnen(true, |ich| for (i, key) in keys.iter().enumerate() {
            let mut k = Karte::neu();
            k.da = Ueb::neu(1.);
            k.huelle = Ueb::neu(1.);
            ich.karten.insert(key.clone(), k);
            ich.galerie.insert(i, Eintrag { key: key.clone(), id: None });
        });
        let y = self.platz(n).mitte().1 - self.h / 2.;
        self.rollen_zu(y, false);
    }
    fn entfernen(&mut self, key: &str) {
        let Some(id) = self.galerie.iter().find(|e| e.key == key).and_then(|e| e.id.clone()) else { return };
        let (nun, ms) = (self.nun, self.ms(180.));
        let Some(k) = self.karten.get_mut(key) else { return };
        if k.loescht { return; }
        k.loescht = true;
        k.platz.s.ziel = 0.55;
        k.da.zu(nun, 0., ms, SANFT);
        let _ = self.auftrag.send(Auftrag::Entfernen(id));
    }

    // ---- Eigenes Pack ------------------------------------------------------------------------

    fn bau_auf(&mut self) {
        let farbe = self.farbe.aus(Stoff::Voll); // das fertige Pack bekommt Glas oder Blur wie jeder andere Cursor auch
        self.bau = Some(Bau { wahl: Default::default(), farbe, baut: false });
        self.bau_nr += 1;
        self.packfluss.zu(self.nun, farbe, true);
        self.packpalette.zeigen(self.nun, farbe, true);
        self.klappe_zu();
        self.pille[1].0 = Ueb::neu(-1.);
        self.schritt_zeigen(0);
        self.richtung = 0.;
        self.fokus = None;
    }
    fn bau_zu(&mut self) {
        if self.bau.take().is_none() { return; }
        self.karten.retain(|k, _| k.starts_with('k') || k == "pack");
        self.streifen.retain(|k, _| k.0 == self.stand.id);
        let y = self.platz(0).mitte().1 - self.h / 2.;
        self.rollen_zu(y, true);
        self.bau_status = None;
    }
    fn schritt_zeigen(&mut self, n: usize) {
        self.richtung = (n as i32 - self.schritt as i32).signum() as f32;
        self.schritt = n;
        self.schritt_seit = self.nun;
        self.bau_status = None;
        self.karten.retain(|k, _| k.starts_with('k') || k == "pack");
        self.rollen_zu(0., true);
    }
    fn bau_fertig(&self) -> bool { self.bau.as_ref().is_some_and(|b| b.wahl.iter().all(|w| w.is_some())) }

    // ---- Bedienung ---------------------------------------------------------------------------

    fn klappe_auf(&mut self) {
        let nun = self.nun;
        let m = |v: f32| if self.ruhig { 0. } else { v };
        let k = &mut self.klappe;
        k.offen = true;
        k.oben.zu(nun, 1., m(240.), SCHUB); k.rechts.zu(nun, 1., m(420.), SCHUB); k.mass.zu(nun, 1., m(420.), SCHUB);
        k.schild.zu(nun, 0., m(120.), SANFT); k.inhalt.zu_nach(nun, 1., m(220.), SANFT, m(90.));
    }
    fn klappe_zu(&mut self) {
        let nun = self.nun;
        let m = |v: f32| if self.ruhig { 0. } else { v };
        let k = &mut self.klappe;
        k.offen = false;
        k.oben.zu(nun, 0., m(300.), SCHUB); k.rechts.zu(nun, 0., m(200.), SCHUB); k.mass.zu(nun, 0., m(300.), SCHUB);
        k.schild.zu_nach(nun, 1., m(160.), SANFT, m(120.)); k.inhalt.zu(nun, 0., m(140.), SANFT);
        self.stoff_zu();
    }
    /// Die Pille wächst selbst zu ihren Einstellungen und schiebt die andere weg.
    fn stoff_auf(&mut self, i: usize) {
        let (nun, a, b, c) = (self.nun, self.ms(420.), self.ms(220.), self.ms(110.));
        let s = &mut self.stoffe;
        (s.offen, s.welche) = (Some(i), i);
        s.weite.zu(nun, 1., a, SCHUB); s.innen.zu_nach(nun, 1., b, SANFT, c);
    }
    fn stoff_zu(&mut self) {
        let (nun, a, b) = (self.nun, self.ms(340.), self.ms(120.));
        let s = &mut self.stoffe;
        s.offen = None;
        s.weite.zu(nun, 0., a, SCHUB); s.innen.zu(nun, 0., b, SANFT);
    }
    fn stoff_waehlen(&mut self, i: usize, an: bool) {
        self.stoffe.zuletzt = i;
        self.farbe_gewaehlt(false, self.farbe.aus(if an { STOFFE[i].0 } else { Stoff::Voll }), true, true);
    }
    fn stoffregler_zu(&mut self, i: usize, j: usize, x: f32) {
        let Some(q) = self.treffer.iter().find(|t| t.z == Ziel::StoffRegler(i, j)).map(|t| t.r) else { return };
        self.stoffregler_wert(i, j, (x - q.x - 10.) / (q.b - 20.));
    }
    fn stoffregler_wert(&mut self, i: usize, j: usize, v: f32) {
        let v = (v.clamp(0., 1.) * 100.).round() / 100.;
        if self.stoffe.regler[i][j] == v { return; }
        self.stoffe.regler[i][j] = v;
        let _ = self.auftrag.send(Auftrag::Regler(self.stoffe.regler, self.stoffe.auto));
    }
    fn klappe_zu_menue(&mut self) { let (nun, ms) = (self.nun, self.ms(140.)); if let Some(m) = &mut self.menue { if m.offen { m.offen = false; m.da.zu(nun, 0., ms, SANFT); m.gross.zu(nun, 0.6, ms, AUS); } } }
    fn test_auf(&mut self, key: &str) {
        let Some(id) = self.id_von(key) else { return };
        // Wächst aus der Stelle, an der man geklickt hat
        let von = self.treffer.iter().find(|t| t.z == Ziel::Testen(key.into())).map_or((self.b / 2., self.h / 2.), |t| t.r.mitte());
        let mut da = Ueb::neu(0.);
        da.zu(self.nun, 1., self.ms(300.), SCHUB);
        let mix = Mix { offen: false, mit: None, anteil: 0.5, auf: Ueb::neu(0.), da: Ueb::neu(0.), knopf: Ueb::neu(0.), reihe: 0, farbe: self.farbe, paare: HashMap::new(), fertig: HashMap::new() };
        // Auch der erste Übergang fließt: von der Hand, mit der man gerade geklickt hat
        let modell = |ich: &Self, id: &str| ich.designs.get(id).is_some_and(|d| d.modell);
        let hand = if modell(self, &self.stand.id) && modell(self, &id) { self.stand.id.clone() } else { id.clone() };
        let px = self.stand.px;
        let maus = Fluessig { zeigt: self.einzeln(&hand, 1, px, true, None).map(|s| { let b = Arc::new(vec![s.bild.clone()]); (s, b) }), ..Default::default() };
        self.test = Some(Test { id, offen: true, da, von, klicks: 0, text: None, balken: 0., licht: [Ueb::neu(0.); 2], mix, maus, vorschau: Fluessig::default() });
    }
    fn test_zu(&mut self) {
        let (nun, ms) = (self.nun, self.ms(180.));
        if let Some(t) = &mut self.test { t.offen = false; t.da.zu(nun, 0., ms, AUS); }
        self.wach.set(true);
    }
    pub fn hinweis_auf(&mut self) {
        let mut da = Ueb::neu(0.);
        da.zu(self.nun, 1., self.ms(300.), SCHUB);
        self.hinweis = Some(Hinweis { offen: true, laeuft: false, da });
        self.fokus = None;
        self.wach.set(true);
    }
    fn hinweis_zu(&mut self) {
        let (nun, ms) = (self.nun, self.ms(180.));
        if let Some(h) = &mut self.hinweis { h.offen = false; h.da.zu(nun, 0., ms, AUS); }
        self.fokus = None;
    }
    fn hinweis_offen(&self) -> bool { self.hinweis.as_ref().is_some_and(|h| h.offen) }
    fn test_offen(&self) -> bool { self.test.as_ref().is_some_and(|t| t.offen) }
    /// Ein Cursor eines Designs als einzelnes Bild. px 0: das große Vorschaubild. roh: noch ungefärbt, sonst in der gewählten Farbe.
    fn einzeln(&mut self, id: &str, form: usize, px: u32, roh: bool, nr: Option<usize>) -> Option<Stufe> {
        let s = if px == 0 {
            let bild = self.bilder.get(&(id.to_string(), FORMEN[form].to_string()))?[0].clone();
            Stufe { hx: bild.b as i32 / 2, hy: bild.h as i32 / 2, bild, ms: 0 }
        } else {
            let (b, l) = self.streifen(id, FORMEN[form], px)?;
            let i = nr.unwrap_or(if l.dauernd { 0 } else { l.anzahl - 1 });
            Stufe { bild: b.stufen[0].ausschnitt((i * l.b, 0, (i + 1) * l.b, l.h)), hx: l.x, hy: l.y, ms: 0 }
        };
        if roh || !self.designs.get(id)?.modell { return Some(s); }
        let f = self.farbe.aus(Stoff::Voll);
        Some(Stufe { bild: Bild { px: s.bild.px.iter().map(|p| f.auf(*p)).collect(), ..s.bild }, ..s })
    }
    /// Das Design im Test, sein Partner und ob beide mitgelieferte Modelle sind. Nur dann bleibt der Mix umfärbbar.
    fn test_wer(&self) -> Option<(String, Option<String>, bool)> {
        let t = self.test.as_ref()?;
        let modell = |id: &String| self.designs.get(id).is_some_and(|d| d.modell);
        Some((t.id.clone(), t.mix.mit.clone(), modell(&t.id) && t.mix.mit.as_ref().is_none_or(modell)))
    }
    fn test_farbe(&self, f: Farbe) -> Option<Farbe> { let (_, _, roh) = self.test_wer()?; if roh { Some(f) } else { (f.f[6] < 1.).then_some(Farbe { vorlage: false, ..f }) } }
    /// Was der Test für eine Form zeigt, gemischt oder nicht. Fehlt sie, zeigt er den Pfeil. nr: Bild der Ladeanimation
    fn test_stufe(&mut self, form: usize, px: u32, nr: Option<usize>) -> Option<Stufe> {
        let (a, mit, roh) = self.test_wer()?;
        let hat = |ich: &Self, id: &str, f: usize| px == 0 || ich.designs.get(id).is_some_and(|d| d.laeufe.contains_key(&(FORMEN[f].to_string(), px)));
        let form = if hat(self, &a, form) { form } else { 0 };
        let Some(b) = mit else { return self.einzeln(&a, form, px, roh, nr) };
        let anteil = self.test.as_ref()?.mix.anteil;
        if form == 3 || !hat(self, &b, form) || anteil == 0. || anteil == 1. {
            let wer = if hat(self, &b, form) && anteil >= 0.5 { &b } else { &a };
            return self.einzeln(wer, form, px, roh, nr);
        }
        let farbe = self.farbe;
        let m = &mut self.test.as_mut()?.mix;
        if m.farbe != farbe { m.farbe = farbe; m.paare.clear(); m.fertig.clear(); }
        if let Some((v, s)) = m.fertig.get(&(form, px)) { if *v == anteil { return Some(s.clone()); } }
        if !m.paare.contains_key(&(form, px)) {
            let (sa, sb) = (self.einzeln(&a, form, px, roh, None)?, self.einzeln(&b, form, px, roh, None)?);
            self.test.as_mut()?.mix.paare.insert((form, px), Paar::neu(&sa, &sb, if px == 24 { 3 } else { 2 }));
        }
        let m = &mut self.test.as_mut()?.mix;
        let s = m.paare[&(form, px)].gemischt(anteil);
        m.fertig.insert((form, px), (anteil, s.clone()));
        Some(s)
    }
    /// Der Mauszeiger, solange die Testfläche offen ist. Jede Form fließt direkt in die nächste.
    fn test_zeiger(&mut self) -> Option<Zeiger> {
        let form = match &self.unter {
            _ if self.druck == Some(Ziel::TestFeld(1)) => 2,
            Some(Ziel::TestFeld(i)) => i + 1,
            None | Some(Ziel::TestAus | Ziel::TestGrund | Ziel::Griff | Ziel::Farben | Ziel::StoffFeld) => 0,
            Some(z) => self.treffer.iter().any(|t| t.z == *z && t.an) as usize,
        };
        let (a, mit, _) = self.test_wer()?;
        let (px, nun, ruhig) = (self.stand.px, self.nun, self.ruhig);
        let was = (form, mit.clone());
        let t = self.test.as_ref()?;
        let ruht = t.maus.was.as_ref() == Some(&was) && !t.maus.fliesst(nun);
        // Die Ladeanimation beginnt, wenn der Übergang fertig ist.
        let wer = mit.filter(|_| t.mix.anteil >= 0.5).unwrap_or(a);
        let lauf = self.designs.get(&wer).and_then(|d| d.laeufe.get(&(FORMEN[form].to_string(), px))).filter(|l| l.dauernd && !ruhig).cloned();
        let nr = lauf.as_ref().map(|l| if ruht { ((nun - t.maus.ruht_seit).max(0.) * 1000. / l.ms as f64) as usize % l.anzahl } else { 0 });
        let ziel = self.test_stufe(form, px, nr);
        let farbe = self.test_farbe(self.durchsichtig(self.farbe));
        let k = if px == 24 { 3 } else { 2 };
        let f = &mut self.test.as_mut()?.maus;
        match ziel { Some(z) => f.zeig(nun, was, z, k, ruhig), None => self.wach.set(true) } // noch nicht geladen: Der alte bleibt so lange
        if f.flug.is_some() || lauf.is_some() { self.wach.set(true); }
        let (s, b) = f.zeigt.as_ref()?;
        Some(Zeiger::Eigen { b: BildRef { stufen: b.clone(), farbe }, teil: (0, 1), hx: s.hx, hy: s.hy })
    }
    /// Alle Designs, mit denen man mischen kann
    fn mix_wahl(&self) -> Vec<String> { let id = self.test.as_ref().map(|t| &t.id); self.galerie.iter().filter_map(|e| e.id.clone()).filter(|i| Some(i) != id).collect() }
    /// Spalten und sichtbare Reihen der Auswahl, Höhe des ganzen Bereichs und ob die drei Felder daneben noch Platz haben
    fn mix_mass(&self) -> (usize, usize, f32, bool) {
        let b = (self.b - 32.).min(720.);
        let spalten = ((b - 48. + 4.) / 44.).floor().max(1.) as usize;
        let reihen = self.mix_wahl().len().div_ceil(spalten).clamp(1, 3);
        let h = 122. + 44. * reihen as f32 - 4.;
        (spalten, reihen, h, b >= 600. && self.h >= 100. + 88. + 176. + 16. + h + 32.)
    }
    fn mix_setzen(&mut self, v: f32) { if let Some(t) = &mut self.test { t.mix.anteil = v.clamp(0., 1.); } self.wach.set(true); }
    fn mix_zu(&mut self, x: f32) { if let Some(q) = self.treffer.iter().find(|t| t.z == Ziel::TestMix).map(|t| t.r) { self.mix_setzen((x - q.x - 14.) / (q.b - 28.)); } }
    /// Die ganze Fläche und ihre drei Felder. In schmalen Fenstern liegen die Felder untereinander.
    /// Beim Mischen wächst sie. Ist dafür kein Platz, nimmt das Mischen den Platz der Felder ein.
    fn test_r(&self) -> (R, [R; 3]) {
        let (_, _, mh, beide) = self.mix_mass();
        let auf = self.test.as_ref().map_or(0., |t| self.w(&t.mix.auf));
        let hoch = |felder: f32| felder + auf * if beide { mh + 16. } else { mh - felder };
        const OBEN: f32 = 100.;
        const UNTEN: f32 = 88.;
        let b = (self.b - 32.).min(720.);
        if b < 600. {
            let f = ((self.h - 32. - OBEN - UNTEN - 20.) / 3.).min(112.);
            let q = R::um(self.b / 2., self.h / 2., b, OBEN + UNTEN + hoch(3. * f + 20.));
            return (q, std::array::from_fn(|i| r(q.x + 24., q.y + OBEN + i as f32 * (f + 10.), b - 48., f)));
        }
        let q = R::um(self.b / 2., self.h / 2., b, OBEN + UNTEN + hoch(176.));
        let f = (b - 48. - 24.) / 3.;
        (q, std::array::from_fn(|i| r(q.x + 24. + i as f32 * (f + 12.), q.y + OBEN, f, 176.)))
    }
    /// Das Textfeld und der Anfang seines Texts
    fn test_text_r(&self) -> (R, f32) { let f = self.test_r().1[1]; let (x, y) = f.mitte(); (R::um(x, y - 10., f.b - 32., 40.), f.x + 28.) }
    /// Vor welchem Zeichen des Testtexts die Stelle x liegt
    fn test_zeichen(&self, x: f32) -> usize {
        let links = self.test_text_r().1;
        (0..=TESTTEXT.len()).min_by(|a, b| { let d = |i: usize| (links + self.breite(&TESTTEXT[..i], KNOPF) - x).abs(); d(*a).total_cmp(&d(*b)) }).unwrap()
    }
    fn menue_r(&self) -> (R, [f32; 2]) {
        let b = self.breite("In den Papierkorb", stil(15., 500., 0.)) + 44.;
        let m = self.menue.as_ref().unwrap();
        let eigen = self.galerie.iter().find(|e| e.key == m.id).and_then(|e| self.designs.get(e.id.as_ref()?)).is_some_and(|d| d.eigen);
        (r(m.x, m.y, b, 12. + 38.5 * if eigen { 2. } else { 1. }), [1., eigen as u8 as f32])
    }
    fn menue_auf(&mut self, key: String, x: f32, y: f32) {
        self.menue = Some(Menue { id: key, offen: true, da: Ueb::neu(0.), gross: Ueb::neu(0.6), x, y, zeile: Ueb::neu(0.), zeile_da: Ueb::neu(0.), von: (x, y) });
        let q = self.menue_r().0;
        let (nun, a, b) = (self.nun, self.ms(180.), self.ms(260.));
        let (w, h) = (self.b, self.h);
        let m = self.menue.as_mut().unwrap();
        if x + q.b > w - 8. { m.x = x - q.b; }
        if y + q.h > h - 8. { m.y = y - q.h; }
        m.da.zu(nun, 1., a, SANFT);
        m.gross.zu(nun, 1., b, AUS);
    }
    fn klick(&mut self, z: Ziel) {
        self.wach.set(true);
        match z {
            Ziel::Fenster(i) => self.befehle.push([Befehl::Klein, Befehl::Gross, Befehl::Zu][i]),
            Ziel::Licht => { let d = self.nacht.ziel < 0.5; self.dunkel(d); self.befehle.push(Befehl::Aussehen(d)); }
            Ziel::Farbknopf => self.klappe_auf(),
            Ziel::Tupfer(pack, i) => self.farbe_gewaehlt(pack, mit_rand(FARBEN[i].1).aus(self.stoff_von(pack)), true, true),
            Ziel::Auto => { self.stoffe.auto = !self.stoffe.auto; let _ = self.auftrag.send(Auftrag::Regler(self.stoffe.regler, self.stoffe.auto)); }
            Ziel::Stoff(i) => {
                let an = self.farbe.stoff != STOFFE[i].0;
                self.stoff_waehlen(i, an);
                if an && self.glas != Glas::Laeuft { self.klappe_zu(); self.hinweis_auf(); }
            }
            Ziel::HinweisLos => { if let Some(h) = &mut self.hinweis { h.laeuft = true; } self.fokus = None; self.befehle.push(Befehl::Einrichten); }
            Ziel::HinweisOhne => { if !self.hinweis.as_ref().is_some_and(|h| h.laeuft) { self.befehle.push(Befehl::OhneGlas); } self.hinweis_zu(); }
            Ziel::StoffKnopf(i) => { if self.farbe.stoff != STOFFE[i].0 { self.stoff_waehlen(i, true); } self.stoff_auf(i); }
            Ziel::StoffZu => self.stoff_zu(),
            Ziel::Neu => if self.einzug.is_none() { self.befehle.push(Befehl::Dialog) },
            Ziel::PackStart => self.bau_auf(),
            Ziel::Karte(k) | Ziel::Mini(k, _) => {
                let px = self.stand.px;
                if let Some(id) = self.galerie.iter().find(|e| e.key == k).and_then(|e| e.id.clone()) { self.anwenden(&id, px, true); }
            }
            Ziel::Weg(k) => self.entfernen(&k),
            Ziel::Testen(k) => self.test_auf(&k),
            Ziel::TestZu | Ziel::TestAus => self.test_zu(),
            Ziel::TestFeld(0) => if let Some(t) = &mut self.test { t.klicks += 1; },
            Ziel::TestNehmen => if let Some((a, mit, _)) = self.test_wer() {
                let anteil = self.test.as_ref().unwrap().mix.anteil;
                self.test_zu();
                let px = self.stand.px;
                match mit {
                    Some(b) if anteil > 0. && anteil < 1. => { self.zeige("Dein Mix wird gebaut"); let _ = self.auftrag.send(Auftrag::Mischen(a, b, anteil, self.farbe.aus(Stoff::Voll))); }
                    Some(b) if anteil == 1. => self.anwenden(&b, px, true),
                    _ => self.anwenden(&a, px, true),
                }
            },
            Ziel::TestMischen => {
                let (nun, a, b) = (self.nun, self.ms(380.), self.ms(220.));
                if let Some(t) = &mut self.test { let m = &mut t.mix; m.offen = !m.offen; let z = m.offen as u8 as f32; m.auf.zu(nun, z, a, SCHUB); m.da.zu(nun, z, b, SANFT); }
            }
            // Noch ein Klick auf dasselbe Design nimmt es wieder heraus.
            Ziel::TestMit(id) => if let Some(t) = &mut self.test { let m = &mut t.mix; m.mit = Some(id).filter(|i| m.mit.as_ref() != Some(i)); m.paare.clear(); m.fertig.clear(); },
            Ziel::MenueTat(i) => {
                let k = self.menue.as_ref().unwrap().id.clone();
                self.klappe_zu_menue();
                if i == 0 { self.klick(Ziel::Karte(k)) } else { self.entfernen(&k) }
            }
            Ziel::Teil(id) => {
                let (s, nr) = (self.schritt, self.bau_nr);
                let Some(b) = &mut self.bau else { return };
                if b.baut { return; }
                b.wahl[s] = Some(id);
                let warten = if self.ruhig { 0. } else { 0.38 }; // erst soll die Karte volllaufen, dann geht es weiter
                self.spaeter.push((self.nun + warten, Spaeter::Weiter(s, nr)));
            }
            Ziel::Groesse(i) => { let id = self.stand.id.clone(); self.anwenden(&id, GROESSEN[i], true); }
            Ziel::Zurueck => if let Some(v) = self.verlauf.pop() { self.farbe_zeigen(v.farbe, false); self.anwenden(&v.id, v.px, false); let _ = self.auftrag.send(Auftrag::Farbe(v.farbe)); },
            Ziel::Schritt(i) => if i < 4 || self.bau_fertig() { if i != self.schritt { self.schritt_zeigen(i); } },
            Ziel::Abbrechen => self.bau_zu(),
            Ziel::Benutzen => if self.bau_fertig() {
                let b = self.bau.as_mut().unwrap();
                if b.baut { return; }
                b.baut = true;
                let wahl = b.wahl.clone().map(|w| w.unwrap());
                let _ = self.auftrag.send(Auftrag::Pack(wahl, b.farbe));
                self.bau_status = Some("Dein Pack wird gebaut.".into());
            },
            _ => {}
        }
    }
    fn kante(&self, x: f32, y: f32) -> Option<u8> {
        if self.voll { return None; }
        let ecke = |a: f32, w: f32| if a < 12. { 1 } else if a >= w - 12. { 2 } else { 0 };
        let (ex, ey) = (ecke(x, self.b), ecke(y, self.h));
        // 1 oben, 2 unten, 4 links, 8 rechts, wie Wayland es zählt
        if ex > 0 && ey > 0 { return Some([0, 4, 8][ex] | [0, 1, 2][ey]); }
        if y < 5. { Some(1) } else if y >= self.h - 5. { Some(2) } else if x < 5. { Some(4) } else if x >= self.b - 5. { Some(8) } else { None }
    }
    fn bei(&self, x: f32, y: f32) -> Option<&Treffer> { self.treffer.iter().rev().find(|t| t.r.hat(x, y)) }
    pub fn maus_bewegt(&mut self, x: f32, y: f32) {
        self.maus = Some((x, y));
        self.wach.set(true);
        if let Some((pack, i)) = self.regler { self.regler_zu(pack, i, x, false); }
        if let Some((i, j)) = self.stoffe.zieht { self.stoffregler_zu(i, j, x); }
        if let Some((sx, sy)) = self.zieh_start { if (x - sx).hypot(y - sy) >= 4. { self.zieh_start = None; self.druck = None; self.befehle.push(Befehl::Ziehen); } }
        if self.griff.is_some() { self.griff_zu(x); }
        if self.druck == Some(Ziel::TestMix) { self.mix_zu(x); }
        if self.druck == Some(Ziel::TestFeld(1)) { let i = self.test_zeichen(x); if let Some(Test { text: Some(t), .. }) = &mut self.test { t.1 = i; } }
    }
    pub fn maus_weg(&mut self) { self.maus = None; self.zieh_start = None; self.wach.set(true); }
    /// Der Desktop hat die Maus übernommen, etwa beim Verschieben. Das Loslassen kommt dann nicht mehr an.
    pub fn maus_verloren(&mut self) { self.druck = None; self.zieh_start = None; self.regler = None; self.stoffe.zieht = None; }
    pub fn maus_taste(&mut self, links: bool, runter: bool, doppelt: bool) {
        self.wach.set(true);
        let Some((x, y)) = self.maus else { return };
        if !links {
            let k = self.bei(x, y).and_then(|t| match &t.z { Ziel::Karte(k) | Ziel::Mini(k, _) => Some(k.clone()), _ => None });
            if runter { self.klappe_zu_menue(); self.rechts = k; }
            else if let (Some(a), Some(b)) = (self.rechts.take(), k) { if a == b && self.galerie.iter().any(|e| e.key == a && e.id.is_some()) { self.menue_auf(a, x, y); } }
            return;
        }
        if !runter {
            let war = self.druck.take();
            if self.stoffe.zieht.take().is_some() { return; }
            if let Some((pack, i)) = self.regler.take() { self.regler_zu(pack, i, x, true); return; }
            self.zieh_start = None;
            if self.griff_los(true) { return; }
            if let (Some(a), Some(t)) = (war, self.bei(x, y)) { if t.z == a && t.an { self.klick(a); } }
            return;
        }
        self.fokus = None;
        if let Some(k) = self.kante(x, y) { self.befehle.push(Befehl::Kante(k)); return; }
        let Some((z, an, q)) = self.bei(x, y).map(|t| (t.z.clone(), t.an, t.r)) else { return };
        if self.menue.as_ref().is_some_and(|m| m.offen) && !matches!(z, Ziel::Menue | Ziel::MenueTat(_)) { self.klappe_zu_menue(); return; }
        if self.klappe.offen && !matches!(z, Ziel::Licht | Ziel::Farben | Ziel::Auto | Ziel::Tupfer(false, _) | Ziel::Regler(false, _) | Ziel::Stoff(_) | Ziel::StoffKnopf(_) | Ziel::StoffFeld | Ziel::StoffZu | Ziel::StoffRegler(..)) { self.klappe_zu(); return; }
        if matches!(z, Ziel::Hero | Ziel::Griff) { if doppelt { self.befehle.push(Befehl::Gross) } else { self.zieh_start = Some((x, y)); } return; }
        if !an { return; }
        match &z {
            Ziel::Regler(pack, i) => { self.regler = Some((*pack, *i)); self.regler_zu(*pack, *i, x, false); }
            Ziel::StoffRegler(i, j) => { self.stoffe.zieht = Some((*i, *j)); self.stoffregler_zu(*i, *j, x); }
            Ziel::Neu => if !self.ruhig { self.kachel.s.tempo -= 1.6; },
            Ziel::Groesse(i) if GROESSEN[*i] == self.stand.px => {
                // Von der sichtbaren Stelle aus greifen, auch wenn die Pille noch gleitet.
                let m = self.pille[0].0.wert(self.nun) + self.pille[0].1.wert(self.nun) / 2.;
                self.griff = Some(Griff { start: x, mitte: m, ziel: m, geschoben: false });
            }
            Ziel::Karte(k) | Ziel::Mini(k, _) => self.klickpunkt(&k.clone(), x, y),
            Ziel::Teil(k) => self.klickpunkt(&format!("t{k}"), x, y),
            Ziel::TestMix => self.mix_zu(x),
            Ziel::TestFeld(1) => { let i = self.test_zeichen(x); if let Some(t) = &mut self.test { t.text = Some((i, i)); } }
            _ => {}
        }
        let _ = q;
        self.druck = Some(z);
    }
    fn klickpunkt(&mut self, key: &str, _x: f32, _y: f32) { if let Some(k) = self.karten.get_mut(key) { k.klick = k.maus; } }
    fn regler_zu(&mut self, pack: bool, i: usize, x: f32, fertig: bool) {
        let Some(q) = self.treffer.iter().find(|t| t.z == Ziel::Regler(pack, i)).map(|t| t.r) else { return };
        self.regler_wert(pack, i, ((x - q.x - 14.) / (q.b - 28.)).clamp(0., 1.), fertig);
    }
    fn stoff_von(&self, pack: bool) -> Stoff { if pack { Stoff::Voll } else { self.farbe.stoff } }
    fn regler_wert(&mut self, pack: bool, i: usize, v: f32, fertig: bool) {
        let p = if pack { &mut self.packpalette } else { &mut self.palette };
        if i == 0 { p.hsl = [(v * 359.).round(), p.hsl[1].max(0.85), p.hsl[2].clamp(0.35, 0.7)]; } else { p.hsl[2] = (v * 100.).round() / 100.; }
        let f = mit_rand3(von_hsl(p.hsl)).aus(self.stoff_von(pack));
        self.farbe_gewaehlt(pack, f, fertig, false);
    }
    /// Mitte und Breite der drei Größen, von links im Schalter gemessen
    fn felder(&self) -> [(f32, f32); 3] {
        let mut x = 4.;
        ["Klein", "Mittel", "Groß"].map(|t| { let b = self.breite(t, self.schalter_stil()) + 2. * self.schalter_rand(); x += b; (x - b / 2., b) })
    }
    fn griff_zu(&mut self, x: f32) {
        let f = self.felder();
        let ms = self.ms(0.);
        let Some(g) = &mut self.griff else { return };
        let weg = x - g.start;
        if !g.geschoben && weg.abs() < 3. { return; }
        g.geschoben = true;
        let roh = g.mitte + weg;
        let m = roh.clamp(f[0].0, f[2].0);
        g.ziel = m;
        let i = if m <= f[1].0 { 1 } else { 2 };
        let anteil = (m - f[i - 1].0) / (f[i].0 - f[i - 1].0);
        let b = f[i - 1].1 + (f[i].1 - f[i - 1].1) * anteil;
        let ueber = roh - m; // am Rand gibt die Pille nur noch ein wenig nach
        let _ = ms;
        self.pille[0] = (Ueb::neu(m - b / 2. + 14. * ueber / (ueber.abs() + 60.)), Ueb::neu(b));
    }
    fn griff_los(&mut self, gilt: bool) -> bool {
        let Some(g) = self.griff.take() else { return false };
        if !g.geschoben { return false; }
        if gilt {
            let f = self.felder();
            let i = (0..3).min_by(|a, b| (f[*a].0 - g.ziel).abs().total_cmp(&(f[*b].0 - g.ziel).abs())).unwrap();
            let id = self.stand.id.clone();
            self.anwenden(&id, GROESSEN[i], true);
        }
        true
    }
    /// fein: vom Touchpad, folgt direkt. Sonst gleitet die Seite zur neuen Stelle.
    pub fn rad(&mut self, dy: f32, fein: bool) {
        if self.hinweis_offen() { return; }
        if self.test_offen() {
            let (spalten, sichtbar, ..) = self.mix_mass();
            let max = self.mix_wahl().len().div_ceil(spalten) - sichtbar.min(self.mix_wahl().len().div_ceil(spalten));
            if let Some(t) = &mut self.test { t.mix.reihe = if dy > 0. { t.mix.reihe + 1 } else { t.mix.reihe.saturating_sub(1) }.min(max); }
            self.wach.set(true);
            return;
        }
        self.klappe_zu_menue();
        let ziel = (self.roll_ziel + dy).clamp(0., self.roll_max());
        if fein { self.roll_ziel = ziel; self.roll = ziel; } else { self.roll_ziel = ziel.round(); }
        self.wach.set(true);
    }
    pub fn taste(&mut self, t: Taste) {
        self.wach.set(true);
        let seite = self.h * 0.85;
        match t {
            // Erst entscheiden, dann weiter
            Taste::Weg if self.hinweis_offen() => {}
            Taste::Weg => {
                if self.menue.as_ref().is_some_and(|m| m.offen) { self.klappe_zu_menue() }
                else if let Some(i) = self.stoffe.offen { self.stoff_zu(); self.fokus = Some(Ziel::StoffKnopf(i)); }
                else if self.klappe.offen { self.klappe_zu(); self.fokus = Some(Ziel::Farbknopf); }
                else if self.test_offen() { self.test_zu() }
                else { self.bau_zu() }
            }
            Taste::Tab | Taste::TabZurueck => {
                let menue = self.menue.as_ref().is_some_and(|m| m.offen);
                let (klappe, bau) = (self.klappe.offen, self.bau.is_some());
                let alle: Vec<(Ziel, R)> = self.treffer.iter().filter(|t| t.an && match &t.z {
                    Ziel::HinweisLos | Ziel::HinweisOhne => true,
                    _ if self.hinweis_offen() => false,
                    Ziel::HinweisGrund => false,
                    Ziel::MenueTat(_) => true,
                    _ if menue => false,
                    Ziel::Auto | Ziel::Tupfer(false, _) | Ziel::Regler(false, _) | Ziel::Stoff(_) | Ziel::StoffKnopf(_) | Ziel::StoffZu | Ziel::StoffRegler(..) => klappe,
                    _ if klappe => false,
                    Ziel::TestFeld(i) => *i == 0,
                    Ziel::TestZu | Ziel::TestNehmen | Ziel::TestMischen | Ziel::TestMit(_) | Ziel::TestMix => true,
                    Ziel::TestAus | Ziel::TestGrund => false,
                    _ if self.test_offen() => false,
                    Ziel::Groesse(i) => GROESSEN[*i] == self.stand.px,
                    Ziel::Schritt(i) => *i == self.schritt,
                    Ziel::Hero | Ziel::Griff | Ziel::Farben | Ziel::Menue | Ziel::Dock | Ziel::Mini(..) | Ziel::Final(_) => false,
                    _ => true,
                } && (!bau || !matches!(t.z, Ziel::Farbknopf))).map(|t| (t.z.clone(), t.r)).collect();
                if alle.is_empty() { return; }
                let i = self.fokus.as_ref().and_then(|f| alle.iter().position(|a| a.0 == *f));
                let n = alle.len();
                let i = match (i, t) { (None, Taste::Tab) => 0, (None, _) => n - 1, (Some(i), Taste::Tab) => (i + 1) % n, (Some(i), _) => (i + n - 1) % n };
                let (z, q) = alle[i].clone();
                if matches!(z, Ziel::Karte(_) | Ziel::Teil(_) | Ziel::PackStart | Ziel::Neu | Ziel::Weg(_) | Ziel::Testen(_)) && (q.y < 90. || q.y + q.h > self.h - 110.) { let y = self.roll_ziel + q.mitte().1 - self.h / 2.; self.rollen_zu(y, false); }
                self.fokus = Some(z);
            }
            Taste::Los => if let Some(z) = self.fokus.clone() {
                if self.treffer.iter().any(|t| t.z == z && t.an) { self.klick(z.clone()); if matches!(z, Ziel::Farbknopf | Ziel::PackStart | Ziel::Abbrechen | Ziel::MenueTat(_) | Ziel::Testen(_) | Ziel::TestZu | Ziel::TestNehmen) { self.fokus = None; } }
            },
            Taste::Entfernen => if let Some(Ziel::Karte(k)) = self.fokus.clone() { if self.treffer.iter().any(|t| t.z == Ziel::Weg(k.clone())) { self.entfernen(&k); } },
            Taste::Links | Taste::Rechts | Taste::Hoch | Taste::Runter => {
                let vor = matches!(t, Taste::Rechts | Taste::Runter);
                match self.fokus.clone() {
                    Some(Ziel::Groesse(i)) => { let j = (i + if vor { 1 } else { 2 }) % 3; self.klick(Ziel::Groesse(j)); self.fokus = Some(Ziel::Groesse(j)); }
                    Some(Ziel::Schritt(i)) => { let n = if self.bau_fertig() { 5 } else { 4 }; let j = (i + if vor { 1 } else { n - 1 }) % n; self.klick(Ziel::Schritt(j)); self.fokus = Some(Ziel::Schritt(j)); }
                    Some(Ziel::Regler(pack, i)) => {
                        let h = if pack { self.packpalette.hsl } else { self.palette.hsl };
                        let v = if i == 0 { h[0] / 359. } else { h[2] } + if vor { 0.02 } else { -0.02 };
                        self.regler_wert(pack, i, v.clamp(0., 1.), true);
                    }
                    Some(Ziel::StoffRegler(i, j)) => self.stoffregler_wert(i, j, self.stoffe.regler[i][j] + if vor { 0.05 } else { -0.05 }),
                    Some(Ziel::TestMix) => { let v = self.test.as_ref().map_or(0.5, |t| t.mix.anteil); self.mix_setzen(v + if vor { 0.05 } else { -0.05 }); }
                    Some(Ziel::MenueTat(_)) => self.taste(if vor { Taste::Tab } else { Taste::TabZurueck }),
                    _ if matches!(t, Taste::Hoch | Taste::Runter) => self.rad(if vor { 80. } else { -80. }, false),
                    _ => {}
                }
            }
            Taste::SeiteHoch => self.rad(-seite, false),
            Taste::SeiteRunter => self.rad(seite, false),
            Taste::Anfang => self.rollen_zu(0., false),
            Taste::Ende => self.rollen_zu(f32::MAX, false),
        }
    }
    /// Eine Datei wird über das Fenster gezogen
    pub fn ziehen(&mut self, x: f32, y: f32) {
        if self.zieht.is_none() && !self.ruhig { self.anhaenger.push(Anhaenger::neu(x, y)); }
        self.zieht = Some((x, y));
        if let Some(a) = self.anhaenger.iter_mut().rev().find(|a| a.flug.is_none() && !a.geht) { (a.x.ziel, a.y.ziel) = (x, y); }
        self.wach.set(true);
    }
    pub fn ziehen_weg(&mut self) { self.zieht = None; self.loslassen(); self.anhaenger.retain(|a| a.flug.is_some() || a.geht); self.wach.set(true); }
    pub fn fallen(&mut self, dateien: Vec<PathBuf>) {
        let ort = self.zieht.take();
        self.loslassen();
        self.wach.set(true);
        let erster = self.anhaenger.iter().rposition(|a| a.flug.is_none() && !a.geht).map(|i| self.anhaenger.remove(i));
        if dateien.is_empty() { return; }
        self.bau_zu(); // neue Cursor landen in der Galerie
        self.test_zu();
        if let (Some(e), Some((x, y)), None) = (erster, ort, &self.einzug) {
            self.rollen_zu(0., false);
            for (i, d) in dateien.iter().take(6).enumerate() {
                let mut a = Anhaenger::neu(x, y);
                // Mehrere Dateien fächern auf.
                a.x.tempo = e.x.tempo + if i == 0 { 0. } else { (if i % 2 == 1 { 1. } else { -1. }) * i.div_ceil(2) as f32 * 420. };
                a.y.tempo = e.y.tempo - i as f32 * 130.;
                a.s.ziel = 1.25;
                for f in [&mut a.x, &mut a.y] { (f.kraft, f.daempfung) = (70., 0.6); }
                (a.flug, a.da) = (Some(0.), true);
                a.bild = crate::arbeit::klein(d).map(|b| BildRef { stufen: stufen(b), farbe: None });
                self.anhaenger.push(a);
            }
        }
        self.hinzufuegen(dateien);
    }
    fn loslassen(&mut self) {
        if !self.haelt { return; }
        self.haelt = false;
        self.naehe = 0.;
        for (p, z) in self.zug.iter_mut().zip([0., 0., 1.]) { (p[1].kraft, p[1].daempfung) = (300., 0.8); p[0].ziel = z; } // schwingt nur einen Hauch nach
    }
    /// Der Knopf ist magnetisch. reichweite: Abstand vom Rand, ab dem er greift
    fn magnet(&mut self, mx: f32, my: f32, reichweite: f32) {
        let q = self.neu_r().0;
        let (kx, ky) = q.mitte();
        let (dx, dy) = (mx - kx, my - ky + self.roll);
        let weit = (dx.abs() - q.b / 2.).max(0.).hypot((dy.abs() - q.h / 2.).max(0.));
        let kraft = sanft(1. - weit / reichweite);
        if kraft == 0. || self.bau.is_some() { return self.loslassen(); }
        self.haelt = true;
        self.naehe = kraft;
        for (p, z) in self.zug.iter_mut().zip([dx * 0.03 * kraft, dy * 0.04 * kraft, 1. + 0.012 * kraft]) { (p[1].kraft, p[1].daempfung) = (1100., 1.); p[0].ziel = z; }
    }
    /// Was der Mauszeiger zeigen soll. Auf einem Cursor probiert man ihn gleich aus, mit Übergang.
    pub fn zeiger(&mut self) -> Zeiger {
        let hand = |ich: &mut Ui, form: &str, sys: Form| {
            // Bis der PC umgestellt ist, zeigt die App den neuen Cursor selbst. Danach zeichnet ihn das System, samt Übergängen.
            let id = match &ich.bau { Some(Bau { wahl: [Some(p), ..], .. }) if form == "pfeil" => p.clone(), _ if ich.stand != ich.gespeichert => ich.stand.id.clone(), _ => return Zeiger::System(sys) };
            let px = ich.stand.px;
            match ich.streifen(&id, form, px) { Some((b, l)) => Zeiger::Eigen { b, teil: (if l.dauernd { 0 } else { l.anzahl - 1 }, l.anzahl), hx: l.x, hy: l.y }, None => Zeiger::System(sys) }
        };
        if let (Some((x, y)), None) = (self.maus, &self.druck) { if let Some(k) = self.kante(x, y) { return Zeiger::System(Form::Kante(k)); } }
        if self.test_offen() && !self.hinweis_offen() { if let Some(z) = self.test_zeiger() { return z; } }
        let (id, form) = match &self.unter {
            Some(Ziel::Karte(k)) => (self.id_von(k), 0),
            Some(Ziel::Mini(k, f)) => (self.id_von(k), *f),
            Some(Ziel::Teil(id)) => (Some(id.clone()).filter(|_| self.schritt < 4), self.schritt.min(3)), // kurz nach dem letzten Klick liegt die alte Karte noch da
            Some(Ziel::Final(i)) => (self.bau.as_ref().and_then(|b| b.wahl[FINALE[*i].2].clone()), FORMEN.iter().position(|f| *f == FINALE[*i].1).unwrap()),
            None | Some(Ziel::Hero | Ziel::Griff | Ziel::Farben | Ziel::StoffFeld | Ziel::Menue | Ziel::Dock) => return hand(self, "pfeil", Form::Pfeil),
            Some(z) => {
                let an = self.treffer.iter().any(|t| t.z == *z && t.an);
                return if an { hand(self, "hand", Form::Hand) } else { hand(self, "pfeil", Form::Pfeil) };
            }
        };
        let (Some(id), px) = (id, self.stand.px) else { return Zeiger::System(Form::Pfeil) };
        let seit = self.probe.as_ref().map_or(self.nun, |p| p.1);
        let Some((b, l)) = self.streifen(&id, FORMEN[form], px) else { return Zeiger::System(Form::Pfeil) };
        let i = ((self.nun - seit) * 1000. / l.ms as f64) as usize;
        let ende = if l.dauernd { 0 } else { l.anzahl - 1 };
        let i = if self.ruhig { ende } else if l.dauernd { i % l.anzahl } else { i.min(ende) };
        if !self.ruhig && (l.dauernd || i < ende) { self.wach.set(true); }
        Zeiger::Eigen { b, teil: (i, l.anzahl), hx: l.x, hy: l.y }
    }
    fn id_von(&self, key: &str) -> Option<String> { self.galerie.iter().find(|e| e.key == key)?.id.clone() }
}
include!("szene.rs");
#[cfg(test)]
impl Ui {
    pub fn ort(&self, z: &Ziel) -> Option<R> { self.treffer.iter().find(|t| t.z == *z).map(|t| t.r) }
    pub fn schluessel(&self, i: usize) -> String { self.galerie[i].key.clone() }
    pub fn kopf_mitte(&self) -> f32 { self.neu_r().1 + self.hero_text().1.px }
    pub fn kopf_weg(&self) -> f32 { self.lettern.iter().map(|f| f[0].wert.hypot(f[1].wert)).fold(0., f32::max) }
    /// Klicks, Markierung und Balken der Testfläche
    pub fn test_stand(&self) -> Option<(String, u32, Option<(usize, usize)>, f32)> { self.test.as_ref().map(|t| (t.id.clone(), t.klicks, t.text, t.balken)) }
    pub fn aktiv(&self) -> &str { &self.stand.id }
    pub fn anteil(&self) -> f32 { self.test.as_ref().unwrap().mix.anteil }
    pub fn regler(&self) -> Regler { self.stoffe.regler }
    #[cfg(test)]
    pub fn auto(&self) -> bool { self.stoffe.auto }
    pub fn stoff(&self) -> Stoff { self.farbe.stoff }
    pub fn status(&self) -> &str { &self.status }
    pub fn neu_status(&self) -> &str { &self.neu_status }
}
