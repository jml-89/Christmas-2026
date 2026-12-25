use std::cell::RefCell;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::ai;
use crate::battle::{Battle, BattleEvent, Grade, Roll, Side, StrikeStyle, UnitKind};
use crate::run::{
    AFTERMATH_GUARD, DROP_TIME, GRAB_TIME, MARCH_TIME, Offer, Phase, Run, RunEvent, SHELF, START_HEARTS,
    Stop, WaveReport, wave_title,
};
use crate::scene::{self, RAIL_Y, SHELF_Y, SHELF_Z, mouse_x, shelf_x, toy_x};
use crate::units::{LINE_CAP, MAX_COPIES, MouseKind, Toy, ToyKind};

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
    /// Pinned beside the drum (which is glued to the screen) rather than to a spot in the room.
    at_drum: bool,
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
    /// Seconds since its last action (large = idle).
    lunge: f32,
    flash: f32,
    heal: f32,
    spawn: f32,
}

struct Ghost {
    kind: UnitKind,
    x: f32,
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

struct Meshes {
    room: GpuMesh,
    toys: Vec<GpuMesh>,
    mice: Vec<GpuMesh>,
    halo: GpuMesh,
    claw_hub: GpuMesh,
    claw_finger: GpuMesh,
    cable: GpuMesh,
    trolley: GpuMesh,
    drum: GpuMesh,
    drum_skin: GpuMesh,
    stick: GpuMesh,
    ring: GpuMesh,
    ring_thin: GpuMesh,
    disc: GpuMesh,
    unit_box: GpuMesh,
    plus: GpuMesh,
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
    demo_beat: u32,
    demo_wait: f32,

    cam: Camera,
    cam_ready: bool,
    cam_right: Vec3,
    cam_up: Vec3,
    cam_fwd: Vec3,
    cam_shake: f32,
    /// 0 = wide screen, side-on view; 1 = tall screen, looking down the parade from behind.
    tall: f32,
    aspect: f32,
    css_h: f32,

    viz: Vec<Viz>,
    ghosts: Vec<Ghost>,
    shots: Vec<Shot>,
    sparks: Vec<Spark>,
    popups: Vec<Popup>,
    fx_rng: Rng,
    /// Smoothed X of each toy on the line while planning.
    line_x: Vec<f32>,
    line_pop: Vec<f32>,
    claw: Vec3,
    grip: f32,
    /// The toy riding the claw down to the line: (toy as it will stand, where, slot).
    dropping: Option<(Toy, Stop, Option<usize>)>,
    /// The toy riding the claw up off the shelf.
    lifting: Option<Offer>,
    drum_hit: f32,
    drum_flash: f32,
    drum_grade: Option<Grade>,
    drum_show: f32,
    cue_armed: bool,
    tap_wasted: bool,
    banner_flash: Option<(String, f32)>,
    ease: f32,

    last_hud_pins: String,
    last_hud_status: String,
    last_overlay_html: String,
    last_card_html: String,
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

fn toy_stats(toy: Toy) -> String {
    if toy.atk() > 0 { format!("⚔{} ♥{}", toy.atk(), toy.max_hp()) } else { format!("♥{}", toy.max_hp()) }
}

fn unit_height(kind: UnitKind) -> f32 {
    match kind {
        UnitKind::Toy(k) => scene::toy_height(k),
        UnitKind::Mouse(k) => scene::mouse_height(k),
    }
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

        let hud = HudRefs {
            pins: get_el("hud-pins"),
            status: get_el("hud-status"),
            overlay: get_el("hud-bubbles"),
            card: get_el("hud-scoreboard"),
            mute_btn: get_el("btn-mute"),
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
        for kind in ToyKind::ALL {
            toys.push(up(scene::build_toy(kind))?);
        }
        let mut mice = Vec::new();
        for kind in [
            MouseKind::Mouse,
            MouseKind::Pip,
            MouseKind::Shield,
            MouseKind::Slinger,
            MouseKind::Brute,
            MouseKind::King,
        ] {
            mice.push(up(scene::build_mouse_kind(kind))?);
        }
        let meshes = Meshes {
            room: up(scene::build_room())?,
            toys,
            mice,
            halo: up(scene::build_halo())?,
            claw_hub: up(scene::build_claw_hub())?,
            claw_finger: up(scene::build_claw_finger())?,
            cable: up(scene::build_cable())?,
            trolley: up(scene::build_trolley())?,
            drum: up(scene::build_drum())?,
            drum_skin: up(scene::build_drum_skin())?,
            stick: up(scene::build_drumstick())?,
            ring: up(scene::build_ring(0.80))?,
            ring_thin: up(scene::build_ring(0.90))?,
            disc: up(scene::build_disc())?,
            unit_box: up(scene::build_unit_box())?,
            plus: up(scene::build_plus())?,
            arrow: up(scene::build_arrow())?,
            bulb: up(scene::build_bulb())?,
            ball: up(scene::build_ball())?,
            cheese: up(scene::build_cheese())?,
            spark: up(scene::build_spark())?,
            star: up(scene::build_star())?,
            heart: up(scene::build_heart())?,
        };

        let mut run = Run::new(seed);
        if start_wave > 1 {
            // Debug/preview shortcut: let the autopilot march to the requested wave.
            let mut rng = Rng::new(seed ^ 0xABCD);
            let mut guard = 0;
            while (run.wave < start_wave || run.phase != Phase::Browse) && guard < 20_000 {
                // The preview bot cannot lose: it just replays a wave with more picks.
                run.hearts = START_HEARTS;
                if !ai::advance(&mut run, ai::Drafter::Sensible, ai::Drummer::Skilled(0.9), &mut rng) {
                    break;
                }
                guard += 1;
            }
            run.hearts = START_HEARTS;
            run.score = 0;
            run.perfects = 0;
            run.drain_events();
        }

        let best_score = load_u32(&window, BEST_SCORE_KEY);
        let best_wave = load_u32(&window, BEST_WAVE_KEY);
        let line_x = (0..run.line.len()).map(|i| toy_x(i as f32)).collect();
        let line_pop = vec![0.0; run.line.len()];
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
            demo_beat: u32::MAX,
            demo_wait: 0.0,
            cam: Camera { yaw: 0.0, pitch: 0.4, dist: 14.0, target: Vec3::new(0.0, 1.0, -0.5), fov: FOV_WIDE },
            cam_ready: false,
            cam_right: Vec3::X,
            cam_up: Vec3::Y,
            cam_fwd: Vec3::Z,
            cam_shake: 0.0,
            tall: 0.0,
            aspect: 1.6,
            css_h: 720.0,
            viz: Vec::new(),
            ghosts: Vec::new(),
            shots: Vec::new(),
            sparks: Vec::with_capacity(300),
            popups: Vec::new(),
            fx_rng: Rng::new(2026_1225),
            line_x,
            line_pop,
            claw: Vec3::new(shelf_x(0), RAIL_Y - 0.5, SHELF_Z),
            grip: 0.0,
            dropping: None,
            lifting: None,
            drum_hit: 9.0,
            drum_flash: 0.0,
            drum_grade: None,
            drum_show: 0.0,
            cue_armed: true,
            tap_wasted: false,
            banner_flash: None,
            ease: 1.0,
            last_hud_pins: String::new(),
            last_hud_status: String::new(),
            last_overlay_html: String::new(),
            last_card_html: String::new(),
        })
    }

    fn new_run(&mut self) {
        self.runs += 1;
        let seed = (js_sys::Date::now() as u64) ^ self.runs.wrapping_mul(0x9E37_79B9);
        self.run = Run::new(seed);
        self.new_best = false;
        self.preview = false;
        self.viz.clear();
        self.ghosts.clear();
        self.shots.clear();
        self.sparks.clear();
        self.popups.clear();
        self.line_x.clear();
        self.line_pop.clear();
        self.dropping = None;
        self.lifting = None;
        self.banner_flash = None;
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

    /// The marching beat: a soft thump every beat, a heavier one on the bar.
    fn sfx_beat(&mut self, accent: bool) {
        let g = if accent { 0.16 } else { 0.09 };
        self.note(0, if accent { 150.0 } else { 175.0 }, 70.0, 0.0, 0.10, g);
        self.noise(240.0, 1.0, 0.0, 0.05, g * 0.5);
    }

    fn sfx_roll(&mut self, grade: Grade) {
        match grade {
            Grade::Perfect => {
                for i in 0..5 {
                    self.noise(1900.0, 1.2, i as f64 * 0.035, 0.05, 0.13);
                }
                self.note(0, 130.0, 60.0, 0.16, 0.2, 0.26);
                self.note(1, 783.99, 783.99, 0.16, 0.25, 0.10);
                self.note(1, 1174.66, 1174.66, 0.20, 0.3, 0.08);
            }
            Grade::Good => {
                for i in 0..3 {
                    self.noise(1700.0, 1.2, i as f64 * 0.04, 0.05, 0.11);
                }
                self.note(0, 130.0, 65.0, 0.11, 0.16, 0.2);
            }
            Grade::Fumble => {
                self.noise(3200.0, 4.0, 0.0, 0.04, 0.12);
                self.note(2, 180.0, 120.0, 0.0, 0.12, 0.05);
            }
        }
    }

    fn sfx_strike(&mut self, style: StrikeStyle, boosted: bool) {
        let g = if boosted { 1.35 } else { 1.0 };
        let jitter = self.fx_rng.range_f32(0.92, 1.08);
        match style {
            StrikeStyle::Melee => {
                self.noise(1300.0 * jitter, 2.5, 0.0, 0.06, 0.10 * g);
                self.note(0, 300.0 * jitter, 180.0, 0.0, 0.05, 0.07 * g);
            }
            StrikeStyle::Crack => {
                self.noise(2600.0, 3.0, 0.0, 0.05, 0.16 * g);
                self.note(3, 220.0, 90.0, 0.0, 0.09, 0.07 * g);
                self.noise(700.0, 1.2, 0.02, 0.10, 0.12 * g);
            }
            StrikeStyle::Shell | StrikeStyle::Boom => {
                self.note(0, 150.0, 38.0, 0.0, 0.28, 0.24 * g);
                self.noise(380.0, 0.9, 0.0, 0.26, 0.18 * g);
            }
            StrikeStyle::Cheese => {
                self.note(0, 520.0 * jitter, 240.0, 0.0, 0.09, 0.07);
                self.noise(500.0, 1.0, 0.05, 0.08, 0.07);
            }
            StrikeStyle::Sweep => {
                self.noise(900.0, 0.8, 0.0, 0.20, 0.16);
                self.note(2, 140.0, 70.0, 0.04, 0.18, 0.08);
            }
            StrikeStyle::Twirl => {
                self.note(1, 1318.5 * jitter, 1568.0, 0.0, 0.07, 0.06 * g);
            }
            StrikeStyle::Candle => {
                self.noise(5000.0, 2.0, 0.0, 0.05, 0.03);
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
        if self.popups.len() >= 14 {
            self.popups.remove(0);
        }
        self.popups.push(Popup { at_drum: false, pos, html, class, ttl, max_ttl: ttl });
    }

    fn push_drum_popup(&mut self, html: String, class: &'static str, ttl: f32) {
        self.popups.retain(|p| !p.at_drum);
        self.popups.push(Popup { at_drum: true, pos: Vec3::ZERO, html, class, ttl, max_ttl: ttl });
    }

    fn viz_pos(&self, id: u32) -> Option<(Vec3, UnitKind)> {
        self.viz
            .iter()
            .find(|v| v.id == id)
            .map(|v| (Vec3::new(v.x, 0.0, 0.0), v.kind))
    }

    /// The drum is pinned to the screen (bottom centre; bottom right on tall screens) by
    /// placing it a fixed distance in front of the lens, so it never covers the fight.
    fn drum_frame(&self) -> (Vec3, f32) {
        // Close enough to the lens that nothing in the room can poke through it.
        let depth = 1.5;
        let half_h = depth * (self.cam.fov * 0.5).tan();
        let half_w = half_h * self.aspect;
        let (nx, ny) = (lerp(0.0, 0.46, self.tall), self.drum_ndc_y());
        let pos = self.cam.pos() + self.cam_fwd * depth + self.cam_right * (nx * half_w) + self.cam_up * (ny * half_h);
        (pos, (0.2 * half_h).min(0.3 * half_w))
    }

    /// Screen height of the drum's centre: just clear of the status banner.
    fn drum_ndc_y(&self) -> f32 {
        -1.0 + 2.0 * 62.0 / self.css_h.max(240.0) + 0.27
    }

    fn drum_axis(&self) -> Vec3 {
        (self.cam_up * 0.8 - self.cam_fwd * 0.6).normalize_or_zero()
    }

    fn drum_top(&self) -> Vec3 {
        let (pos, size) = self.drum_frame();
        pos + self.cam_up * (size * 0.9)
    }

    // --- Input ------------------------------------------------------------------------------

    fn press(&mut self, now_ms: f64) {
        if now_ms - self.last_tap_ms < 40.0 {
            return;
        }
        self.last_tap_ms = now_ms;
        self.audio.unlock();
        if let Phase::GameOver { t } = self.run.phase {
            if t > 1.2 {
                self.restart();
            }
            return;
        }
        let ahead = self
            .last_time_ms
            .map(|prev| ((now_ms - prev) * 0.001).clamp(0.0, 0.05) as f32)
            .unwrap_or(0.0);
        self.tap(ahead);
    }

    fn on_key_down(&mut self, ev: &KeyboardEvent, now_ms: f64) {
        if ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        let tap_key = matches!(ev.key().as_str(), " " | "ArrowDown");
        if ev.repeat() {
            if tap_key {
                ev.prevent_default();
            }
            return;
        }
        match ev.key().as_str() {
            _ if tap_key => {
                ev.prevent_default();
                self.press(now_ms);
            }
            "r" | "R" => self.restart(),
            "m" | "M" => self.toggle_mute(),
            _ => {}
        }
    }

    fn tap(&mut self, ahead: f32) {
        // Judge "was anybody swinging?" now: by the time the event is handled the beat may have landed.
        self.tap_wasted = self.run.battle.as_ref().is_some_and(|b| b.toy_power_next() == 0);
        self.run.tap(ahead);
    }

    /// The `?demo` autopilot presses the one button like a player would.
    fn demo_drive(&mut self, dt: f32) {
        self.demo_wait += dt;
        let tap = match self.run.phase {
            Phase::Title => self.demo_wait > 1.5,
            Phase::Browse => {
                self.run.sweep.settled() && self.run.selected_shelf().is_some() && self.run.selected_shelf() == ai::pick_offer(&self.run)
            }
            Phase::Place => self.run.sweep.settled() && Some(self.run.sweep.index()) == ai::pick_stop(&self.run),
            Phase::Battle => match &self.run.battle {
                Some(b) => {
                    let fresh = b.beat != self.demo_beat;
                    let go = fresh && b.time_to_cue() <= 0.01 && ai::drum_wants(b);
                    if go {
                        self.demo_beat = b.beat;
                    }
                    go
                }
                None => false,
            },
            Phase::Aftermath { t, .. } => t > 2.6,
            Phase::GameOver { t } => {
                if t > 5.0 {
                    self.new_run();
                }
                false
            }
            _ => false,
        };
        if tap {
            self.demo_wait = 0.0;
            self.tap(0.0);
        }
    }

    // --- Events -----------------------------------------------------------------------------

    fn start_battle_viz(&mut self) {
        self.viz.clear();
        self.ghosts.clear();
        self.shots.clear();
        let Some(battle) = &self.run.battle else { return };
        for (i, u) in battle.toys.iter().enumerate() {
            let x = self.line_x.get(i).copied().unwrap_or(toy_x(i as f32));
            self.viz.push(Viz { id: u.id, side: Side::Toys, kind: u.kind, x, lunge: 9.0, flash: 0.0, heal: 0.0, spawn: 1.0 });
        }
        for (i, u) in battle.mice.iter().enumerate() {
            let x = mouse_x(i as f32);
            self.viz.push(Viz { id: u.id, side: Side::Mice, kind: u.kind, x, lunge: 9.0, flash: 0.0, heal: 0.0, spawn: 1.0 });
        }
        self.cue_armed = true;
        self.demo_beat = u32::MAX;
        self.drum_grade = None;
    }

    fn handle_events(&mut self) {
        for ev in self.run.drain_events() {
            match ev {
                RunEvent::DraftOpened { .. } => {
                    self.viz.clear();
                    self.ghosts.clear();
                    self.shots.clear();
                    self.line_x = (0..self.run.line.len()).map(|i| toy_x(i as f32)).collect();
                    self.line_pop = vec![0.0; self.run.line.len()];
                    self.dropping = None;
                    self.lifting = None;
                    self.note(1, 523.25, 523.25, 0.0, 0.10, 0.08);
                    self.note(1, 659.25, 659.25, 0.08, 0.14, 0.08);
                }
                RunEvent::ClawTick => {
                    self.note(1, 880.0, 990.0, 0.0, 0.035, 0.05);
                }
                RunEvent::Grabbed { offer, .. } => {
                    self.lifting = Some(offer);
                    self.note(1, 440.0, 660.0, 0.0, 0.09, 0.10);
                    self.noise(2400.0, 3.0, 0.16, 0.05, 0.08);
                }
                RunEvent::Placed { stop, toy, slot } => {
                    self.lifting = None;
                    self.dropping = Some((toy, stop, slot));
                    if let (Stop::Insert(g), Some(_)) = (stop, slot) {
                        let x = toy_x(stop.slot_pos(self.line_x.len()));
                        let g = g.min(self.line_x.len());
                        self.line_x.insert(g, x);
                        self.line_pop.insert(g, 0.0);
                    }
                    self.note(0, 320.0, 160.0, 0.0, 0.10, 0.08);
                }
                RunEvent::MarchStarted => {
                    self.audio.play_fanfare(FanfareKind::Spare);
                }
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
            BattleEvent::Beat { index, fighting, boosted, toy_damage } => {
                if self.cue_armed {
                    // A slow frame jumped clean over the cue: still sound the beat.
                    self.sfx_beat(index % 4 == 2);
                }
                self.cue_armed = true;
                let _ = (fighting, boosted, toy_damage);
            }
            BattleEvent::Strike { attacker, target, damage, style, boosted } => {
                let Some((tpos, tkind)) = self.viz_pos(target) else { return };
                if style == StrikeStyle::Candle {
                    // Everyone melts a little each beat: a flicker, not a wall of numbers.
                    if let Some(v) = self.viz.iter_mut().find(|v| v.id == target) {
                        v.flash = v.flash.max(0.5);
                    }
                    return;
                }
                let target_side = self.viz.iter().find(|v| v.id == target).map(|v| v.side);
                let head = tpos + Vec3::Y * unit_height(tkind);
                let from = attacker.and_then(|a| self.viz_pos(a));
                if let Some(a) = attacker {
                    if let Some(v) = self.viz.iter_mut().find(|v| v.id == a) {
                        v.lunge = 0.0;
                    }
                }
                if let Some(v) = self.viz.iter_mut().find(|v| v.id == target) {
                    v.flash = 1.0;
                }
                match (style, from) {
                    (StrikeStyle::Shell, Some((fpos, _))) => {
                        self.shots.push(Shot {
                            from: fpos + Vec3::new(0.5, 0.9, 0.0),
                            to: tpos + Vec3::Y * 0.5,
                            age: 0.0,
                            dur: 0.26,
                            arc: 1.6,
                            kind: ShotKind::Ball,
                        });
                        self.spawn_sparks(fpos + Vec3::new(0.6, 0.9, 0.0), 6, &SMOKE, 1.4, 0.6, 1.0);
                        self.spawn_sparks(tpos + Vec3::Y * 0.5, 12, &SMOKE, 3.0, 1.0, 4.0);
                        self.cam_shake = self.cam_shake.max(0.05);
                    }
                    (StrikeStyle::Cheese, Some((fpos, _))) => {
                        self.shots.push(Shot {
                            from: fpos + Vec3::new(-0.3, 0.8, 0.0),
                            to: head - Vec3::Y * 0.4,
                            age: 0.0,
                            dur: 0.24,
                            arc: 1.9,
                            kind: ShotKind::Cheese,
                        });
                    }
                    (StrikeStyle::Melee, Some((fpos, UnitKind::Toy(ToyKind::Soldier)))) => {
                        self.shots.push(Shot {
                            from: fpos + Vec3::new(0.8, 0.75, 0.24),
                            to: tpos + Vec3::Y * 0.5,
                            age: 0.0,
                            dur: 0.10,
                            arc: 0.0,
                            kind: ShotKind::Bullet,
                        });
                        self.spawn_sparks(fpos + Vec3::new(0.85, 0.78, 0.24), 3, &GOLD_SPARKS, 1.2, 0.3, 1.0);
                    }
                    (StrikeStyle::Boom, _) => {
                        self.spawn_sparks(tpos + Vec3::Y * 0.5, 14, &CONFETTI, 4.0, 2.0, 6.0);
                        self.cam_shake = self.cam_shake.max(0.09);
                    }
                    (StrikeStyle::Sweep, _) => {
                        self.cam_shake = self.cam_shake.max(0.07);
                    }
                    _ => {}
                }
                let palette: &[[f32; 3]] = if target_side == Some(Side::Mice) { &FLUFF } else { &GOLD_SPARKS };
                if style != StrikeStyle::Candle {
                    self.spawn_sparks(head - Vec3::Y * 0.4, if boosted { 8 } else { 4 }, palette, 2.2, 0.8, 6.0);
                }
                let class = match (target_side, boosted) {
                    (Some(Side::Toys), _) => "score-pop tone-bad",
                    (_, true) => "score-pop tone-big",
                    _ => "score-pop",
                };
                let jx = self.fx_rng.range_f32(-0.25, 0.25);
                self.push_popup(head + Vec3::new(jx, 0.15, 0.0), format!("−{damage}"), class, 0.8);
                self.sfx_strike(style, boosted);
            }
            BattleEvent::Blocked { target } => {
                if let Some((pos, kind)) = self.viz_pos(target) {
                    let p = pos + Vec3::Y * (unit_height(kind) * 0.5);
                    self.spawn_sparks(p + Vec3::X * -0.3, 5, &[[0.8, 0.85, 0.95]], 2.4, 0.6, 5.0);
                    self.push_popup(pos + Vec3::Y * (unit_height(kind) + 0.45), "clink!".into(), "score-pop tone-miss", 0.7);
                    self.note(1, 2200.0, 1800.0, 0.0, 0.06, 0.06);
                }
            }
            BattleEvent::Heal { healer, target, amount } => {
                if let Some(v) = self.viz.iter_mut().find(|v| v.id == healer) {
                    v.lunge = 0.0;
                }
                if let Some(v) = self.viz.iter_mut().find(|v| v.id == target) {
                    v.heal = 1.0;
                }
                if let Some((pos, kind)) = self.viz_pos(target) {
                    let head = pos + Vec3::Y * unit_height(kind);
                    self.spawn_sparks(pos + Vec3::Y * 0.6, 10, &HEAL_SPARKS, 1.6, 1.6, 0.5);
                    self.push_popup(head + Vec3::Y * 0.2, format!("+{amount}"), "score-pop tone-heal", 0.9);
                }
                self.note(1, 880.0, 880.0, 0.0, 0.16, 0.06);
                self.note(0, 1318.5, 1318.5, 0.06, 0.2, 0.05);
            }
            BattleEvent::Stunned { target } => {
                if let Some((pos, kind)) = self.viz_pos(target) {
                    self.push_popup(pos + Vec3::Y * (unit_height(kind) + 0.5), "dazed!".into(), "score-pop tone-miss", 0.9);
                }
            }
            BattleEvent::Died { id, side } => {
                if let Some(i) = self.viz.iter().position(|v| v.id == id) {
                    let v = self.viz.remove(i);
                    let pos = Vec3::new(v.x, 0.6, 0.0);
                    self.ghosts.push(Ghost { kind: v.kind, x: v.x, age: 0.0 });
                    match side {
                        Side::Mice => {
                            self.spawn_sparks(pos, 12, &FLUFF, 3.0, 1.6, 6.0);
                            self.sfx_squeak(matches!(v.kind, UnitKind::Mouse(MouseKind::Brute | MouseKind::King)));
                        }
                        Side::Toys => {
                            self.spawn_sparks(pos, 12, &GOLD_SPARKS, 3.0, 1.6, 7.0);
                            self.noise(900.0, 1.5, 0.0, 0.12, 0.12);
                            self.note(2, 300.0, 110.0, 0.0, 0.2, 0.06);
                            if v.kind == UnitKind::Toy(ToyKind::Jack) {
                                self.push_popup(pos + Vec3::Y * 1.4, "BOING!".into(), "score-pop tone-big", 1.0);
                            }
                        }
                    }
                }
            }
            BattleEvent::Summoned { id } => {
                let Some(battle) = &self.run.battle else { return };
                let Some((_, _, unit)) = battle.unit(id) else { return };
                let kind = unit.kind;
                let king_x = self
                    .viz
                    .iter()
                    .find(|v| v.kind == UnitKind::Mouse(MouseKind::King))
                    .map(|v| v.x)
                    .unwrap_or(mouse_x(2.0));
                self.viz.push(Viz { id, side: Side::Mice, kind, x: king_x, lunge: 9.0, flash: 0.0, heal: 0.0, spawn: 0.0 });
                self.push_popup(Vec3::new(king_x, 2.6, 0.0), "To me, Pip-squeaks!".into(), "score-pop tone-bad", 1.2);
                self.sfx_squeak(true);
            }
            BattleEvent::Rolled { roll } => {
                let top = self.drum_top();
                match roll {
                    Roll::Hit(_) if self.tap_wasted => {
                        self.drum_hit = 0.0;
                        self.drum_grade = Some(Grade::Fumble);
                        self.sfx_roll(Grade::Fumble);
                        self.push_drum_popup("Nobody was swinging!<small>roll on a GOLD beat</small>".into(), "score-pop tone-bad", 1.5);
                        self.banner_flash = Some(("Wasted roll — wait for a GOLD beat".into(), 1.2));
                    }
                    Roll::Hit(grade) | Roll::Practice(grade) if grade != Grade::Fumble => {
                        self.drum_hit = 0.0;
                        self.drum_flash = 1.0;
                        self.drum_grade = Some(grade);
                        self.sfx_roll(grade);
                        let practice = matches!(roll, Roll::Practice(_));
                        let (text, class) = match (grade, practice) {
                            (Grade::Perfect, false) => ("PERFECT ROLL!<small>toys hit ×2</small>", "score-pop tone-big"),
                            (_, false) => ("Drum roll!<small>toys hit ×1.5</small>", "score-pop"),
                            (Grade::Perfect, true) => ("Perfect!<small>warm-up</small>", "score-pop"),
                            (_, true) => ("Good!<small>warm-up</small>", "score-pop"),
                        };
                        self.push_drum_popup(text.into(), class, 1.1);
                        let n = if grade == Grade::Perfect { 26 } else { 12 };
                        // The drum hangs right in front of the lens; throw its sparks out into the room
                        // along the same line of sight so they are not the size of the screen.
                        let eye = self.cam.pos();
                        let out = eye + (top - eye) * (self.cam.dist * 0.75 / 1.5);
                        self.spawn_sparks(out, n, &GOLD_SPARKS, 4.0, 2.4, 7.0);
                        if !practice {
                            self.banner_flash = Some((
                                if grade == Grade::Perfect { "PERFECT ROLL! ×2".into() } else { "Drum roll! ×1.5".into() },
                                1.0,
                            ));
                        }
                    }
                    Roll::Fumble | Roll::Practice(_) | Roll::Hit(_) => {
                        self.drum_hit = 0.0;
                        self.drum_grade = Some(Grade::Fumble);
                        self.sfx_roll(Grade::Fumble);
                        let text = if matches!(roll, Roll::Practice(_)) {
                            "Off the beat<small>tap as the ring closes</small>"
                        } else {
                            "Off the beat!<small>the drum needs a rest</small>"
                        };
                        self.push_drum_popup(text.into(), "score-pop tone-miss", 1.1);
                    }
                    Roll::NotReady => {
                        self.drum_hit = 0.0;
                        self.noise(300.0, 1.0, 0.0, 0.04, 0.05);
                    }
                    Roll::Idle => {}
                }
            }
            BattleEvent::DrumReady => {
                self.note(1, 660.0, 880.0, 0.0, 0.06, 0.05);
            }
            BattleEvent::CandleLow => {
                self.push_popup(Vec3::new(0.0, 3.0, 0.0), "The candle is guttering!<small>everyone starts to melt</small>".into(), "score-pop tone-bad", 2.2);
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

        if self.demo {
            self.demo_drive(raw_dt);
        }
        let run = &mut self.run;
        self.timestep.advance(raw_dt, |dt| run.step(dt));
        self.handle_events();

        // The drum cue: a thump as the ring closes, a beat ahead of the blows.
        if let (Phase::Battle, Some(b)) = (self.run.phase, &self.run.battle) {
            if self.cue_armed && b.time_to_cue() <= 0.0 && b.outcome.is_none() {
                self.cue_armed = false;
                let accent = b.fight_beat() % 4 == 3;
                self.drum_flash = self.drum_flash.max(0.45);
                self.sfx_beat(accent);
            }
        }

        // Ease the mice forward for the march, back to their corner while planning.
        let ease_target = match self.run.phase {
            Phase::March { t } => 1.0 - smooth(t / (MARCH_TIME * 0.8)),
            Phase::Battle | Phase::Aftermath { .. } | Phase::GameOver { .. } => 0.0,
            _ => 1.0,
        };
        self.ease += (ease_target - self.ease) * (1.0 - (-10.0 * raw_dt).exp());

        let show_drum = self.run.phase == Phase::Battle;
        let k = 1.0 - (-8.0 * raw_dt).exp();
        self.drum_show += ((show_drum as u8 as f32) - self.drum_show) * k;
        self.drum_hit += raw_dt;
        self.drum_flash = (self.drum_flash - raw_dt * 3.0).max(0.0);
        if let Some((_, ttl)) = &mut self.banner_flash {
            *ttl -= raw_dt;
            if *ttl <= 0.0 {
                self.banner_flash = None;
            }
        }

        self.update_viz(raw_dt);
        self.update_claw(raw_dt);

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
        let k = 1.0 - (-9.0 * dt).exp();
        if let Some(battle) = &self.run.battle {
            for v in &mut self.viz {
                let slot = battle.line(v.side).iter().position(|u| u.id == v.id);
                if let Some(i) = slot {
                    let target = match v.side {
                        Side::Toys => toy_x(i as f32),
                        Side::Mice => mouse_x(i as f32),
                    };
                    v.x += (target - v.x) * k;
                }
                v.lunge += dt;
                v.flash = (v.flash - dt * 4.0).max(0.0);
                v.heal = (v.heal - dt * 2.0).max(0.0);
                v.spawn = (v.spawn + dt * 4.0).min(1.0);
            }
        }
        // Planning: toys shuffle apart to show where the held toy would squeeze in.
        let gap = match self.run.selected_stop() {
            Some(Stop::Insert(g)) => Some(g),
            _ => None,
        };
        for (i, x) in self.line_x.iter_mut().enumerate() {
            let shift = match gap {
                Some(g) if i >= g => 0.22,
                Some(_) => -0.22,
                None => 0.0,
            };
            *x += (toy_x(i as f32 + shift) - *x) * k;
        }
        for p in &mut self.line_pop {
            *p = (*p - dt * 2.5).max(0.0);
        }
    }

    /// Where a stop sits in the world.
    fn stop_pos(&self, stop: Stop) -> Vec3 {
        match stop {
            Stop::Discard => Vec3::new(toy_x(5.6), 0.75, 0.0),
            _ => Vec3::new(toy_x(stop.slot_pos(self.run.line.len())), 0.0, 0.0),
        }
    }

    fn update_claw(&mut self, dt: f32) {
        let park = Vec3::new(shelf_x(0) - 0.4, RAIL_Y - 0.55, SHELF_Z);
        let carry_y = 3.45;
        let (target, grip) = match self.run.phase {
            Phase::Browse => {
                let stops = self.run.shelf_stops();
                let pos = self.run.sweep.pos();
                let (a, b) = (pos.floor() as usize, pos.ceil() as usize);
                let xa = stops.get(a).map(|s| shelf_x(*s)).unwrap_or(park.x);
                let xb = stops.get(b).map(|s| shelf_x(*s)).unwrap_or(xa);
                (Vec3::new(lerp(xa, xb, pos.fract()), SHELF_Y + 2.25, SHELF_Z), 0.0)
            }
            Phase::Grab { t, shelf } => {
                let u = t / GRAB_TIME;
                let h = self.lifting.map(|o| scene::toy_height(o.kind)).unwrap_or(1.4) * 0.85;
                if u < 0.4 {
                    let d = smooth(u / 0.3);
                    (Vec3::new(shelf_x(shelf), lerp(SHELF_Y + 2.25, SHELF_Y + h + 0.5, d), SHELF_Z), smooth((u - 0.2) / 0.2))
                } else {
                    let v = smooth((u - 0.4) / 0.6);
                    let back = toy_x(self.run.line.len() as f32 - 0.5);
                    (
                        Vec3::new(lerp(shelf_x(shelf), back, v), lerp(SHELF_Y + h + 0.5, carry_y, v.min(0.5) * 2.0), lerp(SHELF_Z, 0.0, v)),
                        1.0,
                    )
                }
            }
            Phase::Place => {
                let pos = self.run.sweep.pos();
                let (a, b) = (pos.floor() as usize, pos.ceil() as usize);
                let pa = self.run.stops.get(a).map(|s| self.stop_pos(*s)).unwrap_or(park);
                let pb = self.run.stops.get(b).map(|s| self.stop_pos(*s)).unwrap_or(pa);
                (Vec3::new(lerp(pa.x, pb.x, pos.fract()), carry_y, 0.0), 1.0)
            }
            Phase::Drop { t, stop } => {
                let u = t / DROP_TIME;
                let at = self.stop_pos(stop);
                let h = self.dropping.map(|(toy, ..)| scene::toy_height(toy.kind)).unwrap_or(1.4) * 0.85;
                let low = at.y + h + 0.5;
                if u < 0.5 {
                    (Vec3::new(at.x, lerp(carry_y, low, smooth(u / 0.45)), 0.0), 1.0)
                } else {
                    (Vec3::new(at.x, lerp(low, carry_y, smooth((u - 0.5) / 0.5)), 0.0), 0.0)
                }
            }
            _ => (park, 0.0),
        };
        // Sweeps follow the sim closely; everything else glides.
        let rate = if matches!(self.run.phase, Phase::Browse | Phase::Place | Phase::Grab { .. } | Phase::Drop { .. }) { 30.0 } else { 5.0 };
        let k = 1.0 - (-rate * dt).exp();
        self.claw += (target - self.claw) * k;
        self.grip += (grip - self.grip) * (1.0 - (-20.0 * dt).exp());

        // The dropped toy lands halfway through the drop.
        if let Phase::Drop { t, stop } = self.run.phase {
            if t / DROP_TIME >= 0.5 {
                if let Some((toy, _, slot)) = self.dropping.take() {
                    let at = self.stop_pos(stop);
                    match stop {
                        Stop::Merge(_) => {
                            self.spawn_sparks(at + Vec3::Y * 0.8, 22, &GOLD_SPARKS, 3.2, 2.2, 5.0);
                            let label = if toy.copies >= MAX_COPIES { "MAX!".to_string() } else { stars(toy.star()) };
                            self.push_popup(at + Vec3::Y * (scene::toy_height(toy.kind) + 0.5), format!("{label}<small>{}</small>", toy_stats(toy)), "score-pop tone-big", 1.3);
                            self.audio.play_chimney_chime(toy.copies as u32, true);
                        }
                        Stop::Discard => {
                            self.spawn_sparks(at + Vec3::Y * 0.3, 8, &SMOKE, 1.5, 1.0, 3.0);
                            self.push_popup(at + Vec3::Y * 1.2, "+20<small>back in the chest</small>".into(), "score-pop tone-miss", 1.1);
                            self.note(0, 200.0, 90.0, 0.0, 0.12, 0.12);
                        }
                        _ => {
                            self.spawn_sparks(at + Vec3::Y * 0.1, 8, &FLUFF, 1.8, 0.6, 4.0);
                            self.note(0, 160.0, 70.0, 0.0, 0.10, 0.16);
                            self.noise(300.0, 1.2, 0.0, 0.05, 0.08);
                        }
                    }
                    if let Some(p) = slot.and_then(|s| self.line_pop.get_mut(s)) {
                        *p = 1.0;
                    }
                }
            }
        }
    }

    // --- HUD --------------------------------------------------------------------------------

    fn hearts(&self) -> String {
        (0..START_HEARTS).map(|i| if i < self.run.hearts { '♥' } else { '♡' }).collect()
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
            format!("{hearts} W{} • {}", run.wave, run.score)
        } else {
            format!("{hearts} W{}", run.wave)
        };
        let status = match run.phase {
            Phase::Title => "Tap to open the toy shelf".to_string(),
            Phase::Browse | Phase::Grab { .. } => {
                let n = run.picks_left + matches!(run.phase, Phase::Grab { .. }) as u8;
                let total = n.max(1);
                format!("{lead} • TAP to grab a toy ({total} to pick)")
            }
            Phase::Place | Phase::Drop { .. } => format!("{lead} • TAP to set it down"),
            Phase::March { .. } => format!("{lead} • To arms! Tap the drum ON the beat"),
            Phase::Battle => {
                let text = match (&self.banner_flash, &run.battle) {
                    (Some((text, _)), _) => text.clone(),
                    (_, Some(b)) if b.in_lead_in() => "Feel the beat… tap as the ring closes".to_string(),
                    (_, Some(b)) if b.pending_roll().is_some() => "Drum roll!".to_string(),
                    (_, Some(b)) if b.cooldown > 0 => {
                        format!("Drum resting… {}", "●".repeat(b.cooldown as usize))
                    }
                    (_, Some(b)) => {
                        let next = b.toy_power_next();
                        if next > 0 && next >= b.toy_power_peak(b.drum_interval()) {
                            "GOLD beat! Tap when the ring closes".to_string()
                        } else {
                            "Drum ready — wait for the GOLD ring".to_string()
                        }
                    }
                    _ => String::new(),
                };
                format!("{lead} • {text}")
            }
            Phase::Aftermath { t, won } => {
                if t < AFTERMATH_GUARD {
                    if won { "Hurrah!".to_string() } else { "Oh no!".to_string() }
                } else if won {
                    "Tap for the toy shelf".to_string()
                } else if run.hearts == 0 {
                    "Tap to continue".to_string()
                } else {
                    "Tap to pick three more toys and try again".to_string()
                }
            }
            Phase::GameOver { t } => {
                if t > 1.2 { "Tap for a new parade".to_string() } else { "The parade is over".to_string() }
            }
        };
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
    }

    /// A line about the most notable mouse in the coming wave.
    fn enemy_hint(&self) -> &'static str {
        let order = [MouseKind::King, MouseKind::Brute, MouseKind::Shield, MouseKind::Slinger, MouseKind::Pip, MouseKind::Mouse];
        // Prefer the kind this wave introduces (the earliest wave it appears in is this one).
        let seen_before = |k: MouseKind| (1..self.run.wave).any(|w| crate::run::wave_mice(w).iter().any(|m| m.kind == k));
        let present = |k: MouseKind| self.run.enemy.iter().any(|m| m.kind == k);
        order
            .iter()
            .find(|k| present(**k) && !seen_before(**k))
            .or_else(|| order.iter().find(|k| present(**k)))
            .map(|k| k.blurb())
            .unwrap_or("")
    }

    fn describe_stop(&self, stop: Stop, offer: Offer) -> String {
        let line = &self.run.line;
        match stop {
            Stop::Insert(0) if line.is_empty() => "Set it down to start your line".to_string(),
            Stop::Insert(0) => "Drop at the <b>FRONT</b> — first to fight, first to get hit".to_string(),
            Stop::Insert(g) if g >= line.len() => "Drop at the <b>BACK</b> — safe from bites, not from cheese".to_string(),
            Stop::Insert(g) => format!("Drop into the <b>GAP</b> — it becomes toy {} from the front", g + 1),
            Stop::Merge(i) => {
                let merged = Toy { kind: offer.kind, copies: (line[i].copies + offer.copies).min(MAX_COPIES) };
                format!("<b>MERGE</b> → {} <span class=\"parade-stats\">{}</span>", toy_label(merged), toy_stats(merged))
            }
            Stop::Replace(i) => format!("<b>SWAP OUT</b> your {}", toy_label(line[i])),
            Stop::Discard => "Back in the toy chest (+20 points)".to_string(),
        }
    }

    fn card_html(&self) -> String {
        let run = &self.run;
        let wave_line = format!(
            "<div class=\"parade-wave\">Wave {} — {}</div>",
            run.wave,
            wave_title(run.wave)
        );
        match run.phase {
            Phase::Title => format!(
                "<div class=\"parade-card\"><div class=\"parade-title\">Nutcracker Parade</div>\
                 <div>The Mouse King's army is coming for the presents!</div>\
                 <ol class=\"parade-how\"><li><b>Tap</b> to grab a toy when the claw is over it</li>\
                 <li><b>Tap</b> again to set it down in your line</li>\
                 <li>In battle, <b>tap on the beat</b> to roll the drum</li></ol>{}</div>",
                if self.best_wave > 0 {
                    format!("<div class=\"parade-wave\">Best: wave {} • {} points</div>", self.best_wave, self.best_score)
                } else {
                    String::new()
                }
            ),
            Phase::Browse => {
                let Some(offer) = run.selected_shelf().and_then(|s| run.shelf[s]) else { return String::new() };
                let toy = offer.toy();
                let owned = run.line.iter().filter(|t| t.kind == offer.kind).min_by_key(|t| t.copies);
                let note = match owned {
                    Some(t) if t.copies < MAX_COPIES => "<div class=\"parade-note\">You have one — drop it on top to MERGE</div>".to_string(),
                    Some(_) => "<div class=\"parade-note\">Yours is already MAX</div>".to_string(),
                    None if run.line.len() >= LINE_CAP => "<div class=\"parade-note is-warn\">Line is full — this would SWAP OUT a toy</div>".to_string(),
                    None => String::new(),
                };
                let gilded = if offer.copies > 1 { " <span class=\"parade-gilded\">GILDED ×2</span>" } else { "" };
                format!(
                    "<div class=\"parade-card\">{wave_line}\
                     <div class=\"parade-name\">{}{gilded} <span class=\"parade-stats\">{}</span></div>\
                     <div>{}</div>{note}\
                     <div class=\"parade-foe\">{}</div></div>",
                    toy_label(toy),
                    toy_stats(toy),
                    toy.blurb(),
                    self.enemy_hint()
                )
            }
            Phase::Grab { .. } | Phase::Place => {
                let Some(offer) = run.held else { return String::new() };
                let where_ = match run.selected_stop() {
                    Some(stop) => self.describe_stop(stop, offer),
                    None => "Up it goes…".to_string(),
                };
                format!(
                    "<div class=\"parade-card\">{wave_line}\
                     <div class=\"parade-name\">{} <span class=\"parade-stats\">{}</span></div>\
                     <div>{}</div><div class=\"parade-note\">{where_}</div></div>",
                    toy_label(offer.toy()),
                    toy_stats(offer.toy()),
                    offer.toy().blurb()
                )
            }
            Phase::Drop { .. } | Phase::March { .. } => format!("<div class=\"parade-card\">{wave_line}</div>"),
            Phase::Battle => String::new(),
            Phase::Aftermath { t, .. } if t < 0.7 => String::new(),
            Phase::Aftermath { .. } => {
                let Some(r) = run.last else { return String::new() };
                let drum = if r.perfect + r.good > 0 {
                    format!(
                        "<div>Drum: {} perfect, {} good — {} extra damage</div>",
                        r.perfect, r.good, r.drum_bonus
                    )
                } else {
                    "<div>Tip: tap as the gold ring closes to double your toys' blows</div>".to_string()
                };
                if r.crowned {
                    let stars_n = run.hearts.clamp(1, 3) as usize;
                    let star_str: String = (0..3).map(|i| if i < stars_n { '★' } else { '☆' }).collect();
                    format!(
                        "<div class=\"result-card\"><div class=\"result-stars\">{star_str}</div>\
                         <div class=\"parade-title\">The Mouse King is toppled!</div>\
                         <div class=\"result-score\">+{} • Score {}</div>{drum}\
                         <div class=\"result-new\">The presents are safe… but more mice are coming. How long can the parade hold?</div></div>",
                        r.points, run.score
                    )
                } else if r.won {
                    let flawless = if r.flawless { "<div class=\"result-new\">Flawless — not one toy toppled! +50</div>" } else { "" };
                    format!(
                        "<div class=\"result-card\"><div class=\"parade-title\">Wave {} cleared!</div>\
                         <div class=\"result-score\">+{} • Score {}</div>{flawless}{drum}</div>",
                        r.wave, r.points, run.score
                    )
                } else {
                    let left = match run.hearts {
                        0 => "That was the last heart.".to_string(),
                        1 => "One heart left!".to_string(),
                        n => format!("{n} hearts left."),
                    };
                    format!(
                        "<div class=\"result-card\"><div class=\"parade-title\">The mice broke through!</div>\
                         <div class=\"result-lost\">♥ lost — {left}</div>{drum}</div>"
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
                     <div>Waves cleared: {} • Perfect rolls: {}</div>\
                     <div class=\"result-score\">Score {}</div>{best}</div>",
                    run.cleared, run.perfects, run.score
                )
            }
        }
    }

    fn sync_overlay(&mut self, view_proj: Mat4) {
        let Some(layer) = &self.hud.overlay else { return };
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

        // Stat tags under every figure while planning.
        let planning = matches!(
            self.run.phase,
            Phase::Title | Phase::Browse | Phase::Grab { .. } | Phase::Place | Phase::Drop { .. } | Phase::March { .. }
        );
        // Tags are nudged down a row when they would sit on top of one another.
        let big = vw >= 1500.0 && vh >= 800.0;
        let char_w = if vw < 520.0 { 6.4 } else if big { 9.6 } else { 7.2 };
        let row = if big { 22.0 } else { 16.0 };
        let mut placed: Vec<(f32, f32, f32)> = Vec::new();
        let mut tag = |html: &mut String, off: (f32, f32), pos: Vec3, text: String, class: &str| {
            let Some((x, y)) = project(pos) else { return };
            let (x, mut y) = (x + off.0, y + off.1);
            let w = text.chars().count() as f32 * char_w + 12.0;
            for _ in 0..3 {
                if placed.iter().any(|(px, py, pw)| (px - x).abs() < (pw + w) * 0.5 && (py - y).abs() < row - 1.0) {
                    y += row;
                }
            }
            placed.push((x, y, w));
            html.push_str(&format!(
                r#"<div class="parade-tag {class}" style="left:{:.0}px;top:{:.0}px">{text}</div>"#,
                x.round(),
                y.round()
            ));
        };
        if planning {
            // Where the held toy is about to go, in one loud word.
            if let Some(stop) = self.run.selected_stop() {
                let word = match stop {
                    Stop::Insert(0) if !self.run.line.is_empty() => "FRONT",
                    Stop::Insert(g) if g >= self.run.line.len() && g > 0 => "BACK",
                    Stop::Insert(_) => "HERE",
                    Stop::Merge(_) => "MERGE",
                    Stop::Replace(_) => "SWAP OUT",
                    Stop::Discard => "TOY CHEST",
                };
                let at = self.stop_pos(stop);
                tag(&mut html, (0.0, 0.0), Vec3::new(at.x, -0.05, 0.75), word.to_string(), "is-selected");
            }
            for (i, toy) in self.run.line.iter().enumerate() {
                let hidden = matches!(self.dropping, Some((_, Stop::Insert(_) | Stop::Replace(_), Some(s))) if s == i);
                if !hidden {
                    let x = self.line_x.get(i).copied().unwrap_or(toy_x(i as f32));
                    tag(&mut html, (0.0, 0.0), Vec3::new(x, -0.05, 0.75), toy_stats(*toy), "is-toy");
                }
            }
            for (i, m) in self.run.enemy.iter().enumerate() {
                tag(&mut html, (0.0, 0.0),
                    Vec3::new(mouse_x(i as f32) + AT_EASE * self.ease, -0.05, 0.75),
                    format!("⚔{} ♥{}", m.atk(), m.max_hp()),
                    "is-mouse",
                );
            }
            if matches!(self.run.phase, Phase::Browse | Phase::Grab { .. }) {
                let selected = self.run.selected_shelf();
                for slot in 0..SHELF {
                    if let Some(offer) = self.run.shelf[slot] {
                        let class = if selected == Some(slot) { "is-offer is-selected" } else { "is-offer" };
                        let extra = if offer.copies > 1 { " ×2" } else { "" };
                        tag(&mut html, (0.0, 0.0),
                            Vec3::new(shelf_x(slot), SHELF_Y - 0.22, SHELF_Z + 0.6),
                            format!("{}{extra}", toy_stats(offer.toy())),
                            class,
                        );
                    }
                }
            }
        } else if let (Phase::Battle | Phase::Aftermath { .. }, Some(battle)) = (self.run.phase, &self.run.battle) {
            // Health in numbers, riding just above each bar.
            for v in &self.viz {
                let Some((side, _, unit)) = battle.unit(v.id) else { continue };
                let text = if unit.armor > 0 { format!("{} 🛡{}", unit.hp.max(0), unit.armor) } else { unit.hp.max(0).to_string() };
                let class = if side == Side::Toys { "is-hp is-toy" } else { "is-hp is-mouse" };
                // Just above the bar; beside it on tall screens, where the line runs up the page.
                let off = if self.tall > 0.5 { (30.0, -8.0) } else { (0.0, -row - 6.0) };
                tag(&mut html, off, Vec3::new(v.x, unit_height(v.kind) + 0.14, 0.0), text, class);
            }
        }

        for p in &self.popups {
            let age = p.max_ttl - p.ttl;
            let world = if p.at_drum { self.drum_top() + self.cam_up * (age * 0.04) } else { p.pos + Vec3::Y * (age * 0.8) };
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
            layer.set_inner_html(&html);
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
            pts.push(Vec3::new(shelf_x(0) - 0.9, RAIL_Y + 0.2, SHELF_Z));
            pts.push(Vec3::new(shelf_x(4) + 0.9, RAIL_Y + 0.2, SHELF_Z));
            pts.push(Vec3::new(toy_x(6.3), 1.0, 0.8));
        } else {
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
        // Safe area in NDC: clear of the top bar (and the card while planning) and the banner.
        let planning = !matches!(self.run.phase, Phase::Battle);
        let h = css_h.max(240.0);
        // (On short screens the card sits in the corner instead of across the top.)
        let top = 1.0 - 2.0 * (if planning && h >= 480.0 { 150.0 } else { 62.0 }) / h;
        // In battle the bottom of the screen belongs to the drum.
        let bottom = if self.run.phase == Phase::Battle { lerp(self.drum_ndc_y() + 0.36, -0.7, tall) } else { -1.0 + 2.0 * 56.0 / h };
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

    fn unit_mesh(&self, kind: UnitKind) -> (&GpuMesh, f32, [f32; 3]) {
        match kind {
            UnitKind::Toy(k) => (&self.meshes.toys[k.index()], 1.0, WHITE),
            UnitKind::Mouse(k) => {
                let tint = if k == MouseKind::Pip { [1.2, 1.12, 1.0] } else { WHITE };
                (&self.meshes.mice[k.index()], scene::mouse_scale(k), tint)
            }
        }
    }

    /// A camera-facing quad-ish box at `pos`.
    fn billboard(&self, pos: Vec3, w: f32, h: f32) -> Mat4 {
        Mat4::from_cols(
            (self.cam_right * w).extend(0.0),
            (self.cam_up * h).extend(0.0),
            (self.cam_fwd * 0.03).extend(0.0),
            pos.extend(1.0),
        )
    }

    fn draw_stars(&self, top: Vec3, toy: Toy, scale: f32) {
        let n = toy.star();
        let tint = if toy.copies >= MAX_COPIES { [1.5, 1.2, 0.5] } else { [1.25, 0.95, 0.25] };
        for i in 0..n {
            let off = (i as f32 - (n as f32 - 1.0) * 0.5) * 0.27 * scale;
            let model = Mat4::from_cols(
                (self.cam_right * scale).extend(0.0),
                (self.cam_up * scale).extend(0.0),
                (self.cam_fwd * scale).extend(0.0),
                (top + self.cam_right * off).extend(1.0),
            );
            self.renderer.draw_mesh(&self.meshes.star, model, tint, 0.0, 1.0);
        }
    }

    fn draw_hp_bar(&self, top: Vec3, frac: f32, side: Side, width: f32) {
        let r = &self.renderer;
        let frac = frac.clamp(0.0, 1.0);
        r.draw_mesh(&self.meshes.unit_box, self.billboard(top, width + 0.06, 0.15), [0.05, 0.06, 0.1], 0.0, 1.0);
        let color = match side {
            Side::Toys => mix3([1.0, 0.25, 0.2], [0.3, 1.0, 0.5], smooth(frac * 1.4 - 0.2)),
            Side::Mice => [1.0, 0.55, 0.2],
        };
        if frac > 0.0 {
            let pos = top - self.cam_right * (width * (1.0 - frac) * 0.5) - self.cam_fwd * 0.03;
            r.draw_mesh(&self.meshes.unit_box, self.billboard(pos, width * frac, 0.09), color, 0.0, 1.0);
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
        let phase = battle.phase();
        let cue = battle.cue_phase();
        for v in &self.viz {
            let Some((side, idx, unit)) = battle.unit(v.id) else { continue };
            let (mesh, scale, base_tint) = self.unit_mesh(v.kind);
            let dir = if side == Side::Toys { 1.0 } else { -1.0 };
            let acting = battle.will_act(side, idx);
            let wind = if acting { smooth(phase / cue) } else { 0.0 };
            let hit = bump(v.lunge / 0.26);
            let mut pose = Pose::at(Vec3::new(v.x, FLOOR_Y, 0.0));
            pose.yaw = if side == Side::Toys { 0.0 } else { PI };
            pose.scale = scale * (0.3 + 0.7 * smooth(v.spawn));
            pose.pos.y += 0.025 * (t * 3.0 + v.id as f32 * 1.7).sin().abs();
            pose.lean = 0.20 * wind - 0.42 * hit;
            pose.squash = 1.0 + 0.07 * wind - 0.06 * hit;
            let mut reach = 0.42;
            match v.kind {
                UnitKind::Toy(ToyKind::Cannon) => {
                    // Recoil instead of a lunge.
                    reach = -0.3;
                    pose.lean = -0.10 * wind + 0.25 * hit;
                }
                UnitKind::Toy(ToyKind::Ballerina) => {
                    pose.yaw += TAU * smooth(v.lunge / 0.32);
                    reach = 0.2;
                    pose.lean = 0.0;
                }
                UnitKind::Toy(ToyKind::Angel) => {
                    reach = 0.0;
                    pose.lean = 0.0;
                    pose.pos.y += 0.35 * hit + 0.12 * wind;
                }
                UnitKind::Toy(ToyKind::Soldier) => reach = 0.12,
                UnitKind::Toy(ToyKind::Drummer) => {
                    pose.pos.y += 0.06 * bump(phase * 2.0);
                }
                UnitKind::Toy(ToyKind::Jack) => {
                    pose.squash += 0.12 * hit + 0.04 * (t * 5.0 + v.id as f32).sin();
                }
                UnitKind::Mouse(MouseKind::Slinger) => {
                    reach = 0.1;
                }
                UnitKind::Mouse(MouseKind::King) => reach = 0.6,
                _ => {}
            }
            pose.pos.x += dir * (reach * hit - 0.10 * wind);
            if unit.stun > 0 {
                pose.lean = 0.25 * (t * 9.0).sin();
            }
            if cheer == Some(side) {
                pose.pos.y += 0.28 * (t * 8.0 + v.id as f32).sin().abs();
            }
            // Gold glow = about to swing (mice glow angry red).
            let glow = wind * (0.75 + 0.25 * (t * 16.0).sin());
            let warm = if side == Side::Toys { [1.35, 1.15, 0.55] } else { [1.4, 0.7, 0.6] };
            pose.tint = mix3(base_tint, warm, glow * 0.7);
            pose.tint = mix3(pose.tint, [1.9, 1.2, 1.1], v.flash);
            pose.tint = mix3(pose.tint, [0.7, 1.6, 0.9], v.heal * 0.7);
            pose.emissive = 0.08 + 0.3 * glow + 0.5 * v.flash + 0.3 * v.heal;
            self.draw_pose(mesh, &pose, true);
            if let UnitKind::Toy(k) = v.kind {
                self.draw_toy_extras(k, &pose);
            }
            let top = Vec3::new(v.x, unit_height(v.kind) + 0.14, 0.0);
            let width = if scale > 1.2 { 1.0 } else { 0.62 };
            self.draw_hp_bar(top, unit.hp as f32 / unit.max_hp.max(1) as f32, side, width);
            if unit.armor > 0 {
                let model = self.billboard(top - self.cam_right * (width * 0.5 + 0.12), 0.14, 0.17);
                self.renderer.draw_mesh(&self.meshes.unit_box, model, [0.75, 0.8, 0.95], 0.6, 0.6);
            }
        }
        for g in &self.ghosts {
            let (mesh, scale, tint) = self.unit_mesh(g.kind);
            let u = g.age / 0.7;
            let toy = matches!(g.kind, UnitKind::Toy(_));
            let mut pose = Pose::at(Vec3::new(g.x, FLOOR_Y + 0.5 * bump(u * 1.2), 0.0));
            pose.yaw = if toy { 0.0 } else { PI };
            pose.lean = 1.5 * smooth(u * 1.6);
            pose.scale = scale * (1.0 - smooth((u - 0.55) / 0.45));
            pose.tint = mix3(tint, [0.6, 0.6, 0.7], u);
            self.draw_pose(mesh, &pose, false);
        }
    }

    fn draw_claw(&self) {
        let r = &self.renderer;
        let m = &self.meshes;
        let hub = self.claw;
        r.draw_mesh(&m.trolley, Mat4::from_translation(Vec3::new(hub.x, RAIL_Y + 0.12, hub.z)), WHITE, 0.3, 0.1);
        let len = (RAIL_Y - hub.y).max(0.05);
        let cable = Mat4::from_translation(Vec3::new(hub.x, RAIL_Y, hub.z)) * Mat4::from_scale(Vec3::new(1.0, len, 1.0));
        r.draw_mesh(&m.cable, cable, WHITE, 0.2, 0.1);
        let base = Mat4::from_translation(hub);
        r.draw_mesh(&m.claw_hub, base, WHITE, 0.4, 0.15);
        for i in 0..3 {
            let model = base
                * Mat4::from_rotation_y(i as f32 * TAU / 3.0 + 0.5)
                * Mat4::from_translation(Vec3::new(0.02, -0.02, 0.0))
                * Mat4::from_rotation_z(-0.55 * self.grip + 0.25);
            r.draw_mesh(&m.claw_finger, model, WHITE, 0.5, 0.15);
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
        self.aspect = aspect;
        self.css_h = css_h as f32;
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
        let battle_heat = self.drum_show;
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
                Vec3::new(self.claw.x, self.claw.y - 0.6, self.claw.z + 0.5),
            ],
            point_col: [
                [1.0 * flicker, 0.75 * flicker, 0.4],
                [1.05, 0.82, 0.55],
                [0.45 + 0.3 * battle_heat, 0.42, 0.7 - 0.2 * battle_heat],
                [0.5 * (1.0 - battle_heat), 0.45 * (1.0 - battle_heat), 0.3 * (1.0 - battle_heat)],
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
            let model = Mat4::from_cols(
                self.cam_right.extend(0.0),
                self.cam_up.extend(0.0),
                self.cam_fwd.extend(0.0),
                pos.extend(1.0),
            ) * Mat4::from_scale(Vec3::splat(if alive { 1.0 } else { 0.7 }));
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
        self.draw_claw();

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
                    r.draw_mesh(&m.ball, Mat4::from_translation(pos) * Mat4::from_scale(Vec3::splat(0.06)), [1.4, 1.2, 0.6], 0.0, 1.0)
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

        self.draw_drum();
        self.draw_markers(phase);
        view_proj
    }

    /// The line, the shelf and the waiting mice while the player plans.
    fn draw_planning(&self, phase: Phase) {
        let t = self.time;
        let run = &self.run;
        let m = &self.meshes;
        let selected_stop = run.selected_stop();
        let marching = matches!(phase, Phase::March { .. });

        for (i, toy) in run.line.iter().enumerate() {
            // The toy riding the claw down is drawn by the claw until it lands.
            let riding = matches!(self.dropping, Some((_, Stop::Insert(_) | Stop::Replace(_), Some(s))) if s == i);
            if riding {
                continue;
            }
            let x = self.line_x.get(i).copied().unwrap_or(toy_x(i as f32));
            let pop = self.line_pop.get(i).copied().unwrap_or(0.0);
            let mut pose = Pose::at(Vec3::new(x, FLOOR_Y, 0.0));
            pose.pos.y += 0.02 * (t * 2.6 + i as f32 * 1.3).sin().abs();
            pose.squash = 1.0 + 0.18 * bump(1.0 - pop) * pop;
            pose.scale = 1.0 + 0.12 * pop;
            if marching {
                pose.pos.y += 0.16 * (t * 9.0 + i as f32 * 0.9).sin().abs();
            }
            match selected_stop {
                Some(Stop::Merge(s)) if s == i => {
                    pose.tint = [1.3, 1.15, 0.6];
                    pose.emissive = 0.3 + 0.15 * (t * 10.0).sin();
                    pose.pos.y += 0.06;
                }
                Some(Stop::Replace(s)) if s == i => {
                    pose.tint = [1.4, 0.6, 0.6];
                    pose.lean = 0.12 * (t * 12.0).sin();
                }
                _ => {}
            }
            self.draw_pose(&m.toys[toy.kind.index()], &pose, true);
            self.draw_toy_extras(toy.kind, &pose);
            self.draw_stars(Vec3::new(x, scene::toy_height(toy.kind) + 0.3, 0.0), *toy, 0.5);
        }

        // The mice wait their turn at the far end.
        for (i, mouse) in run.enemy.iter().enumerate() {
            let (mesh, scale, tint) = self.unit_mesh(UnitKind::Mouse(mouse.kind));
            let mut pose = Pose::at(Vec3::new(mouse_x(i as f32) + AT_EASE * self.ease, FLOOR_Y, 0.0));
            pose.yaw = PI;
            pose.scale = scale;
            pose.tint = tint;
            pose.pos.y += 0.03 * (t * 3.4 + i as f32 * 2.1).sin().abs();
            pose.lean = 0.05 * (t * 2.0 + i as f32).sin();
            if marching {
                pose.pos.y += 0.10 * (t * 11.0 + i as f32 * 1.4).sin().abs();
            }
            self.draw_pose(mesh, &pose, true);
        }

        // Toys on the shelf turn to face the camera.
        let mut toward = self.cam.offset();
        toward.y = 0.0;
        let face = -toward.z.atan2(toward.x) + 0.35;
        let selected_shelf = run.selected_shelf();
        for slot in 0..SHELF {
            let Some(offer) = run.shelf[slot] else { continue };
            let chosen = selected_shelf == Some(slot);
            let mut pose = Pose::at(Vec3::new(shelf_x(slot), SHELF_Y, SHELF_Z));
            pose.yaw = face;
            pose.scale = if chosen { 1.0 } else { 0.86 };
            if chosen {
                pose.pos.y += 0.10 + 0.05 * (t * 8.0).sin();
                pose.emissive = 0.28;
                pose.yaw += 0.25 * (t * 3.0).sin();
            }
            if offer.copies > 1 {
                pose.tint = [1.25, 1.12, 0.7];
                pose.emissive += 0.12;
            }
            self.draw_pose(&m.toys[offer.kind.index()], &pose, false);
            self.draw_toy_extras(offer.kind, &pose);
            self.draw_stars(
                Vec3::new(shelf_x(slot), SHELF_Y + scene::toy_height(offer.kind) * pose.scale + 0.32, SHELF_Z),
                offer.toy(),
                0.5,
            );
        }

        // The toy in the claw's grip.
        let riding: Option<(ToyKind, f32)> = match phase {
            Phase::Grab { t: gt, shelf } => self.lifting.map(|o| {
                let _ = shelf;
                (o.kind, if gt / GRAB_TIME < 0.4 { 0.0 } else { 1.0 })
            }),
            Phase::Place => run.held.map(|o| (o.kind, 1.0)),
            Phase::Drop { .. } => self.dropping.map(|(toy, ..)| (toy.kind, 1.0)),
            _ => None,
        };
        if let Some((kind, held)) = riding {
            let h = scene::toy_height(kind) * 0.85;
            let mut pose = if held > 0.5 {
                Pose::at(self.claw - Vec3::Y * (h + 0.5))
            } else if let Phase::Grab { shelf, .. } = phase {
                Pose::at(Vec3::new(shelf_x(shelf), SHELF_Y, SHELF_Z))
            } else {
                Pose::at(self.claw)
            };
            pose.scale = 0.92;
            pose.lean = 0.06 * (t * 5.0).sin();
            pose.yaw = if matches!(phase, Phase::Grab { .. }) { face * (1.0 - held) } else { 0.0 };
            pose.emissive = 0.2;
            self.draw_pose(&m.toys[kind.index()], &pose, pose.pos.y < 2.0);
            self.draw_toy_extras(kind, &pose);
        }
    }

    fn draw_drum(&self) {
        let show = smooth(self.drum_show);
        if show < 0.02 {
            return;
        }
        let r = &self.renderer;
        let m = &self.meshes;
        let t = self.time;
        let (pos, size) = self.drum_frame();
        let size = size * show;
        let base = Mat4::from_translation(pos)
            * Mat4::from_quat(Quat::from_rotation_arc(Vec3::Y, self.drum_axis()))
            * Mat4::from_scale(Vec3::splat(size));
        let battle = self.run.battle.as_ref().filter(|b| b.outcome.is_none());
        let ready = battle.map(|b| b.drum_ready()).unwrap_or(false);
        let banked = battle.and_then(|b| b.pending_roll());
        let cooling = battle.map(|b| b.cooldown).unwrap_or(0);
        let gold_beat = battle
            .map(|b| {
                let next = b.toy_power_next();
                next > 0 && next >= b.toy_power_peak(b.drum_interval())
            })
            .unwrap_or(false);

        let dim = if battle.is_some() && !ready && banked.is_none() { 0.55 } else { 1.0 };
        r.draw_mesh(&m.drum, base, [dim, dim, dim], 0.4, 0.1);
        let flash = self.drum_flash;
        let skin = match (banked, self.drum_grade) {
            (Some(_), _) => [0.7, 1.3, 0.8],
            (_, Some(Grade::Fumble)) if self.drum_hit < 0.5 => [1.2, 0.6, 0.6],
            _ => [0.95 * dim + flash, 0.93 * dim + flash * 0.9, 0.85 * dim + flash * 0.5],
        };
        r.draw_mesh(&m.drum_skin, base, skin, 0.2, 0.25 + 0.6 * flash);

        // Drumsticks: resting above the skin, whacking down on a tap.
        let whack = bump(self.drum_hit / 0.16);
        for (i, z) in [-0.42_f32, 0.42].into_iter().enumerate() {
            let idle = 0.05 * (t * 5.0 + i as f32 * PI).sin();
            let model = base
                * Mat4::from_translation(Vec3::new(-1.35, 0.62, z))
                * Mat4::from_rotation_y(if z > 0.0 { 0.28 } else { -0.28 })
                * Mat4::from_rotation_z(0.12 + idle - 0.62 * whack);
            r.draw_mesh(&m.stick, model, WHITE, 0.3, 0.15);
        }

        // Cooldown pips along the front rim.
        if let Some(b) = battle {
            let n = b.drum_interval();
            for i in 0..n {
                let a = FRAC_PI_2 + (i as f32 - (n as f32 - 1.0) * 0.5) * 0.36;
                let lit = i >= cooling;
                let pos = Vec3::new(a.cos() * 1.08, -0.02, a.sin() * 1.08);
                let model = base * Mat4::from_translation(pos) * Mat4::from_scale(Vec3::splat(1.3));
                r.draw_mesh(&m.bulb, model, if lit { [1.3, 1.05, 0.35] } else { [0.2, 0.2, 0.26] }, 0.0, if lit { 1.0 } else { 0.2 });
            }
        }

        // The approach ring: it closes onto the rim exactly on the beat.
        if let Some(b) = battle {
            let ttc = b.time_to_cue();
            let u = (ttc / (b.period - crate::battle::LATE)).clamp(0.0, 1.0);
            let radius = 1.0 + 0.9 * u;
            let (tint, alpha) = if banked.is_some() {
                ([0.5, 1.2, 0.6], 0.5)
            } else if ready && gold_beat {
                ([1.4, 1.1, 0.3], 0.95)
            } else if ready || b.in_lead_in() {
                ([1.0, 1.0, 1.0], 0.55)
            } else {
                ([0.5, 0.55, 0.7], 0.22)
            };
            if ttc > 0.0 && (ready || banked.is_some() || b.in_lead_in()) {
                let model = base * Mat4::from_translation(Vec3::Y * 0.05) * Mat4::from_scale(Vec3::new(radius, 1.0, radius));
                r.draw_translucent(&m.ring_thin, model, tint, 1.0, alpha);
            }
            // The target rim it is closing onto.
            let model = base * Mat4::from_translation(Vec3::Y * 0.04) * Mat4::from_scale(Vec3::new(1.03, 1.0, 1.03));
            r.draw_translucent(&m.ring_thin, model, tint, 1.0, 0.35 + 0.5 * flash);
        }
    }

    /// Translucent floor markers: where the claw can go, who swings next.
    fn draw_markers(&self, phase: Phase) {
        let r = &self.renderer;
        let m = &self.meshes;
        let t = self.time;
        let pulse = 0.5 + 0.5 * (t * 9.0).sin();
        let floor = FLOOR_Y + 0.02;

        match phase {
            Phase::Browse => {
                if let Some(slot) = self.run.selected_shelf() {
                    let s = 0.52 + 0.04 * pulse;
                    let model = Mat4::from_translation(Vec3::new(shelf_x(slot), SHELF_Y + 0.02, SHELF_Z))
                        * Mat4::from_scale(Vec3::new(s, 1.0, s));
                    r.draw_translucent(&m.ring, model, [1.3, 1.05, 0.3], 1.0, 0.9);
                }
            }
            Phase::Place => {
                let selected = self.run.selected_stop();
                for stop in &self.run.stops {
                    let chosen = selected == Some(*stop);
                    let pos = self.stop_pos(*stop);
                    let at = Vec3::new(pos.x, pos.y.max(floor) + 0.01, 0.0);
                    let (tint, mesh): ([f32; 3], &GpuMesh) = match stop {
                        Stop::Insert(_) => ([0.4, 1.2, 0.6], &m.plus),
                        Stop::Merge(_) => ([1.3, 1.05, 0.3], &m.ring),
                        Stop::Replace(_) => ([1.3, 0.35, 0.3], &m.ring),
                        Stop::Discard => ([0.7, 0.8, 1.1], &m.ring),
                    };
                    let s = match stop {
                        Stop::Insert(_) => if chosen { 0.95 + 0.15 * pulse } else { 0.55 },
                        _ => if chosen { 0.56 + 0.04 * pulse } else { 0.46 },
                    };
                    let model = Mat4::from_translation(at) * Mat4::from_scale(Vec3::new(s, 1.0, s));
                    r.draw_translucent(mesh, model, tint, 1.0, if chosen { 0.95 } else { 0.28 });
                    if chosen {
                        let bob = 0.12 * pulse;
                        let top = match stop {
                            Stop::Insert(_) => 0.5,
                            Stop::Discard => 0.4,
                            Stop::Merge(i) | Stop::Replace(i) => {
                                self.run.line.get(*i).map(|t| scene::toy_height(t.kind)).unwrap_or(1.4) + 0.55
                            }
                        };
                        let model = Mat4::from_translation(Vec3::new(pos.x, pos.y + top + bob, 0.0))
                            * Mat4::from_rotation_y(t * 3.0)
                            * Mat4::from_scale(Vec3::splat(0.8));
                        r.draw_translucent(&m.arrow, model, tint, 1.0, 0.9);
                    }
                }
            }
            Phase::Battle => {
                let Some(b) = &self.run.battle else { return };
                let wind = smooth(b.phase() / b.cue_phase());
                for v in &self.viz {
                    let Some((side, idx, _)) = b.unit(v.id) else { continue };
                    if !b.will_act(side, idx) {
                        continue;
                    }
                    let tint = if side == Side::Toys { [1.4, 1.1, 0.3] } else { [1.3, 0.3, 0.25] };
                    let s = 0.36 + 0.16 * wind;
                    let model = Mat4::from_translation(Vec3::new(v.x, floor, 0.0)) * Mat4::from_scale(Vec3::new(s, 1.0, s));
                    r.draw_translucent(&m.disc, model, tint, 1.0, 0.25 + 0.45 * wind);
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
                st.borrow_mut().press(now_ms());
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
