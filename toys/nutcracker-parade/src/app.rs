use std::cell::RefCell;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::ai;
use crate::battle::{Battle, BattleEvent, Side, Style, UnitKind};
use crate::run::{
    AFTERMATH_GUARD, GIFTS, MARCH_TIME, Phase, Pick, Run, RunEvent, SHELF, START_HEARTS, SlotAction, WaveReport, wave_title,
};
use crate::scene::{self, SHELF_Y, SHELF_Z, mouse_x, shelf_x, toy_x};
use crate::units::{LINE_CAP, MAX_COPIES, Member, Mouse, MouseKind, Toy, ToyKind, Trinket};

const WHITE: [f32; 3] = [1.0, 1.0, 1.0];
const CONFETTI: [[f32; 3]; 5] = [
    [1.0, 0.24, 0.30],
    [1.0, 0.82, 0.22],
    [0.20, 0.92, 0.54],
    [0.42, 0.86, 1.0],
    [1.0, 0.98, 0.92],
];
const GOLD_SPARKS: [[f32; 3]; 2] = [[1.0, 0.84, 0.3], [1.0, 0.96, 0.7]];
const HEAL_SPARKS: [[f32; 3]; 2] = [[0.4, 1.0, 0.6], [0.8, 1.0, 0.85]];
const FLUFF: [[f32; 3]; 2] = [[0.7, 0.68, 0.72], [0.9, 0.88, 0.9]];
const SMOKE: [[f32; 3]; 2] = [[0.35, 0.33, 0.36], [0.6, 0.58, 0.6]];
const FLOOR_Y: f32 = 0.03;
const FOV_WIDE: f32 = 0.77;
/// Tall screens look down the parade through a longer lens, so the far mice stay readable.
const FOV_TALL: f32 = 0.5;
/// How far back the mice loiter while the player is still planning.
const AT_EASE: f32 = 1.3;
const BEST_SCORE_KEY: &str = "nutcracker-parade.best-score";
const BEST_WAVE_KEY: &str = "nutcracker-parade.best-wave";

struct Spark {
    pos: Vec3,
    vel: Vec3,
    color: [f32; 3],
    scale: f32,
    ttl: f32,
    max_ttl: f32,
    gravity: f32,
    spin_phase: f32,
}

struct Popup {
    pos: Vec3,
    html: String,
    class: &'static str,
    ttl: f32,
    max_ttl: f32,
}

/// The on-screen stand-in for one battle unit: where it is drawn and what it is in the middle of.
struct Viz {
    id: u32,
    side: Side,
    kind: UnitKind,
    x: f32,
    /// Seconds since it last swung / did its trick / twirled (large = idle).
    lunge: f32,
    trick: f32,
    twirl: f32,
    flash: f32,
    glow: f32,
    spawn: f32,
}

struct Ghost {
    kind: UnitKind,
    x: f32,
    scale: f32,
    age: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum ShotKind {
    Ball,
    Cheese,
    Bullet,
}

struct Shot {
    from: Vec3,
    to: Vec3,
    age: f32,
    dur: f32,
    arc: f32,
    kind: ShotKind,
}

/// Something on screen that answers a tap.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Shelf(usize),
    Slot(usize),
    Mouse(usize),
}

struct Hotspot {
    x: f32,
    y: f32,
    radius: f32,
    target: Target,
}

struct Meshes {
    room: GpuMesh,
    toys: Vec<GpuMesh>,
    mice: Vec<GpuMesh>,
    halo: GpuMesh,
    gift: GpuMesh,
    ribbon: GpuMesh,
    ring: GpuMesh,
    disc: GpuMesh,
    arrow: GpuMesh,
    bulb: GpuMesh,
    ball: GpuMesh,
    cheese: GpuMesh,
    spark: GpuMesh,
    star: GpuMesh,
    heart: GpuMesh,
}

struct HudRefs {
    pins: Option<HtmlElement>,
    status: Option<HtmlElement>,
    overlay: Option<HtmlElement>,
    card: Option<HtmlElement>,
    mute_btn: Option<HtmlElement>,
    go_btn: Option<HtmlElement>,
}

#[derive(Clone, Copy)]
struct Camera {
    yaw: f32,
    pitch: f32,
    dist: f32,
    target: Vec3,
    fov: f32,
}

impl Camera {
    fn offset(&self) -> Vec3 {
        Vec3::new(-self.yaw.sin() * self.pitch.cos(), self.pitch.sin(), self.yaw.cos() * self.pitch.cos())
    }

    fn pos(&self) -> Vec3 {
        self.target + self.offset() * self.dist
    }

    fn view_proj(&self, aspect: f32) -> Mat4 {
        let proj = glam::camera::rh::proj::opengl::perspective(self.fov, aspect, 0.1, 220.0);
        let view = glam::camera::rh::view::look_at_mat4(self.pos(), self.target, Vec3::Y);
        proj * view
    }
}

/// Everything about how one figure is posed this frame.
struct Pose {
    pos: Vec3,
    yaw: f32,
    scale: f32,
    lean: f32,
    squash: f32,
    tint: [f32; 3],
    emissive: f32,
}

impl Pose {
    fn at(pos: Vec3) -> Self {
        Self { pos, yaw: 0.0, scale: 1.0, lean: 0.0, squash: 1.0, tint: WHITE, emissive: 0.08 }
    }
}

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    hud: HudRefs,
    renderer: Renderer,
    audio: SynthAudio,
    meshes: Meshes,
    tree_bulbs: Vec<(Vec3, usize)>,

    run: Run,
    runs: u64,
    best_score: u32,
    best_wave: u32,
    new_best: bool,
    timestep: FixedTimestep,
    last_tap_ms: f64,
    last_time_ms: Option<f64>,
    time: f32,
    /// `?demo` in the URL lets the autopilot play: handy for previews.
    demo: bool,
    /// Started from `?wave=N`: a bot built this line, so nothing counts toward the saved bests.
    preview: bool,
    demo_wait: f32,
    demo_rng: Rng,
    /// A mouse the player tapped to read about.
    inspect: Option<usize>,
    /// What phase the big button last saw, and when it changed: a double tap must not skip one.
    seen_phase: std::mem::Discriminant<Phase>,
    phase_since_ms: f64,
    /// Skipping unspent picks takes a second, confirming press.
    skip_armed: bool,

    cam: Camera,
    cam_ready: bool,
    cam_right: Vec3,
    cam_up: Vec3,
    cam_fwd: Vec3,
    cam_shake: f32,
    /// 0 = wide screen, side-on view; 1 = tall screen, looking down the parade from behind.
    tall: f32,

    viz: Vec<Viz>,
    ghosts: Vec<Ghost>,
    shots: Vec<Shot>,
    sparks: Vec<Spark>,
    popups: Vec<Popup>,
    hotspots: Vec<Hotspot>,
    fx_rng: Rng,
    /// A little bounce for each line slot when something lands on it.
    slot_pop: [f32; LINE_CAP],
    ease: f32,

    last_hud_pins: String,
    last_hud_status: String,
    last_overlay_html: String,
    last_card_html: String,
    last_go: String,
}

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// 0 → 1 → 0 over u in 0..1.
fn bump(u: f32) -> f32 {
    if (0.0..1.0).contains(&u) { (u * PI).sin() } else { 0.0 }
}

fn lerp(a: f32, b: f32, u: f32) -> f32 {
    a + (b - a) * u
}

fn mix3(a: [f32; 3], b: [f32; 3], u: f32) -> [f32; 3] {
    [lerp(a[0], b[0], u), lerp(a[1], b[1], u), lerp(a[2], b[2], u)]
}

fn stars(n: u8) -> String {
    "★".repeat(n as usize)
}

fn toy_label(toy: Toy) -> String {
    if toy.copies >= MAX_COPIES {
        format!("{} ★★★ MAX", toy.kind.name())
    } else {
        format!("{} {}", toy.kind.name(), stars(toy.star()))
    }
}

/// A name short enough to sit under a figure.
fn short_name(kind: ToyKind) -> &'static str {
    match kind {
        ToyKind::Soldier => "Soldier",
        ToyKind::Nutcracker => "Nutcracker",
        ToyKind::Cannon => "Cannon",
        ToyKind::Teddy => "Teddy",
        ToyKind::Jack => "Jack",
        ToyKind::Drummer => "Drummer",
        ToyKind::Ballerina => "Ballerina",
        ToyKind::Angel => "Angel",
        ToyKind::Doll => "Doll",
        ToyKind::Robot => "Robot",
        ToyKind::Horse => "Horse",
        ToyKind::Gingerbread => "Gingerbread",
    }
}

fn stats(atk: i32, hp: i32) -> String {
    format!("⚔{atk} ♥{hp}")
}

fn unit_height(kind: UnitKind) -> f32 {
    match kind {
        UnitKind::Toy(k) => scene::toy_height(k),
        UnitKind::Mouse(k) => scene::mouse_height(k),
    }
}

/// How much smaller each nested doll is than the one it came out of.
fn mini_scale(mini: u8) -> f32 {
    [1.0, 0.74, 0.56, 0.44][mini.min(3) as usize]
}

fn load_u32(window: &Window, key: &str) -> u32 {
    window
        .local_storage()
        .ok()
        .flatten()
        .and_then(|s| s.get_item(key).ok().flatten())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

fn save_u32(window: &Window, key: &str, value: u32) {
    if let Ok(Some(storage)) = window.local_storage() {
        let _ = storage.set_item(key, &value.to_string());
    }
}

fn url_number(url: &str, key: &str) -> Option<u64> {
    let query = url.split('?').nth(1)?;
    let tail = query.split('&').find_map(|pair| pair.strip_prefix(&format!("{key}=")))?;
    let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// World position of a trinket's place on the shelf (the three sit in the middle).
fn gift_x(slot: usize) -> f32 {
    shelf_x(slot + (SHELF - GIFTS) / 2)
}

impl AppState {
    fn new(window: Window, canvas: HtmlCanvasElement) -> Result<Self, String> {
        let document = window
            .document()
            .ok_or_else(|| "window has no document".to_string())?;
        let get_el = |id: &str| {
            document
                .get_element_by_id(id)
                .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        };

        // The one big button: next phase, hurry the battle, carry on.
        let go_btn = document
            .create_element("button")
            .ok()
            .and_then(|e| e.dyn_into::<HtmlElement>().ok());
        if let (Some(btn), Some(body)) = (&go_btn, document.body()) {
            btn.set_id("parade-go");
            btn.set_class_name("parade-go");
            let _ = btn.set_attribute("type", "button");
            let _ = body.append_child(btn);
        }
        let hud = HudRefs {
            pins: get_el("hud-pins"),
            status: get_el("hud-status"),
            overlay: get_el("hud-bubbles"),
            card: get_el("hud-scoreboard"),
            mute_btn: get_el("btn-mute"),
            go_btn,
        };
        if let Some(reset_btn) = get_el("btn-reset") {
            reset_btn.set_text_content(Some("New Parade"));
        }
        if let Some(btn) = get_el("btn-alley") {
            let _ = btn.set_attribute("style", "display:none");
        }
        if let Some(card) = &hud.card {
            let _ = card.set_attribute("aria-label", "Parade orders");
            let _ = card.set_attribute("aria-live", "polite");
        }
        if let Some(body) = document.body() {
            body.set_class_name("toy-page toy-minimal-hud toy-parade");
        }

        let url = document.url().unwrap_or_default();
        let demo = url.contains("?demo") || url.contains("&demo");
        let seed = url_number(&url, "seed").unwrap_or_else(|| js_sys::Date::now() as u64);
        let start_wave = url_number(&url, "wave").unwrap_or(1).clamp(1, 20) as u32;

        let renderer = Renderer::from_canvas(&canvas)?;
        let up = |data| renderer.upload_mesh(&data);
        let mut toys = Vec::new();
        for kind in ToyKind::MODELS {
            toys.push(up(scene::build_toy(kind))?);
        }
        let mut mice = Vec::new();
        for kind in MouseKind::ALL {
            mice.push(up(scene::build_mouse_kind(kind))?);
        }
        let meshes = Meshes {
            room: up(scene::build_room())?,
            toys,
            mice,
            halo: up(scene::build_halo())?,
            gift: up(scene::build_gift())?,
            ribbon: up(scene::build_ribbon())?,
            ring: up(scene::build_ring(0.80))?,
            disc: up(scene::build_disc())?,
            arrow: up(scene::build_arrow())?,
            bulb: up(scene::build_bulb())?,
            ball: up(scene::build_ball())?,
            cheese: up(scene::build_cheese())?,
            spark: up(scene::build_spark())?,
            star: up(scene::build_star())?,
            heart: up(scene::build_heart())?,
        };

        let mut run = Run::new(seed);
        let mut demo_rng = Rng::new(seed ^ 0xABCD);
        if start_wave > 1 {
            // Debug/preview shortcut: let the autopilot march to the requested wave.
            let mut guard = 0;
            while (run.wave < start_wave || run.phase != Phase::Recruit) && guard < 5_000 {
                // The preview bot cannot lose: it just replays a wave with more picks.
                run.hearts = START_HEARTS;
                if !ai::advance(&mut run, ai::Drafter::Planner, &mut demo_rng) {
                    break;
                }
                guard += 1;
            }
            run.hearts = START_HEARTS;
            run.score = 0;
            run.drain_events();
        }

        let best_score = load_u32(&window, BEST_SCORE_KEY);
        let best_wave = load_u32(&window, BEST_WAVE_KEY);
        Ok(Self {
            window,
            canvas,
            hud,
            renderer,
            audio: SynthAudio::new(),
            meshes,
            tree_bulbs: scene::tree_bulbs(),
            run,
            runs: 0,
            best_score,
            best_wave,
            new_best: false,
            timestep: FixedTimestep::new(1.0 / 120.0),
            last_tap_ms: -1000.0,
            last_time_ms: None,
            time: 0.0,
            demo,
            preview: start_wave > 1,
            demo_wait: 0.0,
            demo_rng,
            inspect: None,
            seen_phase: std::mem::discriminant(&Phase::Title),
            phase_since_ms: -1000.0,
            skip_armed: false,
            cam: Camera { yaw: 0.0, pitch: 0.4, dist: 14.0, target: Vec3::new(0.0, 1.0, -0.5), fov: FOV_WIDE },
            cam_ready: false,
            cam_right: Vec3::X,
            cam_up: Vec3::Y,
            cam_fwd: Vec3::Z,
            cam_shake: 0.0,
            tall: 0.0,
            viz: Vec::new(),
            ghosts: Vec::new(),
            shots: Vec::new(),
            sparks: Vec::with_capacity(300),
            popups: Vec::new(),
            hotspots: Vec::new(),
            fx_rng: Rng::new(2026_1225),
            slot_pop: [0.0; LINE_CAP],
            ease: 1.0,
            last_hud_pins: String::new(),
            last_hud_status: String::new(),
            last_overlay_html: String::new(),
            last_card_html: String::new(),
            last_go: String::new(),
        })
    }

    fn new_run(&mut self) {
        self.runs += 1;
        let seed = (js_sys::Date::now() as u64) ^ self.runs.wrapping_mul(0x9E37_79B9);
        self.run = Run::new(seed);
        self.new_best = false;
        self.preview = false;
        self.inspect = None;
        self.viz.clear();
        self.ghosts.clear();
        self.shots.clear();
        self.sparks.clear();
        self.popups.clear();
        self.cam_shake = 0.0;
        self.demo_wait = 0.0;
        self.timestep.reset();
    }

    fn restart(&mut self) {
        self.audio.unlock();
        self.new_run();
        self.note(1, 440.0, 520.0, 0.0, 0.08, 0.12);
    }

    fn toggle_mute(&mut self) {
        let muted = self.audio.toggle_mute();
        if let Some(btn) = &self.hud.mute_btn {
            btn.set_text_content(Some(if muted { "SFX: OFF" } else { "SFX: ON" }));
        }
    }

    // --- Sound ------------------------------------------------------------------------------

    fn note(&mut self, wave: u8, f0: f32, f1: f32, delay: f64, dur: f64, gain: f32) {
        self.audio.play_note(wave, f0, f1, delay, dur, gain);
    }

    fn noise(&mut self, freq: f32, q: f32, delay: f64, dur: f64, gain: f32) {
        self.audio.play_noise(freq, q, delay, dur, gain);
    }

    fn sfx_hit(&mut self, style: Style) {
        let jitter = self.fx_rng.range_f32(0.92, 1.08);
        match style {
            Style::Melee | Style::Lash => {
                self.noise(1300.0 * jitter, 2.5, 0.0, 0.06, 0.10);
                self.note(0, 300.0 * jitter, 180.0, 0.0, 0.05, 0.07);
            }
            Style::Shot => {
                self.noise(2600.0, 3.0, 0.0, 0.04, 0.12);
                self.note(3, 240.0, 110.0, 0.0, 0.06, 0.05);
            }
            Style::Shell | Style::Boom => {
                self.note(0, 150.0, 38.0, 0.0, 0.28, 0.22);
                self.noise(380.0, 0.9, 0.0, 0.26, 0.16);
            }
            Style::Cheese => {
                self.note(0, 520.0 * jitter, 240.0, 0.0, 0.09, 0.07);
                self.noise(500.0, 1.0, 0.05, 0.08, 0.07);
            }
            Style::Sweep => {
                self.noise(900.0, 0.8, 0.0, 0.20, 0.16);
                self.note(2, 140.0, 70.0, 0.04, 0.18, 0.08);
            }
        }
    }

    fn sfx_squeak(&mut self, big: bool) {
        let f = if big { 620.0 } else { self.fx_rng.range_f32(1500.0, 2100.0) };
        self.note(1, f, f * 1.5, 0.0, 0.07, 0.07);
        self.note(1, f * 1.4, f * 0.8, 0.06, 0.10, 0.06);
    }

    // --- Effects ----------------------------------------------------------------------------

    fn spawn_sparks(&mut self, origin: Vec3, count: usize, palette: &[[f32; 3]], speed: f32, up_bias: f32, gravity: f32) {
        for i in 0..count {
            if self.sparks.len() >= 300 {
                self.sparks.remove(0);
            }
            let ang = self.fx_rng.range_f32(0.0, TAU);
            let spd = self.fx_rng.range_f32(0.35, 1.0) * speed;
            let life = self.fx_rng.range_f32(0.45, 1.0);
            self.sparks.push(Spark {
                pos: origin,
                vel: Vec3::new(ang.cos() * spd, self.fx_rng.range_f32(0.2, 1.0) * spd + up_bias, ang.sin() * spd),
                color: palette[i % palette.len()],
                scale: self.fx_rng.range_f32(0.6, 1.4),
                ttl: life,
                max_ttl: life,
                gravity,
                spin_phase: self.fx_rng.range_f32(0.0, TAU),
            });
        }
    }

    fn push_popup(&mut self, pos: Vec3, html: String, class: &'static str, ttl: f32) {
        if self.popups.len() >= 16 {
            self.popups.remove(0);
        }
        // Battles can be hurried: popups keep pace so they never pile up.
        let ttl = if self.run.fast { ttl * 0.6 } else { ttl };
        self.popups.push(Popup { pos, html, class, ttl, max_ttl: ttl });
    }

    fn viz_pos(&self, id: u32) -> Option<(Vec3, UnitKind)> {
        self.viz
            .iter()
            .find(|v| v.id == id)
            .map(|v| (Vec3::new(v.x, 0.0, 0.0), v.kind))
    }

    fn slot_x(side: Side, slot: usize) -> f32 {
        match side {
            Side::Toys => toy_x(slot as f32),
            Side::Mice => mouse_x(slot as f32),
        }
    }

    // --- Input ------------------------------------------------------------------------------

    /// The big button (also Space / Enter).
    fn press_go(&mut self, now_ms: f64) {
        if now_ms - self.last_tap_ms < 40.0 {
            return;
        }
        self.last_tap_ms = now_ms;
        self.audio.unlock();
        // The button changes meaning with the phase: a quick second tap is not for the new one.
        if now_ms - self.phase_since_ms < 550.0 {
            return;
        }
        if let Phase::GameOver { t } = self.run.phase {
            if t > 1.2 {
                // Straight back to a fresh shelf: the title card has been read already.
                self.restart();
                self.run.go();
            }
            return;
        }
        self.inspect = None;
        if self.would_skip() && !self.skip_armed {
            self.skip_armed = true;
            self.note(1, 520.0, 440.0, 0.0, 0.08, 0.07);
            return;
        }
        self.skip_armed = false;
        self.run.go();
    }

    /// Whether the big button would throw away picks the player still has.
    fn would_skip(&self) -> bool {
        let run = &self.run;
        match run.phase {
            Phase::Recruit => run.toy_count() > 0 && run.picks_left > 0 && run.shelf.iter().flatten().count() > 0,
            Phase::Equip => run.gift_picks_left > 0,
            _ => false,
        }
    }

    /// A tap on the playfield at canvas position (x, y) in CSS pixels.
    fn press_at(&mut self, x: f32, y: f32, now_ms: f64) {
        if self.run.phase == Phase::Battle {
            // Nothing to do but watch (the button and Space change the speed).
            return;
        }
        if !self.run.planning() {
            // Title and result cards: any tap carries on.
            return self.press_go(now_ms);
        }
        if now_ms - self.last_tap_ms < 40.0 {
            return;
        }
        self.last_tap_ms = now_ms;
        self.audio.unlock();
        let hit = self
            .hotspots
            .iter()
            .map(|h| (((h.x - x).powi(2) + (h.y - y).powi(2)).sqrt() / h.radius, h.target))
            .filter(|(d, _)| *d <= 1.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, t)| t);
        self.act(hit);
    }

    fn act(&mut self, target: Option<Target>) {
        self.skip_armed = false;
        match target {
            Some(Target::Shelf(i)) => {
                self.inspect = None;
                self.run.tap_shelf(i);
            }
            Some(Target::Slot(i)) => {
                self.inspect = None;
                self.run.tap_slot(i);
            }
            Some(Target::Mouse(i)) => {
                self.inspect = if self.inspect == Some(i) { None } else { Some(i) };
                self.note(1, 700.0, 620.0, 0.0, 0.05, 0.05);
            }
            None => {
                // A tap on nothing puts down whatever was picked up.
                self.inspect = None;
                if self.run.picked.take().is_some() {
                    self.note(0, 300.0, 220.0, 0.0, 0.06, 0.06);
                }
            }
        }
    }

    fn on_key_down(&mut self, ev: &KeyboardEvent, now_ms: f64) {
        if ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        let key = ev.key();
        let go_key = matches!(key.as_str(), " " | "Enter");
        if ev.repeat() {
            if go_key {
                ev.prevent_default();
            }
            return;
        }
        let planning = self.run.planning();
        let shelf_key = "asdfg".find(&key.to_ascii_lowercase()).filter(|_| key.len() == 1);
        let slot_key = "12345".find(key.as_str()).filter(|_| key.len() == 1);
        match key.as_str() {
            _ if go_key => {
                ev.prevent_default();
                self.press_go(now_ms);
            }
            "r" | "R" => self.restart(),
            "m" | "M" => self.toggle_mute(),
            "Escape" => self.act(None),
            _ if planning && slot_key.is_some() => {
                self.audio.unlock();
                self.act(slot_key.map(Target::Slot));
            }
            _ if planning && shelf_key.is_some() => {
                self.audio.unlock();
                // In phase two the three trinkets answer to the first three shelf keys.
                let limit = if self.run.phase == Phase::Equip { GIFTS } else { SHELF };
                if let Some(i) = shelf_key.filter(|i| *i < limit) {
                    self.act(Some(Target::Shelf(i)));
                }
            }
            _ => {}
        }
    }

    /// The `?demo` autopilot taps like a player would, one thing at a time.
    fn demo_drive(&mut self, dt: f32) {
        self.demo_wait += dt;
        match self.run.phase {
            Phase::Title if self.demo_wait > 1.5 => {
                self.demo_wait = 0.0;
                self.run.go();
            }
            Phase::Recruit | Phase::Equip if self.demo_wait > 0.75 => {
                self.demo_wait = 0.0;
                if let Some(action) = ai::next_action(&self.run, ai::Drafter::Planner, &mut self.demo_rng) {
                    ai::apply(&mut self.run, action);
                }
            }
            Phase::Aftermath { t, .. } if t > 2.6 => {
                self.demo_wait = 0.0;
                self.run.go();
            }
            Phase::GameOver { t } if t > 5.0 => self.new_run(),
            _ => {}
        }
    }

    // --- Events -----------------------------------------------------------------------------

    fn start_battle_viz(&mut self) {
        self.viz.clear();
        self.ghosts.clear();
        self.shots.clear();
        let Some(battle) = &self.run.battle else { return };
        for side in [Side::Toys, Side::Mice] {
            for (i, u) in battle.line(side).iter().enumerate() {
                self.viz.push(Viz {
                    id: u.id,
                    side,
                    kind: u.kind,
                    x: Self::slot_x(side, i),
                    lunge: 9.0,
                    trick: 9.0,
                    twirl: 9.0,
                    flash: 0.0,
                    glow: 0.0,
                    spawn: 1.0,
                });
            }
        }
    }

    fn handle_events(&mut self) {
        for ev in self.run.drain_events() {
            match ev {
                RunEvent::DraftOpened { .. } => {
                    self.viz.clear();
                    self.ghosts.clear();
                    self.shots.clear();
                    self.note(1, 523.25, 523.25, 0.0, 0.10, 0.08);
                    self.note(1, 659.25, 659.25, 0.08, 0.14, 0.08);
                }
                RunEvent::EquipOpened => {
                    self.note(1, 659.25, 659.25, 0.0, 0.10, 0.08);
                    self.note(1, 783.99, 783.99, 0.08, 0.14, 0.08);
                    for g in 0..GIFTS {
                        self.spawn_sparks(Vec3::new(gift_x(g), SHELF_Y + 0.5, SHELF_Z), 8, &GOLD_SPARKS, 2.0, 1.5, 4.0);
                    }
                }
                RunEvent::Picked(_) => self.note(1, 660.0, 880.0, 0.0, 0.06, 0.08),
                RunEvent::PutBack => self.note(0, 300.0, 220.0, 0.0, 0.06, 0.06),
                RunEvent::Refused => self.noise(300.0, 1.0, 0.0, 0.04, 0.05),
                RunEvent::Placed { slot, action, toy } => {
                    let at = Vec3::new(toy_x(slot as f32), 0.0, 0.0);
                    self.slot_pop[slot] = 1.0;
                    if action == SlotAction::Merge {
                        self.spawn_sparks(at + Vec3::Y * 0.8, 22, &GOLD_SPARKS, 3.2, 2.2, 5.0);
                        let label = if toy.copies >= MAX_COPIES { "MAX!".to_string() } else { stars(toy.star()) };
                        self.push_popup(
                            at + Vec3::Y * (scene::toy_height(toy.kind) + 0.5),
                            format!("{label}<small>{}</small>", stats(toy.atk(), toy.max_hp())),
                            "score-pop tone-big",
                            1.3,
                        );
                        self.audio.play_chimney_chime(toy.copies as u32, true);
                    } else {
                        self.spawn_sparks(at + Vec3::Y * 0.1, 8, &FLUFF, 1.8, 0.6, 4.0);
                        self.note(0, 160.0, 70.0, 0.0, 0.10, 0.16);
                        self.noise(300.0, 1.2, 0.0, 0.05, 0.08);
                    }
                }
                RunEvent::Swapped { a, b } => {
                    self.slot_pop[a] = 0.7;
                    self.slot_pop[b] = 0.7;
                    self.note(0, 220.0, 330.0, 0.0, 0.08, 0.10);
                }
                RunEvent::Equipped { slot, trinket } => {
                    let kind = self.run.line[slot].map(|m| m.toy.kind).unwrap_or(ToyKind::Soldier);
                    let at = Vec3::new(toy_x(slot as f32), scene::toy_height(kind), 0.0);
                    self.slot_pop[slot] = 1.0;
                    self.spawn_sparks(at, 18, &[trinket.color(), [1.0, 1.0, 1.0]], 2.6, 2.0, 5.0);
                    self.push_popup(at + Vec3::Y * 0.5, trinket.name().to_string(), "score-pop tone-big", 1.3);
                    self.audio.play_chimney_chime(2, true);
                }
                RunEvent::MarchStarted => self.audio.play_fanfare(FanfareKind::Spare),
                RunEvent::BattleStarted => self.start_battle_viz(),
                RunEvent::Battle(ev) => self.handle_battle_event(ev),
                RunEvent::WaveEnded(report) => self.wave_ended(report),
                RunEvent::GameOver => {
                    self.audio.play_fanfare(FanfareKind::Gutter);
                    self.record_best();
                }
            }
        }
    }

    fn record_best(&mut self) {
        if self.demo || self.preview {
            return;
        }
        if self.run.score > self.best_score {
            self.best_score = self.run.score;
            self.new_best = true;
            save_u32(&self.window, BEST_SCORE_KEY, self.best_score);
        }
        if self.run.cleared > self.best_wave {
            self.best_wave = self.run.cleared;
            save_u32(&self.window, BEST_WAVE_KEY, self.best_wave);
        }
    }

    fn wave_ended(&mut self, report: WaveReport) {
        self.record_best();
        if report.crowned {
            self.audio.play_fanfare(FanfareKind::Strike);
            self.audio.play_fanfare(FanfareKind::GameOver);
            for i in 0..6 {
                let p = Vec3::new(self.fx_rng.range_f32(-5.0, 5.0), 2.5 + i as f32 * 0.3, self.fx_rng.range_f32(-1.5, 1.0));
                self.spawn_sparks(p, 30, &CONFETTI, 5.0, 2.0, 5.0);
            }
        } else if report.won {
            self.audio.play_fanfare(FanfareKind::Strike);
            self.spawn_sparks(Vec3::new(toy_x(1.5), 2.2, 0.0), 40, &CONFETTI, 4.5, 2.5, 6.0);
        } else {
            self.audio.play_fanfare(FanfareKind::Gutter);
            self.cam_shake = 0.12;
        }
    }

    fn handle_battle_event(&mut self, ev: BattleEvent) {
        match ev {
            BattleEvent::Clash { toy, mouse } => {
                for v in self.viz.iter_mut().filter(|v| v.id == toy || v.id == mouse) {
                    v.lunge = 0.0;
                }
            }
            BattleEvent::Trick { unit, side, slot, name } => {
                let (pos, height) = match self.viz_pos(unit) {
                    Some((pos, kind)) => (pos, unit_height(kind)),
                    None => (Vec3::new(Self::slot_x(side, slot), 0.0, 0.0), 1.2),
                };
                if let Some(v) = self.viz.iter_mut().find(|v| v.id == unit) {
                    v.trick = 0.0;
                }
                if !name.is_empty() {
                    let class = if side == Side::Toys { "score-pop tone-big" } else { "score-pop tone-bad" };
                    self.push_popup(pos + Vec3::Y * (height + 0.75), name.to_string(), class, 1.1);
                }
                match side {
                    Side::Toys => {
                        self.note(1, 783.99, 783.99, 0.0, 0.08, 0.07);
                        self.note(1, 1046.5, 1046.5, 0.06, 0.12, 0.06);
                    }
                    Side::Mice => self.sfx_squeak(true),
                }
            }
            BattleEvent::Hit { source, target, damage, style, blunted } => {
                let Some((tpos, tkind)) = self.viz_pos(target) else { return };
                let target_side = self.viz.iter().find(|v| v.id == target).map(|v| v.side);
                let head = tpos + Vec3::Y * unit_height(tkind);
                let from = source.and_then(|a| self.viz_pos(a));
                if let Some(v) = self.viz.iter_mut().find(|v| v.id == target) {
                    v.flash = 1.0;
                }
                let dur = if self.run.fast { 0.5 } else { 1.0 };
                match (style, from) {
                    (Style::Shell, Some((fpos, _))) => {
                        self.shots.push(Shot { from: fpos + Vec3::new(0.5, 0.9, 0.0), to: tpos + Vec3::Y * 0.5, age: 0.0, dur: 0.3 * dur, arc: 1.8, kind: ShotKind::Ball });
                        self.spawn_sparks(fpos + Vec3::new(0.6, 0.9, 0.0), 6, &SMOKE, 1.4, 0.6, 1.0);
                        self.spawn_sparks(tpos + Vec3::Y * 0.5, 12, &SMOKE, 3.0, 1.0, 4.0);
                        self.cam_shake = self.cam_shake.max(0.05);
                    }
                    (Style::Cheese, Some((fpos, _))) => {
                        self.shots.push(Shot { from: fpos + Vec3::new(-0.3, 0.8, 0.0), to: head - Vec3::Y * 0.4, age: 0.0, dur: 0.3 * dur, arc: 2.2, kind: ShotKind::Cheese });
                    }
                    (Style::Shot, Some((fpos, _))) => {
                        self.shots.push(Shot { from: fpos + Vec3::new(0.8, 0.75, 0.24), to: tpos + Vec3::Y * 0.5, age: 0.0, dur: 0.14 * dur, arc: 0.5, kind: ShotKind::Bullet });
                        self.spawn_sparks(fpos + Vec3::new(0.85, 0.78, 0.24), 3, &GOLD_SPARKS, 1.2, 0.3, 1.0);
                    }
                    (Style::Boom, _) => {
                        self.spawn_sparks(tpos + Vec3::Y * 0.5, 14, &CONFETTI, 4.0, 2.0, 6.0);
                        self.cam_shake = self.cam_shake.max(0.09);
                    }
                    (Style::Sweep, _) => self.cam_shake = self.cam_shake.max(0.07),
                    (Style::Lash, _) => self.spawn_sparks(head - Vec3::Y * 0.3, 8, &[Trinket::Tinsel.color()], 2.6, 0.8, 5.0),
                    _ => {}
                }
                let palette: &[[f32; 3]] = if target_side == Some(Side::Mice) { &FLUFF } else { &GOLD_SPARKS };
                self.spawn_sparks(head - Vec3::Y * 0.4, 5, palette, 2.2, 0.8, 6.0);
                let class = if target_side == Some(Side::Toys) { "score-pop tone-bad" } else { "score-pop" };
                let jx = self.fx_rng.range_f32(-0.25, 0.25);
                let text = if blunted { format!("−{damage}<small>clink!</small>") } else { format!("−{damage}") };
                self.push_popup(head + Vec3::new(jx, 0.15, 0.0), text, class, 0.8);
                if blunted {
                    self.note(1, 2200.0, 1800.0, 0.0, 0.06, 0.05);
                }
                self.sfx_hit(style);
            }
            BattleEvent::Popped { target } => {
                if let Some((pos, kind)) = self.viz_pos(target) {
                    let mid = pos + Vec3::Y * (unit_height(kind) * 0.6);
                    self.spawn_sparks(mid, 14, &[Trinket::Bubble.color(), [1.0, 1.0, 1.0]], 3.0, 1.0, 3.0);
                    self.push_popup(pos + Vec3::Y * (unit_height(kind) + 0.4), "pop!<small>no damage</small>".into(), "score-pop tone-miss", 0.9);
                    self.noise(4200.0, 3.0, 0.0, 0.04, 0.14);
                }
            }
            BattleEvent::Buff { target, atk, hp } => {
                if let Some(v) = self.viz.iter_mut().find(|v| v.id == target) {
                    v.glow = 1.0;
                }
                if let Some((pos, kind)) = self.viz_pos(target) {
                    let side = self.viz.iter().find(|v| v.id == target).map(|v| v.side);
                    let text = match (atk, hp) {
                        (a, 0) => format!("+{a} ⚔"),
                        (0, h) => format!("+{h} ♥"),
                        (a, h) => format!("+{a}/+{h}"),
                    };
                    let class = if side == Some(Side::Toys) { "score-pop tone-heal" } else { "score-pop tone-bad" };
                    self.spawn_sparks(pos + Vec3::Y * 0.6, 8, &HEAL_SPARKS, 1.6, 1.6, 0.5);
                    self.push_popup(pos + Vec3::Y * (unit_height(kind) + 0.25), text, class, 1.0);
                }
                self.note(1, 880.0, 1100.0, 0.05, 0.12, 0.05);
            }
            BattleEvent::Mend { target, amount } => {
                if let Some(v) = self.viz.iter_mut().find(|v| v.id == target) {
                    v.glow = 1.0;
                }
                if let Some((pos, kind)) = self.viz_pos(target) {
                    self.spawn_sparks(pos + Vec3::Y * 0.6, 8, &HEAL_SPARKS, 1.6, 1.6, 0.5);
                    self.push_popup(pos + Vec3::Y * (unit_height(kind) + 0.25), format!("+{amount} ♥<small>cocoa</small>"), "score-pop tone-heal", 0.9);
                }
                self.note(1, 880.0, 880.0, 0.0, 0.16, 0.06);
            }
            BattleEvent::Faint { id, side } => {
                if let Some(i) = self.viz.iter().position(|v| v.id == id) {
                    let v = self.viz.remove(i);
                    let pos = Vec3::new(v.x, 0.6, 0.0);
                    let scale = self.viz_scale(v.id, v.kind);
                    self.ghosts.push(Ghost { kind: v.kind, x: v.x, scale, age: 0.0 });
                    match side {
                        Side::Mice => {
                            self.spawn_sparks(pos, 12, &FLUFF, 3.0, 1.6, 6.0);
                            self.sfx_squeak(matches!(v.kind, UnitKind::Mouse(MouseKind::Brute | MouseKind::King)));
                        }
                        Side::Toys => {
                            self.spawn_sparks(pos, 12, &GOLD_SPARKS, 3.0, 1.6, 7.0);
                            self.noise(900.0, 1.5, 0.0, 0.12, 0.12);
                            self.note(2, 300.0, 110.0, 0.0, 0.2, 0.06);
                        }
                    }
                }
            }
            BattleEvent::Summon { id, side, from } => {
                let Some(battle) = &self.run.battle else { return };
                let Some((_, slot, unit)) = battle.unit(id) else { return };
                let kind = unit.kind;
                // It pops up where its maker stands (or stood).
                let x = self.viz_pos(from).map(|(p, _)| p.x).unwrap_or(Self::slot_x(side, slot));
                self.viz.push(Viz { id, side, kind, x, lunge: 9.0, trick: 9.0, twirl: 9.0, flash: 0.0, glow: 0.6, spawn: 0.0 });
                self.spawn_sparks(Vec3::new(x, 0.5, 0.0), 14, &CONFETTI, 3.0, 2.0, 6.0);
                self.note(1, 520.0, 1040.0, 0.0, 0.12, 0.08);
            }
            BattleEvent::Twirl { id } => {
                if let Some(v) = self.viz.iter_mut().find(|v| v.id == id) {
                    v.twirl = 0.0;
                }
                self.note(1, 1318.5, 1568.0, 0.0, 0.10, 0.06);
                self.note(1, 1568.0, 2093.0, 0.08, 0.14, 0.05);
            }
            BattleEvent::Ended { .. } => {}
        }
    }

    // --- Frame ------------------------------------------------------------------------------

    fn frame(&mut self, now_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);
        self.time += raw_dt;
        let phase_now = std::mem::discriminant(&self.run.phase);
        if phase_now != self.seen_phase {
            self.seen_phase = phase_now;
            self.skip_armed = false;
            self.phase_since_ms = now_ms;
        }

        if self.demo {
            self.demo_drive(raw_dt);
        }
        let run = &mut self.run;
        self.timestep.advance(raw_dt, |dt| run.step(dt));
        self.handle_events();

        // Ease the mice forward for the march, back to their corner while planning.
        let ease_target = match self.run.phase {
            Phase::March { t } => 1.0 - smooth(t / (MARCH_TIME * 0.8)),
            Phase::Battle | Phase::Aftermath { .. } | Phase::GameOver { .. } => 0.0,
            _ => 1.0,
        };
        self.ease += (ease_target - self.ease) * (1.0 - (-10.0 * raw_dt).exp());

        self.update_viz(raw_dt);

        self.cam_shake = (self.cam_shake - raw_dt * 0.5).max(0.0);
        for p in &mut self.sparks {
            p.ttl -= raw_dt;
            p.vel.y -= p.gravity * raw_dt;
            p.pos += p.vel * raw_dt;
        }
        self.sparks.retain(|p| p.ttl > 0.0 && p.pos.y > 0.0);
        for p in &mut self.popups {
            p.ttl -= raw_dt;
        }
        self.popups.retain(|p| p.ttl > 0.0);
        for s in &mut self.shots {
            s.age += raw_dt;
        }
        self.shots.retain(|s| s.age < s.dur);
        for g in &mut self.ghosts {
            g.age += raw_dt;
        }
        self.ghosts.retain(|g| g.age < 0.7);

        // Winners throw confetti.
        if let Phase::Aftermath { won: true, .. } = self.run.phase {
            if self.fx_rng.next_f32() < raw_dt * 5.0 {
                let p = Vec3::new(self.fx_rng.range_f32(-5.0, 0.0), self.fx_rng.range_f32(1.5, 3.0), self.fx_rng.range_f32(-1.0, 1.0));
                self.spawn_sparks(p, 8, &CONFETTI, 3.0, 1.2, 5.0);
            }
        }

        self.sync_hud();
        let view_proj = self.render(raw_dt);
        self.sync_overlay(view_proj);
    }

    fn update_viz(&mut self, dt: f32) {
        let rate = if self.run.fast { 16.0 } else { 9.0 };
        let k = 1.0 - (-rate * dt).exp();
        if let Some(battle) = &self.run.battle {
            for v in &mut self.viz {
                if let Some(i) = battle.line(v.side).iter().position(|u| u.id == v.id) {
                    v.x += (Self::slot_x(v.side, i) - v.x) * k;
                }
                v.lunge += dt;
                v.trick += dt;
                v.twirl += dt;
                v.flash = (v.flash - dt * 4.0).max(0.0);
                v.glow = (v.glow - dt * 1.6).max(0.0);
                v.spawn = (v.spawn + dt * 4.0).min(1.0);
            }
        }
        for p in &mut self.slot_pop {
            *p = (*p - dt * 2.5).max(0.0);
        }
    }

    fn viz_scale(&self, id: u32, kind: UnitKind) -> f32 {
        let mini = self.run.battle.as_ref().and_then(|b| b.unit(id)).map(|(_, _, u)| u.mini).unwrap_or(0);
        let base = match kind {
            UnitKind::Toy(_) => 1.0,
            UnitKind::Mouse(k) => scene::mouse_scale(k),
        };
        base * mini_scale(mini)
    }

    // --- HUD --------------------------------------------------------------------------------

    fn hearts(&self) -> String {
        (0..START_HEARTS).map(|i| if i < self.run.hearts { '♥' } else { '♡' }).collect()
    }

    fn go_label(&self) -> String {
        let run = &self.run;
        if self.skip_armed && self.would_skip() {
            return "Sure? Tap again to skip".to_string();
        }
        match run.phase {
            Phase::Title => "Start the parade ▸".to_string(),
            Phase::Recruit if run.toy_count() == 0 => String::new(),
            Phase::Recruit if run.picks_left > 0 && run.shelf.iter().flatten().count() > 0 => {
                let n = run.picks_left;
                format!("Skip {n} pick{} — trinkets ▸", if n == 1 { "" } else { "s" })
            }
            Phase::Recruit => "Next: trinkets ▸".to_string(),
            Phase::Equip if run.gift_picks_left > 0 => "Skip the trinket — fight ▸".to_string(),
            Phase::Equip => "To battle! ▸".to_string(),
            Phase::March { .. } => String::new(),
            Phase::Battle if run.fast => "▶ Normal speed".to_string(),
            Phase::Battle => "▶▶ Faster".to_string(),
            Phase::Aftermath { t, .. } if t < AFTERMATH_GUARD => String::new(),
            Phase::Aftermath { won: true, .. } => "Next wave ▸".to_string(),
            Phase::Aftermath { .. } if run.hearts == 0 => "Continue ▸".to_string(),
            Phase::Aftermath { .. } => "Rebuild and try again ▸".to_string(),
            Phase::GameOver { t } if t > 1.2 => "New parade ▸".to_string(),
            Phase::GameOver { .. } => String::new(),
        }
    }

    fn sync_hud(&mut self) {
        let run = &self.run;
        let hearts = self.hearts();
        let best = if self.best_score > 0 { self.best_score.to_string() } else { "—".into() };
        let pins = format!("Wave {} • {hearts} • Score {} • Best {best}", run.wave, run.score);
        if pins != self.last_hud_pins {
            if let Some(el) = &self.hud.pins {
                el.set_text_content(Some(&pins));
            }
            self.last_hud_pins = pins;
        }

        let lead = if self.canvas.client_width() < 620 {
            format!("{hearts} W{} • {} pts", run.wave, run.score)
        } else {
            format!("{hearts} W{}", run.wave)
        };
        let status = match (run.phase, run.picked) {
            (Phase::Title, _) => "Pick toys • line them up • hand out a trinket • watch them fight".to_string(),
            (Phase::Recruit, Some(Pick::Shelf(_))) => format!("{lead} • Now tap a spot on your line"),
            (Phase::Recruit | Phase::Equip, Some(Pick::Slot(_))) => format!("{lead} • Tap another spot to move it there"),
            (Phase::Recruit, None) if run.picks_left > 0 => {
                let n = run.picks_left;
                format!("{lead} • ① Tap a toy on the shelf ({n} pick{} left) — or two of yours to swap them", if n == 1 { "" } else { "s" })
            }
            (Phase::Recruit, None) => format!("{lead} • ① Tap two of your toys to swap them, then move on"),
            (Phase::Equip, Some(Pick::Shelf(_))) => format!("{lead} • Now tap the toy who should carry it"),
            (Phase::Equip, None) if run.gift_picks_left > 0 => format!("{lead} • ② Tap a trinket, then the toy to carry it"),
            (Phase::Equip, None) => format!("{lead} • ② Last chance to reorder — then to battle!"),
            (Phase::March { .. }, _) => format!("{lead} • To arms!"),
            (Phase::Battle, _) => format!("{lead} • ③ Sit back and watch — the toys fight on their own"),
            (Phase::Aftermath { t, won }, _) => {
                if t < AFTERMATH_GUARD {
                    if won { "Hurrah!".to_string() } else { "Oh no!".to_string() }
                } else {
                    format!("{lead} • Tap to carry on")
                }
            }
            (Phase::GameOver { t }, _) => {
                if t > 1.2 { "Tap for a new parade".to_string() } else { "The parade is over".to_string() }
            }
        };
        let status = if self.demo { format!("DEMO — the game is playing itself • {}", status.split(" • ").last().unwrap_or("")) } else { status };
        if status != self.last_hud_status {
            if let Some(el) = &self.hud.status {
                el.set_text_content(Some(&status));
            }
            self.last_hud_status = status;
        }

        let card = self.card_html();
        if card != self.last_card_html {
            if let Some(el) = &self.hud.card {
                el.set_inner_html(&card);
            }
            self.last_card_html = card;
        }

        let go = self.go_label();
        if go != self.last_go {
            if let Some(btn) = &self.hud.go_btn {
                btn.set_text_content(Some(&go));
                let quiet = matches!(self.run.phase, Phase::Battle)
                    || (self.run.phase == Phase::Recruit && self.run.picks_left > 0 && go.starts_with("Skip"))
                    || (self.run.phase == Phase::Equip && self.run.gift_picks_left > 0);
                btn.set_class_name(if quiet { "parade-go is-quiet" } else { "parade-go" });
                btn.set_hidden(go.is_empty());
            }
            self.last_go = go;
        }
    }

    /// A line about the most notable mouse in the coming wave.
    fn enemy_hint(&self) -> String {
        let order = [MouseKind::King, MouseKind::Brute, MouseKind::Bomber, MouseKind::Shield, MouseKind::Slinger, MouseKind::Pip, MouseKind::Mouse];
        // Prefer the kind this wave introduces (the earliest wave it appears in is this one).
        let seen_before = |k: MouseKind| (1..self.run.wave).any(|w| crate::run::wave_mice(w).iter().any(|m| m.kind == k));
        let present = |k: MouseKind| self.run.enemy.iter().any(|m| m.kind == k);
        order
            .iter()
            .find(|k| present(**k) && !seen_before(**k))
            .or_else(|| order.iter().find(|k| present(**k)))
            .map(|k| format!("<b>{}</b>: {}", k.name(), k.blurb()))
            .unwrap_or_default()
    }

    fn member_card(&self, m: Member, note: &str) -> String {
        let trinket = match m.trinket {
            // On a Nesting Doll the Key is simply one more doll inside.
            Some(Trinket::Key) if m.toy.kind == ToyKind::Doll => {
                format!("<div class=\"parade-foe\">Carrying <b>{}</b>: one more doll nested inside</div>", Trinket::Key.name())
            }
            Some(t) => format!("<div class=\"parade-foe\">Carrying <b>{}</b>: {}</div>", t.name(), t.blurb_at(m.toy.star())),
            None => String::new(),
        };
        format!(
            "<div class=\"parade-name\">{} <span class=\"parade-stats\">{}</span></div><div>{}</div>{trinket}{note}",
            toy_label(m.toy),
            stats(m.atk(), m.hp()),
            m.toy.blurb()
        )
    }

    fn mouse_card(&self, mouse: Mouse) -> String {
        format!(
            "<div class=\"parade-name is-mouse\">{} <span class=\"parade-stats\">{}</span></div><div>{}</div>",
            mouse.kind.name(),
            stats(mouse.atk(), mouse.max_hp()),
            mouse.kind.blurb()
        )
    }

    fn card_html(&self) -> String {
        let run = &self.run;
        let step = |n: u8, label: &str, now: bool| format!("<span class=\"parade-step{}\">{n} {label}</span>", if now { " is-now" } else { "" });
        let steps = |now: u8| {
            format!(
                "<div class=\"parade-steps\">{}{}{}</div>",
                step(1, "Line up", now == 1),
                step(2, "Trinket", now == 2),
                step(3, "Watch", now == 3)
            )
        };
        let wave_line = format!("<div class=\"parade-wave\">Wave {} — {}</div>", run.wave, wave_title(run.wave));
        match run.phase {
            Phase::Title => format!(
                "<div class=\"parade-card\"><div class=\"parade-title\">Nutcracker Parade</div>\
                 <div>The Mouse King's army is coming for the presents!</div>\
                 <ol class=\"parade-how\"><li><b>Pick toys</b> off the shelf and stand them in order — the front toy fights first</li>\
                 <li><b>Hand out a trinket</b> to one of them</li>\
                 <li><b>Watch</b>: every toy has a trick, and the tricks set each other off</li></ol>{}</div>",
                if self.best_wave > 0 {
                    format!("<div class=\"parade-wave\">Best: wave {} • {} points</div>", self.best_wave, self.best_score)
                } else {
                    String::new()
                }
            ),
            Phase::Recruit | Phase::Equip => {
                let now = if run.phase == Phase::Recruit { 1 } else { 2 };
                let body = if let Some(mouse) = self.inspect.and_then(|i| run.enemy.get(i)) {
                    self.mouse_card(*mouse)
                } else {
                    match (run.phase, run.picked) {
                        (Phase::Recruit, Some(Pick::Shelf(s))) => match run.shelf[s] {
                            Some(offer) => {
                                let owned = run.line.iter().flatten().any(|m| m.toy.kind == offer.kind && m.toy.copies < MAX_COPIES);
                                let note = if owned && run.toy_count() >= LINE_CAP {
                                    "<div class=\"parade-note\">You have one — tap it to MERGE. Any other toy you tap is SWAPPED OUT</div>"
                                } else if owned {
                                    "<div class=\"parade-note\">You have one — tap it to MERGE and grow it</div>"
                                } else if run.toy_count() >= LINE_CAP {
                                    "<div class=\"parade-note is-warn\">Line is full — the toy you tap is SWAPPED OUT for good</div>"
                                } else {
                                    ""
                                };
                                let gilded = if offer.copies > 1 { " <span class=\"parade-gilded\">counts as 2 copies</span>" } else { "" };
                                format!(
                                    "<div class=\"parade-name\">{}{gilded} <span class=\"parade-stats\">{}</span></div><div>{}</div>{note}",
                                    toy_label(offer.toy()),
                                    stats(offer.toy().atk(), offer.toy().max_hp()),
                                    offer.toy().blurb()
                                )
                            }
                            None => String::new(),
                        },
                        (Phase::Equip, Some(Pick::Shelf(g))) => match run.gifts[g] {
                            Some(t) => format!(
                                "<div class=\"parade-name\">{}</div><div>{}</div>{}",
                                t.name(),
                                t.blurb(),
                                if run.line.iter().flatten().any(|m| m.trinket.is_some()) {
                                    "<div class=\"parade-note is-warn\">A toy carries ONE trinket — a new one replaces the old</div>"
                                } else {
                                    ""
                                }
                            ),
                            None => String::new(),
                        },
                        (_, Some(Pick::Slot(i))) => run.line[i].map(|m| self.member_card(m, "")).unwrap_or_default(),
                        _ => format!("<div class=\"parade-foe is-plain\">{}</div>", self.enemy_hint()),
                    }
                };
                format!("<div class=\"parade-card\">{}{wave_line}{body}</div>", steps(now))
            }
            Phase::March { .. } => format!("<div class=\"parade-card\">{}{wave_line}</div>", steps(3)),
            Phase::Battle => String::new(),
            Phase::Aftermath { t, .. } if t < 0.7 => String::new(),
            Phase::Aftermath { .. } => {
                let Some(r) = run.last else { return String::new() };
                if r.crowned {
                    let stars_n = run.hearts.clamp(1, 3) as usize;
                    let star_str: String = (0..3).map(|i| if i < stars_n { '★' } else { '☆' }).collect();
                    format!(
                        "<div class=\"result-card\"><div class=\"result-stars\">{star_str}</div>\
                         <div class=\"parade-title\">The Mouse King is toppled!</div>\
                         <div class=\"result-score\">+{} • Score {}</div>\
                         <div class=\"result-new\">The presents are safe… but more mice are coming. How long can the parade hold?</div></div>",
                        r.points, run.score
                    )
                } else if r.won {
                    let flawless = if r.flawless { "<div class=\"result-new\">Flawless — not one toy toppled! +50</div>" } else { "" };
                    format!(
                        "<div class=\"result-card\"><div class=\"parade-title\">Wave {} cleared!</div>\
                         <div class=\"result-score\">+{} • Score {}</div>{flawless}\
                         <div>Your toys are mended and back in line.</div></div>",
                        r.wave, r.points, run.score
                    )
                } else {
                    let left = match run.hearts {
                        0 => "That was the last heart.".to_string(),
                        1 => "One heart left!".to_string(),
                        n => format!("{n} hearts left."),
                    };
                    let again = if run.hearts > 0 {
                        "<div>Same mice again — with three fresh picks and another trinket. Try a new order!</div>"
                    } else {
                        ""
                    };
                    format!(
                        "<div class=\"result-card\"><div class=\"parade-title\">The mice broke through!</div>\
                         <div class=\"result-lost\">♥ lost — {left}</div>{again}</div>"
                    )
                }
            }
            Phase::GameOver { .. } => {
                let best = if self.new_best {
                    "<div class=\"result-new\">New best score!</div>".to_string()
                } else {
                    format!("<div>Best: {} • furthest wave {}</div>", self.best_score, self.best_wave)
                };
                let crown = if run.crowned { "<div class=\"result-stars\">♛</div>" } else { "" };
                format!(
                    "<div class=\"result-card\">{crown}<div class=\"parade-title\">The parade is over</div>\
                     <div>Waves cleared: {}</div>\
                     <div class=\"result-score\">Score {}</div>{best}</div>",
                    run.cleared, run.score
                )
            }
        }
    }

    fn sync_overlay(&mut self, view_proj: Mat4) {
        let vw = self.canvas.client_width().max(1) as f32;
        let vh = self.canvas.client_height().max(1) as f32;
        let project = |world: Vec3| -> Option<(f32, f32)> {
            let clip = view_proj * Vec4::new(world.x, world.y, world.z, 1.0);
            if clip.w <= 0.1 {
                return None;
            }
            let ndc = clip.truncate() / clip.w;
            Some(((ndc.x * 0.5 + 0.5) * vw, (1.0 - (ndc.y * 0.5 + 0.5)) * vh))
        };
        let mut html = String::new();
        let mut hotspots: Vec<Hotspot> = Vec::new();
        let run = &self.run;

        // Tags are nudged down a row when they would sit on top of one another.
        let big = vw >= 1500.0 && vh >= 800.0;
        let char_w = if vw < 520.0 { 6.4 } else if big { 9.6 } else { 7.2 };
        let row = if big { 22.0 } else { 16.0 };
        let mut placed: Vec<(f32, f32, f32)> = Vec::new();
        let mut tag = |html: &mut String, pos: Vec3, text: &str, sub: &str, class: &str| {
            let Some((x, mut y)) = project(pos) else { return };
            let w = text.chars().count().max(sub.chars().count()) as f32 * char_w + 12.0;
            let rows = if sub.is_empty() { 1.0 } else { 1.8 };
            for _ in 0..3 {
                if placed.iter().any(|(px, py, pw)| (px - x).abs() < (pw + w) * 0.5 && (py - y).abs() < row * rows - 1.0) {
                    y += row;
                }
            }
            placed.push((x, y, w));
            let sub = if sub.is_empty() { String::new() } else { format!("<small>{sub}</small>") };
            html.push_str(&format!(
                r#"<div class="parade-tag {class}" style="left:{:.0}px;top:{:.0}px">{text}{sub}</div>"#,
                x.round(),
                y.round()
            ));
        };
        // How big a slot looks on screen decides how forgiving a tap is.
        let reach = |a: Vec3, b: Vec3| -> f32 {
            match (project(a), project(b)) {
                (Some(p), Some(q)) => (((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt() * 0.55).clamp(26.0, 90.0),
                _ => 30.0,
            }
        };
        let spot = |spots: &mut Vec<Hotspot>, pos: Vec3, radius: f32, target: Target| {
            if let Some((x, y)) = project(pos) {
                spots.push(Hotspot { x, y, radius, target });
            }
        };

        let planning = matches!(run.phase, Phase::Title | Phase::Recruit | Phase::Equip | Phase::March { .. });
        if planning {
            let slot_r = reach(Vec3::new(toy_x(0.0), 0.7, 0.0), Vec3::new(toy_x(1.0), 0.7, 0.0));
            for i in 0..LINE_CAP {
                let x = toy_x(i as f32);
                let feet = Vec3::new(x, -0.05, 0.75);
                if run.planning() {
                    // The figure, the ring it stands on and its tag all answer.
                    spot(&mut hotspots, Vec3::new(x, 0.65, 0.0), slot_r, Target::Slot(i));
                    spot(&mut hotspots, Vec3::new(x, 0.0, 0.35), slot_r, Target::Slot(i));
                    spot(&mut hotspots, feet, slot_r * 0.8, Target::Slot(i));
                }
                let action = if run.picked.is_some() { run.slot_action(i) } else { SlotAction::None };
                let word = match action {
                    SlotAction::Place if i == 0 => "FRONT",
                    SlotAction::Place => "HERE",
                    SlotAction::Squeeze => "SQUEEZE IN",
                    SlotAction::Merge => "MERGE",
                    SlotAction::Replace => "SWAP OUT",
                    SlotAction::Swap => "MOVE HERE",
                    SlotAction::Give if run.line[i].is_some_and(|m| m.trinket.is_some()) => "REPLACE",
                    SlotAction::Give => "GIVE",
                    SlotAction::Deselect | SlotAction::Select | SlotAction::None => "",
                };
                match run.line[i] {
                    Some(m) => {
                        let class = if run.picked == Some(Pick::Slot(i)) { "is-toy is-selected" } else { "is-toy" };
                        // What a merge would make of this toy, spelled out before the tap.
                        let merged = match (action, run.picked) {
                            (SlotAction::Merge, Some(Pick::Shelf(s))) => run.shelf[s].map(|offer| {
                                let grown = Member { toy: Toy { copies: (m.toy.copies + offer.copies).min(MAX_COPIES), ..m.toy }, ..m };
                                format!("MERGE → {} {}", stars(grown.toy.star()), stats(grown.atk(), grown.hp()))
                            }),
                            (SlotAction::Give, _) => m.trinket.map(|t| format!("LOSES {}", t.short().to_uppercase())),
                            (SlotAction::Replace, _) => Some(match m.trinket {
                                Some(t) => format!("THROWN OUT (+{})", t.short()),
                                None => "THROWN OUT".to_string(),
                            }),
                            _ => None,
                        };
                        let sub = match (&merged, word, m.trinket) {
                            (Some(text), ..) => text.as_str(),
                            (None, "", Some(t)) => t.short(),
                            (None, w, _) => w,
                        };
                        tag(&mut html, feet, &stats(m.atk(), m.hp()), sub, class);
                    }
                    None if !word.is_empty() => tag(&mut html, feet, word, "", "is-spot"),
                    None if run.planning() && run.toy_count() == 0 && i == 0 => tag(&mut html, feet, "front", "", "is-hint"),
                    None => {}
                }
            }
            let mouse_r = reach(Vec3::new(mouse_x(0.0), 0.5, 0.0), Vec3::new(mouse_x(1.0), 0.5, 0.0));
            for (i, m) in run.enemy.iter().enumerate() {
                let x = mouse_x(i as f32) + AT_EASE * self.ease;
                let class = if self.inspect == Some(i) { "is-mouse is-selected" } else { "is-mouse" };
                let name = if vw >= 900.0 { m.kind.name().trim_start_matches("The ") } else { "" };
                tag(&mut html, Vec3::new(x, -0.05, 0.75), &stats(m.atk(), m.max_hp()), name, class);
                if run.planning() {
                    spot(&mut hotspots, Vec3::new(x, 0.5, 0.0), mouse_r, Target::Mouse(i));
                    spot(&mut hotspots, Vec3::new(x, -0.05, 0.75), mouse_r * 0.8, Target::Mouse(i));
                }
            }
            let shelf_r = reach(Vec3::new(shelf_x(0), SHELF_Y, SHELF_Z), Vec3::new(shelf_x(1), SHELF_Y, SHELF_Z));
            let label_at = |x: f32| Vec3::new(x, SHELF_Y - 0.22, SHELF_Z + 0.6);
            if run.phase == Phase::Recruit {
                for slot in 0..SHELF {
                    let Some(offer) = run.shelf[slot] else { continue };
                    let class = if run.picked == Some(Pick::Shelf(slot)) { "is-offer is-selected" } else { "is-offer" };
                    let toy = offer.toy();
                    let name = if offer.copies > 1 { format!("{} ★★", short_name(offer.kind)) } else { short_name(offer.kind).to_string() };
                    tag(&mut html, label_at(shelf_x(slot)), &stats(toy.atk(), toy.max_hp()), &name, class);
                    spot(&mut hotspots, Vec3::new(shelf_x(slot), SHELF_Y + 0.6, SHELF_Z), shelf_r, Target::Shelf(slot));
                    spot(&mut hotspots, label_at(shelf_x(slot)), shelf_r * 0.8, Target::Shelf(slot));
                }
            } else if run.phase == Phase::Equip {
                for slot in 0..GIFTS {
                    let Some(trinket) = run.gifts[slot] else { continue };
                    let class = if run.picked == Some(Pick::Shelf(slot)) { "is-offer is-selected" } else { "is-offer" };
                    tag(&mut html, label_at(gift_x(slot)), trinket.name(), "", class);
                    spot(&mut hotspots, Vec3::new(gift_x(slot), SHELF_Y + 0.4, SHELF_Z), shelf_r, Target::Shelf(slot));
                    spot(&mut hotspots, label_at(gift_x(slot)), shelf_r * 0.8, Target::Shelf(slot));
                }
            }
        } else if let (Phase::Battle | Phase::Aftermath { .. }, Some(battle)) = (run.phase, &run.battle) {
            // Attack and health in numbers under every figure, as they change.
            for v in &self.viz {
                let Some((side, _, unit)) = battle.unit(v.id) else { continue };
                let class = if side == Side::Toys { "is-toy" } else { "is-mouse" };
                let sub = match unit.trinket {
                    Some(Trinket::Bubble) if !unit.bubble => "",
                    Some(Trinket::Cracker) if !unit.cracker => "",
                    Some(t) => t.short(),
                    None if unit.armor > 0 => "Thimble",
                    None => "",
                };
                tag(&mut html, Vec3::new(v.x, -0.05, 0.75), &stats(unit.atk, unit.hp.max(0)), sub, class);
            }
        }
        self.hotspots = hotspots;

        for p in &self.popups {
            let age = p.max_ttl - p.ttl;
            let world = p.pos + Vec3::Y * (age * 0.8).min(0.45);
            let Some((x, y)) = project(world) else { continue };
            let py = y.clamp(70.0, (vh - 90.0).max(70.0));
            let opacity = (p.ttl / 0.3).clamp(0.0, 1.0);
            let pop = 1.0 + 0.5 * (1.0 - (age / 0.14).clamp(0.0, 1.0));
            // Keep the whole label on screen: estimate its half-width from its longest line.
            let longest = p.html.split("<small>").map(|part| part.chars().count()).max().unwrap_or(4) as f32;
            let per_char = if p.class.contains("tone-big") { 8.5 } else { 5.5 };
            let half = (longest * per_char * pop).min(vw * 0.5 - 4.0).max(24.0) + 6.0;
            let px = x.clamp(half, (vw - half).max(half));
            html.push_str(&format!(
                r#"<div class="{}" style="left:{px:.0}px;top:{py:.0}px;opacity:{opacity:.2};transform:translate(-50%,-100%) scale({pop:.2});">{}</div>"#,
                p.class, p.html
            ));
        }
        if html != self.last_overlay_html {
            if let Some(layer) = &self.hud.overlay {
                layer.set_inner_html(&html);
            }
            self.last_overlay_html = html;
        }
    }

    // --- Camera -----------------------------------------------------------------------------

    /// Points the camera must keep on screen right now.
    fn key_points(&self) -> Vec<Vec3> {
        let mut pts = vec![
            Vec3::new(toy_x(4.6), 0.0, 1.1),
            Vec3::new(toy_x(4.6), 2.1, -1.0),
            Vec3::new(toy_x(0.0), 2.2, 0.0),
            Vec3::new(mouse_x(0.0), 0.0, 1.1),
        ];
        let planning = !matches!(self.run.phase, Phase::Battle | Phase::Aftermath { .. } | Phase::GameOver { .. });
        let shown = self.run.battle.as_ref().map(|b| b.mice.len()).unwrap_or(0).max(self.run.enemy.len()).max(4);
        let far = mouse_x(shown as f32 - 0.4) + if planning { AT_EASE } else { 0.0 };
        pts.push(Vec3::new(far, 0.0, 1.0));
        pts.push(Vec3::new(far, 2.4, -1.0));
        if planning {
            pts.push(Vec3::new(shelf_x(0) - 0.9, 0.0, SHELF_Z - 0.5));
            pts.push(Vec3::new(shelf_x(0) - 0.9, SHELF_Y + 2.3, SHELF_Z));
            pts.push(Vec3::new(shelf_x(4) + 0.9, SHELF_Y + 2.3, SHELF_Z));
        }
        pts
    }

    /// The closest camera at this angle that keeps every key point inside the safe area.
    fn fit_camera(&self, aspect: f32, css_h: f32) -> Camera {
        let pts = self.key_points();
        let tall = self.tall;
        let mut cam = Camera {
            yaw: 1.3 * tall,
            pitch: lerp(0.40, 0.84, tall),
            dist: 1.0,
            target: Vec3::ZERO,
            fov: lerp(FOV_WIDE, FOV_TALL, tall),
        };
        let fwd = -cam.offset();
        let right = fwd.cross(Vec3::Y).normalize_or_zero();
        let up = right.cross(fwd).normalize_or_zero();
        let centre = pts.iter().copied().sum::<Vec3>() / pts.len() as f32;
        // Safe area in NDC: clear of the top bar (and the card while planning), the big button
        // and the banner.
        let planning = !matches!(self.run.phase, Phase::Battle);
        let h = css_h.max(240.0);
        // (On short screens the card sits in the corner instead of across the top.)
        let top = 1.0 - 2.0 * (if planning && h >= 480.0 { 170.0 } else { 62.0 }) / h;
        let bottom = -1.0 + 2.0 * 118.0 / h;
        let side = 0.95;
        let ty = (cam.fov * 0.5).tan();
        let tx = ty * aspect;
        // In camera axes, a point at depth z fits if the eye's sideways/upward slide (a, b) lies in
        // an interval that widens with distance; find the nearest distance where all overlap.
        let local: Vec<Vec3> = pts
            .iter()
            .map(|p| Vec3::new((*p - centre).dot(right), (*p - centre).dot(up), (*p - centre).dot(fwd)))
            .collect();
        let solve = |d: f32| -> Option<(f32, f32)> {
            let (mut a_lo, mut a_hi, mut b_lo, mut b_hi) = (f32::MIN, f32::MAX, f32::MIN, f32::MAX);
            for p in &local {
                let depth = p.z + d;
                if depth < 0.5 {
                    return None;
                }
                a_lo = a_lo.max(p.x - depth * tx * side);
                a_hi = a_hi.min(p.x + depth * tx * side);
                b_lo = b_lo.max(p.y - depth * ty * top);
                b_hi = b_hi.min(p.y - depth * ty * bottom);
            }
            (a_lo <= a_hi && b_lo <= b_hi).then_some(((a_lo + a_hi) * 0.5, (b_lo + b_hi) * 0.5))
        };
        let (mut lo, mut hi) = (1.0_f32, 140.0_f32);
        for _ in 0..22 {
            let mid = (lo + hi) * 0.5;
            if solve(mid).is_some() { hi = mid } else { lo = mid }
        }
        let (a, b) = solve(hi).unwrap_or((0.0, 0.0));
        cam.dist = hi;
        cam.target = centre + right * a + up * b;
        cam
    }

    // --- Drawing ----------------------------------------------------------------------------

    fn draw_pose(&self, mesh: &GpuMesh, p: &Pose, shadow: bool) {
        let wide = p.scale * (2.0 - p.squash);
        let model = Mat4::from_translation(p.pos)
            * Mat4::from_rotation_y(p.yaw)
            * Mat4::from_rotation_z(p.lean)
            * Mat4::from_scale(Vec3::new(wide, p.scale * p.squash, wide));
        if shadow {
            self.renderer.draw_shadow(mesh, model, FLOOR_Y);
        }
        self.renderer.draw_mesh(mesh, model, p.tint, 0.25, p.emissive);
    }

    fn unit_mesh(&self, kind: UnitKind) -> (&GpuMesh, [f32; 3]) {
        match kind {
            UnitKind::Toy(k) => (&self.meshes.toys[k.index()], WHITE),
            UnitKind::Mouse(k) => {
                let tint = if k == MouseKind::Pip { [1.2, 1.12, 1.0] } else { WHITE };
                (&self.meshes.mice[k.index()], tint)
            }
        }
    }

    /// A camera-facing frame at `pos`.
    fn facing(&self, pos: Vec3, scale: f32) -> Mat4 {
        Mat4::from_cols(
            (self.cam_right * scale).extend(0.0),
            (self.cam_up * scale).extend(0.0),
            (self.cam_fwd * scale).extend(0.0),
            pos.extend(1.0),
        )
    }

    /// Stars over a toy's head, and beside them a bauble in the colour of its trinket.
    fn draw_badges(&self, top: Vec3, star: u8, maxed: bool, trinket: Option<Trinket>) {
        let scale = 0.5;
        let tint = if maxed { [1.5, 1.2, 0.5] } else { [1.25, 0.95, 0.25] };
        for i in 0..star {
            let off = (i as f32 - (star as f32 - 1.0) * 0.5) * 0.27 * scale;
            self.renderer.draw_mesh(&self.meshes.star, self.facing(top + self.cam_right * off, scale), tint, 0.0, 1.0);
        }
        if let Some(t) = trinket {
            let c = t.color();
            let pos = top + self.cam_up * 0.26;
            let pulse = 0.115 + 0.012 * (self.time * 4.0 + top.x).sin();
            self.renderer.draw_mesh(&self.meshes.ball, Mat4::from_translation(pos) * Mat4::from_scale(Vec3::splat(pulse)), [c[0] * 1.2, c[1] * 1.2, c[2] * 1.2], 0.3, 0.75);
        }
    }

    fn draw_toy_extras(&self, kind: ToyKind, pose: &Pose) {
        if kind == ToyKind::Angel {
            let glow = 1.1 + 0.2 * (self.time * 3.0).sin();
            let model = Mat4::from_translation(pose.pos + Vec3::Y * (1.2 * pose.scale * pose.squash)) * Mat4::from_scale(Vec3::splat(pose.scale));
            self.renderer.draw_mesh(&self.meshes.halo, model, [glow, glow * 0.85, 0.3], 0.0, 1.0);
        }
    }

    fn draw_battle_units(&self, battle: &Battle, cheer: Option<Side>) {
        let t = self.time;
        let pace = if self.run.fast { 0.5 } else { 1.0 };
        for v in &self.viz {
            let Some((side, idx, unit)) = battle.unit(v.id) else { continue };
            let (mesh, base_tint) = self.unit_mesh(v.kind);
            let scale = self.viz_scale(v.id, v.kind);
            let dir = if side == Side::Toys { 1.0 } else { -1.0 };
            let hit = bump(v.lunge / (0.34 * pace));
            let hop = bump(v.trick / (0.4 * pace));
            let spin = v.twirl / (0.6 * pace);
            let mut pose = Pose::at(Vec3::new(v.x, FLOOR_Y, 0.0));
            pose.yaw = if side == Side::Toys { 0.0 } else { PI };
            pose.scale = scale * (0.3 + 0.7 * smooth(v.spawn));
            pose.pos.y += 0.025 * (t * 3.0 + v.id as f32 * 1.7).sin().abs() + 0.30 * hop;
            pose.lean = -0.42 * hit;
            pose.squash = 1.0 - 0.06 * hit + 0.10 * hop;
            // The two at the front lean in toward each other: they are next.
            if idx == 0 && battle.outcome.is_none() {
                pose.lean += 0.08;
                pose.pos.x += dir * 0.06;
            }
            let reach = match v.kind {
                UnitKind::Toy(ToyKind::Cannon) => 0.25,
                UnitKind::Mouse(MouseKind::King) => 0.7,
                _ => 0.55,
            };
            pose.pos.x += dir * reach * hit;
            if spin < 1.0 {
                pose.yaw += TAU * 2.0 * smooth(spin);
                pose.pos.y += 0.5 * bump(spin);
            }
            if cheer == Some(side) {
                pose.pos.y += 0.28 * (t * 8.0 + v.id as f32).sin().abs();
            }
            pose.tint = mix3(base_tint, [1.9, 1.2, 1.1], v.flash);
            pose.tint = mix3(pose.tint, if side == Side::Toys { [0.8, 1.6, 0.9] } else { [1.6, 0.8, 0.7] }, v.glow * 0.7);
            pose.tint = mix3(pose.tint, [1.5, 1.3, 0.6], hop * 0.6);
            pose.emissive = 0.08 + 0.5 * v.flash + 0.3 * v.glow + 0.3 * hop;
            self.draw_pose(mesh, &pose, true);
            if let UnitKind::Toy(k) = v.kind {
                self.draw_toy_extras(k, &pose);
                let carried = match unit.trinket {
                    Some(Trinket::Bubble) if !unit.bubble => None,
                    Some(Trinket::Cracker) if !unit.cracker => None,
                    other => other,
                };
                let top = Vec3::new(pose.pos.x, pose.pos.y + scene::toy_height(k) * pose.scale + 0.3, 0.0);
                self.draw_badges(top, unit.star, false, carried);
            }
            // Bubble Wrap still unpopped: a shimmer around the holder.
            if unit.bubble {
                let h = unit_height(v.kind) * scale;
                let model = Mat4::from_translation(pose.pos + Vec3::Y * (h * 0.5)) * Mat4::from_scale(Vec3::new(h * 0.36, h * 0.56, h * 0.36));
                self.renderer.draw_translucent(&self.meshes.ball, model, Trinket::Bubble.color(), 1.0, 0.22 + 0.06 * (t * 5.0).sin());
            }
        }
        for g in &self.ghosts {
            let (mesh, tint) = self.unit_mesh(g.kind);
            let u = g.age / 0.7;
            let toy = matches!(g.kind, UnitKind::Toy(_));
            let mut pose = Pose::at(Vec3::new(g.x, FLOOR_Y + 0.5 * bump(u * 1.2), 0.0));
            pose.yaw = if toy { 0.0 } else { PI };
            pose.lean = 1.5 * smooth(u * 1.6);
            pose.scale = g.scale * (1.0 - smooth((u - 0.55) / 0.45));
            pose.tint = mix3(tint, [0.6, 0.6, 0.7], u);
            self.draw_pose(mesh, &pose, false);
        }
    }

    fn render(&mut self, raw_dt: f32) -> Mat4 {
        let dpr = self.window.device_pixel_ratio().clamp(1.0, 2.0);
        let css_w = self.canvas.client_width().max(1) as f64;
        let css_h = self.canvas.client_height().max(1) as f64;
        let target_w = (css_w * dpr).round() as u32;
        let target_h = (css_h * dpr).round() as u32;
        if self.canvas.width() != target_w || self.canvas.height() != target_h {
            self.canvas.set_width(target_w);
            self.canvas.set_height(target_h);
        }
        let aspect = (target_w as f32) / (target_h.max(1) as f32);
        let t = self.time;

        // --- Camera: side-on for wide screens, down the parade from behind for tall ones ---
        self.tall = smooth((1.05 - aspect) / 0.3);
        let want = self.fit_camera(aspect, css_h as f32);
        if self.cam_ready {
            let k = 1.0 - (-4.5 * raw_dt).exp();
            self.cam.yaw += (want.yaw - self.cam.yaw) * k;
            self.cam.pitch += (want.pitch - self.cam.pitch) * k;
            self.cam.dist += (want.dist - self.cam.dist) * k;
            self.cam.fov = want.fov;
            self.cam.target += (want.target - self.cam.target) * k;
        } else {
            self.cam = want;
            self.cam_ready = true;
        }
        let shake = if self.cam_shake > 0.002 {
            Vec3::new((t * 58.0).sin(), (t * 49.0).cos() * 0.8, 0.0) * self.cam_shake
        } else {
            Vec3::ZERO
        };
        let mut cam = self.cam;
        cam.target += shake;
        let cam_pos = cam.pos();
        let view_proj = cam.view_proj(aspect);
        self.cam_fwd = -cam.offset();
        self.cam_right = self.cam_fwd.cross(Vec3::Y).normalize_or_zero();
        self.cam_up = self.cam_right.cross(self.cam_fwd).normalize_or_zero();

        // --- Lighting: a dark living room, the tree, a warm pool over the parade ---
        let flicker = 0.9 + 0.1 * (t * 2.3).sin();
        let heat = 1.0 - self.ease;
        let env = LightingEnv {
            clear_color: [0.02, 0.025, 0.06],
            fog_color: [0.03, 0.035, 0.08],
            light_dir: Vec3::new(-0.35, 0.85, 0.55).normalize(),
            key_color: [0.74, 0.70, 0.78],
            sky_color: [0.42, 0.42, 0.62],
            ground_color: [0.24, 0.17, 0.16],
            point_pos: [
                scene::TREE + Vec3::new(-1.2, 2.6, 1.4),
                Vec3::new(toy_x(2.0), 3.2, 1.6),
                Vec3::new(mouse_x(2.5), 2.8, 1.6),
                Vec3::new(shelf_x(2), SHELF_Y + 2.0, SHELF_Z + 1.2),
            ],
            point_col: [
                [1.0 * flicker, 0.75 * flicker, 0.4],
                [1.05, 0.82, 0.55],
                [0.45 + 0.3 * heat, 0.42, 0.7 - 0.2 * heat],
                [0.6 * (1.0 - heat), 0.52 * (1.0 - heat), 0.36 * (1.0 - heat)],
            ],
        };
        self.renderer
            .begin_frame_env(target_w as i32, target_h as i32, &env, view_proj, cam_pos);

        let r = &self.renderer;
        let m = &self.meshes;
        r.draw_mesh(&m.room, Mat4::IDENTITY, WHITE, 0.15, 0.0);
        for (i, (pos, ci)) in self.tree_bulbs.iter().enumerate() {
            let c = scene::BULB_COLORS[*ci];
            let tw = 0.8 + 0.25 * (t * 2.2 + i as f32 * 1.9).sin();
            let model = Mat4::from_translation(*pos) * Mat4::from_scale(Vec3::splat(1.6));
            r.draw_mesh(&m.bulb, model, [c[0] * tw, c[1] * tw, c[2] * tw], 0.0, 1.0);
        }
        let star = Mat4::from_translation(scene::tree_top())
            * Mat4::from_rotation_y(t * 0.7)
            * Mat4::from_scale(Vec3::splat(2.0 + 0.1 * (t * 4.0).sin()));
        r.draw_mesh(&m.star, star, [1.3, 1.1, 0.5], 0.0, 1.0);

        // Hearts on the toy chest: the presents still safe.
        for i in 0..START_HEARTS {
            let alive = i < self.run.hearts;
            let pos = Vec3::new(toy_x(5.6), 1.75 + 0.05 * (t * 2.0 + i as f32).sin(), (i as f32 - 1.0) * 0.5);
            let model = self.facing(pos, if alive { 1.0 } else { 0.7 });
            r.draw_mesh(&m.heart, model, if alive { [1.3, 0.2, 0.3] } else { [0.2, 0.2, 0.28] }, 0.0, if alive { 0.9 } else { 0.3 });
        }

        let phase = self.run.phase;
        let in_battle = matches!(phase, Phase::Battle | Phase::Aftermath { .. } | Phase::GameOver { .. }) && self.run.battle.is_some();
        if in_battle {
            if let Some(battle) = &self.run.battle {
                let cheer = match (phase, battle.outcome) {
                    (Phase::Battle, _) => None,
                    (_, Some(true)) => Some(Side::Toys),
                    (_, Some(false)) => Some(Side::Mice),
                    _ => None,
                };
                self.draw_battle_units(battle, cheer);
            }
        } else {
            self.draw_planning(phase);
        }

        // Shots in flight.
        for s in &self.shots {
            let u = (s.age / s.dur).clamp(0.0, 1.0);
            let pos = s.from.lerp(s.to, u) + Vec3::Y * (s.arc * (u * PI).sin());
            match s.kind {
                ShotKind::Ball => {
                    r.draw_mesh(&m.ball, Mat4::from_translation(pos) * Mat4::from_scale(Vec3::splat(0.14)), [0.12, 0.12, 0.14], 0.6, 0.1)
                }
                ShotKind::Cheese => r.draw_mesh(
                    &m.cheese,
                    Mat4::from_translation(pos) * Mat4::from_rotation_z(t * 14.0) * Mat4::from_scale(Vec3::splat(1.3)),
                    WHITE,
                    0.2,
                    0.4,
                ),
                ShotKind::Bullet => {
                    r.draw_mesh(&m.ball, Mat4::from_translation(pos) * Mat4::from_scale(Vec3::splat(0.07)), [1.4, 1.2, 0.6], 0.0, 1.0)
                }
            }
        }

        // Confetti, fluff, sparks.
        for p in &self.sparks {
            let frac = (p.ttl / p.max_ttl).clamp(0.0, 1.0);
            let s = p.scale * (0.3 + 0.7 * frac);
            let rot = Quat::from_euler(glam::EulerRot::YXZ, t * 7.0 + p.spin_phase, t * 5.0 + p.spin_phase, 0.0);
            let model = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, p.pos);
            r.draw_mesh(&m.spark, model, p.color, 0.1, 0.8);
        }

        self.draw_markers(phase);
        view_proj
    }

    /// The line, the shelf and the waiting mice while the player plans.
    fn draw_planning(&self, phase: Phase) {
        let t = self.time;
        let run = &self.run;
        let m = &self.meshes;
        let marching = matches!(phase, Phase::March { .. });

        for (i, member) in run.line.iter().enumerate() {
            let Some(member) = member else { continue };
            let toy = member.toy;
            let x = toy_x(i as f32);
            let pop = self.slot_pop[i];
            let mut pose = Pose::at(Vec3::new(x, FLOOR_Y, 0.0));
            pose.pos.y += 0.02 * (t * 2.6 + i as f32 * 1.3).sin().abs();
            pose.squash = 1.0 + 0.18 * bump(1.0 - pop) * pop;
            pose.scale = 1.0 + 0.12 * pop;
            if marching {
                pose.pos.y += 0.16 * (t * 9.0 + i as f32 * 0.9).sin().abs();
            }
            if run.picked == Some(Pick::Slot(i)) {
                pose.pos.y += 0.22 + 0.05 * (t * 8.0).sin();
                pose.emissive = 0.3;
                pose.tint = [1.2, 1.12, 0.8];
            } else if run.picked.is_some() {
                match run.slot_action(i) {
                    SlotAction::Merge | SlotAction::Give => {
                        pose.tint = [1.3, 1.15, 0.6];
                        pose.emissive = 0.24 + 0.12 * (t * 9.0).sin();
                    }
                    SlotAction::Replace => {
                        pose.tint = [1.4, 0.7, 0.7];
                        pose.lean = 0.08 * (t * 12.0).sin();
                    }
                    _ => {}
                }
            }
            self.draw_pose(&m.toys[toy.kind.index()], &pose, true);
            self.draw_toy_extras(toy.kind, &pose);
            let top = Vec3::new(x, pose.pos.y + scene::toy_height(toy.kind) + 0.3, 0.0);
            self.draw_badges(top, toy.star(), toy.copies >= MAX_COPIES, member.trinket);
        }

        // The mice wait their turn at the far end.
        for (i, mouse) in run.enemy.iter().enumerate() {
            let (mesh, tint) = self.unit_mesh(UnitKind::Mouse(mouse.kind));
            let mut pose = Pose::at(Vec3::new(mouse_x(i as f32) + AT_EASE * self.ease, FLOOR_Y, 0.0));
            pose.yaw = PI;
            pose.scale = scene::mouse_scale(mouse.kind);
            pose.tint = tint;
            pose.pos.y += 0.03 * (t * 3.4 + i as f32 * 2.1).sin().abs();
            pose.lean = 0.05 * (t * 2.0 + i as f32).sin();
            if marching {
                pose.pos.y += 0.10 * (t * 11.0 + i as f32 * 1.4).sin().abs();
            }
            if self.inspect == Some(i) {
                pose.emissive = 0.3;
                pose.pos.y += 0.08;
            }
            self.draw_pose(mesh, &pose, true);
        }

        // Things on the shelf turn to face the camera.
        let mut toward = self.cam.offset();
        toward.y = 0.0;
        let face = -toward.z.atan2(toward.x) + 0.35;
        if phase == Phase::Recruit {
            for slot in 0..SHELF {
                let Some(offer) = run.shelf[slot] else { continue };
                let chosen = run.picked == Some(Pick::Shelf(slot));
                let spent = run.picks_left == 0;
                let mut pose = Pose::at(Vec3::new(shelf_x(slot), SHELF_Y, SHELF_Z));
                pose.yaw = face;
                pose.scale = if chosen { 1.0 } else { 0.86 };
                if chosen {
                    pose.pos.y += 0.14 + 0.05 * (t * 8.0).sin();
                    pose.emissive = 0.3;
                    pose.yaw += 0.25 * (t * 3.0).sin();
                }
                if offer.copies > 1 {
                    pose.tint = [1.25, 1.12, 0.7];
                    pose.emissive += 0.12;
                }
                if spent {
                    pose.tint = [0.42, 0.42, 0.5];
                    pose.emissive = 0.0;
                }
                self.draw_pose(&m.toys[offer.kind.index()], &pose, false);
                self.draw_toy_extras(offer.kind, &pose);
                let top = Vec3::new(shelf_x(slot), pose.pos.y + scene::toy_height(offer.kind) * pose.scale + 0.32, SHELF_Z);
                self.draw_badges(top, offer.toy().star(), false, None);
            }
        } else if phase == Phase::Equip {
            for slot in 0..GIFTS {
                let Some(trinket) = run.gifts[slot] else { continue };
                let chosen = run.picked == Some(Pick::Shelf(slot));
                let spent = run.gift_picks_left == 0;
                let lift = if chosen { 0.2 + 0.06 * (t * 8.0).sin() } else { 0.03 * (t * 2.0 + slot as f32).sin().abs() };
                let scale = if chosen { 1.15 } else { 1.0 };
                let model = Mat4::from_translation(Vec3::new(gift_x(slot), SHELF_Y + lift, SHELF_Z))
                    * Mat4::from_rotation_y(face + if chosen { t * 1.5 } else { 0.3 })
                    * Mat4::from_scale(Vec3::splat(scale));
                let c = trinket.color();
                let dim = if spent { 0.4 } else { 1.0 };
                self.renderer.draw_mesh(&m.gift, model, [c[0] * dim, c[1] * dim, c[2] * dim], 0.3, if chosen { 0.35 } else { 0.12 });
                self.renderer.draw_mesh(&m.ribbon, model, [dim, dim, 0.92 * dim], 0.4, 0.2);
            }
        }
    }

    /// Translucent floor markers: where a picked-up toy or trinket can go.
    fn draw_markers(&self, phase: Phase) {
        let r = &self.renderer;
        let m = &self.meshes;
        let t = self.time;
        let pulse = 0.5 + 0.5 * (t * 6.0).sin();
        let floor = FLOOR_Y + 0.02;
        let run = &self.run;

        match phase {
            Phase::Recruit | Phase::Equip => {
                for i in 0..LINE_CAP {
                    let at = Vec3::new(toy_x(i as f32), floor, 0.0);
                    let action = run.slot_action(i);
                    let live = run.picked.is_some();
                    let (tint, alpha, size): ([f32; 3], f32, f32) = match action {
                        SlotAction::Place | SlotAction::Swap | SlotAction::Squeeze if live => ([0.4, 1.2, 0.6], 0.5 + 0.3 * pulse, 0.5),
                        SlotAction::Merge | SlotAction::Give => ([1.3, 1.05, 0.3], 0.6 + 0.3 * pulse, 0.54),
                        SlotAction::Replace => ([1.3, 0.35, 0.3], 0.5 + 0.3 * pulse, 0.5),
                        SlotAction::Deselect => ([1.3, 1.2, 0.8], 0.9, 0.54),
                        // An empty slot with nothing in hand: just a faint outline of the pad.
                        _ if run.line[i].is_none() => ([0.9, 0.9, 1.0], 0.16, 0.44),
                        _ => continue,
                    };
                    let model = Mat4::from_translation(at) * Mat4::from_scale(Vec3::new(size, 1.0, size));
                    r.draw_translucent(&m.ring, model, tint, 1.0, alpha);
                    // An arrow bobbing over every spot the picked-up thing can go.
                    let wants_arrow = live && run.line[i].is_none() && !matches!(action, SlotAction::Deselect | SlotAction::None | SlotAction::Select);
                    if wants_arrow {
                        let top = 0.55;
                        let model = Mat4::from_translation(Vec3::new(at.x, top + 0.12 * pulse, 0.0))
                            * Mat4::from_rotation_y(t * 3.0)
                            * Mat4::from_scale(Vec3::splat(0.7));
                        r.draw_translucent(&m.arrow, model, tint, 1.0, 0.85);
                    }
                }
                // A ring under whatever is picked up on the shelf.
                if let Some(Pick::Shelf(slot)) = run.picked {
                    let x = if phase == Phase::Recruit { shelf_x(slot) } else { gift_x(slot) };
                    let s = 0.5 + 0.04 * pulse;
                    let model = Mat4::from_translation(Vec3::new(x, SHELF_Y + 0.02, SHELF_Z)) * Mat4::from_scale(Vec3::new(s, 1.0, s));
                    r.draw_translucent(&m.ring, model, [1.3, 1.05, 0.3], 1.0, 0.9);
                }
            }
            Phase::Battle => {
                // A soft spotlight under the two who clash next.
                for v in &self.viz {
                    let front = run.battle.as_ref().and_then(|b| b.unit(v.id)).is_some_and(|(_, idx, _)| idx == 0);
                    if front {
                        let tint = if v.side == Side::Toys { [1.4, 1.1, 0.3] } else { [1.3, 0.3, 0.25] };
                        let model = Mat4::from_translation(Vec3::new(v.x, floor, 0.0)) * Mat4::from_scale(Vec3::new(0.46, 1.0, 0.46));
                        r.draw_translucent(&m.disc, model, tint, 1.0, 0.3);
                    }
                }
            }
            _ => {}
        }
    }
}

pub fn run() -> Result<(), String> {
    let window = web_sys::window().ok_or_else(|| "no global window".to_string())?;
    let document = window
        .document()
        .ok_or_else(|| "window has no document".to_string())?;
    let canvas = document
        .get_element_by_id("game-canvas")
        .ok_or_else(|| "missing #game-canvas element".to_string())?
        .dyn_into::<HtmlCanvasElement>()
        .map_err(|_| "#game-canvas is not an HTMLCanvasElement".to_string())?;

    let state = Rc::new(RefCell::new(AppState::new(window.clone(), canvas.clone())?));
    let perf = window.performance();
    let now_ms = {
        let perf = perf.clone();
        move || perf.as_ref().map(|p| p.now()).unwrap_or(0.0)
    };

    {
        let st = Rc::clone(&state);
        let now_ms = now_ms.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            ev.prevent_default();
            if ev.button() == 0 && ev.is_primary() {
                st.borrow_mut().press_at(ev.offset_x() as f32, ev.offset_y() as f32, now_ms());
            }
        });
        canvas
            .add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointerdown bind failed: {e:?}"))?;
        cb.forget();
    }

    {
        let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
            ev.prevent_default();
        });
        canvas
            .add_event_listener_with_callback("contextmenu", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("contextmenu bind failed: {e:?}"))?;
        cb.forget();
    }

    {
        let st = Rc::clone(&state);
        let now_ms = now_ms.clone();
        let cb = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
            st.borrow_mut().on_key_down(&ev, now_ms());
        });
        window
            .add_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("keydown bind failed: {e:?}"))?;
        cb.forget();
    }

    {
        // The big button. Its own listener, so it works by tap, click and keyboard focus alike.
        let st = Rc::clone(&state);
        let now_ms = now_ms.clone();
        if let Some(btn) = document.get_element_by_id("parade-go") {
            let btn_el = btn.clone().dyn_into::<HtmlElement>().ok();
            let cb = Closure::<dyn FnMut()>::new(move || {
                if let Some(el) = &btn_el {
                    let _ = el.blur();
                }
                st.borrow_mut().press_go(now_ms());
            });
            btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
                .map_err(|e| format!("parade-go bind failed: {e:?}"))?;
            cb.forget();
        }
    }

    let bind_button = |id: &str, action: fn(&mut AppState)| -> Result<(), String> {
        if let Some(btn) = document.get_element_by_id(id) {
            let st = Rc::clone(&state);
            let btn_el = btn.clone().dyn_into::<HtmlElement>().ok();
            let cb = Closure::<dyn FnMut()>::new(move || {
                if let Some(el) = &btn_el {
                    let _ = el.blur();
                }
                action(&mut st.borrow_mut());
            });
            btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
                .map_err(|e| format!("{id} bind failed: {e:?}"))?;
            cb.forget();
        }
        Ok(())
    };
    bind_button("btn-reset", AppState::restart)?;
    bind_button("btn-mute", AppState::toggle_mute)?;

    let raf_cell: Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>> = Rc::new(RefCell::new(None));
    let raf_clone = Rc::clone(&raf_cell);
    let win_loop = window.clone();
    let st_loop = Rc::clone(&state);

    *raf_cell.borrow_mut() = Some(Closure::new(move |t_ms: f64| {
        st_loop.borrow_mut().frame(t_ms);
        if let Some(cb) = raf_clone.borrow().as_ref() {
            let _ = win_loop.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }));

    if let Some(cb) = raf_cell.borrow().as_ref() {
        window
            .request_animation_frame(cb.as_ref().unchecked_ref())
            .map_err(|e| format!("requestAnimationFrame failed: {e:?}"))?;
    }

    Ok(())
}
