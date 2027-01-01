//! Alles ohne Oberfläche: Designs finden, hinzufügen, zusammenstellen und in KDE einstellen.
use crate::uebergang::{mischen, mit_uebergang};
use crate::xcursor::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Read};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const GROESSEN: [u32; 3] = [24, 32, 48];
pub const FORMEN: [&str; 4] = ["pfeil", "hand", "text", "warten"];
/// Unter diesen Namen stehen die Formen in einem Design. Ab `greifen` nur als Bild, für die Übersicht am Ende des Pack-Bauens.
const DATEIEN: [(&str, &[&str]); 10] = [
    ("pfeil", &["default", "left_ptr"]), ("hand", &["pointer", "hand2"]), ("text", &["text", "xterm"]), ("warten", &["wait", "watch"]),
    ("greifen", &["grab", "openhand"]), ("halten", &["grabbing", "closedhand"]), ("schieben", &["move", "fleur", "all-scroll"]),
    ("breite", &["ew-resize", "sb_h_double_arrow"]), ("ecke", &["nwse-resize", "size_fdiag"]), ("verboten", &["not-allowed", "crossed_circle"]),
];
/// Liegt in jedem Design, das über Zeiger dazukam, und enthält den Anzeigenamen
const MARKE: &str = ".zeiger";
/// Liegt zusätzlich in selbst zusammengestellten Packs
const PACK: &str = ".pack";
/// Liegt in umgefärbten Modellen: {"id", "farbe"}. Im Cache steht so die Farbe der Galerie.
const FARBE: &str = ".farbe";
const MAX_DATEI: u64 = 200 << 20;
const MAX_ENTPACKT: u64 = 2 << 30;
/// „Pfeil mit Ladekreis“: Größe von Pfeil und Kreis
const KLEIN: f32 = 0.8;
const ZUSATZ: f32 = 0.48;

fn e(x: impl std::fmt::Display) -> String { x.to_string() }

/// Alle Ordner, mit denen die App arbeitet. Im Test sind es Wegwerf-Ordner.
#[derive(Clone)]
pub struct Orte { pub icons: PathBuf, pub system: PathBuf, pub cache: PathBuf, pub modelle: PathBuf, pub config: PathBuf, pub sober: PathBuf }

/// Bilder nebeneinander in einer Datei, wie sie der Mauszeiger braucht
#[derive(Clone, Debug)]
pub struct Lauf { pub anzahl: usize, pub b: usize, pub h: usize, pub x: i32, pub y: i32, pub ms: u32, pub dauernd: bool }
#[derive(Clone, Debug)]
pub struct Design {
    pub id: String,
    pub name: String,
    pub eigen: bool,
    pub modell: bool,
    /// (Form, Größe) → Lauf. Größe 0 ist das große Bild der Ladeanimation.
    pub laeufe: HashMap<(String, u32), Lauf>,
    /// Form → Name für die Auswahl beim Pack-Bauen
    pub teile: BTreeMap<String, String>,
    pub ordner: PathBuf,
}
pub struct Zustand { pub designs: Vec<Design>, pub aktiv: String, pub groesse: u32, pub farbe: Farbe, pub regler: Regler, pub auto: bool }
/// Einstellungen von Glas und Blur: Deckkraft, Brechung oder Unschärfe, Glanz, Rand. Jeweils 0 bis 1.
pub type Regler = [[f32; 4]; 2];
pub const REGLER: Regler = [[0.06, 0.5, 0.5, 0.1], [0.3, 0.45, 0.35, 0.5]];

/// Ein Ordner, der am Ende von selbst verschwindet
struct Wegwerf(PathBuf);
impl Wegwerf {
    fn neu(in_: &Path) -> Erg<Self> {
        static NR: AtomicUsize = AtomicUsize::new(0);
        let p = in_.join(format!(".zeiger-{}-{}", std::process::id(), NR.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&p).map_err(e)?;
        Ok(Wegwerf(p))
    }
}
impl Drop for Wegwerf { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

fn datei_von(cursors: &Path, form: &str) -> Option<PathBuf> {
    DATEIEN.iter().find(|d| d.0 == form)?.1.iter().map(|n| cursors.join(n)).find(|p| p.exists())
}
fn lesen_von(p: &Path) -> Erg<Satz> { lesen(&fs::read(p).map_err(e)?) }

/// Führt f für alle Einträge auf sechs Fäden aus und meldet den ersten Fehler.
fn parallel<T: Sync>(alle: &[T], f: impl Fn(&T) -> Erg<()> + Sync) -> Erg<()> {
    let nr = AtomicUsize::new(0);
    std::thread::scope(|s| {
        let faeden: Vec<_> = (0..6).map(|_| s.spawn(|| {
            while let Some(x) = alle.get(nr.fetch_add(1, Ordering::Relaxed)) { f(x)?; }
            Ok(())
        })).collect();
        faeden.into_iter().map(|t| t.join().unwrap_or(Err("Beim Rechnen ging etwas schief".into()))).collect()
    })
}

/// Entpackt ein tar- oder zip-Archiv nach `ziel`. Nichts darf daraus hinausschreiben oder hinauszeigen.
fn entpacken(daten: &[u8], ziel: &Path) -> Erg<()> {
    const KEIN: &str = "Diese Datei ist kein Bild und kein Cursor-Paket";
    let sauber = |p: &Path| -> Erg<PathBuf> {
        let mut aus = PathBuf::new();
        for c in p.components() {
            match c { Component::Normal(n) => aus.push(n), Component::CurDir => {}, _ => return Err("Das Paket zeigt aus seinem Ordner hinaus".into()) }
        }
        Ok(aus)
    };
    let wurzel = ziel.canonicalize().map_err(e)?;
    let platz = |p: &Path| -> Erg<PathBuf> {
        let p = wurzel.join(p);
        let eltern = p.parent().unwrap();
        fs::create_dir_all(eltern).map_err(e)?;
        if !eltern.canonicalize().map_err(e)?.starts_with(&wurzel) { return Err("Das Paket zeigt aus seinem Ordner hinaus".into()); }
        if p.symlink_metadata().is_ok_and(|m| !m.is_dir()) { fs::remove_file(&p).map_err(e)?; }
        Ok(p)
    };
    // Ein Link darf nur innerhalb des Pakets zeigen.
    let bleibt_drin = |von: &Path, auf: &Path| {
        let mut tiefe = von.components().count() as i32 - 1;
        auf.components().all(|c| { match c { Component::Normal(_) => tiefe += 1, Component::ParentDir => tiefe -= 1, Component::CurDir => {}, _ => return false }; tiefe >= 0 })
    };
    let mut rest = MAX_ENTPACKT;
    let mut kopieren = |r: &mut dyn Read, p: &Path| -> Erg<()> {
        let n = std::io::copy(&mut r.take(rest + 1), &mut fs::File::create(p).map_err(e)?).map_err(e)?;
        if n > rest { return Err("Das Paket ist zu groß".into()); }
        rest -= n;
        Ok(())
    };
    if daten.starts_with(b"PK") {
        let mut paket = zip::ZipArchive::new(Cursor::new(daten)).map_err(|_| KEIN)?;
        let mut links = vec![];
        for i in 0..paket.len() {
            let mut d = paket.by_index(i).map_err(e)?;
            let name = PathBuf::from(d.name());
            if d.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
                let mut auf = String::new();
                d.take(4096).read_to_string(&mut auf).map_err(e)?;
                if !auf.contains('/') && auf != ".." { links.push((sauber(&name)?, auf)); } // Cursor-Links zeigen immer auf eine Datei daneben
            } else if d.is_dir() { fs::create_dir_all(platz(&sauber(&name)?)?).map_err(e)?; }
            else { kopieren(&mut d, &platz(&sauber(&name)?)?)?; }
        }
        for (name, auf) in links { symlink(auf, platz(&name)?).map_err(e)?; }
        return Ok(());
    }
    let leser: Box<dyn Read> = match daten {
        [0x1f, 0x8b, ..] => Box::new(flate2::read::MultiGzDecoder::new(daten)),
        [b'B', b'Z', b'h', ..] => Box::new(bzip2::read::MultiBzDecoder::new(daten)),
        [0xfd, b'7', b'z', b'X', b'Z', ..] => Box::new(xz2::read::XzDecoder::new_multi_decoder(daten)),
        [0x28, 0xb5, 0x2f, 0xfd, ..] => Box::new(ruzstd::decoding::StreamingDecoder::new(daten).map_err(|_| KEIN)?),
        _ => Box::new(daten),
    };
    let mut paket = tar::Archive::new(leser);
    let mut etwas = false;
    for eintrag in paket.entries().map_err(|_| KEIN)? {
        let mut d = eintrag.map_err(|f| if etwas { e(f) } else { KEIN.into() })?;
        etwas = true;
        let name = sauber(&d.path().map_err(e)?)?;
        let art = d.header().entry_type();
        if name.as_os_str().is_empty() { continue; }
        if art.is_dir() { fs::create_dir_all(platz(&name)?).map_err(e)?; }
        else if art.is_symlink() {
            let auf = d.link_name().map_err(e)?.ok_or("Ein Link im Paket ist leer")?.into_owned();
            if !bleibt_drin(&name, &auf) { return Err("Das Paket zeigt aus seinem Ordner hinaus".into()); }
            symlink(auf, platz(&name)?).map_err(e)?;
        } else if art.is_hard_link() {
            let auf = wurzel.join(sauber(&d.link_name().map_err(e)?.ok_or("Ein Link im Paket ist leer")?)?);
            if !auf.canonicalize().map_err(e)?.starts_with(&wurzel) { return Err("Das Paket zeigt aus seinem Ordner hinaus".into()); }
            fs::copy(auf, platz(&name)?).map_err(e)?;
        } else if art.is_file() || art.is_gnu_sparse() || art.is_contiguous() { kopieren(&mut d, &platz(&name)?)?; }
    }
    if etwas { Ok(()) } else { Err(KEIN.into()) }
}

fn bild_laden(daten: &[u8]) -> Option<image::RgbaImage> {
    let mut daten = daten.to_vec();
    if daten.starts_with(&[0, 0, 2, 0]) && daten.len() > 6 {
        // Windows-Cursor: fast wie ein Icon, nur steht an zwei Stellen der Klickpunkt statt der Farbtiefe
        daten[2] = 1;
        let n = u16::from_le_bytes([daten[4], daten[5]]) as usize;
        for i in 0..n { if let Some(f) = daten.get_mut(6 + 16 * i + 4..6 + 16 * i + 8) { f.copy_from_slice(&[1, 0, 32, 0]); } }
    }
    let mut leser = image::ImageReader::new(Cursor::new(daten)).with_guessed_format().ok()?;
    let mut grenze = image::Limits::default();
    grenze.max_image_width = Some(16384);
    grenze.max_image_height = Some(16384);
    leser.limits(grenze);
    Some(leser.decode().ok()?.to_rgba8())
}
/// Baut aus einem Bild ein Design. Alle anderen Formen kommen von Breeze.
fn aus_bild(roh: &image::RgbaImage, ordner: &Path) -> Erg<()> {
    let bild = Bild::aus_rgba(roh);
    let bild = bild.ausschnitt(bild.rand().ok_or("Das Bild ist ganz durchsichtig")?);
    let alle: Vec<(u32, Stufe)> = [24u32, 32, 48, 64, 96].into_iter().map(|g| {
        let f = g as f32 / bild.b.max(bild.h) as f32;
        let m = |v: usize| ((v as f32 * f).round() as usize).max(1);
        let klein = bild.skaliert(m(bild.b), m(bild.h));
        // Klickpunkt: der sichtbare Punkt, der am weitesten oben links liegt
        let max = klein.px.iter().map(|p| p >> 24).max().unwrap();
        let (_, x, y) = klein.px.iter().enumerate().filter(|(_, p)| **p >> 24 > 127 || **p >> 24 == max).map(|(i, _)| (i % klein.b + i / klein.b, i % klein.b, i / klein.b)).min().unwrap();
        (g, Stufe { bild: klein, hx: x as i32, hy: y as i32, ms: 0 })
    }).collect();
    let c = ordner.join("cursors");
    fs::create_dir_all(&c).map_err(e)?;
    fs::write(c.join("default"), schreiben(alle.iter().map(|(g, s)| (*g, s)))).map_err(e)?;
    for n in ["left_ptr", "arrow", "top_left_arrow"] { symlink("default", c.join(n)).map_err(e)?; }
    Ok(())
}
/// Gibt allen stehenden Cursorn eines Designs den flüssigen Übergang vom Pfeil.
fn uebergaenge(cursors: &Path) -> Erg<()> {
    let zeiger = datei_von(cursors, "pfeil").ok_or("In dem Paket sind keine Linux-Cursor")?.canonicalize().map_err(e)?;
    let pfeil = lesen_von(&zeiger)?;
    let alle: Vec<PathBuf> = fs::read_dir(cursors).map_err(e)?.flatten().filter(|d| d.file_type().is_ok_and(|t| t.is_file())).map(|d| d.path()).collect();
    parallel(&alle, |d| {
        let Ok(ziel) = lesen_von(d) else { return Ok(()) }; // kein Cursor, bleibt wie er ist
        if ziel.values().any(|b| laeuft(b)) { return Ok(()); }
        let selbst = d.canonicalize().is_ok_and(|d| d == zeiger);
        let neu = mit_uebergang(if selbst { None } else { Some(&pfeil) }, &ziel);
        fs::write(d, schreiben(neu.iter().map(|(g, s)| (*g, s)))).map_err(e)
    })
}

fn streifen(alle: &[Stufe]) -> (Bild, Lauf) {
    let m = |f: &dyn Fn(&Stufe) -> i32| alle.iter().map(f).max().unwrap();
    let (x, y) = (m(&|s| s.hx), m(&|s| s.hy));
    let (b, h) = ((x + m(&|s| s.bild.b as i32 - s.hx)) as usize, (y + m(&|s| s.bild.h as i32 - s.hy)) as usize);
    let mut aus = Bild::neu(b * alle.len(), h);
    for (i, s) in alle.iter().enumerate() { aus.auflegen(&s.bild, (i * b) as i32 + x - s.hx, y - s.hy); }
    (aus, Lauf { anzahl: alle.len(), b, h, x, y, ms: alle[0].ms.max(1), dauernd: laeuft(alle) })
}
/// Schreibt Vorschaubilder und Mauszeiger eines Designs nach ziel.
fn rendern(cursors: &Path, ziel: &Path) -> Erg<()> {
    let eltern = ziel.parent().unwrap();
    let tmp = Wegwerf::neu(eltern)?;
    let mut punkte = serde_json::Map::new();
    let sichern = |b: &Bild, name: String| b.als_rgba().save(tmp.0.join(name)).map_err(e);
    for (i, (form, _)) in DATEIEN.iter().enumerate() {
        let Some(datei) = datei_von(cursors, form) else { continue };
        let satz = lesen_von(&datei)?;
        let gross = &satz[&grosse(&satz)];
        let mut eintrag = |g: u32, l: Lauf| { punkte.insert(format!("{form}-{g}"), json!([l.anzahl, l.b, l.h, l.x, l.y, l.ms, l.dauernd])); };
        if laeuft(gross) {
            // Alle Bilder mit demselben Ausschnitt, damit beim Loslaufen nichts springt
            let (s, l) = streifen(gross);
            let mut r = (l.b, l.h, 0, 0);
            for i in 0..l.anzahl { if let Some(q) = s.ausschnitt((i * l.b, 0, (i + 1) * l.b, l.h)).rand() { r = (r.0.min(q.0), r.1.min(q.1), r.2.max(q.2), r.3.max(q.3)); } }
            if r.2 == 0 { r = (0, 0, l.b, l.h); }
            let teile: Vec<Stufe> = (0..l.anzahl).map(|i| Stufe { bild: s.ausschnitt((i * l.b + r.0, r.1, i * l.b + r.2, r.3)), hx: 0, hy: 0, ms: l.ms }).collect();
            let (s, l) = streifen(&teile);
            sichern(&teile[0].bild, format!("{form}.png"))?;
            if i < 4 { sichern(&s, format!("{form}-0.png"))?; eintrag(0, l); }
        } else {
            let b = &steht(gross).bild;
            sichern(&b.rand().map_or(b.clone(), |r| b.ausschnitt(r)), format!("{form}.png"))?;
        }
        if i >= 4 { continue; }
        for g in GROESSEN {
            let (s, l) = streifen(&satz[&naechste(&satz, g)]);
            sichern(&s, format!("{form}-{g}.png"))?;
            eintrag(g, l);
        }
    }
    fs::write(tmp.0.join("punkte.json"), Value::Object(punkte).to_string()).map_err(e)?;
    let _ = fs::remove_dir_all(ziel);
    fs::set_permissions(&tmp.0, fs::Permissions::from_mode(0o755)).map_err(e)?;
    fs::rename(&tmp.0, ziel).map_err(e)
}
pub fn png(p: &Path) -> Option<Bild> { Some(Bild::aus_rgba(&image::open(p).ok()?.to_rgba8())) }

fn index_name(ordner: &Path) -> Option<String> {
    let t = String::from_utf8_lossy(&fs::read(ordner.join("index.theme")).ok()?).into_owned();
    t.lines().find_map(|z| z.strip_prefix("Name=")).map(|n| n.trim().to_string()).filter(|n| !n.is_empty())
}
/// Kleiner Pfeil mit der Ladeanimation unten rechts
fn mit_laden(pfeil: &Satz, laden: &Satz) -> Vec<u8> {
    let klein = |s: &Stufe, quelle: u32, g: u32, faktor: f32| {
        let f = faktor * g as f32 / quelle as f32;
        let m = |v: usize| ((v as f32 * f).round() as usize).max(1);
        (s.bild.skaliert(m(s.bild.b), m(s.bild.h)), (s.hx as f32 * f).round() as i32, (s.hy as f32 * f).round() as i32)
    };
    let (qp, ql) = (grosse(pfeil), grosse(laden));
    let mut alle = vec![];
    for g in [24u32, 32, 48, 64, 96] {
        let (vorn, hx, hy) = klein(steht(&pfeil[&qp]), qp, g, KLEIN);
        for s in &laden[&ql] {
            let zeichen = klein(s, ql, g, ZUSATZ).0;
            let mut bild = Bild::neu(g as usize, g as usize);
            bild.auflegen(&vorn, 0, 0);
            bild.auflegen(&zeichen, (g - g / 2) as i32, (g - g / 2) as i32);
            alle.push((g, Stufe { bild, hx: hx.min(g as i32 - 1), hy: hy.min(g as i32 - 1), ms: s.ms }));
        }
    }
    schreiben(alle.iter().map(|(g, s)| (*g, s)))
}
const MIT_LADEN: &[&str] = &["progress", "left_ptr_watch", "half-busy"];
/// Schreibt einen Cursor unter dem ersten Namen, die anderen zeigen darauf.
fn einsetzen(cursors: &Path, namen: &[&str], inhalt: &[u8]) -> Erg<()> {
    for n in namen { let _ = fs::remove_file(cursors.join(n)); }
    fs::write(cursors.join(namen[0]), inhalt).map_err(e)?;
    for n in &namen[1..] { symlink(namen[0], cursors.join(n)).map_err(e)?; }
    Ok(())
}
fn kopieren(von: &Path, nach: &Path) -> Erg<()> {
    fs::create_dir_all(nach).map_err(e)?;
    for d in fs::read_dir(von).map_err(e)?.flatten() {
        let (p, z) = (d.path(), nach.join(d.file_name()));
        let art = d.file_type().map_err(e)?;
        if art.is_symlink() { symlink(fs::read_link(&p).map_err(e)?, z).map_err(e)?; }
        else if art.is_dir() { kopieren(&p, &z)?; }
        else { fs::copy(&p, &z).map_err(e)?; }
    }
    Ok(())
}
fn faerben(cursors: &Path, mut f: Farbe) -> Erg<()> {
    if f.stoff != Stoff::Voll && f.vorlage {
        // Ein Modell mit durchscheinender Füllung wird davon nicht doppelt durchscheinend.
        let satz = lesen_von(&datei_von(cursors, "pfeil").ok_or("Der Pfeil fehlt")?)?;
        let voll = steht(&satz[&grosse(&satz)]).bild.px.iter().filter(|p| *p >> 8 & 255 == 0).map(|p| p >> 16 & 255).max().unwrap_or(255);
        f.f[6] *= 255. / voll.max(1) as f32;
    }
    for d in fs::read_dir(cursors).map_err(e)?.flatten().filter(|d| d.file_type().is_ok_and(|t| t.is_file())) {
        let mut daten = fs::read(d.path()).map_err(e)?;
        datei_faerben(&mut daten, f)?;
        fs::write(d.path(), daten).map_err(e)?;
    }
    Ok(())
}
/// Roblox zeigt 64 x 64 Punkte und klickt genau in der Mitte. Was nicht passt, wird kleiner.
pub fn fuer_roblox(s: &Stufe) -> image::RgbaImage {
    let mut bild = s.bild.clone();
    for p in &mut bild.px { if *p >> 24 < 8 { *p = 0; } } // die Marke für Glas und Blur
    let mut aus = Bild::neu(64, 64);
    let Some((x0, y0, x1, y1)) = bild.rand() else { return aus.als_rgba() };
    let weit = [s.hx - x0 as i32, s.hy - y0 as i32, x1 as i32 - s.hx, y1 as i32 - s.hy].into_iter().max().unwrap();
    let f = (32. / weit as f32).min(1.);
    let teil = bild.ausschnitt((x0, y0, x1, y1));
    let teil = if f < 1. { teil.skaliert(((teil.b as f32 * f) as usize).max(1), ((teil.h as f32 * f) as usize).max(1)) } else { teil };
    let ort = |klick: i32, rand: usize| 32 - ((klick - rand as i32) as f32 * f).round() as i32;
    aus.auflegen(&teil, ort(s.hx, x0), ort(s.hy, y0));
    aus.als_rgba()
}
/// Wie es um den Zusatz in glas/ steht, den Liquid Glass und Blur brauchen
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Glas { Laeuft, Fehlt, /** eingebaut, aber nicht geladen */ Ruht, /** hier lässt er sich nicht bauen */ GehtNicht }
fn lauf_befehl(b: &mut Command) -> Erg<String> {
    let aus = b.env("LC_ALL", "C").stdin(std::process::Stdio::null()).output().map_err(|f| format!("{}: {f}", b.get_program().to_string_lossy()))?;
    if aus.status.success() { Ok(String::from_utf8_lossy(&aus.stdout).into_owned()) } else { Err(String::from_utf8_lossy(&aus.stderr).trim().to_string()) }
}

impl Orte {
    pub fn echt() -> Erg<Self> {
        let heim = PathBuf::from(std::env::var_os("HOME").ok_or("HOME fehlt")?);
        let exe = std::env::current_exe().and_then(|p| p.canonicalize()).map_err(e)?;
        let modelle = exe.ancestors().map(|o| o.join("modelle")).find(|m| m.join("namen.json").is_file()).ok_or("Der Ordner modelle fehlt neben dem Programm")?;
        Ok(Orte { icons: heim.join(".icons"), system: "/usr/share/icons".into(), cache: heim.join(".cache/zeiger"), config: heim.join(".config"), sober: heim.join(".var/app/org.vinegarhq.Sober/data/sober"), modelle })
    }
    fn namen(&self) -> Vec<(String, String)> {
        // Der Reihe nach, so stehen sie auch in der Galerie. serde_json würde sortieren.
        let t = fs::read_to_string(self.modelle.join("namen.json")).unwrap_or_default();
        t.lines().filter_map(|z| { let mut t = z.split('"'); Some((t.nth(1)?.to_string(), t.nth(1)?.to_string())) }).collect()
    }
    fn ist_modell(&self, id: &str) -> bool { self.namen().iter().any(|n| n.0 == id) }
    fn ordner_von(&self, id: &str) -> Option<PathBuf> {
        if id.is_empty() || id.contains('/') || id.starts_with('.') { return None; }
        [&self.icons, &self.system].into_iter().map(|o| o.join(id)).find(|o| o.join("cursors").is_dir())
    }
    /// (id, Anzeigename), neueste zuerst
    pub fn eigene(&self) -> Vec<(String, String)> {
        let mut alle: Vec<_> = fs::read_dir(&self.icons).into_iter().flatten().flatten().filter_map(|d| {
            let m = d.path().join(MARKE);
            let zeit = m.metadata().ok()?;
            Some(((zeit.mtime(), zeit.mtime_nsec()), d.file_name().into_string().ok()?, fs::read_to_string(m).ok()?))
        }).collect();
        alle.sort_by(|a, b| b.cmp(a));
        alle.into_iter().map(|(_, id, name)| (id, name)).collect()
    }
    fn einstellung(&self, schluessel: &str) -> Option<String> {
        ["kcminputrc", "kdedefaults/kcminputrc"].iter().find_map(|d| ini(&self.config.join(d), "Mouse", schluessel))
    }
    pub fn groesse(&self) -> u32 { self.einstellung("cursorSize").and_then(|g| g.parse().ok()).unwrap_or(24) }
    pub fn aktiv(&self) -> String { self.einstellung("cursorTheme").unwrap_or("breeze_cursors".into()) }
    /// (id, Farbe), wenn der Ordner ein umgefärbtes Modell ist
    fn farbig(&self, id: &str) -> Option<(String, Farbe)> {
        let v: Value = serde_json::from_str(&fs::read_to_string(self.icons.join(id).join(FARBE)).ok()?).ok()?;
        Some((v["id"].as_str()?.to_string(), Farbe::lesen(v["farbe"].as_str()?).ok()?))
    }
    pub fn farbe_merken(&self, f: Farbe) -> Erg<()> {
        fs::create_dir_all(&self.cache).map_err(e)?;
        fs::write(self.cache.join(FARBE), f.text()).map_err(e)
    }
    fn design(&self, id: &str, name: &str, eigen: bool, modell: bool, teile: &Value) -> Erg<Design> {
        let ordner = if modell { self.modelle.join("bilder").join(id) } else { self.cache.join(id) };
        if !ordner.join("punkte.json").exists() {
            if modell { return Err("Vorschau fehlt".into()); }
            fs::create_dir_all(&self.cache).map_err(e)?;
            rendern(&self.ordner_von(id).ok_or("Das Design fehlt")?.join("cursors"), &ordner)?;
        }
        let punkte: Value = serde_json::from_str(&fs::read_to_string(ordner.join("punkte.json")).map_err(e)?).map_err(e)?;
        let mut laeufe = HashMap::new();
        for (k, v) in punkte.as_object().ok_or("Die Vorschau ist kaputt")? {
            let Some((form, g)) = k.split_once('-') else { continue };
            let z = |i: usize| v[i].as_i64().unwrap_or(0);
            laeufe.insert((form.to_string(), g.parse().map_err(e)?), Lauf { anzahl: z(0).max(1) as usize, b: z(1) as usize, h: z(2) as usize, x: z(3) as i32, y: z(4) as i32, ms: z(5).max(1) as u32, dauernd: v[6].as_bool().unwrap_or(false) });
        }
        let teile = if modell {
            teile[id].as_object().map(|t| t.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or(name).to_string())).collect()).unwrap_or_default()
        } else if !eigen || self.icons.join(id).join(PACK).exists() { BTreeMap::new() } // fertige Packs bringen nichts Neues
        else { FORMEN.iter().filter(|f| laeufe.contains_key(&(f.to_string(), 24))).map(|f| (f.to_string(), name.to_string())).collect() };
        Ok(Design { id: id.into(), name: name.into(), eigen, modell, laeufe, teile, ordner })
    }
    pub fn zustand(&self) -> Zustand {
        let aktiv = self.aktiv();
        let gefaerbt = self.farbig(&aktiv);
        let teile: Value = fs::read_to_string(self.modelle.join("teile.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let (eigen, namen) = (self.eigene(), self.namen());
        let mut alle: Vec<(String, String, bool, bool)> = eigen.iter().map(|(i, n)| (i.clone(), n.clone(), true, false)).collect();
        alle.extend(namen.iter().map(|(i, n)| (i.clone(), n.clone(), false, true)));
        if gefaerbt.is_none() && !alle.iter().any(|a| a.0 == aktiv) { // was sonst auf dem PC ist, kennt nur die Leiste unten
            if let Some(o) = self.ordner_von(&aktiv) { alle.push((aktiv.clone(), index_name(&o).unwrap_or(aktiv.clone()), false, false)); }
        }
        let designs = alle.iter().filter_map(|(id, name, eigen, modell)| self.design(id, name, *eigen, *modell, &teile).map_err(|f| eprintln!("{id} übersprungen: {f}")).ok()).collect();
        let gemerkt = fs::read_to_string(self.cache.join(FARBE)).ok().and_then(|t| Farbe::lesen(t.trim()).ok());
        let (aktiv, farbe) = match gefaerbt { Some((id, f)) => (id, f), None => (aktiv, gemerkt.unwrap_or(SCHWARZ)) };
        let (regler, auto) = self.regler();
        Zustand { designs, aktiv, groesse: self.groesse(), farbe, regler, auto }
    }
    fn system_dunkel(&self) -> bool {
        ini(&self.config.join("kdeglobals"), "Colors:Window", "BackgroundNormal").is_some_and(|v| { let k: Vec<f32> = v.split(',').filter_map(|k| k.trim().parse().ok()).collect(); k.len() >= 3 && 0.3 * k[0] + 0.6 * k[1] + 0.1 * k[2] < 128. })
    }
    pub fn glas(&self) -> Glas {
        let an = lauf_befehl(Command::new("dbus-send").args(["--session", "--print-reply", "--reply-timeout=2000", "--dest=org.kde.KWin", "/Effects", "org.freedesktop.DBus.Properties.Get", "string:org.kde.kwin.Effects", "string:loadedEffects"]));
        if an.is_ok_and(|a| a.contains("zeigerglas")) { return Glas::Laeuft; }
        let system = fs::read_to_string("/etc/os-release").unwrap_or_default();
        if !system.lines().any(|z| z == "ID=fedora") || Path::new("/run/ostree-booted").exists() { return Glas::GehtNicht; }
        let da = self.config.parent().and_then(|h| fs::read_dir(h.join(".local/lib64/qt6/plugins/kwin/effects/plugins")).ok());
        if da.is_some_and(|o| o.flatten().any(|d| d.file_name().to_string_lossy().starts_with("zeigerglas"))) { Glas::Ruht } else { Glas::Fehlt }
    }
    /// Ob jemand schon gesagt hat, dass es auch ohne Glas geht
    pub fn ohne_glas(&self) -> bool { self.config.join("zeiger-ohne-glas").exists() }
    pub fn ohne_glas_merken(&self) -> Erg<()> { fs::create_dir_all(&self.config).map_err(e)?; fs::write(self.config.join("zeiger-ohne-glas"), "").map_err(e) }
    pub fn einrichter(&self) -> PathBuf { self.modelle.with_file_name("glas").join("einrichten.sh") }
    /// Ob die App dunkel ist: wie am Schalter gewählt, sonst wie der Desktop
    pub fn dunkel(&self) -> bool {
        match fs::read_to_string(self.config.join("zeiger-aussehen")).unwrap_or_default().trim() { "dunkel" => true, "hell" => false, _ => self.system_dunkel() }
    }
    /// Gleicht die Wahl dem Desktop, folgt die App ihm wieder.
    pub fn dunkel_merken(&self, d: bool) -> Erg<()> {
        let p = self.config.join("zeiger-aussehen");
        if d == self.system_dunkel() { return match fs::remove_file(p) { Err(f) if f.kind() != std::io::ErrorKind::NotFound => Err(e(f)), _ => Ok(()) }; }
        fs::create_dir_all(&self.config).map_err(e)?;
        fs::write(p, if d { "dunkel\n" } else { "hell\n" }).map_err(e)
    }
    /// Dazu, ob sich der Cursor von selbst aufhellt und abdunkelt (die neunte Zahl)
    fn regler(&self) -> (Regler, bool) {
        let t = fs::read_to_string(self.config.join("zeiger-glas")).unwrap_or_default();
        let z: Vec<f32> = t.split_whitespace().filter_map(|w| w.parse().ok()).filter(|v| (0. ..=1.).contains(v)).collect();
        if z.len() == 8 || z.len() == 9 { (std::array::from_fn(|i| std::array::from_fn(|j| z[i * 4 + j])), z.get(8).is_some_and(|a| *a > 0.5)) } else { (REGLER, false) }
    }
    /// Der Zusatz in glas/ beobachtet diese Datei und zeichnet sofort neu. Sie wird überschrieben, nicht ausgetauscht, sonst verlöre er sie.
    pub fn regler_merken(&self, r: Regler, auto: bool) -> Erg<()> {
        fs::create_dir_all(&self.config).map_err(e)?;
        fs::write(self.config.join("zeiger-glas"), r.map(|z| z.map(|v| format!("{v:.3}")).join(" ")).join("\n") + if auto { "\n1\n" } else { "\n0\n" }).map_err(e)
    }

    /// Nimmt einen fertigen Design-Ordner in ~/.icons auf und liefert seine id.
    fn einreihen(&self, ordner: &Path, wunsch: &str, titel: &str) -> Erg<String> {
        let mut basis = String::new();
        for c in wunsch.chars() {
            if c.is_alphanumeric() || matches!(c, '_' | '.' | '-') { basis.push(c); } else if !basis.ends_with('-') { basis.push('-'); }
        }
        let basis = match basis.trim_matches(['.', '-']) { "" => "Cursor", b => b }.to_string();
        let frei = |n: &str| !self.icons.join(n).exists() && !self.system.join(n).exists();
        let name = std::iter::once(basis.clone()).chain((2..).map(|i| format!("{basis}-{i}"))).find(|n| frei(n)).unwrap();
        uebergaenge(&ordner.join("cursors"))?;
        fs::create_dir_all(&self.cache).map_err(e)?;
        rendern(&ordner.join("cursors"), &self.cache.join(&name))?; // scheitert, falls die Cursor kaputt sind
        fs::write(ordner.join(MARKE), titel).map_err(e)?;
        fs::rename(ordner, self.icons.join(&name)).map_err(e)?;
        Ok(name)
    }
    /// Nimmt ein Cursor-Paket oder ein Bild an und liefert die neuen Design-ids.
    pub fn hinzufuegen(&self, datei: &Path) -> Erg<Vec<String>> {
        let m = datei.metadata().map_err(|_| "Die Datei ist nicht mehr da")?;
        if m.is_dir() { return Err("Das ist ein Ordner, kein Bild und kein Paket".into()); }
        if m.len() == 0 || m.len() > MAX_DATEI { return Err("Die Datei ist leer oder größer als 200 MB".into()); }
        let name = datei.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let stamm = match name.rsplit_once('.') { Some((s, _)) => s.strip_suffix(".tar").unwrap_or(s), None => &name };
        let stamm = if stamm.is_empty() { "Cursor" } else { stamm }.to_string();
        let daten = fs::read(datei).map_err(e)?;
        fs::create_dir_all(&self.icons).map_err(e)?;
        let tmp = Wegwerf::neu(&self.icons)?;
        let paket = tmp.0.join("paket");
        let bild = bild_laden(&daten);
        match &bild {
            Some(b) => aus_bild(b, &paket.join(&stamm))?,
            None => { fs::create_dir(&paket).map_err(e)?; entpacken(&daten, &paket)?; }
        }
        let (mut gefunden, mut offen) = (vec![], vec![paket.clone()]);
        while let Some(o) = offen.pop() {
            if datei_von(&o.join("cursors"), "pfeil").is_some() { gefunden.push(o.clone()); }
            offen.extend(fs::read_dir(&o).map_err(e)?.flatten().filter(|d| d.file_type().is_ok_and(|t| t.is_dir())).map(|d| d.path()));
        }
        gefunden.sort();
        if gefunden.is_empty() { return Err("In dem Paket sind keine Linux-Cursor".into()); }
        let mut neu = vec![];
        for o in gefunden {
            let eigen = if o == paket { stamm.clone() } else { o.file_name().unwrap().to_string_lossy().into_owned() };
            let titel = index_name(&o).unwrap_or(eigen.clone());
            if !o.join("index.theme").exists() { fs::write(o.join("index.theme"), format!("[Icon Theme]\nName={titel}\nInherits=breeze_cursors\n")).map_err(e)?; }
            neu.push(self.einreihen(&o, &eigen, &titel)?);
        }
        Ok(neu)
    }
    /// Baut aus vier Designs (in der Reihenfolge von FORMEN) ein neues. Alles, was man nicht wählt, kommt vom Pfeil.
    /// Die Farbe gilt für die Teile aus den mitgelieferten Modellen.
    pub fn pack(&self, wahl: &[String; 4], farbe: Farbe) -> Erg<String> {
        let eigen = self.eigene();
        if !wahl.iter().all(|w| self.ist_modell(w) || eigen.iter().any(|d| d.0 == *w)) { return Err("Unbekanntes Design".into()); }
        fs::create_dir_all(&self.icons).map_err(e)?;
        let tmp = Wegwerf::neu(&self.icons)?;
        let noetig: Vec<&String> = wahl.iter().filter(|w| self.ist_modell(w)).collect::<HashSet<_>>().into_iter().collect();
        parallel(&noetig, |w| self.modell_auspacken(w, &tmp.0, farbe))?;
        let ort = |i: usize| if self.ist_modell(&wahl[i]) { &tmp.0 } else { &self.icons }.join(&wahl[i]).join("cursors");
        let daten = (0..4).map(|i| fs::read(datei_von(&ort(i), FORMEN[i]).ok_or("Diesem Design fehlt der gewählte Cursor")?).map_err(e)).collect::<Erg<Vec<_>>>()?;
        let ziel = tmp.0.join("pack");
        kopieren(&ort(0), &ziel.join("cursors"))?;
        let beides = mit_laden(&lesen(&daten[0])?, &lesen(&daten[3])?);
        let mut neu: Vec<(&[&str], &[u8])> = vec![
            (&["pointer", "hand1", "hand2", "pointing_hand"], &daten[1]), (&["text", "xterm", "ibeam"], &daten[2]),
            (&["wait", "watch"], &daten[3]), (MIT_LADEN, &beides)];
        let quer = fs::read(ort(2).join("vertical-text"));
        if let Ok(q) = &quer { neu.push((&["vertical-text"], q)); }
        for (namen, inhalt) in neu { einsetzen(&ziel.join("cursors"), namen, inhalt)?; }
        let nr = 1 + eigen.iter().filter_map(|(_, n)| { let r = n.strip_prefix("Mein Pack")?; if r.is_empty() { Some(1) } else { r.strip_prefix(' ')?.parse::<u32>().ok() } }).max().unwrap_or(0);
        let titel = if nr == 1 { "Mein Pack".into() } else { format!("Mein Pack {nr}") };
        fs::write(ziel.join("index.theme"), format!("[Icon Theme]\nName={titel}\nInherits=breeze_cursors\n")).map_err(e)?;
        fs::write(ziel.join(PACK), "").map_err(e)?;
        self.einreihen(&ziel, &titel, &titel)
    }
    /// Macht aus zwei Designs eins, das dazwischenliegt. anteil: 0 ist ganz a, 1 ganz b. Ladeanimationen kommen vom näheren.
    pub fn mischen(&self, a: &str, b: &str, anteil: f32, farbe: Farbe) -> Erg<String> {
        let alle: Vec<(String, String)> = self.eigene().into_iter().chain(self.namen()).collect();
        let name = |id: &str| alle.iter().find(|d| d.0 == id).map(|d| d.1.clone()).ok_or("Unbekanntes Design");
        let titel = format!("{} × {}", name(a)?, name(b)?);
        fs::create_dir_all(&self.icons).map_err(e)?;
        let tmp = Wegwerf::neu(&self.icons)?;
        for id in [a, b] { if self.ist_modell(id) { self.modell_auspacken(id, &tmp.0, farbe)?; } }
        let ort = |id: &str| if self.ist_modell(id) { &tmp.0 } else { &self.icons }.join(id).join("cursors");
        // Das nähere ist die Grundlage. Was nur eines von beiden hat, bleibt, wie es ist.
        let (nah, fern, anteil) = if anteil < 0.5 { (ort(a), ort(b), anteil) } else { (ort(b), ort(a), 1. - anteil) };
        let ziel = tmp.0.join("mix/cursors");
        kopieren(&nah, &ziel)?;
        let dateien: Vec<PathBuf> = fs::read_dir(&ziel).map_err(e)?.flatten().filter(|d| d.file_type().is_ok_and(|t| t.is_file())).map(|d| d.path()).collect();
        parallel(&dateien, |d| {
            let n = d.file_name().unwrap();
            // Ältere Pakete nennen dieselbe Form anders.
            let form = DATEIEN.iter().find(|f| f.1.iter().any(|m| n == *m)).and_then(|f| datei_von(&fern, f.0));
            let Some(andere) = Some(fern.join(n)).filter(|p| p.exists()).or(form) else { return Ok(()) };
            let (Ok(eins), Ok(zwei)) = (lesen_von(d), lesen_von(&andere)) else { return Ok(()) };
            if eins.values().chain(zwei.values()).any(|b| laeuft(b)) { return Ok(()); }
            fs::write(d, schreiben(mischen(&eins, &zwei, anteil).iter().map(|(g, s)| (*g, s)))).map_err(e)
        })?;
        if let Some(laden) = datei_von(&ziel, "warten") {
            let pfeil = lesen_von(&datei_von(&ziel, "pfeil").ok_or("Der Pfeil fehlt")?)?;
            einsetzen(&ziel, MIT_LADEN, &mit_laden(&pfeil, &lesen_von(&laden)?))?;
        }
        fs::write(tmp.0.join("mix/index.theme"), format!("[Icon Theme]\nName={titel}\nInherits=breeze_cursors\n")).map_err(e)?;
        self.einreihen(&tmp.0.join("mix"), &titel.replace('×', "x"), &titel)
    }
    fn modell_auspacken(&self, id: &str, wohin: &Path, farbe: Farbe) -> Erg<()> {
        entpacken(&fs::read(self.modelle.join(format!("{id}.tar.xz"))).map_err(e)?, wohin)?;
        faerben(&wohin.join(id).join("cursors"), farbe)
    }
    /// Legt ein über Zeiger hinzugefügtes Design in den Papierkorb.
    pub fn entfernen(&self, id: &str) -> Erg<()> {
        if !self.eigene().iter().any(|d| d.0 == id) { return Err("Dieses Design kam nicht über Curz dazu".into()); }
        let aktiv = self.aktiv();
        if id == aktiv || self.farbig(&aktiv).is_some_and(|(i, _)| i == id) {
            // Erst zurück zum letzten Cursor, der nicht aus Zeiger kam, sonst stünde der PC ohne da.
            let vorher = fs::read_to_string(self.cache.join(".vorher")).unwrap_or_default();
            let wahl = [vorher.as_str(), "breeze_cursors"].into_iter().find(|d| *d != id && self.ordner_von(d).is_some()).ok_or("Es gibt keinen anderen Cursor, auf den ich umstellen kann")?;
            self.anwenden(wahl, naechste_groesse(self.groesse()), SCHWARZ)?;
        }
        lauf_befehl(Command::new("gio").arg("trash").arg(self.icons.join(id))).map_err(|_| "Der Papierkorb nimmt ihn nicht an.")?;
        let _ = fs::remove_dir_all(self.cache.join(id));
        Ok(())
    }
    /// Stellt den PC um. farbe gilt nur für die mitgelieferten Modelle.
    pub fn anwenden(&self, id: &str, px: u32, farbe: Farbe) -> Erg<()> {
        let modell = self.ist_modell(id);
        if !GROESSEN.contains(&px) || !(modell || self.ordner_von(id).is_some()) { return Err("Unbekanntes Design oder unbekannte Größe".into()); }
        let aktiv = self.aktiv();
        let mut name = id.to_string();
        if modell {
            // Immer frisch aus dem Paket, damit überarbeitete Modelle ankommen. Die Farbe steht im Namen:
            // KDE lädt einen Cursor nur neu, wenn sich der Name ändert.
            name = format!("{id}-{}", farbe.text());
            fs::create_dir_all(&self.icons).map_err(e)?;
            let tmp = Wegwerf::neu(&self.icons)?;
            self.modell_auspacken(id, &tmp.0, farbe)?;
            fs::write(tmp.0.join(id).join(FARBE), json!({"id": id, "farbe": farbe.text()}).to_string()).map_err(e)?;
            let _ = fs::remove_dir_all(self.icons.join(&name));
            fs::rename(tmp.0.join(id), self.icons.join(&name)).map_err(e)?;
        } else if farbe.stoff != Stoff::Voll {
            // Das Original bleibt, wie es ist. Der PC bekommt eine Kopie.
            name = format!("zeiger-stil-{id}{}", farbe.stoff.endung());
            fs::create_dir_all(&self.icons).map_err(e)?;
            let tmp = Wegwerf::neu(&self.icons)?;
            kopieren(&self.ordner_von(id).ok_or("Das Design fehlt")?.join("cursors"), &tmp.0.join("n/cursors"))?;
            faerben(&tmp.0.join("n/cursors"), Farbe { vorlage: false, ..farbe })?;
            fs::write(tmp.0.join("n/index.theme"), format!("[Icon Theme]\nName={id}\nInherits=breeze_cursors\n")).map_err(e)?;
            fs::write(tmp.0.join("n").join(FARBE), json!({"id": id, "farbe": farbe.text()}).to_string()).map_err(e)?;
            let _ = fs::remove_dir_all(self.icons.join(&name));
            fs::rename(tmp.0.join("n"), self.icons.join(&name)).map_err(e)?;
        }
        if !self.eigene().iter().any(|d| d.0 == aktiv) && self.farbig(&aktiv).is_none() {
            fs::create_dir_all(&self.cache).map_err(e)?;
            fs::write(self.cache.join(".vorher"), &aktiv).map_err(e)?;
        }
        if px != self.groesse() {
            // plasma-apply-cursortheme --size bleibt in Plasma 6 wirkungslos, deshalb direkt in die Einstellung.
            lauf_befehl(Command::new("kwriteconfig6").args(["--notify", "--file", "kcminputrc", "--group", "Mouse", "--key", "cursorSize", &px.to_string()]))?;
        }
        let fehler = if name != aktiv { lauf_befehl(Command::new("plasma-apply-cursortheme").arg(&name)).err() } else { None };
        // 5 = CursorChanged: KWin und laufende Programme laden den Zeiger neu.
        lauf_befehl(Command::new("dbus-send").args(["--type=signal", "/KGlobalSettings", "org.kde.KGlobalSettings.notifyChange", "int32:5", "int32:0"]))?;
        if self.aktiv() != name || self.groesse() != px { return Err(fehler.filter(|f| !f.is_empty()).unwrap_or("KDE hat nicht umgestellt".into())); }
        // Frühere Farben und Modelle aufräumen, sie kommen jederzeit frisch aus dem Paket.
        for d in fs::read_dir(&self.icons).map_err(e)?.flatten() {
            let n = d.file_name().to_string_lossy().into_owned();
            if n != name && n.starts_with("zeiger-") && d.path().join(FARBE).is_file() { let _ = fs::remove_dir_all(d.path()); }
        }
        let _ = self.ueberall(&name, px); // der PC selbst ist schon umgestellt
        Ok(())
    }
    /// Bringt den Cursor auch dorthin, wo KDE nichts zu sagen hat.
    pub fn ueberall(&self, name: &str, px: u32) -> Erg<()> {
        let cursors = self.ordner_von(name).ok_or("Das Design fehlt")?.join("cursors");
        // Programme, die den eingestellten Namen nicht kennen, nehmen „default“.
        let standard = self.icons.join("default");
        if !standard.join("cursors").exists() {
            fs::create_dir_all(&standard).map_err(e)?;
            fs::write(standard.join("index.theme"), format!("[Icon Theme]\nInherits={name}\n")).map_err(e)?;
        }
        // Roblox malt seinen Cursor selbst. Sober nimmt dafür diese Bilder, ab dem nächsten Start.
        if !self.sober.is_dir() { return Ok(()); }
        let bilder = self.sober.join("asset_overlay/content/textures");
        fs::create_dir_all(bilder.join("Cursors/KeyboardMouse")).map_err(e)?;
        for (form, ziele) in [("pfeil", &["ArrowCursor", "Cursors/KeyboardMouse/ArrowFarCursor"][..]), ("hand", &["Cursors/KeyboardMouse/ArrowCursor"]), ("text", &["Cursors/KeyboardMouse/IBeamCursor"])] {
            let satz = lesen_von(&datei_von(&cursors, form).ok_or("Die Form fehlt")?)?;
            let png = fuer_roblox(steht(&satz[&naechste(&satz, px)]));
            for z in ziele { png.save(bilder.join(format!("{z}.png"))).map_err(e)?; }
        }
        Ok(())
    }
    /// Für modelle_bauen.py: gibt rohen Design-Ordnern Übergänge, packt sie nach modelle/ und malt die Vorschau.
    pub fn bauen(&self, roh: &Path) -> Erg<usize> {
        let mut alle: Vec<PathBuf> = fs::read_dir(roh).map_err(e)?.flatten().map(|d| d.path()).filter(|p| p.join("cursors").is_dir()).collect();
        alle.sort();
        for o in &alle { uebergaenge(&o.join("cursors"))?; }
        parallel(&alle, |o| {
            let id = o.file_name().unwrap().to_string_lossy().into_owned();
            let datei = fs::File::create(self.modelle.join(format!("{id}.tar.xz"))).map_err(e)?;
            let mut t = tar::Builder::new(xz2::write::XzEncoder::new(datei, 6));
            t.follow_symlinks(false);
            t.append_dir_all(&id, o).map_err(e)?;
            t.into_inner().map_err(e)?.finish().map_err(e)?;
            rendern(&o.join("cursors"), &self.modelle.join("bilder").join(&id))
        })?;
        Ok(alle.len())
    }
}
pub fn naechste_groesse(g: u32) -> u32 { *GROESSEN.iter().min_by_key(|q| q.abs_diff(g)).unwrap() }
pub fn ini(datei: &Path, gruppe: &str, schluessel: &str) -> Option<String> {
    let t = fs::read_to_string(datei).ok()?;
    let mut drin = false;
    for z in t.lines() {
        if z.starts_with('[') { drin = z.trim() == format!("[{gruppe}]"); }
        else if drin { if let Some((k, v)) = z.split_once('=') { if k.trim() == schluessel { return Some(v.trim().to_string()); } } }
    }
    None
}
/// Gibt freien Speicher ans System zurück. Entpacken und Rechnen brauchen kurz viel davon.
pub fn aufraeumen() { unsafe { libc::malloc_trim(0); } }
