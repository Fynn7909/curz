use crate::kern::*;
use crate::xcursor::*;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

fn orte(name: &str) -> Orte {
    let t = std::env::temp_dir().join(format!("zeiger-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&t);
    fs::create_dir_all(t.join("icons")).unwrap();
    Orte { icons: t.join("icons"), system: t.join("system"), cache: t.join("cache"), config: t.join("config"), sober: t.join("sober"), modelle: Path::new(env!("CARGO_MANIFEST_DIR")).join("modelle") }
}
fn weg(o: &Orte) { let _ = fs::remove_dir_all(o.icons.parent().unwrap()); }
fn aus_modell(o: &Orte, id: &str, datei: &str) -> Vec<u8> {
    let mut t = tar::Archive::new(xz2::read::XzDecoder::new(fs::File::open(o.modelle.join(format!("{id}.tar.xz"))).unwrap()));
    for d in t.entries().unwrap() {
        let mut d = d.unwrap();
        if d.path().unwrap() == PathBuf::from(format!("{id}/cursors/{datei}")) { let mut v = vec![]; std::io::Read::read_to_end(&mut d, &mut v).unwrap(); return v; }
    }
    panic!("{datei} fehlt in {id}")
}
/// Anteil gemeinsamer Fläche, am Klickpunkt übereinandergelegt
fn deckung(a: &Stufe, b: &Stufe) -> f32 {
    let (mut beide, mut eins) = (0, 0);
    for y in -80..80 { for x in -80..80 {
        let d = |s: &Stufe| s.bild.lies(x + s.hx, y + s.hy) >> 24 > 60;
        beide += (d(a) && d(b)) as i32; eins += (d(a) || d(b)) as i32;
    } }
    beide as f32 / eins as f32
}
#[test]
fn farbe() {
    for schlecht in ["rot", "000000", "000000-ffffff/..", "00000ä-fffff"] { assert!(Farbe::lesen(schlecht).is_err(), "{schlecht}"); }
    let f = Farbe::lesen("0a7aff-ffffff").unwrap();
    assert_eq!(f.text(), "0a7aff-ffffff");
    for t in ["0a7aff-ffffff-glas", "0a7aff-ffffff-blur"] { assert_eq!(Farbe::lesen(t).unwrap().text(), t); }
    assert!(Farbe::lesen("0a7aff-ffffff-holz").is_err());
    let g = f.aus(Stoff::Glas);
    assert_eq!((g.auf(0xffff0000) >> 24, g.auf(0xff00ff00), Farbe { vorlage: false, ..g }.auf(0xff808080) >> 24), (102, 0xd9d9d9d9, 102));
    assert_eq!((f.auf(0xffff0000), f.auf(0xff00ff00), f.auf(0x5a2d2d00) >> 24), (0xff0a7aff, 0xffffffff, 0x5a));
}
#[test]
fn kaputte_dateien() {
    assert!(lesen(b"left_ptr").is_err());
    let mut d = schreiben([(24, &Stufe { bild: Bild::neu(4, 4), hx: 0, hy: 0, ms: 0 })]);
    assert!(lesen(&d).is_ok());
    for n in 0..d.len() { assert!(lesen(&d[..n]).is_err(), "{n} Bytes"); }
    d[16 + 12 + 16..][..4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(lesen(&d).is_err() && datei_faerben(&mut d, SCHWARZ).is_err());
}
/// Modelle: vollständig, Klickpunkt auf der Form, Übergang beginnt als Pfeil, springt nicht und bleibt am Ende stehen
#[test]
fn modelle() {
    let o = orte("modelle");
    let z = o.zustand();
    assert_eq!(z.designs.len(), 20);
    assert_eq!(z.designs[0].name, "Classic");
    std::thread::scope(|s| for d in &z.designs { let o = &o; s.spawn(move || {
        for f in FORMEN { for g in GROESSEN { assert!(d.laeufe.contains_key(&(f.into(), g)), "{} {f} {g}", d.id); } }
        let (pfeil, hand, warten) = (lesen(&aus_modell(o, &d.id, "default")).unwrap(), lesen(&aus_modell(o, &d.id, "pointer")).unwrap(), lesen(&aus_modell(o, &d.id, "wait")).unwrap());
        assert_eq!(warten[&24].len(), 30);
        let h = &hand[&48];
        assert!(h.len() == 16 && h[15].ms == STEHT && h[..15].iter().all(|b| b.ms > 0 && b.ms < 20));
        assert!(deckung(&h[0], steht(&pfeil[&48])) > 0.85 && deckung(&h[14], &h[15]) > 0.85, "{}", d.id);
        for (a, b) in h.iter().zip(&h[1..]) { assert!(deckung(a, b) > 0.6, "{}: Übergang springt", d.id); }
        let p = steht(&pfeil[&96]);
        assert!((-5..=5).any(|y| (-5..=5).any(|x| p.bild.lies(p.hx + x, p.hy + y) >> 24 > 200)), "{}: Klickpunkt daneben", d.id);
    }); });
    for (f, n) in [("pfeil", 20), ("hand", 10), ("text", 8), ("warten", 12)] { assert!(z.designs.iter().filter(|d| d.teile.contains_key(f)).count() >= n, "{f}"); }
    weg(&o);
}
#[test]
fn hinzufuegen() {
    let o = orte("dazu");
    let da = o.icons.parent().unwrap().to_path_buf();
    let neu = |name: &str, daten: &[u8]| { let p = da.join(name); fs::write(&p, daten).unwrap(); o.hinzufuegen(&p) };
    // Bild: leerer Rand weg, Farbe bleibt, Klickpunkt an der Spitze
    let mut bild = image::RgbaImage::new(200, 200);
    for y in 40..140 { for x in 50..150 { bild.put_pixel(x, y, image::Rgba([255, 0, 0, 128])); } }
    let mut png = std::io::Cursor::new(vec![]);
    bild.write_to(&mut png, image::ImageFormat::Png).unwrap();
    assert_eq!(neu("Mein Pfeil.png", png.get_ref()).unwrap(), ["Mein-Pfeil"]);
    assert_eq!(neu("Mein Pfeil.png", png.get_ref()).unwrap(), ["Mein-Pfeil-2"]);
    let roh = fs::read(o.icons.join("Mein-Pfeil/cursors/left_ptr")).unwrap();
    let k = lesen(&roh).unwrap()[&24].last().unwrap().clone();
    assert_eq!((k.bild.b, k.bild.h, k.hx, k.hy, k.bild.lies(12, 12)), (24, 24, 0, 0, 0x80800000));
    assert!(o.eigene().contains(&("Mein-Pfeil".into(), "Mein Pfeil".into())));
    // Windows-Cursor: Klickpunkt steht dort, wo ein Icon die Farbtiefe hat
    let mut klein = std::io::Cursor::new(vec![]);
    image::RgbaImage::from_pixel(16, 16, image::Rgba([0, 0, 255, 255])).write_to(&mut klein, image::ImageFormat::Png).unwrap();
    let klein = klein.into_inner();
    let mut cur = vec![0, 0, 2, 0, 1, 0, 16, 16, 0, 0, 3, 0, 5, 0];
    cur.extend((klein.len() as u32).to_le_bytes()); cur.extend(22u32.to_le_bytes()); cur.extend(&klein);
    assert_eq!(neu("blau.cur", &cur).unwrap(), ["blau"]);
    // zip mit Link, auch einem bösen
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let opt = zip::write::SimpleFileOptions::default();
    z.start_file("Zip/cursors/default", opt).unwrap();
    z.write_all(&roh).unwrap();
    z.add_symlink("Zip/cursors/left_ptr", "default", opt).unwrap();
    z.add_symlink("Zip/cursors/boese", "/etc/passwd", opt).unwrap();
    assert_eq!(neu("x.zip", z.finish().unwrap().get_ref()).unwrap(), ["Zip"]);
    assert!(o.icons.join("Zip/cursors/left_ptr").is_symlink() && o.icons.join("Zip/cursors/boese").symlink_metadata().is_err());
    // tar mit zwei Designs, in jeder üblichen Verpackung
    let paket = |namen: [&str; 2]| {
        let mut t = tar::Builder::new(vec![]);
        for (p, d) in [(format!("{}/cursors/default", namen[0]), &roh[..]), (format!("{}/cursors/default", namen[1]), &roh[..]), (format!("{}/index.theme", namen[1]), b"[Icon Theme]\nName=Be\n")] {
            let mut h = tar::Header::new_gnu(); h.set_size(d.len() as u64); h.set_mode(0o644); h.set_cksum();
            t.append_data(&mut h, p, d).unwrap();
        }
        t.into_inner().unwrap()
    };
    let mut x = xz2::write::XzEncoder::new(vec![], 1); x.write_all(&paket(["A", "B"])).unwrap();
    assert_eq!(neu("ab.tar.xz", &x.finish().unwrap()).unwrap(), ["A", "B"]);
    assert!(o.eigene().contains(&("B".into(), "Be".into())));
    let mut x = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast()); x.write_all(&paket(["C", "D"])).unwrap();
    assert_eq!(neu("cd.tar.gz", &x.finish().unwrap()).unwrap(), ["C", "D"]);
    let mut x = bzip2::write::BzEncoder::new(vec![], bzip2::Compression::fast()); x.write_all(&paket(["E", "F"])).unwrap();
    assert_eq!(neu("ef.tar.bz2", &x.finish().unwrap()).unwrap(), ["E", "F"]);
    // Böses und Kaputtes: abgelehnt, und nichts bleibt liegen
    let vorher = o.eigene().len();
    let liste = || { let mut v: Vec<_> = fs::read_dir(&o.icons).unwrap().flatten().map(|d| d.file_name()).collect(); v.sort(); v };
    let da_war = liste();
    let mut t = tar::Builder::new(vec![]);
    let mut h = tar::Header::new_gnu(); h.set_entry_type(tar::EntryType::Symlink); h.set_size(0); h.set_mode(0o777);
    t.append_link(&mut h, "G/cursors", "../../../raus").unwrap();
    assert!(neu("link.tar", &t.into_inner().unwrap()).is_err());
    assert!(neu("kaputt.txt", b"hallo").unwrap_err().contains("kein Bild"));
    assert!(neu("leer.png", b"").is_err());
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    z.start_file("K/cursors/default", opt).unwrap(); z.write_all(b"kein Cursor").unwrap();
    assert!(neu("k.zip", z.finish().unwrap().get_ref()).is_err());
    assert!(o.entfernen("gibt-es-nicht").is_err() && o.entfernen("../icons").is_err());
    assert!(o.anwenden("../../etc", 24, SCHWARZ).is_err() && o.anwenden("zeiger-slim", 9999, SCHWARZ).is_err());
    assert_eq!((da_war, vorher), (liste(), o.eigene().len()));
    // Pack: jedes Teil aus seinem Design, der Rest vom Pfeil
    let rot = Farbe::lesen("ff3b30-ffffff").unwrap();
    let p = |a: &str, b: &str, c: &str, d: &str| o.pack(&[a, b, c, d].map(String::from), rot);
    assert_eq!(p("zeiger-flow", "zeiger-classic", "zeiger-retro", "zeiger-slim").unwrap(), "Mein-Pack");
    let c = o.icons.join("Mein-Pack/cursors");
    for (datei, design, form) in [("left_ptr", "flow", "default"), ("size_hor", "flow", "ew-resize"), ("hand2", "classic", "pointer"), ("xterm", "retro", "text"), ("watch", "slim", "wait")] {
        let ist = lesen(&fs::read(c.join(datei)).unwrap()).unwrap();
        let soll = lesen(&aus_modell(&o, &format!("zeiger-{design}"), form)).unwrap();
        let (ist, soll) = (steht(&ist[&48]), steht(&soll[&48]));
        assert!(ist.bild.px.iter().zip(&soll.bild.px).all(|(a, b)| *a == rot.auf(*b)), "{datei}");
    }
    let hand = lesen(&fs::read(c.join("hand2")).unwrap()).unwrap()[&48].clone();
    assert!(hand.len() == 16 && hand[0].bild.lies(hand[0].hx + 5, hand[0].hy + 12) == 0xffff3b30); // beginnt als roter Pfeil
    let beides = lesen(&fs::read(c.join("left_ptr_watch")).unwrap()).unwrap();
    assert!(beides.keys().copied().eq([24, 32, 48, 64, 96]) && beides.values().all(|b| b.len() == 30));
    assert!(beides[&48].windows(2).filter(|w| w[0].bild != w[1].bild).count() > 20);
    assert!(fs::read_dir(&c).unwrap().flatten().all(|d| d.path().exists())); // kein Link ins Leere
    assert_eq!(p("Mein-Pfeil", "zeiger-soft", "zeiger-soft", "zeiger-kite").unwrap(), "Mein-Pack-2");
    assert!(o.eigene().contains(&("Mein-Pack-2".into(), "Mein Pack 2".into())));
    assert!(p("../../etc", "zeiger-soft", "zeiger-soft", "zeiger-kite").is_err());
    assert!(p("zeiger-soft", "zeiger-soft", "Mein-Pfeil", "zeiger-kite").is_err()); // das Bild hat keinen Schreib-Cursor
    assert!(!liste().iter().any(|n| n.to_string_lossy().starts_with(".zeiger-")));
    weg(&o);
}

#[test]
fn ueberall() {
    let o = orte("ueberall");
    let rot = Farbe::lesen("ff3b30-ffffff").unwrap().aus(Stoff::Glas);
    o.pack(&["zeiger-flow", "zeiger-classic", "zeiger-retro", "zeiger-slim"].map(String::from), rot).unwrap();
    o.ueberall("Mein-Pack", 32).unwrap();
    assert!(!o.sober.exists(), "ohne Sober wird nichts angelegt");
    assert!(fs::read_to_string(o.icons.join("default/index.theme")).unwrap().contains("Inherits=Mein-Pack\n"));
    fs::create_dir_all(&o.sober).unwrap();
    for px in [24, 32, 48] {
        o.ueberall("Mein-Pack", px).unwrap();
        for (bild, x, y) in [("ArrowCursor", 2, 5), ("Cursors/KeyboardMouse/ArrowFarCursor", 2, 5), ("Cursors/KeyboardMouse/ArrowCursor", 0, 6), ("Cursors/KeyboardMouse/IBeamCursor", 0, 0)] {
            let b = image::open(o.sober.join(format!("asset_overlay/content/textures/{bild}.png"))).unwrap().to_rgba8();
            assert_eq!(b.dimensions(), (64, 64));
            assert!(b.get_pixel(32 + x, 32 + y)[3] > 20, "{bild} {px}: am Klickpunkt ist nichts");
            assert!(b.get_pixel(0, 0)[3] == 0 && b.get_pixel(63, 0)[3] == 0);
        }
    }
    weg(&o);
}

#[test]
fn hell_dunkel() {
    let o = orte("aussehen");
    let desktop = |f: &str| { fs::create_dir_all(&o.config).unwrap(); fs::write(o.config.join("kdeglobals"), format!("[Colors:Window]\nBackgroundNormal={f}\n")).unwrap(); };
    desktop("20,20,20");
    assert!(o.dunkel());
    o.dunkel_merken(false).unwrap();
    assert!(!o.dunkel());
    // Wieder wie der Desktop: ab da folgt die App ihm
    o.dunkel_merken(true).unwrap();
    o.dunkel_merken(true).unwrap();
    desktop("240,240,240");
    assert!(!o.dunkel());
    weg(&o);
}

/// Ein Mix liegt zwischen beiden, hat Übergänge und ist vollständig
#[test]
fn mix() {
    let o = orte("mix");
    let t = std::time::Instant::now();
    let id = o.mischen("zeiger-kite", "zeiger-tropfen", 0.4, SCHWARZ).unwrap();
    println!("Mischen: {:.1} s", t.elapsed().as_secs_f32());
    assert_eq!(o.eigene()[0], (id.clone(), "Kite × Tropfen".into()));
    let c = o.icons.join(&id).join("cursors");
    let m = lesen(&fs::read(c.join("default")).unwrap()).unwrap();
    for g in [24, 48, 96] {
        let (a, b) = (lesen(&aus_modell(&o, "zeiger-kite", "default")).unwrap(), lesen(&aus_modell(&o, "zeiger-tropfen", "default")).unwrap());
        let (a, b, m) = (steht(&a[&g]), steht(&b[&g]), steht(&m[&g]));
        assert!(deckung(m, a) > deckung(a, b) && deckung(m, b) > deckung(a, b), "{g}: {} {} {}", deckung(m, a), deckung(m, b), deckung(a, b));
    }
    let h = lesen(&fs::read(c.join("pointer")).unwrap()).unwrap();
    assert!(h[&24].len() == 16 && h[&24][15].ms == STEHT);
    assert_eq!(lesen(&fs::read(c.join("progress")).unwrap()).unwrap()[&24].len(), 30);
    let d = o.zustand().designs.into_iter().find(|d| d.id == id).unwrap();
    for f in FORMEN { assert!(d.laeufe.contains_key(&(f.into(), 24)), "{f}"); }
    assert!(o.mischen("zeiger-kite", "../weg", 0.5, SCHWARZ).is_err());
    weg(&o);
}

/// Musterblatt: verschiedene Paare in Stufen, für den Blick von Hand. ZEIGER_BILDER=ordner cargo test --release mixblatt -- --ignored
#[test]
#[ignore]
fn mixblatt() {
    let o = orte("blatt");
    let mut blatt = Bild { b: 1540, h: 1000, px: vec![0xff808084; 1540 * 1000] };
    let paare = [("zeiger-kite", "zeiger-tropfen", "default", 96), ("zeiger-classic", "zeiger-delta", "default", 96), ("zeiger-slim", "zeiger-flieger", "default", 96), ("zeiger-retro", "zeiger-bold", "default", 96), ("zeiger-classic", "zeiger-flow", "pointer", 96), ("zeiger-classic", "zeiger-kite", "text", 96), ("zeiger-kite", "zeiger-tropfen", "default", 24), ("zeiger-classic", "zeiger-slim", "pointer", 24)];
    for (j, (a, b, datei, g)) in paare.iter().enumerate() {
        let (a, b) = (lesen(&aus_modell(&o, a, datei)).unwrap(), lesen(&aus_modell(&o, b, datei)).unwrap());
        for i in 0..11 {
            let v = i as f32 / 10.;
            let s = match i { 0 => steht(&a[g]).clone(), 10 => steht(&b[g]).clone(), _ => crate::uebergang::mischen(&a, &b, v).into_iter().find(|s| s.0 == *g).unwrap().1 };
            let s = Bild { px: s.bild.px.iter().map(|p| SCHWARZ.auf(*p)).collect(), ..s.bild };
            blatt.auflegen(&s, 20 + i * 138, 10 + j as i32 * 122);
        }
    }
    if let Ok(d) = std::env::var("ZEIGER_BILDER") { blatt.als_rgba().save(Path::new(&d).join("mixblatt.png")).unwrap(); }
    weg(&o);
}
