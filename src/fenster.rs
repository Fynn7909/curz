//! Das Fenster: spricht mit dem Desktop (Wayland), reicht Maus, Tasten und Dateien an die Oberfläche weiter und zeigt ihre Bilder.
use crate::arbeit::{Meldung, starten};
use crate::kern::{Glas, Orte, aufraeumen};
use crate::malen::{Ding, K, aenderungen, malen};
use crate::ui::{Befehl, Form, Taste, Ui, Zeiger};
use crate::xcursor::Erg;
use smithay_client_toolkit as sctk;
use sctk::activation::{ActivationHandler, ActivationState, RequestData};
use sctk::compositor::{CompositorHandler, CompositorState, Region};
use sctk::data_device_manager::data_device::{DataDevice, DataDeviceHandler};
use sctk::data_device_manager::data_offer::{DataOfferHandler, DragOffer};
use sctk::data_device_manager::data_source::DataSourceHandler;
use sctk::data_device_manager::{DataDeviceManagerState, WritePipe};
use sctk::output::{OutputHandler, OutputState};
use sctk::reexports::calloop::channel::{Event as KanalEvent, channel};
use sctk::reexports::calloop::timer::{TimeoutAction, Timer};
use sctk::reexports::calloop::{EventLoop, LoopHandle, RegistrationToken};
use sctk::reexports::calloop_wayland_source::WaylandSource;
use sctk::registry::{ProvidesRegistryState, RegistryState};
use sctk::seat::pointer::cursor_shape::CursorShapeManager;
use sctk::seat::pointer::{BTN_LEFT, BTN_RIGHT, PointerEvent, PointerEventKind, PointerHandler};
use sctk::seat::{Capability, SeatHandler, SeatState};
use sctk::shell::WaylandSurface;
use sctk::shell::xdg::{XdgShell, XdgSurface};
use sctk::shell::xdg::window::{Window, WindowConfigure, WindowDecorations, WindowHandler};
use sctk::shm::slot::{Buffer, SlotPool};
use sctk::shm::{Shm, ShmHandler};
use std::io::Read;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_data_device::WlDataDevice, wl_data_device_manager::DndAction, wl_data_source::WlDataSource, wl_keyboard, wl_output, wl_pointer::{AxisSource, WlPointer}, wl_seat::WlSeat, wl_shm, wl_surface::WlSurface};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1};
use wayland_protocols::xdg::shell::client::xdg_toplevel::ResizeEdge;

const LISTE: &str = "text/uri-list";
/// Höchstens so viele Bilder liegen gleichzeitig beim Desktop
const PUFFER: usize = 3;

enum Nachricht { Ui(Meldung), Gewaehlt(Vec<PathBuf>), Gefallen(DragOffer, Vec<PathBuf>) }
/// Ein Bild für den Desktop und was seit seiner letzten Anzeige neu gemalt wurde
struct Puffer { buffer: Buffer, alt: Vec<K> }

struct App {
    registry: RegistryState, seats: SeatState, outputs: OutputState, shm: Shm, compositor: CompositorState, formen: Option<CursorShapeManager>, ablage: Option<DataDeviceManagerState>,
    window: Window, qh: QueueHandle<App>, schleife: LoopHandle<'static, App>, nachricht: sctk::reexports::calloop::channel::Sender<Nachricht>,
    ui: Ui, start: Instant, ende: bool,
    b: i32, h: i32, da: bool, wartet: bool, uhr: bool, liste: Vec<Ding>, leinwand: Vec<u32>, pool: Option<SlotPool>, puffer: Vec<Puffer>,
    seat: Option<WlSeat>, maus: Option<(WlPointer, Option<WpCursorShapeDeviceV1>)>, tasten: Option<wl_keyboard::WlKeyboard>, geraet: Option<DataDevice>,
    betreten: Option<u32>, gedrueckt: u32, letzter_klick: (u32, f64, f64), umschalt: bool, halten: Option<RegistrationToken>,
    zeiger: Option<Zeiger>, zeiger_flaeche: WlSurface, zeiger_pool: SlotPool, zeiger_bild: Option<Buffer>, zeiger_mitte: Option<(i32, i32)>,
    dialog: bool, gezeigt: Vec<f64>,
}

/// Ob die App dunkel ist und ob Bewegungen abgeschaltet sind
fn aussehen(orte: &Orte) -> (bool, bool) {
    (orte.dunkel(), crate::kern::ini(&orte.config.join("kdeglobals"), "KDE", "AnimationDurationFactor").and_then(|v| v.trim().parse::<f32>().ok()) == Some(0.))
}

pub fn los() -> Erg<()> {
    let orte = Orte::echt()?;
    let f = |e: &dyn std::fmt::Display| format!("Kein Zugriff auf den Desktop: {e}");
    let conn = Connection::connect_to_env().map_err(|e| f(&e))?;
    let (globals, schlange) = registry_queue_init(&conn).map_err(|e| f(&e))?;
    let qh: QueueHandle<App> = schlange.handle();
    let mut schleife: EventLoop<'static, App> = EventLoop::try_new().map_err(|e| f(&e))?;
    WaylandSource::new(conn, schlange).insert(schleife.handle()).map_err(|e| f(&e))?;
    let (rein, raus) = channel();
    schleife.handle().insert_source(raus, |e, _, app: &mut App| if let KanalEvent::Msg(n) = e { app.nachricht(n) }).map_err(|e| f(&e))?;

    let compositor = CompositorState::bind(&globals, &qh).map_err(|e| f(&e))?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| f(&e))?;
    let shell = XdgShell::bind(&globals, &qh).map_err(|e| f(&e))?;
    let window = shell.create_window(compositor.create_surface(&qh), WindowDecorations::RequestClient, &qh);
    window.set_title("Curz");
    window.set_app_id("zeiger"); // die Fensterregel für den mittleren Bildschirm hängt an diesem Namen
    window.set_min_size(Some((420, 480)));
    window.commit();
    if let (Ok(t), Ok(a)) = (std::env::var("XDG_ACTIVATION_TOKEN"), ActivationState::bind(&globals, &qh)) { a.activate::<App>(window.wl_surface(), t); }

    let (dunkel, ruhig) = aussehen(&orte);
    let (glas, ohne) = (orte.glas(), orte.ohne_glas());
    let (auftrag, faden) = starten(orte, { let rein = rein.clone(); move |m| { let _ = rein.send(Nachricht::Ui(m)); } });
    let mut app = App {
        registry: RegistryState::new(&globals), seats: SeatState::new(&globals, &qh), outputs: OutputState::new(&globals, &qh),
        formen: CursorShapeManager::bind(&globals, &qh).ok(), ablage: DataDeviceManagerState::bind(&globals, &qh).ok(),
        zeiger_flaeche: compositor.create_surface(&qh), zeiger_pool: SlotPool::new(64 * 64 * 4 * 3, &shm).map_err(|e| f(&e))?, shm, compositor,
        window, qh, schleife: schleife.handle(), nachricht: rein, ui: Ui::neu(auftrag, dunkel, ruhig)?, start: Instant::now(), ende: false,
        b: 1280, h: 900, da: false, wartet: false, uhr: false, liste: vec![], leinwand: vec![], pool: None, puffer: vec![],
        seat: None, maus: None, tasten: None, geraet: None, betreten: None, gedrueckt: 0, letzter_klick: (0, 0., 0.), umschalt: false, halten: None,
        zeiger: None, zeiger_bild: None, zeiger_mitte: None, dialog: false, gezeigt: vec![],
    };
    app.ui.glas = glas;
    if glas != Glas::Laeuft && !ohne { app.ui.hinweis_auf(); }
    while !app.ende { schleife.dispatch(None, &mut app).map_err(|e| f(&e))?; app.zeichnen(); }
    // Das Fenster verschwindet sofort, angefangene Arbeit wird noch fertig.
    app.window.wl_surface().attach(None, 0, 0);
    app.window.commit();
    let _ = schleife.dispatch(Some(Duration::ZERO), &mut app);
    drop(app);
    let _ = faden.join();
    Ok(())
}

impl App {
    fn nachricht(&mut self, n: Nachricht) {
        match n {
            Nachricht::Ui(m) => self.ui.meldung(m),
            Nachricht::Gewaehlt(d) => { self.dialog = false; self.ui.hinzufuegen(d); }
            Nachricht::Gefallen(offer, d) => { offer.finish(); offer.destroy(); self.ui.fallen(d); }
        }
    }
    fn befehle(&mut self) {
        for b in std::mem::take(&mut self.ui.befehle) {
            match (b, &self.seat) {
                (Befehl::Zu, _) => self.ende = true,
                // Gilt sonst eben nur bis zum Schließen
                (Befehl::Aussehen(d), _) => if let Err(f) = Orte::echt().and_then(|o| o.dunkel_merken(d)) { eprintln!("Aussehen nicht gemerkt: {f}"); },
                (Befehl::OhneGlas, _) => if let Err(f) = Orte::echt().and_then(|o| o.ohne_glas_merken()) { eprintln!("Wahl nicht gemerkt: {f}"); },
                // Wartet im eigenen Faden auf das Terminal, es bleibt auch offen, wenn die App zugeht.
                (Befehl::Einrichten, _) => if let Ok(o) = Orte::echt() { std::thread::spawn(move || {
                    let los = |b: &str, a: &[&str]| std::process::Command::new(b).args(a).arg("bash").arg(o.einrichter()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
                    if los("konsole", &["-e"]).is_err() { let _ = los("xdg-terminal-exec", &[]); }
                }); },
                (Befehl::Klein, _) => self.window.set_minimized(),
                (Befehl::Gross, _) => if self.ui.voll { self.window.unset_maximized() } else { self.window.set_maximized() },
                (Befehl::Ziehen, Some(s)) => { self.window.move_(s, self.gedrueckt); self.ui.maus_verloren(); }
                (Befehl::Kante(k), Some(s)) => if let Ok(k) = ResizeEdge::try_from(k as u32) { self.window.resize(s, self.gedrueckt, k); self.ui.maus_verloren(); },
                (Befehl::Dialog, _) => if !self.dialog {
                    self.dialog = true;
                    let n = self.nachricht.clone();
                    std::thread::spawn(move || {
                        let aus = std::process::Command::new("kdialog").args(["--title", "Cursor hinzufügen", "--multiple", "--separate-output", "--getopenfilename", "."]).current_dir(std::env::var_os("HOME").unwrap_or("/".into())).output();
                        let text = aus.map(|a| a.stdout).unwrap_or_default();
                        let _ = n.send(Nachricht::Gewaehlt(String::from_utf8_lossy(&text).lines().filter(|l| l.starts_with('/')).map(PathBuf::from).collect()));
                    });
                },
                _ => {}
            }
        }
    }
    /// Malt das nächste Bild, falls sich etwas bewegt und der Desktop bereit ist.
    fn zeichnen(&mut self) {
        self.befehle();
        if !self.da || self.wartet || !self.ui.wach() { return; }
        let nun = self.start.elapsed().as_secs_f64();
        let t = Instant::now();
        let (b, h) = (self.b, self.h);
        let ganz = K { x0: 0, y0: 0, x1: b, y1: h };
        (self.ui.b, self.ui.h) = (b as f32, h as f32);
        let neu = self.ui.bild(nun);
        let groesse = (b * h) as usize;
        if self.leinwand.len() != groesse || self.pool.is_none() {
            self.leinwand = vec![0; groesse];
            self.liste.clear();
            self.puffer.clear();
            self.pool = SlotPool::new(groesse * 4 * 2, &self.shm).ok();
        }
        let stellen = aenderungen(&self.liste, &neu, ganz);
        if !stellen.is_empty() {
            malen(&mut self.leinwand, b, &stellen, &neu);
            for p in &mut self.puffer { p.alt.extend(&stellen); }
            // Sind noch alle Bilder in Gebrauch, malt das nächste eben alles.
            if self.zeigen(&stellen) { self.liste = neu; } else { self.liste.clear(); self.ui.wecken(); }
        } else { self.liste = neu; }
        self.zeiger_setzen();
        if std::env::var_os("ZEIGER_TEMPO").is_some() && !stellen.is_empty() { self.gezeigt.push(t.elapsed().as_secs_f64() * 1000.); if self.gezeigt.len() == 100 { let mut g = std::mem::take(&mut self.gezeigt); g.sort_by(f64::total_cmp); eprintln!("100 Bilder: Mitte {:.2} ms, 95 % {:.2} ms, höchstens {:.2} ms", g[50], g[95], g[99]); } }
        if self.ui.wach() && !self.wartet && !self.uhr {
            // Es bewegt sich etwas, war aber noch nicht zu sehen. Gleich noch mal nachsehen.
            self.uhr = self.schleife.insert_source(Timer::from_duration(Duration::from_millis(6)), |_, _, app| { app.uhr = false; TimeoutAction::Drop }).is_ok();
        }
        if !self.ui.wach() { aufraeumen(); }
    }
    fn zeigen(&mut self, stellen: &[K]) -> bool {
        let (b, h) = (self.b, self.h);
        let Some(pool) = &mut self.pool else { return false };
        let frei = self.puffer.iter().position(|p| p.buffer.canvas(pool).is_some());
        let i = match frei {
            Some(i) => i,
            None if self.puffer.len() < PUFFER => {
                let Ok((buffer, _)) = pool.create_buffer(b, h, b * 4, wl_shm::Format::Argb8888) else { return false };
                self.puffer.push(Puffer { buffer, alt: vec![K { x0: 0, y0: 0, x1: b, y1: h }] });
                self.puffer.len() - 1
            }
            None => return false,
        };
        let p = &mut self.puffer[i];
        let Some(ziel) = p.buffer.canvas(pool) else { return false };
        for k in p.alt.drain(..) { for y in k.y0..k.y1 {
            let (a, n) = ((y * b + k.x0) as usize, (k.x1 - k.x0) as usize);
            for (z, q) in ziel[a * 4..(a + n) * 4].as_chunks_mut::<4>().0.iter_mut().zip(&self.leinwand[a..a + n]) { *z = q.to_le_bytes(); }
        } }
        let flaeche = self.window.wl_surface();
        if p.buffer.attach_to(flaeche).is_err() { return false; }
        for k in stellen { flaeche.damage_buffer(k.x0, k.y0, k.x1 - k.x0, k.y1 - k.y0); }
        flaeche.frame(&self.qh, flaeche.clone());
        self.window.commit();
        self.wartet = true;
        true
    }
    /// Setzt den Mauszeiger, falls er sich geändert hat.
    fn zeiger_setzen(&mut self) {
        let (Some(serial), Some((maus, formen))) = (self.betreten, &self.maus) else { return };
        let z = self.ui.zeiger();
        if self.zeiger.as_ref() == Some(&z) { return; }
        match &z {
            Zeiger::System(f) => {
                if let Some(d) = formen {
                    d.set_shape(serial, match f {
                        Form::Pfeil => Shape::Default, Form::Hand => Shape::Pointer,
                        Form::Kante(1 | 2) => Shape::NsResize, Form::Kante(4 | 8) => Shape::EwResize, Form::Kante(5 | 10) => Shape::NwseResize, Form::Kante(_) => Shape::NeswResize,
                    });
                }
                self.zeiger_mitte = None;
            }
            Zeiger::Eigen { b, teil, hx, hy } => {
                let s = &b.stufen[0];
                let (bb, bh) = (s.b / teil.1, s.h);
                // Der Zusatz in glas/ hielte ihn sonst für einen fremden Pfeil und zeigte stattdessen den aktiven. Über 256 Punkte prüft er nicht.
                let breit = if b.farbe.is_none_or(|f| f.stoff == crate::xcursor::Stoff::Voll) { bb.max(257) } else { bb };
                let Ok((puffer, ziel)) = self.zeiger_pool.create_buffer(breit as i32, bh as i32, breit as i32 * 4, wl_shm::Format::Argb8888) else { return };
                for (i, z) in ziel.as_chunks_mut::<4>().0.iter_mut().take(breit * bh).enumerate() {
                    let p = if i % breit < bb { s.px[i / breit * s.b + teil.0 * bb + i % breit] } else { 0 };
                    *z = b.farbe.as_ref().map_or(p, |f| f.auf(p)).to_le_bytes();
                }
                if let Some(f) = &b.farbe { crate::xcursor::marke(ziel, f.stoff); } // dann ist er auch hier schon aus Glas
                // Nicht per offset(): KWin rechnet das mehrfach an, dann sitzt der Zeiger neben der Maus.
                if self.zeiger_mitte != Some((*hx, *hy)) { maus.set_cursor(serial, Some(&self.zeiger_flaeche), *hx, *hy); }
                if puffer.attach_to(&self.zeiger_flaeche).is_err() { return; }
                self.zeiger_flaeche.damage_buffer(0, 0, breit as i32, bh as i32);
                self.zeiger_flaeche.commit();
                self.zeiger_bild = Some(puffer);
                self.zeiger_mitte = Some((*hx, *hy));
            }
        }
        self.zeiger = Some(z);
    }
    fn taste(&mut self, code: u32) {
        let t = match code {
            1 => Taste::Weg, 15 if self.umschalt => Taste::TabZurueck, 15 => Taste::Tab, 28 | 57 | 96 => Taste::Los, 111 => Taste::Entfernen,
            103 => Taste::Hoch, 108 => Taste::Runter, 105 => Taste::Links, 106 => Taste::Rechts, 104 => Taste::SeiteHoch, 109 => Taste::SeiteRunter, 102 => Taste::Anfang, 107 => Taste::Ende,
            _ => return,
        };
        self.ui.taste(t);
    }
    fn nicht_mehr_halten(&mut self) { if let Some(t) = self.halten.take() { self.schleife.remove(t); } }
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: i32) {} // shortcut: auf vergrößerten Bildschirmen rechnet der Desktop hoch, eigene Pixel erst, wenn jemand so einen hat
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: u32) { self.wartet = false; }
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &wl_output::WlOutput) {}
}
impl WindowHandler for App {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window) { self.ende = true; }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window, c: WindowConfigure, _: u32) {
        let voll = c.is_maximized() || c.is_fullscreen();
        // Ohne Vorgabe gilt die alte Größe, nach dem Maximieren sagt KDE sie wieder an.
        let (b, h) = (c.new_size.0.map_or(self.b, |v| v.get() as i32), c.new_size.1.map_or(self.h, |v| v.get() as i32));
        (self.b, self.h) = (b.clamp(1, 16384), h.clamp(1, 16384));
        self.ui.voll = voll;
        self.window.xdg_surface().set_window_geometry(0, 0, self.b, self.h);
        // Alles außer den runden Ecken ist deckend, das spart dem Desktop Arbeit.
        if let Ok(r) = Region::new(&self.compositor) {
            let e = if voll { 0 } else { 18 };
            r.add(0, e, self.b, self.h - 2 * e);
            r.add(e, 0, self.b - 2 * e, self.h);
            self.window.wl_surface().set_opaque_region(Some(r.wl_region()));
        }
        if c.is_activated() { if let Ok(o) = Orte::echt() { let (d, r) = aussehen(&o); self.ui.dunkel(d); self.ui.ruhig = r; } }
        self.da = true;
        self.wartet = false;
        self.ui.wecken();
    }
}
impl PointerHandler for App {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlPointer, events: &[PointerEvent]) {
        for e in events {
            if e.surface != *self.window.wl_surface() { continue; }
            let (x, y) = e.position;
            match e.kind {
                PointerEventKind::Enter { serial } => { self.betreten = Some(serial); self.zeiger = None; self.zeiger_mitte = None; self.ui.maus_bewegt(x as f32, y as f32); }
                PointerEventKind::Leave { .. } => { self.betreten = None; self.ui.maus_weg(); self.ui.maus_verloren(); }
                PointerEventKind::Motion { .. } => self.ui.maus_bewegt(x as f32, y as f32),
                PointerEventKind::Press { time, button, serial } if button == BTN_LEFT || button == BTN_RIGHT => {
                    self.gedrueckt = serial;
                    let (t, ax, ay) = self.letzter_klick;
                    let doppelt = button == BTN_LEFT && time.wrapping_sub(t) < 400 && (x - ax).hypot(y - ay) < 6.;
                    self.letzter_klick = if doppelt || button != BTN_LEFT { (0, 0., 0.) } else { (time, x, y) };
                    self.ui.maus_taste(button == BTN_LEFT, true, doppelt);
                }
                PointerEventKind::Release { button, .. } if button == BTN_LEFT || button == BTN_RIGHT => self.ui.maus_taste(button == BTN_LEFT, false, false),
                PointerEventKind::Axis { vertical, source, .. } => if vertical.absolute != 0. {
                    // Eine Raste am Mausrad sind 15 Einheiten
                    let rad = source == Some(AxisSource::Wheel) || vertical.discrete != 0;
                    self.ui.rad(vertical.absolute as f32 * if rad { 100. / 15. } else { 1. }, !rad);
                },
                _ => {}
            }
        }
    }
}
impl Dispatch<wl_keyboard::WlKeyboard, ()> for App {
    fn event(app: &mut Self, _: &wl_keyboard::WlKeyboard, e: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_keyboard::Event::Key { key, state, .. } => {
                let runter = state == WEnum::Value(wl_keyboard::KeyState::Pressed);
                if key == 42 || key == 54 { app.umschalt = runter; return; }
                app.nicht_mehr_halten();
                if !runter { return; }
                app.taste(key);
                // Gehaltene Pfeiltasten wiederholen sich.
                if matches!(key, 15 | 102..=109) {
                    app.halten = app.schleife.insert_source(Timer::from_duration(Duration::from_millis(400)), move |_, _, app| { app.taste(key); TimeoutAction::ToDuration(Duration::from_millis(35)) }).ok();
                }
            }
            wl_keyboard::Event::Leave { .. } => { app.umschalt = false; app.nicht_mehr_halten(); }
            _ => {}
        }
    }
}
impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState { &mut self.seats }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: WlSeat, c: Capability) {
        if self.geraet.is_none() { self.geraet = self.ablage.as_ref().map(|a| a.get_data_device(qh, &seat)); }
        if c == Capability::Pointer && self.maus.is_none() {
            if let Ok(p) = self.seats.get_pointer(qh, &seat) { let f = self.formen.as_ref().map(|f| f.get_shape_device(&p, qh)); self.maus = Some((p, f)); }
        }
        if c == Capability::Keyboard && self.tasten.is_none() { self.tasten = Some(seat.get_keyboard(qh, ())); }
        self.seat = Some(seat);
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat, c: Capability) {
        if c == Capability::Pointer { if let Some((p, f)) = self.maus.take() { if let Some(f) = f { f.destroy(); } p.release(); } self.betreten = None; self.ui.maus_weg(); }
        if c == Capability::Keyboard { if let Some(t) = self.tasten.take() { t.release(); } self.nicht_mehr_halten(); }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
}
impl App {
    fn angebot(&self) -> Option<DragOffer> { self.geraet.as_ref()?.data().drag_offer() }
}
impl DataDeviceHandler for App {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice, x: f64, y: f64, _: &WlSurface) {
        let Some(o) = self.angebot() else { return };
        if o.with_mime_types(|m| m.iter().any(|m| m == LISTE)) {
            o.accept_mime_type(o.serial, Some(LISTE.into()));
            o.set_actions(DndAction::Copy, DndAction::Copy);
            self.ui.ziehen(x as f32, y as f32);
        } else { o.accept_mime_type(o.serial, None); }
    }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) { self.ui.ziehen_weg(); }
    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice, x: f64, y: f64) {
        if self.angebot().is_some_and(|o| o.with_mime_types(|m| m.iter().any(|m| m == LISTE))) { self.ui.ziehen(x as f32, y as f32); }
    }
    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}
    fn drop_performed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {
        let Some(o) = self.angebot() else { return };
        let Ok(mut rohr) = o.receive(LISTE.into()) else { return self.ui.ziehen_weg() };
        let n = self.nachricht.clone();
        std::thread::spawn(move || {
            let mut t = String::new();
            let _ = rohr.read_to_string(&mut t);
            let _ = n.send(Nachricht::Gefallen(o, pfade(&t)));
        });
    }
}
/// Dateien aus einer Liste von file://-Adressen
fn pfade(t: &str) -> Vec<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    t.lines().filter_map(|l| l.trim().strip_prefix("file://")).filter_map(|l| {
        let b = l[l.find('/')?..].as_bytes();
        let (mut aus, mut i) = (vec![], 0);
        while i < b.len() {
            match (b[i], b.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())) { (b'%', Some(v)) => { aus.push(v); i += 3; } (v, _) => { aus.push(v); i += 1; } }
        }
        Some(PathBuf::from(std::ffi::OsString::from_vec(aus)))
    }).collect()
}
#[test]
fn adressen() {
    assert_eq!(pfade("# hallo\r\nfile:///home/a%20b/%C3%BC.png\r\nfile://pc/x%\r\nhttps://a.de/b\r\n"), [PathBuf::from("/home/a b/ü.png"), PathBuf::from("/x%")]);
}
impl DataOfferHandler for App {
    fn source_actions(&mut self, _: &Connection, _: &QueueHandle<Self>, o: &mut DragOffer, _: DndAction) { o.set_actions(DndAction::Copy, DndAction::Copy); }
    fn selected_action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &mut DragOffer, _: DndAction) {}
}
impl DataSourceHandler for App {
    fn accept_mime(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: Option<String>) {}
    fn send_request(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: String, _: WritePipe) {}
    fn cancelled(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}
    fn dnd_dropped(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}
    fn dnd_finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}
    fn action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: DndAction) {}
}
impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState { &mut self.outputs }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}
impl ActivationHandler for App { type RequestData = RequestData; fn new_token(&mut self, _: String, _: &RequestData) {} }
impl ShmHandler for App { fn shm_state(&mut self) -> &mut Shm { &mut self.shm } }
impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState { &mut self.registry }
    sctk::registry_handlers![OutputState, SeatState];
}
sctk::delegate_compositor!(App);
sctk::delegate_output!(App);
sctk::delegate_shm!(App);
sctk::delegate_seat!(App);
sctk::delegate_pointer!(App);
sctk::delegate_data_device!(App);
sctk::delegate_activation!(App);
sctk::delegate_xdg_shell!(App);
sctk::delegate_xdg_window!(App);
sctk::delegate_registry!(App);
