use std::cell::RefCell;
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;
use web_sys::{Element, HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::camera::{self, CameraBeat, CameraPose, DirectorInput, TrackedShot, ViewMargins};
use crate::campaign::{Campaign, RecordOutcome};
use crate::chatter::{BubbleTone, ElfChatterInfo, SiegeChatterDirector, voice_pitch_for};
use crate::controls::{AimRelease, DirectAim};
use crate::forts::{BlockMaterial, FortId};
use crate::hints::{HintContext, HintDirector, HintId, hint_text};
use crate::hud::{self, CountUp, ElfHead, Landing, ResultsView};
use crate::prefs::Prefs;
use crate::scene;
use crate::scoring::LevelResult;
use crate::sim::{
    Ability, AmmoKind, CATAPULT_PIVOT, ELF_COM_Y, LaunchCommand, SiegeEvent, SiegePhase, SiegeSim,
};

/// Result / campaign cards ignore input for this long so a stray tap cannot skip them.
const CARD_LOCKOUT_MS: f64 = 900.0;
/// The briefing card ignores input briefly so the click that picked the fort does not dismiss it.
const INTRO_LOCKOUT_MS: f64 = 280.0;
/// Taps this soon after launch are ignored (a double-tap must not burn the ability).
const ABILITY_GUARD_MS: f64 = 260.0;
/// How long the win / loss plays out before its card appears.
const WIN_CARD_DELAY_MS: f64 = 1700.0;
const LOSS_CARD_DELAY_MS: f64 = 1100.0;
/// Sim speed while fast-forwarding a collapse.
const FAST_FORWARD: u32 = 3;
/// Engine fanfares are named after bowling; these are what they mean here.
const VICTORY_STING: FanfareKind = FanfareKind::Strike;
const DEFEAT_STING: FanfareKind = FanfareKind::Gutter;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Card {
    None,
    Intro,
    Results,
    Forts,
    Complete,
}

/// Floating "+500 BONK!" text spawned from `SiegeEvent::ScorePopup`.
struct ScorePopupFx {
    pos: Vec2,
    pts: u32,
    tag: &'static str,
    age: f32,
}

const POPUP_LIFE: f32 = 1.7;

struct SnowParticle {
    pos: Vec3,
    fall_speed: f32,
    drift_phase: f32,
}

struct DebrisParticle {
    pos: Vec3,
    vel: Vec3,
    color: [f32; 3],
    scale: f32,
    ttl: f32,
    max_ttl: f32,
    gravity: f32,
    spin_phase: f32,
    emissive: f32,
}

/// Soft translucent ball: projectile trails, impact snow bursts, KO poofs.
struct Puff {
    pos: Vec3,
    vel: Vec3,
    color: [f32; 3],
    size0: f32,
    size1: f32,
    alpha: f32,
    ttl: f32,
    max_ttl: f32,
}

struct Crater {
    x: f32,
    radius: f32,
    scorched: bool,
}

struct FlyingHelmet {
    pos: Vec3,
    vel: Vec3,
    rot_z: f32,
    ang_vel: f32,
    ttl: f32,
}

struct BlastRing {
    pos: Vec2,
    max_radius: f32,
    ttl: f32,
    max_ttl: f32,
}

struct GpuGuides {
    dash_outer: GpuMesh,
    dash_inner: GpuMesh,
    tip_outer: GpuMesh,
    tip_inner: GpuMesh,
    ghost_dot: GpuMesh,
}

/// How a material throws debris when it is hit or broken.
struct DebrisStyle {
    palette: &'static [[f32; 3]],
    /// Chunks on a break (impacts use fewer).
    count: usize,
    scale: (f32, f32),
    speed: f32,
    gravity: f32,
    emissive: f32,
    /// Soft snow / sugar puffs thrown up with the chunks.
    puffs: usize,
}

/// Per-fort time of day so the forts do not all look the same.
struct SkyPreset {
    clear: [f32; 3],
    fog: [f32; 3],
    key: [f32; 3],
    sky: [f32; 3],
    ground: [f32; 3],
    light_dir: [f32; 3],
    /// Aurora ribbon opacity (0 = daytime, none).
    aurora: f32,
    aurora_tint: [f32; 3],
    /// Brightness of the moon / stars / lamp bulbs.
    stars: f32,
}

const SKIES: [SkyPreset; 6] = [
    // Crisp frosty morning.
    SkyPreset {
        clear: [0.46, 0.68, 0.92],
        fog: [0.66, 0.80, 0.95],
        key: [1.08, 1.02, 0.94],
        sky: [0.62, 0.78, 1.0],
        ground: [0.34, 0.40, 0.56],
        light_dir: [-0.36, 0.84, 0.40],
        aurora: 0.0,
        aurora_tint: [0.24, 0.96, 0.70],
        stars: 0.25,
    },
    // Golden afternoon.
    SkyPreset {
        clear: [0.93, 0.66, 0.42],
        fog: [0.96, 0.78, 0.60],
        key: [1.16, 0.92, 0.66],
        sky: [0.86, 0.70, 0.62],
        ground: [0.40, 0.30, 0.34],
        light_dir: [-0.62, 0.52, 0.36],
        aurora: 0.0,
        aurora_tint: [1.0, 0.70, 0.40],
        stars: 0.3,
    },
    // Pink dusk.
    SkyPreset {
        clear: [0.56, 0.36, 0.60],
        fog: [0.70, 0.50, 0.70],
        key: [1.06, 0.80, 0.84],
        sky: [0.66, 0.52, 0.86],
        ground: [0.28, 0.22, 0.42],
        light_dir: [0.46, 0.58, 0.44],
        aurora: 0.12,
        aurora_tint: [1.0, 0.56, 0.80],
        stars: 0.6,
    },
    // Blue twilight.
    SkyPreset {
        clear: [0.07, 0.14, 0.32],
        fog: [0.10, 0.18, 0.36],
        key: [1.02, 0.96, 0.90],
        sky: [0.42, 0.62, 0.92],
        ground: [0.18, 0.24, 0.40],
        light_dir: [-0.32, 0.86, 0.42],
        aurora: 0.22,
        aurora_tint: [0.42, 0.68, 1.0],
        stars: 0.95,
    },
    // Aurora midnight.
    SkyPreset {
        clear: [0.02, 0.07, 0.15],
        fog: [0.04, 0.12, 0.20],
        key: [0.82, 0.98, 0.96],
        sky: [0.24, 0.62, 0.66],
        ground: [0.10, 0.20, 0.30],
        light_dir: [0.20, 0.88, 0.40],
        aurora: 0.46,
        aurora_tint: [0.24, 0.98, 0.66],
        stars: 1.0,
    },
    // Blood-moon gale.
    SkyPreset {
        clear: [0.17, 0.05, 0.10],
        fog: [0.26, 0.09, 0.14],
        key: [1.10, 0.74, 0.62],
        sky: [0.62, 0.30, 0.40],
        ground: [0.24, 0.12, 0.20],
        light_dir: [-0.50, 0.62, 0.48],
        aurora: 0.34,
        aurora_tint: [1.0, 0.26, 0.38],
        stars: 0.9,
    },
];

/// A DOM node that is only touched when its content really changes.
struct Dom {
    el: Element,
    html: String,
    class: String,
    style: String,
}

impl Dom {
    fn new(el: Element) -> Self {
        Self {
            el,
            html: String::from("\u{0}"),
            class: String::from("\u{0}"),
            style: String::from("\u{0}"),
        }
    }

    fn set_html(&mut self, html: &str) -> bool {
        if self.html == html {
            return false;
        }
        self.el.set_inner_html(html);
        self.html.clear();
        self.html.push_str(html);
        true
    }

    fn set_class(&mut self, class: &str) {
        if self.class != class {
            // Attribute, not `className`: that property is read-only on SVG elements.
            let _ = self.el.set_attribute("class", class);
            self.class.clear();
            self.class.push_str(class);
        }
    }

    fn set_style(&mut self, style: &str) {
        if self.style != style {
            let _ = self.el.set_attribute("style", style);
            self.style.clear();
            self.style.push_str(style);
        }
    }
}

struct Ui {
    fort_btn: Dom,
    elves: Dom,
    score: Dom,
    best: Dom,
    wind: Dom,
    goal: Dom,
    aim: Dom,
    aim_angle: Dom,
    aim_power: Dom,
    aim_fill: Dom,
    aim_note: Dom,
    sling: Dom,
    sling_band: Element,
    sling_anchor: Element,
    sling_knob: Element,
    sling_arrow: Element,
    pops: Dom,
    bubbles: Dom,
    hint: Dom,
    gesture: Dom,
    rack: Dom,
    caption: Dom,
    action: Dom,
    keys: Dom,
    cards: Dom,
    mute_btn: Option<HtmlElement>,
}

const UI_SKELETON: &str = r#"
<div class="siege-stat" id="siege-stat">
  <div class="siege-elves" id="siege-elves" title="Garrison"></div>
  <div class="siege-score"><b id="siege-score-val">0</b><small id="siege-score-best"></small></div>
  <div class="siege-wind" id="siege-wind" title="Wind for this shot"></div>
  <div class="siege-goal" id="siege-goal"></div>
</div>
<svg class="siege-sling" id="siege-sling" aria-hidden="true">
  <line id="siege-sling-arrow" class="siege-sling-arrow" x1="0" y1="0" x2="0" y2="0"></line>
  <line id="siege-sling-band" class="siege-sling-band" x1="0" y1="0" x2="0" y2="0"></line>
  <circle id="siege-sling-anchor" class="siege-sling-anchor" cx="0" cy="0" r="14"></circle>
  <circle id="siege-sling-knob" class="siege-sling-knob" cx="0" cy="0" r="13"></circle>
</svg>
<div class="siege-aim" id="siege-aim">
  <div class="siege-aim-nums"><span><b id="siege-aim-angle">40&deg;</b><small>angle</small></span><span><b id="siege-aim-power">55%</b><small>power</small></span></div>
  <div class="siege-gauge"><i id="siege-aim-fill"></i></div>
  <div class="siege-aim-note" id="siege-aim-note"></div>
</div>
<div class="siege-pops" id="siege-pops" aria-hidden="true"></div>
<div class="siege-gesture" id="siege-gesture" aria-hidden="true"></div>
<div class="siege-hint" id="siege-hint" data-act="hint" data-on="down"></div>
<div class="siege-dock">
  <div class="siege-caption" id="siege-caption"></div>
  <div class="siege-rack" id="siege-rack" role="toolbar" aria-label="Ammo"></div>
</div>
<button type="button" class="siege-action" id="siege-action" data-act="action" data-on="down"></button>
<div class="siege-keys" id="siege-keys">
  <span><kbd>&uarr;</kbd><kbd>&darr;</kbd> angle</span>
  <span><kbd>&larr;</kbd><kbd>&rarr;</kbd> power</span>
  <span><kbd>Shift</kbd> big steps</span>
  <span><kbd>Space</kbd> fire / ability</span>
  <span><kbd>1</kbd>-<kbd>4</kbd> ammo</span>
  <span><kbd>R</kbd> retry</span>
</div>
<div class="siege-cards" id="siege-cards"></div>
"#;

struct PendingResult {
    result: LevelResult,
    outcome: RecordOutcome,
    previous_best: Option<u32>,
    show_at_ms: f64,
}

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    ui: Ui,
    renderer: Renderer,
    audio: SynthAudio,

    // GPU meshes
    world_mesh: GpuMesh,
    fort_pad_mesh: GpuMesh,
    lights_mesh: GpuMesh,
    aurora_mesh: GpuMesh,
    catapult_base: GpuMesh,
    catapult_arm: GpuMesh,
    wind_pole: GpuMesh,
    wind_pennant: GpuMesh,
    gingerbread_mesh: GpuMesh,
    ice_mesh: GpuMesh,
    candy_beam_mesh: GpuMesh,
    fruitcake_mesh: GpuMesh,
    marshmallow_mesh: GpuMesh,
    ornament_keg_mesh: GpuMesh,
    bedrock_mesh: GpuMesh,
    snowcap_mesh: GpuMesh,
    iron_mesh: GpuMesh,
    crack_mesh: GpuMesh,
    snowball_mesh: GpuMesh,
    bomb_mesh: GpuMesh,
    icicle_mesh: GpuMesh,
    splitter_mesh: GpuMesh,
    fragment_mesh: GpuMesh,
    elf_meshes: [GpuMesh; 5],
    helmet_mesh: GpuMesh,
    dizzy_star_mesh: GpuMesh,
    blast_ring_mesh: GpuMesh,
    guides: GpuGuides,
    snow_mesh: GpuMesh,
    debris_mesh: GpuMesh,
    puff_mesh: GpuMesh,
    crater_mesh: GpuMesh,
    flag_mesh: GpuMesh,
    ground_ring_mesh: GpuMesh,

    // Game state
    sim: SiegeSim,
    aim: DirectAim,
    campaign: Campaign,
    prefs: Prefs,
    hints: HintDirector,
    chatter: SiegeChatterDirector,
    timestep: FixedTimestep,
    now_ms: f64,
    last_time_ms: Option<f64>,
    launch_ms: f64,
    touch: bool,

    // Flow
    card: Card,
    card_since_ms: f64,
    pending_result: Option<PendingResult>,
    shown_result: Option<PendingResult>,
    result_count: CountUp,
    stars_chimed: u8,
    score_count: CountUp,
    fort_materials: Vec<BlockMaterial>,
    /// Per block: is this a static rock whose top is open to the sky (and so carries a snow drift)?
    rock_caps: Vec<bool>,

    // Shot bookkeeping
    popups: Vec<ScorePopupFx>,
    /// Fort footprint when the current shot was fired (for the short / long callout).
    shot_bounds: (f32, f32),
    landing: Option<(Landing, Vec2)>,
    saw_first_impact: bool,
    /// Points the camera must keep on screen for the rest of this shot.
    keep_points: Vec<Vec2>,
    shot_hit_fort: bool,
    post_shot_hold: f32,
    settling_for: f32,
    ff_hold: bool,
    ff_key: bool,
    ff_latch: bool,
    recent_breaks: Vec<f32>,
    avalanche_cooldown: f32,
    trail_timer: f32,

    // Cinematic camera & particles
    cam: CameraPose,
    cam_shake: f32,
    action_focus: Vec2,
    view_proj: Mat4,
    slowmo_timer: f32,
    slowmo_cooldown: f32,
    snow: Vec<SnowParticle>,
    debris: Vec<DebrisParticle>,
    puffs: Vec<Puff>,
    craters: Vec<Crater>,
    flying_helmets: Vec<FlyingHelmet>,
    blast_rings: Vec<BlastRing>,
    elf_slump: Vec<f32>,
    fx_rng: Rng,
}

fn js_get(obj: &JsValue, key: &str) -> JsValue {
    js_sys::Reflect::get(obj, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
}

/// Whether this looks like a touch-first device (decides hint wording; CSS handles layout).
fn detect_touch(window: &Window) -> bool {
    let nav = js_get(window.as_ref(), "navigator");
    js_get(&nav, "maxTouchPoints").as_f64().unwrap_or(0.0) > 0.0
}

fn storage_get(window: &Window, key: &str) -> Option<String> {
    window.local_storage().ok().flatten()?.get_item(key).ok().flatten()
}

fn storage_set(window: &Window, key: &str, value: &str) {
    if let Ok(Some(storage)) = window.local_storage() {
        let _ = storage.set_item(key, value);
    }
}

const SPEAKER_ON: &str = "<svg viewBox=\"0 0 20 20\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M3 8v4h3l4 3V5L6 8H3z\" fill=\"currentColor\"/><path d=\"M13 7.5a3.5 3.5 0 0 1 0 5M15.2 5.2a6.6 6.6 0 0 1 0 9.6\"/></svg>";
const SPEAKER_OFF: &str = "<svg viewBox=\"0 0 20 20\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M3 8v4h3l4 3V5L6 8H3z\" fill=\"currentColor\"/><path d=\"M13.5 7.5l4 5M17.5 7.5l-4 5\"/></svg>";

impl AppState {
    fn new(window: Window, canvas: HtmlCanvasElement) -> Result<Self, String> {
        let document = window
            .document()
            .ok_or_else(|| "window has no document".to_string())?;
        let body = document.body().ok_or_else(|| "document has no body".to_string())?;
        // Siege-specific HUD skin: hides the shared template's generic widgets (see style.css).
        body.set_class_name("toy-page toy-siege");

        let root = document
            .create_element("div")
            .map_err(|e| format!("create siege-ui failed: {e:?}"))?;
        root.set_id("siege-ui");
        root.set_inner_html(UI_SKELETON);
        body.append_child(&root)
            .map_err(|e| format!("append siege-ui failed: {e:?}"))?;

        let by_id = |id: &str| -> Result<Element, String> {
            document
                .get_element_by_id(id)
                .ok_or_else(|| format!("missing #{id}"))
        };

        // Fort button lives in the shared top bar, next to the Arcade link.
        let fort_btn = document
            .create_element("button")
            .map_err(|e| format!("create fort button failed: {e:?}"))?;
        fort_btn.set_id("siege-fort-btn");
        let _ = fort_btn.set_attribute("type", "button");
        let _ = fort_btn.set_attribute("class", "pill-btn siege-fort-btn");
        let _ = fort_btn.set_attribute("data-act", "forts");
        let _ = fort_btn.set_attribute("title", "Choose a fort");
        if let Ok(Some(left)) = document.query_selector(".toy-topbar-left") {
            let _ = left.append_child(&fort_btn);
            if let Ok(Some(back)) = left.query_selector("a.pill-btn") {
                back.set_inner_html("&larr;<span class=\"siege-wide\">&nbsp;Arcade</span>");
                let _ = back.set_attribute("aria-label", "Back to the arcade");
            }
        }
        if let Some(reset) = document.get_element_by_id("btn-reset") {
            reset.set_inner_html("&#8635;<span class=\"siege-wide\">&nbsp;Retry</span>");
            let _ = reset.set_attribute("aria-label", "Retry this fort");
            let _ = reset.set_attribute("title", "Retry this fort (R)");
        }
        // The shared speech-bubble layer is reused for elf chatter.
        let bubbles = by_id("hud-bubbles")?;
        let _ = bubbles.remove_attribute("hidden");
        bubbles.set_inner_html("");

        let ui = Ui {
            fort_btn: Dom::new(fort_btn),
            elves: Dom::new(by_id("siege-elves")?),
            score: Dom::new(by_id("siege-score-val")?),
            best: Dom::new(by_id("siege-score-best")?),
            wind: Dom::new(by_id("siege-wind")?),
            goal: Dom::new(by_id("siege-goal")?),
            aim: Dom::new(by_id("siege-aim")?),
            aim_angle: Dom::new(by_id("siege-aim-angle")?),
            aim_power: Dom::new(by_id("siege-aim-power")?),
            aim_fill: Dom::new(by_id("siege-aim-fill")?),
            aim_note: Dom::new(by_id("siege-aim-note")?),
            sling: Dom::new(by_id("siege-sling")?),
            sling_band: by_id("siege-sling-band")?,
            sling_anchor: by_id("siege-sling-anchor")?,
            sling_knob: by_id("siege-sling-knob")?,
            sling_arrow: by_id("siege-sling-arrow")?,
            pops: Dom::new(by_id("siege-pops")?),
            bubbles: Dom::new(bubbles),
            hint: Dom::new(by_id("siege-hint")?),
            gesture: Dom::new(by_id("siege-gesture")?),
            rack: Dom::new(by_id("siege-rack")?),
            caption: Dom::new(by_id("siege-caption")?),
            action: Dom::new(by_id("siege-action")?),
            keys: Dom::new(by_id("siege-keys")?),
            cards: Dom::new(by_id("siege-cards")?),
            mute_btn: document
                .get_element_by_id("btn-mute")
                .and_then(|e| e.dyn_into::<HtmlElement>().ok()),
        };

        let renderer = Renderer::from_canvas(&canvas)?;
        let up = |m: engine::mesh::MeshData| renderer.upload_mesh(&m);
        let world_mesh = up(scene::build_siege_world())?;
        let fort_pad_mesh = up(scene::build_fort_pad_unit())?;
        let lights_mesh = up(scene::build_siege_lights())?;
        let aurora_mesh = up(scene::build_siege_aurora())?;
        let catapult_base = up(scene::build_catapult_base())?;
        let catapult_arm = up(scene::build_catapult_arm())?;
        let wind_pole = up(scene::build_wind_pole())?;
        let wind_pennant = up(scene::build_wind_pennant())?;
        let gingerbread_mesh = up(scene::build_gingerbread_unit_block())?;
        let ice_mesh = up(scene::build_ice_unit_block())?;
        let candy_beam_mesh = up(scene::build_candy_unit_beam())?;
        let fruitcake_mesh = up(scene::build_fruitcake_stone_unit_block())?;
        let marshmallow_mesh = up(scene::build_marshmallow_unit_block())?;
        let ornament_keg_mesh = up(scene::build_ornament_keg_unit())?;
        let bedrock_mesh = up(scene::build_bedrock_unit_block())?;
        let snowcap_mesh = up(scene::build_bedrock_snowcap_unit())?;
        let iron_mesh = up(scene::build_iron_unit())?;
        let crack_mesh = up(scene::build_crack_overlay_unit())?;
        let snowball_mesh = up(scene::build_snowball_projectile())?;
        let bomb_mesh = up(scene::build_ornament_bomb_projectile())?;
        let icicle_mesh = up(scene::build_icicle_projectile())?;
        let splitter_mesh = up(scene::build_splitter_projectile())?;
        let fragment_mesh = up(scene::build_splitter_fragment())?;
        let elf_meshes = [
            up(scene::build_garrison_elf(0))?,
            up(scene::build_garrison_elf(1))?,
            up(scene::build_garrison_elf(2))?,
            up(scene::build_garrison_elf(3))?,
            up(scene::build_garrison_elf(4))?,
        ];
        let helmet_mesh = up(scene::build_captain_helmet())?;
        let dizzy_star_mesh = up(scene::build_dizzy_star())?;
        let blast_ring_mesh = up(scene::build_blast_ring())?;
        let g = scene::build_siege_guides();
        let guides = GpuGuides {
            dash_outer: renderer.upload_mesh(&g.dash_outer)?,
            dash_inner: renderer.upload_mesh(&g.dash_inner)?,
            tip_outer: renderer.upload_mesh(&g.tip_outer)?,
            tip_inner: renderer.upload_mesh(&g.tip_inner)?,
            ghost_dot: renderer.upload_mesh(&g.ghost_dot)?,
        };
        let snow_mesh = up(scene::build_snowflake())?;
        let debris_mesh = up(scene::build_debris_chunk())?;
        let puff_mesh = up(scene::build_puff())?;
        let crater_mesh = up(scene::build_crater_decal())?;
        let flag_mesh = up(scene::build_landing_flag())?;
        let ground_ring_mesh = up(scene::build_ground_ring())?;

        let mut snow_rng = Rng::new(2026_2512);
        let mut snow = Vec::with_capacity(150);
        for _ in 0..150 {
            snow.push(SnowParticle {
                pos: Vec3::new(
                    snow_rng.range_f32(-24.0, 42.0),
                    snow_rng.range_f32(0.4, 15.0),
                    snow_rng.range_f32(-14.0, 7.0),
                ),
                fall_speed: snow_rng.range_f32(0.70, 1.55),
                drift_phase: snow_rng.range_f32(0.0, std::f32::consts::TAU),
            });
        }

        let campaign = Campaign::decode_or_new(storage_get(&window, Campaign::STORAGE_KEY).as_deref());
        let prefs = Prefs::decode_or_default(storage_get(&window, Prefs::STORAGE_KEY).as_deref());
        let touch = detect_touch(&window);
        let mut audio = SynthAudio::new();
        if prefs.muted && !audio.is_muted() {
            audio.toggle_mute();
        }
        let sim = SiegeSim::new(2026);
        let start_pose = CameraPose {
            pos: Vec3::new(sim.fort_center_x() - 2.0, 6.0, 26.0),
            target: Vec3::new(sim.fort_center_x(), 3.0, 0.0),
            fov_y_deg: 46.0,
        };

        let mut state = Self {
            window,
            canvas,
            ui,
            renderer,
            audio,
            world_mesh,
            fort_pad_mesh,
            lights_mesh,
            aurora_mesh,
            catapult_base,
            catapult_arm,
            wind_pole,
            wind_pennant,
            gingerbread_mesh,
            ice_mesh,
            candy_beam_mesh,
            fruitcake_mesh,
            marshmallow_mesh,
            ornament_keg_mesh,
            bedrock_mesh,
            snowcap_mesh,
            iron_mesh,
            crack_mesh,
            snowball_mesh,
            bomb_mesh,
            icicle_mesh,
            splitter_mesh,
            fragment_mesh,
            elf_meshes,
            helmet_mesh,
            dizzy_star_mesh,
            blast_ring_mesh,
            guides,
            snow_mesh,
            debris_mesh,
            puff_mesh,
            crater_mesh,
            flag_mesh,
            ground_ring_mesh,
            sim,
            aim: DirectAim::new(),
            campaign,
            prefs,
            hints: HintDirector::new(prefs.hints_seen),
            chatter: SiegeChatterDirector::new(2026_1225),
            timestep: FixedTimestep::new(crate::sim::STEP_DT),
            now_ms: 0.0,
            last_time_ms: None,
            launch_ms: -10_000.0,
            touch,
            card: Card::None,
            card_since_ms: 0.0,
            pending_result: None,
            shown_result: None,
            result_count: CountUp::new(0),
            stars_chimed: 0,
            score_count: CountUp::new(0),
            fort_materials: Vec::new(),
            rock_caps: Vec::new(),
            popups: Vec::new(),
            shot_bounds: (0.0, 0.0),
            landing: None,
            saw_first_impact: false,
            keep_points: Vec::new(),
            shot_hit_fort: false,
            post_shot_hold: 0.0,
            settling_for: 0.0,
            ff_hold: false,
            ff_key: false,
            ff_latch: false,
            recent_breaks: Vec::new(),
            avalanche_cooldown: 0.0,
            trail_timer: 0.0,
            cam: start_pose,
            cam_shake: 0.0,
            action_focus: Vec2::new(0.0, 2.8),
            view_proj: Mat4::IDENTITY,
            slowmo_timer: 0.0,
            slowmo_cooldown: 0.0,
            snow,
            debris: Vec::with_capacity(260),
            puffs: Vec::with_capacity(160),
            craters: Vec::with_capacity(12),
            flying_helmets: Vec::with_capacity(6),
            blast_rings: Vec::with_capacity(8),
            elf_slump: Vec::new(),
            fx_rng: Rng::new(2026_999),
        };
        state.sync_mute_button();
        // Resume on the fort last played (if it is still unlocked).
        let start = FortId::from_index(state.prefs.last_fort)
            .filter(|f| state.campaign.is_unlocked(*f))
            .unwrap_or(FortId::ALL[0]);
        state.select_fort(start, true);
        // Start on the establishing shot rather than easing in from nowhere.
        state.cam = state.desired_camera(0.0);
        Ok(state)
    }

    // ---- Small helpers ----------------------------------------------------------------------

    fn viewport(&self) -> (f32, f32) {
        (
            self.canvas.client_width().max(1) as f32,
            self.canvas.client_height().max(1) as f32,
        )
    }

    /// Height in px of the HUD stack at the top of the screen (mirrors the CSS breakpoints:
    /// phones stack three rows, tablets two, desktops fold the stats into the top bar).
    fn hud_top_px(&self) -> f32 {
        let w = self.viewport().0;
        if w < 700.0 {
            126.0
        } else if w < 1000.0 {
            88.0
        } else {
            80.0
        }
    }

    /// Height in px taken by the ammo dock at the bottom.
    fn dock_px(&self) -> f32 {
        if self.viewport().1 < 480.0 { 74.0 } else { 100.0 }
    }

    fn save_prefs(&mut self) {
        self.prefs.hints_seen = self.hints.seen_mask();
        self.prefs.muted = self.audio.is_muted();
        self.prefs.last_fort = self.sim.fort.index();
        storage_set(&self.window, Prefs::STORAGE_KEY, &self.prefs.encode());
    }

    fn elf_chatter_snapshot(&self) -> Vec<ElfChatterInfo> {
        self.sim
            .elves
            .iter()
            .map(|e| ElfChatterInfo {
                id: e.id,
                name: e.name,
                kind: e.kind,
                helmet_intact: e.helmet_intact,
                x: e.pos.x,
                knocked: e.knocked,
            })
            .collect()
    }

    /// Distinct materials standing in the fort right now, in first-seen order.
    fn scan_materials(&self) -> Vec<BlockMaterial> {
        let mut out: Vec<BlockMaterial> = Vec::new();
        for b in &self.sim.blocks {
            if !b.destroyed && !out.contains(&b.material) {
                out.push(b.material);
            }
        }
        out
    }

    /// Which static rocks have an exposed top: no other rock sitting on most of it.
    fn scan_rock_caps(&self) -> Vec<bool> {
        let blocks = &self.sim.blocks;
        blocks
            .iter()
            .map(|b| {
                if !b.is_static() || b.angle.abs() > 0.5 {
                    return false;
                }
                let top = b.pos.y + b.half.y;
                let mut covered = 0.0_f32;
                for o in blocks {
                    if !o.is_static() || std::ptr::eq(o, b) {
                        continue;
                    }
                    let (o_lo, o_hi) = (o.pos.y - o.half.y, o.pos.y + o.half.y);
                    if o_lo < top + 0.12 && o_hi > top + 0.12 {
                        let overlap = (b.pos.x + b.half.x).min(o.pos.x + o.half.x)
                            - (b.pos.x - b.half.x).max(o.pos.x - o.half.x);
                        covered += overlap.max(0.0);
                    }
                }
                covered < b.half.x * 2.0 * 0.6
            })
            .collect()
    }

    /// Bounds of everything standing at the fort: blocks, terrain and elves.
    fn scene_bounds(&self) -> (Vec2, Vec2) {
        let mut lo = Vec2::new(self.sim.fort_min_x, 0.0);
        let mut hi = Vec2::new(self.sim.fort_max_x, self.sim.fort_max_y.max(2.0));
        for b in &self.sim.blocks {
            if b.destroyed || b.is_shard {
                continue;
            }
            // Only count what is still roughly part of the structure, not rubble flung afar.
            if b.pos.x < self.sim.fort_min_x - 9.0 || b.pos.x > self.sim.fort_max_x + 9.0 {
                continue;
            }
            let r = b.half.x.max(b.half.y);
            lo.x = lo.x.min(b.pos.x - r);
            hi.x = hi.x.max(b.pos.x + r);
            hi.y = hi.y.max((b.pos.y + r).min(self.sim.fort_max_y + 3.0));
        }
        for e in &self.sim.elves {
            if e.knocked || e.pos.x < self.sim.fort_min_x - 9.0 || e.pos.x > self.sim.fort_max_x + 9.0 {
                continue;
            }
            lo.x = lo.x.min(e.pos.x - 0.4);
            hi.x = hi.x.max(e.pos.x + 0.4);
            hi.y = hi.y.max((e.pos.y + 0.6).min(self.sim.fort_max_y + 3.0));
        }
        (lo, hi)
    }

    // ---- Flow -------------------------------------------------------------------------------

    fn select_fort(&mut self, fort: FortId, show_intro: bool) {
        // Locked forts cannot be selected (fort n+1 unlocks when fort n is cleared).
        if !self.campaign.is_unlocked(fort) {
            return;
        }
        self.sim.load_fort(fort);
        self.aim = DirectAim::new();
        self.aim.sync_ammo(&self.sim.ammo_left);
        self.pending_result = None;
        self.shown_result = None;
        self.popups.clear();
        self.chatter.clear();
        self.debris.clear();
        self.puffs.clear();
        self.craters.clear();
        self.flying_helmets.clear();
        self.blast_rings.clear();
        self.keep_points.clear();
        self.recent_breaks.clear();
        self.landing = None;
        self.saw_first_impact = false;
        self.shot_hit_fort = false;
        self.post_shot_hold = 0.0;
        self.settling_for = 0.0;
        self.ff_hold = false;
        self.ff_latch = false;
        self.cam_shake = 0.0;
        self.slowmo_timer = 0.0;
        self.slowmo_cooldown = 0.0;
        self.score_count.snap(0);
        self.elf_slump = vec![0.0; self.sim.elves.len()];
        self.action_focus = Vec2::new(self.sim.fort_center_x(), (self.sim.fort_max_y * 0.45).max(2.4));
        self.rock_caps = self.scan_rock_caps();
        self.fort_materials = self.scan_materials();
        self.chatter.set_fort_materials(&self.fort_materials);
        self.set_card(if show_intro { Card::Intro } else { Card::None });
        self.save_prefs();
    }

    fn reset_fort(&mut self) {
        // A retry goes straight back to aiming: the player has read the briefing already.
        self.select_fort(self.sim.fort, false);
    }

    fn step_fort(&mut self, forward: bool) {
        let target = if forward {
            self.campaign.next_unlocked(self.sim.fort)
        } else {
            self.sim.fort.prev()
        };
        if let Some(f) = target {
            self.select_fort(f, true);
        }
    }

    fn set_card(&mut self, card: Card) {
        self.card = card;
        self.card_since_ms = self.now_ms;
        let touch = self.touch;
        let html = match card {
            Card::None => String::new(),
            Card::Intro => hud::intro_card_html(self.sim.fort.def(), &self.campaign, touch),
            Card::Forts => hud::fort_select_html(&self.campaign, self.sim.fort),
            Card::Complete => hud::campaign_complete_html(&self.campaign),
            Card::Results => match &self.shown_result {
                Some(p) => {
                    let def = self.sim.fort.def();
                    let next = self.campaign.next_unlocked(self.sim.fort).map(|f| f.def());
                    hud::results_card_html(&ResultsView {
                        def,
                        result: p.result,
                        outcome: p.outcome,
                        previous_best: p.previous_best,
                        next,
                        is_last_fort: self.sim.fort.next().is_none(),
                        elves_total: self.sim.elves.len() as u32,
                    })
                }
                None => String::new(),
            },
        };
        self.ui.cards.set_html(&html);
        if card == Card::Results {
            self.result_count.snap(0);
            if let Some(p) = &self.shown_result {
                self.result_count.set_target(p.result.score);
            }
            self.stars_chimed = 0;
        }
        self.aim.cancel_drag();
    }

    fn card_locked(&self) -> bool {
        let lock = match self.card {
            Card::Results | Card::Complete => CARD_LOCKOUT_MS,
            Card::Intro => INTRO_LOCKOUT_MS,
            _ => 0.0,
        };
        self.now_ms - self.card_since_ms < lock
    }

    fn dismiss_intro(&mut self) -> bool {
        if self.card == Card::Intro && !self.card_locked() {
            self.set_card(Card::None);
            self.audio.play_meter_lock(0);
            return true;
        }
        false
    }

    /// Next button on a won results card.
    fn advance_after_win(&mut self) {
        match self.campaign.next_unlocked(self.sim.fort) {
            Some(next) => self.select_fort(next, true),
            // No silent wrap-around after the last fort: the campaign gets its own ending.
            None => self.set_card(Card::Complete),
        }
    }

    /// Handle a `data-act` from the DOM (buttons, rack, cards).
    fn on_ui_action(&mut self, act: &str) {
        self.audio.unlock();
        if let Some(idx) = act.strip_prefix("ammo:") {
            if let Some(kind) = idx.parse::<usize>().ok().and_then(AmmoKind::from_index) {
                self.select_ammo(kind);
            }
            return;
        }
        if let Some(idx) = act.strip_prefix("fort:") {
            if self.card == Card::Forts {
                if let Some(fort) = idx.parse::<usize>().ok().and_then(FortId::from_index) {
                    self.audio.play_meter_lock(1);
                    self.select_fort(fort, true);
                }
            }
            return;
        }
        match act {
            "action" => match self.sim.phase {
                SiegePhase::InFlight => self.use_ability(),
                SiegePhase::Settling => self.ff_latch = !self.ff_latch,
                _ => {}
            },
            "hint" => {
                self.hints.dismiss();
                self.save_prefs();
            }
            "intro" => {
                self.dismiss_intro();
            }
            "forts" => {
                if !(matches!(self.card, Card::Results | Card::Complete) && self.card_locked()) {
                    self.audio.play_meter_lock(0);
                    self.set_card(Card::Forts);
                }
            }
            "close" => {
                if self.card == Card::Forts {
                    // Back to whatever was underneath: the results card if the fort is over.
                    if self.shown_result.is_some() {
                        self.set_card(Card::Results);
                        // No second lockout / count-up for a card the player has already seen.
                        self.card_since_ms = self.now_ms - CARD_LOCKOUT_MS;
                        if let Some(p) = &self.shown_result {
                            self.result_count.snap(p.result.score);
                            self.stars_chimed = 3;
                        }
                    } else {
                        self.set_card(Card::None);
                    }
                }
            }
            "tips" => {
                self.hints.reset();
                self.save_prefs();
                self.audio.play_meter_lock(1);
                self.on_ui_action("close");
            }
            "summary" => {
                if self.card == Card::Forts {
                    self.audio.play_meter_lock(1);
                    self.set_card(Card::Complete);
                }
            }
            "retry" => {
                if !self.card_locked() {
                    self.audio.play_meter_lock(0);
                    self.reset_fort();
                }
            }
            "next" | "finish" => {
                if self.card == Card::Results && !self.card_locked() {
                    self.audio.play_meter_lock(1);
                    self.advance_after_win();
                }
            }
            _ => {}
        }
    }

    /// Space / Enter on a card: its primary action.
    fn card_primary(&mut self) {
        match self.card {
            Card::Intro => {
                self.dismiss_intro();
            }
            Card::Results => {
                let won = self.shown_result.as_ref().is_some_and(|p| p.result.victory);
                self.on_ui_action(if won { "next" } else { "retry" });
            }
            Card::Complete => self.on_ui_action("forts"),
            Card::Forts => self.on_ui_action("close"),
            Card::None => {}
        }
    }

    // ---- Ammo & firing ----------------------------------------------------------------------

    fn after_ammo_change(&mut self, changed_to: AmmoKind) {
        self.audio.play_meter_lock(0);
        if changed_to == AmmoKind::OrnamentBomb {
            let info = self.elf_chatter_snapshot();
            if let Some(elf_id) = self.chatter.trigger_bomb_selected(&info) {
                self.audio.play_elf_panic(voice_pitch_for(elf_id));
            }
        }
    }

    /// Q: cycle to the next ammo kind that still has shots.
    fn cycle_ammo(&mut self) {
        if self.sim.phase == SiegePhase::Aiming && self.card == Card::None {
            let before = self.aim.ammo();
            let now = self.aim.cycle_ammo(&self.sim.ammo_left);
            if now != before {
                self.after_ammo_change(now);
            }
        }
    }

    /// Rack / 1-4: pick an ammo kind directly (ignored if that slot is empty).
    fn select_ammo(&mut self, kind: AmmoKind) {
        if self.sim.phase == SiegePhase::Aiming
            && matches!(self.card, Card::None | Card::Intro)
            && kind != self.aim.ammo()
            && self.aim.select_ammo(kind, &self.sim.ammo_left)
        {
            self.after_ammo_change(kind);
        }
    }

    fn try_fire(&mut self, cmd: LaunchCommand) {
        let bounds = (self.sim.fort_min_x, self.sim.fort_max_x);
        if self.sim.fire(cmd) {
            self.launch_ms = self.now_ms;
            self.slowmo_timer = 0.0;
            self.shot_bounds = bounds;
            self.landing = None;
            self.saw_first_impact = false;
            self.shot_hit_fort = false;
            self.keep_points.clear();
            self.post_shot_hold = 0.0;
            self.settling_for = 0.0;
            self.ff_latch = false;
            self.ff_hold = false;
            self.action_focus = Vec2::new(self.sim.fort_center_x(), 2.8);
            self.chatter.reset_for_new_shot();
        }
    }

    fn use_ability(&mut self) {
        if self.now_ms - self.launch_ms < ABILITY_GUARD_MS {
            return;
        }
        self.sim.trigger_ability();
    }

    fn toggle_mute(&mut self) {
        self.audio.unlock();
        self.audio.toggle_mute();
        self.sync_mute_button();
        self.save_prefs();
    }

    fn sync_mute_button(&self) {
        if let Some(btn) = &self.ui.mute_btn {
            let muted = self.audio.is_muted();
            btn.set_inner_html(if muted { SPEAKER_OFF } else { SPEAKER_ON });
            btn.set_class_name(if muted {
                "pill-btn pill-icon siege-muted"
            } else {
                "pill-btn pill-icon"
            });
            let _ = btn.set_attribute("aria-label", if muted { "Sound off" } else { "Sound on" });
            let _ = btn.set_attribute("title", if muted { "Sound off (M)" } else { "Sound on (M)" });
        }
    }

    // ---- Input ------------------------------------------------------------------------------

    fn full_pull_px(&self) -> f32 {
        let (w, h) = self.viewport();
        (w.min(h) * 0.32).clamp(90.0, 320.0)
    }

    fn on_pointer_down(&mut self, ev: &PointerEvent) {
        // Only the primary pointer aims; extra fingers are ignored.
        if !ev.is_primary() {
            return;
        }
        if ev.pointer_type() == "touch" {
            self.touch = true;
        }
        if ev.button() == 2 {
            self.aim.cancel_drag();
            return;
        }
        self.audio.unlock();
        match self.card {
            Card::Intro => {
                // The same press that dismisses the briefing can start the first pull.
                if !self.dismiss_intro() {
                    return;
                }
            }
            Card::None => {}
            _ => return,
        }
        match self.sim.phase {
            SiegePhase::Aiming => {
                let pos = Vec2::new(ev.client_x() as f32, ev.client_y() as f32);
                let full = self.full_pull_px();
                self.aim.begin_drag(pos, full);
                self.post_shot_hold = 0.0;
                let _ = self.canvas.set_pointer_capture(ev.pointer_id());
            }
            SiegePhase::InFlight => self.use_ability(),
            SiegePhase::Settling => self.ff_hold = true,
            SiegePhase::Victory | SiegePhase::OutOfAmmo => {}
        }
    }

    fn on_pointer_move(&mut self, ev: &PointerEvent) {
        if ev.is_primary() && self.aim.is_dragging() {
            self.aim
                .drag_to(Vec2::new(ev.client_x() as f32, ev.client_y() as f32));
        }
    }

    fn on_pointer_up(&mut self, ev: &PointerEvent) {
        if !ev.is_primary() {
            return;
        }
        self.ff_hold = false;
        if !self.aim.is_dragging() {
            return;
        }
        self.aim
            .drag_to(Vec2::new(ev.client_x() as f32, ev.client_y() as f32));
        if self.sim.phase != SiegePhase::Aiming || self.card != Card::None {
            self.aim.cancel_drag();
            return;
        }
        if let AimRelease::Fire(cmd) = self.aim.end_drag() {
            self.try_fire(cmd);
        }
    }

    fn on_pointer_cancel(&mut self) {
        self.aim.cancel_drag();
        self.ff_hold = false;
    }

    fn on_key_up(&mut self, ev: &KeyboardEvent) {
        if ev.key() == " " || ev.key() == "Enter" {
            self.ff_key = false;
        }
    }

    fn on_key_down(&mut self, ev: &KeyboardEvent, focus_on_control: bool) {
        // Never hijack browser / OS shortcuts (and Tab is left alone entirely).
        if ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        let key = ev.key();
        let coarse = ev.shift_key();
        let playing = self.card == Card::None;
        let aiming = playing && self.sim.phase == SiegePhase::Aiming;
        // Arrow keys auto-repeat for smooth fine adjustment; everything else is edge-triggered.
        match key.as_str() {
            "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" => {
                if self.card == Card::Forts {
                    // Let the browser scroll the fort list.
                    return;
                }
                ev.prevent_default();
                if aiming {
                    self.post_shot_hold = 0.0;
                    match key.as_str() {
                        "ArrowUp" => self.aim.nudge_angle(1, coarse),
                        "ArrowDown" => self.aim.nudge_angle(-1, coarse),
                        "ArrowRight" => self.aim.nudge_power(1, coarse),
                        _ => self.aim.nudge_power(-1, coarse),
                    }
                }
                return;
            }
            _ => {}
        }
        if ev.repeat() {
            return;
        }
        match key.as_str() {
            " " | "Enter" => {
                // A focused button handles its own activation.
                if focus_on_control {
                    return;
                }
                ev.prevent_default();
                self.audio.unlock();
                if !playing {
                    self.card_primary();
                    return;
                }
                match self.sim.phase {
                    SiegePhase::Aiming => {
                        self.aim.cancel_drag();
                        let cmd = self.aim.command();
                        self.try_fire(cmd);
                    }
                    SiegePhase::InFlight => self.use_ability(),
                    SiegePhase::Settling => self.ff_key = true,
                    SiegePhase::Victory | SiegePhase::OutOfAmmo => {}
                }
            }
            "Escape" => {
                if self.card == Card::Forts {
                    self.on_ui_action("close");
                } else if self.card == Card::Intro {
                    self.dismiss_intro();
                } else {
                    self.aim.cancel_drag();
                }
            }
            "q" | "Q" => self.cycle_ammo(),
            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" => {
                if let Some(kind) = key.parse::<usize>().ok().and_then(|n| AmmoKind::from_index(n - 1)) {
                    self.select_ammo(kind);
                }
            }
            "[" | "," if playing || self.card == Card::Intro => self.step_fort(false),
            "]" | "." if playing || self.card == Card::Intro => self.step_fort(true),
            "r" | "R" if !self.card_locked() => self.reset_fort(),
            "m" | "M" => self.toggle_mute(),
            _ => {}
        }
    }

    // ---- Effects ----------------------------------------------------------------------------

    fn debris_style(material: BlockMaterial) -> DebrisStyle {
        match material {
            // Ice: a spray of small bright shards.
            BlockMaterial::Ice => DebrisStyle {
                palette: &[[0.42, 0.86, 1.0], [0.86, 0.98, 1.0], [0.12, 0.50, 0.92]],
                count: 20,
                scale: (0.35, 0.95),
                speed: 1.25,
                gravity: 11.0,
                emissive: 0.85,
                puffs: 2,
            },
            // Gingerbread: brown crumbs and icing.
            BlockMaterial::Gingerbread => DebrisStyle {
                palette: &[[0.70, 0.42, 0.19], [0.52, 0.29, 0.12], [0.98, 0.96, 0.94]],
                count: 14,
                scale: (0.7, 1.5),
                speed: 0.95,
                gravity: 13.0,
                emissive: 0.35,
                puffs: 2,
            },
            // Candy beam: long red and white splinters.
            BlockMaterial::CandyBeam => DebrisStyle {
                palette: &[[0.92, 0.16, 0.22], [0.98, 0.98, 1.0]],
                count: 14,
                scale: (0.5, 1.2),
                speed: 1.2,
                gravity: 12.0,
                emissive: 0.6,
                puffs: 0,
            },
            // Fruitcake stone: a few heavy dark chunks and candied fruit.
            BlockMaterial::FruitcakeStone => DebrisStyle {
                palette: &[
                    [0.28, 0.18, 0.24],
                    [0.38, 0.26, 0.32],
                    [0.92, 0.18, 0.32],
                    [0.16, 0.78, 0.46],
                    [0.96, 0.70, 0.16],
                ],
                count: 9,
                scale: (1.1, 2.1),
                speed: 0.7,
                gravity: 17.0,
                emissive: 0.25,
                puffs: 3,
            },
            // Marshmallow: floaty pink fluff.
            BlockMaterial::Marshmallow => DebrisStyle {
                palette: &[[1.0, 0.72, 0.82], [0.96, 0.46, 0.66], [1.0, 0.93, 0.95]],
                count: 7,
                scale: (0.9, 1.7),
                speed: 0.6,
                gravity: 4.5,
                emissive: 0.5,
                puffs: 6,
            },
            BlockMaterial::OrnamentKeg => DebrisStyle {
                palette: &[[1.0, 0.76, 0.16], [1.0, 0.26, 0.20], [0.90, 0.16, 0.22]],
                count: 16,
                scale: (0.5, 1.2),
                speed: 1.5,
                gravity: 10.0,
                emissive: 0.9,
                puffs: 0,
            },
            // Bedrock never breaks: a puff of snow knocked off the drift and a grit or two.
            BlockMaterial::Bedrock => DebrisStyle {
                palette: &[[0.92, 0.96, 1.0], [0.36, 0.41, 0.50]],
                count: 5,
                scale: (0.4, 0.8),
                speed: 0.6,
                gravity: 14.0,
                emissive: 0.4,
                puffs: 4,
            },
            // Any material added later still gets sensible neutral rubble.
            #[allow(unreachable_patterns)]
            _ => DebrisStyle {
                palette: &[[0.80, 0.84, 0.92], [0.55, 0.60, 0.70]],
                count: 12,
                scale: (0.6, 1.4),
                speed: 1.0,
                gravity: 12.5,
                emissive: 0.4,
                puffs: 2,
            },
        }
    }

    fn spawn_debris_styled(&mut self, origin: Vec2, style: &DebrisStyle, count: usize, energy: f32) {
        for i in 0..count {
            if self.debris.len() >= 260 {
                self.debris.remove(0);
            }
            let ang = self.fx_rng.range_f32(0.0, std::f32::consts::TAU);
            let spd = self.fx_rng.range_f32(2.2, 6.6) * style.speed * energy;
            let vz = self.fx_rng.range_f32(-2.2, 2.2);
            let life = self.fx_rng.range_f32(0.55, 1.3);
            self.debris.push(DebrisParticle {
                pos: Vec3::new(origin.x, origin.y.max(0.15), self.fx_rng.range_f32(-0.3, 0.3)),
                vel: Vec3::new(ang.cos() * spd, ang.sin().abs() * spd + 1.8, vz),
                color: style.palette[i % style.palette.len()],
                scale: self.fx_rng.range_f32(style.scale.0, style.scale.1),
                ttl: life,
                max_ttl: life,
                gravity: style.gravity,
                spin_phase: self.fx_rng.range_f32(0.0, std::f32::consts::TAU),
                emissive: style.emissive,
            });
        }
    }

    fn spawn_sparks(&mut self, origin: Vec2, count: usize, palette: &'static [[f32; 3]], energy: f32) {
        let style = DebrisStyle {
            palette,
            count,
            scale: (0.6, 1.4),
            speed: 1.0,
            gravity: 12.2,
            emissive: 0.75,
            puffs: 0,
        };
        self.spawn_debris_styled(origin, &style, count, energy);
    }

    /// Burst of soft translucent puffs (snow thrown up by a landing, sugar dust, a KO poof).
    fn spawn_puffs(&mut self, origin: Vec2, count: usize, color: [f32; 3], spread: f32, size: f32) {
        for _ in 0..count {
            if self.puffs.len() >= 160 {
                self.puffs.remove(0);
            }
            let ang = self.fx_rng.range_f32(0.15, std::f32::consts::PI - 0.15);
            let spd = self.fx_rng.range_f32(0.6, 2.4) * spread;
            let life = self.fx_rng.range_f32(0.45, 0.95);
            let s = size * self.fx_rng.range_f32(0.7, 1.3);
            self.puffs.push(Puff {
                pos: Vec3::new(origin.x, origin.y.max(0.1), self.fx_rng.range_f32(-0.35, 0.45)),
                vel: Vec3::new(ang.cos() * spd, ang.sin() * spd * 0.9 + 0.3, self.fx_rng.range_f32(-0.4, 0.4)),
                color,
                size0: s * 0.45,
                size1: s * 1.5,
                alpha: 0.62,
                ttl: life,
                max_ttl: life,
            });
        }
    }

    fn add_crater(&mut self, x: f32, radius: f32, scorched: bool) {
        if self.craters.len() >= 12 {
            self.craters.remove(0);
        }
        self.craters.push(Crater { x, radius, scorched });
    }

    fn trigger_impact_slowmo(&mut self, duration: f32) {
        if self.slowmo_cooldown <= 0.0 {
            self.slowmo_timer = self.slowmo_timer.max(duration);
            self.slowmo_cooldown = 0.85;
        }
    }

    fn compute_action_focus(&self) -> Vec2 {
        let mut weighted = Vec2::ZERO;
        let mut total_w = 0.0_f32;

        if let Some(imp) = self.sim.last_impact_pos {
            weighted += imp * 1.8;
            total_w += 1.8;
        }
        for b in &self.sim.blocks {
            if b.destroyed {
                continue;
            }
            if b.fuse_timer.is_some() {
                weighted += b.pos * 4.0;
                total_w += 4.0;
            } else if b.awake {
                let spd = b.vel.length();
                if spd > 1.2 {
                    let w = (spd * 0.28).min(2.2);
                    weighted += b.pos * w;
                    total_w += w;
                }
            }
        }
        for e in &self.sim.elves {
            if e.awake {
                let spd = e.vel.length();
                if spd > 1.0 {
                    let w = (spd * 0.55).min(3.5);
                    weighted += e.pos * w;
                    total_w += w;
                }
            }
        }

        if total_w > 0.1 {
            let p = weighted / total_w;
            Vec2::new(
                p.x.clamp(self.sim.fort_min_x - 3.5, self.sim.fort_max_x + 4.5),
                p.y.clamp(1.2, (self.sim.fort_max_y + 1.5).max(5.0)),
            )
        } else {
            Vec2::new(self.sim.fort_center_x(), (self.sim.fort_max_y * 0.42).clamp(2.2, 4.4))
        }
    }

    // ---- Camera -----------------------------------------------------------------------------

    fn camera_beat(&self) -> CameraBeat {
        if self.card == Card::Intro {
            return CameraBeat::Intro;
        }
        match self.sim.phase {
            SiegePhase::Aiming => {
                if self.post_shot_hold > 0.0 && !self.aim.is_dragging() {
                    CameraBeat::Impact
                } else {
                    CameraBeat::Aiming
                }
            }
            // A shot that reached the fort gets the close-up; a miss keeps the wide flight view so
            // the ball and where it came down stay on screen.
            SiegePhase::InFlight | SiegePhase::Settling => {
                if self.shot_hit_fort {
                    CameraBeat::Impact
                } else {
                    CameraBeat::Flight
                }
            }
            SiegePhase::Victory | SiegePhase::OutOfAmmo => {
                if self.card == Card::None && self.pending_result.is_some() {
                    CameraBeat::Impact
                } else {
                    CameraBeat::Result
                }
            }
        }
    }

    fn margins_for(&self, beat: CameraBeat) -> ViewMargins {
        let (vw, vh) = self.viewport();
        let top = (self.hud_top_px() / vh).min(0.4);
        // Tall screens have height to spare: lift the battlefield clear of the ammo dock rather
        // than leaving it pressed against the bottom edge under an empty sky.
        let bottom = if vh > vw * 1.15 { 0.27 } else { camera::GROUND_STRIP };
        let mut m = ViewMargins {
            left: 0.035,
            right: 0.045,
            top,
            bottom,
        };
        if beat == CameraBeat::Intro {
            // The briefing card sits on the left on wide screens and on top on tall ones.
            if vw / vh > 1.2 {
                m.left = 0.46;
            } else {
                m.top = 0.45;
            }
        }
        m
    }

    fn desired_camera(&self, time: f32) -> CameraPose {
        let beat = self.camera_beat();
        let (vw, vh) = self.viewport();
        let (fort_lo, fort_hi) = self.scene_bounds();
        let shots: Vec<TrackedShot> = self
            .sim
            .projectiles
            .iter()
            .filter(|p| p.active && !p.resting)
            .map(|p| TrackedShot { pos: p.pos, vel: p.vel })
            .collect();
        // While aiming keep the preview arc and the last landing marker in view.
        let mut extra: Vec<Vec2> = Vec::new();
        if beat == CameraBeat::Aiming {
            let path = self.sim.preview_path(self.aim.command());
            if let Some(apex) = path.iter().copied().max_by(|a, b| a.y.total_cmp(&b.y)) {
                extra.push(apex);
            }
            // On tall screens every metre of width is precious: do not widen for the arc's tail.
            if let Some(last) = path.last().filter(|_| vw >= vh) {
                extra.push(*last);
            }
            if let Some((_, pos)) = self.landing {
                extra.push(pos);
            }
        }
        camera::director_pose(&DirectorInput {
            beat,
            aspect: vw / vh,
            margins: self.margins_for(beat),
            time,
            catapult_min: Vec2::new(CATAPULT_PIVOT.x - 2.6, 0.0),
            catapult_max: Vec2::new(CATAPULT_PIVOT.x + 1.7, 3.6),
            fort_min: fort_lo,
            fort_max: fort_hi,
            extra: &extra,
            shots: &shots,
            keep: &self.keep_points,
            focus: self.action_focus,
        })
    }

    // ---- Frame ------------------------------------------------------------------------------

    fn frame(&mut self, now_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);
        self.now_ms = now_ms;

        if self.slowmo_cooldown > 0.0 {
            self.slowmo_cooldown = (self.slowmo_cooldown - raw_dt).max(0.0);
        }
        let settling = self.sim.phase == SiegePhase::Settling;
        let fast = settling && (self.ff_hold || self.ff_key || self.ff_latch);
        if settling {
            self.settling_for += raw_dt;
        } else {
            self.settling_for = 0.0;
            self.ff_latch = false;
        }
        // Slow-mo for big hits, fast-forward on request; never both.
        let (sim_dt, repeats) = if fast {
            self.slowmo_timer = 0.0;
            (raw_dt, FAST_FORWARD)
        } else if self.slowmo_timer > 0.0 {
            self.slowmo_timer = (self.slowmo_timer - raw_dt).max(0.0);
            (raw_dt * 0.38, 1)
        } else {
            (raw_dt, 1)
        };
        let fx_dt = sim_dt * repeats as f32;

        if self.sim.phase == SiegePhase::Aiming {
            self.aim.sync_ammo(&self.sim.ammo_left);
        }
        let phase_before = self.sim.phase;
        for _ in 0..repeats {
            let sim = &mut self.sim;
            self.timestep.advance(sim_dt, |dt| sim.step(dt));
        }

        self.tick_chatter(raw_dt);
        self.handle_first_impact();
        self.process_events();

        // A shot that reached the fort lingers on the close-up for a beat before pulling back.
        if phase_before != SiegePhase::Aiming && self.sim.phase == SiegePhase::Aiming {
            self.post_shot_hold = if self.shot_hit_fort { 1.1 } else { 0.0 };
        }
        self.post_shot_hold = (self.post_shot_hold - raw_dt).max(0.0);

        self.tick_particles(raw_dt, fx_dt);
        self.tick_flow(raw_dt);

        // Smoothly update weighted active destruction focus
        let live_focus = self.compute_action_focus();
        let focus_lerp = (1.0 - (-5.2 * raw_dt).exp()).clamp(0.0, 1.0);
        self.action_focus = self.action_focus.lerp(live_focus, focus_lerp);

        // Camera: ease towards the director's framing for this beat.
        let desired = self.desired_camera(self.sim.elapsed);
        let cam_speed = match self.camera_beat() {
            CameraBeat::Flight => 5.2,
            CameraBeat::Impact => 4.0,
            CameraBeat::Aiming => 3.4,
            CameraBeat::Intro => 2.6,
            CameraBeat::Result => 2.2,
        };
        let cam_lerp = (1.0 - (-cam_speed * raw_dt).exp()).clamp(0.0, 1.0);
        self.cam = self.cam.lerp(&desired, cam_lerp);

        self.view_proj = self.render();
        self.sync_hud();
        self.sync_overlays();
    }

    fn tick_chatter(&mut self, raw_dt: f32) {
        self.chatter.tick(raw_dt);
        let impacted = self.sim.first_impact_pos.is_some();
        self.chatter.set_action_mode(
            self.sim.phase == SiegePhase::Settling || (self.sim.phase == SiegePhase::InFlight && impacted),
        );
        if self.card != Card::None {
            return;
        }
        let chatter_info = self.elf_chatter_snapshot();
        match self.sim.phase {
            SiegePhase::Aiming => {
                let wind = self.sim.current_wind_x();
                let dist = self.sim.fort_distance();
                let bomb_armed = self.aim.ammo() == AmmoKind::OrnamentBomb;
                // Stay quiet while the player is mid-pull or reading a coaching hint.
                if !self.aim.is_dragging() && self.hints.active().is_none() {
                    self.chatter
                        .maybe_idle_quip(&chatter_info, wind, dist, bomb_armed);
                }
            }
            SiegePhase::InFlight => {
                if let Some(proj) = self.sim.primary_projectile() {
                    if proj.active
                        && !proj.impacted
                        && proj.pos.x > self.sim.fort_min_x - 8.5
                        && proj.pos.x < self.sim.fort_max_x + 2.0
                    {
                        if let Some(elf_id) = self.chatter.trigger_panic(
                            &chatter_info,
                            proj.ammo,
                            proj.is_fragment,
                            proj.pos.x,
                        ) {
                            self.audio.play_elf_panic(voice_pitch_for(elf_id));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// The moment a shot first touches something: snow burst, crater, and the camera decision.
    fn handle_first_impact(&mut self) {
        if self.saw_first_impact {
            return;
        }
        let Some(hit) = self.sim.first_impact_pos else {
            return;
        };
        self.saw_first_impact = true;
        let (lo, hi) = self.shot_bounds;
        let on_snow = hit.y < 0.75;
        let near_fort = hit.x > lo - 2.5 && hit.x < hi + 2.5;
        self.shot_hit_fort = near_fort || !on_snow;
        if on_snow {
            self.audio.play_snow_plop();
            self.spawn_puffs(Vec2::new(hit.x, 0.2), 10, [0.96, 0.98, 1.0], 1.3, 0.55);
            self.spawn_sparks(Vec2::new(hit.x, 0.2), 8, &[[0.94, 0.97, 1.0], [0.78, 0.88, 1.0]], 0.7);
            self.add_crater(hit.x, 0.85, false);
        } else {
            self.spawn_puffs(hit, 6, [0.96, 0.98, 1.0], 1.0, 0.42);
        }
        if !self.shot_hit_fort {
            self.keep_points.push(hit);
        }
    }

    fn process_events(&mut self) {
        let events = self.sim.drain_events();
        for ev in events {
            match ev {
                SiegeEvent::CatapultFired { ammo } => {
                    self.audio.play_catapult_launch();
                    self.audio.play_boost_whoosh();
                    let _ = ammo;
                    self.spawn_puffs(
                        Vec2::new(CATAPULT_PIVOT.x + 0.4, CATAPULT_PIVOT.y + 0.6),
                        5,
                        [0.96, 0.98, 1.0],
                        0.9,
                        0.35,
                    );
                }
                SiegeEvent::BlockImpact {
                    pos,
                    intensity,
                    material,
                } => {
                    match material {
                        BlockMaterial::Marshmallow => {
                            self.audio.play_bumper_boing(intensity);
                            if intensity > 0.35 {
                                let info = self.elf_chatter_snapshot();
                                if let Some(elf_id) = self.chatter.trigger_marshmallow_boing(&info) {
                                    self.audio.play_elf_giggle(voice_pitch_for(elf_id));
                                }
                            }
                        }
                        BlockMaterial::FruitcakeStone | BlockMaterial::Bedrock => {
                            self.audio.play_wood_thump(intensity)
                        }
                        BlockMaterial::Ice => self.audio.play_block_crack(intensity, true),
                        _ => self.audio.play_block_crack(intensity, false),
                    }
                    let style = Self::debris_style(material);
                    let count = (style.count / 2).max(3);
                    self.spawn_debris_styled(pos, &style, count, 0.65 + intensity * 0.45);
                    if style.puffs > 0 && intensity > 0.3 {
                        self.spawn_puffs(pos, style.puffs / 2 + 1, style.palette[style.palette.len() - 1], 0.8, 0.34);
                    }
                    self.cam_shake = (self.cam_shake + intensity * 0.12).min(0.24);
                }
                SiegeEvent::BlockBroken {
                    pos,
                    material,
                    fractured,
                } => {
                    let icy = material == BlockMaterial::Ice;
                    if material == BlockMaterial::FruitcakeStone {
                        self.audio.play_wood_thump(1.0);
                    }
                    self.audio.play_block_crack(0.95, icy);
                    let style = Self::debris_style(material);
                    let count = if fractured { style.count * 2 / 3 } else { style.count };
                    self.spawn_debris_styled(pos, &style, count, 1.05);
                    if style.puffs > 0 {
                        self.spawn_puffs(pos, style.puffs, style.palette[style.palette.len() - 1], 1.0, 0.5);
                    }
                    self.cam_shake = (self.cam_shake + 0.16).min(0.32);
                    // Several blocks going at once is a collapse: give it the avalanche rumble.
                    self.recent_breaks.push(0.9);
                    if self.recent_breaks.len() >= 5 && self.avalanche_cooldown <= 0.0 {
                        self.audio.play_avalanche();
                        self.avalanche_cooldown = 3.5;
                    }
                    let info = self.elf_chatter_snapshot();
                    if let Some(elf_id) = self.chatter.trigger_block_broken(&info, material) {
                        self.audio.play_elf_panic(voice_pitch_for(elf_id));
                    }
                }
                SiegeEvent::KegPrimed { pos } => {
                    self.audio.play_meter_lock(2);
                    self.spawn_sparks(pos, 10, &[[1.0, 0.86, 0.24], [1.0, 0.35, 0.12]], 0.9);
                    // Only a keg that is really lit earns the powder-keg panic.
                    let info = self.elf_chatter_snapshot();
                    if let Some(elf_id) = self.chatter.trigger_keg_primed(&info, pos.x) {
                        self.audio.play_elf_panic(voice_pitch_for(elf_id));
                    }
                }
                SiegeEvent::Explosion { pos, radius, .. } => {
                    self.audio.play_explosion();
                    self.trigger_impact_slowmo(0.24);
                    self.blast_rings.push(BlastRing {
                        pos,
                        max_radius: radius * 0.92,
                        ttl: 0.38,
                        max_ttl: 0.38,
                    });
                    self.spawn_sparks(
                        pos,
                        34,
                        &[
                            [1.0, 0.82, 0.22],
                            [1.0, 0.36, 0.12],
                            [1.0, 0.16, 0.24],
                            [1.0, 0.98, 0.90],
                        ],
                        1.70,
                    );
                    self.spawn_puffs(pos, 9, [0.46, 0.44, 0.50], 1.6, 0.8);
                    if pos.y < radius * 0.8 {
                        self.add_crater(pos.x, (radius * 0.42).clamp(0.9, 1.8), true);
                    }
                    self.keep_points.push(pos);
                    self.cam_shake = 0.46;
                }
                SiegeEvent::HelmetPopped { elf_id, pos } => {
                    self.audio.play_bumper_boing(0.88);
                    self.audio.play_block_crack(0.65, true);
                    self.trigger_impact_slowmo(0.18);
                    if let Some(elf) = self.sim.elves.get(elf_id) {
                        self.chatter.trigger_helmet_popped(elf_id, elf.name);
                    }
                    self.flying_helmets.push(FlyingHelmet {
                        pos: Vec3::new(pos.x, pos.y + 0.12, 0.08),
                        vel: Vec3::new(
                            self.fx_rng.range_f32(-2.2, 3.6),
                            self.fx_rng.range_f32(5.4, 7.6),
                            self.fx_rng.range_f32(0.8, 2.2),
                        ),
                        rot_z: 0.0,
                        ang_vel: self.fx_rng.range_f32(-14.0, -7.5),
                        ttl: 2.8,
                    });
                    self.spawn_sparks(
                        pos + Vec2::new(0.0, 0.15),
                        10,
                        &[[0.98, 0.80, 0.22], [0.90, 0.18, 0.24], [1.0, 0.98, 0.92]],
                        1.1,
                    );
                }
                // Non-lethal hit feedback (sim API added in fix pass 3A; wire up flash / HUD pip here).
                SiegeEvent::ElfHurt { .. } => {}
                SiegeEvent::ElfWobbled { elf_id, .. } => {
                    if let Some(elf) = self.sim.elves.get(elf_id) {
                        if self.chatter.trigger_wobble_shout(elf_id, elf.name) {
                            self.audio.play_elf_panic(voice_pitch_for(elf_id));
                        }
                    }
                }
                SiegeEvent::ElfKnocked { elf_id, pos, .. } => {
                    let pitch = voice_pitch_for(elf_id);
                    self.audio.play_stone_clack(0.7, true);
                    self.audio.play_elf_panic(pitch);
                    self.trigger_impact_slowmo(0.18);
                    if let Some(elf) = self.sim.elves.get(elf_id) {
                        self.chatter.trigger_hit_yelp(elf_id, elf.name);
                    }
                    // KO poof: a burst of snow and a ring of stars.
                    self.spawn_puffs(pos, 9, [1.0, 1.0, 1.0], 1.5, 0.5);
                    self.spawn_sparks(
                        pos,
                        12,
                        &[[1.0, 0.84, 0.22], [0.22, 0.94, 0.56], [1.0, 0.98, 0.96]],
                        1.05,
                    );
                    self.shot_hit_fort = true;
                }
                SiegeEvent::AbilityTriggered { ammo, pos } => {
                    let ability = ammo.spec().ability;
                    match ability {
                        Ability::Boost { .. } | Ability::Dive { .. } => self.audio.play_boost_whoosh(),
                        Ability::Split { .. } => {
                            self.audio.play_boost_whoosh();
                            self.audio.play_meter_lock(2);
                        }
                        _ => {}
                    }
                    self.spawn_puffs(pos, 6, [0.86, 0.96, 1.0], 1.3, 0.4);
                    self.spawn_sparks(pos, 10, &[[0.92, 0.98, 1.0], [0.60, 0.88, 1.0], [1.0, 0.90, 0.40]], 1.0);
                    self.blast_rings.push(BlastRing {
                        pos,
                        max_radius: 1.5,
                        ttl: 0.26,
                        max_ttl: 0.26,
                    });
                    if self.popups.len() >= 8 {
                        self.popups.remove(0);
                    }
                    self.popups.push(ScorePopupFx {
                        pos,
                        pts: 0,
                        tag: ammo.spec().ability_name,
                        age: 0.0,
                    });
                    // Keep the trigger point on screen even if it happened far from the fort.
                    self.keep_points.push(pos);
                }
                SiegeEvent::ScorePopup { pos, pts, tag } => {
                    if self.popups.len() >= 8 {
                        self.popups.remove(0);
                    }
                    self.popups.push(ScorePopupFx {
                        pos,
                        pts,
                        tag,
                        age: 0.0,
                    });
                    self.shot_hit_fort = true;
                }
                SiegeEvent::WindChanged { wind_x } => {
                    if wind_x.abs() > 0.12 {
                        self.audio.play_wind_gust((wind_x.abs() / 1.5).clamp(0.2, 1.0));
                    }
                }
                SiegeEvent::ShotResolved { summary } => {
                    self.landing = hud::classify_landing(
                        self.sim.first_impact_pos,
                        self.sim.last_flight_path.last().copied(),
                        self.shot_bounds.0,
                        self.shot_bounds.1,
                    )
                    .filter(|_| summary.kos == 0 && summary.blocks_broken == 0)
                    .map(|l| {
                        let pos = self
                            .sim
                            .first_impact_pos
                            .or(self.sim.last_flight_path.last().copied())
                            .unwrap_or(Vec2::new(self.shot_bounds.1 + 6.0, 0.4));
                        (l, Vec2::new(pos.x.min(self.shot_bounds.1 + 9.0), 0.0))
                    });
                    self.fort_materials = self.scan_materials();
                    self.chatter.set_fort_materials(&self.fort_materials);
                    // A shot that knocked nobody out earns a taunt from the survivors.
                    if summary.kos == 0 && self.sim.phase == SiegePhase::Aiming {
                        let info = self.elf_chatter_snapshot();
                        if let Some(elf_id) = self.chatter.trigger_miss_taunt(&info, false) {
                            self.audio.play_elf_giggle(voice_pitch_for(elf_id));
                        }
                    }
                }
                SiegeEvent::Victory { result } => {
                    self.audio.play_fanfare(VICTORY_STING);
                    let previous_best = self.campaign.best_score(self.sim.fort);
                    let outcome = self.campaign.record(self.sim.fort, result.score, result.stars);
                    storage_set(&self.window, Campaign::STORAGE_KEY, &self.campaign.encode());
                    // A late KO can turn a loss already on screen into a win.
                    if self.card == Card::Results {
                        self.set_card(Card::None);
                    }
                    self.shown_result = None;
                    self.pending_result = Some(PendingResult {
                        result,
                        outcome,
                        previous_best,
                        show_at_ms: self.now_ms + WIN_CARD_DELAY_MS,
                    });
                    self.spawn_sparks(
                        Vec2::new(self.sim.fort_center_x(), self.sim.fort_max_y.max(4.5)),
                        42,
                        &[
                            [1.0, 0.24, 0.30],
                            [1.0, 0.82, 0.22],
                            [0.20, 0.92, 0.54],
                            [0.42, 0.86, 1.0],
                        ],
                        1.35,
                    );
                }
                SiegeEvent::OutOfAmmo { result } => {
                    self.audio.play_fanfare(DEFEAT_STING);
                    let info = self.elf_chatter_snapshot();
                    if let Some(elf_id) = self.chatter.trigger_miss_taunt(&info, true) {
                        self.audio.play_elf_giggle(voice_pitch_for(elf_id));
                    } else {
                        self.audio.play_elf_giggle(0.25);
                    }
                    self.pending_result = Some(PendingResult {
                        result,
                        outcome: RecordOutcome::default(),
                        previous_best: self.campaign.best_score(self.sim.fort),
                        show_at_ms: self.now_ms + LOSS_CARD_DELAY_MS,
                    });
                }
            }
        }
    }

    fn tick_particles(&mut self, raw_dt: f32, fx_dt: f32) {
        // Emit sizzling sparks from any primed Ornament Kegs.
        let primed: Vec<Vec2> = self
            .sim
            .blocks
            .iter()
            .filter(|b| !b.destroyed && b.fuse_timer.is_some())
            .map(|b| b.pos + Vec2::new(0.0, b.half.y))
            .collect();
        for pos in primed {
            self.spawn_sparks(pos, 2, &[[1.0, 0.88, 0.24], [1.0, 0.42, 0.12]], 0.75);
        }

        // Projectile trails: a string of fading puffs behind anything moving fast.
        self.trail_timer -= fx_dt;
        if self.trail_timer <= 0.0 {
            self.trail_timer = 0.028;
            let trail: Vec<(Vec2, [f32; 3], f32)> = self
                .sim
                .projectiles
                .iter()
                .filter(|p| p.active && !p.resting && p.vel.length_squared() > 16.0)
                .map(|p| {
                    let color = match p.ammo {
                        AmmoKind::OrnamentBomb => [1.0, 0.72, 0.30],
                        AmmoKind::Icicle => [0.62, 0.90, 1.0],
                        AmmoKind::Splitter => [0.72, 1.0, 0.84],
                        _ => [0.98, 0.99, 1.0],
                    };
                    (p.pos, color, p.radius)
                })
                .collect();
            for (pos, color, radius) in trail {
                if self.puffs.len() >= 160 {
                    self.puffs.remove(0);
                }
                self.puffs.push(Puff {
                    pos: Vec3::new(pos.x, pos.y, -0.05),
                    vel: Vec3::new(0.0, 0.25, 0.0),
                    color,
                    size0: radius * 0.80,
                    size1: radius * 0.12,
                    alpha: 0.50,
                    ttl: 0.55,
                    max_ttl: 0.55,
                });
            }
        }

        // Wind-driven snowfall
        let t = self.sim.elapsed;
        let wind_x = self.sim.current_wind_x();
        for flake in &mut self.snow {
            flake.pos.y -= flake.fall_speed * raw_dt;
            flake.pos.x += (wind_x * 2.1 + (t * 0.9 + flake.drift_phase).sin() * 0.38) * raw_dt;
            if flake.pos.y < 0.05 {
                flake.pos.y = 15.0;
            }
            if flake.pos.x > 42.0 {
                flake.pos.x = -24.0;
            } else if flake.pos.x < -24.0 {
                flake.pos.x = 42.0;
            }
        }
        for p in &mut self.debris {
            p.ttl -= fx_dt;
            p.vel.y -= p.gravity * fx_dt;
            p.pos += p.vel * fx_dt;
            if p.pos.y < 0.08 {
                p.pos.y = 0.08;
                p.vel.y = -p.vel.y * 0.35;
                p.vel.x *= 0.72;
                p.vel.z *= 0.72;
            }
        }
        self.debris.retain(|p| p.ttl > 0.0);

        for p in &mut self.puffs {
            p.ttl -= fx_dt;
            p.vel *= (1.0 - 2.4 * fx_dt).max(0.0);
            p.pos += p.vel * fx_dt;
        }
        self.puffs.retain(|p| p.ttl > 0.0);

        for h in &mut self.flying_helmets {
            h.ttl -= fx_dt;
            h.vel.y -= 12.4 * fx_dt;
            h.pos += h.vel * fx_dt;
            h.rot_z += h.ang_vel * fx_dt;
            if h.pos.y < 0.14 {
                h.pos.y = 0.14;
                h.vel.y = -h.vel.y * 0.42;
                h.vel.x *= 0.76;
                h.vel.z *= 0.76;
                h.ang_vel *= 0.72;
            }
        }
        self.flying_helmets.retain(|h| h.ttl > 0.0);

        for p in &mut self.popups {
            p.age += raw_dt;
            p.pos.y += raw_dt * 0.8;
        }
        self.popups.retain(|p| p.age < POPUP_LIFE);

        for r in &mut self.blast_rings {
            r.ttl -= fx_dt;
        }
        self.blast_rings.retain(|r| r.ttl > 0.0);
        self.cam_shake = (self.cam_shake - raw_dt * 1.15).max(0.0);

        for b in &mut self.recent_breaks {
            *b -= fx_dt;
        }
        self.recent_breaks.retain(|b| *b > 0.0);
        self.avalanche_cooldown = (self.avalanche_cooldown - raw_dt).max(0.0);

        // Knocked-out elves that physics left propped upright visibly slump over.
        if self.elf_slump.len() != self.sim.elves.len() {
            self.elf_slump = vec![0.0; self.sim.elves.len()];
        }
        for (slump, elf) in self.elf_slump.iter_mut().zip(&self.sim.elves) {
            let upright = elf.angle.cos() > 0.45;
            let target = if elf.knocked && upright && elf.vel.length_squared() < 2.0 {
                1.0
            } else {
                0.0
            };
            let k = (1.0 - (-7.0 * fx_dt).exp()).clamp(0.0, 1.0);
            *slump += (target - *slump) * k;
        }
    }

    /// Cards, score count-ups, coaching hints.
    fn tick_flow(&mut self, raw_dt: f32) {
        // Results card appears once the dust has had a moment to settle.
        if self.card == Card::None {
            let due = self
                .pending_result
                .as_ref()
                .is_some_and(|p| self.now_ms >= p.show_at_ms);
            if due {
                self.shown_result = self.pending_result.take();
                self.set_card(Card::Results);
            }
        }
        if self.card == Card::Results {
            self.result_count.tick(raw_dt);
            // Each star stamps in with a rising chime.
            if let Some(p) = &self.shown_result {
                let since = self.now_ms - self.card_since_ms;
                let due = (((since - 300.0) / 330.0).floor() + 1.0).clamp(0.0, 3.0) as u8;
                let due = due.min(p.result.stars);
                while self.stars_chimed < due {
                    self.audio
                        .play_chimney_chime(2 + 2 * self.stars_chimed as u32, self.stars_chimed == 2);
                    self.stars_chimed += 1;
                }
            }
        }

        self.score_count.set_target(self.sim.score);
        self.score_count.tick(raw_dt);

        let (vw, vh) = self.viewport();
        let ability_ready = if self.sim.ability_ready() && self.now_ms - self.launch_ms >= ABILITY_GUARD_MS {
            self.sim
                .projectiles
                .iter()
                .find(|p| p.can_use_ability())
                .map(|p| p.ammo)
        } else {
            None
        };
        let kinds = AmmoKind::ALL
            .iter()
            .filter(|k| self.sim.ammo_count(**k) > 0)
            .count() as u32;
        let ctx = HintContext {
            phase: self.sim.phase,
            modal_open: self.card != Card::None,
            dragging: self.aim.is_dragging(),
            shots_fired: self.sim.shots_fired,
            ammo_kinds_available: kinds,
            ability_ready,
            wind_x: self.sim.current_wind_x(),
            materials: &self.fort_materials,
            settling_for: self.settling_for,
            portrait: vh > vw * 1.2,
        };
        let seen_before = self.hints.seen_mask();
        self.hints.update(&ctx, raw_dt);
        if self.hints.seen_mask() != seen_before {
            self.save_prefs();
        }
    }

    // ---- HUD --------------------------------------------------------------------------------

    fn sync_hud(&mut self) {
        let def = self.sim.fort.def();
        let phase = self.sim.phase;
        let playing = self.card == Card::None;
        let aiming = phase == SiegePhase::Aiming;

        self.ui
            .fort_btn
            .set_html(&hud::fort_button_html(def, &self.campaign));

        let heads: Vec<ElfHead> = self
            .sim
            .elves
            .iter()
            .map(|e| ElfHead {
                kind: e.kind,
                knocked: e.knocked,
                helmet: e.helmet_intact,
            })
            .collect();
        self.ui.elves.set_html(&hud::elf_heads_html(&heads));

        self.ui.score.set_html(&hud::fmt_num(self.score_count.shown()));
        self.ui.score.set_class(if self.score_count.is_counting() { "is-counting" } else { "" });
        let best = match self.campaign.best_score(self.sim.fort) {
            Some(b) => format!("BEST {}", hud::fmt_num(b)),
            None => "SCORE".to_string(),
        };
        self.ui.best.set_html(&best);

        let wind = hud::wind_view(self.sim.current_wind_x());
        self.ui.wind.set_html(&hud::wind_html(wind));
        self.ui.wind.set_class(&format!("siege-wind bars-{}", wind.bars));
        self.ui.goal.set_html(&hud::goal_line_html(def));

        // Ammo rack + caption for the selected kind.
        let selected = self.aim.ammo();
        self.ui.rack.set_html(&hud::ammo_rack_html(
            &def.loadout,
            &self.sim.ammo_left,
            selected,
            aiming,
        ));
        self.ui.rack.set_class(if aiming { "siege-rack" } else { "siege-rack is-idle" });
        self.ui
            .caption
            .set_html(&hud::ammo_caption_html(selected, self.touch));
        self.ui
            .caption
            .set_class(if aiming && playing { "siege-caption" } else { "siege-caption is-hidden" });

        // Aim read-out: angle, power %, gauge, and what releasing will do.
        let dragging = self.aim.is_dragging();
        let armed = self.aim.drag_armed();
        let power = self.aim.power();
        self.ui
            .aim_angle
            .set_html(&format!("{:.0}&deg;", self.aim.angle_deg()));
        self.ui.aim_power.set_html(&format!("{:.0}%", power * 100.0));
        let hue = 190.0 - 170.0 * power;
        self.ui.aim_fill.set_style(&format!(
            "width:{:.1}%;background:hsl({hue:.0} 92% 58%)",
            power * 100.0
        ));
        let note = if dragging && armed {
            "release to fire"
        } else if dragging {
            "release to cancel"
        } else {
            ""
        };
        self.ui.aim_note.set_html(note);
        let aim_cls = if !(aiming && playing) {
            "siege-aim is-hidden"
        } else if dragging && armed {
            "siege-aim is-armed"
        } else if dragging {
            "siege-aim is-cancel"
        } else {
            "siege-aim"
        };
        self.ui.aim.set_class(aim_cls);

        // Contextual big button: the in-flight ability, then fast-forward while rubble settles.
        let ability = if self.sim.ability_ready() {
            self.sim
                .projectiles
                .iter()
                .find(|p| p.can_use_ability())
                .map(|p| p.spec().ability_name)
        } else {
            None
        };
        let fast = self.ff_hold || self.ff_key || self.ff_latch;
        let (action_html, action_cls) = match (phase, ability) {
            (SiegePhase::InFlight, Some(name)) if playing => (
                format!("<b>{}</b><small>{}</small>", hud::esc(&name.to_uppercase()), if self.touch { "TAP" } else { "TAP / SPACE" }),
                "siege-action is-ability",
            ),
            (SiegePhase::Settling, _) if playing && self.settling_for > 0.8 => (
                "<b>&#9654;&#9654;</b><small>SKIP</small>".to_string(),
                if fast { "siege-action is-ff is-on" } else { "siege-action is-ff" },
            ),
            _ => (String::new(), "siege-action is-hidden"),
        };
        self.ui.action.set_html(&action_html);
        self.ui.action.set_class(action_cls);

        self.ui
            .keys
            .set_class(if aiming && playing && !dragging { "siege-keys" } else { "siege-keys is-hidden" });

        // Coaching hint chip.
        match self.hints.active().filter(|_| playing) {
            Some(id) => {
                let (title, body) = hint_text(id, self.touch);
                self.ui.hint.set_html(&format!(
                    "<b>{}</b><span>{}</span>",
                    hud::esc(&title),
                    hud::esc(&body)
                ));
                self.ui.hint.set_class("siege-hint is-on");
                self.ui.gesture.set_class(if id == HintId::DragToAim {
                    "siege-gesture is-on"
                } else {
                    "siege-gesture"
                });
            }
            None => {
                self.ui.hint.set_class("siege-hint");
                self.ui.gesture.set_class("siege-gesture");
            }
        }

        // Cards: lockout styling and the results count-up.
        let cards_cls = match (self.card, self.card_locked()) {
            (Card::None, _) => "siege-cards",
            (Card::Intro, _) => "siege-cards is-open is-intro",
            (_, true) => "siege-cards is-open is-modal is-locked",
            (_, false) => "siege-cards is-open is-modal",
        };
        self.ui.cards.set_class(cards_cls);
        if self.card == Card::Results {
            if let Some(el) = self
                .window
                .document()
                .and_then(|d| d.get_element_by_id("siege-result-score"))
            {
                let text = hud::fmt_num(self.result_count.shown());
                if el.text_content().as_deref() != Some(text.as_str()) {
                    el.set_text_content(Some(&text));
                }
            }
        }
    }

    fn to_screen(&self, p: Vec3) -> Option<(f32, f32)> {
        let (vw, vh) = self.viewport();
        let clip = self.view_proj * Vec4::new(p.x, p.y, p.z, 1.0);
        if clip.w <= 0.1 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        Some(((ndc.x * 0.5 + 0.5) * vw, (1.0 - (ndc.y * 0.5 + 0.5)) * vh))
    }

    /// World-anchored DOM: aim read-out, sling, score popups, miss callout, elf chatter.
    fn sync_overlays(&mut self) {
        let (vw, vh) = self.viewport();
        let safe_top = self.hud_top_px() + 6.0;
        let safe_bottom = vh - self.dock_px() - 8.0;
        let playing = self.card == Card::None;

        // Aim read-out floats above the catapult.
        if let Some((x, y)) = self.to_screen(Vec3::new(CATAPULT_PIVOT.x - 0.4, 4.6, 0.0)) {
            let px = x.clamp(76.0, (vw - 76.0).max(76.0));
            let py = y.clamp(safe_top + 74.0, (safe_bottom - 30.0).max(safe_top + 74.0));
            self.ui.aim.set_style(&format!("left:{px:.0}px;top:{py:.0}px"));
        }

        // Slingshot pull: anchor ring where the press started, band to the finger, and an arrow
        // showing where the shot will go.
        match self.aim.drag_points().filter(|_| playing) {
            Some((start, cur)) => {
                let armed = self.aim.drag_armed();
                let pull = cur - start;
                let len = pull.length();
                let dir = if len > 1.0 { -pull / len } else { Vec2::ZERO };
                let reach = 36.0 + 110.0 * self.aim.power();
                let tip = start + dir * if armed { reach } else { 0.0 };
                let set = |el: &Element, k: &str, v: f32| {
                    let _ = el.set_attribute(k, &format!("{v:.1}"));
                };
                set(&self.ui.sling_band, "x1", start.x);
                set(&self.ui.sling_band, "y1", start.y);
                set(&self.ui.sling_band, "x2", cur.x);
                set(&self.ui.sling_band, "y2", cur.y);
                set(&self.ui.sling_arrow, "x1", start.x);
                set(&self.ui.sling_arrow, "y1", start.y);
                set(&self.ui.sling_arrow, "x2", tip.x);
                set(&self.ui.sling_arrow, "y2", tip.y);
                set(&self.ui.sling_anchor, "cx", start.x);
                set(&self.ui.sling_anchor, "cy", start.y);
                let dead = (self.full_pull_px() * DirectAim::DEAD_ZONE_FRACTION).max(DirectAim::DEAD_ZONE_MIN_PX);
                set(&self.ui.sling_anchor, "r", dead);
                set(&self.ui.sling_knob, "cx", cur.x);
                set(&self.ui.sling_knob, "cy", cur.y);
                self.ui.sling.set_class(if armed {
                    "siege-sling is-on is-armed"
                } else {
                    "siege-sling is-on"
                });
            }
            None => self.ui.sling.set_class("siege-sling"),
        }

        // Score popups on their own layer, plus the miss callout planted at the landing spot.
        let mut pops = String::with_capacity(256);
        for p in &self.popups {
            let Some((x, y)) = self.to_screen(Vec3::new(p.pos.x, p.pos.y + 0.6, 0.0)) else {
                continue;
            };
            let px = x.clamp(64.0, (vw - 64.0).max(64.0));
            let py = y.clamp(safe_top + 30.0, (safe_bottom - 10.0).max(safe_top + 30.0));
            let life = p.age / POPUP_LIFE;
            let alpha = ((1.0 - life) / 0.3).clamp(0.0, 1.0);
            // Pop in with a little overshoot.
            let grow = (p.age / 0.16).clamp(0.0, 1.0);
            let scale = 0.5 + 0.62 * grow - 0.12 * ((p.age - 0.16) / 0.12).clamp(0.0, 1.0);
            let big = p.pts >= 1000 || p.tag.contains("COMBO") || p.tag.contains("CHAIN");
            let tone = if p.pts == 0 {
                "tone-ability"
            } else if big {
                "tone-big"
            } else {
                "tone-ko"
            };
            let points = if p.pts > 0 {
                format!("<b>+{}</b>", hud::fmt_num(p.pts))
            } else {
                String::new()
            };
            pops.push_str(&format!(
                "<div class=\"siege-pop {tone}\" style=\"left:{px:.0}px;top:{py:.0}px;opacity:{alpha:.2};transform:translate(-50%,-100%) scale({scale:.2})\">{points}<small>{}</small></div>",
                hud::esc(p.tag)
            ));
        }
        if let (Some((landing, pos)), true) = (self.landing, playing && self.sim.phase == SiegePhase::Aiming) {
            if let Some((x, y)) = self.to_screen(Vec3::new(pos.x, 1.9, 0.0)) {
                let px = x.clamp(70.0, (vw - 70.0).max(70.0));
                let py = y.clamp(safe_top + 26.0, (safe_bottom - 6.0).max(safe_top + 26.0));
                let cls = match landing {
                    Landing::Short(_) => "is-short",
                    _ => "is-long",
                };
                pops.push_str(&format!(
                    "<div class=\"siege-callout {cls}\" style=\"left:{px:.0}px;top:{py:.0}px\">{}</div>",
                    hud::esc(&landing.label())
                ));
            }
        }
        self.ui.pops.set_html(&pops);

        // Elf chatter, clamped clear of the HUD and the ammo dock.
        let mut html = String::with_capacity(256);
        if playing {
            let half = (vw * 0.44).min(150.0);
            for (slot_idx, b) in self.chatter.bubbles().iter().enumerate() {
                let Some(elf) = self.sim.elves.get(b.elf_id) else {
                    continue;
                };
                let head = elf.head_world_pos();
                let Some((x, y)) = self.to_screen(Vec3::new(head.x, head.y + 0.34, 0.0)) else {
                    continue;
                };
                let px = x.clamp(half + 6.0, (vw - half - 6.0).max(half + 6.0));
                let py = (y - 10.0 - (slot_idx as f32) * 40.0)
                    .clamp(safe_top + 44.0, (safe_bottom - 8.0).max(safe_top + 44.0));
                let tone_cls = match b.tone {
                    BubbleTone::Quip => "tone-quip",
                    BubbleTone::Panic => "tone-panic",
                    BubbleTone::Hit => "tone-hit",
                    BubbleTone::Taunt => "tone-taunt",
                    BubbleTone::Captain => "tone-captain",
                };
                html.push_str(&format!(
                    "<div class=\"elf-bubble {tone_cls}\" style=\"left:{px:.0}px;top:{py:.0}px;\"><span class=\"elf-bubble-name\">{}:</span>{}</div>",
                    hud::esc(b.speaker),
                    hud::esc(b.text)
                ));
            }
        }
        self.ui.bubbles.set_html(&html);
    }

    // ---- Rendering --------------------------------------------------------------------------

    /// (mesh, specular, emissive, z-depth) for a block material, with a fallback for new ones.
    fn block_visual(&self, material: BlockMaterial, half_x: f32) -> (&GpuMesh, f32, f32, f32) {
        match material {
            BlockMaterial::Gingerbread => (&self.gingerbread_mesh, 0.16, 0.0, 1.02),
            BlockMaterial::Ice => (&self.ice_mesh, 0.90, 0.20, 1.02),
            BlockMaterial::CandyBeam => (&self.candy_beam_mesh, 0.30, 0.04, 0.94),
            BlockMaterial::FruitcakeStone => (&self.fruitcake_mesh, 0.24, 0.02, 1.12),
            BlockMaterial::Bedrock => (&self.bedrock_mesh, 0.04, 0.0, 2.3),
            BlockMaterial::Marshmallow => (&self.marshmallow_mesh, 0.10, 0.10, 1.08),
            BlockMaterial::OrnamentKeg => (&self.ornament_keg_mesh, 0.52, 0.18, half_x * 2.0),
            #[allow(unreachable_patterns)]
            _ => (&self.gingerbread_mesh, 0.16, 0.0, 1.02),
        }
    }

    /// (mesh, emissive, aligned-to-velocity) per ammo kind.
    fn ammo_visual(&self, ammo: AmmoKind, fragment: bool, t: f32) -> (&GpuMesh, f32, bool) {
        match ammo {
            AmmoKind::Snowball => (&self.snowball_mesh, 0.05, false),
            AmmoKind::Splitter if fragment => (&self.fragment_mesh, 0.22, false),
            AmmoKind::Splitter => (&self.splitter_mesh, 0.18, false),
            AmmoKind::OrnamentBomb => (&self.bomb_mesh, 0.28 + 0.10 * (t * 14.0).sin().abs(), false),
            AmmoKind::Icicle => (&self.icicle_mesh, 0.30, true),
            #[allow(unreachable_patterns)]
            _ => (&self.snowball_mesh, 0.05, false),
        }
    }

    fn render(&mut self) -> Mat4 {
        let dpr = self.window.device_pixel_ratio().clamp(1.0, 2.0);
        let css_w = self.canvas.client_width().max(1) as f64;
        let css_h = self.canvas.client_height().max(1) as f64;
        let target_w = (css_w * dpr).round() as u32;
        let target_h = (css_h * dpr).round() as u32;
        if self.canvas.width() != target_w || self.canvas.height() != target_h {
            self.canvas.set_width(target_w);
            self.canvas.set_height(target_h);
        }

        let t = self.sim.elapsed;
        let wind_x = self.sim.current_wind_x();
        let dist = self.cam.distance().max(1.0);
        let shake_amp = self.cam_shake * (dist / 16.0).clamp(1.0, 4.0);
        let shake = if self.cam_shake > 0.002 {
            Vec3::new((t * 58.0).sin() * shake_amp, (t * 49.0).cos() * shake_amp * 0.8, 0.0)
        } else {
            Vec3::ZERO
        };
        let cam_pos = self.cam.pos + shake;
        let cam_target = self.cam.target + shake * 0.4;

        let aspect = (target_w as f32) / (target_h.max(1) as f32);
        let proj = glam::camera::rh::proj::opengl::perspective(
            self.cam.fov_y_deg.to_radians(),
            aspect,
            (dist * 0.02).clamp(0.1, 2.0),
            dist + 320.0,
        );
        let view = glam::camera::rh::view::look_at_mat4(cam_pos, cam_target, Vec3::Y);
        let view_proj = proj * view;

        // Phones in portrait need the camera a long way back to fit the battlefield. The shader's
        // fog is distance-based, so light the scene as if from a nearer point on the same line.
        // When the whole range is in view, sit that point close enough that neither end fogs out.
        let half_span = 0.5 * (self.sim.fort_max_x - CATAPULT_PIVOT.x + 4.0);
        let wide_fog = (24.0_f32 * 24.0 - half_span * half_span).max(36.0).sqrt();
        let far = ((dist - 27.0) / 20.0).clamp(0.0, 1.0);
        let fog_dist = dist.min(27.0) * (1.0 - far) + wide_fog.min(27.0) * far;
        let fog_cam = cam_target + (cam_pos - cam_target).normalize_or(Vec3::Z) * fog_dist;

        let fort_cx = self.sim.fort_center_x();
        let fort_rx = self.sim.fort_max_x;
        let sky = &SKIES[self.sim.fort.index() % SKIES.len()];
        let env = LightingEnv {
            clear_color: sky.clear,
            fog_color: sky.fog,
            light_dir: Vec3::from_array(sky.light_dir).normalize(),
            key_color: sky.key,
            sky_color: sky.sky,
            ground_color: sky.ground,
            point_pos: [
                Vec3::new(fort_cx, 5.2, 2.6),
                Vec3::new(CATAPULT_PIVOT.x + 0.3, 3.6, 2.0),
                Vec3::new(0.5 * (CATAPULT_PIVOT.x + fort_cx), 4.6, -2.5),
                Vec3::new(fort_rx + 1.0, 3.8, -2.0),
            ],
            point_col: [
                [1.10 * (0.35 + 0.65 * sky.stars), 0.80 * (0.35 + 0.65 * sky.stars), 0.44 * (0.35 + 0.65 * sky.stars)],
                [0.88 * (0.35 + 0.65 * sky.stars), 0.64 * (0.35 + 0.65 * sky.stars), 0.38 * (0.35 + 0.65 * sky.stars)],
                [0.32 * sky.stars, 0.88 * sky.stars, 0.78 * sky.stars],
                [0.95 * sky.stars, 0.44 * sky.stars, 0.34 * sky.stars],
            ],
        };

        self.renderer
            .begin_frame_env(target_w as i32, target_h as i32, &env, view_proj, fog_cam);

        // World, dynamic fort pad, lights, and (at night) the aurora
        self.renderer
            .draw_mesh(&self.world_mesh, Mat4::IDENTITY, [1.0, 1.0, 1.0], 0.24, 0.0);

        let pad_w = (self.sim.fort_max_x - self.sim.fort_min_x) + 2.4;
        let pad_m = Mat4::from_translation(Vec3::new(fort_cx, 0.0, 0.0))
            * Mat4::from_scale(Vec3::new(pad_w, 1.0, 3.4));
        self.renderer
            .draw_mesh(&self.fort_pad_mesh, pad_m, [1.0, 1.0, 1.0], 0.22, 0.0);

        let pulse = (0.88 + 0.12 * (t * 2.6).sin()) * (0.45 + 0.55 * sky.stars);
        self.renderer.draw_mesh(
            &self.lights_mesh,
            Mat4::IDENTITY,
            [pulse, pulse, pulse],
            0.1,
            0.95 * sky.stars,
        );
        if sky.aurora > 0.01 {
            let aurora_xform = Mat4::from_translation(Vec3::new((t * 0.35).sin() * 0.9, 0.0, 0.0));
            self.renderer.draw_translucent(
                &self.aurora_mesh,
                aurora_xform,
                sky.aurora_tint,
                0.96,
                sky.aurora * (0.85 + 0.15 * (t * 1.1).sin()),
            );
        }

        // Craters where shots and blasts came down.
        for c in &self.craters {
            let m = Mat4::from_translation(Vec3::new(c.x, 0.0, 0.0))
                * Mat4::from_scale(Vec3::new(c.radius, 1.0, c.radius));
            let tint = if c.scorched { [0.42, 0.36, 0.40] } else { [1.0, 1.0, 1.0] };
            self.renderer.draw_mesh(&self.crater_mesh, m, tint, 0.05, 0.0);
        }

        // Diegetic 3D wind pennant pole beside the catapult
        let pole_pos = Vec3::new(CATAPULT_PIVOT.x - 1.65, 0.0, -1.1);
        let pole_m = Mat4::from_translation(pole_pos);
        self.renderer.draw_shadow(&self.wind_pole, pole_m, 0.0);
        self.renderer
            .draw_mesh(&self.wind_pole, pole_m, [1.0, 1.0, 1.0], 0.22, 0.0);

        let wind_mag = wind_x.abs();
        let flutter = (t * (5.5 + wind_mag * 5.0)).sin() * (0.08 + wind_mag * 0.06);
        let (dir_sign, droop, stretch) = if wind_mag < 0.08 {
            (1.0_f32, -1.15_f32, 0.78_f32)
        } else {
            let s = wind_x.signum();
            let lift = (-0.52 + (wind_mag * 0.42).min(0.50)) + flutter;
            (s, lift, (0.85 + wind_mag * 0.26).min(1.45))
        };
        let pennant_m = Mat4::from_translation(pole_pos + Vec3::new(0.0, 3.06, 0.0))
            * Mat4::from_rotation_z(if dir_sign >= 0.0 {
                droop
            } else {
                std::f32::consts::PI - droop
            })
            * Mat4::from_scale(Vec3::new(stretch, 1.0, 1.0));
        self.renderer
            .draw_mesh(&self.wind_pennant, pennant_m, [1.0, 1.0, 1.0], 0.20, 0.15);

        // Catapult chassis + tension-animated throwing arm
        let cat_base_m = Mat4::from_translation(Vec3::new(CATAPULT_PIVOT.x, 0.0, 0.0));
        self.renderer.draw_shadow(&self.catapult_base, cat_base_m, 0.0);
        self.renderer
            .draw_mesh(&self.catapult_base, cat_base_m, [1.0, 1.0, 1.0], 0.22, 0.0);

        let arm_angle = if self.sim.catapult_arm_anim > 0.0 {
            let f = self.sim.catapult_arm_anim;
            -1.20 * f + 0.24 * (1.0 - f)
        } else if self.sim.phase == SiegePhase::Aiming {
            // Pulls further back as power rises so catapult tension reads visually.
            0.14 + self.aim.power() * 0.52
        } else {
            0.24
        };
        let arm_m = Mat4::from_translation(Vec3::new(CATAPULT_PIVOT.x, CATAPULT_PIVOT.y, 0.0))
            * Mat4::from_rotation_z(arm_angle);
        self.renderer.draw_shadow(&self.catapult_arm, arm_m, 0.0);
        self.renderer
            .draw_mesh(&self.catapult_arm, arm_m, [1.0, 1.0, 1.0], 0.25, 0.0);

        // Loaded projectile sitting in the catapult scoop while aiming
        if self.sim.phase == SiegePhase::Aiming && self.sim.shots_left() > 0 {
            let cup_world = arm_m.transform_point3(Vec3::new(-1.82, 0.48, 0.0));
            let (ammo_mesh, emissive, aligned) = self.ammo_visual(self.aim.ammo(), false, t);
            let rot = if aligned { self.aim.angle_rad() } else { 0.0 };
            let load_m = Mat4::from_translation(cup_world) * Mat4::from_rotation_z(rot);
            self.renderer
                .draw_mesh(ammo_mesh, load_m, [1.0, 1.0, 1.0], 0.42, emissive);
        }

        // Fort blocks
        for (bi, b) in self.sim.blocks.iter().enumerate() {
            if b.destroyed {
                continue;
            }
            let (mesh, spec, base_emissive, depth) = self.block_visual(b.material, b.half.x);
            let m = Mat4::from_translation(Vec3::new(b.pos.x, b.pos.y, 0.0))
                * Mat4::from_rotation_z(b.angle)
                * Mat4::from_scale(Vec3::new(b.half.x * 2.0, b.half.y * 2.0, depth));
            let is_keg = b.material == BlockMaterial::OrnamentKeg;
            let emissive = if is_keg {
                if b.fuse_timer.is_some() {
                    0.65 + 0.30 * (t * 36.0).sin().abs()
                } else {
                    0.18 + 0.10 * (t * 6.0).sin().abs()
                }
            } else {
                base_emissive
            };
            let dmg = if b.is_static() { 0.0 } else { b.damage_ratio() };
            let tint = if b.fuse_timer.is_some() {
                [1.25, 0.92, 0.58]
            } else {
                [1.0 - dmg * 0.22, 1.0 - dmg * 0.28, 1.0 - dmg * 0.28]
            };
            // Pinned pieces (bolted lids, hung weights) carry a frosty cast so they read as fixed.
            let tint = if b.pinned && b.fuse_timer.is_none() {
                [tint[0] * 0.90, tint[1] * 0.98, tint[2] * 1.10]
            } else {
                tint
            };
            self.renderer.draw_shadow(mesh, m, 0.0);
            self.renderer.draw_mesh(mesh, m, tint, spec, emissive);

            let frame = Mat4::from_translation(Vec3::new(b.pos.x, b.pos.y, 0.0)) * Mat4::from_rotation_z(b.angle);
            if b.is_static() {
                // Snow drift on rock that is open to the sky: the "this is terrain" tell.
                if self.rock_caps.get(bi).copied().unwrap_or(false) {
                    let cap_h = (b.half.x * 0.5).clamp(0.16, 0.34);
                    let cm = frame
                        * Mat4::from_translation(Vec3::new(0.0, b.half.y, 0.0))
                        * Mat4::from_scale(Vec3::new(b.half.x * 2.0, cap_h, depth));
                    self.renderer
                        .draw_mesh(&self.snowcap_mesh, cm, [1.0, 1.0, 1.0], 0.20, 0.06);
                }
            } else if b.pinned {
                match b.hung_from.and_then(|(a, _)| self.sim.blocks.get(a)).filter(|a| !a.destroyed) {
                    // Hung: an iron chain from the anchor down to a ring on the weight.
                    Some(anchor) => {
                        let from = Vec2::new(anchor.pos.x, anchor.pos.y);
                        let to = b.pos + Vec2::new(-b.angle.sin(), b.angle.cos()) * b.half.y;
                        let d = from - to;
                        let len = d.length();
                        if len > 0.05 {
                            let mid = (from + to) * 0.5;
                            let cm = Mat4::from_translation(Vec3::new(mid.x, mid.y, depth * 0.5 + 0.04))
                                * Mat4::from_rotation_z(d.y.atan2(d.x))
                                * Mat4::from_scale(Vec3::new(len, 0.07, 0.07));
                            self.renderer
                                .draw_mesh(&self.iron_mesh, cm, [1.0, 1.0, 1.0], 0.55, 0.0);
                        }
                        let ring = frame
                            * Mat4::from_translation(Vec3::new(0.0, b.half.y, depth * 0.5 + 0.04))
                            * Mat4::from_scale(Vec3::new(0.24, 0.12, 0.10));
                        self.renderer
                            .draw_mesh(&self.iron_mesh, ring, [1.0, 1.0, 1.0], 0.55, 0.0);
                    }
                    // Bolted in place: an iron bracket at each end.
                    None => {
                        let along_x = b.half.x >= b.half.y;
                        for side in [-1.0_f32, 1.0] {
                            let (off, size) = if along_x {
                                (
                                    Vec3::new(side * (b.half.x - 0.10), 0.0, depth * 0.5 + 0.03),
                                    Vec3::new(0.14, b.half.y * 2.0 + 0.08, 0.08),
                                )
                            } else {
                                (
                                    Vec3::new(0.0, side * (b.half.y - 0.10), depth * 0.5 + 0.03),
                                    Vec3::new(b.half.x * 2.0 + 0.08, 0.14, 0.08),
                                )
                            };
                            let bm = frame * Mat4::from_translation(off) * Mat4::from_scale(size);
                            self.renderer
                                .draw_mesh(&self.iron_mesh, bm, [1.0, 1.0, 1.0], 0.55, 0.0);
                        }
                    }
                }
            }

            if dmg > 0.28 && !is_keg {
                self.renderer
                    .draw_mesh(&self.crack_mesh, m, [1.0, 1.0, 1.0], 0.0, 0.0);
            }
        }

        // Garrison elves, rendered around their centre of mass to match the capsule physics.
        let incoming_danger = self.sim.phase == SiegePhase::InFlight;
        for (i, elf) in self.sim.elves.iter().enumerate() {
            let mesh = &self.elf_meshes[(elf.archetype as usize) % self.elf_meshes.len()];
            let (bob, sway) = if !elf.knocked && !elf.awake {
                if incoming_danger {
                    (
                        ((t * 15.0 + elf.idle_phase).sin().abs()) * 0.13,
                        (t * 20.0 + elf.idle_phase).sin() * 0.18,
                    )
                } else {
                    (
                        ((t * 4.4 + elf.idle_phase).sin().abs()) * 0.07,
                        (t * 2.8 + elf.idle_phase).sin() * 0.09,
                    )
                }
            } else {
                (0.0, 0.0)
            };
            // A KO'd elf that physics left standing is shown flopped onto its back instead.
            let slump = self.elf_slump.get(i).copied().unwrap_or(0.0);
            let side = if elf.idle_phase.sin() >= 0.0 { 1.0 } else { -1.0 };
            let flop = slump * (std::f32::consts::FRAC_PI_2 * 0.96 - elf.angle.abs()).max(0.0) * side;
            let drop = slump * 0.17;
            let m = Mat4::from_translation(Vec3::new(elf.pos.x, elf.pos.y + bob - drop, 0.0))
                * Mat4::from_rotation_z(elf.angle + sway + flop)
                * Mat4::from_translation(Vec3::new(0.0, -ELF_COM_Y, 0.0));
            self.renderer.draw_shadow(mesh, m, 0.0);
            self.renderer
                .draw_mesh(mesh, m, [1.0, 1.0, 1.0], 0.16, 0.0);

            if elf.helmet_intact {
                let hm = m * Mat4::from_translation(Vec3::new(0.0, 0.63, 0.0));
                self.renderer
                    .draw_mesh(&self.helmet_mesh, hm, [1.0, 1.0, 1.0], 0.72, 0.12);
            }

            // Orbiting dizzy stars above freshly knocked-out elves (wherever the head now is).
            if elf.knocked && elf.ko_time < 4.0 {
                let h = m.transform_point3(Vec3::new(0.0, 0.60, 0.0));
                for s in 0..2 {
                    let ang = t * 5.6 + (s as f32) * std::f32::consts::PI;
                    let star_pos = Vec3::new(
                        h.x + ang.cos() * 0.24,
                        h.y + 0.26 + (ang * 2.0).sin() * 0.04,
                        ang.sin() * 0.20,
                    );
                    let sm = Mat4::from_translation(star_pos) * Mat4::from_rotation_y(ang);
                    self.renderer
                        .draw_mesh(&self.dizzy_star_mesh, sm, [1.0, 0.90, 0.30], 0.4, 0.95);
                }
            }
        }

        // Tumbling captain helmets popped off in combat
        for h in &self.flying_helmets {
            let hm = Mat4::from_translation(h.pos)
                * Mat4::from_rotation_z(h.rot_z)
                * Mat4::from_rotation_x(h.rot_z * 0.5);
            self.renderer.draw_shadow(&self.helmet_mesh, hm, 0.0);
            self.renderer
                .draw_mesh(&self.helmet_mesh, hm, [1.0, 1.0, 1.0], 0.76, 0.18);
        }

        // Active flying / rolling projectiles (one, or three after a Split)
        for proj in &self.sim.projectiles {
            if !proj.active {
                continue;
            }
            let (mesh, emissive, aligned) = self.ammo_visual(proj.ammo, proj.is_fragment, t);
            let scale = (proj.radius / proj.base_radius).clamp(0.75, 1.0);
            // Icicles point along their velocity; everything else tumbles.
            let rot = if aligned && proj.vel.length_squared() > 0.5 {
                proj.vel.y.atan2(proj.vel.x)
            } else {
                proj.angle
            };
            let m = Mat4::from_translation(Vec3::new(proj.pos.x, proj.pos.y, 0.0))
                * Mat4::from_rotation_z(rot)
                * Mat4::from_scale(Vec3::splat(scale));
            self.renderer.draw_shadow(mesh, m, 0.0);
            self.renderer
                .draw_mesh(mesh, m, [1.0, 1.0, 1.0], 0.45, emissive);
        }

        // Landing marker for a miss: flag + pulsing ring where it came down.
        if let (Some((_, pos)), SiegePhase::Aiming) = (self.landing, self.sim.phase) {
            let fm = Mat4::from_translation(Vec3::new(pos.x, 0.0, 0.0));
            self.renderer.draw_shadow(&self.flag_mesh, fm, 0.0);
            self.renderer
                .draw_mesh(&self.flag_mesh, fm, [1.0, 1.0, 1.0], 0.2, 0.55);
            let pulse_r = 0.8 + 0.25 * (t * 3.2).sin().abs();
            let rm = Mat4::from_translation(Vec3::new(pos.x, 0.0, 0.0))
                * Mat4::from_scale(Vec3::new(pulse_r, 1.0, pulse_r));
            self.renderer
                .draw_mesh(&self.ground_ring_mesh, rm, [1.0, 1.0, 1.0], 0.0, 0.9);
        }

        // Aim guide: wind-aware preview from the sim's own integrator + the real path of the last shot.
        if self.sim.phase == SiegePhase::Aiming && self.card == Card::None {
            // Ghost trail: the path the previous shot actually flew, in front of the fort so it
            // stays readable, with a marker where it first touched down.
            let path_len = self.sim.last_flight_path.len().max(1) as f32;
            for (i, pt) in self.sim.last_flight_path.iter().enumerate().skip(2).step_by(2) {
                let frac = i as f32 / path_len;
                let s = 1.55 + 0.25 * frac;
                let dm = Mat4::from_translation(Vec3::new(pt.x, pt.y, 0.72)) * Mat4::from_scale(Vec3::splat(s));
                self.renderer.draw_translucent(
                    &self.guides.ghost_dot,
                    dm,
                    [0.80, 0.93, 1.0],
                    0.95,
                    0.38 + 0.32 * frac,
                );
            }
            if let (Some(hit), false) = (self.sim.first_impact_pos, self.sim.last_flight_path.is_empty()) {
                let dm = Mat4::from_translation(Vec3::new(hit.x, hit.y, 0.74))
                    * Mat4::from_scale(Vec3::splat(3.4));
                self.renderer.draw_translucent(
                    &self.guides.ghost_dot,
                    dm,
                    [1.0, 0.84, 0.40],
                    0.95,
                    0.80,
                );
            }

            let cmd = self.aim.command();
            let path = self.sim.preview_path(cmd);
            // Decimate the 40 Hz path into dashes.
            let mut pts: Vec<Vec3> = path
                .iter()
                .step_by(3)
                .map(|p| Vec3::new(p.x, p.y, 0.0))
                .collect();
            if let Some(last) = path.last() {
                let last3 = Vec3::new(last.x, last.y, 0.0);
                if pts.last().is_none_or(|p| p.distance(last3) > 0.05) {
                    pts.push(last3);
                }
            }
            // Heat ramp communicating power on the arc: frosty cyan -> gold -> fiery orange.
            // Greyed out while a drag is inside the dead-zone (release = cancel).
            let p = cmd.power.clamp(0.0, 1.0);
            let tint = if self.aim.is_dragging() && !self.aim.drag_armed() {
                [0.6, 0.66, 0.74]
            } else if p < 0.5 {
                let k = p * 2.0;
                [0.24 + 0.76 * k, 0.94 - 0.08 * k, 0.96 - 0.80 * k]
            } else {
                let k = (p - 0.5) * 2.0;
                [1.0, 0.86 - 0.62 * k, 0.16 - 0.08 * k]
            };
            // A partial preview (later forts) fades out instead of ending in an arrowhead.
            let partial = self.sim.fort.def().preview_fraction < 0.999;
            // Keep the guide readable when the camera is far away (portrait phones).
            let far = (dist / 26.0).clamp(1.0, 3.0);

            if pts.len() >= 2 {
                let seg_total = (pts.len() - 1) as f32;
                let thickness = (0.92 + cmd.power * 0.30) * far;

                for i in 0..(pts.len() - 1) {
                    let p0 = pts[i];
                    let p1 = pts[i + 1];
                    let delta = p1 - p0;
                    let len = delta.length();
                    if len < 0.04 {
                        continue;
                    }
                    let frac = i as f32 / seg_total;
                    let taper = thickness * (1.0 - frac * 0.30);
                    let ang = delta.y.atan2(delta.x);
                    let mid = (p0 + p1) * 0.5;
                    let m = Mat4::from_translation(mid)
                        * Mat4::from_rotation_z(ang)
                        * Mat4::from_scale(Vec3::new(len * 0.66, taper, taper));
                    let alpha = if partial {
                        (1.0 - frac.powf(1.6)).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    if alpha > 0.97 {
                        self.renderer
                            .draw_mesh(&self.guides.dash_outer, m, [1.0, 1.0, 1.0], 0.05, 0.50);
                        self.renderer
                            .draw_mesh(&self.guides.dash_inner, m, tint, 0.10, 0.96);
                    } else {
                        self.renderer.draw_translucent(
                            &self.guides.dash_outer,
                            m,
                            [1.0, 1.0, 1.0],
                            0.50,
                            alpha * 0.9,
                        );
                        self.renderer
                            .draw_translucent(&self.guides.dash_inner, m, tint, 0.96, alpha);
                    }
                }

                if !partial {
                    // Crisp arrowhead where the full preview ends.
                    let tip_p = pts[pts.len() - 1];
                    let prev_p = pts[pts.len() - 2];
                    let tip_dir = tip_p - prev_p;
                    let tip_ang = tip_dir.y.atan2(tip_dir.x);
                    let tip_scale = thickness * (1.0 + 0.08 * (t * 10.0).sin());
                    let tip_m = Mat4::from_translation(tip_p)
                        * Mat4::from_rotation_z(tip_ang)
                        * Mat4::from_scale(Vec3::splat(tip_scale));
                    self.renderer
                        .draw_mesh(&self.guides.tip_outer, tip_m, [1.0, 1.0, 1.0], 0.05, 0.55);
                    self.renderer
                        .draw_mesh(&self.guides.tip_inner, tip_m, tint, 0.12, 0.98);
                }
            }
        }

        // Expanding blast shockwave rings
        for ring in &self.blast_rings {
            let progress = 1.0 - (ring.ttl / ring.max_ttl).clamp(0.0, 1.0);
            let r = 0.4 + ring.max_radius * progress.sqrt();
            let alpha = (1.0 - progress).powf(1.4) * 0.78;
            let m = Mat4::from_translation(Vec3::new(ring.pos.x, ring.pos.y, 0.0))
                * Mat4::from_scale(Vec3::new(r, r, 1.0));
            self.renderer
                .draw_translucent(&self.blast_ring_mesh, m, [1.0, 0.78, 0.24], 0.98, alpha);
        }

        // Debris chunks & explosion sparks
        for p in &self.debris {
            let frac = (p.ttl / p.max_ttl).clamp(0.0, 1.0);
            let s = p.scale * (0.3 + 0.7 * frac);
            let rot = Quat::from_euler(
                glam::EulerRot::YXZ,
                t * 7.0 + p.spin_phase,
                t * 5.0 + p.spin_phase,
                0.0,
            );
            let m = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, p.pos);
            self.renderer
                .draw_mesh(&self.debris_mesh, m, p.color, 0.15, p.emissive);
        }

        // Falling snow
        for flake in &self.snow {
            let m = Mat4::from_translation(flake.pos);
            self.renderer
                .draw_mesh(&self.snow_mesh, m, [0.96, 0.98, 1.0], 0.0, 0.80);
        }

        // Soft puffs last (translucent): trails, snow bursts, KO poofs.
        for p in &self.puffs {
            let life = 1.0 - (p.ttl / p.max_ttl).clamp(0.0, 1.0);
            let s = p.size0 + (p.size1 - p.size0) * life;
            let m = Mat4::from_translation(p.pos) * Mat4::from_scale(Vec3::splat(s.max(0.01)));
            self.renderer
                .draw_translucent(&self.puff_mesh, m, p.color, 0.85, p.alpha * (1.0 - life).powf(1.3));
        }

        view_proj
    }
}

fn bind<E: wasm_bindgen::convert::FromWasmAbi + 'static>(
    target: &web_sys::EventTarget,
    name: &str,
    f: impl FnMut(E) + 'static,
) -> Result<(), String> {
    let cb = Closure::<dyn FnMut(E)>::new(f);
    target
        .add_event_listener_with_callback(name, cb.as_ref().unchecked_ref())
        .map_err(|e| format!("{name} bind failed: {e:?}"))?;
    cb.forget();
    Ok(())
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

    {
        let st = Rc::clone(&state);
        bind(&canvas, "pointerdown", move |ev: PointerEvent| {
            ev.prevent_default();
            st.borrow_mut().on_pointer_down(&ev);
        })?;
    }
    {
        let st = Rc::clone(&state);
        bind(&canvas, "pointermove", move |ev: PointerEvent| {
            st.borrow_mut().on_pointer_move(&ev);
        })?;
    }
    {
        let st = Rc::clone(&state);
        bind(&canvas, "pointerup", move |ev: PointerEvent| {
            st.borrow_mut().on_pointer_up(&ev);
        })?;
    }
    {
        let st = Rc::clone(&state);
        bind(&canvas, "pointercancel", move |_ev: PointerEvent| {
            st.borrow_mut().on_pointer_cancel();
        })?;
    }
    bind(&canvas, "contextmenu", move |ev: web_sys::Event| {
        ev.prevent_default();
    })?;

    {
        let st = Rc::clone(&state);
        let doc = document.clone();
        bind(&window, "keydown", move |ev: KeyboardEvent| {
            // Space / Enter on a focused button or link belongs to that control.
            let focus_on_control = doc
                .active_element()
                .map(|el| matches!(el.tag_name().as_str(), "BUTTON" | "A" | "INPUT" | "SELECT" | "TEXTAREA"))
                .unwrap_or(false);
            st.borrow_mut().on_key_down(&ev, focus_on_control);
        })?;
    }
    {
        let st = Rc::clone(&state);
        bind(&window, "keyup", move |ev: KeyboardEvent| {
            st.borrow_mut().on_key_up(&ev);
        })?;
    }

    // One delegated listener pair for every HUD control: elements carry `data-act`, and
    // `data-on="down"` marks the ones that react on press (rack, ability) rather than on click.
    if let Some(body) = document.body() {
        for (event_name, wants_down) in [("pointerdown", true), ("click", false)] {
            let st = Rc::clone(&state);
            bind(&body, event_name, move |ev: web_sys::Event| {
                let Some(target) = ev.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                    return;
                };
                let Ok(Some(hit)) = target.closest("[data-act]") else {
                    return;
                };
                let on_down = hit.get_attribute("data-on").as_deref() == Some("down");
                if on_down != wants_down {
                    return;
                }
                if wants_down {
                    // Only the primary button / first finger presses HUD controls.
                    if let Some(pe) = ev.dyn_ref::<PointerEvent>() {
                        if !pe.is_primary() || pe.button() != 0 {
                            return;
                        }
                    }
                }
                let Some(act) = hit.get_attribute("data-act") else {
                    return;
                };
                if let Ok(el) = hit.dyn_into::<HtmlElement>() {
                    let _ = el.blur();
                }
                st.borrow_mut().on_ui_action(&act);
            })?;
        }
    }

    for (id, action) in [("btn-reset", 0u8), ("btn-mute", 1u8)] {
        if let Some(btn) = document.get_element_by_id(id) {
            let st = Rc::clone(&state);
            let btn_el = btn.clone().dyn_into::<HtmlElement>().ok();
            bind(&btn, "click", move |_ev: web_sys::Event| {
                if let Some(el) = &btn_el {
                    let _ = el.blur();
                }
                let mut s = st.borrow_mut();
                match action {
                    0 => {
                        s.audio.unlock();
                        if !s.card_locked() {
                            s.reset_fort();
                        }
                    }
                    _ => s.toggle_mute(),
                }
            })?;
        }
    }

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
