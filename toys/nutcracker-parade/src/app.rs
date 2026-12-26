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
    AFTERMATH_GUARD, GIFTS, MARCH_TIME, Phase, Pick, Run, RunEvent, SHELF, START_HEARTS, SlotAction, WaveReport,
    wave_title,
};
use crate::scene::{self, CHEST_X, FIRE_X, SHELF_Y, SHELF_Z, mouse_x, shelf_x, toy_x};
use crate::units::{LINE_CAP, MAX_COPIES, Member, Mouse, MouseKind, Toy, ToyKind, Trinket};

const WHITE: [f32; 3] = [1.0, 1.0, 1.0];
const CONFETTI: [[f32; 3]; 5] = [
    [1.0, 0.24, 0.30],
    [1.0, 0.82, 0.22],
    [0.20, 0.92, 0.54],
    [0.42, 0.86, 1.0],
    [1.0, 0.98, 0.92],
];
const GOLD_SPARKS: [[f32; 3]; 2] = [[1.0, 0.84, 0.30], [1.0, 0.96, 0.72]];
const HEAL_SPARKS: [[f32; 3]; 2] = [[0.38, 1.0, 0.60], [0.80, 1.0, 0.88]];
const FLUFF: [[f32; 3]; 2] = [[0.72, 0.70, 0.75], [0.92, 0.90, 0.94]];
const SMOKE: [[f32; 3]; 2] = [[0.38, 0.36, 0.40], [0.65, 0.62, 0.66]];
const EMBER_SPARKS: [[f32; 3]; 2] = [[1.0, 0.56, 0.14], [1.0, 0.86, 0.34]];
const FLOOR_Y: f32 = 0.03;
const FOV_WIDE: f32 = 0.74;
/// Tall screens look down the parade through a longer lens, so the far mice stay readable.
const FOV_TALL: f32 = 0.50;
/// How far back the mice loiter while the player is still planning.
const AT_EASE: f32 = 1.25;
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

/// Expanding translucent floor shockwave ring on heavy blows, booms, clinks, and merges.
struct Shockwave {
    pos: Vec3,
    color: [f32; 3],
    age: f32,
    dur: f32,
    r0: f32,
    r1: f32,
}

/// Luminous curved blade/whip crescent flash on melee attacks, lashes, and Mouse King sweeps.
struct SlashFx {
    pos: Vec3,
    color: [f32; 3],
    dir: f32,
    scale: f32,
    age: f32,
    dur: f32,
    tilt: f32,
}

/// Glowing parabolic magic orb flying from a trickster to the unit it buffs or mends.
struct BeamFx {
    from: Vec3,
    to: Vec3,
    color: [f32; 3],
    age: f32,
    dur: f32,
    arc: f32,
}

/// Ambient floating dust motes and warm hearth embers drifting softly across the parlor.
struct Mote {
    pos: Vec3,
    vel: Vec3,
    color: [f32; 3],
    scale: f32,
    phase: f32,
    ember: bool,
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
    /// Seconds since it last swung / recoiled / did its trick / twirled (large = idle).
    lunge: f32,
    recoil: f32,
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

/// Something on screen that answers a hover or tap.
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
    window_panes: GpuMesh,
    toys: Vec<GpuMesh>,
    mice: Vec<GpuMesh>,
    trinkets: Vec<GpuMesh>,
    halo: GpuMesh,
    ring: GpuMesh,
    shock_ring: GpuMesh,
    disc: GpuMesh,
    arrow: GpuMesh,
    bulb: GpuMesh,
    flame: GpuMesh,
    slash: GpuMesh,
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
        Vec3::new(
            -self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.cos() * self.pitch.cos(),
        )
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
        Self {
            pos,
            yaw: 0.0,
            scale: 1.0,
            lean: 0.0,
            squash: 1.0,
            tint: WHITE,
            emissive: 0.06,
        }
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
    flame_spots: Vec<(Vec3, f32, bool)>,

    run: Run,
    runs: u64,
    best_score: u32,
    best_wave: u32,
    new_best: bool,
    timestep: FixedTimestep,
    last_tap_ms: f64,
    last_time_ms: Option<f64>,
    time: f32,
    /// Micro hit-stop freeze timer for juicy heavy impacts.
    hitstop: f32,
    /// `?demo` in the URL lets the autopilot play: handy for previews.
    demo: bool,
    /// Started from `?wave=N`: a bot built this line, so nothing counts toward the saved bests.
    preview: bool,
    demo_wait: f32,
    demo_rng: Rng,
    /// A mouse the player tapped to read about.
    inspect: Option<usize>,
    /// Whatever figure the pointer is currently hovering over.
    hovered: Option<Target>,
    cursor_pointer: bool,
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
    shockwaves: Vec<Shockwave>,
    slashes: Vec<SlashFx>,
    beams: Vec<BeamFx>,
    motes: Vec<Mote>,
    popups: Vec<Popup>,
    hotspots: Vec<Hotspot>,
    fx_rng: Rng,
    /// Source unit of the most recent battle trick (so buff beams arc from trickster to target).
    last_trick_unit: Option<u32>,
    /// Live callout ticker for the battle header banner: (actor_name, trick_name, is_toy, ttl).
    callout: Option<(String, &'static str, bool, f32)>,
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

/// Anticipation pull-back (negative) followed by explosive forward snap (positive).
fn lunge_curve(u: f32) -> f32 {
    if !(0.0..1.0).contains(&u) {
        return 0.0;
    }
    if u < 0.22 {
        -0.28 * (u / 0.22 * PI).sin()
    } else {
        let f = (u - 0.22) / 0.78;
        (f * PI).sin().powf(0.75)
    }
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

fn rgb_hex(c: [f32; 3]) -> String {
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", ch(c[0]), ch(c[1]), ch(c[2]))
}

fn toy_label(toy: Toy) -> String {
    if toy.copies >= MAX_COPIES {
        format!(
            "{} <span class=\"parade-stars\">★★★</span> <span class=\"parade-gilded\">MAX</span>",
            toy.kind.name()
        )
    } else {
        format!(
            "{} <span class=\"parade-stars\">{}</span>",
            toy.kind.name(),
            stars(toy.star())
        )
    }
}

/// A name short enough to sit cleanly in a ground/shelf nameplate.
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
        ToyKind::Gingerbread => "Cookie",
    }
}

fn short_mouse(kind: MouseKind) -> &'static str {
    match kind {
        MouseKind::Mouse => "Trooper",
        MouseKind::Pip => "Pip",
        MouseKind::Shield => "Guard",
        MouseKind::Slinger => "Slinger",
        MouseKind::Brute => "Rat",
        MouseKind::Bomber => "Bomber",
        MouseKind::King => "King",
    }
}

fn stats_inline(atk: i32, hp: i32) -> String {
    format!("<span class=\"pt-atk\">⚔{atk}</span><span class=\"pt-hp\">♥{hp}</span>")
}

/// Structured split stat-pill HTML with optional HP bar, stars, trinket badge, or sub-label.
fn unit_badge_html(
    atk: i32,
    hp: i32,
    hp_max: Option<i32>,
    atk_buffed: bool,
    hp_buffed: bool,
    star: u8,
    trinket: Option<Trinket>,
    sub: &str,
) -> String {
    let atk_cls = if atk_buffed { "pt-atk is-buffed" } else { "pt-atk" };
    let hp_cls = if hp_max.is_some_and(|m| m > 0 && hp * 3 <= m) {
        "pt-hp is-low"
    } else if hp_buffed {
        "pt-hp is-buffed"
    } else {
        "pt-hp"
    };
    let mut out = format!(
        "<div class=\"pt-row\"><span class=\"{atk_cls}\">⚔{atk}</span><span class=\"{hp_cls}\">♥{hp}</span></div>"
    );
    if let Some(max_hp) = hp_max {
        let pct = if max_hp > 0 {
            ((hp.max(0) as f32 / max_hp as f32) * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        let fill_cls = if pct <= 35.0 {
            " is-low"
        } else if hp_buffed {
            " is-buffed"
        } else {
            ""
        };
        out.push_str(&format!(
            "<div class=\"pt-bar\"><i class=\"{fill_cls}\" style=\"width:{pct:.0}%\"></i></div>"
        ));
    }
    let has_stars = star >= 2;
    if has_stars || trinket.is_some() || !sub.is_empty() {
        out.push_str("<div class=\"pt-sub\">");
        if has_stars {
            out.push_str(&format!("<span class=\"pt-stars\">{}</span>", stars(star)));
        }
        if let Some(t) = trinket {
            out.push_str(&format!(
                "<span class=\"pt-trinket\" style=\"--tc:{}\">{}</span>",
                rgb_hex(t.color()),
                t.short()
            ));
        } else if !sub.is_empty() {
            out.push_str(&format!("<span class=\"pt-note\">{sub}</span>"));
        }
        out.push_str("</div>");
    }
    out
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
    let tail = query
        .split('&')
        .find_map(|pair| pair.strip_prefix(&format!("{key}=")))?;
    let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// World position of a trinket's place on the shelf (spread cleanly across slots 0, 2, 4).
fn gift_x(slot: usize) -> f32 {
    shelf_x((slot * 2).min(SHELF - 1))
}

fn init_motes(rng: &mut Rng) -> Vec<Mote> {
    let mut motes = Vec::with_capacity(28);
    // 14 warm hearth embers rising near the fireplace
    for _ in 0..14 {
        motes.push(Mote {
            pos: Vec3::new(
                FIRE_X + rng.range_f32(-0.65, 0.65),
                rng.range_f32(0.3, 2.2),
                scene::WALL_Z + rng.range_f32(0.5, 1.1),
            ),
            vel: Vec3::new(
                rng.range_f32(-0.12, 0.12),
                rng.range_f32(0.35, 0.85),
                rng.range_f32(0.05, 0.25),
            ),
            color: if rng.next_f32() < 0.5 {
                EMBER_SPARKS[0]
            } else {
                EMBER_SPARKS[1]
            },
            scale: rng.range_f32(0.28, 0.52),
            phase: rng.range_f32(0.0, TAU),
            ember: true,
        });
    }
    // 14 soft golden holiday dust motes drifting across the parlor
    for _ in 0..14 {
        motes.push(Mote {
            pos: Vec3::new(
                rng.range_f32(-7.0, 8.0),
                rng.range_f32(0.4, 4.4),
                rng.range_f32(-3.2, 1.8),
            ),
            vel: Vec3::new(
                rng.range_f32(-0.08, 0.08),
                rng.range_f32(0.06, 0.18),
                rng.range_f32(-0.04, 0.04),
            ),
            color: [1.0, 0.90, 0.62],
            scale: rng.range_f32(0.22, 0.42),
            phase: rng.range_f32(0.0, TAU),
            ember: false,
        });
    }
    motes
}

impl AppState {
    fn new(window: Window, canvas: HtmlCanvasElement) -> Result<Self, String> {
        let document = window.document().ok_or_else(|| "window has no document".to_string())?;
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
        let mut trinkets = Vec::new();
        for t in Trinket::ALL {
            trinkets.push(up(scene::build_trinket(t))?);
        }
        let meshes = Meshes {
            room: up(scene::build_room())?,
            window_panes: up(scene::build_window_panes())?,
            toys,
            mice,
            trinkets,
            halo: up(scene::build_halo())?,
            ring: up(scene::build_ring(0.80))?,
            shock_ring: up(scene::build_ring(0.58))?,
            disc: up(scene::build_disc())?,
            arrow: up(scene::build_arrow())?,
            bulb: up(scene::build_bulb())?,
            flame: up(scene::build_flame())?,
            slash: up(scene::build_slash())?,
            ball: up(scene::build_ball())?,
            cheese: up(scene::build_cheese())?,
            spark: up(scene::build_spark())?,
            star: up(scene::build_star())?,
            heart: up(scene::build_heart())?,
        };

        let mut run = Run::new(seed);
        let mut demo_rng = Rng::new(seed ^ 0xABCD);
        if start_wave > 1 {
            let mut guard = 0;
            while (run.wave < start_wave || run.phase != Phase::Recruit) && guard < 5_000 {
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

        let mut fx_rng = Rng::new(2026_1225);
        let motes = init_motes(&mut fx_rng);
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
            flame_spots: scene::flame_spots(),
            run,
            runs: 0,
            best_score,
            best_wave,
            new_best: false,
            timestep: FixedTimestep::new(1.0 / 120.0),
            last_tap_ms: -1000.0,
            last_time_ms: None,
            time: 0.0,
            hitstop: 0.0,
            demo,
            preview: start_wave > 1,
            demo_wait: 0.0,
            demo_rng,
            inspect: None,
            hovered: None,
            cursor_pointer: false,
            seen_phase: std::mem::discriminant(&Phase::Title),
            phase_since_ms: -1000.0,
            skip_armed: false,
            cam: Camera {
                yaw: 0.0,
                pitch: 0.36,
                dist: 14.0,
                target: Vec3::new(0.0, 1.3, -0.6),
                fov: FOV_WIDE,
            },
            cam_ready: false,
            cam_right: Vec3::X,
            cam_up: Vec3::Y,
            cam_fwd: Vec3::Z,
            cam_shake: 0.0,
            tall: 0.0,
            viz: Vec::new(),
            ghosts: Vec::new(),
            shots: Vec::new(),
            sparks: Vec::with_capacity(340),
            shockwaves: Vec::new(),
            slashes: Vec::new(),
            beams: Vec::new(),
            motes,
            popups: Vec::new(),
            hotspots: Vec::new(),
            fx_rng,
            last_trick_unit: None,
            callout: None,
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
        self.hovered = None;
        self.viz.clear();
        self.ghosts.clear();
        self.shots.clear();
        self.sparks.clear();
        self.shockwaves.clear();
        self.slashes.clear();
        self.beams.clear();
        self.popups.clear();
        self.last_trick_unit = None;
        self.callout = None;
        self.cam_shake = 0.0;
        self.hitstop = 0.0;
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
            Style::Melee => {
                self.noise(1400.0 * jitter, 2.4, 0.0, 0.06, 0.11);
                self.note(0, 290.0 * jitter, 150.0, 0.0, 0.06, 0.08);
            }
            Style::Lash => {
                self.noise(3400.0 * jitter, 3.2, 0.0, 0.09, 0.12);
                self.note(1, 980.0, 1560.0, 0.01, 0.08, 0.06);
            }
            Style::Shot => {
                self.noise(2700.0, 3.2, 0.0, 0.045, 0.13);
                self.note(3, 260.0, 105.0, 0.0, 0.06, 0.055);
            }
            Style::Shell | Style::Boom => {
                self.note(0, 160.0, 36.0, 0.0, 0.30, 0.24);
                self.noise(400.0, 0.85, 0.0, 0.28, 0.18);
                self.noise(2200.0, 2.5, 0.04, 0.14, 0.06);
            }
            Style::Cheese => {
                self.note(0, 520.0 * jitter, 220.0, 0.0, 0.10, 0.08);
                self.noise(520.0, 1.0, 0.05, 0.08, 0.07);
            }
            Style::Sweep => {
                self.noise(860.0, 0.75, 0.0, 0.22, 0.18);
                self.note(2, 145.0, 62.0, 0.03, 0.20, 0.10);
            }
        }
    }

    fn sfx_trick(&mut self, kind: Option<UnitKind>, side: Side) {
        match kind {
            Some(UnitKind::Toy(ToyKind::Drummer)) => {
                // Crisp 4-stroke snare drum roll
                for i in 0..4 {
                    let d = i as f64 * 0.042;
                    let f = if i == 3 { 2400.0 } else { 1750.0 + i as f32 * 140.0 };
                    self.noise(f, 2.8, d, 0.04, if i == 3 { 0.12 } else { 0.075 });
                    self.note(0, 195.0, 120.0, d, 0.045, 0.06);
                }
            }
            Some(UnitKind::Toy(ToyKind::Ballerina)) => {
                // Delicate music-box arpeggio
                for (i, f) in [1318.5_f32, 1661.2, 1975.5, 2637.0].into_iter().enumerate() {
                    self.note(0, f, f, i as f64 * 0.045, 0.14, 0.055);
                }
            }
            Some(UnitKind::Toy(ToyKind::Jack)) => {
                // Springy BOING!
                self.note(1, 220.0, 740.0, 0.0, 0.10, 0.11);
                self.note(1, 740.0, 460.0, 0.09, 0.12, 0.08);
            }
            Some(UnitKind::Toy(ToyKind::Angel)) => {
                // Celestial harp shimmer
                for (i, f) in [659.25_f32, 830.6, 987.77, 1318.5].into_iter().enumerate() {
                    self.note(0, f, f * 1.01, i as f64 * 0.04, 0.22, 0.055);
                }
            }
            Some(UnitKind::Toy(ToyKind::Robot)) => {
                // Mechanical wind-up ratchet + power-up
                for i in 0..3 {
                    self.noise(3200.0, 4.5, i as f64 * 0.038, 0.025, 0.07);
                }
                self.note(2, 340.0, 760.0, 0.06, 0.14, 0.055);
            }
            Some(UnitKind::Toy(ToyKind::Nutcracker)) => {
                // Woody jaw CRACK + heroic fifth
                self.noise(1900.0, 3.0, 0.0, 0.045, 0.13);
                self.note(1, 523.25, 523.25, 0.02, 0.09, 0.08);
                self.note(1, 783.99, 783.99, 0.07, 0.13, 0.08);
            }
            Some(UnitKind::Toy(ToyKind::Horse)) => {
                // Galloping wood clops + bright chime
                self.note(0, 260.0, 140.0, 0.0, 0.04, 0.09);
                self.note(0, 310.0, 170.0, 0.055, 0.04, 0.09);
                self.note(1, 880.0, 1174.7, 0.09, 0.12, 0.07);
            }
            Some(UnitKind::Toy(ToyKind::Teddy)) => {
                // Warm cozy major-third hug chord
                self.note(0, 440.0, 440.0, 0.0, 0.14, 0.07);
                self.note(0, 554.37, 554.37, 0.04, 0.15, 0.06);
            }
            Some(UnitKind::Toy(ToyKind::Doll)) => {
                // Hollow wooden pop!
                self.note(0, 340.0, 780.0, 0.0, 0.085, 0.10);
            }
            Some(UnitKind::Mouse(MouseKind::King)) => {
                // Ominous royal brass fanfare
                self.note(2, 196.0, 196.0, 0.0, 0.12, 0.08);
                self.note(2, 233.08, 220.0, 0.10, 0.22, 0.09);
            }
            _ => match side {
                Side::Toys => {
                    self.note(1, 783.99, 783.99, 0.0, 0.08, 0.07);
                    self.note(1, 1046.5, 1046.5, 0.06, 0.12, 0.06);
                }
                Side::Mice => self.sfx_squeak(true),
            },
        }
    }

    fn sfx_squeak(&mut self, big: bool) {
        let f = if big {
            620.0
        } else {
            self.fx_rng.range_f32(1500.0, 2100.0)
        };
        self.note(1, f, f * 1.5, 0.0, 0.07, 0.07);
        self.note(1, f * 1.4, f * 0.8, 0.06, 0.10, 0.06);
    }

    // --- Effects ----------------------------------------------------------------------------

    fn spawn_sparks(
        &mut self,
        origin: Vec3,
        count: usize,
        palette: &[[f32; 3]],
        speed: f32,
        up_bias: f32,
        gravity: f32,
    ) {
        for i in 0..count {
            if self.sparks.len() >= 340 {
                self.sparks.remove(0);
            }
            let ang = self.fx_rng.range_f32(0.0, TAU);
            let spd = self.fx_rng.range_f32(0.35, 1.0) * speed;
            let life = self.fx_rng.range_f32(0.42, 0.95);
            self.sparks.push(Spark {
                pos: origin,
                vel: Vec3::new(
                    ang.cos() * spd,
                    self.fx_rng.range_f32(0.2, 1.0) * spd + up_bias,
                    ang.sin() * spd,
                ),
                color: palette[i % palette.len()],
                scale: self.fx_rng.range_f32(0.6, 1.45),
                ttl: life,
                max_ttl: life,
                gravity,
                spin_phase: self.fx_rng.range_f32(0.0, TAU),
            });
        }
    }

    fn spawn_shockwave(&mut self, pos: Vec3, color: [f32; 3], r0: f32, r1: f32, dur: f32) {
        if self.shockwaves.len() >= 16 {
            self.shockwaves.remove(0);
        }
        self.shockwaves.push(Shockwave {
            pos: Vec3::new(pos.x, FLOOR_Y + 0.03, pos.z),
            color,
            age: 0.0,
            dur,
            r0,
            r1,
        });
    }

    fn spawn_slash(&mut self, pos: Vec3, color: [f32; 3], dir: f32, scale: f32, dur: f32) {
        if self.slashes.len() >= 12 {
            self.slashes.remove(0);
        }
        let tilt = self.fx_rng.range_f32(-0.32, 0.32);
        self.slashes.push(SlashFx {
            pos,
            color,
            dir,
            scale,
            age: 0.0,
            dur,
            tilt,
        });
    }

    fn spawn_beam(&mut self, from: Vec3, to: Vec3, color: [f32; 3], dur: f32) {
        if self.beams.len() >= 16 {
            self.beams.remove(0);
        }
        let dist = (to - from).length();
        self.beams.push(BeamFx {
            from,
            to,
            color,
            age: 0.0,
            dur,
            arc: (0.45 + dist * 0.22).min(1.6),
        });
    }

    fn push_popup(&mut self, pos: Vec3, html: String, class: &'static str, ttl: f32) {
        if self.popups.len() >= 18 {
            self.popups.remove(0);
        }
        let ttl = if self.run.fast { ttl * 0.6 } else { ttl };
        self.popups.push(Popup {
            pos,
            html,
            class,
            ttl,
            max_ttl: ttl,
        });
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

    fn hit_hotspot(&self, x: f32, y: f32) -> Option<Target> {
        self.hotspots
            .iter()
            .map(|h| (((h.x - x).powi(2) + (h.y - y).powi(2)).sqrt() / h.radius, h.target))
            .filter(|(d, _)| *d <= 1.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, t)| t)
    }

    fn on_pointer_move(&mut self, x: f32, y: f32) {
        let hit = if self.run.planning() {
            self.hit_hotspot(x, y)
        } else {
            None
        };
        self.hovered = hit;
        let want_pointer = hit.is_some()
            || matches!(
                self.run.phase,
                Phase::Title | Phase::Aftermath { .. } | Phase::GameOver { .. }
            );
        if want_pointer != self.cursor_pointer {
            self.cursor_pointer = want_pointer;
            self.canvas.set_class_name(if want_pointer { "is-hover" } else { "" });
        }
    }

    fn on_pointer_leave(&mut self) {
        self.hovered = None;
        if self.cursor_pointer {
            self.cursor_pointer = false;
            self.canvas.set_class_name("");
        }
    }

    /// The big button (also Space / Enter).
    fn press_go(&mut self, now_ms: f64) {
        if now_ms - self.last_tap_ms < 40.0 {
            return;
        }
        self.last_tap_ms = now_ms;
        self.audio.unlock();
        if now_ms - self.phase_since_ms < 550.0 {
            return;
        }
        if let Phase::GameOver { t } = self.run.phase {
            if t > 1.2 {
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
            return;
        }
        if !self.run.planning() {
            return self.press_go(now_ms);
        }
        if now_ms - self.last_tap_ms < 40.0 {
            return;
        }
        self.last_tap_ms = now_ms;
        self.audio.unlock();
        let hit = self.hit_hotspot(x, y);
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
        self.shockwaves.clear();
        self.slashes.clear();
        self.beams.clear();
        self.last_trick_unit = None;
        self.callout = None;
        let Some(battle) = &self.run.battle else { return };
        for side in [Side::Toys, Side::Mice] {
            for (i, u) in battle.line(side).iter().enumerate() {
                self.viz.push(Viz {
                    id: u.id,
                    side,
                    kind: u.kind,
                    x: Self::slot_x(side, i),
                    lunge: 9.0,
                    recoil: 9.0,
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
                    self.shockwaves.clear();
                    self.slashes.clear();
                    self.beams.clear();
                    self.callout = None;
                    self.note(1, 523.25, 523.25, 0.0, 0.10, 0.08);
                    self.note(1, 659.25, 659.25, 0.08, 0.14, 0.08);
                }
                RunEvent::EquipOpened => {
                    self.note(1, 659.25, 659.25, 0.0, 0.10, 0.08);
                    self.note(1, 783.99, 783.99, 0.08, 0.14, 0.08);
                    for g in 0..GIFTS {
                        self.spawn_sparks(
                            Vec3::new(gift_x(g), SHELF_Y + 0.55, SHELF_Z),
                            10,
                            &GOLD_SPARKS,
                            2.1,
                            1.5,
                            4.0,
                        );
                    }
                }
                RunEvent::Picked(_) => self.note(1, 660.0, 880.0, 0.0, 0.06, 0.08),
                RunEvent::PutBack => self.note(0, 300.0, 220.0, 0.0, 0.06, 0.06),
                RunEvent::Refused => self.noise(300.0, 1.0, 0.0, 0.04, 0.05),
                RunEvent::Placed { slot, action, toy } => {
                    let at = Vec3::new(toy_x(slot as f32), 0.0, 0.0);
                    self.slot_pop[slot] = 1.0;
                    if action == SlotAction::Merge {
                        self.spawn_sparks(at + Vec3::Y * 0.85, 26, &GOLD_SPARKS, 3.4, 2.4, 5.0);
                        self.spawn_shockwave(at, [1.4, 1.15, 0.35], 0.35, 1.25, 0.42);
                        let label = if toy.copies >= MAX_COPIES {
                            "MAX!".to_string()
                        } else {
                            stars(toy.star())
                        };
                        self.push_popup(
                            at + Vec3::Y * (scene::toy_height(toy.kind) + 0.45),
                            format!("{label}<small>⚔{} ♥{}</small>", toy.atk(), toy.max_hp()),
                            "score-pop tone-big",
                            1.3,
                        );
                        self.audio.play_chimney_chime(toy.copies as u32, true);
                    } else {
                        self.spawn_sparks(at + Vec3::Y * 0.12, 10, &GOLD_SPARKS, 1.8, 0.7, 4.2);
                        self.spawn_shockwave(at, [1.1, 0.95, 0.55], 0.25, 0.78, 0.28);
                        self.note(0, 160.0, 70.0, 0.0, 0.10, 0.16);
                        self.noise(300.0, 1.2, 0.0, 0.05, 0.08);
                    }
                }
                RunEvent::Swapped { a, b } => {
                    self.slot_pop[a] = 0.75;
                    self.slot_pop[b] = 0.75;
                    self.note(0, 220.0, 330.0, 0.0, 0.08, 0.10);
                }
                RunEvent::Equipped { slot, trinket } => {
                    let kind = self.run.line[slot].map(|m| m.toy.kind).unwrap_or(ToyKind::Soldier);
                    let at = Vec3::new(toy_x(slot as f32), scene::toy_height(kind), 0.0);
                    self.slot_pop[slot] = 1.0;
                    self.spawn_sparks(at, 20, &[trinket.color(), [1.0, 1.0, 1.0]], 2.7, 2.0, 5.0);
                    self.spawn_shockwave(Vec3::new(at.x, 0.0, 0.0), trinket.color(), 0.30, 1.05, 0.38);
                    self.push_popup(
                        at + Vec3::Y * 0.45,
                        trinket.name().to_string(),
                        "score-pop tone-big",
                        1.3,
                    );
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
        self.callout = None;
        if report.crowned {
            self.audio.play_fanfare(FanfareKind::Strike);
            self.audio.play_fanfare(FanfareKind::GameOver);
            for i in 0..7 {
                let p = Vec3::new(
                    self.fx_rng.range_f32(-5.0, 5.0),
                    2.5 + i as f32 * 0.3,
                    self.fx_rng.range_f32(-1.5, 1.0),
                );
                self.spawn_sparks(p, 34, &CONFETTI, 5.2, 2.2, 5.0);
            }
            self.spawn_shockwave(Vec3::ZERO, [1.5, 1.2, 0.3], 0.4, 4.2, 0.7);
        } else if report.won {
            self.audio.play_fanfare(FanfareKind::Strike);
            self.spawn_sparks(Vec3::new(toy_x(1.5), 2.2, 0.0), 46, &CONFETTI, 4.6, 2.6, 5.8);
            self.spawn_shockwave(Vec3::new(toy_x(1.0), 0.0, 0.0), [1.4, 1.15, 0.35], 0.3, 2.6, 0.5);
        } else {
            self.audio.play_fanfare(FanfareKind::Gutter);
            self.cam_shake = 0.14;
        }
    }

    fn handle_battle_event(&mut self, ev: BattleEvent) {
        let dur_mul = if self.run.fast { 0.5 } else { 1.0 };
        match ev {
            BattleEvent::Clash { toy, mouse } => {
                self.last_trick_unit = None;
                for v in self.viz.iter_mut().filter(|v| v.id == toy || v.id == mouse) {
                    v.lunge = 0.0;
                }
                self.spawn_shockwave(Vec3::ZERO, [1.3, 1.0, 0.45], 0.18, 0.95, 0.26 * dur_mul);
            }
            BattleEvent::Trick { unit, side, slot, name } => {
                self.last_trick_unit = Some(unit);
                let (pos, height, kind_opt) = match self.viz_pos(unit) {
                    Some((pos, kind)) => (pos, unit_height(kind), Some(kind)),
                    None => (Vec3::new(Self::slot_x(side, slot), 0.0, 0.0), 1.2, None),
                };
                if let Some(v) = self.viz.iter_mut().find(|v| v.id == unit) {
                    v.trick = 0.0;
                }
                // Subtle golden/crimson pulse ring beneath trickster
                let ring_col = if side == Side::Toys {
                    [1.4, 1.15, 0.35]
                } else {
                    [1.35, 0.38, 0.30]
                };
                self.spawn_shockwave(pos, ring_col, 0.22, 0.92, 0.34 * dur_mul);
                if !name.is_empty() {
                    let class = if side == Side::Toys {
                        "score-pop tone-big"
                    } else {
                        "score-pop tone-bad"
                    };
                    self.push_popup(pos + Vec3::Y * (height + 0.65), name.to_string(), class, 1.05);
                    let actor = match kind_opt {
                        Some(UnitKind::Toy(k)) => k.name().to_string(),
                        Some(UnitKind::Mouse(k)) => k.name().to_string(),
                        None => {
                            if side == Side::Toys {
                                "Toy".into()
                            } else {
                                "Mouse".into()
                            }
                        }
                    };
                    self.callout = Some((actor, name, side == Side::Toys, 1.85));
                }
                self.sfx_trick(kind_opt, side);
            }
            BattleEvent::Hit {
                source,
                target,
                damage,
                style,
                blunted,
            } => {
                let Some((tpos, tkind)) = self.viz_pos(target) else {
                    return;
                };
                let target_side = self.viz.iter().find(|v| v.id == target).map(|v| v.side);
                let head = tpos + Vec3::Y * unit_height(tkind);
                let from = source.and_then(|a| self.viz_pos(a));
                if let Some(v) = self.viz.iter_mut().find(|v| v.id == target) {
                    v.flash = 1.0;
                    v.recoil = 0.0;
                }
                let hit_dir = if target_side == Some(Side::Mice) { 1.0 } else { -1.0 };
                match (style, from) {
                    (Style::Melee, _) => {
                        let col = if target_side == Some(Side::Mice) {
                            [1.4, 1.15, 0.45]
                        } else {
                            [1.35, 0.45, 0.38]
                        };
                        self.spawn_slash(tpos + Vec3::Y * 0.65, col, hit_dir, 0.68, 0.20 * dur_mul);
                        if damage >= 6 {
                            self.cam_shake = self.cam_shake.max(0.055);
                            self.hitstop = self.hitstop.max(0.028 * dur_mul);
                        }
                    }
                    (Style::Shell, Some((fpos, _))) => {
                        self.shots.push(Shot {
                            from: fpos + Vec3::new(0.5, 0.9, 0.0),
                            to: tpos + Vec3::Y * 0.5,
                            age: 0.0,
                            dur: 0.30 * dur_mul,
                            arc: 1.85,
                            kind: ShotKind::Ball,
                        });
                        self.spawn_sparks(fpos + Vec3::new(0.6, 0.9, 0.0), 8, &SMOKE, 1.6, 0.7, 1.0);
                        self.spawn_sparks(tpos + Vec3::Y * 0.5, 16, &EMBER_SPARKS, 3.6, 1.4, 4.5);
                        self.spawn_shockwave(tpos, [1.5, 0.72, 0.22], 0.25, 1.65, 0.42 * dur_mul);
                        self.cam_shake = self.cam_shake.max(0.075);
                        self.hitstop = self.hitstop.max(0.032 * dur_mul);
                    }
                    (Style::Cheese, Some((fpos, _))) => {
                        self.shots.push(Shot {
                            from: fpos + Vec3::new(-0.3, 0.8, 0.0),
                            to: head - Vec3::Y * 0.4,
                            age: 0.0,
                            dur: 0.30 * dur_mul,
                            arc: 2.1,
                            kind: ShotKind::Cheese,
                        });
                        self.spawn_sparks(tpos + Vec3::Y * 0.6, 7, &GOLD_SPARKS, 2.2, 0.8, 5.0);
                    }
                    (Style::Shot, Some((fpos, _))) => {
                        self.shots.push(Shot {
                            from: fpos + Vec3::new(0.8, 0.75, 0.24),
                            to: tpos + Vec3::Y * 0.5,
                            age: 0.0,
                            dur: 0.14 * dur_mul,
                            arc: 0.45,
                            kind: ShotKind::Bullet,
                        });
                        self.spawn_sparks(fpos + Vec3::new(0.85, 0.78, 0.24), 5, &GOLD_SPARKS, 1.5, 0.4, 1.0);
                        self.spawn_shockwave(tpos, [1.4, 1.2, 0.5], 0.15, 0.75, 0.24 * dur_mul);
                    }
                    (Style::Boom, _) => {
                        self.spawn_sparks(tpos + Vec3::Y * 0.55, 18, &CONFETTI, 4.3, 2.2, 6.0);
                        self.spawn_shockwave(tpos, [1.5, 0.55, 0.25], 0.25, 1.95, 0.45 * dur_mul);
                        self.cam_shake = self.cam_shake.max(0.10);
                        self.hitstop = self.hitstop.max(0.035 * dur_mul);
                    }
                    (Style::Sweep, _) => {
                        self.spawn_slash(tpos + Vec3::Y * 0.72, [1.45, 0.24, 0.28], -1.0, 1.05, 0.26 * dur_mul);
                        self.spawn_shockwave(tpos, [1.4, 0.26, 0.28], 0.25, 1.35, 0.36 * dur_mul);
                        self.cam_shake = self.cam_shake.max(0.085);
                        self.hitstop = self.hitstop.max(0.030 * dur_mul);
                    }
                    (Style::Lash, _) => {
                        self.spawn_slash(tpos + Vec3::Y * 0.72, [0.35, 1.45, 0.65], 1.0, 0.85, 0.22 * dur_mul);
                        self.spawn_sparks(
                            head - Vec3::Y * 0.3,
                            10,
                            &[Trinket::Tinsel.color(), WHITE],
                            2.8,
                            0.9,
                            5.0,
                        );
                    }
                    _ => {}
                }
                let palette: &[[f32; 3]] = if target_side == Some(Side::Mice) {
                    &FLUFF
                } else {
                    &GOLD_SPARKS
                };
                self.spawn_sparks(head - Vec3::Y * 0.4, 6, palette, 2.4, 0.9, 6.0);
                let class = if target_side == Some(Side::Toys) {
                    "score-pop tone-bad"
                } else {
                    "score-pop"
                };
                let jx = self.fx_rng.range_f32(-0.22, 0.22);
                let text = if blunted {
                    format!("−{damage}<small>clink!</small>")
                } else {
                    format!("−{damage}")
                };
                self.push_popup(head + Vec3::new(jx, 0.12, 0.0), text, class, 0.82);
                if blunted {
                    self.spawn_shockwave(tpos, [0.85, 0.92, 1.2], 0.22, 0.95, 0.28 * dur_mul);
                    self.note(1, 2200.0, 1800.0, 0.0, 0.06, 0.06);
                }
                self.sfx_hit(style);
            }
            BattleEvent::Popped { target } => {
                if let Some((pos, kind)) = self.viz_pos(target) {
                    let mid = pos + Vec3::Y * (unit_height(kind) * 0.6);
                    self.spawn_sparks(mid, 18, &[Trinket::Bubble.color(), WHITE], 3.2, 1.1, 3.0);
                    self.spawn_shockwave(pos, [0.55, 1.1, 1.4], 0.35, 1.35, 0.36 * dur_mul);
                    self.push_popup(
                        pos + Vec3::Y * (unit_height(kind) + 0.35),
                        "POP!<small>blocked</small>".into(),
                        "score-pop tone-miss",
                        0.92,
                    );
                    self.noise(4200.0, 3.0, 0.0, 0.04, 0.14);
                }
            }
            BattleEvent::Buff { target, atk, hp } => {
                if let Some(v) = self.viz.iter_mut().find(|v| v.id == target) {
                    v.glow = 1.0;
                }
                if let Some((pos, kind)) = self.viz_pos(target) {
                    let side = self.viz.iter().find(|v| v.id == target).map(|v| v.side);
                    // Launch a glowing synergy arc from the trickster to the recipient!
                    if let Some(src_id) = self.last_trick_unit.filter(|&s| s != target) {
                        if let Some((spos, skind)) = self.viz_pos(src_id) {
                            let beam_col = if side == Some(Side::Toys) {
                                [1.4, 1.15, 0.38]
                            } else {
                                [1.4, 0.42, 0.34]
                            };
                            self.spawn_beam(
                                spos + Vec3::Y * (unit_height(skind) * 0.65),
                                pos + Vec3::Y * (unit_height(kind) * 0.65),
                                beam_col,
                                0.30 * dur_mul,
                            );
                        }
                    }
                    let text = match (atk, hp) {
                        (a, 0) => format!("+{a} ⚔"),
                        (0, h) => format!("+{h} ♥"),
                        (a, h) => format!("+{a}/+{h}"),
                    };
                    let class = if side == Some(Side::Toys) {
                        "score-pop tone-heal"
                    } else {
                        "score-pop tone-bad"
                    };
                    self.spawn_sparks(pos + Vec3::Y * 0.65, 10, &HEAL_SPARKS, 1.8, 1.8, 0.5);
                    self.spawn_shockwave(
                        pos,
                        if side == Some(Side::Toys) {
                            [0.45, 1.35, 0.72]
                        } else {
                            [1.35, 0.45, 0.35]
                        },
                        0.22,
                        0.85,
                        0.32 * dur_mul,
                    );
                    self.push_popup(pos + Vec3::Y * (unit_height(kind) + 0.22), text, class, 1.0);
                }
                self.note(1, 880.0, 1100.0, 0.05, 0.12, 0.055);
            }
            BattleEvent::Mend { target, amount } => {
                if let Some(v) = self.viz.iter_mut().find(|v| v.id == target) {
                    v.glow = 1.0;
                }
                if let Some((pos, kind)) = self.viz_pos(target) {
                    self.spawn_sparks(pos + Vec3::Y * 0.65, 10, &HEAL_SPARKS, 1.6, 1.9, -0.4);
                    self.spawn_shockwave(pos, [0.45, 1.35, 0.75], 0.22, 0.85, 0.32 * dur_mul);
                    self.push_popup(
                        pos + Vec3::Y * (unit_height(kind) + 0.22),
                        format!("+{amount} ♥<small>cocoa</small>"),
                        "score-pop tone-heal",
                        0.92,
                    );
                }
                self.note(1, 880.0, 880.0, 0.0, 0.16, 0.06);
            }
            BattleEvent::Faint { id, side } => {
                if let Some(i) = self.viz.iter().position(|v| v.id == id) {
                    let v = self.viz.remove(i);
                    let pos = Vec3::new(v.x, 0.6, 0.0);
                    let scale = self.viz_scale(v.id, v.kind);
                    self.ghosts.push(Ghost {
                        kind: v.kind,
                        x: v.x,
                        scale,
                        age: 0.0,
                    });
                    self.hitstop = self.hitstop.max(0.025 * dur_mul);
                    match side {
                        Side::Mice => {
                            self.spawn_sparks(pos, 16, &FLUFF, 3.2, 1.7, 6.0);
                            self.spawn_shockwave(
                                Vec3::new(v.x, 0.0, 0.0),
                                [0.95, 0.90, 1.1],
                                0.25,
                                1.15,
                                0.34 * dur_mul,
                            );
                            self.sfx_squeak(matches!(v.kind, UnitKind::Mouse(MouseKind::Brute | MouseKind::King)));
                        }
                        Side::Toys => {
                            self.spawn_sparks(pos, 16, &GOLD_SPARKS, 3.2, 1.7, 7.0);
                            self.spawn_shockwave(
                                Vec3::new(v.x, 0.0, 0.0),
                                [1.35, 0.85, 0.35],
                                0.25,
                                1.15,
                                0.34 * dur_mul,
                            );
                            self.noise(900.0, 1.5, 0.0, 0.12, 0.12);
                            self.note(2, 300.0, 110.0, 0.0, 0.2, 0.065);
                        }
                    }
                }
            }
            BattleEvent::Summon { id, side, from } => {
                let Some(battle) = &self.run.battle else { return };
                let Some((_, slot, unit)) = battle.unit(id) else { return };
                let kind = unit.kind;
                let x = self.viz_pos(from).map(|(p, _)| p.x).unwrap_or(Self::slot_x(side, slot));
                self.viz.push(Viz {
                    id,
                    side,
                    kind,
                    x,
                    lunge: 9.0,
                    recoil: 9.0,
                    trick: 9.0,
                    twirl: 9.0,
                    flash: 0.0,
                    glow: 0.8,
                    spawn: 0.0,
                });
                self.spawn_sparks(Vec3::new(x, 0.55, 0.0), 18, &CONFETTI, 3.2, 2.2, 6.0);
                self.spawn_shockwave(Vec3::new(x, 0.0, 0.0), [1.4, 1.15, 0.4], 0.2, 1.2, 0.38 * dur_mul);
                self.note(1, 520.0, 1040.0, 0.0, 0.12, 0.085);
            }
            BattleEvent::Twirl { id } => {
                let vx = if let Some(v) = self.viz.iter_mut().find(|v| v.id == id) {
                    v.twirl = 0.0;
                    Some(v.x)
                } else {
                    None
                };
                if let Some(x) = vx {
                    self.spawn_sparks(
                        Vec3::new(x, 0.8, 0.0),
                        12,
                        &[Trinket::Key.color(), GOLD_SPARKS[0]],
                        2.2,
                        1.4,
                        2.0,
                    );
                }
                self.note(1, 1318.5, 1568.0, 0.0, 0.10, 0.06);
                self.note(1, 1568.0, 2093.0, 0.08, 0.14, 0.055);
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
            if !self.run.planning() {
                self.hovered = None;
            }
        }

        if self.demo {
            self.demo_drive(raw_dt);
        }
        // Brief hit-stop pauses combat motion for crisp arcade impact feel.
        let sim_dt = if self.hitstop > 0.0 {
            self.hitstop = (self.hitstop - raw_dt).max(0.0);
            raw_dt * 0.12
        } else {
            raw_dt
        };

        let run = &mut self.run;
        self.timestep.advance(sim_dt, |dt| run.step(dt));
        self.handle_events();

        // Ease the mice forward for the march, back to their corner while planning.
        let ease_target = match self.run.phase {
            Phase::March { t } => 1.0 - smooth(t / (MARCH_TIME * 0.8)),
            Phase::Battle | Phase::Aftermath { .. } | Phase::GameOver { .. } => 0.0,
            _ => 1.0,
        };
        self.ease += (ease_target - self.ease) * (1.0 - (-10.0 * raw_dt).exp());

        self.update_viz(sim_dt);
        self.update_motes(raw_dt);

        if let Some((_, _, _, ttl)) = &mut self.callout {
            *ttl -= raw_dt;
            if *ttl <= 0.0 {
                self.callout = None;
            }
        }

        self.cam_shake = (self.cam_shake - raw_dt * 0.55).max(0.0);
        for p in &mut self.sparks {
            p.ttl -= raw_dt;
            p.vel.y -= p.gravity * raw_dt;
            p.pos += p.vel * raw_dt;
        }
        self.sparks.retain(|p| p.ttl > 0.0 && p.pos.y > 0.0);
        for sw in &mut self.shockwaves {
            sw.age += raw_dt;
        }
        self.shockwaves.retain(|sw| sw.age < sw.dur);
        for sl in &mut self.slashes {
            sl.age += raw_dt;
        }
        self.slashes.retain(|sl| sl.age < sl.dur);
        for b in &mut self.beams {
            b.age += raw_dt;
        }
        self.beams.retain(|b| b.age < b.dur);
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
            if self.fx_rng.next_f32() < raw_dt * 6.0 {
                let p = Vec3::new(
                    self.fx_rng.range_f32(-5.0, 0.5),
                    self.fx_rng.range_f32(1.8, 3.3),
                    self.fx_rng.range_f32(-1.0, 1.0),
                );
                self.spawn_sparks(p, 8, &CONFETTI, 3.2, 1.3, 4.8);
            }
        }

        self.sync_hud();
        let view_proj = self.render(raw_dt);
        self.sync_overlay(view_proj);
    }

    fn update_motes(&mut self, dt: f32) {
        let t = self.time;
        for m in &mut self.motes {
            m.pos += m.vel * dt;
            m.pos.x += (t * 1.4 + m.phase).sin() * dt * if m.ember { 0.25 } else { 0.14 };
            if m.ember {
                if m.pos.y > 2.35 {
                    m.pos = Vec3::new(
                        FIRE_X + self.fx_rng.range_f32(-0.55, 0.55),
                        0.28,
                        scene::WALL_Z + self.fx_rng.range_f32(0.55, 0.95),
                    );
                }
            } else if m.pos.y > 4.6 || m.pos.x < -7.5 || m.pos.x > 8.5 {
                m.pos = Vec3::new(self.fx_rng.range_f32(-6.5, 7.5), 0.35, self.fx_rng.range_f32(-3.0, 1.6));
            }
        }
    }

    fn update_viz(&mut self, dt: f32) {
        let rate = if self.run.fast { 16.0 } else { 9.5 };
        let k = 1.0 - (-rate * dt).exp();
        if let Some(battle) = &self.run.battle {
            for v in &mut self.viz {
                if let Some(i) = battle.line(v.side).iter().position(|u| u.id == v.id) {
                    v.x += (Self::slot_x(v.side, i) - v.x) * k;
                }
                v.lunge += dt;
                v.recoil += dt;
                v.trick += dt;
                v.twirl += dt;
                v.flash = (v.flash - dt * 4.2).max(0.0);
                v.glow = (v.glow - dt * 1.6).max(0.0);
                v.spawn = (v.spawn + dt * 4.2).min(1.0);
            }
        }
        for p in &mut self.slot_pop {
            *p = (*p - dt * 2.5).max(0.0);
        }
    }

    fn viz_scale(&self, id: u32, kind: UnitKind) -> f32 {
        let mini = self
            .run
            .battle
            .as_ref()
            .and_then(|b| b.unit(id))
            .map(|(_, _, u)| u.mini)
            .unwrap_or(0);
        let base = match kind {
            UnitKind::Toy(_) => 1.0,
            UnitKind::Mouse(k) => scene::mouse_scale(k),
        };
        base * mini_scale(mini)
    }

    // --- HUD --------------------------------------------------------------------------------

    fn hearts(&self) -> String {
        (0..START_HEARTS)
            .map(|i| if i < self.run.hearts { '♥' } else { '♡' })
            .collect()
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
            Phase::Equip if run.gift_picks_left > 0 => "Skip trinket — fight ▸".to_string(),
            Phase::Equip => "To battle! ▸".to_string(),
            Phase::March { .. } => String::new(),
            Phase::Battle if run.fast => "▶ Normal speed".to_string(),
            Phase::Battle => "▶▶ Faster".to_string(),
            Phase::Aftermath { t, .. } if t < AFTERMATH_GUARD => String::new(),
            Phase::Aftermath { won: true, .. } => "Next wave ▸".to_string(),
            Phase::Aftermath { .. } if run.hearts == 0 => "Continue ▸".to_string(),
            Phase::Aftermath { .. } => "Rebuild & retry ▸".to_string(),
            Phase::GameOver { t } if t > 1.2 => "New parade ▸".to_string(),
            Phase::GameOver { .. } => String::new(),
        }
    }

    fn sync_hud(&mut self) {
        let run = &self.run;
        let hearts = self.hearts();
        let best = if self.best_score > 0 {
            self.best_score.to_string()
        } else {
            "—".into()
        };
        let pins = format!("Wave {} • {hearts} • Score {} • Best {best}", run.wave, run.score);
        if pins != self.last_hud_pins {
            if let Some(el) = &self.hud.pins {
                el.set_text_content(Some(&pins));
            }
            self.last_hud_pins = pins;
        }

        let compact = self.canvas.client_width() < 620;
        let prefix = if compact {
            format!("{hearts} W{} • ", run.wave)
        } else {
            String::new()
        };
        let status = match (run.phase, run.picked) {
            (Phase::Title, _) => {
                "Pick toys • arrange their order • hand out a trinket • watch the chain reactions".to_string()
            }
            (Phase::Recruit, Some(Pick::Shelf(_))) => {
                format!("{prefix}Tap a medallion on the red carpet to place or merge")
            }
            (Phase::Recruit | Phase::Equip, Some(Pick::Slot(_))) => {
                format!("{prefix}Tap another medallion to swap positions")
            }
            (Phase::Recruit, None) if run.picks_left > 0 => {
                let n = run.picks_left;
                format!(
                    "{prefix}Pick {n} toy{} from the shelf — or tap two on your line to swap",
                    if n == 1 { "" } else { "s" }
                )
            }
            (Phase::Recruit, None) => format!("{prefix}Reorder your line if you like, then move on to trinkets"),
            (Phase::Equip, Some(Pick::Shelf(_))) => format!("{prefix}Tap the toy on your line who should carry it"),
            (Phase::Equip, None) if run.gift_picks_left > 0 => {
                format!("{prefix}Choose one trinket from the gallery for your line")
            }
            (Phase::Equip, None) => format!("{prefix}Last chance to reorder — then march to battle!"),
            (Phase::March { .. }, _) => format!("{prefix}Sound the drums — to arms!"),
            (Phase::Battle, _) => format!("{prefix}Watch the parade clash — tap Faster or Space to speed up"),
            (Phase::Aftermath { t, won }, _) => {
                if t < AFTERMATH_GUARD {
                    if won {
                        "Hurrah! The toys hold the parlor!".to_string()
                    } else {
                        "The mice broke through!".to_string()
                    }
                } else {
                    format!("{prefix}Tap anywhere or press Space to continue")
                }
            }
            (Phase::GameOver { t }, _) => {
                if t > 1.2 {
                    "Tap anywhere or press Space for a new parade".to_string()
                } else {
                    "The parade is over".to_string()
                }
            }
        };
        let status = if self.demo {
            format!("DEMO • {status}")
        } else {
            status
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
        let order = [
            MouseKind::King,
            MouseKind::Brute,
            MouseKind::Bomber,
            MouseKind::Shield,
            MouseKind::Slinger,
            MouseKind::Pip,
            MouseKind::Mouse,
        ];
        let seen_before =
            |k: MouseKind| (1..self.run.wave).any(|w| crate::run::wave_mice(w).iter().any(|m| m.kind == k));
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
            Some(Trinket::Key) if m.toy.kind == ToyKind::Doll => {
                format!(
                    "<div class=\"parade-foe\">Carrying <b>{}</b>: one more doll nested inside</div>",
                    Trinket::Key.name()
                )
            }
            Some(t) => format!(
                "<div class=\"parade-foe\"><span class=\"pt-trinket\" style=\"--tc:{}\">{}</span> {}</div>",
                rgb_hex(t.color()),
                t.name(),
                t.blurb_at(m.toy.star())
            ),
            None => String::new(),
        };
        format!(
            "<div class=\"parade-name\">{} <span class=\"parade-stats\">{}</span></div><div class=\"parade-desc\">{}</div>{trinket}{note}",
            toy_label(m.toy),
            stats_inline(m.atk(), m.hp()),
            m.toy.blurb()
        )
    }

    fn mouse_card(&self, mouse: Mouse) -> String {
        let armor = if mouse.armor() > 0 {
            format!(" <span class=\"parade-armor\">Armor {}</span>", mouse.armor())
        } else {
            String::new()
        };
        format!(
            "<div class=\"parade-name is-mouse\">{} <span class=\"parade-stats\">{}{armor}</span></div><div class=\"parade-desc\">{}</div>",
            mouse.kind.name(),
            stats_inline(mouse.atk(), mouse.max_hp()),
            mouse.kind.blurb()
        )
    }

    fn offer_card(&self, s: usize) -> String {
        let run = &self.run;
        match run.shelf[s] {
            Some(offer) => {
                let owned = run
                    .line
                    .iter()
                    .flatten()
                    .any(|m| m.toy.kind == offer.kind && m.toy.copies < MAX_COPIES);
                let note = if owned && run.toy_count() >= LINE_CAP {
                    "<div class=\"parade-note\">Tap your matching toy to MERGE — any other slot SWAPS OUT</div>"
                } else if owned {
                    "<div class=\"parade-note\">You have one — tap it to MERGE and grow its stars</div>"
                } else if run.toy_count() >= LINE_CAP {
                    "<div class=\"parade-note is-warn\">Line is full — tapping a toy SWAPS IT OUT for good</div>"
                } else {
                    ""
                };
                let gilded = if offer.copies > 1 {
                    " <span class=\"parade-gilded\">2× GILDED</span>"
                } else {
                    ""
                };
                format!(
                    "<div class=\"parade-name\">{}{gilded} <span class=\"parade-stats\">{}</span></div><div class=\"parade-desc\">{}</div>{note}",
                    toy_label(offer.toy()),
                    stats_inline(offer.toy().atk(), offer.toy().max_hp()),
                    offer.toy().blurb()
                )
            }
            None => String::new(),
        }
    }

    fn trinket_card(&self, g: usize) -> String {
        let run = &self.run;
        match run.gifts[g] {
            Some(t) => format!(
                "<div class=\"parade-name\"><span class=\"pt-trinket is-lg\" style=\"--tc:{}\">◆</span> {}</div><div class=\"parade-desc\">{}</div>{}",
                rgb_hex(t.color()),
                t.name(),
                t.blurb(),
                if run.line.iter().flatten().any(|m| m.trinket.is_some()) {
                    "<div class=\"parade-note is-warn\">Each toy carries one trinket — giving a new one replaces the old</div>"
                } else {
                    ""
                }
            ),
            None => String::new(),
        }
    }

    fn card_html(&self) -> String {
        let run = &self.run;
        let step = |n: u8, label: &str, now: bool, done: bool| {
            let cls = if now {
                " is-now"
            } else if done {
                " is-done"
            } else {
                ""
            };
            format!("<span class=\"parade-step{cls}\">{n} {label}</span>")
        };
        let steps = |now: u8| {
            format!(
                "<div class=\"parade-steps\">{}{}{}</div>",
                step(1, "Draft", now == 1, now > 1),
                step(2, "Trinket", now == 2, now > 2),
                step(3, "Parade", now == 3, false)
            )
        };
        let boss_cls = if run.wave == 10 || (run.wave > 10 && (run.wave - 11) % 5 == 4) {
            " is-boss"
        } else {
            ""
        };
        let wave_line = format!(
            "<div class=\"parade-wave{boss_cls}\">Wave {} — {}</div>",
            run.wave,
            wave_title(run.wave)
        );
        match run.phase {
            Phase::Title => format!(
                "<div class=\"parade-card is-title\">\
                 <div class=\"parade-crest\">✦ CHRISTMAS EVE PARLOR ✦</div>\
                 <div class=\"parade-title\">Nutcracker Parade</div>\
                 <div class=\"parade-lead\">The Mouse King's army is marching on the presents!</div>\
                 <div class=\"parade-tri\">\
                   <div class=\"parade-tri-item\"><b>1. Draft & Order</b><span>Pick toys off the gallery shelf — front fights first</span></div>\
                   <div class=\"parade-tri-item\"><b>2. Gift a Trinket</b><span>Arm one toy with festive gear that scales with stars</span></div>\
                   <div class=\"parade-tri-item\"><b>3. Watch the Chain</b><span>Every toy has a trick, and tricks set each other off</span></div>\
                 </div>{}</div>",
                if self.best_wave > 0 {
                    format!(
                        "<div class=\"parade-best\">Best Parade: Wave {} • {} pts</div>",
                        self.best_wave, self.best_score
                    )
                } else {
                    String::new()
                }
            ),
            Phase::Recruit | Phase::Equip => {
                let now = if run.phase == Phase::Recruit { 1 } else { 2 };
                // Active pick/inspect takes priority; otherwise live pointer hover previews seamlessly!
                let body = if let Some(mouse) = self.inspect.and_then(|i| run.enemy.get(i)) {
                    self.mouse_card(*mouse)
                } else {
                    match (run.phase, run.picked) {
                        (Phase::Recruit, Some(Pick::Shelf(s))) => self.offer_card(s),
                        (Phase::Equip, Some(Pick::Shelf(g))) => self.trinket_card(g),
                        (_, Some(Pick::Slot(i))) => run.line[i].map(|m| self.member_card(m, "")).unwrap_or_default(),
                        _ => match (run.phase, self.hovered) {
                            (Phase::Recruit, Some(Target::Shelf(s))) if run.shelf[s].is_some() => self.offer_card(s),
                            (Phase::Equip, Some(Target::Shelf(g))) if run.gifts[g].is_some() => self.trinket_card(g),
                            (_, Some(Target::Slot(i))) if run.line[i].is_some() => {
                                run.line[i].map(|m| self.member_card(m, "")).unwrap_or_default()
                            }
                            (_, Some(Target::Mouse(i))) if run.enemy.get(i).is_some() => self.mouse_card(run.enemy[i]),
                            _ => format!("<div class=\"parade-foe is-plain\">{}</div>", self.enemy_hint()),
                        },
                    }
                };
                format!("<div class=\"parade-card\">{}{wave_line}{body}</div>", steps(now))
            }
            Phase::March { .. } => format!(
                "<div class=\"parade-card is-battle\">{}{wave_line}<div class=\"parade-callout is-toy\">To arms!</div></div>",
                steps(3)
            ),
            Phase::Battle => {
                let (toys_n, mice_n) = self
                    .run
                    .battle
                    .as_ref()
                    .map(|b| (b.toys.len(), b.mice.len()))
                    .unwrap_or((0, 0));
                let toy_pips = "●".repeat(toys_n);
                let mouse_pips = "●".repeat(mice_n);
                let ticker = match &self.callout {
                    Some((actor, trick, is_toy, _)) => format!(
                        "<div class=\"parade-callout {}\"><b>{actor}:</b> {trick}</div>",
                        if *is_toy { "is-toy" } else { "is-mouse" }
                    ),
                    None => "<div class=\"parade-callout is-idle\">Front toys clash — watch the tricks trigger</div>"
                        .to_string(),
                };
                format!(
                    "<div class=\"parade-card is-battle\">\
                     <div class=\"parade-battle-row\">\
                       <span class=\"parade-pips is-toy\">{toy_pips}</span>\
                       <span class=\"parade-wave{boss_cls}\">Wave {} — {}</span>\
                       <span class=\"parade-pips is-mouse\">{mouse_pips}</span>\
                     </div>{ticker}</div>",
                    run.wave,
                    wave_title(run.wave)
                )
            }
            Phase::Aftermath { t, .. } if t < 0.7 => String::new(),
            Phase::Aftermath { .. } => {
                let Some(r) = run.last else { return String::new() };
                if r.crowned {
                    let stars_n = run.hearts.clamp(1, 3) as usize;
                    let star_str: String = (0..3).map(|i| if i < stars_n { '★' } else { '☆' }).collect();
                    format!(
                        "<div class=\"result-card is-crown\"><div class=\"result-stars\">{star_str}</div>\
                         <div class=\"parade-title\">The Mouse King is Toppled!</div>\
                         <div class=\"result-score\">+{} • Score {}</div>\
                         <div class=\"result-new\">The presents are safe… but the endless parade marches on!</div></div>",
                        r.points, run.score
                    )
                } else if r.won {
                    let flawless = if r.flawless {
                        "<div class=\"result-new\">✦ Flawless Parade — not one toy toppled! +50</div>"
                    } else {
                        ""
                    };
                    format!(
                        "<div class=\"result-card\"><div class=\"parade-title\">Wave {} Cleared!</div>\
                         <div class=\"result-score\">+{} • Score {}</div>{flawless}\
                         <div class=\"parade-desc\">Your toys are mended and back in formation.</div></div>",
                        r.wave, r.points, run.score
                    )
                } else {
                    let left = match run.hearts {
                        0 => "That was the last heart.".to_string(),
                        1 => "One heart left!".to_string(),
                        n => format!("{n} hearts left."),
                    };
                    let again = if run.hearts > 0 {
                        "<div class=\"parade-desc\">Same mice again — with 3 fresh picks and a new trinket. Try a fresh order!</div>"
                    } else {
                        ""
                    };
                    format!(
                        "<div class=\"result-card is-loss\"><div class=\"parade-title\">The Mice Broke Through!</div>\
                         <div class=\"result-lost\">♥ lost — {left}</div>{again}</div>"
                    )
                }
            }
            Phase::GameOver { .. } => {
                let best = if self.new_best {
                    "<div class=\"result-new\">✦ New Best Score! ✦</div>".to_string()
                } else {
                    format!(
                        "<div class=\"parade-desc\">Best: {} • Furthest wave {}</div>",
                        self.best_score, self.best_wave
                    )
                };
                let crown = if run.crowned {
                    "<div class=\"result-stars\">♛</div>"
                } else {
                    ""
                };
                format!(
                    "<div class=\"result-card\">{crown}<div class=\"parade-title\">The Parade is Over</div>\
                     <div class=\"parade-desc\">Waves cleared: {}</div>\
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

        let tag_raw = |html: &mut String, pos: Vec3, inner: &str, class: &str| {
            let Some((x, y)) = project(pos) else { return };
            let px = x.clamp(30.0, (vw - 30.0).max(30.0));
            let py = y.clamp(54.0, (vh - 60.0).max(54.0));
            html.push_str(&format!(
                r#"<div class="parade-tag {class}" style="left:{:.0}px;top:{:.0}px">{inner}</div>"#,
                px.round(),
                py.round()
            ));
        };

        let reach = |a: Vec3, b: Vec3| -> f32 {
            match (project(a), project(b)) {
                (Some(p), Some(q)) => (((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt() * 0.54).clamp(26.0, 92.0),
                _ => 32.0,
            }
        };
        let spot = |spots: &mut Vec<Hotspot>, pos: Vec3, radius: f32, target: Target| {
            if let Some((x, y)) = project(pos) {
                spots.push(Hotspot { x, y, radius, target });
            }
        };

        let planning = matches!(
            run.phase,
            Phase::Title | Phase::Recruit | Phase::Equip | Phase::March { .. }
        );
        if planning {
            let slot_r = reach(Vec3::new(toy_x(0.0), 0.7, 0.0), Vec3::new(toy_x(1.0), 0.7, 0.0));
            for i in 0..LINE_CAP {
                let x = toy_x(i as f32);
                let feet = Vec3::new(x, -0.02, 0.88);
                if run.planning() {
                    spot(&mut hotspots, Vec3::new(x, 0.70, 0.0), slot_r, Target::Slot(i));
                    spot(&mut hotspots, Vec3::new(x, 0.0, 0.35), slot_r, Target::Slot(i));
                    spot(&mut hotspots, feet, slot_r * 0.85, Target::Slot(i));
                }
                let action = if run.picked.is_some() {
                    run.slot_action(i)
                } else {
                    SlotAction::None
                };
                let word = match action {
                    SlotAction::Place if i == 0 => "FRONT",
                    SlotAction::Place => "PLACE",
                    SlotAction::Squeeze => "SQUEEZE",
                    SlotAction::Merge => "MERGE",
                    SlotAction::Replace => "SWAP OUT",
                    SlotAction::Swap => "SWAP",
                    SlotAction::Give if run.line[i].is_some_and(|m| m.trinket.is_some()) => "REPLACE",
                    SlotAction::Give => "GIVE",
                    SlotAction::Deselect | SlotAction::Select | SlotAction::None => "",
                };
                match run.line[i] {
                    Some(m) => {
                        let sel = run.picked == Some(Pick::Slot(i));
                        let hov = self.hovered == Some(Target::Slot(i));
                        let mut cls = String::from("is-toy");
                        if sel {
                            cls.push_str(" is-selected");
                        } else if hov {
                            cls.push_str(" is-hovered");
                        }
                        if action == SlotAction::Merge || action == SlotAction::Give {
                            cls.push_str(" is-merge");
                        } else if action == SlotAction::Replace {
                            cls.push_str(" is-warn");
                        }
                        let merged = match (action, run.picked) {
                            (SlotAction::Merge, Some(Pick::Shelf(s))) => run.shelf[s].map(|offer| {
                                let grown = Member {
                                    toy: Toy {
                                        copies: (m.toy.copies + offer.copies).min(MAX_COPIES),
                                        ..m.toy
                                    },
                                    ..m
                                };
                                format!("→ {} ⚔{} ♥{}", stars(grown.toy.star()), grown.atk(), grown.hp())
                            }),
                            (SlotAction::Give, _) => m.trinket.map(|t| format!("−{}", t.short())),
                            (SlotAction::Replace, _) => Some("SWAP OUT".to_string()),
                            _ => None,
                        };
                        let (trinket_pill, sub_text) = match (&merged, word) {
                            (Some(text), _) => (None, text.as_str()),
                            (None, w) if !w.is_empty() => (None, w),
                            _ => match m.trinket {
                                Some(t) => (Some(t), ""),
                                None => (None, short_name(m.toy.kind)),
                            },
                        };
                        let inner = unit_badge_html(
                            m.atk(),
                            m.hp(),
                            None,
                            false,
                            false,
                            m.toy.star(),
                            trinket_pill,
                            sub_text,
                        );
                        tag_raw(&mut html, feet, &inner, &cls);
                    }
                    None if !word.is_empty() => tag_raw(&mut html, feet, word, "is-spot"),
                    None if run.planning() && i == 0 => tag_raw(&mut html, feet, "FRONT ▸", "is-hint"),
                    None => {}
                }
            }
            let mouse_r = reach(Vec3::new(mouse_x(0.0), 0.5, 0.0), Vec3::new(mouse_x(1.0), 0.5, 0.0));
            let compact_mice = run.enemy.len() >= 5 || vw < 920.0;
            for (i, m) in run.enemy.iter().enumerate() {
                let x = mouse_x(i as f32) + AT_EASE * self.ease;
                let feet = Vec3::new(x, -0.02, 0.88);
                let mut cls = String::from("is-mouse");
                if self.inspect == Some(i) {
                    cls.push_str(" is-selected");
                } else if self.hovered == Some(Target::Mouse(i)) {
                    cls.push_str(" is-hovered");
                }
                let label = if compact_mice {
                    short_mouse(m.kind)
                } else {
                    m.kind.name().trim_start_matches("The ")
                };
                let inner = unit_badge_html(m.atk(), m.max_hp(), None, false, false, 1, None, label);
                tag_raw(&mut html, feet, &inner, &cls);
                if run.planning() {
                    spot(&mut hotspots, Vec3::new(x, 0.55, 0.0), mouse_r, Target::Mouse(i));
                    spot(&mut hotspots, feet, mouse_r * 0.85, Target::Mouse(i));
                }
            }
            let shelf_r = reach(
                Vec3::new(shelf_x(0), SHELF_Y, SHELF_Z),
                Vec3::new(shelf_x(1), SHELF_Y, SHELF_Z),
            );
            let label_at = |x: f32| Vec3::new(x, SHELF_Y - 0.16, SHELF_Z + 0.62);
            if run.phase == Phase::Recruit {
                for slot in 0..SHELF {
                    let Some(offer) = run.shelf[slot] else { continue };
                    let mut cls = String::from("is-offer");
                    if run.picked == Some(Pick::Shelf(slot)) {
                        cls.push_str(" is-selected");
                    } else if self.hovered == Some(Target::Shelf(slot)) {
                        cls.push_str(" is-hovered");
                    }
                    if run.picks_left == 0 {
                        cls.push_str(" is-spent");
                    }
                    let toy = offer.toy();
                    let inner = unit_badge_html(
                        toy.atk(),
                        toy.max_hp(),
                        None,
                        false,
                        false,
                        toy.star(),
                        None,
                        short_name(offer.kind),
                    );
                    tag_raw(&mut html, label_at(shelf_x(slot)), &inner, &cls);
                    spot(
                        &mut hotspots,
                        Vec3::new(shelf_x(slot), SHELF_Y + 0.72, SHELF_Z),
                        shelf_r,
                        Target::Shelf(slot),
                    );
                    spot(
                        &mut hotspots,
                        label_at(shelf_x(slot)),
                        shelf_r * 0.85,
                        Target::Shelf(slot),
                    );
                }
            } else if run.phase == Phase::Equip {
                for slot in 0..GIFTS {
                    let Some(trinket) = run.gifts[slot] else { continue };
                    let mut cls = String::from("is-offer is-trinket-tag");
                    if run.picked == Some(Pick::Shelf(slot)) {
                        cls.push_str(" is-selected");
                    } else if self.hovered == Some(Target::Shelf(slot)) {
                        cls.push_str(" is-hovered");
                    }
                    if run.gift_picks_left == 0 {
                        cls.push_str(" is-spent");
                    }
                    let inner = format!(
                        "<span class=\"pt-dot\" style=\"background:{}\"></span>{}",
                        rgb_hex(trinket.color()),
                        trinket.name()
                    );
                    tag_raw(&mut html, label_at(gift_x(slot)), &inner, &cls);
                    spot(
                        &mut hotspots,
                        Vec3::new(gift_x(slot), SHELF_Y + 0.45, SHELF_Z),
                        shelf_r,
                        Target::Shelf(slot),
                    );
                    spot(
                        &mut hotspots,
                        label_at(gift_x(slot)),
                        shelf_r * 0.85,
                        Target::Shelf(slot),
                    );
                }
            }
        } else if let (Phase::Battle | Phase::Aftermath { .. }, Some(battle)) = (run.phase, &run.battle) {
            for v in &self.viz {
                let Some((side, _, unit)) = battle.unit(v.id) else {
                    continue;
                };
                let class = if side == Side::Toys {
                    "is-toy is-live"
                } else {
                    "is-mouse is-live"
                };
                let active_trinket = match unit.trinket {
                    Some(Trinket::Bubble) if !unit.bubble => None,
                    Some(Trinket::Cracker) if !unit.cracker => None,
                    other => other,
                };
                let armor_sub = if active_trinket.is_none() && unit.armor > 0 {
                    format!("Armor {}", unit.armor)
                } else {
                    String::new()
                };
                let hp_buffed = unit.hp_max > unit.hp0;
                let base_atk = match unit.kind {
                    UnitKind::Toy(k) => Toy::new(k).atk(),
                    UnitKind::Mouse(k) => Mouse::new(k, unit.tier).atk(),
                };
                let atk_buffed = unit.atk > base_atk;
                let inner = unit_badge_html(
                    unit.atk,
                    unit.hp.max(0),
                    Some(unit.hp_max),
                    atk_buffed,
                    hp_buffed,
                    if side == Side::Toys { unit.star } else { 1 },
                    active_trinket,
                    &armor_sub,
                );
                tag_raw(&mut html, Vec3::new(v.x, -0.02, 0.88), &inner, class);
            }
        }
        self.hotspots = hotspots;

        for p in &self.popups {
            let age = p.max_ttl - p.ttl;
            let world = p.pos + Vec3::Y * (age * 0.85).min(0.50);
            let Some((x, y)) = project(world) else { continue };
            let py = y.clamp(78.0, (vh - 90.0).max(78.0));
            let opacity = (p.ttl / 0.28).clamp(0.0, 1.0);
            let pop = 1.0 + 0.45 * (1.0 - (age / 0.14).clamp(0.0, 1.0));
            let longest = p
                .html
                .split("<small>")
                .map(|part| part.chars().count())
                .max()
                .unwrap_or(4) as f32;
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
        let planning = !matches!(
            self.run.phase,
            Phase::Battle | Phase::Aftermath { .. } | Phase::GameOver { .. }
        );
        let mut pts = vec![
            Vec3::new(toy_x(4.4), 0.0, 1.15),
            Vec3::new(toy_x(0.0), 2.1, 0.0),
            Vec3::new(mouse_x(0.0), 0.0, 1.15),
        ];
        if planning {
            // Keep the Toy Chest + safe hearts visible on the left, and the elevated gallery clean!
            pts.push(Vec3::new(CHEST_X - 0.35, 0.2, 0.4));
            pts.push(Vec3::new(CHEST_X - 0.15, 1.85, 0.0));
            pts.push(Vec3::new(shelf_x(0) - 0.85, SHELF_Y + 2.05, SHELF_Z));
            pts.push(Vec3::new(shelf_x(4) + 0.85, SHELF_Y + 2.05, SHELF_Z));
        } else {
            // Heroic tighter framing during battle!
            let toys_n = self
                .run
                .battle
                .as_ref()
                .map(|b| b.toys.len())
                .unwrap_or(self.run.toy_count())
                .clamp(2, LINE_CAP);
            pts.push(Vec3::new(toy_x(toys_n as f32 - 0.3), 2.0, -0.4));
            pts.push(Vec3::new(toy_x(toys_n as f32 - 0.3), 0.0, 1.15));
        }
        let shown = self
            .run
            .battle
            .as_ref()
            .map(|b| b.mice.len())
            .unwrap_or(0)
            .max(self.run.enemy.len())
            .clamp(3, 7);
        let far = mouse_x(shown as f32 - 0.4) + if planning { AT_EASE } else { 0.2 };
        pts.push(Vec3::new(far, 0.0, 1.1));
        pts.push(Vec3::new(far, 2.35, -0.9));
        pts
    }

    /// The closest camera at this angle that keeps every key point inside the safe area.
    fn fit_camera(&self, aspect: f32, css_h: f32) -> Camera {
        let pts = self.key_points();
        let tall = self.tall;
        let in_battle = matches!(self.run.phase, Phase::Battle | Phase::Aftermath { .. });
        let mut cam = Camera {
            yaw: 1.28 * tall,
            pitch: lerp(if in_battle { 0.33 } else { 0.37 }, 0.82, tall),
            dist: 1.0,
            target: Vec3::ZERO,
            fov: lerp(FOV_WIDE, FOV_TALL, tall),
        };
        let fwd = -cam.offset();
        let right = fwd.cross(Vec3::Y).normalize_or_zero();
        let up = right.cross(fwd).normalize_or_zero();
        let centre = pts.iter().copied().sum::<Vec3>() / pts.len() as f32;
        let h = css_h.max(240.0);
        let top_px = if in_battle {
            if h >= 480.0 { 118.0 } else { 58.0 }
        } else if h >= 480.0 {
            162.0
        } else {
            60.0
        };
        let top = 1.0 - 2.0 * top_px / h;
        let bottom = -1.0 + 2.0 * 116.0 / h;
        let side = 0.94;
        let ty = (cam.fov * 0.5).tan();
        let tx = ty * aspect;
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
        self.renderer.draw_mesh(mesh, model, p.tint, 0.28, p.emissive);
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

    /// Subtle ground aura for starred toys + miniature 3D trinket orbiting cleanly beside the holder
    /// (zero overlap with the elevated gallery shelf!).
    fn draw_unit_ornaments(&self, base_pos: Vec3, star: u8, maxed: bool, trinket: Option<Trinket>, scale: f32) {
        let t = self.time;
        if star >= 2 {
            let col = if maxed { [1.55, 1.25, 0.45] } else { [1.35, 1.05, 0.30] };
            let r = (0.44 + 0.025 * (t * 4.5 + base_pos.x).sin()) * scale;
            let m = Mat4::from_translation(Vec3::new(base_pos.x, FLOOR_Y + 0.022, base_pos.z))
                * Mat4::from_scale(Vec3::new(r, 1.0, r));
            self.renderer
                .draw_translucent(&self.meshes.ring, m, col, 1.0, if star >= 3 { 0.72 } else { 0.46 });
        }
        if let Some(tr) = trinket {
            // Miniature bespoke 3D trinket hovering neatly at shoulder height behind/beside the toy!
            let bob = 0.045 * (t * 3.4 + base_pos.x * 1.3).sin();
            let pos = Vec3::new(
                base_pos.x - 0.34 * scale,
                base_pos.y + 0.86 * scale + bob,
                base_pos.z - 0.22,
            );
            let m = Mat4::from_translation(pos)
                * Mat4::from_rotation_y(t * 1.4 + base_pos.x)
                * Mat4::from_scale(Vec3::splat(0.42 * scale));
            self.renderer
                .draw_mesh(&self.meshes.trinkets[tr.index()], m, WHITE, 0.45, 0.22);
        }
    }

    fn draw_toy_extras(&self, kind: ToyKind, pose: &Pose) {
        if kind == ToyKind::Angel {
            let glow = 1.15 + 0.22 * (self.time * 3.2).sin();
            let model = Mat4::from_translation(pose.pos + Vec3::Y * (1.22 * pose.scale * pose.squash))
                * Mat4::from_scale(Vec3::splat(pose.scale));
            self.renderer
                .draw_mesh(&self.meshes.halo, model, [glow, glow * 0.85, 0.32], 0.0, 1.0);
        }
    }

    fn draw_battle_units(&self, battle: &Battle, cheer: Option<Side>) {
        let t = self.time;
        let pace = if self.run.fast { 0.5 } else { 1.0 };
        for v in &self.viz {
            let Some((side, idx, unit)) = battle.unit(v.id) else {
                continue;
            };
            let (mesh, base_tint) = self.unit_mesh(v.kind);
            let scale = self.viz_scale(v.id, v.kind);
            let dir = if side == Side::Toys { 1.0 } else { -1.0 };
            let lunge_v = lunge_curve(v.lunge / (0.38 * pace));
            let rec_v = bump(v.recoil / (0.24 * pace));
            let hop = bump(v.trick / (0.42 * pace));
            let spin = v.twirl / (0.60 * pace);
            let mut pose = Pose::at(Vec3::new(v.x, FLOOR_Y, 0.0));
            pose.yaw = if side == Side::Toys { 0.0 } else { PI };
            pose.scale = scale * (0.3 + 0.7 * smooth(v.spawn));
            pose.pos.y += 0.025 * (t * 3.0 + v.id as f32 * 1.7).sin().abs() + 0.34 * hop + 0.06 * rec_v;
            pose.lean = -0.46 * lunge_v + 0.28 * rec_v;
            pose.squash = 1.0 - 0.08 * lunge_v.max(0.0) + 0.12 * hop - 0.10 * rec_v;
            if idx == 0 && battle.outcome.is_none() {
                pose.lean += 0.07;
                pose.pos.x += dir * 0.06;
            }
            let reach = match v.kind {
                UnitKind::Toy(ToyKind::Cannon) => 0.25,
                UnitKind::Mouse(MouseKind::King) => 0.74,
                _ => 0.58,
            };
            pose.pos.x += dir * reach * lunge_v - dir * 0.24 * rec_v;
            if spin < 1.0 {
                pose.yaw += TAU * 2.0 * smooth(spin);
                pose.pos.y += 0.55 * bump(spin);
            }
            if cheer == Some(side) {
                pose.pos.y += 0.30 * (t * 8.0 + v.id as f32).sin().abs();
            }
            pose.tint = mix3(base_tint, [1.9, 1.25, 1.15], v.flash);
            pose.tint = mix3(
                pose.tint,
                if side == Side::Toys {
                    [0.85, 1.65, 0.95]
                } else {
                    [1.6, 0.8, 0.7]
                },
                v.glow * 0.7,
            );
            pose.tint = mix3(pose.tint, [1.55, 1.32, 0.62], hop * 0.6);
            pose.emissive = 0.06 + 0.55 * v.flash + 0.32 * v.glow + 0.32 * hop;
            self.draw_pose(mesh, &pose, true);
            if let UnitKind::Toy(k) = v.kind {
                self.draw_toy_extras(k, &pose);
                let carried = match unit.trinket {
                    Some(Trinket::Bubble) if !unit.bubble => None,
                    Some(Trinket::Cracker) if !unit.cracker => None,
                    other => other,
                };
                self.draw_unit_ornaments(pose.pos, unit.star, false, carried, pose.scale);
            }
            if unit.bubble {
                let h = unit_height(v.kind) * scale;
                let model = Mat4::from_translation(pose.pos + Vec3::Y * (h * 0.5))
                    * Mat4::from_scale(Vec3::new(h * 0.38, h * 0.58, h * 0.38));
                self.renderer.draw_translucent(
                    &self.meshes.ball,
                    model,
                    Trinket::Bubble.color(),
                    1.0,
                    0.24 + 0.06 * (t * 5.0).sin(),
                );
            }
        }
        for g in &self.ghosts {
            let (mesh, tint) = self.unit_mesh(g.kind);
            let u = g.age / 0.7;
            let toy = matches!(g.kind, UnitKind::Toy(_));
            let mut pose = Pose::at(Vec3::new(g.x, FLOOR_Y + 0.55 * bump(u * 1.2), 0.0));
            pose.yaw = if toy { 0.0 } else { PI };
            pose.lean = 1.55 * smooth(u * 1.6);
            pose.scale = g.scale * (1.0 - smooth((u - 0.55) / 0.45));
            pose.tint = mix3(tint, [0.55, 0.55, 0.68], u);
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
            let k = 1.0 - (-4.2 * raw_dt).exp();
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

        // --- Warm Christmas Eve Fireside Lighting (Golden Hearth vs Moonlit Frost) ---
        let fire_flicker = 0.90 + 0.08 * (t * 6.7).sin() + 0.05 * (t * 11.3).cos();
        let heat = 1.0 - self.ease;
        let env = LightingEnv {
            clear_color: [0.03, 0.03, 0.07],
            fog_color: [0.04, 0.035, 0.07],
            light_dir: Vec3::new(-0.28, 0.86, 0.52).normalize(),
            key_color: [0.96, 0.84, 0.70],
            sky_color: [0.38, 0.44, 0.68],
            ground_color: [0.32, 0.19, 0.13],
            point_pos: [
                // 0: Crackling fireplace hearth glow
                Vec3::new(FIRE_X, 1.35, scene::WALL_Z + 1.55),
                // 1: Warm golden theatrical pool over the toy vanguard
                Vec3::new(toy_x(2.0), 3.3, 1.8),
                // 2: Cool moonlit/battle pool over the mouse army
                Vec3::new(mouse_x(2.4), 2.9, 1.7),
                // 3: Heirloom toyshop gallery showcase light (dims dramatically during Battle!)
                Vec3::new(shelf_x(2), SHELF_Y + 2.1, SHELF_Z + 1.5),
            ],
            point_col: [
                [1.35 * fire_flicker, 0.72 * fire_flicker, 0.24 * fire_flicker],
                [1.08 + 0.18 * heat, 0.86 + 0.10 * heat, 0.56],
                [0.42 + 0.36 * heat, 0.48 + 0.08 * heat, 0.82 - 0.28 * heat],
                [
                    0.85 * (1.0 - heat * 0.72),
                    0.68 * (1.0 - heat * 0.72),
                    0.38 * (1.0 - heat * 0.72),
                ],
            ],
        };
        self.renderer
            .begin_frame_env(target_w as i32, target_h as i32, &env, view_proj, cam_pos);

        let r = &self.renderer;
        let m = &self.meshes;
        r.draw_mesh(&m.room, Mat4::IDENTITY, WHITE, 0.18, 0.0);
        // Glowing moonlit winter-night window panes
        r.draw_mesh(&m.window_panes, Mat4::IDENTITY, [0.95, 1.0, 1.15], 0.0, 0.70);

        // Twinkling tree bulbs & parlor garland fairy lights
        for (i, (pos, ci)) in self.tree_bulbs.iter().enumerate() {
            let c = scene::BULB_COLORS[*ci];
            let tw = 0.78 + 0.28 * (t * 2.4 + i as f32 * 1.9).sin();
            let s = if pos.x > 5.8 && pos.y < 4.7 { 1.45 } else { 1.05 };
            let model = Mat4::from_translation(*pos) * Mat4::from_scale(Vec3::splat(s));
            r.draw_mesh(&m.bulb, model, [c[0] * tw, c[1] * tw, c[2] * tw], 0.0, 1.0);
        }

        // Animated flickering fireplace flames, mantel candles, and gallery brass sconces
        for (i, &(pos, size, hearth)) in self.flame_spots.iter().enumerate() {
            let p = i as f32 * 2.13;
            let sway = (t * (if hearth { 9.5 } else { 5.2 }) + p).sin() * 0.16;
            let stretch = 1.0 + 0.24 * (t * (if hearth { 12.0 } else { 6.8 }) + p * 1.7).cos();
            let tint = if hearth {
                [1.45, 0.96 + 0.18 * (t * 8.0 + p).sin(), 0.38]
            } else {
                [1.35, 1.08, 0.45]
            };
            let model = Mat4::from_translation(pos)
                * Mat4::from_rotation_z(sway)
                * Mat4::from_scale(Vec3::new(size, size * stretch, size));
            r.draw_mesh(&m.flame, model, tint, 0.0, 1.0);
        }

        // Spinning golden Christmas tree topper star (cleanly clear of top-right UI!)
        let star = Mat4::from_translation(scene::tree_top())
            * Mat4::from_rotation_y(t * 0.75)
            * Mat4::from_scale(Vec3::splat(1.75 + 0.10 * (t * 4.0).sin()));
        r.draw_mesh(&m.star, star, [1.4, 1.15, 0.45], 0.0, 1.0);

        // Glowing Hearts floating cleanly side-by-side over the carved Toy Chest on the left!
        for i in 0..START_HEARTS {
            let alive = i < self.run.hearts;
            let base = Vec3::new(CHEST_X + 0.08, 1.24 + 0.05 * (t * 2.3 + i as f32 * 1.2).sin(), 0.0);
            let pos = base + self.cam_right * ((i as f32 - 1.0) * 0.40);
            let model = self.facing(pos, if alive { 0.92 } else { 0.62 });
            r.draw_mesh(
                &m.heart,
                model,
                if alive { [1.45, 0.22, 0.32] } else { [0.22, 0.22, 0.30] },
                0.0,
                if alive { 0.95 } else { 0.3 },
            );
        }

        let phase = self.run.phase;
        let in_battle = matches!(phase, Phase::Battle | Phase::Aftermath { .. } | Phase::GameOver { .. })
            && self.run.battle.is_some();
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
                ShotKind::Ball => r.draw_mesh(
                    &m.ball,
                    Mat4::from_translation(pos) * Mat4::from_scale(Vec3::splat(0.15)),
                    [0.14, 0.14, 0.16],
                    0.65,
                    0.15,
                ),
                ShotKind::Cheese => r.draw_mesh(
                    &m.cheese,
                    Mat4::from_translation(pos) * Mat4::from_rotation_z(t * 14.0) * Mat4::from_scale(Vec3::splat(1.35)),
                    WHITE,
                    0.2,
                    0.4,
                ),
                ShotKind::Bullet => r.draw_mesh(
                    &m.ball,
                    Mat4::from_translation(pos) * Mat4::from_scale(Vec3::splat(0.075)),
                    [1.5, 1.25, 0.55],
                    0.0,
                    1.0,
                ),
            }
        }

        // Parabolic synergy / buff magic orbs + glow trails.
        for b in &self.beams {
            let u = (b.age / b.dur).clamp(0.0, 1.0);
            for k in 0..4 {
                let uk = (u - k as f32 * 0.075).clamp(0.0, 1.0);
                let pos = b.from.lerp(b.to, uk) + Vec3::Y * (b.arc * (uk * PI).sin());
                let rad = (0.14 - k as f32 * 0.028) * (1.0 - 0.35 * u);
                let alpha = (1.0 - k as f32 * 0.22) * (1.0 - 0.5 * u);
                r.draw_translucent(
                    &m.ball,
                    Mat4::from_translation(pos) * Mat4::from_scale(Vec3::splat(rad.max(0.02))),
                    b.color,
                    1.0,
                    alpha,
                );
            }
        }

        // Expanding shockwave rings.
        for sw in &self.shockwaves {
            let u = (sw.age / sw.dur).clamp(0.0, 1.0);
            let rad = lerp(sw.r0, sw.r1, 1.0 - (1.0 - u) * (1.0 - u));
            let alpha = (1.0 - u).powf(1.4) * 0.85;
            let model = Mat4::from_translation(sw.pos) * Mat4::from_scale(Vec3::new(rad, 1.0, rad));
            r.draw_translucent(&m.shock_ring, model, sw.color, 1.0, alpha);
        }

        // Sweeping blade / whip / King-sweep slash crescents.
        for sl in &self.slashes {
            let u = (sl.age / sl.dur).clamp(0.0, 1.0);
            let s = sl.scale * (0.65 + 0.55 * smooth(u));
            let alpha = (1.0 - u).powf(1.2) * 0.92;
            let yaw = if sl.dir >= 0.0 { 0.0 } else { PI };
            let swing = lerp(-0.55, 0.45, u);
            let model = Mat4::from_translation(sl.pos)
                * Mat4::from_rotation_y(yaw)
                * Mat4::from_rotation_z(sl.tilt + swing)
                * Mat4::from_scale(Vec3::splat(s));
            r.draw_translucent(&m.slash, model, sl.color, 1.0, alpha);
        }

        // Ambient parlor dust motes & warm hearth embers.
        for mt in &self.motes {
            let pulse = 0.55 + 0.45 * (t * 3.0 + mt.phase).sin();
            let s = mt.scale * (0.75 + 0.35 * pulse);
            let rot = Quat::from_euler(glam::EulerRot::YXZ, t * 2.5 + mt.phase, t * 1.8, 0.0);
            let model = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, mt.pos);
            r.draw_translucent(
                &m.spark,
                model,
                mt.color,
                1.0,
                if mt.ember { 0.82 * pulse } else { 0.48 * pulse },
            );
        }

        // Confetti, fluff, sparks.
        for p in &self.sparks {
            let frac = (p.ttl / p.max_ttl).clamp(0.0, 1.0);
            let s = p.scale * (0.3 + 0.7 * frac);
            let rot = Quat::from_euler(glam::EulerRot::YXZ, t * 7.0 + p.spin_phase, t * 5.0 + p.spin_phase, 0.0);
            let model = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, p.pos);
            r.draw_mesh(&m.spark, model, p.color, 0.1, 0.85);
        }

        self.draw_markers(phase);
        view_proj
    }

    /// The line, the heirloom display gallery, and the waiting mice while the player plans.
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
            let hovered = self.hovered == Some(Target::Slot(i));
            let mut pose = Pose::at(Vec3::new(x, FLOOR_Y, 0.0));
            pose.pos.y += 0.02 * (t * 2.6 + i as f32 * 1.3).sin().abs();
            pose.squash = 1.0 + 0.18 * bump(1.0 - pop) * pop;
            pose.scale = 1.0 + 0.12 * pop;
            if marching {
                pose.pos.y += 0.18 * (t * 9.5 + i as f32 * 0.9).sin().abs();
            }
            if run.picked == Some(Pick::Slot(i)) {
                pose.pos.y += 0.22 + 0.05 * (t * 8.0).sin();
                pose.emissive = 0.30;
                pose.tint = [1.22, 1.14, 0.82];
            } else if run.picked.is_some() {
                match run.slot_action(i) {
                    SlotAction::Merge | SlotAction::Give => {
                        pose.tint = [1.32, 1.16, 0.62];
                        pose.emissive = 0.24 + 0.12 * (t * 9.0).sin();
                    }
                    SlotAction::Replace => {
                        pose.tint = [1.4, 0.7, 0.7];
                        pose.lean = 0.08 * (t * 12.0).sin();
                    }
                    _ => {}
                }
            } else if hovered {
                pose.pos.y += 0.09;
                pose.emissive = 0.20;
                pose.scale *= 1.04;
            }
            self.draw_pose(&m.toys[toy.kind.index()], &pose, true);
            self.draw_toy_extras(toy.kind, &pose);
            self.draw_unit_ornaments(
                pose.pos,
                toy.star(),
                toy.copies >= MAX_COPIES,
                member.trinket,
                pose.scale,
            );
        }

        // The mice wait their turn at the far end.
        for (i, mouse) in run.enemy.iter().enumerate() {
            let (mesh, tint) = self.unit_mesh(UnitKind::Mouse(mouse.kind));
            let hovered = self.hovered == Some(Target::Mouse(i));
            let mut pose = Pose::at(Vec3::new(mouse_x(i as f32) + AT_EASE * self.ease, FLOOR_Y, 0.0));
            pose.yaw = PI;
            pose.scale = scene::mouse_scale(mouse.kind);
            pose.tint = tint;
            pose.pos.y += 0.03 * (t * 3.4 + i as f32 * 2.1).sin().abs();
            pose.lean = 0.05 * (t * 2.0 + i as f32).sin();
            if marching {
                pose.pos.y += 0.11 * (t * 11.0 + i as f32 * 1.4).sin().abs();
            }
            if self.inspect == Some(i) || hovered {
                pose.emissive = if self.inspect == Some(i) { 0.30 } else { 0.18 };
                pose.pos.y += if self.inspect == Some(i) { 0.10 } else { 0.06 };
            }
            self.draw_pose(mesh, &pose, true);
        }

        // Things on the heirloom display gallery turn slightly toward the viewer.
        let mut toward = self.cam.offset();
        toward.y = 0.0;
        let face = -toward.z.atan2(toward.x) + 0.35;
        let deck_y = SHELF_Y + 0.055;
        if phase == Phase::Recruit {
            for slot in 0..SHELF {
                let Some(offer) = run.shelf[slot] else { continue };
                let chosen = run.picked == Some(Pick::Shelf(slot));
                let hovered = self.hovered == Some(Target::Shelf(slot)) && run.picks_left > 0;
                let spent = run.picks_left == 0;
                let mut pose = Pose::at(Vec3::new(shelf_x(slot), deck_y, SHELF_Z));
                pose.yaw = face;
                pose.scale = if chosen {
                    0.96
                } else if hovered {
                    0.90
                } else {
                    0.84
                };
                if chosen {
                    pose.pos.y += 0.14 + 0.05 * (t * 8.0).sin();
                    pose.emissive = 0.30;
                    pose.yaw += 0.25 * (t * 3.0).sin();
                } else if hovered {
                    pose.pos.y += 0.08;
                    pose.emissive = 0.18;
                }
                if offer.copies > 1 {
                    pose.tint = [1.28, 1.14, 0.72];
                    pose.emissive += 0.14;
                    let aura = Mat4::from_translation(Vec3::new(shelf_x(slot), deck_y + 0.015, SHELF_Z))
                        * Mat4::from_scale(Vec3::new(
                            0.42 + 0.03 * (t * 5.0).sin(),
                            1.0,
                            0.42 + 0.03 * (t * 5.0).sin(),
                        ));
                    self.renderer
                        .draw_translucent(&m.ring, aura, [1.5, 1.2, 0.35], 1.0, 0.85);
                }
                if spent {
                    pose.tint = [0.42, 0.42, 0.50];
                    pose.emissive = 0.0;
                }
                self.draw_pose(&m.toys[offer.kind.index()], &pose, false);
                self.draw_toy_extras(offer.kind, &pose);
            }
        } else if phase == Phase::Equip {
            // Render the 8 bespoke, iconic 3D trinket models on velvet-and-brass pedestals!
            for slot in 0..GIFTS {
                let Some(trinket) = run.gifts[slot] else { continue };
                let chosen = run.picked == Some(Pick::Shelf(slot));
                let hovered = self.hovered == Some(Target::Shelf(slot)) && run.gift_picks_left > 0;
                let spent = run.gift_picks_left == 0;
                let lift = if chosen {
                    0.22 + 0.06 * (t * 8.0).sin()
                } else if hovered {
                    0.12
                } else {
                    0.06 + 0.04 * (t * 2.4 + slot as f32 * 1.4).sin().abs()
                };
                let scale = if chosen {
                    1.38
                } else if hovered {
                    1.24
                } else {
                    1.12
                };
                let spin = if chosen {
                    t * 1.8
                } else {
                    0.38 * (t * 1.1 + slot as f32).sin()
                };
                let pos = Vec3::new(gift_x(slot), deck_y + lift, SHELF_Z);
                let model =
                    Mat4::from_translation(pos) * Mat4::from_rotation_y(spin) * Mat4::from_scale(Vec3::splat(scale));
                let dim = if spent { 0.42 } else { 1.0 };
                let emissive = if chosen {
                    0.36
                } else if hovered {
                    0.24
                } else {
                    0.14
                };
                self.renderer
                    .draw_mesh(&m.trinkets[trinket.index()], model, [dim, dim, dim], 0.42, emissive);
                // Soft color-matched pedestal glow halo under each trinket
                let c = trinket.color();
                let ring_s = if chosen { 0.46 } else { 0.38 };
                let halo_m = Mat4::from_translation(Vec3::new(gift_x(slot), deck_y + 0.015, SHELF_Z))
                    * Mat4::from_scale(Vec3::new(ring_s, 1.0, ring_s));
                self.renderer
                    .draw_translucent(&m.disc, halo_m, c, 1.0, if spent { 0.12 } else { 0.34 });
                // Extra shimmer dome around Bubble Wrap on the shelf
                if trinket == Trinket::Bubble && !spent {
                    let b_m = Mat4::from_translation(pos + Vec3::Y * (0.40 * scale))
                        * Mat4::from_scale(Vec3::splat(0.46 * scale));
                    self.renderer
                        .draw_translucent(&m.ball, b_m, c, 1.0, 0.22 + 0.06 * (t * 5.0).sin());
                }
            }
        }
    }

    /// Translucent floor markers: where a picked-up toy or trinket can go, plus hover rings.
    fn draw_markers(&self, phase: Phase) {
        let r = &self.renderer;
        let m = &self.meshes;
        let t = self.time;
        let pulse = 0.5 + 0.5 * (t * 6.0).sin();
        let floor = FLOOR_Y + 0.025;
        let run = &self.run;

        match phase {
            Phase::Recruit | Phase::Equip => {
                for i in 0..LINE_CAP {
                    let at = Vec3::new(toy_x(i as f32), floor, 0.0);
                    let action = run.slot_action(i);
                    let live = run.picked.is_some();
                    let hovered = self.hovered == Some(Target::Slot(i));
                    let (tint, alpha, size): ([f32; 3], f32, f32) = match action {
                        SlotAction::Place | SlotAction::Swap | SlotAction::Squeeze if live => {
                            ([0.42, 1.25, 0.65], 0.55 + 0.30 * pulse, 0.52)
                        }
                        SlotAction::Merge | SlotAction::Give => ([1.38, 1.10, 0.30], 0.65 + 0.30 * pulse, 0.56),
                        SlotAction::Replace => ([1.38, 0.35, 0.30], 0.55 + 0.30 * pulse, 0.52),
                        SlotAction::Deselect => ([1.40, 1.25, 0.78], 0.92, 0.56),
                        _ if hovered => ([1.35, 1.15, 0.55], 0.55, 0.50),
                        _ if run.line[i].is_none() => ([1.0, 0.90, 0.65], 0.16, 0.44),
                        _ => continue,
                    };
                    let model = Mat4::from_translation(at) * Mat4::from_scale(Vec3::new(size, 1.0, size));
                    r.draw_translucent(&m.ring, model, tint, 1.0, alpha);
                    let wants_arrow = live
                        && run.line[i].is_none()
                        && !matches!(action, SlotAction::Deselect | SlotAction::None | SlotAction::Select);
                    if wants_arrow {
                        let model = Mat4::from_translation(Vec3::new(at.x, 0.58 + 0.14 * pulse, 0.0))
                            * Mat4::from_rotation_y(t * 3.0)
                            * Mat4::from_scale(Vec3::splat(0.72));
                        r.draw_translucent(&m.arrow, model, tint, 1.0, 0.88);
                    }
                }
                // Highlight ring under picked or hovered shelf item.
                let shelf_hl = match run.picked {
                    Some(Pick::Shelf(slot)) => Some((slot, true)),
                    _ => match self.hovered {
                        Some(Target::Shelf(slot)) => Some((slot, false)),
                        _ => None,
                    },
                };
                if let Some((slot, picked)) = shelf_hl {
                    let x = if phase == Phase::Recruit {
                        shelf_x(slot)
                    } else {
                        gift_x(slot)
                    };
                    let s = if picked { 0.48 + 0.04 * pulse } else { 0.44 };
                    let model = Mat4::from_translation(Vec3::new(x, SHELF_Y + 0.075, SHELF_Z))
                        * Mat4::from_scale(Vec3::new(s, 1.0, s));
                    r.draw_translucent(
                        &m.ring,
                        model,
                        [1.45, 1.18, 0.35],
                        1.0,
                        if picked { 0.95 } else { 0.65 },
                    );
                }
            }
            Phase::Battle => {
                // Warm golden vs crimson duel spotlight under the two front combatants.
                for v in &self.viz {
                    let front = run
                        .battle
                        .as_ref()
                        .and_then(|b| b.unit(v.id))
                        .is_some_and(|(_, idx, _)| idx == 0);
                    if front {
                        let tint = if v.side == Side::Toys {
                            [1.45, 1.15, 0.32]
                        } else {
                            [1.38, 0.30, 0.28]
                        };
                        let s = 0.50 + 0.03 * pulse;
                        let model =
                            Mat4::from_translation(Vec3::new(v.x, floor, 0.0)) * Mat4::from_scale(Vec3::new(s, 1.0, s));
                        r.draw_translucent(&m.disc, model, tint, 1.0, 0.32);
                        r.draw_translucent(&m.ring, model, tint, 1.0, 0.62);
                    }
                }
            }
            _ => {}
        }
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

    {
        let st = Rc::clone(&state);
        let now_ms = now_ms.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            ev.prevent_default();
            if ev.button() == 0 && ev.is_primary() {
                st.borrow_mut()
                    .press_at(ev.offset_x() as f32, ev.offset_y() as f32, now_ms());
            }
        });
        canvas
            .add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointerdown bind failed: {e:?}"))?;
        cb.forget();
    }

    {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            if ev.is_primary() {
                st.borrow_mut()
                    .on_pointer_move(ev.offset_x() as f32, ev.offset_y() as f32);
            }
        });
        canvas
            .add_event_listener_with_callback("pointermove", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointermove bind failed: {e:?}"))?;
        cb.forget();
    }

    {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |_ev: PointerEvent| {
            st.borrow_mut().on_pointer_leave();
        });
        canvas
            .add_event_listener_with_callback("pointerleave", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointerleave bind failed: {e:?}"))?;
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
