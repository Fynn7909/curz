//! Alles, was dauert, läuft hier auf einem eigenen Faden, eins nach dem anderen. So ruckelt die Oberfläche nie.
use crate::kern::{FORMEN, Orte, Regler, Zustand, aufraeumen, png};
use crate::xcursor::{Bild, Erg, Farbe};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

/// Design, Form, Größe
pub type Streifen = (String, String, u32);
pub enum Auftrag {
    Anwenden(u32, String, u32, Farbe, bool),
    Farbe(Farbe),
    Regler(Regler, bool),
    Hinzu(Vec<PathBuf>),
    Entfernen(String),
    Pack([String; 4], Farbe),
    /// Zwei Designs, wie weit es vom ersten zum zweiten geht, Farbe
    Mischen(String, String, f32, Farbe),
    Streifen(Streifen, PathBuf),
}
/// Warum sich die Designs geändert haben
pub enum Anlass {
    Start,
    /// Dateiname und was daraus wurde
    Dazu(Vec<(String, Erg<Vec<String>>)>),
    Weg(String, Erg<()>),
    Pack(Erg<String>),
    Mix(Erg<String>),
}
pub enum Meldung {
    Zustand(Zustand, Vec<((String, String), Bild)>, Anlass),
    Angewendet(u32, String, u32, Farbe, bool, Erg<()>),
    /// So viele halbe Dateien sind geschafft
    Fortschritt(usize),
    Streifen(Streifen, Option<Bild>),
}

/// Kleines Bild einer Datei für den Flug in den Knopf. Nur was klein ist, sonst stockt das Loslassen.
pub fn klein(p: &Path) -> Option<Bild> {
    if p.metadata().ok()?.len() > 4 << 20 { return None; }
    let b = image::ImageReader::open(p).ok()?.with_guessed_format().ok()?;
    if b.into_dimensions().ok().is_none_or(|(b, h)| b.max(h) > 2048) { return None; }
    Some(Bild::aus_rgba(&image::ImageReader::open(p).ok()?.with_guessed_format().ok()?.decode().ok()?.thumbnail(168, 168).to_rgba8()))
}

pub fn starten(orte: Orte, sagen: impl Fn(Meldung) + Send + Sync + 'static) -> (Sender<Auftrag>, JoinHandle<()>) {
    let (rein, raus) = channel();
    let (bild_rein, bild_raus) = channel::<(Streifen, PathBuf)>();
    let sagen = Arc::new(sagen);
    let s = sagen.clone();
    // Bilder für den Mauszeiger dürfen nicht hinter einem langen Auftrag warten.
    std::thread::spawn(move || for (k, p) in bild_raus { s(Meldung::Streifen(k, png(&p))); });
    let faden = std::thread::spawn(move || {
        let mut bekannt: HashSet<(String, String)> = HashSet::new();
        let mut zustand = |anlass: Anlass| {
            let z = orte.zustand();
            bekannt.retain(|b| z.designs.iter().any(|d| d.id == b.0));
            let mut bilder = vec![];
            for d in &z.designs {
                // Was man nicht einzeln wählt, braucht nur die Übersicht am Ende des Pack-Bauens.
                for f in FORMEN.iter().chain(&["greifen", "halten", "schieben", "breite", "ecke", "verboten"]) {
                    let k = (d.id.clone(), f.to_string());
                    if bekannt.contains(&k) { continue; }
                    if let Some(b) = png(&d.ordner.join(format!("{f}.png"))) { bekannt.insert(k.clone()); bilder.push((k, b)); }
                }
            }
            sagen(Meldung::Zustand(z, bilder, anlass));
            aufraeumen();
        };
        zustand(Anlass::Start);
        let _ = orte.ueberall(&orte.aktiv(), orte.groesse());
        for a in raus {
            match a {
                Auftrag::Anwenden(nr, id, px, farbe, merken) => {
                    let _ = orte.farbe_merken(farbe);
                    let erg = orte.anwenden(&id, px, farbe);
                    sagen(Meldung::Angewendet(nr, id, px, farbe, merken, erg));
                    aufraeumen();
                }
                Auftrag::Farbe(f) => { let _ = orte.farbe_merken(f); } // gilt sonst eben nur bis zum Schließen
                Auftrag::Regler(r, auto) => { let _ = orte.regler_merken(r, auto); }
                Auftrag::Hinzu(dateien) => {
                    let mut alle = vec![];
                    for (i, d) in dateien.iter().enumerate() {
                        sagen(Meldung::Fortschritt(2 * i + 1));
                        alle.push((d.file_name().unwrap_or_default().to_string_lossy().into_owned(), orte.hinzufuegen(d)));
                        sagen(Meldung::Fortschritt(2 * i + 2));
                    }
                    zustand(Anlass::Dazu(alle));
                }
                Auftrag::Entfernen(id) => { let e = orte.entfernen(&id); zustand(Anlass::Weg(id, e)); }
                Auftrag::Pack(wahl, farbe) => { let e = orte.pack(&wahl, farbe); zustand(Anlass::Pack(e)); }
                Auftrag::Mischen(a, b, anteil, farbe) => { let e = orte.mischen(&a, &b, anteil, farbe); zustand(Anlass::Mix(e)); }
                Auftrag::Streifen(k, p) => { let _ = bild_rein.send((k, p)); }
            }
        }
    });
    (rein, faden)
}
