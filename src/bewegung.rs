//! Übergänge mit Kurve und gedämpfte Federn
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Kurve(f32, f32, f32, f32);
pub const AUS: Kurve = Kurve(0.23, 1., 0.32, 1.);
pub const SCHUB: Kurve = Kurve(0.32, 0.72, 0., 1.);
pub const SANFT: Kurve = Kurve(0.25, 0.1, 0.25, 1.);
impl Kurve {
    pub fn bei(self, x: f32) -> f32 {
        if x <= 0. { return 0.; }
        if x >= 1. { return 1.; }
        let b = |t: f32, p: f32, q: f32| 3. * (1. - t) * (1. - t) * t * p + 3. * (1. - t) * t * t * q + t * t * t;
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..18 { let m = (lo + hi) / 2.; if b(m, self.0, self.2) < x { lo = m } else { hi = m } }
        b((lo + hi) / 2., self.1, self.3)
    }
}
/// Ein Wert, der weich zu seinem Ziel läuft. Ein neues Ziel unterwegs übernimmt die Stelle, an der er gerade ist.
#[derive(Clone, Copy, Debug)]
pub struct Ueb { von: f32, pub ziel: f32, start: f64, dauer: f32, kurve: Kurve }
impl Ueb {
    pub const fn neu(w: f32) -> Ueb { Ueb { von: w, ziel: w, start: 0., dauer: 0., kurve: AUS } }
    pub fn wert(&self, nun: f64) -> f32 {
        let t = (nun - self.start) as f32;
        if self.dauer <= 0. || t >= self.dauer { return self.ziel; }
        self.von + (self.ziel - self.von) * self.kurve.bei(t / self.dauer)
    }
    pub fn laeuft(&self, nun: f64) -> bool { self.dauer > 0. && nun < self.start + self.dauer as f64 }
    pub fn zu(&mut self, nun: f64, ziel: f32, ms: f32, kurve: Kurve) { self.zu_nach(nun, ziel, ms, kurve, 0.); }
    pub fn zu_nach(&mut self, nun: f64, ziel: f32, ms: f32, kurve: Kurve, warten: f32) {
        if ziel == self.ziel { return; }
        *self = Ueb { von: self.wert(nun), ziel, start: nun + warten as f64 / 1000., dauer: ms / 1000., kurve };
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Feder { pub wert: f32, pub ziel: f32, pub tempo: f32, pub kraft: f32, pub daempfung: f32 }
impl Feder {
    pub const fn neu(wert: f32, kraft: f32, daempfung: f32) -> Feder { Feder { wert, ziel: wert, tempo: 0., kraft, daempfung } }
    pub fn schritt(&mut self, dt: f32) {
        self.tempo += ((self.ziel - self.wert) * self.kraft - self.tempo * 2. * self.daempfung * self.kraft.sqrt()) * dt;
        self.wert += self.tempo * dt;
    }
    pub fn ruht(&self) -> bool { (self.ziel - self.wert).abs() < 0.002 && self.tempo.abs() < 0.02 }
    /// Rechnet in kleinen festen Schritten. Liefert, ob noch Bewegung drin ist.
    pub fn lauf(&mut self, dt: f32) -> bool {
        let n = (dt * 240.).ceil().max(1.);
        for _ in 0..n as i32 { self.schritt(dt / n); }
        if self.ruht() { self.wert = self.ziel; self.tempo = 0.; }
        !self.ruht()
    }
}
/// Etwas, das an seinen Platz zurückfedert
#[derive(Clone, Copy, Debug)]
pub struct Platz { pub x: Feder, pub y: Feder, pub s: Feder }
impl Platz {
    pub const fn neu() -> Platz { Platz { x: Feder::neu(0., 210., 0.74), y: Feder::neu(0., 210., 0.74), s: Feder::neu(1., 210., 0.74) } }
    pub fn lauf(&mut self, dt: f32) -> bool { let (a, b, c) = (self.x.lauf(dt), self.y.lauf(dt), self.s.lauf(dt)); a || b || c }
    pub fn stoss(&mut self, vx: f32, vy: f32) { self.x.tempo += vx; self.y.tempo += vy; self.s.tempo -= (vx.hypot(vy) / 400.).min(3.); }
}
