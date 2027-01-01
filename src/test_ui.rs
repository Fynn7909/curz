//! Bedient die Oberfläche ohne Fenster. Mit ZEIGER_BILDER=ordner legt der Test dort Bilder ab.
use crate::arbeit::{Auftrag, Meldung, starten};
use crate::kern::Orte;
use crate::malen::*;
use crate::ui::*;
use crate::xcursor::Bild;
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};

pub struct Probe { pub ui: Ui, pub raus: Receiver<Meldung>, pub nun: f64, alt: Vec<Ding>, px: Vec<u32>, pub gemalt: Vec<f64>, orte: Orte, stand: usize }
impl Probe {
    pub fn neu(name: &str, b: f32, h: f32, dunkel: bool) -> Probe {
        let t = std::env::temp_dir().join(format!("zeiger-ui-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(t.join("icons")).unwrap();
        let orte = Orte { icons: t.join("icons"), system: t.join("system"), cache: t.join("cache"), config: t.join("config"), sober: t.join("sober"), modelle: Path::new(env!("CARGO_MANIFEST_DIR")).join("modelle") };
        let (rein, raus) = channel();
        let (echt, _) = starten(orte.clone(), { let rein = rein.clone(); move |m| { let _ = rein.send(m); } });
        // Umstellen darf der Test nicht wirklich
        let (auf, ab) = channel();
        std::thread::spawn(move || for a in ab { match a { Auftrag::Anwenden(nr, id, px, f, m) => { let _ = rein.send(Meldung::Angewendet(nr, id, px, f, m, Ok(()))); } a => { let _ = echt.send(a); } } });
        let mut ui = Ui::neu(auf, dunkel, false).unwrap();
        (ui.b, ui.h) = (b, h);
        let mut p = Probe { ui, raus, nun: 0., alt: vec![], px: vec![0; (b * h) as usize], gemalt: vec![], orte, stand: 0 };
        p.warte_auf_stand(1);
        p.lauf(1.2);
        p
    }
    /// Wartet, bis die Designs zum n-ten Mal neu gelesen sind
    pub fn warte_auf_stand(&mut self, n: usize) {
        let bis = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while self.stand < n { assert!(std::time::Instant::now() < bis, "keine Antwort"); self.schritt(); }
    }
    /// Rollt so, dass man es sieht
    pub fn zeig(&mut self, z: &Ziel) { let y = self.ui.ort(z).unwrap().mitte().1; self.ui.rad(y - self.ui.h / 2., false); self.lauf(0.8); }
    fn schritt(&mut self) {
        while let Ok(m) = self.raus.try_recv() { self.stand += matches!(m, Meldung::Zustand(..)) as usize; self.ui.meldung(m); }
        self.nun += 1. / 165.;
        let t = std::time::Instant::now();
        let neu = self.ui.bild(self.nun);
        let (b, h) = (self.ui.b as i32, self.ui.h as i32);
        malen(&mut self.px, b, &aenderungen(&self.alt, &neu, K { x0: 0, y0: 0, x1: b, y1: h }), &neu);
        self.alt = neu;
        self.ui.zeiger();
        self.gemalt.push(t.elapsed().as_secs_f64() * 1000.);
    }
    pub fn lauf(&mut self, s: f64) { for _ in 0..(s * 165.) as usize { self.schritt(); } }
    pub fn foto(&self, name: &str) {
        // Stückweise gemalt muss dasselbe ergeben wie auf einmal.
        let (b, h) = (self.ui.b as i32, self.ui.h as i32);
        let mut frisch = vec![0; self.px.len()];
        malen(&mut frisch, b, &[K { x0: 0, y0: 0, x1: b, y1: h }], &self.alt);
        let anders = frisch.iter().zip(&self.px).filter(|(a, b)| (0..4).any(|i| ((**a >> (8 * i) & 255) as i32 - (**b >> (8 * i) & 255) as i32).abs() > 6)).count();
        if let Ok(o) = std::env::var("ZEIGER_BILDER") { Bild { b: b as usize, h: h as usize, px: self.px.clone() }.als_rgba().save(Path::new(&o).join(format!("{name}.png"))).unwrap(); }
        assert!(anders < 60, "{name}: {anders} Pixel wurden nicht neu gemalt");
    }
    pub fn hin(&mut self, z: &Ziel) -> (f32, f32) {
        let q = self.ui.ort(z).unwrap_or_else(|| panic!("{z:?} ist nicht da"));
        let (x, y) = q.mitte();
        self.ui.maus_bewegt(x, y);
        self.lauf(0.05);
        (x, y)
    }
    pub fn klick(&mut self, z: &Ziel) { self.hin(z); self.ui.maus_taste(true, true, false); self.lauf(0.05); self.ui.maus_taste(true, false, false); self.lauf(0.05); }
}
impl Probe {
    /// Was der Mauszeiger gerade zeigt, samt Klickpunkt
    fn zeiger_bild(&mut self) -> (Bild, i32, i32) { match self.ui.zeiger() { Zeiger::Eigen { b, hx, hy, .. } => (b.stufen[0].clone(), hx, hy), _ => panic!("Die Testfläche zeigt ihren Cursor nicht") } }
    /// Fährt hin und liefert, wie viel sich von Bild zu Bild höchstens änderte und wie viel insgesamt, als Anteil der Deckung
    fn sprung(&mut self, x: f32, y: f32) -> (f32, f32) {
        let anders = |a: &(Bild, i32, i32), b: &(Bild, i32, i32)| {
            let (mut weg, mut alle) = (0, 0);
            for y in -70..70 { for x in -70..70 { let d = |s: &(Bild, i32, i32)| (s.0.lies(x + s.1, y + s.2) >> 24) as i32; weg += (d(a) - d(b)).abs(); alle += d(a).max(d(b)); } }
            weg as f32 / alle.max(1) as f32
        };
        let erst = self.zeiger_bild();
        let (mut alt, mut groesster) = (erst.clone(), 0f32);
        self.ui.maus_bewegt(x, y);
        for _ in 0..50 { self.schritt(); let n = self.zeiger_bild(); groesster = groesster.max(anders(&alt, &n)); alt = n; }
        (groesster, anders(&erst, &alt))
    }
}
/// Im Test fließt jede Form in jede, auch mitten im Fließen. Der Mix kommt bis auf den PC.
#[test]
fn testen_und_mischen() {
    for (name, b, h) in [("mix", 1280., 900.), ("mixschmal", 430., 800.)] {
        let mut p = Probe::neu(name, b, h, name == "mix");
        let f = |s: &str| format!("{name}-{s}");
        let k = p.ui.schluessel(6);
        p.zeig(&Ziel::Karte(k.clone())); p.hin(&Ziel::Karte(k.clone())); p.lauf(0.3);
        p.klick(&Ziel::Testen(k)); p.lauf(0.6);
        let mitte = |p: &Probe, i: usize| p.ui.ort(&Ziel::TestFeld(i)).unwrap().mitte();
        let (link, text, laden) = (mitte(&p, 0), mitte(&p, 1), mitte(&p, 2));
        let g = p.ui.ort(&Ziel::TestGrund).unwrap();
        let frei = (g.x + 12., g.y + 90.);
        p.sprung(frei.0, frei.1);
        for (was, z) in [("Pfeil zu Hand", link), ("Hand zu Text", text), ("Text zu Hand", link), ("Hand zu Pfeil", frei), ("Pfeil zu Text", text), ("Text zu Pfeil", frei), ("Pfeil zu Laden", laden), ("Laden zu Hand", link)] {
            let (schritt, ganz) = p.sprung(z.0, z.1);
            println!("{name} {was}: höchstens {schritt:.2} je Bild, insgesamt {ganz:.2}");
            assert!(ganz > 0.3 && schritt < 0.3, "{was} springt: {schritt} von {ganz}");
        }
        // Umkehren, bevor es angekommen ist
        p.ui.maus_bewegt(text.0, text.1); p.lauf(0.08);
        let (schritt, _) = p.sprung(link.0, link.1);
        assert!(schritt < 0.3, "Umkehren springt: {schritt}");
        // Mischen: auf, Partner wählen, Regler ziehen
        p.klick(&Ziel::TestMischen); p.lauf(0.1); p.foto(&f("1-halb")); p.lauf(0.5); p.foto(&f("2-leer"));
        let mit = "zeiger-tropfen".to_string();
        p.klick(&Ziel::TestMit(mit.clone())); p.lauf(0.4); p.foto(&f("3-mitte"));
        let q = p.ui.ort(&Ziel::TestMix).unwrap();
        p.ui.maus_bewegt(q.x + q.b / 2., q.y + 20.); p.lauf(0.02); p.ui.maus_taste(true, true, false); p.ui.maus_bewegt(q.x + q.b * 0.3, q.y + 20.); p.lauf(0.2); p.foto(&f("4-regler")); p.ui.maus_taste(true, false, false);
        assert!(p.ui.anteil() > 0.2 && p.ui.anteil() < 0.35, "{}", p.ui.anteil());
        // Der Mauszeiger ist jetzt der Mix
        p.sprung(frei.0.min(q.x - 20.), frei.1); let mix = p.zeiger_bild().0;
        p.klick(&Ziel::TestMit(mit.clone())); p.sprung(frei.0, frei.1); assert!(p.zeiger_bild().0 != mix);
        p.klick(&Ziel::TestMit(mit)); p.lauf(0.3);
        p.klick(&Ziel::TestMischen); p.lauf(0.6); p.foto(&f("5-wieder-zu"));
        p.klick(&Ziel::TestNehmen);
        p.warte_auf_stand(2); p.lauf(1.5);
        assert!(p.ui.test_stand().is_none() && p.ui.status().starts_with("Aktiv") && p.ui.aktiv() == "Kite-x-Tropfen", "{} {}", p.ui.status(), p.ui.aktiv());
        p.ui.maus_weg(); p.lauf(1.);
        p.foto(&f("6-fertig"));
        assert!(!p.ui.wach(), "kommt nie zur Ruhe");
    }
}
impl Drop for Probe { fn drop(&mut self) { let _ = std::fs::remove_dir_all(self.orte.icons.parent().unwrap()); } }

fn rundgang(name: &str, b: f32, h: f32, dunkel: bool) {
    let mut p = Probe::neu(name, b, h, dunkel);
    let f = |s: &str| format!("{name}-{s}");
    p.foto(&f("1-start"));
    // Das Feld folgt der Maus
    p.ui.maus_bewegt(b * 0.16, 250.); p.lauf(0.5); p.foto(&f("1a-feld"));
    // Die Überschrift weicht aus und kommt zurück
    p.ui.maus_bewegt(b * 0.5, p.ui.kopf_mitte()); p.lauf(0.5); p.foto(&f("1d-magnet"));
    let weit = p.ui.kopf_weg();
    assert!(weit > 8. && weit < 15., "Buchstaben weichen {weit} Pixel aus");
    p.ui.maus_weg(); p.lauf(1.);
    assert!(p.ui.kopf_weg() == 0.);
    // Hell und dunkel: hin und zurück
    p.klick(&Ziel::Licht); p.lauf(0.08); p.foto(&f("1b-licht-halb")); p.lauf(0.5); p.foto(&f("1c-licht"));
    assert!(p.ui.befehle == [Befehl::Aussehen(!dunkel)]);
    p.klick(&Ziel::Licht); p.lauf(0.5);
    assert!(p.ui.befehle.pop() == Some(Befehl::Aussehen(dunkel)));
    p.ui.befehle.clear();
    // Farbe: aufklappen, wählen, umkehren
    p.klick(&Ziel::Farbknopf);
    p.foto(&f("2-klappe-halb"));
    p.lauf(0.6);
    p.klick(&Ziel::Tupfer(false, 6));
    p.lauf(0.5);
    p.foto(&f("3-klappe"));
    let q = p.ui.ort(&Ziel::Regler(false, 0)).unwrap();
    p.ui.maus_bewegt(q.x + q.b * 0.3, q.y + 12.); p.lauf(0.02); p.ui.maus_taste(true, true, false); p.ui.maus_bewegt(q.x + q.b * 0.6, q.y + 12.); p.lauf(0.1); p.ui.maus_taste(true, false, false);
    p.lauf(0.1);
    p.klick(&Ziel::Tupfer(false, 0));
    // Aus Glas, Einstellungen auf, Regler ziehen, zum Blur wechseln, wieder aus
    p.klick(&Ziel::Auto);
    p.klick(&Ziel::Stoff(0));
    p.lauf(0.5);
    p.foto(&f("3a-glas"));
    p.klick(&Ziel::StoffKnopf(0));
    p.lauf(0.08);
    p.foto(&f("3b-regler-halb"));
    p.lauf(0.5);
    p.foto(&f("3c-regler"));
    let q = p.ui.ort(&Ziel::StoffRegler(0, 1)).unwrap();
    p.ui.maus_bewegt(q.x + q.b * 0.5, q.y + 14.); p.lauf(0.02); p.ui.maus_taste(true, true, false); p.ui.maus_bewegt(q.x + q.b + 90., q.y); p.lauf(0.1); p.ui.maus_taste(true, false, false);
    assert!(p.ui.regler()[0][1] == 1., "Regler folgt der Maus nicht");
    p.lauf(0.1);
    assert!(p.ui.auto() && std::fs::read_to_string(p.ui_ordner().join("config/zeiger-glas")).unwrap().ends_with("\n1\n"), "Der Schalter kommt nicht an");
    p.klick(&Ziel::StoffZu);
    p.lauf(0.5);
    p.klick(&Ziel::StoffKnopf(1));
    p.lauf(0.6);
    p.foto(&f("3d-blur"));
    assert!(p.ui.stoff() == crate::xcursor::Stoff::Blur && std::fs::read_to_string(p.ui_ordner().join("config/zeiger-glas")).unwrap().starts_with(&format!("{:.3} 1.000 ", crate::kern::REGLER[0][0])));
    p.ui.taste(Taste::Weg); p.lauf(0.5);
    p.klick(&Ziel::Stoff(1));
    assert!(p.ui.stoff() == crate::xcursor::Stoff::Voll);
    p.klick(&Ziel::Stoff(0));
    p.lauf(0.3);
    p.ui.taste(Taste::Weg);
    p.lauf(0.06);
    p.foto(&f("4-klappe-zu"));
    p.lauf(0.6);
    // Testfläche: Link, Text markieren, Laden. Der Desktop behält dabei seinen Cursor.
    let k = p.ui.schluessel(6);
    p.zeig(&Ziel::Karte(k.clone()));
    p.hin(&Ziel::Karte(k.clone()));
    p.lauf(0.3);
    p.foto(&f("4a-testen-knopf"));
    let vorher = p.ui.status().to_string();
    p.klick(&Ziel::Testen(k.clone()));
    p.foto(&f("4b-test-halb"));
    p.lauf(0.5);
    let teil = |p: &mut Probe| p.zeiger_bild().0.px;
    let mut formen = vec![];
    p.hin(&Ziel::TestGrund); formen.push({ let q = p.ui.ort(&Ziel::TestGrund).unwrap(); p.ui.maus_bewegt(q.x + 12., q.y + 90.); p.lauf(0.3); teil(&mut p) });
    for _ in 0..2 { p.klick(&Ziel::TestFeld(0)); }
    p.lauf(0.3); formen.push(teil(&mut p));
    let q = p.ui.ort(&Ziel::TestFeld(1)).unwrap();
    p.ui.maus_bewegt(q.x + 12., q.y + 20.); p.lauf(0.3); formen.push(teil(&mut p));
    p.ui.maus_taste(true, true, false); p.ui.maus_bewegt(q.x + 75., q.y + 200.); p.lauf(0.1); p.ui.maus_taste(true, false, false);
    p.hin(&Ziel::TestFeld(2)); p.lauf(1.2); formen.push(teil(&mut p));
    p.foto(&f("4c-test"));
    formen.sort(); formen.dedup();
    assert!(formen.len() == 4, "Pfeil, Hand, Text und Laden müssen sich unterscheiden");
    let (_, klicks, text, balken) = p.ui.test_stand().unwrap();
    assert!(klicks == 2 && matches!(text, Some((0, 4..=12))) && balken > 0.3, "{klicks} {text:?} {balken}");
    assert!(p.ui.status() == vorher);
    p.ui.taste(Taste::Weg); p.lauf(0.4);
    assert!(p.ui.test_stand().is_none());
    // Karte: drüberfahren, anklicken
    p.hin(&Ziel::Karte(k.clone()));
    p.lauf(0.3);
    assert!(matches!(p.ui.zeiger(), Zeiger::Eigen { .. }), "Karte zeigt ihren Cursor nicht");
    p.ui.maus_taste(true, true, false); p.lauf(0.05); p.ui.maus_taste(true, false, false);
    p.lauf(0.15);
    p.foto(&f("5-karte-halb"));
    p.lauf(0.8);
    p.foto(&f("6-karte"));
    assert!(p.ui.status().starts_with("Aktiv"));
    p.klick(&Ziel::Groesse(2));
    p.lauf(0.6);
    p.hin(&Ziel::Zurueck);
    p.lauf(0.3);
    p.foto(&f("7-leiste"));
    p.klick(&Ziel::Zurueck);
    p.lauf(0.5);
    p.zeig(&Ziel::Karte(p.ui.schluessel(0)));
    p.foto(&f("7a-galerie-glas"));
    // Rechte Maustaste
    p.hin(&Ziel::Karte(k));
    p.ui.maus_taste(false, true, false); p.ui.maus_taste(false, false, false);
    p.lauf(0.4);
    p.foto(&f("8-menue"));
    p.ui.taste(Taste::Weg);
    p.lauf(0.3);
    // Pack
    p.zeig(&Ziel::PackStart);
    p.klick(&Ziel::PackStart);
    p.lauf(0.6);
    for (i, t) in [("zeiger-flow"), ("zeiger-slim"), ("zeiger-breit"), ("zeiger-slim")].iter().enumerate() {
        p.zeig(&Ziel::Teil(t.to_string()));
        p.klick(&Ziel::Teil(t.to_string()));
        p.lauf(0.45);
        if i == 0 { p.foto(&f("9-schritt-halb")); }
        p.lauf(0.8);
        if i == 2 { p.foto(&f("10-laden")); }
    }
    p.foto(&f("11-finale"));
    if b > 960. { p.klick(&Ziel::Tupfer(true, 8)); p.lauf(0.5); p.foto(&f("12-finale-farbe")); }
    p.klick(&Ziel::Benutzen);
    p.warte_auf_stand(2);
    p.lauf(1.);
    p.foto(&f("13-fertig"));
    assert!(p.ui.status().starts_with("Aktiv"), "{}", p.ui.status());
    // Löschen geht nur bei eigenen. In den Papierkorb darf der Test nichts legen.
    // Datei fallen lassen
    let datei = p.ui_ordner().join("bunt.png");
    image::RgbaImage::from_fn(64, 64, |x, y| image::Rgba([x as u8 * 4, 120, y as u8 * 4, if x + y < 64 { 255 } else { 0 }])).save(&datei).unwrap();
    p.ui.rad(-9999., false); p.lauf(0.8);
    for i in 0..30 { p.ui.ziehen(200. + i as f32 * (b - 240.) / 60., h * 0.3 + i as f32 * 4.); p.lauf(0.012); }
    p.foto(&f("14-ziehen"));
    p.ui.fallen(vec![datei, p.ui_ordner().join("gibts-nicht.zip")]);
    p.lauf(0.12);
    p.foto(&f("15-flug"));
    p.lauf(0.5);
    p.foto(&f("16-platzhalter"));
    p.warte_auf_stand(3);
    p.lauf(1.5);
    p.foto(&f("17-dazu"));
    assert!(p.ui.neu_status().contains("gibts-nicht"));
    // Mit der Tastatur
    p.ui.maus_weg();
    for _ in 0..6 { p.ui.taste(Taste::Tab); p.lauf(0.1); }
    p.foto(&f("18-tastatur"));
    p.ui.taste(Taste::Los);
    p.lauf(4.);
    assert!(!p.ui.wach(), "kommt nie zur Ruhe");
    let mut z = p.gemalt.clone();
    z.sort_by(f64::total_cmp);
    println!("{name}: {} Bilder, Mitte {:.2} ms, 95 % unter {:.2} ms, höchstens {:.1} ms", z.len(), z[z.len() / 2], z[z.len() * 95 / 100], z[z.len() - 1]);
}
#[test]
fn rundgang_dunkel() { rundgang("dunkel", 1280., 900., true); }
#[test]
fn rundgang_hell() { rundgang("hell", 1280., 900., false); }
#[test]
fn rundgang_schmal() { rundgang("schmal", 430., 800., true); }
impl Probe { fn ui_ordner(&self) -> std::path::PathBuf { self.orte.icons.parent().unwrap().to_path_buf() } }

/// Wie lange ein Bild dauert, in den Situationen, in denen es flüssig sein muss. Einzeln laufen lassen: cargo test --release tempo -- --ignored --nocapture
#[test]
#[ignore]
fn tempo() {
    for (b, h) in [(1280., 900.), (1920., 1080.)] {
        let mut p = Probe::neu("tempo", b, h, true);
        let miss = |name: &str, p: &mut Probe, tun: &mut dyn FnMut(&mut Probe)| {
            p.gemalt.clear();
            tun(p);
            let mut z = p.gemalt.clone();
            let erst = z[0];
            z.sort_by(f64::total_cmp);
            println!("{b}x{h} {name:<14} Mitte {:5.2}  95 % {:5.2}  höchstens {:5.2}  erstes {erst:5.2} ms", z[z.len() / 2], z[z.len() * 95 / 100], z[z.len() - 1]);
        };
        miss("Pfeile drehen", &mut p, &mut |p| for i in 0..60 { p.ui.maus_bewegt(200. + 10. * i as f32, 300.); p.lauf(0.0061); });
        miss("Magnetschrift", &mut p, &mut |p| for i in 0..100 { p.ui.maus_bewegt(b / 2. - 300. + 6. * i as f32, p.ui.kopf_mitte()); p.lauf(0.0061); });
        miss("Hell/dunkel", &mut p, &mut |p| { p.klick(&Ziel::Licht); p.lauf(0.5); });
        for n in ["Farbe auf 1", "Farbe auf 2"] {
            miss(n, &mut p, &mut |p| { p.klick(&Ziel::Farbknopf); p.lauf(0.5); });
            miss("Farbe ziehen", &mut p, &mut |p| { let q = p.ui.ort(&Ziel::Regler(false, 0)).unwrap(); p.ui.maus_bewegt(q.x + 20., q.y + 9.); p.lauf(0.007); p.ui.maus_taste(true, true, false); for i in 0..60 { p.ui.maus_bewegt(q.x + 20. + 4. * i as f32, q.y + 9.); p.lauf(0.0061); } p.ui.maus_taste(true, false, false); });
            miss("Glas an", &mut p, &mut |p| { p.klick(&Ziel::Stoff(0)); p.lauf(0.4); });
            miss("Regler auf", &mut p, &mut |p| { p.klick(&Ziel::StoffKnopf(0)); p.lauf(0.5); });
            miss("Regler zu", &mut p, &mut |p| { p.klick(&Ziel::StoffZu); p.lauf(0.4); });
            miss("Farbe zu", &mut p, &mut |p| { p.ui.taste(Taste::Weg); p.lauf(0.5); });
        }
        miss("Rollen", &mut p, &mut |p| for _ in 0..12 { p.ui.rad(100., false); p.lauf(0.06); });
        miss("Karten", &mut p, &mut |p| for i in 0..120 { p.ui.maus_bewegt(200. + 6. * i as f32, h / 2.); p.lauf(0.0061); });
        let k = p.ui.schluessel(2); p.zeig(&Ziel::Karte(k.clone())); p.hin(&Ziel::Karte(k.clone()));
        miss("Test auf", &mut p, &mut |p| { p.klick(&Ziel::Testen(k.clone())); p.lauf(0.4); });
        miss("Test laden", &mut p, &mut |p| { p.hin(&Ziel::TestFeld(2)); p.lauf(0.5); });
        miss("Link zu Text", &mut p, &mut |p| for i in 0..4 { p.hin(&Ziel::TestFeld(i % 2)); p.lauf(0.25); });
        miss("Mischen auf", &mut p, &mut |p| { p.klick(&Ziel::TestMischen); p.lauf(0.4); });
        miss("Partner", &mut p, &mut |p| { p.klick(&Ziel::TestMit("zeiger-tropfen".into())); p.lauf(0.3); });
        miss("Mix ziehen", &mut p, &mut |p| { let q = p.ui.ort(&Ziel::TestMix).unwrap(); p.ui.maus_bewegt(q.x + 40., q.y + 20.); p.lauf(0.007); p.ui.maus_taste(true, true, false); for i in 0..90 { p.ui.maus_bewegt(q.x + 40. + 3. * i as f32, q.y + 20.); p.lauf(0.0061); } p.ui.maus_taste(true, false, false); });
        miss("Test zu", &mut p, &mut |p| { p.ui.taste(Taste::Weg); p.lauf(0.3); });
        miss("Leiste", &mut p, &mut |p| for i in 0..60 { p.ui.maus_bewegt(b / 2. - 200. + 6. * i as f32, h - 55.); p.lauf(0.0061); });
        p.ui.rad(-9999., false); p.lauf(1.); p.zeig(&Ziel::PackStart); p.klick(&Ziel::PackStart); p.lauf(0.8);
        for t in ["zeiger-flow", "zeiger-slim", "zeiger-breit"] { p.zeig(&Ziel::Teil(t.into())); miss("Schritt", &mut p, &mut |p| { p.klick(&Ziel::Teil(t.into())); p.lauf(1.2); }); }
        miss("Laden zeigen", &mut p, &mut |p| p.lauf(0.5));
    }
}

#[test]
fn glas_hinweis() {
    use crate::kern::Glas;
    for (name, b, h) in [("glas", 1280., 900.), ("glasschmal", 420., 480.)] {
        let mut p = Probe::neu(name, b, h, name == "glas");
        let f = |s: &str| format!("{name}-{s}");
        for (art, los) in [(Glas::Fehlt, true), (Glas::Ruht, true), (Glas::GehtNicht, false)] {
            p.ui.glas = art;
            p.ui.hinweis_auf(); p.lauf(0.6); p.foto(&f(&format!("{art:?}")));
            assert_eq!(p.ui.ort(&Ziel::HinweisLos).is_some(), los);
            // Nichts dahinter ist erreichbar, auch nicht mit Tasten
            p.ui.taste(Taste::Weg); p.ui.rad(300., false); p.lauf(0.4);
            let q = p.ui.ort(&Ziel::HinweisOhne).unwrap();
            assert!(q.x >= 0. && q.y >= 0. && q.x + q.b <= b && q.y + q.h <= h, "{name}: Knopf ragt heraus");
            p.ui.befehle.clear();
            p.klick(&Ziel::HinweisOhne); p.lauf(0.4);
            assert_eq!(p.ui.befehle, [Befehl::OhneGlas]);
            assert!(p.ui.ort(&Ziel::HinweisOhne).is_none());
        }
        p.ui.glas = Glas::Fehlt;
        p.ui.hinweis_auf(); p.lauf(0.6); p.ui.befehle.clear();
        p.klick(&Ziel::HinweisLos); p.lauf(0.3); p.foto(&f("laeuft"));
        assert_eq!(p.ui.befehle, [Befehl::Einrichten]);
        // Wer einrichtet, hat nicht verzichtet
        p.klick(&Ziel::HinweisOhne); p.lauf(0.4);
        assert_eq!(p.ui.befehle, [Befehl::Einrichten]);
    }
}
