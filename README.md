# Curz

Curz stellt den Mauszeiger auf KDE Plasma um: Design aussuchen, ausprobieren, anklicken, fertig. Jeder Wechsel zwischen Pfeil, Hand und Textzeiger fließt weich ineinander.

![Startseite von Curz](bilder/start.png)

- 20 Formen, jede in deiner Farbe
- Zwei Designs zu einem neuen mischen
- Eigenes Pack aus Pfeil, Hand, Textzeiger und Ladeanimation
- Eigene Bilder und Linux-Cursor-Pakete reinziehen
- Liquid Glass und Blur für jeden Cursor (mit Zusatz, siehe unten)
- Hell und dunkel

| Designs mischen | Eigenes Pack | Helle Ansicht |
|---|---|---|
| ![Zwei Designs am Regler mischen](bilder/mischen.png) | ![Farbe für ein eigenes Pack wählen](bilder/pack.png) | ![Startseite in Hell](bilder/hell.png) |

## Installieren

Du brauchst KDE Plasma 6 mit Wayland und einen PC mit 64-Bit-Prozessor ab etwa 2015.

1. Unter [Releases](https://github.com/Fynn7909/curz/releases/latest) die Datei `curz-…-x86_64.tar.gz` herunterladen und entpacken.
2. Im entpackten Ordner ein Terminal öffnen und `./installieren.sh` starten. Administratorrechte braucht es nicht.
3. „Curz“ im Startmenü öffnen.

Wieder entfernen: `~/.local/share/curz/installieren.sh --entfernen`

Die Oberfläche gibt es bisher nur auf Deutsch.

### Liquid Glass und Blur einrichten

Dafür braucht es einmal einen Zusatz für KWin. Curz sagt das beim ersten Start und richtet ihn auf Knopfdruck ein:

1. „Jetzt einrichten“ klicken. Ein Terminal geht auf.
2. Passwort eingeben, falls es gefragt wird. Es lädt, was fehlt, und baut den Zusatz passend zu deinem System.
3. Einmal ab- und wieder anmelden.

Von Hand geht es mit `~/.local/share/curz/glas/einrichten.sh`. Nach einem KWin-Update muss der Zusatz neu gebaut werden, Curz meldet sich dann von selbst.

Das geht bisher nur auf dem normalen Fedora mit KDE Plasma. Überall sonst läuft Curz ohne Zusatz: Glas ist dann nur durchscheinend, und die Übergänge beginnen immer beim Pfeil.

![Curz fragt beim ersten Start, ob es das Glas einrichten soll](bilder/glas.png)

## Schrift

Im Download liegt die Schrift Inter unter der [SIL Open Font License](paket/Inter-OFL.txt).

## Für Entwickler

Curz ist komplett in Rust geschrieben, ohne Browser: Das Programm malt seine Oberfläche selbst und braucht etwa 25 bis 35 MB RAM.

Die App hieß früher Zeiger. Ordner, Programmdatei, App-ID, Einstellungen und die Namen in `~/.icons` heißen weiter `zeiger`, weil der aktive Cursor, der Zusatz in `glas/` und die Fensterregel daran hängen.

- Start: „Curz“ im Startmenü oder `./zeiger`. `modelle/` muss daneben (oder in einem Ordner darüber) liegen.
- Nach Änderungen: `cargo build --release && cp target/release/zeiger .`
- Download bauen: `paket/bauen.sh` (braucht podman), das Ergebnis liegt in `~/.cache/curz-bau`.
- Test: `cargo test`. Mit `ZEIGER_BILDER=ordner` legt er Bilder aller Ansichten ab.
- Wie schnell sie malt: `cargo test tempo -- --ignored --nocapture`. Ziel sind unter 6 ms je Bild, für 165 Hz. In der laufenden App schreibt `ZEIGER_TEMPO=1 ./zeiger` die Zeiten ins Terminal.
- Braucht: die Schrift Inter in `~/.local/share/fonts`, `kdialog` für „Cursor hinzufügen“, `gio` für den Papierkorb.

Aufbau in `src/`: `fenster.rs` spricht mit dem Desktop, `ui.rs` hält Zustand und Bedienung, `szene.rs` ordnet alles an, `malen.rs` und `schrift.rs` zeichnen, `arbeit.rs` erledigt Langsames im Hintergrund, `kern.rs` verwaltet die Designs, `uebergang.rs` rechnet die Übergänge, `xcursor.rs` liest und färbt Cursor-Dateien.

Eigene Cursor: in der App reinziehen oder anklicken. Geht mit Bildern (PNG, WebP, CUR ...) und Linux-Cursor-Paketen (tar, zip).
Sie landen in `~/.icons` und tragen dort die Datei `.zeiger`. Nur solche Designs und die Modelle zeigt die Galerie. Vorschaubilder liegen in `~/.cache/zeiger`.

Modelle: `modelle_bauen.py` zeichnet 20 Formen mit je 23 Cursorn samt Ladeanimation und schreibt sie nach `modelle/` (`--blatt BILD` nur die Übersicht).
Pfeil, Hand, Schreib- und Lade-Cursor stehen je Form in der Tabelle `MODELLE`, gezeichnet werden sie in `clean.py`. Nach einer Änderung einmal `python3 modelle_bauen.py` laufen lassen (braucht Python mit Pillow, NumPy, OpenCV und PySide6). Die App selbst braucht kein Python.

Farbe: Die Modelle sind Vorlagen, Rot steht für die Farbe und Grün für den Rand. `Farbe` in `src/xcursor.rs` setzt die gewählten Töne ein, in der Galerie und beim Umstellen.
Das umgestellte Modell heißt `~/.icons/zeiger-<form>-<farbe>-<rand>`, weil KDE einen Cursor nur bei neuem Namen neu lädt. Die App räumt das vorherige weg. Hinzugefügte Cursor behalten ihre Farben, ein Pack behält die beim Bauen gewählte.

Übergänge: Jeder Cursor beginnt als Pfeil und fließt in gut 140 ms in seine Form (`src/uebergang.rs`). Die Bilder stecken in der Cursor-Datei selbst, KWin spielt sie bei jedem Wechsel ab.
Ein Cursor weiß nicht, was vorher da war, darum beginnen diese eingebauten Übergänge immer beim Pfeil. Mit dem Zusatz in `glas/` fließt jede Form in 190 ms direkt in die nächste, bei jedem Design. Nur Programme, die ihren eigenen Cursor mitbringen, beginnen weiter beim Pfeil. Hinzugefügte Designs und Packs bekommen die Übergänge beim Hinzufügen. Das gilt für die Größen 24, 32, 48 und 64.

Testfläche: „Testen“ erscheint beim Drüberfahren auf jeder Karte. Darin gilt nur dieses Design, an einem Link, einem markierbaren Text und einem Ladebalken (`test_malen` in `src/szene.rs`). Umgestellt wird erst mit „Benutzen“.
Der Testzeiger fließt in 190 ms von jeder Form in die nächste, auch mitten aus einem laufenden Übergang heraus (`Fluessig` in `src/ui.rs`). Sein Bild ist mindestens 257 Pixel breit, denn kleinere fremde Zeiger tauscht der Zusatz in `glas/` gegen den aktiven Cursor aus.

Designs mischen: in der Testfläche „Mischen“ anklicken, ein zweites Design wählen und am Regler ziehen. „Mix benutzen“ legt das Ergebnis als eigenes Design nach `~/.icons` (`Orte::mischen` in `src/kern.rs`, die Form kommt aus `Paar::gemischt` in `src/uebergang.rs`). Es behält die Farbe vom Bauen. Gemischt werden alle Cursor, die beide Designs haben. Die Ladeanimation und was nur eines hat, kommen vom näheren Design.
Musterblatt zum Anschauen: `ZEIGER_BILDER=ordner cargo test --release mixblatt -- --ignored`.

Eigenes Pack: Pfeil, Hand, Schreiben und Laden einzeln aussuchen. Der Rest (Größe ändern, Greifen, Verboten ...) kommt vom Pfeil. Das fertige Pack liegt wie ein eigener Cursor in `~/.icons`, zusätzlich mit der Datei `.pack`.
Unter welchem Namen die Teile zur Wahl stehen, steht in `modelle/teile.json` (schreibt `modelle_bauen.py`).

Liquid Glass und Blur: kein eigener Cursor, sondern ein Stil für jedes Design, auch für hinzugefügte. Die zwei Pillen neben der Farbpalette schalten ihn ein und aus, der kleine Knopf darin öffnet die Einstellungen (Deckkraft, Brechung oder Unschärfe, Glanz, Rand). Sie stehen in `~/.config/zeiger-glas` und wirken sofort.
Glas und Blur ziehen sich bei schnellen Bewegungen bis 20 % in die Länge und werden beim Klicken kurz kleiner.

Aussehen der App: Der Knopf mit Mond oder Sonne oben rechts schaltet zwischen hell und dunkel. Die Wahl steht in `~/.config/zeiger-aussehen`. Gleicht sie dem Desktop, verschwindet die Datei und die App folgt wieder dem Desktop.
Überschrift oben: Die Buchstaben weichen der Maus bis zu 14 Pixel aus (`kopf_lettern`). Weitere Entwürfe für den Startbereich liegen in `entwuerfe/startbereich.html`.
Startbereich: ein Raster aus allen Designs (`hero_bauen` in `src/ui.rs`), das sich um den Text dreht und sich zur Maus ausrichtet.

Cursor hell und dunkel: Der Schalter „Passt sich dem Hintergrund an“ im Farbmenü macht den Cursor auf Hellem dunkel und auf Dunklem hell, der Farbton bleibt. Er ist die neunte Zahl in `~/.config/zeiger-glas` und braucht den Zusatz.

Überall derselbe Cursor: Der Zusatz ersetzt eigene Pfeile und Hände von Webseiten und Spielen (`fremder` in `glas/glas.cpp`, erkannt am Klickpunkt). Fadenkreuze, Pinsel und Ähnliches bleiben. Für Roblox legt die App beim Start und bei jedem Umstellen Bilder nach `~/.var/app/org.vinegarhq.Sober/data/sober/asset_overlay`, sie gelten ab dem nächsten Start von Sober; zurück geht es durch Löschen der Bilder. `~/.icons/default` zeigt immer auf den aktuellen Cursor. Flatpak-Programme brauchen einmal `flatpak override --user --filesystem=~/.icons:ro`.
Spiele, die den Cursor verstecken und einen eigenen ins Bild malen, erreicht das nicht.

Den Hintergrund brechen kann nur KWin selbst. Das erledigt der Zusatz in `glas/`: `glas/bauen.sh` baut ihn passend zum installierten KWin, legt ihn als `zeigerglas-<Zeit>.so` nach `~/.local/lib64/qt6/plugins/kwin/effects/plugins` und lädt ihn gleich, ohne Passwort und ohne Abmelden. Abschalten: `busctl --user call org.kde.KWin /Effects org.kde.kwin.Effects unloadEffect s zeigerglas-<Zeit>`. Zum Entfernen danach die Datei dort löschen.
Nach einem KWin-Update `glas/bauen.sh` noch einmal laufen lassen. Bis dahin, und ganz ohne Zusatz, ist der Cursor nur durchscheinend.
Der Zusatz erkennt einen Cursor an einer Marke in den ersten vier Pixeln (`Stoff::marke` in `src/xcursor.rs`, gleiche Zahlen in `glas/glas.cpp`). Hinzugefügte Designs bleiben unverändert, der Stil kommt in eine Kopie `~/.icons/zeiger-stil-...`.
