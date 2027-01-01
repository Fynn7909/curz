mod arbeit;
mod bewegung;
mod fenster;
mod kern;
mod malen;
mod schrift;
#[cfg(test)]
mod test_kern;
#[cfg(test)]
mod test_ui;
mod uebergang;
mod ui;
mod xcursor;

fn main() {
    // Große Blöcke gehen nach Gebrauch sofort ans System zurück, statt im Programm liegen zu bleiben.
    unsafe { libc::mallopt(libc::M_MMAP_THRESHOLD, 256 << 10); libc::mallopt(libc::M_ARENA_MAX, 2); }
    let a: Vec<String> = std::env::args().collect();
    let erg = match &a[1..] {
        [] => fenster::los(),
        // Für neue Modelle: packt rohe Ordner und rechnet ihre Übergänge und Bilder aus
        [b, ordner] if b == "--bauen" => kern::Orte::echt().and_then(|o| o.bauen(ordner.as_ref())).map(|n| println!("{n} Modelle gepackt")),
        _ => Err("So geht es: zeiger oder zeiger --bauen ORDNER".into()),
    };
    if let Err(f) = erg { eprintln!("{f}"); std::process::exit(1); }
}
