// Teil von ui.rs: malt den Zustand als Liste von Dingen und merkt sich, was wo liegt.
impl Ui {
    fn schalter_stil(&self) -> Stil { if self.b <= 672. { stil(13., 550., 0.) } else { SCHALTER } }
    fn schalter_rand(&self) -> f32 { if self.b <= 672. { 8.8 } else { 14.4 } }

    fn fortschreiben(&mut self) {
        let (nun, dt) = (self.nun, self.dt);
        let mut wach = false;
        // Rollen: folgt dem Ziel, am Anfang schnell, am Ende weich
        self.roll_ziel = self.roll_ziel.min(self.roll_max());
        if (self.roll_ziel - self.roll).abs() > 0.4 { self.roll += (self.roll_ziel - self.roll) * (1. - (-dt * 15.).exp()); wach = true; } else { self.roll = self.roll_ziel; }
        // Was liegt jetzt unter der Maus? Auch wenn sie stillsteht, kann sich etwas darunter bewegt haben.
        let unter = match self.maus { Some((x, y)) if self.regler.is_none() && self.stoffe.zieht.is_none() && self.zieht.is_none() => self.bei(x, y).map(|t| t.z.clone()), _ => None };
        if unter != self.unter {
            self.probe = unter.clone().map(|z| (z, nun));
            let karte = |z: &Option<Ziel>| match z { Some(Ziel::Karte(k) | Ziel::Mini(k, _)) => Some(k.clone()), _ => None };
            if let (Some(k), true) = (karte(&unter), karte(&unter) != karte(&self.unter)) {
                // Alles für diese Karte holen, alles andere vergessen
                if let Some(id) = self.id_von(&k) {
                    let px = self.stand.px;
                    let halten = [id.clone(), self.stand.id.clone()];
                    self.streifen.retain(|s, b| b.is_none() || halten.contains(&s.0));
                    for f in FORMEN { self.streifen(&id, f, px); }
                    self.streifen(&id, "warten", 0);
                }
            }
            self.unter = unter;
        }
        if self.zieht.is_none() && self.druck.is_none() && !self.ruhig && !self.test_offen() && !self.hinweis_offen() { match self.maus { Some((x, y)) => self.magnet(x, y, 60.), None => self.loslassen() } }
        if let Some((x, y)) = self.zieht { if !self.ruhig { self.magnet(x, y, 200.); } }
        // Federn
        for p in &mut self.zug { wach |= p[0].lauf(dt); p[1].ziel = p[0].wert; wach |= p[1].lauf(dt); }
        wach |= self.kachel.lauf(dt) | self.hero_platz.lauf(dt) | self.pack_platz.lauf(dt);
        for k in self.karten.values_mut() { wach |= k.platz.lauf(dt); }
        // Dateien im Flug
        let ziel = self.neu_r().0.mitte();
        let (mut gelandet, mut fliegt) = (vec![], false);
        for a in &mut self.anhaenger {
            if let (Some(f), false) = (&mut a.flug, a.geht) {
                *f += dt;
                (a.x.ziel, a.y.ziel) = (ziel.0, ziel.1 - self.roll - 42.); // der Anhänger hängt 42 px unter seinem Aufhängepunkt
                if (a.x.ziel - a.x.wert).hypot(a.y.ziel - a.y.wert) < 34. || *f > 1.5 { gelandet.push((a.x.tempo, a.y.tempo)); a.geht = true; a.s.ziel = 0.; a.s.daempfung = 1.; } else { fliegt = true; }
            }
            a.r.ziel = (a.x.tempo * 0.035).clamp(-38., 38.);
            let n = (dt * 240.).ceil().max(1.);
            for _ in 0..n as i32 { for q in [&mut a.x, &mut a.y, &mut a.r, &mut a.s] { q.schritt(dt / n); } }
            wach |= a.da;
        }
        self.anhaenger.retain(|a| !(a.geht && a.s.wert < 0.03));
        for (x, y) in gelandet { self.kachel.stoss(x * 0.45, y * 0.45); }
        if !fliegt && self.einzug.as_ref().is_some_and(|e| !e.gestartet) { self.einzug_los(); }
        // Das Feld: in Ruhe ein Strudel um den Text, um die Maus herum zeigen alle auf sie.
        let (hh, roll) = (self.hero_h(), self.roll);
        if self.bau.is_none() && self.geladen && self.hero_mass != (self.b, hh) { self.hero_bauen(); }
        let maus = if matches!(self.unter, Some(Ziel::Hero | Ziel::Neu | Ziel::Griff)) { self.maus } else { None };
        let (mx, my, dt) = (self.b / 2., hh / 2., dt.min(1. / 30.));
        if self.bau.is_none() && roll < hh { for p in &mut self.hero {
            let (dx, dy) = ((p.x - mx) / self.b, (p.y - my) / hh);
            let l = dx.hypot(dy).max(0.01);
            let (mut vx, mut vy) = (-dy / l, dx / l);
            let mut nah = 0.;
            if let Some((x, y)) = maus {
                let (zx, zy) = (x - p.x, y + roll - p.y);
                let weit = zx.hypot(zy).max(1.);
                let zug = (-(weit / 300.).powi(2)).exp();
                (vx, vy) = (vx * (1. - zug) + zx / weit * zug, vy * (1. - zug) + zy / weit * zug);
                nah = (-(weit / 125.).powi(2)).exp();
            }
            let soll = vy.atan2(vx).to_degrees() - PFEIL_RICHTUNG;
            if p.winkel.is_nan() || self.ruhig { (p.winkel, p.nah) = (soll, nah); continue; }
            let weg = ((soll - p.winkel) % 360. + 540.) % 360. - 180.; // kürzester Weg
            let kraft = 130. + 420. * p.nah; // nah an der Maus sofort, weiter weg läuft es als Welle hinterher
            p.tempo += (weg * kraft - p.tempo * 1.8 * kraft.sqrt()) * dt;
            p.winkel += p.tempo * dt;
            p.nah += (nah - p.nah) * (1. - (-dt * if nah > p.nah { 26. } else { 7. }).exp());
            if weg.abs() > 0.3 || p.tempo.abs() > 1. || (nah - p.nah).abs() > 0.004 { wach = true; } else { (p.winkel, p.tempo, p.nah) = (soll, 0., nah); }
        } }
        // Magnetschrift: Die Buchstaben der Überschrift weichen der Maus ein kleines Stück aus.
        if self.bau.is_none() && roll < hh {
            const WEIT: f32 = 130.;
            let h = (self.hero_text().1.px * 1.02).round();
            let lettern = self.kopf_lettern();
            self.lettern.resize(lettern.len(), [Feder::neu(0., 480., 1.); 2]);
            for (f, (_, x, y, b)) in self.lettern.iter_mut().zip(&lettern) {
                let weg = match maus {
                    Some((mx, my)) if !self.ruhig => {
                        let (dx, dy) = ((x + b / 2. - mx) / WEIT, (y + h / 2. - roll - my) / WEIT);
                        let k = 32. * (-(dx * dx + dy * dy)).exp(); // höchstens 14 Pixel, genau unter der Maus keiner
                        [dx * k, dy * k]
                    }
                    _ => [0.; 2],
                };
                for (f, z) in f.iter_mut().zip(weg) { f.ziel = z; wach |= f.lauf(dt); }
            }
        }
        // Was für später vorgemerkt ist
        let (jetzt, spaeter): (Vec<_>, Vec<_>) = std::mem::take(&mut self.spaeter).into_iter().partition(|s| s.0 <= nun);
        self.spaeter = spaeter;
        for (_, s) in jetzt { match s {
            Spaeter::KnopfZurueck => { let d = self.ms(420.); self.knopf.zu(nun, 0., d, SCHUB); }
            Spaeter::Weiter(s, nr) => if self.bau_nr == nr && self.schritt == s { if let Some(b) = &self.bau { let n = (0..4).find(|i| b.wahl[*i].is_none()).unwrap_or(4); self.schritt_zeigen(n); } },
        } }
        wach |= !self.spaeter.is_empty();
        let d = self.ms(260.);
        self.saum.zu(nun, (self.roll > 8.) as u8 as f32, d, SANFT);
        let d = self.ms(380.);
        self.pille_s.zu(nun, self.griff.is_some() as u8 as f32, if self.griff.is_some() { d.min(220.) } else { d }, if self.griff.is_some() { AUS } else { SCHUB });
        self.wach.set(self.wach.get() || wach);
    }

    /// Das nächste Bild. nun: Sekunden seit dem Start
    pub fn bild(&mut self, nun: f64) -> Vec<Ding> {
        if self.start < 0. { self.start = nun; }
        self.dt = ((nun - self.nun) as f32).clamp(0., 0.05);
        self.nun = nun;
        self.wach.set(false);
        self.ton = Ton::neu(self.w(&self.nacht));
        self.fortschreiben();
        let mut m = Maler::default();
        let ganz = r(0., 0., self.b, self.h);
        m.flaeche(FEST, ganz, 0., self.ton.grund);
        if self.bau.is_some() { self.bau_malen(&mut m); } else { self.hero_malen(&mut m); self.galerie_malen(&mut m); }
        let a = self.w(&self.saum.clone());
        if a > 0. { m.liste.push(Ding::Saum { r: r(0., 0., self.b, 144.), unten: false, f: self.ton.grund, a }); }
        m.liste.push(Ding::Saum { r: r(0., self.h - 144., self.b, 144.), unten: true, f: self.ton.grund, a: 1. });
        if self.geladen { self.dock_malen(&mut m); }
        self.test_malen(&mut m);
        self.hinweis_malen(&mut m);
        m.ziel(FEST, r(0., 0., self.b, 28.), Ziel::Griff, true);
        self.fenster_malen(&mut m);
        self.licht_malen(&mut m);
        if self.bau.is_none() && !self.hinweis_offen() { self.klappe_malen(&mut m); }
        self.menue_malen(&mut m);
        self.anhaenger_malen(&mut m);
        if let Some(z) = &self.fokus { if let Some(t) = m.treffer.iter().find(|t| t.z == *z) {
            let rund: f32 = match z { Ziel::Karte(_) | Ziel::Teil(_) | Ziel::PackStart => 34., Ziel::MenueTat(_) => 15., Ziel::Neu => 32., _ => 99. };
            let q = t.r.groesser(6.);
            m.liste.push(Ding::Ring { r: q, rund: rund.min(q.h / 2.).min(q.b / 2.), breit: 3., f: Fuellung::Voll(self.ton.blau), a: 1. });
        } }
        if !self.voll {
            m.liste.push(Ding::Ring { r: ganz, rund: 18., breit: 1., f: Fuellung::Voll(self.ton.w(0, 0.14, 0xffffff, 0.18)), a: 1. });
            m.liste.push(Ding::Ecken { r: ganz, rund: 18. });
        }
        self.treffer = m.treffer;
        m.liste
    }
    /// Ob sich noch etwas bewegt und gleich das nächste Bild fällig ist
    pub fn wach(&self) -> bool { self.wach.get() }

    fn hero_malen(&mut self, m: &mut Maler) {
        let hh = self.hero_h();
        if self.roll >= hh { self.neu_malen_ziel(m); return; }
        m.ziel(FEST, r(0., -self.roll, self.b, hh), Ziel::Hero, true);
        let da = { let t = (self.nun - self.start) as f32 / 0.7; if t < 1. && !self.ruhig { self.wach.set(true); AUS.bei(t) } else { 1. } };
        let t = FEST.matt(da).schieb(0., 0.);
        // Der offenen Farbwahl macht das Feld Platz. Sonst müsste ihr Glas bei jeder Änderung alles dahinter neu brechen.
        let (mass, weite) = (self.w(&self.klappe.mass), self.w(&self.stoffe.weite));
        let (pb, ph) = (self.palette_b() + 35.2, Self::PALETTE_H + Self::AUTO_H + 35.2);
        let (links, unten) = if self.b < 660. { (0., 122. + 135.2 * weite) } else { (70. + 204. * weite, 0.) };
        let platz = r(self.b - 14. - pb - links, 62., pb + links + 14., ph + unten).groesser(80.);
        for (i, p) in self.hero.iter().enumerate() {
            let da = if mass > 0. && platz.hat(p.x, p.y - self.roll) { 1. - mass } else { 1. };
            // Beim Start breitet sich das Feld von der Mitte aus.
            let weit = (p.x - self.b / 2.).hypot(p.y - hh / 2.);
            let d = if self.ruhig { 1. } else { ((self.nun - self.start) as f32 - weit / 1500.) / 0.45 };
            if d < 1. { self.wach.set(true); }
            let d = AUS.bei(d);
            let id = &self.hero_ids[i * 11 % 23 % self.hero_ids.len()]; // bunt gemischt, bei jeder Anzahl
            if let Some(b) = self.bildref(id, "pfeil") { m.bild(t.matt(da * d * (0.46 + 0.54 * p.nah)), &b, (0, 1), p.x, p.y - self.roll, (27. + 25. * p.nah) * (0.4 + 0.6 * d), p.winkel, false); }
        }
        let (kopf, st, satz, sp) = self.hero_text();
        let (_, oben) = self.neu_r();
        let t = T { weich: false, ..FEST }.matt(da).schieb(self.hero_platz.x.wert, self.hero_platz.y.wert);
        let (mut y, h) = (oben - self.roll, (st.px * 1.02).round());
        // In Ruhe sitzt die Grundlinie auf ganzen Pixeln, sonst wäre die Schrift unscharf.
        let grund = self.schrift.borrow().grundlinie(st, h);
        for ((c, x, y, _), f) in self.kopf_lettern().iter().zip(&self.lettern) {
            let y = (y - self.roll + grund).round() - grund;
            self.text(m, T { weich: true, ..t }.schieb(f[0].wert, f[1].wert), c, st, *x, y, h, 0., self.ton.tinte);
        }
        y += kopf.len() as f32 * h;
        y += 24.;
        for z in &satz { self.text(m, t, z, sp, self.b / 2., y, 28., 0.5, self.ton.leise); y += 28.; }
        // Knopf
        let q = self.neu_r().0;
        let (mx, my) = (q.x + q.b / 2., q.y + q.h / 2. - self.roll);
        let (zx, zy) = (self.zug[0][1].wert, self.zug[1][1].wert);
        let t = FEST.matt(da).schieb(self.kachel.x.wert + zx, self.kachel.y.wert + zy).um(mx, my, self.kachel.s.wert * self.zug[2][1].wert);
        let q = r(q.x, q.y - self.roll, q.b, q.h);
        if self.zieht.is_some() {
            m.flaeche(t, q, 32., misch(self.ton.grund, self.ton.blau, 0.09 * self.naehe));
            self.gestrichelt(m, t, q.groesser(-1.), 31., misch(mit(self.ton.tinte, 0.18), self.ton.blau, self.naehe));
        }
        let t = t.schieb(zx * 0.45, zy * 0.45); // der Inhalt folgt dem Magneten etwas weiter, das gibt Tiefe
        let druckt = self.druck == Some(Ziel::Neu);
        let d = self.ms(120.);
        self.neu_druck.zu(self.nun, if druckt { 0.97 } else { 1. }, d, AUS);
        let (k, dr) = (self.w(&self.knopf), self.w(&self.neu_druck));
        let ky = q.y + 2. + 17.6 + 22.;
        let kr = R::um(mx, ky, 208. + 16. * k, 44. - 36. * k);
        let tk = t.um(mx, ky, dr);
        m.flaeche(tk, kr, 99., misch(self.ton.tinte, mit(self.ton.tinte, 0.14), k));
        let an = 1. - (k * 2.3).min(1.);
        let b = self.breite("Cursor hinzufügen", KNOPF);
        let x = mx - (b + 21.) / 2.;
        let c = self.ton.grund;
        for p in [[(x + 6.5, ky - 4.9), (x + 6.5, ky + 4.9)], [(x + 1.6, ky), (x + 11.4, ky)]] { m.strich(tk.matt(an), &p, 1.85, c); }
        self.text(m, tk.matt(an), "Cursor hinzufügen", KNOPF, x + 21., ky - 11.25, 22.5, 0., c);
        let balken = self.w(&self.balken) * kr.b;
        if k > 0. && balken > 0.5 { m.flaeche(tk.matt(k), r(kr.x, kr.y, balken.max(kr.h), kr.h), 99., self.ton.blau); }
        for (i, z) in self.status_zeilen().iter().enumerate() { self.text(m, t, z, KLEIN14, mx, q.y + 2. + 17.6 + 55.2 + i as f32 * 19.6, 19.6, 0.5, self.ton.leise); }
        m.ziel(tk, r(mx - 104., ky - 22., 208., 44.), Ziel::Neu, self.einzug.is_none());
    }
    fn neu_malen_ziel(&self, m: &mut Maler) { let q = self.neu_r().0; m.ziel(FEST, R::um(q.x + q.b / 2., q.y + 41.6 - self.roll, 208., 44.), Ziel::Neu, self.einzug.is_none()); }
    fn gestrichelt(&self, m: &mut Maler, t: T, q: R, rund: f32, f: F) {
        // Der Umriss als Punktfolge, davon jedes zweite Stück
        let mut p = vec![];
        for (cx, cy, w) in [(q.x + q.b - rund, q.y + rund, -90.), (q.x + q.b - rund, q.y + q.h - rund, 0.), (q.x + rund, q.y + q.h - rund, 90.), (q.x + rund, q.y + rund, 180f32)] {
            for i in 0..=12 { let a = (w + 7.5 * i as f32).to_radians(); p.push((cx + rund * a.cos(), cy + rund * a.sin())); }
        }
        p.push(p[0]);
        let (mut weg, mut stueck, mut an) = (0., vec![p[0]], true);
        for w in p.windows(2) {
            let (mut a, b) = (w[0], w[1]);
            loop {
                let l = (b.0 - a.0).hypot(b.1 - a.1);
                if weg + l < 6. { weg += l; stueck.push(b); break; }
                let u = (6. - weg) / l;
                a = (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u);
                stueck.push(a);
                if an { m.strich(t, &stueck, 2., f); }
                (weg, stueck, an) = (0., vec![a], !an);
            }
        }
    }

    /// Hover, Druck und Auswahl einer Karte weiterschalten. Liefert Werte zum Malen.
    fn karte_regen(&mut self, key: &str, q: R, z: &[Ziel], gewaehlt: bool, drueckbar: bool) -> Karte {
        let drin = self.unter.as_ref().is_some_and(|u| z.contains(u)) && self.zieht.is_none();
        let druckt = drueckbar && self.druck.as_ref().is_some_and(|d| z.contains(d)) && drin;
        let (nun, maus) = (self.nun, self.maus);
        let f = if self.ruhig { 0. } else { 1. };
        let k = self.karten.entry(key.to_string()).or_insert_with(Karte::neu);
        k.licht.zu(nun, drin as u8 as f32, if drin { 120. } else { 260. } * f, SANFT);
        k.bild.zu(nun, if druckt { 0.88 } else if drin { 1.1 } else { 1. }, if druckt { 120. } else { 350. } * f, AUS);
        k.druck.zu(nun, if druckt { 0.975 } else { 1. }, 160. * f, AUS);
        k.wahl.zu(nun, gewaehlt as u8 as f32, if gewaehlt { 620. } else { 380. } * f, if gewaehlt { SCHUB } else { AUS });
        k.text.zu(nun, gewaehlt as u8 as f32, 240. * f, SANFT);
        if let (true, Some((x, y))) = (drin, maus) { k.maus = (x - q.x, y - q.y); }
        let k = k.clone();
        for u in [&k.licht, &k.bild, &k.druck, &k.wahl, &k.text, &k.da, &k.huelle, &k.weg] { self.w(u); }
        k
    }
    /// Grund einer Karte: Fläche, Licht unter der Maus, und beim Auswählen läuft sie von der Klickstelle aus voll.
    fn karte_grund(&self, m: &mut Maler, t: T, q: R, rund: f32, k: &Karte, f: F) {
        m.flaeche(t, q, rund, f);
        let w = k.wahl.wert(self.nun);
        let rad = w * 1.5 * (q.b * q.b + q.h * q.h).sqrt() / 2f32.sqrt();
        if rad > 0. {
            let (x, y) = t.p(q.x + k.klick.0, q.y + k.klick.1);
            if w >= 1. { m.flaeche(t, q, rund, self.ton.tinte); } else { m.fuell(t, q, rund, Fuellung::Kreis(x, y, rad * t.s, self.ton.tinte)); }
        }
        let l = k.licht.wert(self.nun);
        if l > 0. && w < 1. { let (x, y) = t.p(q.x + k.maus.0, q.y + k.maus.1); m.fuell(t.matt(l * (1. - w)), q, rund, Fuellung::Licht(x, y, 208., self.ton.w(0, 0.1, 0xffffff, 0.17))); }
    }
    /// Das bewegte Bild einer Ladeanimation, oder das Standbild, solange es noch nicht da ist
    fn lade_bild(&mut self, id: &str, laeuft: bool) -> Option<(BildRef, (usize, usize))> {
        if laeuft && !self.ruhig { if let Some((mut b, l)) = self.streifen(id, "warten", 0) {
            self.wach.set(true);
            b.farbe = self.farbe_fuer(id, self.farbe_jetzt());
            return Some((b, (((self.nun * 1000. / l.ms as f64) as usize) % l.anzahl, l.anzahl)));
        } }
        Some((self.bildref(id, "warten")?, (0, 1)))
    }
    fn galerie_malen(&mut self, m: &mut Maler) {
        // Eigenes Pack
        let mut q = self.platz(0);
        q.y -= self.roll;
        let sichtbar = |q: &R, h: f32| q.y < h && q.y + q.h > 0.;
        if sichtbar(&q, self.h) {
            let k = self.karte_regen("pack", q, &[Ziel::PackStart], false, true);
            let (mx, my) = q.mitte();
            let t = FEST.schieb(self.pack_platz.x.wert, self.pack_platz.y.wert).um(mx, my, k.druck.wert(self.nun));
            self.karte_grund(m, t, q, 28., &k, self.ton.flaeche);
            let weg = ((k.bild.wert(self.nun) - 1.) / 0.1).clamp(0., 1.); // die äußeren beiden rücken beim Drüberfahren nach außen
            let zeilen = self.schrift.borrow_mut().umbrechen("Such dir alles einzeln aus und gib ihm deine Farbe.", KLEIN14, (q.b - 48.).min(224.));
            let mut y = my - (93.6 + zeilen.len() as f32 * 19.6) / 2.;
            let trio: Vec<(BildRef, f32)> = [("zeiger-flow", "pfeil"), ("zeiger-classic", "hand"), ("zeiger-fenster", "text"), ("zeiger-slim", "warten")].iter()
                .filter_map(|(id, f)| { let b = self.bildref(id, f)?; let w = b.stufen[0].b as f32 / b.stufen[0].h as f32 * 40.; Some((b, w)) }).collect();
            let mut x = mx - (trio.iter().map(|t| t.1).sum::<f32>() + 17.6 * trio.len().saturating_sub(1) as f32) / 2.;
            for (i, (b, w)) in trio.iter().enumerate() {
                let (dx, grad) = if i == 0 { (-5. * weg, -8. * weg) } else if i + 1 == trio.len() { (5. * weg, 8. * weg) } else { (0., 0.) };
                m.bild(t, b, (0, 1), x + w / 2. + dx, y + 26., 40., grad, true);
                x += w + 17.6;
            }
            y += 64.8;
            self.text(m, t, "Eigenes Pack", NAME, mx, y, 24., 0.5, self.ton.tinte);
            for (i, z) in zeilen.iter().enumerate() { self.text(m, t, z, KLEIN14, mx, y + 28.8 + i as f32 * 19.6, 19.6, 0.5, self.ton.leise); }
        }
        m.ziel(FEST, q, Ziel::PackStart, true);
        for i in 0..self.galerie.len() {
            let (key, id) = (self.galerie[i].key.clone(), self.galerie[i].id.clone());
            let mut q = self.platz(i + 1);
            q.y -= self.roll;
            let bewegt = self.karten.get(&key).is_some_and(|k| !k.platz.y.ruht() || !k.platz.x.ruht());
            if sichtbar(&q, self.h) || bewegt { self.karte_malen(m, q, &key, id.as_deref()); }
            else { m.ziel(FEST, q, Ziel::Karte(key), id.is_some()); }
        }
    }
    fn karte_malen(&mut self, m: &mut Maler, q: R, key: &str, id: Option<&str>) {
        let gewaehlt = id == Some(self.stand.id.as_str());
        let alle = [Ziel::Karte(key.into()), Ziel::Mini(key.into(), 1), Ziel::Mini(key.into(), 2), Ziel::Mini(key.into(), 3), Ziel::Testen(key.into())];
        let k = self.karte_regen(key, q, &alle, gewaehlt, id.is_some());
        let (mx, my) = q.mitte();
        let platz = FEST.schieb(k.platz.x.wert, k.platz.y.wert).um(mx, my, k.platz.s.wert).matt(k.da.wert(self.nun));
        let t = platz.um(mx, my, k.druck.wert(self.nun));
        self.karte_grund(m, t, q, 28., &k, self.ton.karte);
        let huelle = k.huelle.wert(self.nun);
        m.ziel(t, q, Ziel::Karte(key.into()), id.is_some() && !k.loescht);
        if let Some(d) = id.and_then(|id| self.designs.get(id)).cloned() {
            let farbe = misch(self.ton.tinte, self.ton.grund, k.text.wert(self.nun));
            // Beim ersten Erscheinen wächst der Inhalt ganz leicht aus dem Platzhalter heraus.
            let ti = t.matt(1. - huelle).um(mx, my, 1. - 0.04 * huelle);
            let drin = self.unter.as_ref().is_some_and(|u| alle.contains(u));
            if let Some(b) = self.bildref(&d.id, "pfeil") { m.bild(ti, &b, (0, 1), mx, q.y + 139.4, 96. * k.bild.wert(self.nun), 0., false); if let Some(Ding::Bild { breit, hoch, .. }) = m.liste.last_mut() { let s = k.bild.wert(self.nun); let g = (b.stufen[0].b.max(b.stufen[0].h) as f32).min(96.) * s * ti.s; let f = g / breit.max(*hoch); *breit *= f; *hoch *= f; } }
            let da: Vec<usize> = (1..4).filter(|i| d.laeufe.contains_key(&(FORMEN[*i].to_string(), 24))).collect();
            let mut x = q.x + q.b - 16. - 30. * da.len() as f32;
            let platz_text = x - q.x - 32.;
            for i in da {
                let b = if i == 3 { self.lade_bild(&d.id, drin) } else { self.bildref(&d.id, FORMEN[i]).map(|b| (b, (0, 1))) };
                if let Some((b, teil)) = b { m.bild(ti, &b, teil, x + 15., q.y + 272.4, 22., 0., false); }
                m.ziel(t, r(x, q.y + 257.4, 30., 30.), Ziel::Mini(key.into(), i), true);
                x += 30.;
            }
            let name = self.schrift.borrow_mut().kuerzen(&d.name, NAME, platz_text);
            self.text(m, ti, &name, NAME, q.x + 24., q.y + 261.6, 20.8, 0., farbe);
            // „Testen“ kommt erst beim Drüberfahren.
            let z = Ziel::Testen(key.into());
            let (auf, fokus) = (self.unter.as_ref() == Some(&z), self.fokus.as_ref() == Some(&z));
            let st = stil(14., 550., 0.);
            let p = r(q.x + 16., q.y + 16., self.breite("Testen", st) + 28., 34.);
            let tp = ti.matt(if fokus { 1. } else { k.licht.wert(self.nun) });
            m.flaeche(tp, p, 17., mit(farbe, if auf { 0.2 } else { 0.1 }));
            self.text(m, tp, "Testen", st, p.mitte().0, p.y + 6.5, 21., 0.5, farbe);
            m.ziel(t, p, z, !k.loescht);
            if d.eigen {
                let w = Ziel::Weg(key.into());
                let (auf, an) = (self.unter.as_ref() == Some(&w), drin || self.unter.as_ref() == Some(&w));
                let (nun, ms) = (self.nun, self.ms(150.));
                let kn = self.karten.get_mut(key).unwrap();
                kn.weg.zu(nun, if auf { 2. } else if an { 1. } else { 0.6 }, ms, SANFT);
                let v = kn.weg;
                let v = self.w(&v);
                let c = R::um(q.x + q.b - 32.4, q.y + 32.4, 36., 36.);
                let (cx, cy) = c.mitte();
                let leise = if gewaehlt { self.ton.w(0xa1a1a6, 1., 0x6a6a6f, 1.) } else { self.ton.leise };
                let hell = (v - 1.).clamp(0., 1.);
                m.flaeche(ti.matt(hell), c, 18., if gewaehlt { self.ton.w(0xffffff, 0.12, 0, 0.06) } else { self.ton.w(0, 0.06, 0xffffff, 0.12) });
                let f = mit(misch(leise, farbe, hell), v.min(1.));
                for p in [[(cx - 3.5, cy - 3.5), (cx + 3.5, cy + 3.5)], [(cx + 3.5, cy - 3.5), (cx - 3.5, cy + 3.5)]] { m.strich(ti, &p, 1.5, f); }
                m.ziel(platz, c, w, !k.loescht);
            }
        }
        if huelle > 0. {
            // Platzhalter mit wanderndem Schimmer
            self.wach.set(true);
            let (th, f) = (t.matt(huelle), mit(self.ton.tinte, 0.1));
            m.flaeche(th, q, 28., self.ton.karte);
            m.flaeche(th, r(mx - 38., my - 56., 76., 76.), 24., f);
            m.flaeche(th, r(q.x + 24., q.y + q.h - 39.6, (q.b * 0.38).round(), 14.), 7., f);
            for i in 0..3 { m.flaeche(th, r(q.x + q.b - 39.2 - 30. * i as f32, q.y + q.h - 42.4, 20., 20.), 10., f); }
            let lauf = ((self.nun / 1.3).fract() as f32 * 2. - 1.) * q.b + q.b / 2.;
            m.fuell(th, q, 28., Fuellung::Schimmer(t.p(q.x + lauf, 0.).0, q.b * 0.2, self.ton.w(0xffffff, 0.65, 0xffffff, 0.09)));
        }
    }

    /// Bewegt Teil i eines neuen Schritts kurz nacheinander herein, aus der Richtung, in die es weitergeht
    fn herein(&self, i: usize) -> T {
        if self.richtung == 0. || self.ruhig { return FEST; }
        let t = ((self.nun - self.schritt_seit) as f32 - i.min(12) as f32 * 0.028) / 0.34;
        if t >= 1. { return FEST; }
        self.wach.set(true);
        let e = AUS.bei(t);
        FEST.schieb(self.richtung * 40. * (1. - e), 0.).matt(e)
    }
    fn bau_malen(&mut self, m: &mut Maler) {
        let (zeilen, st, _) = self.bau_kopf();
        let (mut y, h) = (112. - self.roll, (st.px * 1.08).round());
        let t = self.herein(0);
        for z in &zeilen { self.text(m, t, z, st, self.b / 2. + st.eng * st.px / 2., y, h, 0.5, self.ton.tinte); y += h; }
        let status = self.bau_status.clone().unwrap_or(SCHRITTE[self.schritt].2.into());
        let status = self.schrift.borrow_mut().kuerzen(&status, stil(16., 400., 0.), self.b - 48.);
        let t = self.herein(1);
        self.text(m, t, &status, stil(16., 400., 0.), self.b / 2., y + 9.6, 24., 0.5, self.ton.leise);
        if self.schritt == 4 { return self.finale_malen(m); }
        let (x, _, n, b) = self.raster(208.);
        let wahl = self.bau.as_ref().unwrap().wahl[self.schritt].clone();
        let form = FORMEN[self.schritt];
        for (i, id) in self.teile().into_iter().enumerate() {
            let q = r(x + (i % n) as f32 * (b + LUECKE), y + 65.6 + (i / n) as f32 * (224. + LUECKE), b, 224.);
            let z = Ziel::Teil(id.clone());
            if q.y > self.h || q.y + q.h < 0. { m.ziel(FEST, q, z, true); continue; }
            let k = self.karte_regen(&format!("t{id}"), q, &[z.clone()], wahl.as_ref() == Some(&id), true);
            let (mx, my) = q.mitte();
            let t = self.herein(i + 2).um(mx, my, k.druck.wert(self.nun));
            self.karte_grund(m, t, q, 28., &k, self.ton.karte);
            let bild = if form == "warten" { self.lade_bild(&id, true) } else { self.bildref(&id, form).map(|b| (b, (0, 1))) };
            if let Some((b, teil)) = bild { m.bild(t.um(mx, q.y + 101.6, k.bild.wert(self.nun)), &b, teil, mx, q.y + 101.6, 80., 0., false); }
            let name = self.designs[&id].teile[form].clone();
            let name = self.schrift.borrow_mut().kuerzen(&name, NAME, b - 48.);
            self.text(m, t, &name, NAME, q.x + 24., q.y + 181.6, 20.8, 0., misch(self.ton.tinte, self.ton.grund, k.text.wert(self.nun)));
            m.ziel(t, q, z, true);
        }
    }
    /// Am Ende liegt das ganze Pack auf dem Tisch. Was man nicht einzeln wählt, kommt vom Pfeil.
    fn finale_malen(&mut self, m: &mut Maler) {
        let Some(b) = &self.bau else { return };
        let wahl = b.wahl.clone();
        if wahl.iter().any(|w| w.is_none()) { return; }
        let wahl = wahl.map(|w| w.unwrap());
        let (x, oben, breite, n, kb, schmal) = self.finale_raster();
        let oben = oben - self.roll;
        let da: Vec<usize> = (0..12).filter(|i| self.bilder.contains_key(&(wahl[FINALE[*i].2].clone(), FINALE[*i].3.to_string()))).collect(); // eigene Bilder haben nicht jede Form
        for (platz, &i) in da.iter().enumerate() {
            let (name, _, teil, form) = FINALE[i];
            let q = r(x + (platz % n) as f32 * (kb + 14.4), oben + (platz / n) as f32 * 161.4, kb, 147.);
            let z = Ziel::Final(i);
            let k = self.karte_regen(&format!("f{i}"), q, &[z.clone()], false, false);
            let t = self.herein(platz + 2);
            self.karte_grund(m, t, q, 22., &k, self.ton.karte);
            let (mx, my) = (q.x + kb / 2., q.y + 63.8);
            let tb = t.um(mx, my, k.bild.wert(self.nun));
            let bild = if form == "warten" { self.lade_bild(&wahl[3], true) } else { self.bildref(&wahl[teil], form).map(|b| (b, (0, 1))) };
            if let Some((b, s)) = bild { m.bild(tb, &b, s, mx, my, 52., if name == "Höhe ändern" { 90. } else { 0. }, false); }
            if i == 4 { if let Some((b, s)) = self.lade_bild(&wahl[3], true) { m.bild(tb, &b, s, mx + 23., my + 19., 26., 0., false); } }
            self.text(m, t, name, KLEIN13, mx, q.y + 111.5, 19.5, 0.5, self.ton.w(0x56565b, 1., 0xc0c0c6, 1.));
            m.ziel(t, q, z, true);
        }
        let hoch = da.len().div_ceil(n) as f32 * 161.4 - 14.4;
        let pb = self.palette_b();
        let (px, py) = if schmal { ((self.b - pb) / 2., oben + hoch + 40.) } else { (x + breite + 40., oben + (hoch - Self::PALETTE_H) / 2.) };
        let t = self.herein(14);
        self.palette_malen(m, t, px, py.round(), true);
    }
    /// Zwölf Farbfelder und zwei Regler
    fn palette_malen(&mut self, m: &mut Maler, t: T, x: f32, y: f32, pack: bool) {
        let (b, nun) = (self.palette_b(), self.nun);
        let spalte = (b - 56.) / 6.;
        for i in 0..12 {
            let (cx, cy) = (x + spalte / 2. + (i % 6) as f32 * (spalte + 11.2), y + 17. + (i / 6) as f32 * 45.2);
            let z = Ziel::Tupfer(pack, i);
            let (drin, druckt) = (self.unter.as_ref() == Some(&z), self.druck.as_ref() == Some(&z));
            let ms = self.ms(260.);
            let p = if pack { &mut self.packpalette } else { &mut self.palette };
            p.gross[i].zu(nun, if druckt { 0.9 } else if drin { 1.1 } else { 1. }, ms, SCHUB);
            let (g, ring) = (p.gross[i], p.ring[i]);
            let (g, ring) = (self.w(&g), self.w(&ring));
            let ti = t.um(cx, cy, g);
            m.flaeche(ti, R::um(cx, cy, 34., 34.), 17., hex(FARBEN[i].1));
            m.ring(ti, R::um(cx, cy, 34., 34.), 17., 1., self.ton.w(0, 0.14, 0xffffff, 0.22));
            if ring > 0. { let d = 44. * (0.8 + 0.2 * ring); m.ring(ti.matt(ring), R::um(cx, cy, d, d), d / 2., 2., self.ton.tinte); }
            m.ziel(t, R::um(cx, cy, 40., 40.), z, true);
        }
        let p = if pack { &self.packpalette } else { &self.palette };
        let (hsl, f) = (p.hsl, p.farbe.f);
        let rgb = |c: [f32; 3]| [c[0], c[1], c[2], 1.];
        let bunt: Vec<(f32, F)> = [0xff3333, 0xffcc00, 0x33cc33, 0x00cccc, 0x3366ff, 0xcc33ff, 0xff3333].iter().enumerate().map(|(i, c)| (i as f32 / 6., hex(*c))).collect();
        let hell = vec![(0., hex(0)), (0.5, rgb(von_hsl([hsl[0], hsl[1], 0.5]))), (1., hex(0xffffff))];
        for (i, (name, bahn, wert)) in [("Farbton", bunt, hsl[0] / 359.), ("Helligkeit", hell, hsl[2])].into_iter().enumerate() {
            let y = y + 96.8 + i as f32 * 66.3;
            self.text(m, t, name, stil(13., 550., 0.), x, y, 19.5, 0., self.ton.leise);
            let q = r(x, y + 26.7, b, 22.);
            m.fuell(t, q, 11., Fuellung::Verlauf(bahn));
            m.ring(t, q, 11., 1., self.ton.w(0, 0.1, 0xffffff, 0.14));
            let ms = self.ms(200.);
            let zieht = self.regler == Some((pack, i));
            let p = if pack { &mut self.packpalette } else { &mut self.palette };
            p.knauf[i].zu(nun, if zieht { 1.15 } else { 1. }, ms, AUS);
            let g = p.knauf[i];
            let g = 28. * self.w(&g);
            let (kx, ky) = (x + 14. + (b - 28.) * wert.clamp(0., 1.), q.y + 11.);
            m.schatten(t, r(kx - g / 2., ky - g / 2. + 1., g, g), g / 2., 6., [0., 0., 0., 0.35]);
            m.flaeche(t, R::um(kx, ky, g, g), g / 2., hex(0xffffff));
            m.flaeche(t, R::um(kx, ky, g - 8., g - 8.), g / 2., [f[0], f[1], f[2], 1.]);
            m.ziel(t, r(x, q.y - 3., b, 28.), Ziel::Regler(pack, i), true);
        }
    }

    /// Schalter: Der Cursor hellt sich auf Dunklem auf und wird auf Hellem dunkel. Das macht der Zusatz in glas/.
    fn auto_malen(&mut self, m: &mut Maler, t: T, q: R) {
        let (nun, ms) = (self.nun, self.ms(220.));
        self.stoffe.schalter.zu(nun, self.stoffe.auto as u8 as f32, ms, SANFT);
        let an = self.w(&self.stoffe.schalter);
        let hin = self.unter == Some(Ziel::Auto);
        self.text(m, t, "Passt sich dem Hintergrund an", stil(13., 550., 0.), q.x, q.y + 3.5, 19.5, 0., if hin { self.ton.tinte } else { self.ton.leise });
        let s = r(q.x + q.b - 42., q.y + 1., 42., 24.);
        m.flaeche(t, s, 12., misch(self.ton.w(0, 0.14, 0xffffff, 0.18), self.ton.tinte, an));
        let (kx, ky) = (s.x + 12. + 18. * an, s.y + 12.);
        m.schatten(t, r(kx - 10., ky - 9., 20., 20.), 10., 5., [0., 0., 0., 0.3]);
        m.flaeche(t, R::um(kx, ky, 20., 20.), 10., misch(hex(0xffffff), self.ton.grund, an));
        m.ziel(t, r(q.x, q.y - 4., q.b, 34.), Ziel::Auto, true);
    }
    fn tupfen(&self, m: &mut Maler, t: T, cx: f32, cy: f32, f: Farbe) {
        let f = f.f;
        m.flaeche(t, R::um(cx, cy, 22., 22.), 11., self.ton.w(0, 0.15, 0xffffff, 0.25));
        m.flaeche(t, R::um(cx, cy, 20., 20.), 10., [f[3], f[4], f[5], 1.]);
        m.flaeche(t, R::um(cx, cy, 16., 16.), 8., [f[0], f[1], f[2], 1.]);
    }
    fn fenster_malen(&mut self, m: &mut Maler) {
        let q = r(self.b - 116., 14., 102., 38.);
        m.flaeche(FEST, q, 19., self.ton.w(0xf0f0f2, 0.9, 0x242427, 0.9));
        let nun = self.nun;
        let an = match self.unter { Some(Ziel::Fenster(i)) => Some(i), _ => None };
        let f = if self.ruhig { 0. } else { 1. };
        if let Some(i) = an {
            let x = 4. + 32. * i as f32;
            if self.fenster_da.wert(nun) < 0.1 { self.fenster_x = Ueb::neu(x); } else { self.fenster_x.zu(nun, x, 320. * f, SCHUB); }
        }
        // Kreis hinter den Knöpfen: wächst weich auf und löst sich langsam wieder auf
        self.fenster_da.zu(nun, an.is_some() as u8 as f32, if an.is_some() { 240. } else { 420. } * f, SANFT);
        self.fenster_s.zu(nun, if an.is_some() { 1. } else { 0.5 }, if an.is_some() { 380. } else { 420. } * f, AUS);
        let (x, a, s) = (self.w(&self.fenster_x), self.w(&self.fenster_da), self.w(&self.fenster_s));
        if a > 0. { m.flaeche(FEST.matt(a), R::um(q.x + x + 15., q.y + 19., 30. * s, 30. * s), 15. * s, self.ton.w(0xffffff, 1., 0x48484c, 1.)); }
        for i in 0..3usize {
            self.fenster_f[i].zu(nun, (an == Some(i)) as u8 as f32, 260. * f, SANFT);
            let (cx, cy) = (q.x + 19. + 32. * i as f32, q.y + 19.);
            let druckt = self.druck == Some(Ziel::Fenster(i));
            let d = self.knopf_druck.entry(i as u8).or_insert(Ueb::neu(1.));
            d.zu(nun, if druckt { 0.92 } else { 1. }, 120. * f, AUS);
            let d = *d;
            let t = FEST.um(cx, cy, self.w(&d));
            let c = misch(self.ton.leise, self.ton.tinte, self.w(&self.fenster_f[i]));
            match i {
                0 => m.strich(t, &[(cx - 4.1, cy), (cx + 4.1, cy)], 1.45, c),
                1 => m.ring(t, R::um(cx, cy, 9.6, 9.6), 3., 1.45, c),
                _ => for p in [[(cx - 3.5, cy - 3.5), (cx + 3.5, cy + 3.5)], [(cx + 3.5, cy - 3.5), (cx - 3.5, cy + 3.5)]] { m.strich(t, &p, 1.45, c); },
            }
            m.ziel(FEST, R::um(cx, cy, 32., 38.), Ziel::Fenster(i), true);
        }
    }
    /// Schalter für hell und dunkel: Der Mond wird zur Sonne und zurück.
    fn licht_malen(&mut self, m: &mut Maler) {
        let (cx, cy) = (self.b - 143., 33.);
        let (an, druckt) = (self.unter == Some(Ziel::Licht), self.druck == Some(Ziel::Licht));
        let (a, b) = (self.ms(260.), self.ms(120.));
        self.licht_f.zu(self.nun, an as u8 as f32, a, SANFT);
        let d = self.knopf_druck.entry(10).or_insert(Ueb::neu(1.));
        d.zu(self.nun, if druckt { 0.92 } else { 1. }, b, AUS);
        let d = *d;
        let t = FEST.um(cx, cy, self.w(&d));
        let (nacht, f) = (self.ton.dunkel, self.w(&self.licht_f));
        // Deckend, weil der Ausschnitt im Mond dieselbe Farbe braucht
        let grund = misch(self.ton.w(0xf1f1f3, 1., 0x242427, 1.), self.ton.w(0xe6e6ea, 1., 0x343438, 1.), f);
        let c = misch(self.ton.leise, self.ton.tinte, f);
        m.flaeche(t, R::um(cx, cy, 38., 38.), 19., grund);
        let g = 7.6 + 5.4 * nacht;
        m.flaeche(t, R::um(cx, cy, g, g), g / 2., c);
        m.flaeche(t.matt((nacht * 3.).min(1.)), R::um(cx + 12. - 8.4 * nacht, cy - 11. + 8. * nacht, 10.6, 10.6), 5.3, grund);
        let s = 1. - nacht;
        for i in 0..8 {
            let (y, x) = (i as f32 * 45. + 90. * nacht).to_radians().sin_cos();
            m.strich(t.matt(s), &[(cx + x * 6.6, cy + y * 6.6), (cx + x * (6.6 + 2.2 * s), cy + y * (6.6 + 2.2 * s))], 1.45, c);
        }
        m.ziel(FEST, R::um(cx, cy, 38., 38.), Ziel::Licht, true);
    }
    /// Der Knopf „Farbe“ wandert unter die Fensterknöpfe und wächst dabei selbst zur Palette.
    fn klappe_malen(&mut self, m: &mut Maler) {
        let k = &self.klappe;
        let (oben, rechts, mass, schild, inhalt) = (self.w(&k.oben), self.w(&k.rechts), self.w(&k.mass), self.w(&k.schild), self.w(&k.inhalt));
        let druckt = !k.offen && self.druck == Some(Ziel::Farbknopf);
        let d = self.knopf_druck.entry(9).or_insert(Ueb::neu(1.));
        d.zu(self.nun, if druckt { 0.96 } else { 1. }, if self.ruhig { 0. } else { 140. }, AUS);
        let d = *d;
        let (pb, ph) = (self.palette_b() + 35.2, Self::PALETTE_H + Self::AUTO_H + 35.2);
        let (b, h) = (92. + (pb - 92.) * mass, 38. + (ph - 38.) * mass);
        let q = r(self.b - (170. - 156. * rechts) - b, 14. + 48. * oben, b, h);
        let rund = 19. + 7. * mass;
        let (mx, my) = q.mitte();
        let t = FEST.um(mx, my, self.w(&d));
        let f = misch(self.ton.w(0xf0f0f2, 0.9, 0x242427, 0.9), self.ton.w(0xffffff, 0.78, 0x2c2c30, 0.78), mass);
        if mass > 0. || self.klappe.offen {
            m.schatten(t, r(q.x, q.y + 14. * mass, q.b, q.h), rund, 4. + 40. * mass, [0., 0., 0., 0.24 * mass]);
            m.liste.push(Ding::Glas { r: t.r(q), rund, weich: 24., kraft: 1.8, f, linse: false, a: 1. });
            m.ring(t, q, rund, 1., mit(self.ton.w(0, 0.06, 0xffffff, 0.08), mass));
            m.ziel(t, q, Ziel::Farben, true);
        } else { m.flaeche(t, q, 19., f); }
        let (sx, sy) = (q.x + q.b - 92., q.y);
        self.tupfen(m, t.matt(schild), sx + 23., sy + 19., self.farbe_von(false));
        self.text(m, t.matt(schild), "Farbe", stil(14., 550., 0.), sx + 41., sy + 8.5, 21., 0., self.ton.tinte);
        if inhalt > 0. || self.klappe.offen {
            let anfang = m.liste.len();
            let ti = t.um(q.x + q.b, q.y, 0.6 + 0.4 * mass).matt(inhalt);
            self.palette_malen(m, ti, q.x + q.b - pb + 17.6, q.y + 17.6, false);
            self.auto_malen(m, ti, r(q.x + q.b - pb + 17.6, q.y + 17.6 + Self::PALETTE_H + Self::AUTO_H - 26., pb - 35.2, 26.));
            // Was noch nicht ins wachsende Feld passt, bleibt weg: weich ausblenden statt hart abschneiden.
            let innen = q.groesser(-2.);
            let mut i = anfang;
            while i < m.liste.len() { let k = m.liste[i].kasten(); if (k.x0 as f32) < innen.x - 1. || (k.y1 as f32) > innen.y + innen.h + 1. { m.liste.remove(i); } else { i += 1; } }
            if !self.klappe.offen { m.treffer.retain(|t| !matches!(t.z, Ziel::Auto | Ziel::Tupfer(false, _) | Ziel::Regler(false, _))); }
        }
        if mass > 0. { self.stoffe_malen(m, q, mass, inhalt); }
        if !self.klappe.offen { m.ziel(FEST, r(self.b - 262., 14., 92., 38.), Ziel::Farbknopf, true); }
    }
    /// Liquid Glass und Blur: zwei einzelne Pillen links neben der Farbwahl q, zusammen so hoch wie sie. In schmalen Fenstern liegen sie darunter.
    fn stoffe_malen(&mut self, m: &mut Maler, q: R, mass: f32, inhalt: f32) {
        const LUFT: f32 = 10.;
        let (nun, offen) = (self.nun, self.klappe.offen);
        let (weite, innen, e) = (self.w(&self.stoffe.weite), self.w(&self.stoffe.innen), self.stoffe.welche);
        let quer = self.b < 660.;
        let zu = |a: f32, b: f32| a + (b - a) * weite;
        // Die offene Pille wächst, die andere gibt ihr den Platz.
        let lang = if quer { q.b } else { q.h };
        let halb = (lang - LUFT) / 2.;
        let gross = zu(halb, lang);
        let rest = lang - gross;
        let teil = |i: usize| {
            let (l, von) = if i == e { (gross, if e == 0 { 0. } else { lang - gross }) } else { let l = (rest - LUFT).max(0.); (l, if e == 0 { lang - l } else { 0. }) };
            if quer { r(q.x + von, q.y + q.h + LUFT, l, zu(112., 247.2) * mass) } else { let b = zu(60., 264.) * mass; r(q.x - LUFT - b, q.y + von, b, l) }
        };
        for i in [1 - e, e] {
            let p = teil(i);
            if p.b < 2. || p.h < 2. { continue; }
            let (stoff, name, _) = STOFFE[i];
            let an = self.farbe.stoff == stoff;
            let drin = matches!(self.unter, Some(Ziel::Stoff(j) | Ziel::StoffKnopf(j)) if j == i) || matches!(self.fokus, Some(Ziel::Stoff(j) | Ziel::StoffKnopf(j)) if j == i);
            let druckt = self.druck == Some(Ziel::Stoff(i));
            let (a, b, c) = (self.ms(220.), self.ms(320.), self.ms(140.));
            let s = &mut self.stoffe;
            s.da[i].zu(nun, drin as u8 as f32, a, SANFT); s.wahl[i].zu(nun, an as u8 as f32, b, SANFT);
            s.druck[i].zu(nun, if druckt { 0.97 } else { 1. }, c, AUS); s.knopf[i].zu(nun, (drin || an) as u8 as f32, a, SANFT);
            let (da, wahl, druck, knopf) = (s.da[i], s.wahl[i], s.druck[i], s.knopf[i]);
            let (da, wahl, druck, knopf) = (self.w(&da), self.w(&wahl), self.w(&druck), self.w(&knopf));
            let t = FEST.um(p.mitte().0, p.mitte().1, druck);
            let rund = 26f32.min(p.b.min(p.h) / 2.);
            let deckt = mass.min((p.b.min(p.h) / 40.).min(1.));
            m.schatten(t, r(p.x, p.y + 14., p.b, p.h), rund, 44., [0., 0., 0., 0.24 * deckt]);
            m.liste.push(Ding::Glas { r: t.r(p), rund, weich: 24., kraft: 1.8, f: self.ton.w(0xffffff, 0.78, 0x2c2c30, 0.78), linse: false, a: deckt });
            m.ring(t, p, rund, 1., mit(self.ton.w(0, 0.06, 0xffffff, 0.08), deckt));
            let auf = if i == e { weite } else { 0. };
            let voll = wahl * (1. - auf);
            m.flaeche(t.matt(da * 0.6 * (1. - auf) * (1. - wahl) * deckt), p, rund, self.ton.w(0, 0.07, 0xffffff, 0.1));
            m.flaeche(t.matt(voll * deckt), p, rund, self.ton.tinte);
            let anfang = m.liste.len();
            if offen { m.ziel(t, p, if self.stoffe.offen.is_some() { Ziel::StoffFeld } else { Ziel::Stoff(i) }, true); }
            // Die Pille selbst: ein Stück Text, darauf der Cursor aus diesem Stoff
            let (mx, my) = p.mitte();
            let ti = t.matt(inhalt * (1. - auf * 2.5).max(0.) * if i == e { 1. } else { (1. - weite * 2.).max(0.) });
            let tinte = misch(self.ton.tinte, self.ton.grund, voll);
            for (k, l) in [22., 38., 28.].into_iter().enumerate() { m.flaeche(ti, r(mx - 19., my - 42. + 11. * k as f32, l, 4.), 2.5, mit(tinte, 0.28)); }
            let id = Some(&self.stand.id).filter(|id| self.bilder.contains_key(&(id.to_string(), "pfeil".into()))).or(self.galerie.iter().find_map(|e| e.id.as_ref()));
            if let Some((mut b, id)) = id.and_then(|id| Some((self.bildref(id, "pfeil")?, id))) {
                b.farbe = self.farbe_fuer(id, self.durchsichtig(self.farbe.aus(stoff)));
                m.bild(ti, &b, (0, 1), mx, my - 27., 36., 0., true);
            }
            self.text(m, ti, if i == 0 { "Glas" } else { name }, stil(13., 550., 0.), mx, my - 1., 19.5, 0.5, tinte);
            // Der Knopf für die Einstellungen ist der Fuß der Pille, immer zu sehen
            let (kx, ky) = (mx, p.y + p.h - 21.);
            let kb = 44f32.min(p.b - 16.);
            let tk = ti.matt(0.6 + 0.4 * knopf);
            let hin = self.unter == Some(Ziel::StoffKnopf(i)) || self.fokus == Some(Ziel::StoffKnopf(i));
            m.flaeche(tk, R::um(kx, ky, kb, 26.), 13., mit(tinte, if hin { 0.22 } else { 0.1 }));
            for (y, x) in [(-3.2, 2.2), (3.2, -2.2)] {
                m.strich(tk, &[(kx - 5.5, ky + y), (kx + 5.5, ky + y)], 1.4, tinte);
                m.flaeche(tk, R::um(kx + x, ky + y, 5., 5.), 2.5, tinte);
            }
            if offen && self.stoffe.offen.is_none() { m.ziel(t, R::um(kx, ky, kb + 8., 34.), Ziel::StoffKnopf(i), true); }
            if i == e && innen > 0. { self.stoffregler_malen(m, t.matt(innen), p, i); }
            let drinnen = p.groesser(1.);
            let mut k = anfang;
            while k < m.liste.len() { let d = m.liste[k].kasten(); if (d.x0 as f32) < drinnen.x - 1. || (d.y0 as f32) < drinnen.y - 1. || d.y1 as f32 > drinnen.y + drinnen.h + 1. || d.x1 as f32 > drinnen.x + drinnen.b + 1. { m.liste.remove(k); } else { k += 1; } }
        }
    }
    fn stoffregler_malen(&mut self, m: &mut Maler, t: T, p: R, i: usize) {
        let (nun, offen) = (self.nun, self.stoffe.offen.is_some());
        let (_, name, was) = STOFFE[i];
        let (x, b) = (p.x + 17.6, p.b - 35.2);
        self.text(m, t, name, stil(15., 600., 0.), x, p.y + 15., 24., 0., self.ton.tinte);
        // Zurück zur Pille
        let (kx, ky) = (p.x + p.b - 27., p.y + 27.);
        let hin = self.unter == Some(Ziel::StoffZu) || self.fokus == Some(Ziel::StoffZu);
        m.flaeche(t, R::um(kx, ky, 26., 26.), 13., mit(self.ton.tinte, if hin { 0.2 } else { 0.1 }));
        m.strich(t, &[(kx - 4.6, ky + 0.2), (kx - 1.4, ky + 3.4), (kx + 4.8, ky - 3.4)], 1.6, self.ton.tinte);
        if offen { m.ziel(t, R::um(kx, ky, 34., 34.), Ziel::StoffZu, true); }
        for (j, was) in was.into_iter().enumerate() {
            let y = p.y + 49. + 47. * j as f32;
            let wert = self.stoffe.regler[i][j];
            self.text(m, t, was, stil(13., 550., 0.), x, y, 18., 0., self.ton.leise);
            self.text(m, t, &format!("{:.0} %", wert * 100.), stil(13., 550., 0.), x + b, y, 18., 1., self.ton.tinte);
            let ms = self.ms(200.);
            let zieht = self.stoffe.zieht == Some((i, j));
            self.stoffe.knauf[j].zu(nun, if zieht { 1.15 } else { 1. }, ms, AUS);
            let g = 20. * self.w(&self.stoffe.knauf[j]);
            let (kx, ky) = (x + 10. + (b - 20.) * wert, y + 30.);
            m.flaeche(t, r(x, ky - 3., b, 6.), 3., self.ton.w(0, 0.12, 0xffffff, 0.16));
            m.flaeche(t, r(x, ky - 3., kx - x, 6.), 3., self.ton.tinte);
            m.schatten(t, r(kx - g / 2., ky - g / 2. + 1., g, g), g / 2., 6., [0., 0., 0., 0.35]);
            m.flaeche(t, R::um(kx, ky, g, g), g / 2., hex(0xffffff));
            if offen { m.ziel(t, r(x, ky - 14., b, 28.), Ziel::StoffRegler(i, j), true); }
        }
    }
    /// Hier probiert man ein Design an einem Link, einem Text und beim Laden aus, bevor man es nimmt.
    fn umbruch(&self, t: &str, s: Stil, breite: f32) -> Vec<String> {
        let mut aus = vec![String::new()];
        for w in t.split(' ') {
            let z = aus.last_mut().unwrap();
            let neu = if z.is_empty() { w.to_string() } else { format!("{z} {w}") };
            if z.is_empty() || self.breite(&neu, s) <= breite { *z = neu } else { aus.push(w.into()) }
        }
        aus
    }
    fn hinweis_malen(&mut self, m: &mut Maler) {
        let Some(h) = &self.hinweis else { return };
        let (da, offen, laeuft) = (self.w(&h.da), h.offen, h.laeuft);
        if !offen && da <= 0. { self.hinweis = None; return; }
        const OHNE: &str = "Alles andere in Curz geht auch ohne. Mit Glas ist der Cursor dann nur durchscheinend und bricht den Hintergrund nicht.";
        const ABMELDEN: &str = "Einmal vom PC ab- und wieder anmelden.";
        let (titel, satz, schritte, fuss, los, ohne): (_, _, &[&str], _, _, _) = match self.glas {
            _ if laeuft => ("Mach im Terminal weiter", "Dort läuft jetzt die Einrichtung.", &["Dein Passwort eingeben, falls es gefragt wird.", "Warten, bis „Fertig“ da steht.", ABMELDEN], "Kein Terminal aufgegangen? Starte im Curz-Ordner selbst: glas/einrichten.sh", None, "Weiter zu Curz"),
            Glas::GehtNicht => ("Liquid Glass geht hier nicht", "Liquid Glass und Blur brauchen einen Zusatz für KDE. Den gibt es bisher nur für das normale Fedora mit KDE Plasma.", &[], OHNE, None, "Ohne Glas starten"),
            Glas::Ruht => ("Das Glas läuft gerade nicht", "Liquid Glass und Blur sind eingerichtet, aber KDE hat den Zusatz nicht geladen.", &["Gerade erst eingerichtet? Dann einmal vom PC ab- und wieder anmelden.", "Nach einem KDE-Update musst du es neu einrichten."], OHNE, Some("Neu einrichten"), "Ohne Glas starten"),
            _ => ("Erst das Glas einrichten", "Liquid Glass und Blur brauchen einen Zusatz für KDE. Den richtest du einmal ein:", &["Unten auf „Jetzt einrichten“ klicken.", "Im Terminal dein Passwort eingeben. Es lädt, was fehlt, und dauert ein paar Minuten.", ABMELDEN], OHNE, Some("Jetzt einrichten"), "Ohne Glas starten"),
        };
        let (gross, normal) = (stil(32., 700., -0.025), stil(17., 450., 0.));
        let b = (self.b - 32.).min(600.);
        let innen = b - 72.;
        let titel = self.umbruch(titel, gross, innen);
        let satz = self.umbruch(satz, normal, innen);
        let schritte: Vec<_> = schritte.iter().map(|s| self.umbruch(s, normal, innen - 48.)).collect();
        let fuss = self.umbruch(fuss, KLEIN14, innen);
        let knopf = |s: &str| self.breite(s, KNOPF) + 48.;
        // Nebeneinander, wenn beide passen, sonst untereinander
        let neben = los.is_none_or(|l| knopf(l) + knopf(ohne) + 12. <= innen);
        let hoch = 36. + titel.len() as f32 * 40. + 12. + satz.len() as f32 * 25. + schritte.iter().map(|s| 14. + (s.len() as f32 * 25.).max(32.)).sum::<f32>() + 20. + fuss.len() as f32 * 21. + 24. + if neben { 48. } else { 106. } + 32.;
        // In schmalen Fenstern lägen sonst die Fensterknöpfe darauf.
        let frei = if self.b < 1000. { 52. } else { 0. };
        let my = (self.h + frei) / 2.;
        let q = R::um(self.b / 2., my, b, hoch);
        let (tinte, leise) = (self.ton.tinte, self.ton.leise);
        m.flaeche(FEST.matt(da), r(0., 0., self.b, self.h), 0., self.ton.w(0, 0.45, 0, 0.75));
        // In sehr niedrigen Fenstern wird alles kleiner, statt herauszuragen.
        let t = FEST.um(self.b / 2., my, (0.92 + 0.08 * da) * ((self.h - 24. - frei) / hoch).min(1.)).matt(da);
        m.schatten(t, r(q.x, q.y + 16., q.b, q.h), 34., 56., [0., 0., 0., 0.3]);
        m.flaeche(t, q, 34., self.ton.w(0xffffff, 1., 0x1c1c1f, 1.));
        m.ring(t, q, 34., 1., self.ton.w(0, 0.06, 0xffffff, 0.1));
        if offen { m.ziel(FEST, r(0., 0., self.b, self.h), Ziel::HinweisGrund, true); }
        let (x, mut y) = (q.x + 36., q.y + 36.);
        for z in &titel { self.text(m, t, z, gross, x, y, 40., 0., tinte); y += 40.; }
        y += 12.;
        for z in &satz { self.text(m, t, z, normal, x, y, 25., 0., leise); y += 25.; }
        for (i, s) in schritte.iter().enumerate() {
            y += 14.;
            m.flaeche(t, r(x, y, 32., 32.), 16., tinte);
            self.text(m, t, &(i + 1).to_string(), KNOPF, x + 16., y + 4.75, 22.5, 0.5, self.ton.grund);
            let oben = if s.len() == 1 { 3.5 } else { 0. };
            for (j, z) in s.iter().enumerate() { self.text(m, t, z, normal, x + 48., y + oben + j as f32 * 25., 25., 0., tinte); }
            y += (s.len() as f32 * 25.).max(32.);
        }
        y += 20.;
        for z in &fuss { self.text(m, t, z, KLEIN14, x, y, 21., 0., leise); y += 21.; }
        y += 24.;
        let rechts = q.x + q.b - 36.;
        let mut knoepfe = vec![];
        if let Some(l) = los { let b = if neben { knopf(l) } else { innen }; knoepfe.push((l, Ziel::HinweisLos, r(rechts - b, y, b, 48.), true)); }
        let b = if neben { knopf(ohne) } else { innen };
        knoepfe.push((ohne, Ziel::HinweisOhne, if los.is_some() { r(x, if neben { y } else { y + 58. }, b, 48.) } else { r(rechts - b, y, b, 48.) }, los.is_none()));
        for (s, z, p, voll) in knoepfe {
            let drauf = self.unter == Some(z.clone());
            m.flaeche(t, p, 24., if voll { mit(tinte, if drauf { 0.85 } else { 1. }) } else { mit(tinte, if drauf { 0.15 } else { 0.08 }) });
            self.text(m, t, s, KNOPF, p.mitte().0, p.y + 12.75, 22.5, 0.5, if voll { self.ton.grund } else { tinte });
            if offen { m.ziel(t, p, z, true); }
        }
    }
    fn test_malen(&mut self, m: &mut Maler) {
        let Some(te) = &self.test else { return };
        let (da, von, offen) = (self.w(&te.da), te.von, te.offen);
        let Some(d) = self.designs.get(&te.id).cloned().filter(|_| offen || da > 0.) else { self.test = None; return };
        let (q, feld) = self.test_r();
        m.flaeche(FEST.matt(da), r(0., 0., self.b, self.h), 0., self.ton.w(0, 0.28, 0, 0.6));
        let t = FEST.um(von.0, von.1, 0.86 + 0.14 * da).matt(da);
        m.schatten(t, r(q.x, q.y + 16., q.b, q.h), 30., 56., [0., 0., 0., 0.3]);
        m.flaeche(t, q, 30., self.ton.w(0xffffff, 1., 0x1c1c1f, 1.));
        m.ring(t, q, 30., 1., self.ton.w(0, 0.06, 0xffffff, 0.1));
        if offen { m.ziel(FEST, r(0., 0., self.b, self.h), Ziel::TestAus, true); m.ziel(t, q, Ziel::TestGrund, true); }
        let (tinte, leise) = (self.ton.tinte, self.ton.leise);
        let name = {
            let mit = self.test.as_ref().and_then(|t| self.designs.get(t.mix.mit.as_ref()?)).map(|m| format!("{} × {}", d.name, m.name));
            self.schrift.borrow_mut().kuerzen(&mit.unwrap_or(d.name.clone()), stil(24., 650., -0.02), q.b - 110.)
        };
        self.text(m, t, &name, stil(24., 650., -0.02), q.x + 24., q.y + 20., 32., 0., tinte);
        let satz = self.schrift.borrow_mut().kuerzen("Fahr über die Felder und probier ihn aus.", stil(15., 400., 0.), q.b - 48.);
        self.text(m, t, &satz, stil(15., 400., 0.), q.x + 24., q.y + 55., 22., 0., leise);
        let (nun, ms) = (self.nun, self.ms(180.));
        let unter = self.unter.clone();
        let te = self.test.as_mut().unwrap();
        te.licht[0].zu(nun, (unter == Some(Ziel::TestZu)) as u8 as f32, ms, SANFT);
        te.licht[1].zu(nun, (unter == Some(Ziel::TestFeld(0))) as u8 as f32, ms, SANFT);
        // Der Balken läuft, solange die Maus auf dem Feld ist, und läuft danach wieder leer.
        let laedt = unter == Some(Ziel::TestFeld(2));
        if laedt { te.balken += self.dt / 2.6; if te.balken > 1.3 { te.balken = 0.; } } else { te.balken = te.balken.min(1.) * (-self.dt * 9.).exp(); if te.balken < 0.004 { te.balken = 0.; } }
        if laedt || te.balken > 0. { self.wach.set(true); }
        let (klicks, text, balken, licht) = (te.klicks, te.text, te.balken.min(1.), te.licht);
        let (zu, link) = (self.w(&licht[0]), self.w(&licht[1]));
        let c = R::um(q.x + q.b - 38., q.y + 38., 36., 36.);
        let (cx, cy) = c.mitte();
        m.flaeche(t, c, 18., mit(tinte, 0.06 + 0.08 * zu));
        for p in [[(cx - 4., cy - 4.), (cx + 4., cy + 4.)], [(cx + 4., cy - 4.), (cx - 4., cy + 4.)]] { m.strich(t, &p, 1.6, misch(leise, tinte, zu)); }
        if offen { m.ziel(t, c, Ziel::TestZu, true); }
        // Ohne Platz für beides blenden die Felder aus, während das Mischen kommt.
        let (mda, mauf) = { let te = self.test.as_ref().unwrap(); (self.w(&te.mix.da), te.mix.offen) };
        let beide = self.mix_mass().3;
        let (ganz, offen_ganz) = (t, offen);
        let (t, offen) = if beide { (t, offen) } else { (t.matt(1. - mda), offen && !mauf) };
        let anfang = m.liste.len();
        for (f, name) in feld.iter().zip(["Link", "Text", "Laden"]) {
            m.flaeche(t, *f, 20., self.ton.w(0xf5f5f7, 1., 0x2a2a2e, 1.));
            self.text(m, t, name, KLEIN13, f.mitte().0, f.y + f.h - 30., 20., 0.5, leise);
        }
        // Link
        let (x, y) = feld[0].mitte();
        let s = match klicks { 0 => "Klick mich an".to_string(), 1 => "Einmal geklickt".into(), n => format!("{n} Mal geklickt") };
        let b = self.breite(&s, KNOPF);
        self.text(m, t, &s, KNOPF, x, y - 21.25, 22.5, 0.5, self.ton.blau);
        m.flaeche(t, r(x - b / 2., y + 1., b, 1.5), 0., mit(self.ton.blau, 0.35 + 0.65 * link));
        if offen { m.ziel(t, r(x - b / 2. - 8., y - 28., b + 16., 38.), Ziel::TestFeld(0), true); }
        // Text, lässt sich mit der Maus markieren
        let (p, links) = self.test_text_r();
        let y = p.mitte().1;
        m.flaeche(t, p, 12., self.ton.w(0xffffff, 1., 0x1c1c1f, 1.));
        m.ring(t, p, 12., if text.is_some() { 2. } else { 1. }, if text.is_some() { self.ton.blau } else { mit(tinte, 0.12) });
        if let Some((a, e)) = text {
            let (a, e) = (self.breite(&TESTTEXT[..a.min(e)], KNOPF), self.breite(&TESTTEXT[..a.max(e)], KNOPF));
            if e > a { m.flaeche(t, r(links + a, y - 11., e - a, 22.), 4., mit(self.ton.blau, 0.35)); } else { m.flaeche(t, r(links + a - 0.75, y - 10., 1.5, 20.), 0., self.ton.blau); }
        }
        self.text(m, t, TESTTEXT, KNOPF, links, y - 11.25, 22.5, 0., tinte);
        if offen { m.ziel(t, p, Ziel::TestFeld(1), true); }
        // Laden
        let f = feld[2];
        let (x, y) = f.mitte();
        let p = R::um(x, y + 2., f.b - 48., 8.);
        m.flaeche(t, p, 4., mit(tinte, 0.12));
        if balken > 0. { m.flaeche(t, r(p.x, p.y, (p.b * balken).max(8.), 8.), 4., tinte); }
        let s = if balken >= 1. { "Fertig".into() } else if balken > 0. { format!("{} %", (balken * 100.) as i32) } else { "Hier laden".to_string() };
        self.text(m, t, &s, KNOPF, x, y - 29., 22.5, 0.5, tinte);
        if offen { m.ziel(t, f, Ziel::TestFeld(2), true); }
        let (t, offen) = (ganz, offen_ganz);
        if mda > 0. { self.mix_malen(m, t.matt(mda), q, if beide { feld[0].y + feld[0].h + 16. } else { q.y + 100. }, offen && mauf); }
        // Was beim Wachsen noch nicht hineinpasst, bleibt weg.
        let unten = (t.p(0., q.y + q.h - 76.).1).ceil() as i32;
        let mut i = anfang;
        while i < m.liste.len() { if m.liste[i].kasten().y1 > unten { m.liste.remove(i); } else { i += 1; } }
        // Mischen auf und zu
        let (nun, ms, drin) = (self.nun, self.ms(180.), self.unter == Some(Ziel::TestMischen));
        let te = self.test.as_mut().unwrap();
        te.mix.knopf.zu(nun, drin as u8 as f32, ms, SANFT);
        let (kn, gemischt, anteil) = (te.mix.knopf, te.mix.mit.clone(), te.mix.anteil);
        let s = if mauf { "Fertig gemischt" } else if gemischt.is_some() { "Mix ändern" } else { "Mischen" };
        let p = r(q.x + 24., q.y + q.h - 66., self.breite(s, KNOPF) + 44., 44.);
        m.flaeche(t, p, 22., mit(tinte, 0.08 + 0.07 * self.w(&kn)));
        self.text(m, t, s, KNOPF, p.mitte().0, p.y + 10.75, 22.5, 0.5, tinte);
        if offen { m.ziel(t, p, Ziel::TestMischen, true); }
        // Nehmen
        let echt = gemischt.is_some() && anteil > 0. && anteil < 1.;
        let an = echt || gemischt.filter(|_| anteil == 1.).unwrap_or(d.id.clone()) != self.stand.id;
        let s = if echt { "Mix benutzen" } else if an { "Benutzen" } else { "Benutzt du schon" };
        let b = self.breite(s, KNOPF) + 48.;
        let druckt = self.druck == Some(Ziel::TestNehmen);
        let ms = self.ms(120.);
        let dr = self.knopf_druck.entry(11).or_insert(Ueb::neu(1.));
        dr.zu(nun, if druckt { 0.96 } else { 1. }, ms, AUS);
        let dr = *dr;
        let p = r(q.x + q.b - 24. - b, q.y + q.h - 66., b, 44.);
        let tk = t.um(p.mitte().0, p.mitte().1, self.w(&dr));
        m.flaeche(tk, p, 22., if an { tinte } else { mit(tinte, 0.1) });
        self.text(m, tk, s, KNOPF, p.mitte().0, p.y + 10.75, 22.5, 0.5, if an { self.ton.grund } else { leise });
        if offen { m.ziel(t, p, Ziel::TestNehmen, an); }
    }
    /// Zweites Design aussuchen und mit dem Regler bestimmen, wie viel von ihm kommt. Über dem Knauf steht, was dabei herauskommt.
    fn mix_malen(&mut self, m: &mut Maler, t: T, q: R, y: f32, offen: bool) {
        let Some((a, mit, _)) = self.test_wer() else { return };
        let (x, b) = (q.x + 24., q.b - 48.);
        let (tinte, leise) = (self.ton.tinte, self.ton.leise);
        m.flaeche(t, r(x, y, b, 110.), 20., self.ton.w(0xf5f5f7, 1., 0x2a2a2e, 1.));
        if let Some(mit) = &mit {
            let bahn = r(x + 70., y + 80., b - 140., 6.);
            for (id, cx) in [(&a, x + 36.), (mit, x + b - 36.)] { if let Some(bild) = self.bildref(id, "pfeil") { m.bild(t, &bild, (0, 1), cx, y + 82., 30., 0., false); } }
            let anteil = self.test.as_ref().unwrap().mix.anteil;
            let kx = bahn.x + bahn.b * anteil;
            m.flaeche(t, bahn, 3., crate::malen::mit(tinte, 0.15));
            m.flaeche(t, r(bahn.x, bahn.y, (bahn.b * anteil).max(6.), 6.), 3., tinte);
            m.schatten(t, R::um(kx, y + 85., 22., 22.), 11., 8., [0., 0., 0., 0.3]);
            m.flaeche(t, R::um(kx, y + 83., 22., 22.), 11., hex(0xffffff));
            if offen { m.ziel(t, r(bahn.x - 14., y + 62., bahn.b + 28., 42.), Ziel::TestMix, true); }
            // Das zweite Design wechselt fließend, der Regler wirkt sofort.
            let (nun, ruhig) = (self.nun, self.ruhig);
            if let Some(s) = self.test_stufe(0, 0, None) {
                let farbe = self.test_farbe(self.farbe_jetzt());
                let v = &mut self.test.as_mut().unwrap().vorschau;
                v.zeig(nun, (0, Some(mit.clone())), s, 1, ruhig);
                if v.flug.is_some() { self.wach.set(true); }
                if let Some((s, stufen)) = &v.zeigt {
                    // Der Klickpunkt liegt in der Mitte, so bleibt die Form beim Ziehen über dem Knauf.
                    let f = 52. / 81.;
                    let bild = BildRef { stufen: stufen.clone(), farbe };
                    let (bb, bh) = (s.bild.b as f32, s.bild.h as f32);
                    m.bild(t, &bild, (0, 1), kx + (bb / 2. - s.hx as f32) * f, y + 36. + (bh / 2. - s.hy as f32) * f, bb.max(bh) * f, 0., false);
                }
            }
        } else { self.text(m, t, "Such dir unten ein zweites Design aus.", KNOPF, x + b / 2., y + 43.75, 22.5, 0.5, leise); }
        let (spalten, sichtbar, ..) = self.mix_mass();
        let reihe = self.test.as_ref().unwrap().mix.reihe;
        let rand = (b - (spalten as f32 * 44. - 4.)) / 2.;
        // shortcut: Mehr als drei Reihen blättern mit dem Mausrad, mit der Tastatur nur das Sichtbare, erst bei sehr vielen eigenen Cursorn nötig
        for (i, id) in self.mix_wahl().into_iter().skip(reihe * spalten).take(sichtbar * spalten).enumerate() {
            let p = r(x + rand + (i % spalten) as f32 * 44., y + 122. + (i / spalten) as f32 * 44., 40., 40.);
            let z = Ziel::TestMit(id.clone());
            let (gewaehlt, drin) = (mit.as_ref() == Some(&id), self.unter.as_ref() == Some(&z));
            if gewaehlt || drin { m.flaeche(t, p, 12., crate::malen::mit(tinte, if gewaehlt { 0.2 } else { 0.09 })); }
            if let Some(bild) = self.bildref(&id, "pfeil") { m.bild(t, &bild, (0, 1), p.mitte().0, p.mitte().1, if drin { 27. } else { 24. }, 0., false); }
            if offen { m.ziel(t, p, z, true); }
        }
    }
    fn menue_malen(&mut self, m: &mut Maler) {
        let Some(me) = &self.menue else { return };
        let (da, s, offen, von, key) = (self.w(&me.da), self.w(&me.gross), me.offen, me.von, me.id.clone());
        if !offen && da <= 0. { self.menue = None; return; }
        let (q, arten) = self.menue_r();
        let t = FEST.um(von.0, von.1, s).matt(da);
        m.schatten(t, r(q.x, q.y + 14., q.b, q.h), 18., 44., [0., 0., 0., 0.24]);
        m.liste.push(Ding::Glas { r: t.r(q), rund: 18. * s, weich: 24., kraft: 1.8, f: self.ton.w(0xffffff, 0.78, 0x2c2c30, 0.78), linse: false, a: da });
        m.ring(t, q, 18., 1., self.ton.w(0, 0.06, 0xffffff, 0.08));
        if offen { m.ziel(t, q, Ziel::Menue, true); }
        let aktiv = self.id_von(&key).as_deref() == Some(&self.stand.id);
        let an = match (&self.unter, &self.fokus) { (Some(Ziel::MenueTat(i)), _) | (_, Some(Ziel::MenueTat(i))) => Some(*i), _ => None }.filter(|i| *i == 1 || !aktiv);
        let (nun, a, b) = (self.nun, self.ms(320.), self.ms(160.));
        let me = self.menue.as_mut().unwrap();
        if let Some(i) = an { let y = 38.5 * i as f32; if me.zeile_da.wert(nun) < 0.1 { me.zeile = Ueb::neu(y); } else { me.zeile.zu(nun, y, a, SCHUB); } }
        me.zeile_da.zu(nun, an.is_some() as u8 as f32, b, SANFT);
        let (zy, za) = (me.zeile, me.zeile_da);
        let (zy, za) = (self.w(&zy), self.w(&za));
        m.flaeche(t.matt(za), r(q.x + 6., q.y + 6. + zy, q.b - 12., 38.5), 12., self.ton.w(0, 0.07, 0xffffff, 0.13));
        for (i, name) in ["Benutzen", "In den Papierkorb"].iter().enumerate() {
            if arten[i] == 0. { continue; }
            let y = q.y + 6. + 38.5 * i as f32;
            let geht = i == 1 || !aktiv;
            self.text(m, t.matt(if geht { 1. } else { 0.4 }), name, stil(15., 500., 0.), q.x + 22., y + 8., 22.5, 0., self.ton.tinte);
            if offen { m.ziel(t, r(q.x + 6., y, q.b - 12., 38.5), Ziel::MenueTat(i), geht); }
        }
    }

    /// Was der Maus nahe ist, wächst und macht seinen Nachbarn Platz.
    fn welle(&mut self, n: usize, teile: &[R]) -> Vec<T> {
        let (drin, maus) = (self.dock_licht.ziel > 0. && !self.ruhig, self.maus.unwrap_or((0., 0.)).0);
        let w = &mut self.welle[n];
        if w.len() != teile.len() { *w = vec![(Feder::neu(1., 420., 0.8), Feder::neu(0., 420., 0.8)); teile.len()]; }
        let (mut wach, mut aus) = (false, vec![]);
        for ((s, x), q) in w.iter_mut().zip(teile) {
            let weg = q.mitte().0 - maus;
            let k = if drin { sanft(1. - (weg.abs() - q.b / 2.).max(0.) / 90.) } else { 0. };
            s.ziel = 1. + (5. / q.b).min(0.08) * k; // Breites wächst anteilig weniger
            x.ziel = (weg * 0.04).clamp(-2., 2.) * k;
            wach |= s.lauf(self.dt) | x.lauf(self.dt);
            aus.push(FEST.schieb(x.wert, 0.).um(q.mitte().0, q.mitte().1, s.wert));
        }
        if wach { self.wach.set(true); }
        aus
    }
    fn dock_grund(&mut self, m: &mut Maler, q: R, rund: f32) {
        let drin = self.maus.is_some_and(|(x, y)| q.hat(x, y)) && matches!(self.unter, Some(Ziel::Dock | Ziel::Groesse(_) | Ziel::Zurueck | Ziel::Schritt(_) | Ziel::Abbrechen | Ziel::Benutzen));
        let ms = self.ms(if drin { 120. } else { 260. });
        self.dock_licht.zu(self.nun, drin as u8 as f32, ms, SANFT);
        if let (true, Some((x, y))) = (drin, self.maus) { self.dock_maus = (x, y); }
        let l = self.w(&self.dock_licht);
        m.schatten(FEST, r(q.x, q.y + 12., q.b, q.h), rund, 40., [0., 0., 0., 0.15]);
        m.liste.push(Ding::Glas { r: q, rund, weich: 18., kraft: 1.8, f: self.ton.w(0xffffff, 0.62, 0x2c2c30, 0.58), linse: true, a: 1. });
        m.ring(FEST, q, rund, 1., self.ton.w(0xffffff, 0.8, 0xffffff, 0.14));
        let (x, y) = self.dock_maus;
        if l > 0. {
            m.fuell(FEST.matt(l), q, rund, Fuellung::Licht(x, y, 176., self.ton.w(0, 0.06, 0xffffff, 0.1)));
            // Schimmer am Glasrand, dort wo die Maus ist
            m.liste.push(Ding::Ring { r: q, rund, breit: 1.5, f: Fuellung::Licht(x, y, 144., self.ton.w(0, 0.25, 0xffffff, 0.5)), a: l });
        }
        m.ziel(FEST, q, Ziel::Dock, true);
    }
    /// Die gleitende Pille eines Schalters
    fn pille_malen(&mut self, m: &mut Maler, n: usize, schalter: R, x: f32, b: f32) {
        let (nun, ms) = (self.nun, self.ms(380.));
        if !(n == 0 && self.griff.as_ref().is_some_and(|g| g.geschoben)) {
            let p = &mut self.pille[n];
            if p.1.ziel == 0. || p.0.ziel < 0. { *p = (Ueb::neu(x), Ueb::neu(b)); } else { p.0.zu(nun, x, ms, SCHUB); p.1.zu(nun, b, ms, SCHUB); }
        }
        let (px, pb) = (self.w(&self.pille[n].0), self.w(&self.pille[n].1));
        let g = if n == 0 { self.w(&self.pille_s) } else { 0. };
        let q = R::um(schalter.x + px + pb / 2., schalter.y + schalter.h / 2., pb * (1. + 0.16 * g), (schalter.h - 8.) * (1. + 0.3 * g));
        m.schatten(FEST, r(q.x, q.y + 1. + 5. * g, q.b, q.h), q.h / 2., 4. + 14. * g, [0., 0., 0., 0.12 + 0.06 * g]);
        m.flaeche(FEST, q, q.h / 2., misch(self.ton.w(0xffffff, 1., 0x48484c, 1.), self.ton.w(0xffffff, 0.7, 0x6a6a70, 0.5), g));
        m.ring(FEST.matt(g), q, q.h / 2., 1., self.ton.w(0xffffff, 1., 0xffffff, 0.3));
    }
    fn dock_malen(&mut self, m: &mut Maler) {
        if self.bau.is_some() { return self.packdock_malen(m); }
        let schmal = self.b <= 672.;
        let (luecke, links, textb) = (if schmal { 9.6 } else { 14.4 }, if schmal { 14.4 } else { 19.2 }, if self.b <= 480. { 0. } else if schmal { 96. } else { 168. });
        let (st, zst) = (self.schalter_stil(), if schmal { stil(13., 600., 0.) } else { KNOPF });
        let felder = self.felder();
        let schalter_b = felder[2].0 + felder[2].1 / 2. + 4.;
        let zr = if schmal { 12.8 } else { 17.6 };
        let zb = self.breite("Zurück", zst) + 21.2 + 2. * zr;
        let b = links + 32. + luecke + if textb > 0. { textb + luecke } else { 0. } + schalter_b + luecke + zb + 12.8;
        let (sh, h) = (if schmal { 41.9 } else { 44.9 }, if schmal { 64.3 } else { 67.3 });
        // Beim Start steigt die Leiste von unten herauf.
        let ms = self.ms(500.);
        self.dock_da.zu(self.nun, 1., ms, SCHUB);
        let da = self.w(&self.dock_da);
        let q = r((self.b - b) / 2., (self.h - 24. - h + (1. - da) * h * 1.4).round(), b, h);
        self.dock_grund(m, q, h / 2.);
        let my = q.y + h / 2.;
        let mut x = q.x + links;
        let bild = r(x, my - 16., 32., 32.);
        x += 32. + luecke;
        let text = r(x, my - 20., textb.max(1.), 40.);
        if textb > 0. { x += textb + luecke; }
        let sch = r(x, my - sh / 2., schalter_b, sh);
        x += schalter_b + luecke;
        let zur = r(x, my - 21.65, zb, 43.3);
        let mut teile = vec![bild, text];
        teile.extend(felder.map(|(mx, b)| R::um(sch.x + mx, my, b, sh - 8.)));
        teile.push(zur);
        let t = self.welle(0, &teile);
        let id = self.stand.id.clone();
        if let Some(b) = self.bildref(&id, "pfeil") { m.bild(t[0], &b, (0, 1), bild.x + 16., my, 32., 0., false); }
        if textb > 0. {
            let name = self.designs.get(&id).map_or("Anderer Cursor".into(), |d| d.name.clone());
            let (nst, sst) = (stil(15., 620., -0.01), KLEIN13);
            let (name, status) = { let mut s = self.schrift.borrow_mut(); (s.kuerzen(&name, nst, textb), s.kuerzen(&self.status, sst, textb)) };
            self.text(m, t[1], &name, nst, text.x, my - 17.5, 18.75, 0., self.ton.tinte);
            self.text(m, t[1], &status, sst, text.x, my + 1.25, 16.25, 0., self.ton.w(0x4c4c51, 1., 0xc7c7cc, 1.));
        }
        m.flaeche(FEST, sch, sh / 2., mit(self.ton.tinte, 0.07));
        let i = match &self.griff { Some(g) if g.geschoben => (0..3).min_by(|a, b| (felder[*a].0 - g.ziel).abs().total_cmp(&(felder[*b].0 - g.ziel).abs())).unwrap(), _ => GROESSEN.iter().position(|g| *g == self.stand.px).unwrap_or(0) };
        self.pille_malen(m, 0, sch, felder[i].0 - felder[i].1 / 2., felder[i].1);
        for (j, name) in ["Klein", "Mittel", "Groß"].iter().enumerate() {
            let c = self.schritt_farbe(0, j, j == i);
            self.text(m, t[2 + j], name, st, sch.x + felder[j].0, my - 11.25, 22.5, 0.5, c);
            m.ziel(FEST, R::um(sch.x + felder[j].0, my, felder[j].1, sh), Ziel::Groesse(j), true);
        }
        let an = !self.verlauf.is_empty();
        let dreht = self.unter == Some(Ziel::Zurueck) && an;
        let ms = self.ms(600.);
        self.pfeil_dreh.zu(self.nun, if dreht { -360. } else { 0. }, ms, SCHUB);
        let tz = self.gross_knopf(m, t[5], zur, Ziel::Zurueck, an);
        let (cx, cy) = (zur.x + zr + 7., my);
        let grad = self.w(&self.pfeil_dreh).to_radians();
        let dreh = |x: f32, y: f32| { let (x, y) = ((x - 8.) * 0.875, (y - 8.) * 0.875); (cx + x * grad.cos() - y * grad.sin(), cy + x * grad.sin() + y * grad.cos()) };
        // Ein Kreisbogen um (8, 8) mit Spitze, im Feld 16 × 16
        let bogen: Vec<_> = (0..=24).map(|i| { let a = (-152. + i as f32 * 13.45f32).to_radians(); dreh(8. + 5.5 * a.cos(), 8. + 5.5 * a.sin()) }).collect();
        m.strich(tz, &bogen, 1.66, self.ton.grund);
        m.strich(tz, &[dreh(3., 2.3), dreh(3., 5.7), dreh(6.4, 5.7)], 1.66, self.ton.grund);
        self.text(m, tz, "Zurück", zst, zur.x + zr + 21.2, my - 11.25, 22.5, 0., self.ton.grund);
    }
    fn schritt_farbe(&mut self, n: usize, j: usize, an: bool) -> F {
        let ms = self.ms(200.);
        self.schritt_f[n][j].zu(self.nun, an as u8 as f32, ms, SANFT);
        misch(self.ton.w(0x4c4c51, 1., 0xd6d6db, 1.), self.ton.tinte, self.w(&self.schritt_f[n][j]))
    }
    /// Kräftiger Knopf in der Leiste, blass solange er nichts tut
    fn gross_knopf(&mut self, m: &mut Maler, t: T, q: R, z: Ziel, an: bool) -> T {
        let (ms, ms2, nun) = (self.ms(200.), self.ms(140.), self.nun);
        self.bau_an.zu(nun, if an { 1. } else { 0.3 }, ms, SANFT);
        let druckt = an && self.druck.as_ref() == Some(&z);
        let d = self.knopf_druck.entry(7).or_insert(Ueb::neu(1.));
        d.zu(nun, if druckt { 0.96 } else { 1. }, ms2, AUS);
        let d = *d;
        let t = t.um(q.mitte().0, q.mitte().1, self.w(&d)).matt(self.w(&self.bau_an));
        m.flaeche(t, q, q.h / 2., self.ton.tinte);
        m.ziel(FEST, q, z, an);
        t
    }
    fn packdock_malen(&mut self, m: &mut Maler) {
        let schmal = self.b <= 672.;
        let st = self.schalter_stil();
        let mut felder = vec![];
        let mut x = 4.;
        for (name, ..) in SCHRITTE {
            let b = self.breite(name, st) + if schmal { 19.2 } else { 64.4 };
            felder.push((x, b));
            x += b;
        }
        let mut schalter_b = x + 4.;
        let (ab, be) = (self.breite("Abbrechen", SCHALTER), self.breite("Benutzen", KNOPF));
        let zb = be + if schmal { 25.6 } else { 35.2 };
        let (q, sch, aby, abx, zur);
        if schmal {
            // Zwei Reihen: oben die Schritte, unten die Knöpfe
            let b = (schalter_b + 25.6).max(300.).min(self.b - 32.);
            let frei = (b - 25.6 - schalter_b) / 4.;
            for (i, f) in felder.iter_mut().enumerate() { f.0 += i as f32 * frei; }
            schalter_b = b - 25.6;
            q = r((self.b - b) / 2., (self.h - 24. - 110.).round(), b, 110.);
            sch = r(q.x + 12.8, q.y + 11.2, schalter_b, 38.);
            (abx, aby) = (q.x + 12.8 + 6.4, q.y + 77.);
            zur = r(q.x + q.b - 12.8 - zb, q.y + 57., zb, 40.);
            self.dock_grund(m, q, 30.);
        } else {
            let b = 12.8 + schalter_b + 14.4 + ab + 12.8 + 14.4 + zb + 12.8;
            q = r((self.b - b) / 2., (self.h - 24. - 71.6).round(), b, 71.6);
            sch = r(q.x + 12.8, q.y + 11.2, schalter_b, 49.2);
            (abx, aby) = (sch.x + sch.b + 14.4 + 6.4, q.y + 35.8);
            zur = r(q.x + q.b - 12.8 - zb, q.y + 14.15, zb, 43.3);
            self.dock_grund(m, q, 35.8);
        }
        let my = sch.y + sch.h / 2.;
        let mut teile: Vec<R> = felder.iter().map(|(x, b)| r(sch.x + x, sch.y + 4., *b, sch.h - 8.)).collect();
        teile.push(r(abx - 6.4, aby - 20., ab + 12.8, 40.));
        teile.push(zur);
        let t = self.welle(1, &teile);
        m.flaeche(FEST, sch, sch.h / 2., mit(self.ton.tinte, 0.07));
        let (px, pb) = felder[self.schritt];
        self.pille_malen(m, 1, sch, px, pb);
        let (fertig, wahl) = (self.bau_fertig(), self.bau.as_ref().unwrap().wahl.clone());
        for (j, (name, ..)) in SCHRITTE.iter().enumerate() {
            let c = self.schritt_farbe(1, j, j == self.schritt);
            let (x, b) = (sch.x + felder[j].0, felder[j].1);
            if schmal { self.text(m, t[j], name, st, x + b / 2., my - 11.25, 22.5, 0.5, c); }
            else {
                let (cx, cy) = (x + 24.6, my);
                if j == 4 { self.tupfen(m, t[j], cx, cy, self.farbe_von(true)); }
                else if let Some(b) = wahl[j].as_ref().and_then(|id| self.bildref(id, FORMEN[j])) { m.bild(t[j], &b, (0, 1), cx, cy, 26., 0., false); }
                else {
                    // Leeres Fach, gestrichelt
                    for i in 0..14 { let a = |v: f32| { let w = (v * 25.714f32).to_radians(); (cx + 14.25 * w.cos(), cy + 14.25 * w.sin()) }; m.strich(t[j], &[a(i as f32), a(i as f32 + 0.25), a(i as f32 + 0.5)], 1.5, mit(self.ton.tinte, 0.35)); }
                }
                self.text(m, t[j], name, st, x + 48.4, my - 11.25, 22.5, 0., c);
            }
            m.ziel(FEST, r(x, sch.y, b, sch.h), Ziel::Schritt(j), j < 4 || fertig);
        }
        self.text(m, t[5], "Abbrechen", SCHALTER, abx, aby - 11.25, 22.5, 0., self.ton.w(0x4c4c51, 1., 0xd6d6db, 1.));
        m.ziel(FEST, teile[5], Ziel::Abbrechen, true);
        let an = fertig && !self.bau.as_ref().unwrap().baut;
        let tz = self.gross_knopf(m, t[6], zur, Ziel::Benutzen, an);
        self.text(m, tz, "Benutzen", KNOPF, zur.x + zb / 2., zur.y + zur.h / 2. - 11.25, 22.5, 0.5, self.ton.grund);
    }
    fn anhaenger_malen(&mut self, m: &mut Maler) {
        for a in self.anhaenger.iter().filter(|a| a.da) {
            let s = a.s.wert.max(0.);
            let (sin, cos) = a.r.wert.to_radians().sin_cos();
            // Er hängt an seinem oberen Rand und pendelt darum.
            let ort = |x: f32, y: f32| (a.x.wert + (x * cos - y * sin) * s, a.y.wert + (x * sin + y * cos) * s);
            let (mx, my) = ort(0., 42.);
            m.schatten(FEST, R::um(mx, my + 10. * s, 46. * s, 46. * s), 12. * s, 22., [0., 0., 0., 0.3]);
            match &a.bild {
                Some(b) => m.bild(T { s, x: mx, y: my, ..FEST }, b, (0, 1), 0., 0., 84., a.r.wert, false),
                None => {
                    // Blatt Papier mit Eselsohr
                    let p: Vec<_> = [(6., 2.5), (14., 2.5), (19., 7.5), (19., 21.5), (6., 21.5), (6., 2.5)].iter().map(|(x, y)| ort((x - 12.5) * 2.67, (y - 12.) * 2.67 + 42.)).collect();
                    let (c, t) = (self.ton.grund, self.ton.tinte);
                    for i in 0..18 { let y = 3.5 + i as f32; m.strich(FEST, &[ort(-16., (y - 12.) * 2.67 + 42.), ort(if y < 7.5 { (y + 11.5 - 12.5) * 2.67 - 3. } else { 16. }, (y - 12.) * 2.67 + 42.)], 3.2 * s, c); }
                    m.strich(FEST, &p, 3.2 * s, t);
                    m.strich(FEST, &[ort(4., -25.4 + 42.), ort(4., -12. + 42.), ort(17.4, -12. + 42.)], 3.2 * s, t);
                }
            }
        }
    }
}
