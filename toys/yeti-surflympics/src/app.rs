use std::cell::RefCell;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::controls::DemoBot;
use crate::scene::{self, Lcg};
use crate::sim::{
    COMET_BELT_FLOOR, Entry, JET_STREAM, JumpReport, KRAMPUS_FUSE, KRAMPUS_WAKE_MULT, LANDMARKS, LOW_ORBIT_FLOOR,
    MAX_TRICK_SPINS, MEDAL_SCORES, MILKY_WAY_FLOOR, Medal, MotionState, NORTH_STAR_FLOOR, Phase, RAIL_CATCH_END_MARGIN,
    RAIL_GRACE, RAIL_LOOP_POINTS, SKIM_CREST_END, SKIM_CREST_START, SKIM_GRACE, SKIM_TIME_WINDOW, SOLAR_STORM_FLOOR,
    STICK_EARLY_TOL, SurfEvent, SurfSim, TapOutcome, Zone, gravity_at, medal_for,
};

const BEST_KEY: &str = "yeti-surflympics-best";
const RUNS_KEY: &str = "yeti-surflympics-heats";
/// Milliseconds after the heat ends before a tap starts the next one.
const RETRY_DELAY_MS: f64 = 1100.0;

const HUD_HTML: &str = r#"
<div class="surf-row">
  <div class="surf-stat"><small>Score</small><b id="surf-score">0</b></div>
  <div class="surf-stat surf-stat-time"><small>Heat</small><b id="surf-time">2:00</b></div>
  <div id="surf-combo" class="surf-combo"><small>Bank</small><b>×1.0</b></div>
</div>
<div class="surf-track"><i id="surf-alt-fill"></i><span id="surf-alt-label">Cloud deck</span></div>
<div id="surf-krampus" class="surf-krampus" hidden>
  <div class="surf-krampus-bar"><i id="surf-krampus-fill"></i><u id="surf-krampus-sea"></u></div>
  <span id="surf-krampus-label"></span>
</div>
<div id="surf-cue" class="surf-cue" role="status"></div>
"#;

/// With less than this many seconds to spare, the cue banner stops offering rails and says dive.
const DIVE_NOW_MARGIN: f32 = 1.6;

/// The thumb pad carries no text: a thumb rests on it all heat, so what to do next is spelled
/// out in the `surf-cue` banner at the top of the screen and the pad only glows.
const BARS_HTML: &str = r#"
<button id="surf-pad" class="surf-bar" type="button" aria-label="Hold to grind"></button>
"#;

/// Tier colors for the 11 Star Rail altitude bands.
const RAIL_TIER_COLORS: [[f32; 3]; 11] = [
    [0.32, 0.95, 1.00], // Band 0: Sea-Spray Aqua
    [0.54, 0.80, 1.00], // Band 1: Cloud Deck Periwinkle
    [0.24, 1.00, 0.72], // Band 2: Aurora Emerald
    [0.84, 0.70, 1.00], // Band 3: Lunar Starlight Lavender
    [1.00, 0.86, 0.30], // Band 4: Santa's Golden Starway
    [0.82, 0.98, 1.00], // Band 5: Jet Stream Vapour White
    [1.00, 0.46, 0.84], // Band 6: Low Orbit Magenta
    [1.00, 0.62, 0.26], // Band 7: Comet Belt Ember
    [1.00, 0.94, 0.42], // Band 8: Solar Storm Flare
    [0.76, 0.82, 1.00], // Band 9: Milky Way Pearl
    [1.00, 0.97, 0.84], // Band 10: North Star Silver-Gold
];
/// The tint of each zone's air: wind streaks, boundary lines, comet tails.
const JET_COL: [f32; 3] = [0.70, 0.97, 1.0];
const ORBIT_COL: [f32; 3] = [1.0, 0.55, 0.90];
const COMET_COL: [f32; 3] = [1.0, 0.74, 0.40];
const STORM_COL: [f32; 3] = [1.0, 0.90, 0.36];
const MILKY_COL: [f32; 3] = [0.80, 0.84, 1.0];
const STAR_COL: [f32; 3] = [1.0, 0.97, 0.82];
/// Speed at which the camera is pulled all the way out and the speed lines are at full
/// strength, m/s.
const RUSH_SPEED: f32 = 150.0;

/// What the air does in each zone above Santa's flight path, for banners.
fn zone_blurb(zone: Zone) -> Option<&'static str> {
    match zone {
        Zone::Sky => None,
        Zone::JetStream => Some("screaming tailwind • free speed"),
        Zone::LowOrbit => Some("low gravity • loops whip double"),
        Zone::CometBelt => Some("catch a comet • it slings you"),
        Zone::SolarStorm => Some("every rail is thunder • double or half"),
        Zone::MilkyWay => Some("hang on • grinding pours on multiplier"),
        Zone::NorthStar => Some("time crawls • the clock and Krampus slow"),
    }
}

/// Cheap repeatable 0..1 noise for scattering streaks.
fn hash01(n: f32) -> f32 {
    ((n * 12.9898).sin() * 43_758.547).fract().abs()
}
const RAIL_LIP_GOLD: [f32; 3] = [1.0, 0.88, 0.24];
/// The white-hot tip of a lip, and the two colours a Thunder Rail crackles between.
const RAIL_TIP_HOT: [f32; 3] = [1.0, 0.42, 0.30];
const THUNDER_A: [f32; 3] = [1.0, 0.96, 0.45];
const THUNDER_B: [f32; 3] = [0.78, 0.55, 1.0];
const EMBERS: [[f32; 3]; 3] = [[1.0, 0.45, 0.12], [1.0, 0.78, 0.22], [0.95, 0.20, 0.12]];

const DROPLETS: [[f32; 3]; 3] = [[0.92, 0.98, 1.0], [0.60, 0.90, 1.0], [0.40, 0.78, 0.96]];
const RAIL_SPARKS: [[f32; 3]; 3] = [[1.0, 0.92, 0.34], [1.0, 0.76, 0.20], [1.0, 0.99, 0.86]];
const SKIM_SPRAY: [[f32; 3]; 3] = [[0.96, 1.0, 1.0], [0.58, 0.96, 1.0], [0.35, 0.88, 0.98]];
const CONFETTI: [[f32; 3]; 5] = [
    [1.0, 0.24, 0.30],
    [1.0, 0.84, 0.22],
    [0.20, 0.94, 0.56],
    [0.42, 0.90, 1.0],
    [1.0, 0.98, 0.92],
];
const COMBO_COLORS: [[f32; 3]; 5] = [
    [0.80, 0.92, 1.0],
    [0.45, 0.96, 1.0],
    [0.40, 1.0, 0.72],
    [1.0, 0.86, 0.32],
    [1.0, 0.54, 0.86],
];

#[derive(Clone, Copy, PartialEq)]
enum Fx {
    Drop,
    Bubble,
}

struct Spark {
    pos: Vec3,
    vel: Vec3,
    color: [f32; 3],
    scale: f32,
    ttl: f32,
    max_ttl: f32,
    gravity: f32,
    spin_phase: f32,
    kind: Fx,
}

struct Mote {
    pos: Vec3,
    speed: f32,
    phase: f32,
}

struct Ripple {
    pos: Vec2,
    ttl: f32,
    size: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PopupKind {
    Flip,
    Rail,
    Skim,
    AffixErr,
    Bank,
    Milestone,
    Krampus,
}

struct Popup {
    pos: Vec3,
    html: String,
    class: &'static str,
    kind: PopupKind,
    ttl: f32,
    max_ttl: f32,
}

struct HudRefs {
    pins: Option<HtmlElement>,
    status: Option<HtmlElement>,
    popups: Option<HtmlElement>,
    results: Option<HtmlElement>,
    mute_btn: Option<HtmlElement>,
    score: Option<HtmlElement>,
    time: Option<HtmlElement>,
    combo: Option<HtmlElement>,
    alt_fill: Option<HtmlElement>,
    alt_label: Option<HtmlElement>,
    jump: Option<HtmlElement>,
    cue: Option<HtmlElement>,
    pad: Option<HtmlElement>,
    krampus: Option<HtmlElement>,
    krampus_fill: Option<HtmlElement>,
    krampus_sea: Option<HtmlElement>,
    krampus_label: Option<HtmlElement>,
}

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    hud: HudRefs,
    renderer: Renderer,
    audio: SynthAudio,

    yeti_mesh: GpuMesh,
    board_mesh: GpuMesh,
    backdrop_mesh: GpuMesh,
    quad_mesh: GpuMesh,
    wave_back_mesh: GpuMesh,
    wave_front_mesh: GpuMesh,
    berg_mesh: GpuMesh,
    floe_mesh: GpuMesh,
    penguin_mesh: GpuMesh,
    cloud_mesh: GpuMesh,
    aurora_mesh: GpuMesh,
    stars_mesh: GpuMesh,
    moon_mesh: GpuMesh,
    sleigh_mesh: GpuMesh,
    fish_meshes: [GpuMesh; 3],
    bubble_mesh: GpuMesh,
    spark_mesh: GpuMesh,
    rail_seg_mesh: GpuMesh,
    star_crystal_mesh: GpuMesh,
    reticle_mesh: GpuMesh,
    ring_mesh: GpuMesh,
    krampus_mesh: GpuMesh,

    sim: SurfSim,
    bot: DemoBot,
    demo: bool,
    best: Option<u32>,
    new_best: bool,
    heats: u32,
    timestep: FixedTimestep,
    last_time_ms: Option<f64>,
    over_at_ms: f64,
    time: f32,

    cam: Vec2,
    cam_half_h: f32,
    cam_shake: f32,
    /// A kick outward on every big boost, 0..=1, easing back.
    cam_punch: f32,
    /// Distance the speed lines have streamed past, metres.
    rush_phase: f32,
    /// The zone the yeti was last seen in, and seconds until its banner may show again.
    zone: Zone,
    zone_quiet: f32,
    origin: Vec3,
    lean: f32,
    squash: f32,
    squash_v: f32,
    submerge: f32,
    flash: f32,
    cheer: f32,
    judge_timer: f32,
    bank_flash: f32,
    wipe_flash: f32,
    pad_flash: f32,
    /// The fingers and keys holding the button down right now.
    holders: Vec<String>,
    trail_timer: f32,
    /// Krampus after the chase is over: where he is, where he is going, and for how long.
    krampus_exit: Option<(Vec2, Vec2, f32)>,
    /// Whole seconds left on his fuse at the last heartbeat tick.
    krampus_tick: i32,
    sparks: Vec<Spark>,
    motes: Vec<Mote>,
    ripples: Vec<Ripple>,
    popups: Vec<Popup>,
    fx_rng: Rng,

    // Cached HUD values to avoid unnecessary DOM writes.
    last_pins: String,
    last_status: String,
    last_popups_html: String,
    last_score: u32,
    last_time: u32,
    last_time_low: bool,
    last_combo_html: String,
    last_combo_class: String,
    last_alt_pct_half: i32,
    last_alt_label: String,
    last_jump: String,
    last_cue: String,
    last_cue_class: String,
    last_pad_class: String,
    last_krampus_label: String,
    last_krampus_class: String,
    last_krampus_fill: i32,
    last_krampus_sea: i32,
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn fmt_n(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn medal_label(m: Medal) -> (&'static str, &'static str) {
    match m {
        Medal::None => ("No medal — yet", "is-none"),
        Medal::Bronze => ("🥉 Bronze", "is-bronze"),
        Medal::Silver => ("🥈 Silver", "is-silver"),
        Medal::Gold => ("🥇 Gold", "is-gold"),
        Medal::Platinum => ("🏆 Platinum", "is-platinum"),
    }
}

fn combo_color(mult: f32) -> [f32; 3] {
    let idx = (((mult - 1.0) / 1.5).floor().max(0.0) as usize).min(COMBO_COLORS.len() - 1);
    COMBO_COLORS[idx]
}

impl AppState {
    fn new(window: Window, canvas: HtmlCanvasElement) -> Result<Self, String> {
        let document = window.document().ok_or_else(|| "window has no document".to_string())?;
        let get_el = |id: &str| {
            document
                .get_element_by_id(id)
                .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        };

        if let Some(body) = document.body() {
            body.set_class_name("toy-page toy-surf");
            for (id, class, html) in [
                ("surf-hud", "surf-hud", HUD_HTML),
                ("surf-jump", "surf-jump", ""),
                ("surf-bars", "surf-bars", BARS_HTML),
            ] {
                if document.get_element_by_id(id).is_none()
                    && let Ok(el) = document.create_element("div")
                {
                    el.set_id(id);
                    el.set_class_name(class);
                    el.set_inner_html(html);
                    let _ = body.append_child(&el);
                }
            }
        }
        if let Some(reset_btn) = get_el("btn-reset") {
            reset_btn.set_text_content(Some("Restart"));
        }
        if let Some(meter) = get_el("hud-meter") {
            meter.set_hidden(true);
        }
        // V2 removes the control-scheme switcher completely.
        if let Some(alley_btn) = get_el("btn-alley") {
            alley_btn.set_hidden(true);
        }

        let hud = HudRefs {
            pins: get_el("hud-pins"),
            status: get_el("hud-status"),
            popups: get_el("hud-bubbles"),
            results: get_el("hud-scoreboard"),
            mute_btn: get_el("btn-mute"),
            score: get_el("surf-score"),
            time: get_el("surf-time"),
            combo: get_el("surf-combo"),
            alt_fill: get_el("surf-alt-fill"),
            alt_label: get_el("surf-alt-label"),
            jump: get_el("surf-jump"),
            cue: get_el("surf-cue"),
            pad: get_el("surf-pad"),
            krampus: get_el("surf-krampus"),
            krampus_fill: get_el("surf-krampus-fill"),
            krampus_sea: get_el("surf-krampus-sea"),
            krampus_label: get_el("surf-krampus-label"),
        };
        if let Some(results) = &hud.results {
            let _ = results.set_attribute("aria-label", "Heat results");
        }

        let renderer = Renderer::from_canvas(&canvas)?;

        let mut rng = Rng::new(2026_1225);
        let mut motes = Vec::with_capacity(120);
        for _ in 0..120 {
            motes.push(Mote {
                pos: Vec3::new(
                    rng.range_f32(-40.0, 40.0),
                    rng.range_f32(-30.0, 30.0),
                    rng.range_f32(-9.0, 1.5),
                ),
                speed: rng.range_f32(0.5, 1.6),
                phase: rng.range_f32(0.0, TAU),
            });
        }

        let url = document.url().unwrap_or_default();
        let demo = url.contains("?demo") || url.contains("&demo");

        let wave_back = scene::build_wave_strip([0.72, 0.90, 0.98], [0.09, 0.44, 0.62], 0.7);
        let wave_front = scene::build_wave_strip([0.96, 0.99, 1.0], [0.16, 0.60, 0.76], 0.42);

        Ok(Self {
            yeti_mesh: renderer.upload_mesh(&scene::build_yeti())?,
            board_mesh: renderer.upload_mesh(&scene::build_board())?,
            backdrop_mesh: renderer.upload_mesh(&scene::build_backdrop())?,
            quad_mesh: renderer.upload_mesh(&scene::build_quad())?,
            wave_back_mesh: renderer.upload_mesh(&wave_back)?,
            wave_front_mesh: renderer.upload_mesh(&wave_front)?,
            berg_mesh: renderer.upload_mesh(&scene::build_icebergs())?,
            floe_mesh: renderer.upload_mesh(&scene::build_floe())?,
            penguin_mesh: renderer.upload_mesh(&scene::build_penguin())?,
            cloud_mesh: renderer.upload_mesh(&scene::build_cloud())?,
            aurora_mesh: renderer.upload_mesh(&scene::build_aurora())?,
            stars_mesh: renderer.upload_mesh(&scene::build_stars())?,
            moon_mesh: renderer.upload_mesh(&scene::build_moon())?,
            sleigh_mesh: renderer.upload_mesh(&scene::build_sleigh())?,
            fish_meshes: [
                renderer.upload_mesh(&scene::build_fish([1.0, 0.62, 0.22]))?,
                renderer.upload_mesh(&scene::build_fish([0.55, 0.85, 1.0]))?,
                renderer.upload_mesh(&scene::build_fish([0.95, 0.40, 0.55]))?,
            ],
            bubble_mesh: renderer.upload_mesh(&scene::build_bubble())?,
            spark_mesh: renderer.upload_mesh(&scene::build_spark())?,
            rail_seg_mesh: renderer.upload_mesh(&scene::build_rail_segment())?,
            star_crystal_mesh: renderer.upload_mesh(&scene::build_star_crystal())?,
            reticle_mesh: renderer.upload_mesh(&scene::build_reticle())?,
            ring_mesh: renderer.upload_mesh(&scene::build_ring())?,
            krampus_mesh: renderer.upload_mesh(&scene::build_krampus())?,
            best: load_u32(&window, BEST_KEY),
            heats: load_u32(&window, RUNS_KEY).unwrap_or(0),
            window,
            canvas,
            hud,
            renderer,
            audio: SynthAudio::new(),
            sim: SurfSim::new(),
            bot: DemoBot::new(),
            demo,
            new_best: false,
            timestep: FixedTimestep::new(1.0 / 120.0),
            last_time_ms: None,
            over_at_ms: 0.0,
            time: 0.0,
            cam: Vec2::new(4.0, 2.0),
            cam_half_h: 9.0,
            cam_shake: 0.0,
            cam_punch: 0.0,
            rush_phase: 0.0,
            zone: Zone::Sky,
            zone_quiet: 0.0,
            origin: Vec3::ZERO,
            lean: 0.0,
            squash: 0.0,
            squash_v: 0.0,
            submerge: 0.0,
            flash: 0.0,
            cheer: 0.0,
            judge_timer: 0.0,
            bank_flash: 0.0,
            wipe_flash: 0.0,
            pad_flash: 0.0,
            holders: Vec::new(),
            trail_timer: 0.0,
            krampus_exit: None,
            krampus_tick: 0,
            sparks: Vec::with_capacity(420),
            motes,
            ripples: Vec::new(),
            popups: Vec::new(),
            fx_rng: Rng::new(2026_777),
            last_pins: String::new(),
            last_status: "\u{0}".to_string(),
            last_popups_html: String::new(),
            last_score: u32::MAX,
            last_time: u32::MAX,
            last_time_low: false,
            last_combo_html: String::new(),
            last_combo_class: String::new(),
            last_alt_pct_half: -1,
            last_alt_label: String::new(),
            last_jump: "\u{0}".to_string(),
            last_cue: String::new(),
            last_cue_class: String::new(),
            last_pad_class: String::new(),
            last_krampus_label: String::new(),
            last_krampus_class: String::new(),
            last_krampus_fill: -1,
            last_krampus_sea: -1,
        })
    }

    fn restart(&mut self) {
        self.sim = SurfSim::new();
        self.bot = DemoBot::new();
        self.new_best = false;
        self.cam = Vec2::new(4.0, 2.0);
        self.cam_half_h = 9.0;
        self.cam_shake = 0.0;
        self.cam_punch = 0.0;
        self.zone = Zone::Sky;
        self.zone_quiet = 0.0;
        self.lean = 0.0;
        self.squash = 0.0;
        self.squash_v = 0.0;
        self.submerge = 0.0;
        self.flash = 0.0;
        self.cheer = 0.0;
        self.judge_timer = 0.0;
        self.bank_flash = 0.0;
        self.wipe_flash = 0.0;
        self.pad_flash = 0.0;
        self.trail_timer = 0.0;
        self.krampus_exit = None;
        self.krampus_tick = 0;
        self.last_score = u32::MAX;
        self.last_time = u32::MAX;
        self.last_time_low = false;
        self.sparks.clear();
        self.ripples.clear();
        self.popups.clear();
        self.timestep.reset();
        self.audio.set_roll_rumble(0.0, false);
        if let Some(el) = &self.hud.results {
            el.set_inner_html("");
        }
    }

    fn toggle_mute(&mut self) {
        let muted = self.audio.toggle_mute();
        if let Some(btn) = &self.hud.mute_btn {
            btn.set_text_content(Some(if muted { "SFX: OFF" } else { "SFX: ON" }));
        }
    }

    fn start_or_restart(&mut self, now_ms: f64) {
        self.audio.unlock();
        match self.sim.phase {
            Phase::Ready => self.sim.start(),
            Phase::Done if now_ms - self.over_at_ms >= RETRY_DELAY_MS => {
                self.restart();
                self.sim.start();
            }
            _ => {}
        }
    }

    /// The one and only button goes down: start a heat, or reach for a rail or a wave and hang
    /// on to it. `source` names the finger or key, so two of them held count as one hold.
    fn button_down(&mut self, source: String, now_ms: f64) {
        if self.holders.contains(&source) {
            return;
        }
        self.holders.push(source);
        if self.holders.len() > 1 {
            return;
        }
        self.audio.unlock();
        match self.sim.phase {
            Phase::Ready | Phase::Done => {
                self.pad_flash = 0.16;
                self.start_or_restart(now_ms);
            }
            Phase::Heat | Phase::Final => match self.sim.press() {
                TapOutcome::Accepted => {
                    self.pad_flash = 0.16;
                    self.audio.play_note(1, 520.0, 520.0 * 1.18, 0.0, 0.045, 0.04);
                }
                TapOutcome::Blocked => {
                    self.pad_flash = 0.12;
                    self.audio.play_note(0, 185.0, 120.0, 0.0, 0.06, 0.055);
                }
                TapOutcome::Ignored => {
                    // Silent under water and on the final dive.
                }
            },
        }
    }

    /// A finger or key comes up; once the last one has, the yeti lets go.
    fn button_up(&mut self, source: &str) {
        let before = self.holders.len();
        self.holders.retain(|h| h != source);
        if before > 0 && self.holders.is_empty() {
            self.let_go();
        }
    }

    /// Every finger and key is taken to be up (the window lost focus).
    fn all_buttons_up(&mut self) {
        if !self.holders.is_empty() {
            self.holders.clear();
            self.let_go();
        }
    }

    fn let_go(&mut self) {
        if self.sim.release() == TapOutcome::Accepted {
            self.audio.play_note(1, 620.0, 620.0 * 1.25, 0.0, 0.05, 0.04);
        }
    }

    /// The keys that work the button.
    fn button_key(key: &str) -> Option<String> {
        match key {
            " " | "Enter" | "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown" => Some(format!("key:{key}")),
            "a" | "d" | "w" | "s" | "z" | "x" | "A" | "D" | "W" | "S" | "Z" | "X" => {
                Some(format!("key:{}", key.to_lowercase()))
            }
            _ => None,
        }
    }

    fn on_key_down(&mut self, ev: &KeyboardEvent, now_ms: f64) {
        if ev.repeat() || ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        let key = ev.key();
        if let Some(source) = Self::button_key(&key) {
            if key.len() != 1 || key == " " {
                ev.prevent_default();
            }
            self.button_down(source, now_ms);
            return;
        }
        match key.as_str() {
            "r" | "R" => self.restart(),
            "m" | "M" => self.toggle_mute(),
            _ => {}
        }
    }

    fn on_key_up(&mut self, ev: &KeyboardEvent) {
        if let Some(source) = Self::button_key(&ev.key()) {
            self.button_up(&source);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_sparks(
        &mut self,
        origin: Vec3,
        count: usize,
        palette: &[[f32; 3]],
        speed: f32,
        bias: Vec3,
        gravity: f32,
        kind: Fx,
    ) {
        for i in 0..count {
            if self.sparks.len() >= 420 {
                self.sparks.remove(0);
            }
            let ang = self.fx_rng.range_f32(0.0, TAU);
            let spd = self.fx_rng.range_f32(0.3, 1.0) * speed;
            let life = self.fx_rng.range_f32(0.4, 0.95);
            let up = if kind == Fx::Drop { ang.sin().abs() } else { ang.sin() };
            self.sparks.push(Spark {
                pos: origin,
                vel: Vec3::new(ang.cos() * spd, up * spd, self.fx_rng.range_f32(-1.0, 1.0) * spd * 0.4) + bias,
                color: palette[i % palette.len()],
                scale: self.fx_rng.range_f32(0.6, 1.5),
                ttl: life,
                max_ttl: life,
                gravity,
                spin_phase: self.fx_rng.range_f32(0.0, TAU),
                kind,
            });
        }
    }

    fn splash_fx(&mut self, pos: Vec2, speed: f32, carry: Vec2) {
        let power = (speed / 30.0).clamp(0.25, 2.2);
        let p3 = Vec3::new(pos.x, 0.1, 0.0);
        self.spawn_sparks(
            p3,
            (10.0 + 22.0 * power) as usize,
            &DROPLETS,
            4.0 + 7.0 * power,
            Vec3::new(carry.x * 0.12, 3.0 + 3.0 * power, 0.0),
            GRAVITY_FX,
            Fx::Drop,
        );
        self.spawn_sparks(
            Vec3::new(pos.x, -0.4, 0.0),
            (6.0 + 10.0 * power) as usize,
            &[[0.85, 0.97, 1.0]],
            2.0 + 3.0 * power,
            Vec3::new(carry.x * 0.2, carry.y.min(0.0) * 0.25, 0.0),
            -3.0,
            Fx::Bubble,
        );
        if self.ripples.len() >= 6 {
            self.ripples.remove(0);
        }
        self.ripples.push(Ripple {
            pos: Vec2::new(pos.x, 0.0),
            ttl: 0.7,
            size: 1.5 + 2.5 * power,
        });
    }

    fn push_popup(&mut self, pos: Vec2, html: String, class: &'static str, kind: PopupKind, ttl: f32) {
        // Supersede immediately-replaced transition popups so rapid transitions stay legible.
        match kind {
            PopupKind::Skim => self.popups.retain(|p| p.kind != PopupKind::Skim),
            PopupKind::Rail => self.popups.retain(|p| p.kind != PopupKind::Rail),
            PopupKind::Flip => self.popups.retain(|p| p.kind != PopupKind::Flip),
            PopupKind::AffixErr => self.popups.retain(|p| p.kind != PopupKind::AffixErr),
            PopupKind::Bank => self.popups.retain(|p| p.kind == PopupKind::Milestone),
            PopupKind::Krampus => self.popups.retain(|p| p.kind != PopupKind::Krampus),
            PopupKind::Milestone => {}
        }
        if self.popups.len() >= 6 {
            self.popups.remove(0);
        }
        self.popups.push(Popup {
            pos: Vec3::new(pos.x, pos.y, 0.0),
            html,
            class,
            kind,
            ttl,
            max_ttl: ttl,
        });
    }

    /// Flash a banner the moment the yeti crosses into the Jet Stream, Low Orbit or the Comet
    /// Belt, saying what the air does there.
    fn announce_zone(&mut self) {
        let zone = if self.sim.running() && !self.sim.in_water() {
            self.sim.zone()
        } else {
            Zone::Sky
        };
        if zone == self.zone {
            return;
        }
        self.zone = zone;
        // The first time up, the landmark banner does the introducing.
        let (Some(what), Some(landmark)) = (zone_blurb(zone), zone.landmark()) else {
            return;
        };
        if self.zone_quiet > 0.0 || !self.sim.landmarks[landmark] {
            return;
        }
        self.zone_quiet = 6.0;
        self.audio.play_boost_whoosh();
        self.audio.play_note(1, 520.0, 1040.0, 0.0, 0.3, 0.07);
        self.push_popup(
            self.sim.pos - Vec2::Y * 6.0,
            format!("{}<small>{what}</small>", zone.name()),
            "score-pop tone-big",
            PopupKind::Milestone,
            1.8,
        );
    }

    fn handle_events(&mut self, now_ms: f64) {
        for ev in self.sim.drain_events() {
            match ev {
                SurfEvent::Started => {
                    self.audio.play_boost_whoosh();
                    self.heats += 1;
                    save_u32(&self.window, RUNS_KEY, self.heats);
                    self.push_popup(
                        Vec2::new(2.0, 3.5),
                        "PADDLE OUT!<small>Ride Star Rails. Get greedy. Dive before Krampus comes.</small>".to_string(),
                        "score-pop tone-big",
                        PopupKind::Milestone,
                        1.8,
                    );
                }
                SurfEvent::Launched { pos, speed } => {
                    self.audio.play_noise(1500.0 + speed * 20.0, 0.8, 0.0, 0.22, 0.10);
                    self.audio.play_note(0, 260.0, 520.0 + speed * 6.0, 0.0, 0.24, 0.05);
                    self.squash_v += 4.0;
                    let carry = self.sim.vel;
                    self.splash_fx(pos, speed, carry);
                }
                SurfEvent::BreachFlip { pos } => {
                    self.audio.play_meter_lock(2);
                    self.flash = self.flash.max(0.75);
                    self.push_popup(
                        pos + Vec2::Y * 2.5,
                        "BREACH SPIN!<small>+90 • stick on gold</small>".to_string(),
                        "score-pop tone-big",
                        PopupKind::Flip,
                        0.9,
                    );
                }
                SurfEvent::TrickStart { pos, apex } => {
                    self.squash_v -= 2.2;
                    if apex {
                        self.audio.play_note(1, 580.0, 780.0, 0.0, 0.10, 0.07);
                        self.spawn_sparks(
                            Vec3::new(pos.x, pos.y, 0.0),
                            8,
                            &RAIL_SPARKS,
                            4.5,
                            Vec3::ZERO,
                            1.5,
                            Fx::Drop,
                        );
                    }
                }
                SurfEvent::TrickStick {
                    pos,
                    spins,
                    perfect,
                    apex,
                    stale,
                    points,
                } => {
                    let name = match spins {
                        1 => "360°",
                        2 => "720° CORK",
                        _ => "1080° RODEO",
                    };
                    if stale {
                        self.audio.play_note(0, 380.0, 440.0, 0.0, 0.10, 0.06);
                        self.flash = self.flash.max(0.25);
                        self.squash_v += 1.5;
                    } else {
                        let base = 520.0 + (spins.saturating_sub(1)) as f32 * 150.0;
                        self.audio.play_note(1, base, base * 1.48, 0.0, 0.14, 0.10);
                        if perfect || apex || spins >= 2 {
                            self.audio
                                .play_chimney_chime(spins + u32::from(apex) + 1, perfect || spins >= 3);
                        }
                        self.flash = self.flash.max(if spins >= 2 || apex { 1.0 } else { 0.72 });
                        self.squash_v += 2.5 + spins as f32 * 1.1;
                    }
                    let col = if apex || perfect {
                        RAIL_LIP_GOLD
                    } else {
                        combo_color(self.sim.combo_mult)
                    };
                    let spark_count = if stale {
                        5
                    } else {
                        (8 + spins as usize * 6 + if apex { 6 } else { 0 }).min(30)
                    };
                    self.spawn_sparks(
                        Vec3::new(pos.x, pos.y, 0.0),
                        spark_count,
                        &[col, [1.0, 1.0, 1.0]],
                        5.2 + spins as f32 * 1.4,
                        Vec3::ZERO,
                        2.5,
                        Fx::Drop,
                    );
                    let (html, class, ttl) = if stale {
                        (
                            format!("STALE {name}<small>+{points} • hit a rail to refresh</small>"),
                            "score-pop",
                            0.75,
                        )
                    } else if apex && perfect {
                        (
                            format!(
                                "APEX {name}!<small>PERFECT! +{points} • ×{:.1}</small>",
                                self.sim.combo_mult
                            ),
                            "score-pop tone-big",
                            1.15,
                        )
                    } else if apex {
                        (
                            format!("APEX {name}!<small>+{points} • ×{:.1}</small>", self.sim.combo_mult),
                            "score-pop tone-big",
                            1.05,
                        )
                    } else if perfect {
                        (
                            format!("PERFECT {name}!<small>+{points} • ×{:.1}</small>", self.sim.combo_mult),
                            "score-pop tone-big",
                            1.0,
                        )
                    } else {
                        (
                            format!("{name} STICK!<small>+{points}</small>"),
                            if spins >= 2 { "score-pop tone-big" } else { "score-pop" },
                            0.85,
                        )
                    };
                    self.push_popup(pos + Vec2::Y * 2.4, html, class, PopupKind::Flip, ttl);
                }
                SurfEvent::TrickFumble { pos } => {
                    self.audio.play_note(0, 210.0, 130.0, 0.0, 0.14, 0.08);
                    self.cam_shake = self.cam_shake.max(0.10);
                    self.spawn_sparks(
                        Vec3::new(pos.x, pos.y, 0.0),
                        8,
                        &[[1.0, 0.35, 0.30], [1.0, 0.72, 0.30]],
                        4.5,
                        Vec3::ZERO,
                        5.0,
                        Fx::Drop,
                    );
                    self.push_popup(
                        pos + Vec2::Y * 2.1,
                        "FUMBLE!<small>stick on gold ring</small>".to_string(),
                        "score-pop tone-miss",
                        PopupKind::Flip,
                        0.8,
                    );
                }
                SurfEvent::TrickOverspin { pos } => {
                    self.audio.play_note(0, 260.0, 115.0, 0.0, 0.18, 0.09);
                    self.cam_shake = self.cam_shake.max(0.14);
                    self.spawn_sparks(
                        Vec3::new(pos.x, pos.y, 0.0),
                        10,
                        &[[1.0, 0.35, 0.30], [1.0, 0.80, 0.35]],
                        5.5,
                        Vec3::ZERO,
                        6.0,
                        Fx::Drop,
                    );
                    self.push_popup(
                        pos + Vec2::Y * 2.2,
                        "OVER-SPIN!<small>stick by 1080°</small>".to_string(),
                        "score-pop tone-miss",
                        PopupKind::Flip,
                        0.9,
                    );
                }
                SurfEvent::TrickWhiff { pos } => {
                    self.audio.play_note(0, 230.0, 155.0, 0.0, 0.12, 0.06);
                    self.push_popup(
                        pos + Vec2::Y * 1.8,
                        "TOO EARLY<small>wait for surface</small>".to_string(),
                        "score-pop tone-miss",
                        PopupKind::Flip,
                        0.65,
                    );
                }
                SurfEvent::TrickLockout { pos } => {
                    self.audio.play_note(0, 170.0, 110.0, 0.0, 0.15, 0.08);
                    self.cam_shake = self.cam_shake.max(0.09);
                    self.spawn_sparks(
                        Vec3::new(pos.x, pos.y, 0.0),
                        6,
                        &[[1.0, 0.35, 0.30]],
                        4.0,
                        Vec3::ZERO,
                        4.0,
                        Fx::Drop,
                    );
                    self.push_popup(
                        pos + Vec2::Y * 2.0,
                        "STUMBLE!<small>don't mash trick</small>".to_string(),
                        "score-pop tone-miss",
                        PopupKind::Flip,
                        0.7,
                    );
                }
                SurfEvent::RailSnap {
                    pos,
                    tier,
                    kind,
                    tight,
                    charged,
                    points,
                } => {
                    if charged {
                        self.audio.play_noise(3200.0, 2.0, 0.0, 0.25, 0.10);
                        self.audio.play_note(2, 110.0, 220.0, 0.0, 0.25, 0.06);
                    }
                    let base = 660.0 + tier as f32 * 110.0;
                    self.audio.play_note(1, base, base * 1.5, 0.0, 0.16, 0.12);
                    if tight {
                        self.audio.play_chimney_chime(tier as u32 + 3, true);
                    }
                    self.flash = 1.0;
                    self.squash_v -= 3.5;
                    self.spawn_sparks(
                        Vec3::new(pos.x, pos.y, 0.0),
                        if tight { 22 } else { 14 },
                        &RAIL_SPARKS,
                        7.5,
                        Vec3::new(-self.sim.vel.x * 0.2, 2.5, 0.0),
                        5.0,
                        Fx::Drop,
                    );
                    let name = kind.name();
                    let lock = if tight { "STAR LOCK • " } else { "" };
                    let html = if charged {
                        format!("⚡ THUNDER {name}!<small>white tip doubles the pot • fall off and lose half</small>")
                    } else {
                        format!("{name}!<small>{lock}+{points} • ×{:.1}</small>", self.sim.combo_mult)
                    };
                    self.push_popup(
                        pos + Vec2::Y * 2.6,
                        html,
                        "score-pop tone-big",
                        PopupKind::Rail,
                        if charged { 1.5 } else { 1.0 },
                    );
                }
                SurfEvent::RailPopFlip { pos, star_pop, points } => {
                    self.audio.play_ramp_launch();
                    if star_pop {
                        self.audio.play_chimney_chime(4, true);
                    }
                    self.flash = if star_pop { 1.0 } else { 0.8 };
                    self.squash_v += if star_pop { 5.8 } else { 4.2 };
                    self.spawn_sparks(
                        Vec3::new(pos.x, pos.y, 0.0),
                        if star_pop { 22 } else { 12 },
                        &RAIL_SPARKS,
                        if star_pop { 8.2 } else { 6.0 },
                        Vec3::new(0.0, 4.5, 0.0),
                        5.0,
                        Fx::Drop,
                    );
                    let title = if star_pop { "STAR POP!" } else { "RAIL POP" };
                    self.push_popup(
                        pos + Vec2::Y * 2.8,
                        format!(
                            "{title}<small>+{points} • ×{:.1} • stick gold</small>",
                            self.sim.combo_mult
                        ),
                        if star_pop { "score-pop tone-big" } else { "score-pop" },
                        PopupKind::Rail,
                        1.0,
                    );
                }
                SurfEvent::RailLaunch {
                    pos,
                    super_lip,
                    mega,
                    speed,
                    points,
                } => {
                    self.cam_punch = self.cam_punch.max(if mega {
                        1.0
                    } else if super_lip {
                        0.6
                    } else {
                        0.0
                    });
                    if mega {
                        self.audio.play_catapult_launch();
                        self.audio.play_boost_whoosh();
                        self.audio.play_chimney_chime(6, true);
                        self.flash = 1.0;
                        self.cam_shake = self.cam_shake.max(0.12);
                        self.cheer = self.cheer.max(1.0);
                        self.squash_v += 7.0;
                        self.spawn_sparks(
                            Vec3::new(pos.x, pos.y, 0.0),
                            40,
                            &[[1.0, 1.0, 1.0], RAIL_TIP_HOT, RAIL_LIP_GOLD],
                            12.0,
                            Vec3::new(self.sim.vel.x * 0.2, 4.0, 0.0),
                            4.0,
                            Fx::Drop,
                        );
                        let stall = if self.sim.krampus.hunting {
                            " • Krampus stalled"
                        } else {
                            ""
                        };
                        self.push_popup(
                            pos + Vec2::Y * 3.0,
                            format!(
                                "MEGA LIP!<small>+{points} • {speed:.0} m/s • ×{:.1}{stall}</small>",
                                self.sim.combo_mult
                            ),
                            "score-pop tone-big tone-mega",
                            PopupKind::Rail,
                            1.3,
                        );
                    } else if super_lip {
                        self.audio.play_boost_whoosh();
                        self.audio.play_meter_lock(3);
                        self.flash = 1.0;
                        self.squash_v += 5.5;
                        self.spawn_sparks(
                            Vec3::new(pos.x, pos.y, 0.0),
                            24,
                            &RAIL_SPARKS,
                            9.5,
                            Vec3::new(self.sim.vel.x * 0.2, 4.0, 0.0),
                            4.0,
                            Fx::Drop,
                        );
                        self.push_popup(
                            pos + Vec2::Y * 3.0,
                            format!(
                                "SUPER LIP!<small>+{points} • {speed:.0} m/s • ×{:.1}</small>",
                                self.sim.combo_mult
                            ),
                            "score-pop tone-big",
                            PopupKind::Rail,
                            1.2,
                        );
                    } else {
                        self.audio.play_note(0, 440.0, 680.0, 0.0, 0.16, 0.07);
                        self.squash_v += 3.0;
                        self.push_popup(
                            pos + Vec2::Y * 2.4,
                            format!("RAIL LAUNCH<small>+{points} • {speed:.0} m/s</small>"),
                            "score-pop",
                            PopupKind::Rail,
                            0.75,
                        );
                    }
                }
                SurfEvent::RailDrop { pos } => {
                    self.audio.play_note(0, 320.0, 210.0, 0.0, 0.12, 0.06);
                    self.push_popup(
                        pos + Vec2::Y * 1.8,
                        "LET GO".to_string(),
                        "score-pop",
                        PopupKind::Rail,
                        0.6,
                    );
                }
                SurfEvent::RailDerail { pos, zapped } => {
                    self.audio.play_stone_clack(0.9, false);
                    self.audio.play_note(0, 300.0, 90.0, 0.0, 0.3, 0.09);
                    if zapped > 0 {
                        self.audio.play_explosion();
                        self.wipe_flash = 0.6;
                    }
                    self.cam_shake = self.cam_shake.max(if zapped > 0 { 0.3 } else { 0.2 });
                    self.squash_v -= 5.0;
                    self.spawn_sparks(
                        Vec3::new(pos.x, pos.y, 0.0),
                        if zapped > 0 { 30 } else { 14 },
                        &[[1.0, 0.35, 0.30], [1.0, 0.80, 0.35], THUNDER_B],
                        8.0,
                        Vec3::ZERO,
                        8.0,
                        Fx::Drop,
                    );
                    let html = if zapped > 0 {
                        format!(
                            "ZAPPED!<small>fell off a Thunder Rail • -{} burned</small>",
                            fmt_n(zapped)
                        )
                    } else {
                        format!(
                            "DERAILED!<small>launch before the rail runs out • ×{:.1}</small>",
                            self.sim.combo_mult
                        )
                    };
                    self.push_popup(
                        pos + Vec2::Y * 2.6,
                        html,
                        "score-pop tone-miss tone-bad",
                        PopupKind::Rail,
                        1.4,
                    );
                }
                SurfEvent::CometSling { pos, speed } => {
                    self.audio.play_boost_whoosh();
                    self.audio.play_note(2, 180.0, 720.0, 0.0, 0.3, 0.09);
                    self.flash = 1.0;
                    self.cam_punch = 1.0;
                    self.spawn_sparks(
                        Vec3::new(pos.x, pos.y, 0.0),
                        34,
                        &[[1.0, 1.0, 1.0], COMET_COL, [0.7, 0.9, 1.0]],
                        14.0,
                        Vec3::new(-self.sim.vel.x * 0.3, 0.0, 0.0),
                        2.0,
                        Fx::Drop,
                    );
                    self.push_popup(
                        pos - Vec2::Y * 5.0,
                        format!("COMET SLING!<small>+{speed:.0} m/s of comet</small>"),
                        "score-pop tone-big",
                        PopupKind::Milestone,
                        1.3,
                    );
                }
                SurfEvent::Thunderclap { pos, bonus } => {
                    self.cam_punch = 1.0;
                    self.audio.play_explosion();
                    self.audio.play_fanfare(FanfareKind::Spare);
                    self.flash = 1.0;
                    self.bank_flash = 0.5;
                    self.cam_shake = self.cam_shake.max(0.3);
                    self.cheer = self.cheer.max(2.0);
                    self.spawn_sparks(
                        Vec3::new(pos.x, pos.y, 0.0),
                        60,
                        &[THUNDER_A, THUNDER_B, [1.0, 1.0, 1.0]],
                        15.0,
                        Vec3::new(self.sim.vel.x * 0.2, 2.0, 0.0),
                        3.0,
                        Fx::Drop,
                    );
                    self.push_popup(
                        pos + Vec2::Y * 5.0,
                        format!("⚡ THUNDERCLAP! ⚡<small>POT DOUBLED • +{}</small>", fmt_n(bonus)),
                        "score-pop tone-big tone-mega",
                        PopupKind::Milestone,
                        2.0,
                    );
                }
                SurfEvent::KrampusWake => {
                    self.audio.play_note(2, 70.0, 48.0, 0.0, 0.9, 0.16);
                    self.audio.play_note(2, 105.0, 72.0, 0.05, 0.9, 0.10);
                    self.audio.play_wind_gust(0.9);
                    self.audio.play_bell_jingle(0.7);
                    self.cam_shake = self.cam_shake.max(0.16);
                    self.krampus_exit = None;
                    self.krampus_tick = KRAMPUS_FUSE as i32;
                    let p = self.sim.pos;
                    self.push_popup(
                        p + Vec2::Y * 5.0,
                        format!(
                            "KRAMPUS IS COMING!<small>×{KRAMPUS_WAKE_MULT:.0} woke him • be under water in {KRAMPUS_FUSE:.0} s</small>"
                        ),
                        "score-pop tone-miss tone-bad",
                        PopupKind::Krampus,
                        2.4,
                    );
                }
                SurfEvent::KrampusSnatch { pos, lost_points } => {
                    self.audio.play_explosion();
                    self.audio.play_elf_panic(-0.8);
                    self.audio.play_note(2, 180.0, 60.0, 0.0, 0.7, 0.14);
                    self.audio.play_bell_jingle(1.0);
                    self.cam_shake = 0.5;
                    self.wipe_flash = 1.2;
                    self.squash_v -= 8.0;
                    // He peels away up and ahead with the sack.
                    self.krampus_exit = Some((pos, Vec2::new(self.sim.vel.x + 30.0, 26.0), 2.6));
                    self.spawn_sparks(
                        Vec3::new(pos.x, pos.y, 0.0),
                        50,
                        &CONFETTI,
                        13.0,
                        Vec3::new(self.sim.vel.x * 0.3, 6.0, 0.0),
                        9.0,
                        Fx::Drop,
                    );
                    self.push_popup(
                        pos + Vec2::Y * 4.0,
                        format!("SNATCHED!<small>Krampus took the lot • -{}</small>", fmt_n(lost_points)),
                        "score-pop tone-miss tone-bad",
                        PopupKind::Krampus,
                        2.6,
                    );
                }
                SurfEvent::RailLoop { pos, count, points } => {
                    self.audio.play_chimney_chime(count + 3, true);
                    self.audio.play_note(1, 700.0, 1400.0, 0.0, 0.22, 0.10);
                    self.flash = 1.0;
                    self.cheer = self.cheer.max(1.2);
                    self.spawn_sparks(
                        Vec3::new(pos.x, pos.y, 0.0),
                        26,
                        &CONFETTI,
                        9.0,
                        Vec3::new(0.0, 3.0, 0.0),
                        6.0,
                        Fx::Drop,
                    );
                    let title = match count {
                        1 => "LOOP-DE-LOOP!",
                        2 => "DOUBLE LOOP!",
                        _ => "TRIPLE CORKSCREW!",
                    };
                    let whip = if points > RAIL_LOOP_POINTS {
                        "orbit whip ×2"
                    } else {
                        "whipped faster"
                    };
                    self.cam_punch = self.cam_punch.max(0.4);
                    self.push_popup(
                        pos + Vec2::Y * 3.0,
                        format!("{title}<small>+{points} • {whip} • ×{:.1}</small>", self.sim.combo_mult),
                        "score-pop tone-big",
                        PopupKind::Rail,
                        1.1,
                    );
                }
                SurfEvent::RailClank { pos } => {
                    self.audio.play_stone_clack(0.7, false);
                    self.cam_shake = self.cam_shake.max(0.14);
                    self.spawn_sparks(
                        Vec3::new(pos.x, pos.y, 0.0),
                        10,
                        &[[1.0, 0.35, 0.30], [1.0, 0.80, 0.35]],
                        6.0,
                        Vec3::ZERO,
                        8.0,
                        Fx::Drop,
                    );
                    self.push_popup(
                        pos + Vec2::Y * 2.2,
                        "CLANK!<small>stick spin first</small>".to_string(),
                        "score-pop tone-miss",
                        PopupKind::AffixErr,
                        0.85,
                    );
                }
                SurfEvent::SkimStart { pos, consecutive } => {
                    self.audio.play_noise(2800.0, 1.3, 0.0, 0.20, 0.11);
                    self.audio.play_note(1, 392.0, 587.0, 0.0, 0.14, 0.09);
                    self.flash = 0.85;
                    self.squash_v -= 2.5;
                    self.spawn_sparks(
                        Vec3::new(pos.x, 0.15, 0.0),
                        18,
                        &SKIM_SPRAY,
                        6.5,
                        Vec3::new(-self.sim.vel.x * 0.25, 3.2, 0.0),
                        GRAVITY_FX,
                        Fx::Drop,
                    );
                    let sub = if consecutive >= 2 {
                        format!("×{:.1} • hold for gold crest!", self.sim.combo_mult)
                    } else {
                        format!("×{:.1} • wait for gold crest", self.sim.combo_mult)
                    };
                    self.push_popup(
                        pos + Vec2::Y * 2.6,
                        format!("WAVE SKIM!<small>{sub}</small>"),
                        "score-pop tone-big",
                        PopupKind::Skim,
                        0.95,
                    );
                }
                SurfEvent::SkimLaunch {
                    pos,
                    crest,
                    with_flip,
                    points,
                    speed,
                } => {
                    if crest {
                        self.cam_punch = self.cam_punch.max(0.8);
                        self.audio.play_boost_whoosh();
                        self.audio.play_ramp_launch();
                        self.flash = 1.0;
                        self.squash_v += 5.5;
                        self.spawn_sparks(
                            Vec3::new(pos.x, 0.2, 0.0),
                            26,
                            &RAIL_SPARKS,
                            8.5,
                            Vec3::new(self.sim.vel.x * 0.2, 5.0, 0.0),
                            GRAVITY_FX * 0.7,
                            Fx::Drop,
                        );
                        let (title, sub) = if with_flip {
                            (
                                "CREST SPIN!",
                                format!("+{points} • ×{:.1} • stick gold!", self.sim.combo_mult),
                            )
                        } else {
                            (
                                "CREST LAUNCH!",
                                format!("+{points} • {speed:.0} m/s • ×{:.1}", self.sim.combo_mult),
                            )
                        };
                        self.push_popup(
                            pos + Vec2::Y * 3.2,
                            format!("{title}<small>{sub}</small>"),
                            "score-pop tone-big",
                            PopupKind::Skim,
                            1.25,
                        );
                    } else {
                        self.audio.play_note(0, 340.0, 560.0, 0.0, 0.16, 0.07);
                        self.squash_v += 3.0;
                        let title = if with_flip { "WAVE SPIN" } else { "WAVE POP" };
                        self.push_popup(
                            pos + Vec2::Y * 2.4,
                            format!("{title}<small>early pop</small>"),
                            "score-pop",
                            PopupKind::Skim,
                            0.75,
                        );
                    }
                }
                SurfEvent::SkimWipeout { pos, lost_points } => {
                    self.audio.play_wood_thump(0.95);
                    self.audio.play_noise(520.0, 0.6, 0.0, 0.45, 0.16);
                    self.audio.play_elf_panic(-0.5);
                    self.cam_shake = 0.36;
                    self.wipe_flash = 0.9;
                    self.squash_v -= 7.0;
                    self.splash_fx(pos, 22.0, self.sim.vel);
                    let lost = if lost_points > 0 {
                        format!(" • -{} lost", fmt_n(lost_points))
                    } else {
                        String::new()
                    };
                    self.push_popup(
                        pos + Vec2::Y * 3.0,
                        format!("EDGE CATCH!<small>skimmed too long{lost}</small>"),
                        "score-pop tone-miss tone-bad",
                        PopupKind::Skim,
                        1.8,
                    );
                }
                SurfEvent::AffixWhiff { pos } => {
                    self.audio.play_note(0, 220.0, 150.0, 0.0, 0.14, 0.07);
                    self.push_popup(
                        pos + Vec2::Y * 2.0,
                        "WHIFF<small>locked</small>".to_string(),
                        "score-pop tone-miss",
                        PopupKind::AffixErr,
                        0.65,
                    );
                }
                SurfEvent::AffixLockout { pos } => {
                    self.audio.play_note(0, 170.0, 110.0, 0.0, 0.16, 0.09);
                    self.cam_shake = self.cam_shake.max(0.10);
                    self.spawn_sparks(
                        Vec3::new(pos.x, pos.y, 0.0),
                        6,
                        &[[1.0, 0.35, 0.30]],
                        4.0,
                        Vec3::ZERO,
                        4.0,
                        Fx::Drop,
                    );
                    self.push_popup(
                        pos + Vec2::Y * 2.0,
                        "STUMBLE!<small>don't mash</small>".to_string(),
                        "score-pop tone-miss",
                        PopupKind::AffixErr,
                        0.7,
                    );
                }
                SurfEvent::Landmark { index } => {
                    let (alt, name, bonus) = LANDMARKS[index];
                    self.audio.play_fanfare(if index + 1 == LANDMARKS.len() {
                        FanfareKind::Strike
                    } else {
                        FanfareKind::Spare
                    });
                    self.flash = 1.0;
                    let p = self.sim.pos;
                    self.spawn_sparks(
                        Vec3::new(p.x, p.y, 0.0),
                        30,
                        &CONFETTI,
                        9.0,
                        Vec3::new(self.sim.vel.x * 0.5, self.sim.vel.y * 0.7, 0.0),
                        6.0,
                        Fx::Drop,
                    );
                    let what = Zone::SPECIAL
                        .into_iter()
                        .find(|&z| z.landmark() == Some(index))
                        .and_then(zone_blurb)
                        .map_or(format!("{alt:.0} m up"), str::to_string);
                    self.zone_quiet = 6.0;
                    self.push_popup(
                        p + Vec2::Y * 4.0,
                        format!("{}!<small>{what} • +{}</small>", name.to_uppercase(), fmt_n(bonus)),
                        "score-pop tone-big",
                        PopupKind::Milestone,
                        2.2,
                    );
                }
                SurfEvent::Splashed(r) => self.on_splash(r),
                SurfEvent::Hop { pos, speed } => {
                    self.audio.play_noise(1200.0, 0.9, 0.0, 0.12, 0.05);
                    let carry = self.sim.vel;
                    self.splash_fx(pos, speed * 0.4, carry);
                }
                SurfEvent::Finished => {
                    self.over_at_ms = now_ms;
                    let score = self.sim.score;
                    self.new_best = score > 0 && self.best.map(|b| score > b).unwrap_or(true);
                    if self.new_best {
                        self.best = Some(score);
                        save_u32(&self.window, BEST_KEY, score);
                    }
                    self.audio.set_roll_rumble(0.0, false);
                    self.audio.play_fanfare(match medal_for(score) {
                        Medal::None => FanfareKind::Gutter,
                        Medal::Bronze | Medal::Silver => FanfareKind::GameOver,
                        _ => FanfareKind::Strike,
                    });
                    self.cheer = 3.0;
                    self.judge_timer = 0.0;
                    self.show_results();
                }
            }
        }
    }

    fn on_splash(&mut self, r: JumpReport) {
        if r.escaped {
            // Foiled: he pulls up out of his dive and climbs away empty-handed.
            let from = self.sim.krampus.pos;
            self.krampus_exit = Some((from, Vec2::new(r.speed_after + 14.0, 20.0), 2.2));
            self.audio.play_note(2, 90.0, 140.0, 0.1, 0.5, 0.08);
        }
        let carry = Vec2::from_angle(self.sim.heading) * r.speed_after;
        self.splash_fx(r.pos, (r.speed_after - r.speed_change).max(10.0), carry);
        self.judge_timer = 2.4;
        let stats = format!(
            "{} rail{} • {:.0} m",
            r.rails,
            if r.rails == 1 { "" } else { "s" },
            r.apex
        );
        match r.entry {
            Entry::Clean => {
                self.audio.play_noise(2600.0, 1.2, 0.0, 0.18, 0.10);
                self.audio.play_chimney_chime(r.streak.min(7), r.mult >= 2.5);
                self.squash_v -= 3.0;
                self.flash = 1.0;
                self.bank_flash = 0.85;
                self.cheer = 1.5;
                let mult = if r.mult > 1.05 {
                    format!(" • ×{:.1}", r.mult)
                } else {
                    String::new()
                };
                let streak_tag = if r.streak >= 2 {
                    let pct = r.streak.min(5) * 12;
                    format!(" • +{pct}% streak")
                } else {
                    String::new()
                };
                let title = if r.close_shave > 0.0 {
                    self.audio.play_fanfare(FanfareKind::Spare);
                    self.cheer = 2.5;
                    format!("CLOSE SHAVE! +{}", fmt_n(r.points))
                } else if r.escaped {
                    format!("ESCAPED! +{}", fmt_n(r.points))
                } else {
                    format!("BANKED +{}!", fmt_n(r.points))
                };
                let shave_tag = if r.close_shave > 0.0 {
                    format!(" • +{:.0}% under his nose", r.close_shave * 100.0)
                } else {
                    String::new()
                };
                self.push_popup(
                    r.pos + Vec2::Y * 3.0,
                    format!("{title}<small>{stats}{mult}{streak_tag}{shave_tag}</small>"),
                    if r.close_shave > 0.0 {
                        "score-pop tone-big tone-mega"
                    } else {
                        "score-pop tone-big"
                    },
                    PopupKind::Bank,
                    if r.escaped { 2.2 } else { 1.75 },
                );
            }
            Entry::Sloppy => {
                self.audio.play_snow_plop();
                self.audio.play_noise(900.0, 0.7, 0.0, 0.3, 0.12);
                self.cam_shake = self.cam_shake.max(0.14);
                self.push_popup(
                    r.pos + Vec2::Y * 3.0,
                    format!(
                        "SLOPPY +{}<small>40% banked • nose off the line</small>",
                        fmt_n(r.points)
                    ),
                    "score-pop tone-miss",
                    PopupKind::Bank,
                    1.6,
                );
            }
            Entry::Flop => {
                self.audio.play_wood_thump(0.9);
                self.audio.play_noise(500.0, 0.6, 0.0, 0.45, 0.16);
                self.audio.play_elf_panic(-0.6);
                self.cam_shake = 0.35;
                self.wipe_flash = 0.9;
                self.squash_v -= 7.0;
                let why = if r.still_spinning {
                    "hit the water mid-flip"
                } else {
                    "landed flat"
                };
                let lost = if r.lost_points > 0 {
                    format!(" • -{} lost", fmt_n(r.lost_points))
                } else {
                    String::new()
                };
                self.push_popup(
                    r.pos + Vec2::Y * 3.2,
                    format!("BELLY FLOP!<small>{why}{lost}</small>"),
                    "score-pop tone-miss tone-bad",
                    PopupKind::Bank,
                    1.9,
                );
            }
        }
    }

    fn show_results(&self) {
        let Some(el) = &self.hud.results else { return };
        let sim = &self.sim;
        let medal = medal_for(sim.score);
        let (label, class) = medal_label(medal);
        let next = MEDAL_SCORES
            .iter()
            .find(|&&s| s > sim.score)
            .map(|&s| {
                let (name, _) = medal_label(medal_for(s));
                format!("<div>{} more for {name}</div>", fmt_n(s - sim.score))
            })
            .unwrap_or_default();
        let best_line = if self.new_best {
            "<div class=\"result-new\">New personal best!</div>".to_string()
        } else {
            match self.best {
                Some(b) => format!("<div>Best: {}</div>", fmt_n(b)),
                None => String::new(),
            }
        };
        let tip = if sim.total_rails == 0 {
            "<div class=\"result-tip\">Tip: press and hold as you fly into a glowing Star Rail to grind it and multiply your bank!</div>"
        } else if sim.super_lips == 0 {
            "<div class=\"result-tip\">Tip: keep holding until the rail turns gold, then let go for a Super Lip Launch!</div>"
        } else if sim.derails > sim.mega_lips + 2 {
            "<div class=\"result-tip\">Tip: hold on past the end of a rail and you derail. Let go on the gold; dare the white tip for a Mega Lip.</div>"
        } else if sim.krampus_snatches > sim.krampus_escapes {
            "<div class=\"result-tip\">Tip: Krampus can't follow you under water. When his bar nears the sea mark, let go where a rail points down and dive!</div>"
        } else if sim.krampus_escapes + sim.krampus_snatches == 0 {
            "<div class=\"result-tip\">Tip: the big scores are past ×5, where Krampus wakes. Chain rails and Mega Lips, then dive before he arrives!</div>"
        } else if sim.mega_lips == 0 {
            "<div class=\"result-tip\">Tip: the last white-hot stretch of every lip is a Mega Lip. Let go as late as you dare!</div>"
        } else if sim.total_loops == 0 {
            "<div class=\"result-tip\">Tip: hunt for rails with a loop in them and ride all the way round!</div>"
        } else if sim.total_skims == 0 {
            "<div class=\"result-tip\">Tip: press and hold just above the waves to Water Skim, then let go on the gold crest!</div>"
        } else {
            ""
        };
        let landmarks = sim.landmarks.iter().filter(|h| **h).count();
        el.set_inner_html(&format!(
            "<div class=\"result-card surf-result\"><div class=\"surf-medal {class}\">{label}</div>\
             <div class=\"result-score\">{}</div>{best_line}{next}\
             <div>highest {:.0} m • top speed {:.0} m/s • {} rails • {} loops</div>\
             <div>{} Mega Lips • {} comet slings • {} derails</div>\
             <div>Krampus: escaped {} • robbed {} • {} thunderclaps</div>\
             <div>best bank {} • {landmarks}/{} sky landmarks • {} skims</div>\
             {tip}<div class=\"result-again\">Tap or press Space to surf again</div></div>",
            fmt_n(sim.score),
            sim.max_apex,
            sim.top_speed,
            sim.total_rails,
            sim.total_loops,
            sim.mega_lips,
            sim.comet_slings,
            sim.derails,
            sim.krampus_escapes,
            sim.krampus_snatches,
            sim.thunderclaps,
            fmt_n(sim.best_bank),
            LANDMARKS.len(),
            sim.total_skims,
        ));
    }

    fn frame(&mut self, now_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);
        self.time += raw_dt;

        if self.demo {
            match self.sim.phase {
                Phase::Ready => self.sim.start(),
                Phase::Done if now_ms - self.over_at_ms > 4500.0 => {
                    self.restart();
                    self.sim.start();
                }
                _ => {}
            }
        }
        {
            let (sim, bot, demo) = (&mut self.sim, &mut self.bot, self.demo);
            self.timestep.advance(raw_dt, |dt| {
                if demo {
                    let hold = bot.decide(dt, sim);
                    if hold != sim.grip {
                        sim.set_hold(hold);
                    }
                }
                sim.step(dt);
            });
        }
        self.handle_events(now_ms);
        self.announce_zone();

        let sim = &self.sim;
        let running = sim.running();
        let speed = sim.speed();
        let motion = sim.motion;
        let pos = sim.pos;
        let heading = sim.heading;

        // Distinct yeti poses per state: Water, Spin/Gold-Ready, Stomp Poise, Affix Stance, Lockout Stumble, Rail, Skim.
        let (lean_target, squash_target) = if !running {
            (0.0, 0.0)
        } else {
            match motion {
                MotionState::Water => (-0.75, -0.08),
                MotionState::Rail { .. } => (-0.28, -0.16),
                MotionState::Skim => (-0.48, -0.12),
                MotionState::Air => {
                    if sim.flipping {
                        if sim.trick_stick_zone().is_some() {
                            (-0.22, -0.08)
                        } else {
                            (-0.58, -0.28)
                        }
                    } else if sim.trick_poise > 0.0 {
                        (0.18, 0.24)
                    } else if sim.reaching() {
                        (0.28, 0.20)
                    } else if sim.affix_lockout > 0.0 || sim.trick_lockout > 0.0 {
                        ((self.time * 28.0).sin() * 0.45, -0.05)
                    } else {
                        (0.08, 0.0)
                    }
                }
            }
        };
        self.lean += (lean_target - self.lean) * (1.0 - (-12.0 * raw_dt).exp());
        let mut left = raw_dt;
        while left > 1e-5 {
            let h = left.min(1.0 / 120.0);
            self.squash_v += ((squash_target - self.squash) * 165.0 - self.squash_v * 11.5) * h;
            self.squash = (self.squash + self.squash_v * h).clamp(-0.4, 0.45);
            left -= h;
        }
        let sub_target = if pos.y < -0.2 && running { 1.0 } else { 0.0 };
        self.submerge += (sub_target - self.submerge) * (1.0 - (-6.0 * raw_dt).exp());

        self.flash = (self.flash - raw_dt * 2.4).max(0.0);
        self.cheer = (self.cheer - raw_dt).max(0.0);
        self.judge_timer = (self.judge_timer - raw_dt).max(0.0);
        self.bank_flash = (self.bank_flash - raw_dt).max(0.0);
        self.wipe_flash = (self.wipe_flash - raw_dt).max(0.0);
        self.cam_shake = (self.cam_shake - raw_dt * 0.9).max(0.0);
        self.cam_punch *= (-2.4 * raw_dt).exp();
        self.rush_phase = (self.rush_phase + speed * raw_dt).rem_euclid(100_000.0);
        self.zone_quiet = (self.zone_quiet - raw_dt).max(0.0);
        self.pad_flash = (self.pad_flash - raw_dt).max(0.0);

        // State-specific trail particle FX.
        self.trail_timer -= raw_dt;
        if running && self.trail_timer <= 0.0 {
            let back = Vec2::from_angle(heading) * -1.4;
            let at = Vec3::new(pos.x + back.x, pos.y + back.y, self.fx_rng.range_f32(-0.3, 0.3));
            match motion {
                MotionState::Water => {
                    self.trail_timer = (0.45 / speed.max(5.0)).max(0.012);
                    self.spawn_sparks(at, 1, &[[0.85, 0.97, 1.0]], 1.2, Vec3::ZERO, -2.5, Fx::Bubble);
                }
                MotionState::Rail { .. } => {
                    // Continuous golden star-spark shower off the board tail!
                    self.trail_timer = 0.014;
                    let tail_vel = Vec3::new(-self.sim.vel.x * 0.25, -1.5, 0.0);
                    self.spawn_sparks(at, 2, &RAIL_SPARKS, 5.5, tail_vel, 7.0, Fx::Drop);
                }
                MotionState::Skim => {
                    // Thick white-cyan spray rooster-tail!
                    self.trail_timer = 0.014;
                    let crest = self.sim.in_skim_crest_zone();
                    let pal = if crest { &RAIL_SPARKS } else { &SKIM_SPRAY };
                    let spray_vel = Vec3::new(-self.sim.vel.x * 0.28, 4.2, 0.0);
                    let spray_pos = Vec3::new(pos.x - 1.1, 0.15, self.fx_rng.range_f32(-0.25, 0.25));
                    self.spawn_sparks(spray_pos, 2, pal, 4.5, spray_vel, GRAVITY_FX * 0.85, Fx::Drop);
                }
                MotionState::Air => {
                    self.trail_timer = 0.028;
                    if sim.flipping || sim.combo_mult > 1.2 {
                        let col = if sim.trick_stick_zone().is_some() {
                            RAIL_LIP_GOLD
                        } else {
                            combo_color(sim.combo_mult)
                        };
                        self.spawn_sparks(at, 1, &[col], 0.9, Vec3::ZERO, 1.0, Fx::Drop);
                    }
                }
            }
        }
        if running {
            let rumble_on = matches!(
                motion,
                MotionState::Water | MotionState::Rail { .. } | MotionState::Skim
            );
            self.audio.set_roll_rumble((speed / 120.0).clamp(0.08, 0.85), rumble_on);
        }

        // Krampus: rocket embers, a heartbeat that quickens as he closes, and his exit.
        if self.sim.krampus.hunting && running {
            let k = self.sim.krampus;
            let nozzle = Vec3::new(k.pos.x - 3.0, k.pos.y - 0.3, 0.6);
            self.spawn_sparks(nozzle, 2, &EMBERS, 3.5, Vec3::new(-14.0, 0.0, 0.0), 2.0, Fx::Drop);
            let whole = k.fuse.ceil() as i32;
            if whole < self.krampus_tick {
                self.krampus_tick = whole;
                if whole <= 6 {
                    let urgency = 1.0 - whole as f32 / 6.0;
                    self.audio
                        .play_note(0, 62.0 + 30.0 * urgency, 44.0, 0.0, 0.16, 0.14 + 0.10 * urgency);
                    self.audio
                        .play_note(0, 58.0 + 30.0 * urgency, 40.0, 0.18, 0.14, 0.10 + 0.08 * urgency);
                }
            } else if whole > self.krampus_tick {
                self.krampus_tick = whole;
            }
        }
        if let Some((p, v, ttl)) = &mut self.krampus_exit {
            *p += *v * raw_dt;
            v.y += 14.0 * raw_dt;
            *ttl -= raw_dt;
            let at = Vec3::new(p.x - 3.0, p.y - 0.3, 0.6);
            if *ttl <= 0.0 {
                self.krampus_exit = None;
            } else {
                self.spawn_sparks(at, 1, &EMBERS, 3.0, Vec3::new(-8.0, -4.0, 0.0), 2.0, Fx::Drop);
            }
        }

        for p in &mut self.sparks {
            p.ttl -= raw_dt;
            p.vel.y -= p.gravity * raw_dt;
            if p.kind == Fx::Bubble {
                p.vel *= 1.0 - 2.5 * raw_dt;
                if p.pos.y > -0.05 {
                    p.ttl = 0.0;
                }
            }
            p.pos += p.vel * raw_dt;
        }
        self.sparks.retain(|p| p.ttl > 0.0);
        for r in &mut self.ripples {
            r.ttl -= raw_dt;
        }
        self.ripples.retain(|r| r.ttl > 0.0);
        for p in &mut self.popups {
            p.ttl -= raw_dt;
        }
        self.popups.retain(|p| p.ttl > 0.0);

        self.sync_hud(now_ms);
        let view_proj = self.render(raw_dt);
        self.sync_popups(view_proj);
    }

    fn set_html(el: &Option<HtmlElement>, cache: &mut String, html: String) {
        if *cache != html {
            if let Some(el) = el {
                el.set_inner_html(&html);
            }
            *cache = html;
        }
    }

    /// What the single button does right now: the cue banner's text and mood.
    fn cue_state(&self) -> (String, &'static str) {
        let sim = &self.sim;
        match sim.phase {
            Phase::Ready => {
                return (
                    "TAP TO PADDLE OUT<small>then hold to grind • let go to launch</small>".to_string(),
                    "is-ready",
                );
            }
            Phase::Done => return ("TAP TO SURF AGAIN".to_string(), "is-ready"),
            _ => {}
        }

        match sim.motion {
            MotionState::Water => {
                if sim.phase == Phase::Final {
                    ("FINAL DIVE<small>land clean to bank!</small>".to_string(), "is-final")
                } else {
                    ("SURFACING…<small>aim for a Star Rail</small>".to_string(), "is-dim")
                }
            }
            MotionState::Air => {
                if sim.phase == Phase::Final {
                    ("FINAL DIVE<small>land clean to bank!</small>".to_string(), "is-final")
                } else if let Some(margin) = sim.dive_margin().filter(|&m| m < DIVE_NOW_MARGIN) {
                    if margin < 0.0 {
                        (
                            "TOO HIGH!<small>only a Mega Lip can stall him now</small>".to_string(),
                            "is-danger",
                        )
                    } else {
                        (
                            format!(
                                "DIVE! DIVE!<small>hands off • Krampus in {:.1} s</small>",
                                sim.krampus.fuse
                            ),
                            "is-danger",
                        )
                    }
                } else if sim.affix_lockout > 0.0 {
                    ("LOCKED<small>recovering…</small>".to_string(), "is-locked")
                } else if sim.can_snap_rail_now().is_some_and(|r| r.charged) {
                    (
                        "HOLD! ⚡ THUNDER RAIL<small>double or half the pot</small>".to_string(),
                        "is-mega",
                    )
                } else if sim.can_snap_rail_now().is_some() {
                    ("HOLD! STAR RAIL<small>press and hang on</small>".to_string(), "is-gold")
                } else if sim.can_snap_skim_now() {
                    (
                        "HOLD! WATER SKIM<small>or hands off to dive and bank</small>".to_string(),
                        "is-cyan",
                    )
                } else if sim.reaching() {
                    ("REACHING…<small>catching</small>".to_string(), "is-cyan")
                } else if sim.grip {
                    (
                        "LET GO<small>then press again at the next rail</small>".to_string(),
                        "is-dim",
                    )
                } else {
                    let sub = match sim.zone() {
                        Zone::Sky => "press and hold when you reach a rail",
                        Zone::JetStream => "jet stream • the wind is with you",
                        Zone::LowOrbit => "low orbit • hunt the giant loops",
                        Zone::CometBelt => "comet belt • catch one for a sling",
                        Zone::SolarStorm => "solar storm • every rail is thunder",
                        Zone::MilkyWay => "milky way • hang on to the long ones",
                        Zone::NorthStar => "north star • time crawls up here",
                    };
                    (format!("FLYING<small>{sub}</small>"), "is-air")
                }
            }
            MotionState::Rail { .. } => {
                if !sim.grip {
                    ("LETTING GO…".to_string(), "is-dim")
                } else if sim.rail_time < RAIL_GRACE {
                    ("GRINDING!<small>keep holding</small>".to_string(), "is-cyan")
                } else if sim.in_rail_tip_zone() {
                    (
                        "LET GO!! MEGA LIP<small>before it runs out!</small>".to_string(),
                        "is-mega",
                    )
                } else if sim.in_rail_lip_zone() {
                    (
                        "LET GO: SUPER LIP<small>or dare the white tip for MEGA</small>".to_string(),
                        "is-gold",
                    )
                } else if sim
                    .current_rail()
                    .is_some_and(|r| r.loop_marks().iter().any(|&m| m > sim.rail_s))
                {
                    (
                        "LOOP AHEAD!<small>keep holding for the gold lip</small>".to_string(),
                        "is-cyan",
                    )
                } else if sim.zone() == Zone::MilkyWay {
                    (
                        format!(
                            "GRINDING ×{:.1}<small>the multiplier is pouring on</small>",
                            sim.combo_mult
                        ),
                        "is-cyan",
                    )
                } else {
                    (
                        "GRINDING<small>let go anywhere • gold lip launches biggest</small>".to_string(),
                        "is-air",
                    )
                }
            }
            MotionState::Skim => {
                let max_t = sim.max_skim_time();
                if sim.skim_time < SKIM_GRACE {
                    ("SKIMMING…<small>hold for the gold crest</small>".to_string(), "is-cyan")
                } else if sim.skim_time >= max_t - 0.16 {
                    ("LET GO NOW!<small>about to wipe out!</small>".to_string(), "is-danger")
                } else if sim.in_skim_crest_zone() {
                    ("LET GO! CREST LAUNCH<small>max boost</small>".to_string(), "is-gold")
                } else {
                    ("SKIMMING…<small>hold for the gold crest</small>".to_string(), "is-air")
                }
            }
        }
    }

    fn sync_hud(&mut self, now_ms: f64) {
        let sim = &self.sim;

        let pins = match self.best {
            Some(b) => format!("Best: {} • {}", fmt_n(b), medal_label(medal_for(b)).0),
            None => "Best: — • Chain rails, dive before Krampus".to_string(),
        };
        Self::set_html(&self.hud.pins, &mut self.last_pins, pins);

        if sim.score != self.last_score {
            if let Some(el) = &self.hud.score {
                el.set_text_content(Some(&fmt_n(sim.score)));
            }
            self.last_score = sim.score;
        }
        let secs = sim.time_left.ceil() as u32;
        let time_low = secs <= 10 && sim.running();
        if secs != self.last_time || time_low != self.last_time_low {
            if let Some(el) = &self.hud.time {
                el.set_text_content(Some(&format!("{}:{:02}", secs / 60, secs % 60)));
                el.set_class_name(if time_low { "is-low" } else { "" });
            }
            self.last_time = secs;
            self.last_time_low = time_low;
        }

        // Live Combo Bank Pill: warm gold when unbanked pot > 0, flashes green on bank, red on wipeout.
        let pot = sim.unbanked_value();
        let combo_html = if pot > 0 {
            format!("<small>Unbanked ×{:.1}</small><b>+{}</b>", sim.combo_mult, fmt_n(pot))
        } else if self.bank_flash > 0.0 {
            "<small>Safe Dive</small><b>BANKED!</b>".to_string()
        } else if self.wipe_flash > 0.0 {
            "<small>Wipeout</small><b>LOST!</b>".to_string()
        } else if sim.streak >= 1 {
            format!("<small>Streak {}</small><b>×{:.2}</b>", sim.streak, sim.combo_mult)
        } else {
            "<small>Bank</small><b>×1.0</b>".to_string()
        };
        let combo_class = if self.wipe_flash > 0.0 {
            "surf-combo is-wiped"
        } else if self.bank_flash > 0.0 && pot == 0 {
            "surf-combo is-banked"
        } else if pot > 0 {
            "surf-combo is-hot"
        } else {
            "surf-combo"
        };
        Self::set_html(&self.hud.combo, &mut self.last_combo_html, combo_html);
        if combo_class != self.last_combo_class {
            if let Some(el) = &self.hud.combo {
                el.set_class_name(combo_class);
            }
            self.last_combo_class = combo_class.to_string();
        }

        // Cached Landmark progress bar (quantized to 0.5% steps to eliminate per-frame style thrash).
        let next = LANDMARKS.iter().enumerate().find(|(i, _)| !sim.landmarks[*i]);
        let alt = sim.pos.y.max(0.0);
        let (pct, label) = match next {
            Some((_, (target, name, _))) => (
                (alt / target).clamp(0.0, 1.0) * 100.0,
                if !sim.in_water() && alt > 1.0 {
                    format!("{alt:.0} m • {:.0} m/s ▲ {name} at {target:.0} m", sim.speed())
                } else {
                    format!("Next up: {name} at {target:.0} m")
                },
            ),
            None => (
                100.0,
                if !sim.in_water() {
                    format!("{alt:.0} m • {:.0} m/s ▲ Every landmark reached!", sim.speed())
                } else {
                    "Every landmark reached!".to_string()
                },
            ),
        };
        let pct_half = (pct * 2.0).round() as i32;
        if pct_half != self.last_alt_pct_half {
            if let Some(el) = &self.hud.alt_fill {
                let w = pct_half as f32 * 0.5;
                let _ = el.set_attribute("style", &format!("width:{w:.1}%"));
            }
            self.last_alt_pct_half = pct_half;
        }
        Self::set_html(&self.hud.alt_label, &mut self.last_alt_label, label);

        // Krampus bar: how long until he arrives, with a tick where the sea is from here.
        let hunting = sim.krampus.hunting && sim.running();
        let (k_class, k_label, k_fill, k_sea) = if hunting {
            let fuse = sim.krampus.fuse.max(0.0);
            let sea = sim.time_to_sea();
            let margin = fuse - sea;
            let shave = sim.close_shave_bonus();
            let class = if margin < 0.0 {
                "surf-krampus is-doomed"
            } else if margin < DIVE_NOW_MARGIN {
                "surf-krampus is-danger"
            } else {
                "surf-krampus"
            };
            let label = if shave > 0.0 {
                format!("👹 {fuse:.1} s • close shave +{:.0}%", shave * 100.0)
            } else {
                format!("👹 Krampus in {fuse:.1} s • sea {sea:.1} s away")
            };
            (
                class,
                label,
                (fuse / KRAMPUS_FUSE * 200.0).round().min(200.0) as i32,
                (sea / KRAMPUS_FUSE * 200.0).round().min(200.0) as i32,
            )
        } else {
            ("surf-krampus", String::new(), -1, -1)
        };
        if k_class != self.last_krampus_class || hunting == self.last_krampus_label.is_empty() {
            if let Some(el) = &self.hud.krampus {
                el.set_class_name(k_class);
                el.set_hidden(!hunting);
            }
            self.last_krampus_class = k_class.to_string();
        }
        if k_label != self.last_krampus_label {
            if let Some(el) = &self.hud.krampus_label {
                el.set_text_content(Some(&k_label));
            }
            self.last_krampus_label = k_label;
        }
        if k_fill != self.last_krampus_fill {
            if let Some(el) = &self.hud.krampus_fill {
                let _ = el.set_attribute("style", &format!("width:{:.1}%", k_fill.max(0) as f32 * 0.5));
            }
            self.last_krampus_fill = k_fill;
        }
        if k_sea != self.last_krampus_sea {
            if let Some(el) = &self.hud.krampus_sea {
                let _ = el.set_attribute("style", &format!("left:{:.1}%", k_sea.max(0) as f32 * 0.5));
            }
            self.last_krampus_sea = k_sea;
        }

        // Judge card after diving cleanly/sloppily/flopping, or gentle first-run coaching (no splash countdown!).
        let jump = if self.judge_timer > 0.0 && sim.phase != Phase::Done && sim.in_water() {
            match sim.last_report {
                Some(r) => {
                    let (verdict, class) = match r.entry {
                        Entry::Clean => ("Safe Bank", "is-clean"),
                        Entry::Sloppy => ("Sloppy Entry", "is-sloppy"),
                        Entry::Flop => ("Belly Flop", "is-flop"),
                    };
                    let cards: String = ["Air", "Style", "Entry"]
                        .iter()
                        .zip(r.judges)
                        .map(|(name, s)| format!("<span>🐧<b>{s:.1}</b><small>{name}</small></span>"))
                        .collect();
                    format!(
                        "<div class=\"surf-judges {class}\">{cards}</div><div class=\"surf-verdict {class}\">{verdict}</div>"
                    )
                }
                None => String::new(),
            }
        } else {
            String::new()
        };
        Self::set_html(&self.hud.jump, &mut self.last_jump, jump);

        // The cue banner says what a tap does; the thumb pad underneath only glows to match.
        let (label, mood) = self.cue_state();
        Self::set_html(&self.hud.cue, &mut self.last_cue, label);
        let cue_class = format!("surf-cue {mood}");
        if cue_class != self.last_cue_class {
            if let Some(el) = &self.hud.cue {
                el.set_class_name(&cue_class);
            }
            self.last_cue_class = cue_class;
        }
        let lit = self.pad_flash > 0.0 || !self.holders.is_empty();
        let pad_class = format!("surf-bar {mood}{}", if lit { " is-hit" } else { "" });
        if pad_class != self.last_pad_class {
            if let Some(el) = &self.hud.pad {
                el.set_class_name(&pad_class);
            }
            self.last_pad_class = pad_class;
        }

        let status = match sim.phase {
            Phase::Ready => "One button: hold to grind Star Rails, let go late off the lip, and dive to bank before \
                 Krampus comes for the pot. Tap to start!"
                .to_string(),
            Phase::Heat => String::new(),
            Phase::Final => "Time! Land this line to bank your final combo!".to_string(),
            Phase::Done => {
                if now_ms - self.over_at_ms > RETRY_DELAY_MS {
                    "Heat over — tap or press Space to surf again".to_string()
                } else {
                    "Heat over!".to_string()
                }
            }
        };
        if status != self.last_status {
            if let Some(el) = &self.hud.status {
                el.set_text_content(Some(&status));
                el.set_hidden(status.is_empty());
            }
            self.last_status = status;
        }
    }

    fn sync_popups(&mut self, view_proj: Mat4) {
        let Some(layer) = &self.hud.popups else {
            return;
        };
        if self.popups.is_empty() {
            if !self.last_popups_html.is_empty() {
                layer.set_inner_html("");
                self.last_popups_html.clear();
            }
            return;
        }
        let vw = self.canvas.client_width().max(1) as f32;
        let vh = self.canvas.client_height().max(1) as f32;
        let short_landscape = vh <= 480.0;
        // Popups use `translate(-50%, -100%)`, so `top` is the popup's bottom edge;
        // keep enough headroom for a ~56px popup to clear `.surf-hud` + altitude bar.
        let top = if short_landscape {
            (vh * 0.44).clamp(164.0, 185.0)
        } else {
            (vh * 0.30).clamp(178.0, 210.0)
        };
        let bottom_pad = if short_landscape { 88.0 } else { 190.0 };
        let bottom = (vh - bottom_pad).max(top);

        let mut placed: Vec<(f32, f32, f32, f32, &'static str, &str)> = Vec::with_capacity(self.popups.len());
        for p in &self.popups {
            let age = p.max_ttl - p.ttl;
            let world = p.pos + Vec3::Y * (age * 1.4) - self.origin;
            let clip = view_proj * Vec4::new(world.x, world.y, world.z, 1.0);
            if clip.w <= 0.1 {
                continue;
            }
            let ndc = clip.truncate() / clip.w;
            let margin_x = if p.html.len() > 40 || vw < 520.0 {
                (vw * 0.45).min(220.0)
            } else {
                (vw * 0.2).min(110.0)
            };
            let px = ((ndc.x * 0.5 + 0.5) * vw).clamp(margin_x, (vw - margin_x).max(margin_x));
            let py = ((1.0 - (ndc.y * 0.5 + 0.5)) * vh).clamp(top, bottom);
            let opacity = (p.ttl / 0.3).clamp(0.0, 1.0);
            let pop = 1.0 + 0.45 * (1.0 - (age / 0.16).clamp(0.0, 1.0));
            placed.push((px, py, opacity, pop, p.class, p.html.as_str()));
        }

        // Stagger vertical Y of concurrent active popups (newest keeps primary anchor,
        // older overlapping popups lift cleanly upward) so 2 or 3 popups never collide.
        let min_sep_y = if short_landscape { 42.0 } else { 54.0 };
        let stagger_floor = top;
        for i in (0..placed.len()).rev() {
            for j in ((i + 1)..placed.len()).rev() {
                let dx = (placed[i].0 - placed[j].0).abs();
                let dy = (placed[i].1 - placed[j].1).abs();
                if dx < 190.0 && dy < min_sep_y {
                    placed[i].1 = (placed[j].1 - min_sep_y).max(stagger_floor);
                }
            }
        }

        let mut html = String::new();
        for (px, py, opacity, pop, class, body) in placed {
            html.push_str(&format!(
                r#"<div class="{class}" style="left:{px:.1}px;top:{py:.1}px;opacity:{opacity:.2};transform:translate(-50%,-100%) scale({pop:.2});">{body}</div>"#,
            ));
        }
        if html != self.last_popups_html {
            layer.set_inner_html(&html);
            self.last_popups_html = html;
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

        let t = self.time;
        let white = [1.0, 1.0, 1.0];
        let phase = self.sim.phase;
        let running = self.sim.running();
        let motion = self.sim.motion;
        let speed = self.sim.speed();
        let vel = self.sim.vel;
        let aspect = (target_w as f32) / (target_h.max(1) as f32);

        let bob = (t * 1.7).sin() * 0.12;
        let (yeti, heading) = match phase {
            Phase::Ready => (Vec2::new(0.0, 0.12 + bob), (t * 1.3).sin() * 0.06),
            Phase::Done => (Vec2::new(self.sim.pos.x, 0.12 + bob), (t * 1.3).sin() * 0.06),
            _ => (self.sim.pos, self.sim.heading),
        };

        // Forward-biased camera (~65-70% sightline ahead for reading Star Rails, extra zoom-out
        // and forward lead on portrait phones so mobile players get ~0.8-1.0 s of forward cue).
        let portrait = (1.0 - aspect).max(0.0);
        // The faster the yeti goes the further the camera pulls back, more and more steeply, so
        // there is always about a second of sky ahead to read. It snaps out and eases back in,
        // and every big boost kicks it out a little further for a moment.
        let v = if running { speed.min(RUSH_SPEED) } else { 0.0 };
        let half_target = (9.2 + 0.27 * v + 0.0011 * v * v) * (1.0 + 0.85 * portrait);
        let rate = if half_target > self.cam_half_h { 2.8 } else { 1.1 };
        self.cam_half_h += (half_target - self.cam_half_h) * (1.0 - (-rate * raw_dt).exp());
        let half_h = self.cam_half_h * (1.0 + 0.14 * self.cam_punch);
        let half_w = half_h * aspect;

        let forward_bias = if running {
            half_w * (0.30 + 0.16 * portrait)
        } else {
            half_w * 0.18
        };
        let descent_drop = if running && motion == MotionState::Air && vel.y < -1.0 {
            let d = (-vel.y / 30.0).clamp(0.0, 1.0);
            -half_h * (0.20 + 0.22 * d)
        } else if running {
            (vel.y * 0.16).clamp(-half_h * 0.25, half_h * 0.28)
        } else {
            1.6
        };
        let desired = Vec2::new(yeti.x + forward_bias, yeti.y + descent_drop - half_h * 0.10);
        let k = (1.0 - (-6.5 * raw_dt).exp()).clamp(0.0, 1.0);
        self.cam += (desired - self.cam) * k;
        self.cam.x = self
            .cam
            .x
            .clamp(yeti.x - half_w * 0.2, yeti.x + half_w * (0.55 + 0.12 * portrait));
        self.cam.y = self.cam.y.clamp(yeti.y - half_h * 0.52, yeti.y + half_h * 0.36);
        let (cam_x, cam_y) = (self.cam.x, self.cam.y);

        let fov = 40.0_f32.to_radians();
        let dist = half_h / (fov * 0.5).tan();
        let origin = Vec3::new(cam_x.round(), cam_y.round() - 300.0, 0.0);
        self.origin = origin;
        let w = |x: f32, y: f32, z: f32| Vec3::new(x, y, z) - origin;

        let shake = if self.cam_shake > 0.002 {
            Vec3::new(
                (t * 58.0).sin() * self.cam_shake,
                (t * 49.0).cos() * self.cam_shake * 0.8,
                0.0,
            ) * (half_h / 8.5)
        } else {
            Vec3::ZERO
        };
        let cam_pos = w(cam_x, cam_y, dist) + shake;
        let cam_target = w(cam_x, cam_y, 0.0) + shake;
        let lit_cam = cam_target + Vec3::Z * 14.0;
        let proj = glam::camera::rh::proj::opengl::perspective(fov, aspect, 0.5, dist + 120.0);
        let view = glam::camera::rh::view::look_at_mat4(cam_pos, cam_target, Vec3::Y);
        let view_proj = proj * view;
        let far = (dist - scene::BACK_Z) / dist;
        let (view_w, view_h) = (half_w * far, half_h * far);

        let sub = self.submerge;
        let c_col = combo_color(self.sim.combo_mult);
        let mut point_pos = [Vec3::new(0.0, -5000.0, 0.0); 4];
        let mut point_col = [[0.0_f32; 3]; 4];
        point_pos[0] = w(yeti.x, yeti.y + 1.0, 3.2);
        point_col[0] = lerp3(
            lerp3([0.50, 0.58, 0.85], [0.25, 0.75, 0.85], sub),
            c_col,
            0.3 + 0.6 * self.flash,
        );
        let sky_fog = lerp3([0.10, 0.16, 0.36], [0.01, 0.02, 0.07], smoothstep(35.0, 200.0, cam_y));
        let env = LightingEnv {
            clear_color: [0.02, 0.04, 0.12],
            fog_color: lerp3(sky_fog, [0.03, 0.20, 0.38], smoothstep(1.0, -6.0, cam_y)),
            light_dir: Vec3::new(-0.34, 0.80, 0.54).normalize(),
            key_color: lerp3([0.95, 0.97, 1.05], [0.45, 0.85, 0.95], sub),
            sky_color: lerp3([0.45, 0.60, 0.95], [0.20, 0.62, 0.80], sub),
            ground_color: lerp3([0.20, 0.30, 0.50], [0.06, 0.22, 0.42], sub),
            point_pos,
            point_col,
        };
        self.renderer
            .begin_frame_env(target_w as i32, target_h as i32, &env, view_proj, lit_cam);

        // Painted sea and sky backdrop.
        self.renderer.draw_mesh(
            &self.backdrop_mesh,
            Mat4::from_translation(w(cam_x, 0.0, 0.0)),
            white,
            0.0,
            1.0,
        );

        // Stars, brighter at upper altitudes.
        if cam_y + view_h > 0.0 {
            let b = 0.5 + 0.5 * smoothstep(12.0, 110.0, cam_y);
            let tw = b * (0.9 + 0.1 * (t * 2.2).sin());
            let par = 0.04;
            let sx = cam_x - (cam_x * par).rem_euclid(scene::STAR_SPAN);
            let sy = cam_y - (cam_y * par).rem_euclid(scene::STAR_SPAN);
            for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                let (x, y) = (sx + dx * scene::STAR_SPAN, sy + dy * scene::STAR_SPAN);
                if (x - cam_x).abs() > view_w + scene::STAR_SPAN * 0.5
                    || (y - cam_y).abs() > view_h + scene::STAR_SPAN * 0.5
                {
                    continue;
                }
                self.renderer.draw_mesh(
                    &self.stars_mesh,
                    Mat4::from_translation(w(x, y, scene::BACK_Z + 0.5)),
                    [tw, tw, tw],
                    0.0,
                    1.0,
                );
            }
        }

        // The Moon (110 m) and Santa's sleigh (175 m) mark the upper landmarks.
        let moon_y = LANDMARKS[2].0 + 8.0;
        if (moon_y - cam_y).abs() < view_h + 20.0 {
            let m = Mat4::from_translation(w(cam_x * 0.9 + 14.0, moon_y, -27.0))
                * Mat4::from_rotation_y(0.4)
                * Mat4::from_scale(Vec3::splat(11.0));
            self.renderer.draw_mesh(&self.moon_mesh, m, white, 0.0, 0.85);
        }
        let sleigh_y = LANDMARKS[3].0 + 6.0;
        if (sleigh_y - cam_y).abs() < view_h + 12.0 {
            let sweep = ((t * 0.12).fract() - 0.5) * 2.0 * (view_w + 30.0);
            let m = Mat4::from_translation(w(cam_x + sweep, sleigh_y + (t * 1.1).sin() * 0.8, -7.0))
                * Mat4::from_rotation_z(0.08 + 0.05 * (t * 1.1).cos())
                * Mat4::from_scale(Vec3::splat(1.5));
            self.renderer.draw_mesh(&self.sleigh_mesh, m, white, 0.3, 0.35);
        }

        let sea_visible = cam_y - view_h < 14.0 && cam_y + view_h > -4.0;

        // Icebergs along the horizon.
        if sea_visible {
            let parallax = 0.5;
            let base = (cam_x * (1.0 - parallax) / scene::BERG_PERIOD).floor();
            for n in -1..=1 {
                let x = cam_x * parallax + (base + n as f32) * scene::BERG_PERIOD;
                self.renderer.draw_mesh(
                    &self.berg_mesh,
                    Mat4::from_translation(w(x, 0.0, 0.0)),
                    white,
                    0.2,
                    0.12,
                );
            }
        }

        // Clouds through the Cloud Deck band (22 m).
        if cam_y + view_h > 8.0 && cam_y - view_h < 72.0 {
            let period = 44.0;
            let (lo, hi) = (
                ((cam_x - view_w - 10.0) / period).floor() as i32,
                ((cam_x + view_w + 10.0) / period).floor() as i32,
            );
            for tile in lo..=hi {
                let mut rng = Lcg((tile as u32).wrapping_mul(0x9E37_79B9) ^ 0xC10D_0001 | 1);
                rng.next();
                for _ in 0..2 {
                    let x = tile as f32 * period + rng.next() * period + (t * 0.3).sin();
                    let y = 14.0 + rng.next() * 44.0;
                    let z = -6.0 - rng.next() * 13.0;
                    let s = 1.0 + rng.next() * 1.8;
                    if (y - cam_y).abs() > view_h + 8.0 {
                        continue;
                    }
                    let m = Mat4::from_translation(w(x, y, z)) * Mat4::from_scale(Vec3::new(s * 1.3, s * 0.8, s));
                    self.renderer.draw_mesh(&self.cloud_mesh, m, white, 0.0, 0.35);
                }
            }
        }

        // Ice floes with cheering penguin gallery.
        if sea_visible {
            let period = 36.0;
            let (lo, hi) = (
                ((cam_x - view_w - 6.0) / period).floor() as i32,
                ((cam_x + view_w + 6.0) / period).floor() as i32,
            );
            for tile in lo..=hi {
                let mut rng = Lcg((tile as u32).wrapping_mul(0x85EB_CA6B) ^ 0xF10E_0001 | 1);
                rng.next();
                let x = tile as f32 * period + 6.0 + rng.next() * 22.0;
                let z = -4.6 - rng.next() * 3.5;
                let fy = 0.28 + (t * 1.2 + tile as f32).sin() * 0.1;
                let tilt = (t * 0.9 + tile as f32 * 2.0).sin() * 0.04;
                let floe = Mat4::from_translation(w(x, fy, z)) * Mat4::from_rotation_z(tilt);
                self.renderer.draw_mesh(&self.floe_mesh, floe, white, 0.4, 0.1);
                let crowd = 1 + (rng.next() * 3.0) as usize;
                for k in 0..crowd {
                    let kx = -1.2 + k as f32 * 1.1 + rng.next() * 0.3;
                    let hop = if self.cheer > 0.0 {
                        (t * 12.0 + k as f32 * 1.9 + tile as f32).sin().abs() * 0.7
                    } else {
                        (t * 2.0 + k as f32 * 2.3).sin().max(0.0) * 0.06
                    };
                    let look = ((yeti.x - x) * 0.08).clamp(-0.7, 0.7);
                    let m =
                        floe * Mat4::from_translation(Vec3::new(kx, hop, 0.2 * k as f32)) * Mat4::from_rotation_y(look);
                    self.renderer.draw_mesh(&self.penguin_mesh, m, white, 0.2, 0.15);
                }
            }
        }

        // Fish schools under the surface.
        if cam_y - view_h < -1.0 {
            let period = 24.0;
            let (lo, hi) = (
                ((cam_x - half_w - 14.0) / period).floor() as i32,
                ((cam_x + half_w + 14.0) / period).floor() as i32,
            );
            for tile in lo..=hi {
                let mut rng = Lcg((tile as u32).wrapping_mul(0xC2B2_AE35) ^ 0xF15B_0001 | 1);
                rng.next();
                let school_y = -3.0 - rng.next() * rng.next() * 60.0;
                let dir = if rng.next() > 0.5 { 1.0 } else { -1.0 };
                let kind = (rng.next() * 3.0) as usize % 3;
                let z = -3.0 - rng.next() * 5.0;
                if (school_y - cam_y).abs() > half_h * 1.3 + 4.0 {
                    continue;
                }
                for k in 0..5 {
                    let off = rng.next();
                    let fx = tile as f32 * period + ((off + t * 0.05 * dir).rem_euclid(1.0)) * period;
                    let fy = school_y + (rng.next() - 0.5) * 3.0 + (t * 2.0 + k as f32).sin() * 0.15;
                    let m = Mat4::from_translation(w(fx, fy, z - k as f32 * 0.3))
                        * Mat4::from_rotation_y(if dir > 0.0 { 0.0 } else { PI })
                        * Mat4::from_rotation_y((t * 6.0 + k as f32).sin() * 0.25)
                        * Mat4::from_scale(Vec3::splat(0.9));
                    self.renderer.draw_mesh(&self.fish_meshes[kind], m, white, 0.3, 0.45);
                }
            }
        }

        // Swell behind the yeti.
        let wave_tiles = |offset: f32| -> (i32, i32, f32) {
            let lo = ((cam_x - view_w - offset) / scene::WAVE_PERIOD).floor() as i32 - 1;
            let hi = ((cam_x + view_w - offset) / scene::WAVE_PERIOD).floor() as i32 + 1;
            (lo, hi, offset)
        };
        if sea_visible {
            let (lo, hi, off) = wave_tiles((t * 0.9).rem_euclid(scene::WAVE_PERIOD));
            for i in lo..=hi {
                let m = Mat4::from_translation(w(
                    i as f32 * scene::WAVE_PERIOD + off,
                    0.12 + (t * 1.3).sin() * 0.05,
                    -3.0,
                ));
                self.renderer.draw_mesh(&self.wave_back_mesh, m, white, 0.0, 0.8);
            }
        }

        let grow = (half_h / 8.5).powf(0.62);
        let ret_grow = grow.min(1.65);

        // --- Procedural Star Rails (beam segments, golden lip zone, star crystals, lock-on reticles) ---
        let active_rail_id = match motion {
            MotionState::Rail { rail_id } => Some(rail_id),
            _ => None,
        };
        let capture_tol = self.sim.rail_capture_tol();
        let blocked = self.sim.is_mid_flip_blocked() || self.sim.affix_lockout > 0.0;
        // How near a rail has to be before its reticle starts homing in.
        let look = (13.0 + 0.35 * vel.length()).min(30.0);

        for rail in &self.sim.rails {
            if rail.max.x < cam_x - half_w - 16.0
                || rail.min.x > cam_x + half_w + 26.0
                || rail.max.y < cam_y - half_h - 10.0
                || rail.min.y > cam_y + half_h + 10.0
            {
                continue;
            }

            let is_active = active_rail_id == Some(rail.id);
            let tier_col = RAIL_TIER_COLORS[(rail.tier as usize).min(RAIL_TIER_COLORS.len() - 1)];
            let dim = if rail.ridden && !is_active { 0.42 } else { 1.0 };
            let lip_pulse = 0.78 + 0.22 * (t * if is_active { 14.0 } else { 6.5 }).sin();
            let lip_s = rail.lip_s();

            let rail_thick = (0.95 + 0.14 * rail.tier as f32) * grow.clamp(1.0, 2.0);
            // Thunder Rails crackle: every stretch flickers between two electric colours, and a
            // jagged bolt jitters along the beam.
            let crackle = (t * 22.0).floor();
            for (i, (pair, &s0)) in rail.points().windows(2).zip(rail.point_lengths()).enumerate() {
                let d = pair[1] - pair[0];
                let in_lip = s0 >= lip_s - 0.01;
                let body = if rail.charged {
                    let flick = ((i as f32 * 12.9898 + crackle * 78.233).sin() * 43_758.547)
                        .fract()
                        .abs();
                    if !rail.ridden || is_active {
                        let off = (flick - 0.5) * 2.4 * rail_thick;
                        let n = Vec2::new(-d.y, d.x).normalize_or_zero() * off;
                        let bolt = Mat4::from_translation(w(pair[0].x + n.x, pair[0].y + n.y, 0.1))
                            * Mat4::from_rotation_z(d.y.atan2(d.x) + (flick - 0.5) * 0.5)
                            * Mat4::from_scale(Vec3::new(d.length(), rail_thick * 0.3, rail_thick * 0.3));
                        self.renderer
                            .draw_mesh(&self.rail_seg_mesh, bolt, [1.0, 1.0, 0.9], 0.0, 1.0);
                    }
                    lerp3(THUNDER_B, THUNDER_A, flick)
                } else {
                    tier_col
                };
                let col = if in_lip {
                    let g = lerp3(body, RAIL_LIP_GOLD, 0.72 + 0.28 * lip_pulse);
                    [g[0] * dim, g[1] * dim, g[2] * dim]
                } else {
                    [body[0] * dim, body[1] * dim, body[2] * dim]
                };
                let glow = if in_lip { 0.95 * dim } else { 0.78 * dim };
                // A hair of overlap hides the joints on tight loops.
                let m = Mat4::from_translation(w(pair[0].x, pair[0].y, -0.22))
                    * Mat4::from_rotation_z(d.y.atan2(d.x))
                    * Mat4::from_scale(Vec3::new(d.length() + 0.12, rail_thick, rail_thick));
                self.renderer.draw_mesh(&self.rail_seg_mesh, m, col, 0.25, glow);
            }

            // The white-hot Mega Lip tip, laid over the end of the gold and strobing.
            if !rail.ridden || is_active {
                let strobe = 0.5 + 0.5 * (t * if is_active { 26.0 } else { 11.0 }).sin();
                let hot = lerp3(RAIL_TIP_HOT, [1.0, 1.0, 1.0], strobe);
                // At speed the tip of the rail being ridden reaches further back.
                let tip_s = if is_active {
                    rail.tip_s_at(self.sim.rail_speed)
                } else {
                    rail.tip_s()
                };
                let len = rail.len();
                const TIP_SEGS: usize = 4;
                for k in 0..TIP_SEGS {
                    let a = rail.point_at(tip_s + (len - tip_s) * k as f32 / TIP_SEGS as f32);
                    let b = rail.point_at(tip_s + (len - tip_s) * (k + 1) as f32 / TIP_SEGS as f32);
                    let d = b - a;
                    let m = Mat4::from_translation(w(a.x, a.y, -0.1))
                        * Mat4::from_rotation_z(d.y.atan2(d.x))
                        * Mat4::from_scale(Vec3::new(d.length() + 0.1, rail_thick * 1.5, rail_thick * 1.5));
                    self.renderer.draw_mesh(&self.rail_seg_mesh, m, hot, 0.2, 1.0);
                }
            }

            // A comet: a blazing head on the trailing end, the tail drawn with the translucents.
            if rail.drift > 0.0 {
                let head = rail.start();
                let m = Mat4::from_translation(w(head.x, head.y, -0.3))
                    * Mat4::from_rotation_z(t * 2.0 + rail.id as f32)
                    * Mat4::from_scale(Vec3::splat(2.6 * grow.clamp(1.0, 2.4)));
                self.renderer
                    .draw_mesh(&self.star_crystal_mesh, m, lerp3(COMET_COL, white, 0.5), 0.1, dim);
            }

            // Star-crystal posts at each end, one in the heart of every loop, and a pulsing
            // golden beacon at the tip of the lip.
            let mut crystals = vec![(rail.start(), false, false), (rail.point_at(lip_s), true, false)];
            crystals.extend(rail.loop_centres().iter().map(|&c| (c, false, false)));
            crystals.push((rail.end(), true, true));
            for (i, (at, gold, is_lip_beacon)) in crystals.into_iter().enumerate() {
                let scale = if is_lip_beacon {
                    (1.25 + 0.22 * lip_pulse) * grow.clamp(1.0, 2.1)
                } else {
                    0.75 * grow.clamp(1.0, 1.9)
                };
                let col = if gold {
                    [RAIL_LIP_GOLD[0] * dim, RAIL_LIP_GOLD[1] * dim, RAIL_LIP_GOLD[2] * dim]
                } else {
                    [tier_col[0] * dim, tier_col[1] * dim, tier_col[2] * dim]
                };
                let spin = t * if is_lip_beacon { 3.0 } else { 1.2 } + i as f32;
                let m = Mat4::from_translation(w(at.x, at.y, -0.22))
                    * Mat4::from_rotation_z(spin)
                    * Mat4::from_scale(Vec3::splat(scale));
                self.renderer.draw_mesh(
                    &self.star_crystal_mesh,
                    m,
                    col,
                    0.1,
                    if is_lip_beacon { 0.98 * dim } else { 0.84 * dim },
                );
            }

            // Dynamic Star Rail lock-on reticle (ONLY during Phase::Heat when snapping is active!).
            if phase == Phase::Heat && motion == MotionState::Air && !rail.ridden {
                let catch_end = (rail.len() - RAIL_CATCH_END_MARGIN).max(0.0);
                let (near_s, near_dist) = rail.nearest(yeti, catch_end);
                let in_range = near_dist <= capture_tol;

                // Ballistic arc preview ~0.75 s ahead for clear advance telegraphing on fast/steep arcs.
                let arc_s = (1..=15).find_map(|step| {
                    let ta = step as f32 * 0.05;
                    let ahead = yeti + vel * ta - Vec2::Y * (0.5 * gravity_at(yeti.y) * ta * ta);
                    rail.capture_at(ahead, capture_tol + 2.0).map(|(s, _)| s)
                });

                let target_s = if in_range {
                    Some(near_s)
                } else if arc_s.is_some() {
                    arc_s
                } else {
                    (near_dist <= look).then_some(near_s)
                };
                if let Some(target) = target_s.map(|s| rail.point_at(s))
                    && (target.x - cam_x).abs() <= half_w + 1.5
                    && target.y <= cam_y + half_h - 1.5 * ret_grow
                    && target.y >= cam_y - half_h + 1.2 * ret_grow
                {
                    let (col, rscale, rot) = if in_range && !blocked {
                        let pulse = 1.0 + 0.12 * (t * 16.0).sin();
                        ([1.0, 0.90, 0.24], 1.35 * ret_grow * pulse, t * 2.5)
                    } else if in_range && blocked {
                        ([1.0, 0.30, 0.28], 1.45 * ret_grow, 0.0)
                    } else {
                        let approach = (near_dist / look).clamp(0.0, 1.0);
                        ([0.62, 0.96, 1.0], (1.12 + 0.52 * approach) * ret_grow, t * 0.8)
                    };
                    let m = Mat4::from_translation(w(target.x, target.y, 0.55))
                        * Mat4::from_rotation_z(rot)
                        * Mat4::from_scale(Vec3::splat(rscale));
                    self.renderer.draw_overlay(&self.reticle_mesh, m, col, 0.95);
                }
            }
        }

        // The yeti and candy-striped surfboard, scaled cleanly with camera zoom.
        let tall = 1.0 + self.squash;
        let wide = 1.0 / tall.max(0.5).sqrt();
        let board_m = Mat4::from_translation(w(yeti.x, yeti.y, 0.0))
            * Mat4::from_rotation_z(heading)
            * Mat4::from_scale(Vec3::splat(grow));
        self.renderer.draw_mesh(&self.board_mesh, board_m, white, 0.6, 0.3);
        let yeti_m = board_m
            * Mat4::from_rotation_z(self.lean * 0.55)
            * Mat4::from_scale(Vec3::new(wide, tall, wide) * YETI_SCALE);
        let glow = 0.42 + 0.3 * self.flash;
        let yeti_tint = if (self.sim.affix_lockout > 0.0 || self.sim.trick_lockout > 0.0) && motion == MotionState::Air
        {
            lerp3(white, [1.0, 0.45, 0.40], 0.35)
        } else {
            lerp3(white, c_col, 0.3 * self.flash)
        };
        self.renderer.draw_mesh(&self.yeti_mesh, yeti_m, yeti_tint, 0.28, glow);

        // Krampus on his rocket sled: hunting, or peeling away after the chase.
        let krampus_at = if self.sim.krampus.hunting && running {
            let fuse = self.sim.krampus.fuse;
            // He bucks and lunges as he closes.
            let lunge = (1.0 - fuse / 3.0).clamp(0.0, 1.0);
            let buck = Vec2::new((t * 9.0).sin() * 0.4, (t * 13.0).sin() * (0.5 + 0.6 * lunge));
            let p = self.sim.krampus.pos + buck;
            Some((p, (yeti - p).to_angle().clamp(-1.2, 1.2), 1.0 + 0.25 * lunge))
        } else {
            self.krampus_exit.map(|(p, v, _)| (p, v.to_angle(), 1.0))
        };
        if let Some((kp, tilt, swell)) = krampus_at
            && (kp.x - cam_x).abs() < half_w + 12.0
            && (kp.y - cam_y).abs() < half_h + 10.0
        {
            let k_scale = 1.5 * grow * swell;
            let m = Mat4::from_translation(w(kp.x, kp.y, 0.6))
                * Mat4::from_rotation_z(tilt)
                * Mat4::from_rotation_x(0.25 * (t * 5.0).sin())
                * Mat4::from_scale(Vec3::splat(k_scale));
            let menace = 0.5 + 0.5 * (t * 10.0).sin();
            self.renderer.draw_mesh(
                &self.krampus_mesh,
                m,
                lerp3(white, [1.0, 0.55, 0.45], 0.4 * menace),
                0.35,
                0.30 + 0.2 * menace,
            );
            // A hot halo so he reads against the night sky.
            let halo = Mat4::from_translation(w(kp.x, kp.y + 0.6 * k_scale, 0.2))
                * Mat4::from_scale(Vec3::splat(3.6 * k_scale));
            self.renderer
                .draw_translucent(&self.ring_mesh, halo, [1.0, 0.25, 0.15], 1.0, 0.35 + 0.3 * menace);
        }

        // Sparks & bubbles.
        for p in &self.sparks {
            let frac = (p.ttl / p.max_ttl).clamp(0.0, 1.0);
            if p.kind == Fx::Bubble {
                let s = p.scale * (0.5 + 0.5 * frac) * grow;
                let m = Mat4::from_translation(p.pos - origin) * Mat4::from_scale(Vec3::splat(s));
                self.renderer.draw_mesh(&self.bubble_mesh, m, p.color, 0.6, 0.7);
            } else {
                let s = p.scale * (0.3 + 0.7 * frac) * grow;
                let rot = Quat::from_euler(glam::EulerRot::YXZ, t * 7.0 + p.spin_phase, t * 5.0 + p.spin_phase, 0.0);
                let m = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, p.pos - origin);
                self.renderer.draw_mesh(&self.spark_mesh, m, p.color, 0.1, 0.85);
            }
        }

        // Drifting snow above water, slow motes below it.
        for mote in &mut self.motes {
            let above = mote.pos.y > 0.0;
            mote.pos.y += if above { -mote.speed } else { mote.speed * 0.25 } * raw_dt;
            mote.pos.x += (t * 0.8 + mote.phase).sin() * 0.4 * raw_dt;
            let (span_x, span_y) = (half_w + 6.0, half_h + 6.0);
            if mote.pos.x - cam_x > span_x {
                mote.pos.x -= 2.0 * span_x;
            } else if mote.pos.x - cam_x < -span_x {
                mote.pos.x += 2.0 * span_x;
            }
            if mote.pos.y - cam_y > span_y {
                mote.pos.y -= 2.0 * span_y;
            } else if mote.pos.y - cam_y < -span_y {
                mote.pos.y += 2.0 * span_y;
            }
            if mote.pos.y.abs() < 0.3 || mote.pos.y > 60.0 {
                continue;
            }
            let (tint, s) = if mote.pos.y > 0.0 {
                ([0.96, 0.98, 1.0], 0.5)
            } else {
                ([0.62, 0.95, 1.0], 0.32)
            };
            let m = Mat4::from_translation(mote.pos - origin) * Mat4::from_scale(Vec3::splat(s * grow));
            self.renderer.draw_mesh(&self.spark_mesh, m, tint, 0.0, 0.8);
        }

        // Swell in front of the yeti.
        if sea_visible {
            let (lo, hi, off) = wave_tiles((-t * 1.6).rem_euclid(scene::WAVE_PERIOD) + 4.0);
            for i in lo..=hi {
                let m = Mat4::from_translation(w(
                    i as f32 * scene::WAVE_PERIOD + off,
                    -0.02 + (t * 1.6 + 1.0).sin() * 0.06,
                    2.4,
                ));
                self.renderer.draw_mesh(&self.wave_front_mesh, m, white, 0.0, 0.9);
            }
        }

        // --- Translucent layers ---

        // Zone floors: a faint glowing line where the air changes.
        for (y, col) in [
            (JET_STREAM.0, JET_COL),
            (JET_STREAM.1, JET_COL),
            (LOW_ORBIT_FLOOR, ORBIT_COL),
            (COMET_BELT_FLOOR, COMET_COL),
            (SOLAR_STORM_FLOOR, STORM_COL),
            (MILKY_WAY_FLOOR, MILKY_COL),
            (NORTH_STAR_FLOOR, STAR_COL),
        ] {
            if (y - cam_y).abs() < half_h + 2.0 {
                let m = Mat4::from_translation(w(cam_x, y, -1.0))
                    * Mat4::from_scale(Vec3::new(2.0 * half_w + 60.0, 0.22 * grow, 1.0));
                self.renderer
                    .draw_translucent(&self.quad_mesh, m, col, 1.0, 0.20 + 0.06 * (t * 1.7 + y).sin());
            }
        }

        // The Jet Stream: long streaks of vapour tearing along the whole band.
        if cam_y + half_h > JET_STREAM.0 && cam_y - half_h < JET_STREAM.1 {
            let period = 70.0;
            let (lo, hi) = (
                ((cam_x - half_w) / period).floor() as i32 - 2,
                ((cam_x + half_w) / period).floor() as i32 + 1,
            );
            for tile in lo..=hi {
                for k in 0..4 {
                    let seed = tile as f32 * 7.13 + k as f32 * 3.71;
                    let y = JET_STREAM.0 + 4.0 + hash01(seed) * (JET_STREAM.1 - JET_STREAM.0 - 8.0);
                    if (y - cam_y).abs() > half_h + 2.0 {
                        continue;
                    }
                    let len = 26.0 + 50.0 * hash01(seed + 1.7);
                    let x =
                        (tile as f32 + (hash01(seed + 5.3) + t * (0.9 + hash01(seed + 9.1))).fract() * 2.0) * period;
                    let m = Mat4::from_translation(w(x, y, -1.5 - k as f32))
                        * Mat4::from_scale(Vec3::new(len, (0.16 + 0.3 * hash01(seed + 2.9)) * grow, 1.0));
                    self.renderer
                        .draw_translucent(&self.quad_mesh, m, JET_COL, 1.0, 0.14 + 0.16 * hash01(seed + 4.2));
                }
            }
        }

        // The Solar Storm: forks of lightning flickering on and off all through the band.
        if cam_y + half_h > SOLAR_STORM_FLOOR && cam_y - half_h < MILKY_WAY_FLOOR {
            let period = 90.0;
            let (lo, hi) = (
                ((cam_x - half_w) / period).floor() as i32 - 1,
                ((cam_x + half_w) / period).floor() as i32 + 1,
            );
            for tile in lo..=hi {
                for k in 0..3 {
                    let seed = tile as f32 * 5.31 + k as f32 * 2.17;
                    // Each fork strikes for a blink, a few times a second.
                    let strike = (t * (1.3 + hash01(seed + 0.9)) + hash01(seed + 3.3) * 9.0).fract();
                    if strike > 0.16 {
                        continue;
                    }
                    let x = (tile as f32 + hash01(seed + 5.3)) * period;
                    let top = SOLAR_STORM_FLOOR + 30.0 + hash01(seed) * (MILKY_WAY_FLOOR - SOLAR_STORM_FLOOR - 40.0);
                    let mut at = Vec2::new(x, top);
                    for j in 0..5 {
                        let fork = seed + j as f32 * 1.9;
                        let step = Vec2::new((hash01(fork) - 0.5) * 16.0, -(5.0 + 7.0 * hash01(fork + 0.4)));
                        let mid = at + step * 0.5;
                        let m = Mat4::from_translation(w(mid.x, mid.y, -2.0))
                            * Mat4::from_rotation_z(step.y.atan2(step.x))
                            * Mat4::from_scale(Vec3::new(step.length(), 0.28 * grow, 1.0));
                        self.renderer.draw_translucent(
                            &self.quad_mesh,
                            m,
                            STORM_COL,
                            1.0,
                            0.75 * (1.0 - strike / 0.16),
                        );
                        at += step;
                    }
                }
            }
        }

        // The Milky Way: soft ribbons of starlight drifting across the band.
        if cam_y + half_h > MILKY_WAY_FLOOR && cam_y - half_h < NORTH_STAR_FLOOR {
            let mid = 0.5 * (MILKY_WAY_FLOOR + NORTH_STAR_FLOOR);
            for k in 0..6 {
                let seed = k as f32 * 4.7;
                let y = mid + (hash01(seed) - 0.5) * 110.0 + (t * 0.3 + seed).sin() * 3.0;
                let thick = (7.0 + 16.0 * hash01(seed + 1.3)) * (1.0 + 0.1 * (t * 0.5 + seed).sin());
                let m = Mat4::from_translation(w(cam_x, y, -6.0 - k as f32))
                    * Mat4::from_rotation_z(0.02 * (hash01(seed + 2.9) - 0.5))
                    * Mat4::from_scale(Vec3::new(2.0 * half_w + 80.0, thick, 1.0));
                self.renderer
                    .draw_translucent(&self.quad_mesh, m, MILKY_COL, 1.0, 0.035 + 0.03 * hash01(seed + 6.1));
            }
        }

        // The North Star: a slow blaze of rays hanging at the top of the sky.
        let star_y = NORTH_STAR_FLOOR + 75.0;
        if (star_y - cam_y).abs() < half_h + 70.0 {
            // So far off that it never drifts: it hangs in the same part of the sky all heat.
            let x = cam_x + 0.45 * half_w;
            let pulse = 1.0 + 0.08 * (t * 1.3).sin();
            for k in 0..4 {
                let (len, thick) = if k % 2 == 0 { (120.0, 1.6) } else { (60.0, 1.0) };
                let m = Mat4::from_translation(w(x, star_y, -20.0))
                    * Mat4::from_rotation_z(k as f32 * std::f32::consts::FRAC_PI_4 + 0.05 * (t * 0.4).sin())
                    * Mat4::from_scale(Vec3::new(len * pulse, thick * pulse, 1.0));
                self.renderer.draw_translucent(&self.quad_mesh, m, STAR_COL, 1.0, 0.5);
            }
            let core = Mat4::from_translation(w(x, star_y, -20.0))
                * Mat4::from_rotation_z(std::f32::consts::FRAC_PI_4)
                * Mat4::from_scale(Vec3::splat(9.0 * pulse));
            self.renderer.draw_translucent(&self.quad_mesh, core, white, 1.0, 0.9);
        }

        // Comet tails: tapering plumes streaming back from each comet's head, hot at the core.
        for rail in self.sim.rails.iter().filter(|r| r.drift > 0.0) {
            let head = rail.start();
            if head.x < cam_x - half_w - 10.0
                || head.x > cam_x + half_w + 140.0
                || (head.y - cam_y).abs() > half_h + 12.0
            {
                continue;
            }
            for (k, (len, thick, alpha)) in [
                (18.0, 2.6, 0.5),
                (40.0, 1.7, 0.4),
                (75.0, 1.0, 0.3),
                (120.0, 0.45, 0.22),
            ]
            .into_iter()
            .enumerate()
            {
                let flick = 0.85 + 0.15 * (t * 9.0 + rail.id as f32 + k as f32 * 2.1).sin();
                let m = Mat4::from_translation(w(head.x - len * 0.5 * flick, head.y, -0.5 - 0.1 * k as f32))
                    * Mat4::from_scale(Vec3::new(len * flick, thick * grow.clamp(1.0, 2.2), 1.0));
                self.renderer.draw_translucent(
                    &self.quad_mesh,
                    m,
                    lerp3(white, COMET_COL, 0.3 + 0.2 * k as f32),
                    1.0,
                    alpha,
                );
            }
        }

        // Speed lines: past cruising pace the sky itself starts streaking by, along the
        // direction of travel, thicker and longer the faster the yeti goes.
        let rush = if running && motion != MotionState::Water {
            smoothstep(50.0, RUSH_SPEED, speed)
        } else {
            0.0
        };
        if rush > 0.01 {
            let dir = vel.normalize_or_zero();
            let side = Vec2::new(-dir.y, dir.x);
            let span = 2.3 * half_w.max(half_h);
            let roll = Mat4::from_rotation_z(dir.y.atan2(dir.x));
            for i in 0..28 {
                let seed = i as f32 * 1.37;
                let phase = (hash01(seed) + self.rush_phase * (0.7 + 0.9 * hash01(seed + 3.1)) / span).fract();
                let at =
                    Vec2::new(cam_x, cam_y) + dir * ((0.5 - phase) * span) + side * ((hash01(seed + 6.7) - 0.5) * span);
                // Keep a clear pocket around the yeti so the lines frame it instead of hiding it.
                if (at - yeti).length() < 2.5 * grow {
                    continue;
                }
                let len = (5.0 + 0.16 * speed) * (0.6 + 0.8 * hash01(seed + 8.3)) * grow.min(3.0) * 0.6;
                let m = Mat4::from_translation(w(at.x, at.y, 1.2))
                    * roll
                    * Mat4::from_scale(Vec3::new(len, 0.07 * grow, 1.0));
                self.renderer.draw_translucent(
                    &self.quad_mesh,
                    m,
                    [0.86, 0.96, 1.0],
                    1.0,
                    rush * (0.10 + 0.22 * hash01(seed + 2.2)),
                );
            }
        }

        // Northern lights around Landmark 1 (55 m).
        let aurora_y = LANDMARKS[1].0 - 8.0;
        if cam_y + view_h > aurora_y - 12.0 && cam_y - view_h < aurora_y + 80.0 {
            let parallax = 0.8;
            let base = (cam_x * (1.0 - parallax) / scene::AURORA_PERIOD).floor();
            for n in -1..=1 {
                let x = cam_x * parallax + (base + n as f32) * scene::AURORA_PERIOD;
                self.renderer.draw_translucent(
                    &self.aurora_mesh,
                    Mat4::from_translation(w(x, aurora_y + (t * 0.7).sin() * 1.5, 0.0)),
                    white,
                    0.96,
                    0.12 + 0.03 * (t * 1.4).sin(),
                );
            }
        }

        // Shafts of moonlight slanting down through shallow water.
        if cam_y - half_h < -1.0 && cam_y + half_h > -34.0 {
            let period = 9.0;
            let par = 0.7;
            let base = (cam_x * (1.0 - par) / period).floor();
            let n = (half_w / period).ceil() as i32 + 2;
            for i in -n..=n {
                let k = base + i as f32;
                let x = cam_x * par + k * period + (k * 12.9898).sin() * 3.0;
                let width = 0.8 + ((k * 7.31).sin() * 0.5 + 0.5) * 1.6;
                let m = Mat4::from_translation(w(x, -15.0, -2.0))
                    * Mat4::from_rotation_z(0.22)
                    * Mat4::from_scale(Vec3::new(width, 31.0, 1.0));
                let a = 0.035 + 0.02 * (t * 0.8 + k).sin();
                self.renderer
                    .draw_translucent(&self.quad_mesh, m, [0.55, 0.95, 1.0], 1.0, a);
            }
        }

        // Translucent polar sea overlay.
        if cam_y - half_h < 0.5 {
            let m = Mat4::from_translation(w(cam_x, -400.0, 3.0))
                * Mat4::from_scale(Vec3::new(2.0 * half_w + 60.0, 800.0, 1.0));
            self.renderer
                .draw_translucent(&self.quad_mesh, m, [0.10, 0.46, 0.66], 0.9, 0.26);
        }

        // Surface ripples.
        for r in &self.ripples {
            let age = 1.0 - r.ttl / 0.7;
            let s = r.size * (0.4 + 1.6 * age);
            let m = Mat4::from_translation(w(r.pos.x, 0.05, 2.6)) * Mat4::from_scale(Vec3::new(s, s * 0.22, 1.0));
            self.renderer
                .draw_translucent(&self.ring_mesh, m, [0.95, 1.0, 1.0], 1.0, 0.7 * (1.0 - age));
        }

        // Water Skim approach ring on y = 0 during descent (ONLY during Phase::Heat!).
        if phase == Phase::Heat
            && motion == MotionState::Air
            && vel.y < -0.5
            && self.sim.arc_apex >= 3.5
            && yeti.y > 0.1
        {
            let tts = self.sim.time_to_splash();
            if tts <= 0.85 || yeti.y <= 24.0 {
                let sx = yeti.x + vel.x * tts;
                let can_skim = self.sim.can_snap_skim_now();
                let in_zone = tts <= SKIM_TIME_WINDOW || yeti.y <= self.sim.skim_capture_height();
                let (col, alpha, scale) = if can_skim {
                    let pulse = 1.0 + 0.16 * (t * 18.0).sin();
                    (
                        lerp3([0.35, 1.0, 0.92], RAIL_LIP_GOLD, 0.5 + 0.5 * (t * 14.0).sin()),
                        0.95,
                        2.6 * ret_grow * pulse,
                    )
                } else if in_zone && blocked {
                    ([1.0, 0.30, 0.26], 0.85, 2.4 * ret_grow)
                } else {
                    let closeness = 1.0 - (tts / 0.85).min(yeti.y / 24.0).clamp(0.0, 1.0);
                    (
                        [0.55, 0.94, 1.0],
                        0.35 + 0.42 * closeness,
                        (3.2 - 1.0 * closeness) * ret_grow,
                    )
                };
                let m =
                    Mat4::from_translation(w(sx, 0.10, 2.7)) * Mat4::from_scale(Vec3::new(scale, scale * 0.28, 1.0));
                self.renderer.draw_translucent(&self.ring_mesh, m, col, 1.0, alpha);
                if can_skim {
                    let rm = Mat4::from_translation(w(sx, 0.65, 2.75)) * Mat4::from_scale(Vec3::splat(1.25 * ret_grow));
                    self.renderer.draw_overlay(&self.reticle_mesh, rm, col, 0.9);
                }
            }
        }

        // Active Water Skim shifting ring under the board: Cyan -> Pulsing Gold Crest -> Flashing Red Danger!
        if running && motion == MotionState::Skim {
            let st = self.sim.skim_time;
            let max_t = self.sim.max_skim_time();
            let (col, pulse_scale, alpha) = if st >= max_t - 0.16 {
                let flash = if (t * 28.0).sin() > 0.0 { 1.0 } else { 0.4 };
                ([1.0, 0.24, 0.22], 2.9 + 0.4 * flash, 0.95)
            } else if st >= SKIM_CREST_START && st <= SKIM_CREST_END.min(max_t) {
                let p = 0.5 + 0.5 * (t * 18.0).sin();
                (RAIL_LIP_GOLD, 2.6 + 0.5 * p, 0.95)
            } else {
                ([0.32, 0.96, 1.0], 2.3, 0.78)
            };
            let m = Mat4::from_translation(w(yeti.x, 0.12, 2.7))
                * Mat4::from_scale(Vec3::new(pulse_scale * grow, pulse_scale * 0.30 * grow, 1.0));
            self.renderer.draw_translucent(&self.ring_mesh, m, col, 1.0, alpha);
        }

        // Yeti air halos: Spin & Stick timing ring (Cyan -> Gold + Reticle -> Danger),
        // Apex Zenith halo, Affix Stance reticle, and Lockout warning ring.
        if running && motion == MotionState::Air {
            if self.sim.flipping {
                let danger = self.sim.time_to_splash() < 0.44 || self.sim.spin_turns() >= MAX_TRICK_SPINS as f32 + 0.08;
                if let Some((_spins, perfect)) = self.sim.trick_stick_zone() {
                    // Gold Stick window! Crisp pulsing ring + 4-corner stick reticle.
                    let pulse = 1.0 + 0.14 * (t * 22.0).sin();
                    let col = if danger && (t * 26.0).sin() > 0.0 {
                        [1.0, 0.36, 0.26]
                    } else {
                        RAIL_LIP_GOLD
                    };
                    let ring_s = (if perfect { 2.35 } else { 2.15 }) * grow * pulse;
                    let rm = Mat4::from_translation(w(yeti.x, yeti.y, 0.35)) * Mat4::from_scale(Vec3::splat(ring_s));
                    self.renderer
                        .draw_translucent(&self.ring_mesh, rm, col, 1.0, if perfect { 0.95 } else { 0.80 });
                    let ret_s = (if perfect { 1.65 } else { 1.48 }) * ret_grow * pulse;
                    let m = Mat4::from_translation(w(yeti.x, yeti.y, 0.50))
                        * Mat4::from_rotation_z(heading)
                        * Mat4::from_scale(Vec3::splat(ret_s));
                    self.renderer.draw_overlay(&self.reticle_mesh, m, col, 0.95);
                } else {
                    // Building spin: contracting cyan ring tightening toward the Gold Stick beat!
                    let frac = self.sim.spin_turns().fract();
                    let progress = (frac / (1.0 - STICK_EARLY_TOL)).clamp(0.0, 1.0);
                    let ring_s = (3.15 - 1.25 * progress) * grow;
                    let col = if danger { [1.0, 0.32, 0.26] } else { [0.42, 0.96, 1.0] };
                    let rm = Mat4::from_translation(w(yeti.x, yeti.y, 0.32))
                        * Mat4::from_rotation_z(heading)
                        * Mat4::from_scale(Vec3::splat(ring_s));
                    self.renderer
                        .draw_translucent(&self.ring_mesh, rm, col, 1.0, 0.40 + 0.32 * progress);
                }
            } else if self.sim.reaching() {
                let s = 1.75 * ret_grow;
                let m = Mat4::from_translation(w(yeti.x, yeti.y, 0.35))
                    * Mat4::from_rotation_z(t * 5.0)
                    * Mat4::from_scale(Vec3::splat(s));
                self.renderer
                    .draw_overlay(&self.reticle_mesh, m, [0.55, 1.0, 0.92], 0.9);
            } else if self.sim.affix_lockout > 0.0 || self.sim.trick_lockout > 0.0 {
                let lock = self.sim.affix_lockout.max(self.sim.trick_lockout);
                let s = 2.2 * grow;
                let m = Mat4::from_translation(w(yeti.x, yeti.y, 0.35)) * Mat4::from_scale(Vec3::splat(s));
                self.renderer.draw_translucent(
                    &self.ring_mesh,
                    m,
                    [1.0, 0.32, 0.28],
                    1.0,
                    0.48 * (lock / 0.55).clamp(0.2, 1.0),
                );
            } else if self.sim.trick_poise > 0.0 || self.flash > 0.05 {
                let s = (2.3 + 0.5 * self.flash) * grow;
                let m = Mat4::from_translation(w(yeti.x, yeti.y, 0.3))
                    * Mat4::from_rotation_z(heading)
                    * Mat4::from_scale(Vec3::splat(s));
                let a = if self.sim.trick_poise > 0.0 {
                    0.46
                } else {
                    0.5 * self.flash
                };
                self.renderer.draw_translucent(&self.ring_mesh, m, c_col, 1.0, a);
            }
        }

        view_proj
    }
}

const YETI_SCALE: f32 = 1.4;
const GRAVITY_FX: f32 = 16.0;

fn load_u32(window: &Window, key: &str) -> Option<u32> {
    let storage = window.local_storage().ok()??;
    storage.get_item(key).ok()??.parse::<u32>().ok()
}

fn save_u32(window: &Window, key: &str, val: u32) {
    if let Ok(Some(storage)) = window.local_storage() {
        let _ = storage.set_item(key, &val.to_string());
    }
}

pub fn run() -> Result<(), String> {
    let window = web_sys::window().ok_or_else(|| "no global window".to_string())?;
    let document = window.document().ok_or_else(|| "window has no document".to_string())?;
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

    // One button: a finger or the mouse held anywhere on the canvas or on the thumb pad...
    let tap_targets: [(&str, web_sys::EventTarget); 2] = [
        ("canvas", canvas.clone().into()),
        (
            "surf-pad",
            document.get_element_by_id("surf-pad").ok_or("surf-pad missing")?.into(),
        ),
    ];
    for (name, target) in tap_targets {
        let st = Rc::clone(&state);
        let now_ms = now_ms.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            ev.prevent_default();
            ev.stop_propagation();
            if ev.button() == 0 {
                st.borrow_mut()
                    .button_down(format!("pointer:{}", ev.pointer_id()), now_ms());
            }
        });
        target
            .add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("{name} pointerdown bind failed: {e:?}"))?;
        cb.forget();
    }
    // ...until it comes up again, wherever on the page that happens.
    for kind in ["pointerup", "pointercancel"] {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            st.borrow_mut().button_up(&format!("pointer:{}", ev.pointer_id()));
        });
        window
            .add_event_listener_with_callback(kind, cb.as_ref().unchecked_ref())
            .map_err(|e| format!("{kind} bind failed: {e:?}"))?;
        cb.forget();
    }
    {
        // A key or finger that comes up while the window is elsewhere is never heard from.
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
            st.borrow_mut().all_buttons_up();
        });
        window
            .add_event_listener_with_callback("blur", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("blur bind failed: {e:?}"))?;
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
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
            st.borrow_mut().on_key_up(&ev);
        });
        window
            .add_event_listener_with_callback("keyup", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("keyup bind failed: {e:?}"))?;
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
