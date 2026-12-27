use std::cell::RefCell;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::framing::{self, Flight};
use crate::scene;
use crate::sim::{HeistEvent, HeistSim, Landing, MAX_LEAD, MAX_MULT, MAX_SPEED, Phase, Stance};
use crate::world::GIFT_STYLES;

/// Camera momentum: how much of each change in the sled's velocity is thrown into the
/// camera's swing, and the spring (rad/s, damping ratio) that hauls it back.
const CAM_INERTIA_X: f32 = 1.8;
const CAM_INERTIA_Y: f32 = 0.6;
const CAM_SPRING: f32 = 4.0;
const CAM_DAMPING: f32 = 0.7;
/// Fraction of the flight-path pitch the camera banks by, and its limit in radians.
const CAM_ROLL: f32 = 0.14;
const CAM_ROLL_MAX: f32 = 0.075;
/// Furthest the camera pulls back to keep a landing in frame, as metres of slope shown ahead
/// of the yeti (landscape, portrait). Past this the sled is too small to read, and the landing
/// marker pins to the edge of the screen instead.
const CAM_MAX_AHEAD: (f32, f32) = (80.0, 52.0);
/// In big air the yeti rides at most this far across the frame, leaving the rest for the drop.
const CAM_AIR_FRAC: f32 = 0.2;
/// Seconds of flight between the dots of the flight path.
const PATH_DOT_SECS: f32 = 0.08;
const BEST_KEY: &str = "yeti-heist-getaway-best";
const BEST_STASH_KEY: &str = "yeti-heist-getaway-best-stash";
const RUNS_KEY: &str = "yeti-heist-getaway-runs";
const YETI_SCALE: f32 = 1.7;
const SLED_SCALE: f32 = 1.35;
/// Milliseconds after being buried before a press starts the next run.
const RETRY_DELAY_MS: f64 = 650.0;

const HUD_HTML: &str = r#"
<div class="heist-row">
  <div class="heist-stat"><small>Stashed</small><b id="heist-banked">0</b></div>
  <div class="heist-stat heist-stat-sack"><small>In the sack</small><b id="heist-sack">0</b></div>
  <div id="heist-mult" class="heist-mult">×1</div>
</div>
<div id="heist-danger" class="heist-track heist-danger"><i id="heist-danger-fill"></i><span id="heist-danger-label">Avalanche</span></div>
<div class="heist-track heist-leg"><i id="heist-leg-fill"></i><span id="heist-leg-label">Stash cave</span></div>
"#;

/// The two tap zones, drawn as pads in the bottom corners: pop / glide under the left thumb,
/// tuck / dive under the right. Each pad names what its side does right now (the label swaps
/// between snow and air), lights while held and pulses when the coach wants it pressed.
const PADS_HTML: &str = r#"
<div class="heist-half heist-half-lift"></div>
<div class="heist-half heist-half-tuck"></div>
<div class="heist-pad heist-pad-lift">
  <i id="heist-pad-charge"></i>
  <svg viewBox="0 0 24 24"><path d="M12 20V5M5 12l7-7 7 7"/></svg>
  <b><span class="on-snow">POP</span><span class="in-air">GLIDE</span></b>
  <small><span class="on-snow">tap: spring off the snow</span><span class="in-air">hold: hang and carry</span></small>
  <kbd>&larr; &uarr;</kbd>
</div>
<div class="heist-pad heist-pad-tuck">
  <svg viewBox="0 0 24 24"><path d="M12 4v15M5 12l7 7 7-7"/></svg>
  <b><span class="on-snow">TUCK</span><span class="in-air">DIVE</span></b>
  <small><span class="on-snow">hold: heavy and fast</span><span class="in-air">hold: drop right now</span></small>
  <kbd>&rarr; &darr; Space</kbd>
</div>
"#;

/// Which pad the coach is pointing at.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cue {
    None,
    Tuck,
    Lift,
    Release,
}

struct SnowParticle {
    pos: Vec3,
    fall_speed: f32,
    drift_phase: f32,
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
}

/// A loose present: spilled from the sack, or flying into a stash cave.
struct Debris {
    pos: Vec3,
    vel: Vec3,
    radius: f32,
    style: usize,
    spin: f32,
    ttl: f32,
    /// Presents being stashed home in on the cave mouth.
    home: Option<Vec3>,
}

struct Popup {
    pos: Vec3,
    html: String,
    class: &'static str,
    ttl: f32,
    max_ttl: f32,
}

struct Chunk {
    index: i32,
    base_y: f32,
    mesh: GpuMesh,
}

struct HudRefs {
    pins: Option<HtmlElement>,
    status: Option<HtmlElement>,
    popups: Option<HtmlElement>,
    results: Option<HtmlElement>,
    mute_btn: Option<HtmlElement>,
    banked: Option<HtmlElement>,
    sack: Option<HtmlElement>,
    mult: Option<HtmlElement>,
    danger: Option<HtmlElement>,
    danger_fill: Option<HtmlElement>,
    danger_label: Option<HtmlElement>,
    leg_fill: Option<HtmlElement>,
    leg_label: Option<HtmlElement>,
    coach: Option<HtmlElement>,
    pads: Option<HtmlElement>,
    pad_charge: Option<HtmlElement>,
}

const CONFETTI: [[f32; 3]; 5] = [
    [1.0, 0.24, 0.30],
    [1.0, 0.84, 0.22],
    [0.20, 0.94, 0.56],
    [0.42, 0.90, 1.0],
    [1.0, 0.98, 0.92],
];
const GOLD_SPARKS: [[f32; 3]; 3] = [[1.0, 0.86, 0.30], [1.0, 0.96, 0.62], [1.0, 1.0, 0.92]];
const SNOW_PUFF: [[f32; 3]; 2] = [[0.95, 0.98, 1.0], [0.78, 0.88, 1.0]];
const MULT_COLORS: [[f32; 3]; MAX_MULT as usize] = [
    [0.82, 0.92, 1.0],
    [0.55, 0.95, 1.0],
    [0.45, 1.0, 0.70],
    [1.0, 0.86, 0.35],
    [1.0, 0.55, 0.85],
];

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    hud: HudRefs,
    renderer: Renderer,
    audio: SynthAudio,

    yeti_mesh: GpuMesh,
    sled_mesh: GpuMesh,
    sack_mesh: GpuMesh,
    rope_mesh: GpuMesh,
    gift_meshes: Vec<GpuMesh>,
    gold_gift_mesh: GpuMesh,
    boulder_mesh: GpuMesh,
    cave_mesh: GpuMesh,
    cave_glow_mesh: GpuMesh,
    workshop_mesh: GpuMesh,
    workshop_glow_mesh: GpuMesh,
    marker_mesh: GpuMesh,
    blob_mesh: GpuMesh,
    aurora_mesh: GpuMesh,
    sky_mesh: GpuMesh,
    mountain_mesh: GpuMesh,
    snow_mesh: GpuMesh,
    spark_mesh: GpuMesh,
    chunks: Vec<Chunk>,

    sim: HeistSim,
    best: Option<u32>,
    best_stash: Option<u32>,
    runs_played: u32,
    new_best: bool,
    /// `?demo` in the URL: the autopilot plays (attract mode / screenshots).
    demo: bool,
    /// `?demo=coast`: the autopilot never dives, to show off the avalanche.
    demo_coast: bool,
    timestep: FixedTimestep,
    last_time_ms: Option<f64>,
    over_at_ms: f64,
    time: f32,

    cam_x: f32,
    cam_y: f32,
    cam_shake: f32,
    cam_zoom: f32,
    fov_kick: f32,
    cam_frac: f32,
    cam_ahead: f32,
    /// The camera rides behind the yeti on a spring: this is how far momentum has swung it
    /// off its framing, and how fast it is still swinging.
    /// Smoothed framing offset from the yeti to the camera's aim point.
    cam_off: Vec2,
    cam_swing: Vec2,
    cam_swing_v: Vec2,
    cam_roll: f32,
    cam_prev_vel: Vec2,
    /// Dots along the flight still to come (scratch buffer, refilled every frame).
    path: Vec<Vec2>,
    /// Held keys per input, one bit per key, plus what the pointers are holding.
    keys_tuck: u8,
    keys_lift: u8,
    ptr_tuck: bool,
    ptr_lift: bool,
    input_down: bool,
    origin: Vec3,
    sled_angle: f32,
    tumble_spin: f32,
    wobble: f32,
    wobble_v: f32,
    sack_pos: Vec2,
    sack_vel: Vec2,
    sack_r: f32,
    spray_timer: f32,
    ava_spray_timer: f32,
    collect_chain: u32,
    collect_timer: f32,
    cheer: f32,
    flash: f32,
    snow: Vec<SnowParticle>,
    sparks: Vec<Spark>,
    debris: Vec<Debris>,
    popups: Vec<Popup>,
    fx_rng: Rng,

    last_pins: String,
    last_status: String,
    last_popups_html: String,
    last_banked: u32,
    last_sack: u32,
    last_mult: u32,
    last_leg_label: String,
    last_coach: &'static str,
    last_pads: String,
    last_charge: i32,
    /// Smoothed 0..=1 sense of pace: widens the lens and streaks the snow.
    rush: f32,
    last_danger_close: bool,
    last_danger_label: String,
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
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

fn sack_radius(count: u32) -> f32 {
    (0.42 + 0.085 * (count as f32).sqrt()).min(1.25)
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
            body.set_class_name("toy-page toy-heist-hud");
            for (id, class) in [
                ("heist-pads", "heist-pads is-ready"),
                ("heist-hud", "heist-hud"),
                ("heist-coach", "heist-coach"),
            ] {
                if document.get_element_by_id(id).is_none()
                    && let Ok(el) = document.create_element("div")
                {
                    el.set_id(id);
                    el.set_class_name(class);
                    let _ = el.set_attribute("aria-hidden", "true");
                    match id {
                        "heist-hud" => el.set_inner_html(HUD_HTML),
                        "heist-pads" => el.set_inner_html(PADS_HTML),
                        _ => {}
                    }
                    let _ = body.append_child(&el);
                }
            }
        }
        if let Some(reset_btn) = get_el("btn-reset") {
            reset_btn.set_text_content(Some("Restart"));
        }
        if let Some(alley_btn) = get_el("btn-alley") {
            let _ = alley_btn.set_attribute("style", "display:none");
        }
        if let Some(meter) = get_el("hud-meter") {
            meter.set_hidden(true);
        }

        let hud = HudRefs {
            pins: get_el("hud-pins"),
            status: get_el("hud-status"),
            popups: get_el("hud-bubbles"),
            results: get_el("hud-scoreboard"),
            mute_btn: get_el("btn-mute"),
            banked: get_el("heist-banked"),
            sack: get_el("heist-sack"),
            mult: get_el("heist-mult"),
            danger: get_el("heist-danger"),
            danger_fill: get_el("heist-danger-fill"),
            danger_label: get_el("heist-danger-label"),
            leg_fill: get_el("heist-leg-fill"),
            leg_label: get_el("heist-leg-label"),
            coach: get_el("heist-coach"),
            pads: get_el("heist-pads"),
            pad_charge: get_el("heist-pad-charge"),
        };
        if let Some(results) = &hud.results {
            let _ = results.set_attribute("aria-label", "Heist results");
        }

        let renderer = Renderer::from_canvas(&canvas)?;

        let mut gift_meshes = Vec::with_capacity(GIFT_STYLES as usize);
        for style in 0..GIFT_STYLES as usize {
            gift_meshes.push(renderer.upload_mesh(&scene::build_gift(style))?);
        }

        let mut snow_rng = Rng::new(2026_1224);
        let mut snow = Vec::with_capacity(170);
        for _ in 0..170 {
            snow.push(SnowParticle {
                pos: Vec3::new(
                    snow_rng.range_f32(-38.0, 38.0),
                    snow_rng.range_f32(-22.0, 22.0),
                    snow_rng.range_f32(-12.0, 8.0),
                ),
                fall_speed: snow_rng.range_f32(0.8, 2.0),
                drift_phase: snow_rng.range_f32(0.0, TAU),
            });
        }

        let sim = HeistSim::new(seed_from_clock(&window));
        let best = load_u32(&window, BEST_KEY);
        let best_stash = load_u32(&window, BEST_STASH_KEY);
        let runs_played = load_u32(&window, RUNS_KEY).unwrap_or(0);

        let demo = document.url().map(|u| u.contains("?demo")).unwrap_or(false);

        let demo_coast = document.url().map(|u| u.contains("?demo=coast")).unwrap_or(false);

        let mut rope = engine::mesh::MeshBuilder::new();
        rope.add_box(Vec3::new(0.5, 0.0, 0.0), Vec3::new(1.0, 0.09, 0.09), [1.0, 1.0, 1.0]);

        Ok(Self {
            yeti_mesh: renderer.upload_mesh(&scene::build_yeti())?,
            sled_mesh: renderer.upload_mesh(&scene::build_sled())?,
            sack_mesh: renderer.upload_mesh(&scene::build_sack())?,
            rope_mesh: renderer.upload_mesh(&rope.build())?,
            gold_gift_mesh: renderer.upload_mesh(&scene::build_gold_gift())?,
            boulder_mesh: renderer.upload_mesh(&scene::build_boulder())?,
            cave_mesh: renderer.upload_mesh(&scene::build_cave())?,
            cave_glow_mesh: renderer.upload_mesh(&scene::build_cave_glow())?,
            workshop_mesh: renderer.upload_mesh(&scene::build_workshop())?,
            workshop_glow_mesh: renderer.upload_mesh(&scene::build_workshop_glow())?,
            marker_mesh: renderer.upload_mesh(&scene::build_marker())?,
            blob_mesh: renderer.upload_mesh(&scene::build_blob())?,
            aurora_mesh: renderer.upload_mesh(&scene::build_aurora())?,
            sky_mesh: renderer.upload_mesh(&scene::build_sky())?,
            mountain_mesh: renderer.upload_mesh(&scene::build_mountains())?,
            snow_mesh: renderer.upload_mesh(&scene::build_snowflake())?,
            spark_mesh: renderer.upload_mesh(&scene::build_spark())?,
            chunks: Vec::new(),
            window,
            canvas,
            hud,
            renderer,
            audio: SynthAudio::new(),
            gift_meshes,
            cam_x: sim.pos.x + 6.0,
            cam_y: sim.pos.y + 3.0,
            sack_pos: sim.pos + Vec2::new(-1.6, 0.6),
            sim,
            best,
            best_stash,
            runs_played,
            new_best: false,
            demo,
            demo_coast,
            timestep: FixedTimestep::new(1.0 / 120.0),
            last_time_ms: None,
            over_at_ms: 0.0,
            time: 0.0,
            cam_shake: 0.0,
            cam_zoom: 0.0,
            fov_kick: 0.0,
            cam_frac: 0.36,
            cam_ahead: 20.0,
            cam_off: Vec2::new(6.0, 3.0),
            cam_swing: Vec2::ZERO,
            cam_swing_v: Vec2::ZERO,
            cam_roll: 0.0,
            cam_prev_vel: Vec2::ZERO,
            path: Vec::new(),
            keys_tuck: 0,
            keys_lift: 0,
            ptr_tuck: false,
            ptr_lift: false,
            input_down: false,
            origin: Vec3::ZERO,
            sled_angle: 0.0,
            tumble_spin: 0.0,
            wobble: 0.0,
            wobble_v: 0.0,
            sack_vel: Vec2::ZERO,
            sack_r: sack_radius(0),
            spray_timer: 0.0,
            ava_spray_timer: 0.0,
            collect_chain: 0,
            collect_timer: 0.0,
            cheer: 0.0,
            flash: 0.0,
            snow,
            sparks: Vec::with_capacity(300),
            debris: Vec::new(),
            popups: Vec::new(),
            fx_rng: Rng::new(2026_777),
            last_pins: String::new(),
            last_status: "\u{0}".to_string(),
            last_popups_html: String::new(),
            last_banked: u32::MAX,
            last_sack: u32::MAX,
            last_mult: 0,
            last_leg_label: String::new(),
            last_coach: "",
            last_pads: String::new(),
            last_charge: -1,
            rush: 0.0,
            last_danger_close: false,
            last_danger_label: String::new(),
        })
    }

    fn restart(&mut self) {
        self.sim = HeistSim::new(seed_from_clock(&self.window));
        for c in self.chunks.drain(..) {
            self.renderer.delete_mesh(c.mesh);
        }
        self.cam_x = self.sim.pos.x + 6.0;
        self.cam_y = self.sim.pos.y + 3.0;
        self.cam_shake = 0.0;
        self.cam_zoom = 0.0;
        self.fov_kick = 0.0;
        self.cam_frac = 0.36;
        self.cam_ahead = 20.0;
        self.cam_off = Vec2::new(6.0, 3.0);
        self.cam_swing = Vec2::ZERO;
        self.cam_swing_v = Vec2::ZERO;
        self.cam_roll = 0.0;
        self.cam_prev_vel = Vec2::ZERO;
        self.rush = 0.0;
        self.sled_angle = 0.0;
        self.tumble_spin = 0.0;
        self.wobble = 0.0;
        self.wobble_v = 0.0;
        self.sack_pos = self.sim.pos + Vec2::new(-1.6, 0.6);
        self.sack_vel = Vec2::ZERO;
        self.sack_r = sack_radius(0);
        self.new_best = false;
        self.cheer = 0.0;
        self.flash = 0.0;
        self.sparks.clear();
        self.debris.clear();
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

    /// Push the held inputs into the sim. Any fresh press also wakes the audio and, once
    /// the results have had their moment, starts the next run.
    fn apply_input(&mut self, now_ms: f64) {
        let tuck = self.keys_tuck != 0 || self.ptr_tuck;
        let lift = self.keys_lift != 0 || self.ptr_lift;
        let down = tuck || lift;
        let pressed = down && !self.input_down;
        self.input_down = down;
        if pressed {
            self.audio.unlock();
            if self.sim.phase == Phase::Buried {
                if now_ms - self.over_at_ms < RETRY_DELAY_MS {
                    return;
                }
                // Instant retry: the same press that dismisses the results starts the next run.
                self.restart();
            }
        }
        if !self.demo {
            self.sim.set_input(tuck, lift);
        }
    }

    fn set_pointers(&mut self, tuck: bool, lift: bool, now_ms: f64) {
        self.ptr_tuck = tuck;
        self.ptr_lift = lift;
        self.apply_input(now_ms);
    }

    fn release_all(&mut self) {
        self.keys_tuck = 0;
        self.keys_lift = 0;
        self.set_pointers(false, false, 0.0);
    }

    /// Which input a key drives, and its bit: `(is_lift, bit)`. Left and right match the
    /// touch sides: left pops, right tucks.
    fn key_binding(key: &str) -> Option<(bool, u8)> {
        Some(match key {
            " " => (false, 1),
            "Enter" => (false, 2),
            "ArrowDown" => (false, 4),
            "s" | "S" => (false, 8),
            "ArrowRight" => (false, 16),
            "d" | "D" => (false, 32),
            "ArrowUp" => (true, 1),
            "w" | "W" => (true, 2),
            "ArrowLeft" => (true, 4),
            "a" | "A" => (true, 8),
            "Shift" => (true, 16),
            _ => return None,
        })
    }

    fn on_key_down(&mut self, ev: &KeyboardEvent, now_ms: f64) {
        let key = ev.key();
        if let Some((lift, bit)) = Self::key_binding(&key) {
            if key != "Shift" {
                ev.prevent_default();
            }
            if !ev.repeat() {
                if lift {
                    self.keys_lift |= bit;
                } else {
                    self.keys_tuck |= bit;
                }
                self.apply_input(now_ms);
            }
            return;
        }
        match key.as_str() {
            "r" | "R" if !ev.repeat() => self.restart(),
            "m" | "M" if !ev.repeat() => self.toggle_mute(),
            _ => {}
        }
    }

    fn on_key_up(&mut self, ev: &KeyboardEvent, now_ms: f64) {
        if let Some((lift, bit)) = Self::key_binding(&ev.key()) {
            if lift {
                self.keys_lift &= !bit;
            } else {
                self.keys_tuck &= !bit;
            }
            self.apply_input(now_ms);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_sparks(&mut self, origin: Vec3, count: usize, palette: &[[f32; 3]], speed: f32, bias: Vec3, gravity: f32) {
        for i in 0..count {
            if self.sparks.len() >= 320 {
                self.sparks.remove(0);
            }
            let ang = self.fx_rng.range_f32(0.0, TAU);
            let spd = self.fx_rng.range_f32(0.35, 1.0) * speed;
            let life = self.fx_rng.range_f32(0.4, 1.05);
            self.sparks.push(Spark {
                pos: origin,
                vel: Vec3::new(
                    ang.cos() * spd,
                    ang.sin().abs() * spd,
                    self.fx_rng.range_f32(-1.0, 1.0) * spd * 0.5,
                ) + bias,
                color: palette[i % palette.len()],
                scale: self.fx_rng.range_f32(0.65, 1.45),
                ttl: life,
                max_ttl: life,
                gravity,
                spin_phase: self.fx_rng.range_f32(0.0, TAU),
            });
        }
    }

    fn spawn_spill(&mut self, origin: Vec2, count: usize, carry: Vec2) {
        for _ in 0..count.min(16) {
            if self.debris.len() >= 48 {
                self.debris.remove(0);
            }
            let vel = Vec3::new(
                carry.x * 0.5 + self.fx_rng.range_f32(-7.0, 5.0),
                self.fx_rng.range_f32(6.0, 15.0),
                self.fx_rng.range_f32(-2.5, 1.2),
            );
            self.debris.push(Debris {
                pos: Vec3::new(origin.x, origin.y + 1.0, -0.2),
                vel,
                radius: self.fx_rng.range_f32(0.38, 0.6),
                style: (self.fx_rng.next_u64() % GIFT_STYLES as u64) as usize,
                spin: self.fx_rng.range_f32(-10.0, 10.0),
                ttl: 3.0,
                home: None,
            });
        }
    }

    fn spawn_stash_toss(&mut self, cave: Vec2, count: usize) {
        let home = Vec3::new(cave.x, cave.y + 1.4, -4.0);
        for i in 0..count.min(18) {
            if self.debris.len() >= 48 {
                self.debris.remove(0);
            }
            let from = self.sack_pos;
            self.debris.push(Debris {
                pos: Vec3::new(from.x, from.y + 0.4, -0.3),
                vel: Vec3::new(
                    self.fx_rng.range_f32(4.0, 14.0),
                    self.fx_rng.range_f32(9.0, 17.0),
                    self.fx_rng.range_f32(-3.0, 0.0),
                ),
                radius: self.fx_rng.range_f32(0.36, 0.55),
                style: (self.fx_rng.next_u64() % GIFT_STYLES as u64) as usize,
                spin: self.fx_rng.range_f32(-9.0, 9.0),
                ttl: 0.55 + i as f32 * 0.045,
                home: Some(home),
            });
        }
    }

    fn push_popup(&mut self, pos: Vec2, html: String, class: &'static str, ttl: f32) {
        if self.popups.len() >= 9 {
            self.popups.remove(0);
        }
        self.popups.push(Popup {
            pos: Vec3::new(pos.x, pos.y, 0.0),
            html,
            class,
            ttl,
            max_ttl: ttl,
        });
    }

    fn handle_events(&mut self, now_ms: f64) {
        for ev in self.sim.drain_events() {
            match ev {
                HeistEvent::Started => {
                    self.audio.play_ramp_launch();
                    self.audio.play_elf_panic(0.4);
                    self.runs_played += 1;
                    save_u32(&self.window, RUNS_KEY, self.runs_played);
                    let p = self.sim.pos;
                    self.push_popup(
                        p + Vec2::new(-5.0, 7.0),
                        "THIEF!<small>The alarm shook the mountain loose…</small>".to_string(),
                        "score-pop tone-miss",
                        1.8,
                    );
                }
                HeistEvent::Launched { pos, speed } => {
                    self.audio.play_boost_whoosh();
                    self.wobble_v += 3.0;
                    if speed > 22.0 {
                        self.fov_kick = (self.fov_kick + 0.4).min(1.0);
                    }
                    self.spawn_sparks(
                        Vec3::new(pos.x, pos.y + 0.2, 0.0),
                        8,
                        &SNOW_PUFF,
                        3.5,
                        Vec3::new(speed * 0.3, 2.0, 0.0),
                        9.0,
                    );
                }
                HeistEvent::Popped { pos, speed, power } => {
                    self.audio.play_bumper_boing(0.35 + 0.5 * power);
                    self.audio.play_boost_whoosh();
                    self.wobble_v += 5.0 * power;
                    // The camera's spring takes the kick: the yeti jumps up the frame.
                    self.cam_swing_v.y -= 3.0 * power;
                    self.fov_kick = (self.fov_kick + 0.3 * power).min(1.0);
                    self.spawn_sparks(
                        Vec3::new(pos.x, pos.y + 0.2, 0.0),
                        6 + (8.0 * power) as usize,
                        &SNOW_PUFF,
                        4.5,
                        Vec3::new(speed * 0.25, 3.0, 0.0),
                        10.0,
                    );
                }
                HeistEvent::Landed {
                    pos,
                    kind,
                    mult,
                    speed,
                    air_time,
                    air_bonus,
                } => {
                    let p3 = Vec3::new(pos.x, pos.y + 0.2, 0.0);
                    match kind {
                        Landing::Slick => {
                            self.audio.play_meter_lock(2);
                            self.audio.play_chimney_chime(mult.min(7), mult >= MAX_MULT);
                            self.wobble_v -= 4.0;
                            self.fov_kick = (self.fov_kick + 0.5).min(1.0);
                            self.flash = 1.0;
                            let col = MULT_COLORS[(mult as usize - 1).min(MULT_COLORS.len() - 1)];
                            self.spawn_sparks(
                                p3,
                                16,
                                &[col, [1.0, 1.0, 1.0]],
                                5.0,
                                Vec3::new(speed * 0.45, 1.5, 0.0),
                                6.0,
                            );
                            let label = if mult >= MAX_MULT {
                                format!("SLICK! ×{mult} MAX")
                            } else {
                                format!("SLICK! ×{mult}")
                            };
                            let bonus = if air_bonus > 0 {
                                format!("<small>{air_time:.1}s air +{air_bonus}</small>")
                            } else {
                                String::new()
                            };
                            self.push_popup(
                                pos + Vec2::Y * 3.2,
                                format!("{label}{bonus}"),
                                "score-pop tone-big",
                                1.0,
                            );
                        }
                        Landing::Soft => {
                            self.audio.play_snow_plop();
                            self.spawn_sparks(p3, 6, &SNOW_PUFF, 3.0, Vec3::Y, 9.0);
                        }
                        Landing::Bump => {
                            self.audio.play_snow_plop();
                            self.wobble_v -= 4.0;
                            self.spawn_sparks(p3, 10, &SNOW_PUFF, 4.0, Vec3::Y * 2.0, 11.0);
                        }
                        Landing::Thud => {
                            self.audio.play_snow_plop();
                            self.audio.play_wood_thump(0.35);
                            self.wobble_v -= 6.0;
                            self.cam_shake = self.cam_shake.max(0.08);
                            self.spawn_sparks(p3, 14, &SNOW_PUFF, 5.0, Vec3::Y * 2.0, 11.0);
                            self.push_popup(
                                pos + Vec2::Y * 3.0,
                                format!("BELLY FLOP!<small>dived onto the flat • multiplier ×{mult}</small>"),
                                "score-pop tone-miss",
                                0.9,
                            );
                        }
                        Landing::Wipeout => {
                            self.audio.play_wood_thump(0.95);
                            self.audio.play_snow_plop();
                            self.audio.play_elf_panic(-0.6);
                            self.cam_shake = 0.3;
                            self.tumble_spin = TAU;
                            self.spawn_sparks(p3, 30, &SNOW_PUFF, 8.0, Vec3::Y * 3.0, 12.0);
                            self.push_popup(
                                pos + Vec2::Y * 3.4,
                                "WIPEOUT!<small>dived into the uphill • avalanche gaining!</small>".to_string(),
                                "score-pop tone-miss tone-bad",
                                1.3,
                            );
                        }
                    }
                }
                HeistEvent::Collected { pos, gold, points, .. } => {
                    self.collect_chain = if self.collect_timer > 0.0 {
                        (self.collect_chain + 1).min(7)
                    } else {
                        0
                    };
                    self.collect_timer = 0.7;
                    self.audio.play_chimney_chime(self.collect_chain, gold);
                    let p3 = Vec3::new(pos.x, pos.y, 0.0);
                    if gold {
                        self.spawn_sparks(p3, 22, &GOLD_SPARKS, 6.0, Vec3::Y * 2.0, 7.0);
                        self.push_popup(
                            pos + Vec2::Y,
                            format!("+{points}<small>golden present!</small>"),
                            "score-pop tone-big",
                            1.0,
                        );
                    } else {
                        self.spawn_sparks(p3, 7, &CONFETTI, 4.0, Vec3::Y * 1.5, 7.5);
                    }
                }
                HeistEvent::Spilled { pos, count, points } => {
                    self.audio.play_gift_drop();
                    let carry = self.sim.vel;
                    self.spawn_spill(pos, count as usize, carry);
                    self.push_popup(
                        pos + Vec2::new(-1.0, 5.2),
                        format!("−{}<small>{count} presents spilled!</small>", fmt_n(points)),
                        "score-pop tone-miss tone-bad",
                        1.4,
                    );
                }
                HeistEvent::Stashed {
                    number,
                    pos,
                    loot,
                    bonus,
                    count,
                } => {
                    self.audio.play_fanfare(FanfareKind::Spare);
                    self.audio.play_elf_giggle(0.5);
                    self.cheer = 2.2;
                    self.flash = 1.0;
                    self.fov_kick = 1.0;
                    self.spawn_stash_toss(pos, (count as usize).max(3));
                    self.spawn_sparks(
                        Vec3::new(pos.x, pos.y + 3.0, -1.0),
                        40,
                        &CONFETTI,
                        9.0,
                        Vec3::Y * 5.0,
                        8.0,
                    );
                    self.push_popup(
                        pos + Vec2::new(2.0, 8.0),
                        format!(
                            "STASH {number}! +{}<small>sack {} + cave bonus {bonus} • avalanche held up!</small>",
                            fmt_n(loot + bonus),
                            fmt_n(loot),
                        ),
                        "score-pop tone-big",
                        2.2,
                    );
                }
                HeistEvent::Buried { pos, lost } => {
                    self.over_at_ms = now_ms;
                    let score = self.sim.banked;
                    self.new_best = score > 0 && self.best.map(|b| score > b).unwrap_or(true);
                    if self.new_best {
                        self.best = Some(score);
                        save_u32(&self.window, BEST_KEY, score);
                    }
                    let stashes = self.sim.stashes_reached;
                    if self.best_stash.map(|b| stashes > b).unwrap_or(stashes > 0) {
                        self.best_stash = Some(stashes);
                        save_u32(&self.window, BEST_STASH_KEY, stashes);
                    }
                    self.audio.play_explosion();
                    self.audio.play_elf_panic(-0.4);
                    self.audio.play_fanfare(if self.new_best {
                        FanfareKind::Strike
                    } else {
                        FanfareKind::Gutter
                    });
                    self.audio.set_roll_rumble(0.0, false);
                    let p3 = Vec3::new(pos.x, pos.y + 1.0, 0.0);
                    self.spawn_sparks(p3, 46, &SNOW_PUFF, 10.0, Vec3::new(6.0, 5.0, 0.0), 11.0);
                    let sack_count = self.sim.sack_count as usize;
                    if sack_count > 0 {
                        self.spawn_spill(pos, sack_count, Vec2::new(22.0, 0.0));
                    }
                    self.cam_shake = 0.4;
                    self.show_results(lost);
                }
            }
        }
    }

    fn show_results(&self, lost: u32) {
        let Some(el) = &self.hud.results else { return };
        let sim = &self.sim;
        let headline = match sim.stashes_reached {
            0 => "Buried before the first cave!".to_string(),
            1 => "Buried after 1 stash".to_string(),
            n => format!("Buried after {n} stashes"),
        };
        let best_line = if self.new_best {
            "<div class=\"result-new\">New best heist!</div>".to_string()
        } else {
            match self.best {
                Some(b) => format!("<div>Best: {} stashed</div>", fmt_n(b)),
                None => String::new(),
            }
        };
        let lost_line = if lost > 0 {
            format!(
                "<div class=\"result-lost\">{} still in the sack — lost under the snow</div>",
                fmt_n(lost)
            )
        } else {
            String::new()
        };
        let tip = if sim.stashes_reached == 0 && sim.slicks == 0 {
            "<div class=\"result-tip\">Tip: HOLD down the slopes, LET GO up the hills.</div>"
        } else if sim.wipeouts >= 3 {
            "<div class=\"result-tip\">Tip: wipeouts only happen when you dive onto red snow. Aim for the green.</div>"
        } else if sim.slicks < 6 {
            "<div class=\"result-tip\">Tip: float, then dive so the marker lands on green snow — longer flights, bigger SLICK.</div>"
        } else {
            ""
        };
        el.set_inner_html(&format!(
            "<div class=\"result-card\"><div>{headline}</div>\
             <div class=\"result-score\">{} stashed</div>\
             {lost_line}{best_line}\
             <div>{:.0} m • {} slick landings (best streak {}) • {} wipeouts • top {:.0} m/s</div>\
             {tip}<div class=\"result-again\">Press to go again</div></div>",
            fmt_n(sim.banked),
            sim.distance.max(0.0),
            sim.slicks,
            sim.best_streak,
            sim.wipeouts,
            sim.top_speed,
        ));
    }

    fn coach_prompt(&self) -> (&'static str, Cue) {
        let sim = &self.sim;
        if sim.phase != Phase::Playing {
            return ("", Cue::None);
        }
        // Coach beginners, and anyone who is wiping out more than landing slick.
        let struggling = sim.wipeouts >= 2 && sim.wipeouts > sim.slicks;
        let learning =
            (self.runs_played <= 3 && sim.stashes_reached < 2) || (sim.stashes_reached == 0 && sim.slicks < 3);
        if !learning && !struggling {
            return ("", Cue::None);
        }
        let stance = sim.stance();
        if sim.grounded {
            let slope = sim.world.slope(sim.pos.x);
            if slope < -0.08 && !sim.hold {
                ("TUCK →<small>hold to dive down the slope</small>", Cue::Tuck)
            } else if slope > 0.08 && sim.hold {
                ("LET GO<small>or the nose digs in</small>", Cue::Release)
            } else if slope > 0.12 && sim.pop_charge() >= 1.0 && sim.speed() > 16.0 {
                ("← POP<small>spring off the hill</small>", Cue::Lift)
            } else {
                ("", Cue::None)
            }
        } else {
            match sim.dive_forecast().map(|f| f.kind) {
                Some(Landing::Slick) if stance != Stance::Dive => {
                    ("DIVE →<small>marker on green snow — dive!</small>", Cue::Tuck)
                }
                Some(Landing::Wipeout) if stance == Stance::Dive => {
                    ("LET GO<small>red marker — don't dive!</small>", Cue::Release)
                }
                _ if stance == Stance::Neutral
                    && matches!(sim.float_forecast(), Some(f) if f.kind == Landing::Bump)
                    && !matches!(sim.glide_forecast(), Some(f) if f.kind == Landing::Bump) =>
                {
                    ("← GLIDE<small>hold to carry over the hill</small>", Cue::Lift)
                }
                _ => ("", Cue::None),
            }
        }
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
                Phase::Ready => self.sim.set_hold(true),
                Phase::Playing => {
                    let c = if self.demo_coast {
                        Default::default()
                    } else {
                        self.sim.autopilot()
                    };
                    self.sim.set_input(c.tuck, c.lift);
                }
                Phase::Buried => {
                    if now_ms - self.over_at_ms > 2500.0 {
                        self.restart();
                    }
                }
            }
        }
        let sim = &mut self.sim;
        self.timestep.advance(raw_dt, |dt| sim.step(dt));
        self.handle_events(now_ms);

        let sim = &self.sim;
        let playing = sim.phase == Phase::Playing;
        let speed = sim.speed();
        let slope = sim.world.slope(sim.pos.x);

        // Sled attitude: hug the snow, point along the flight path in the air.
        let target_angle = if sim.grounded {
            slope.atan()
        } else {
            (sim.vel.y.atan2(sim.vel.x.max(1.0)) * 0.8).clamp(-1.0, 0.9)
        };
        let k = (1.0 - (-16.0 * raw_dt).exp()).clamp(0.0, 1.0);
        self.sled_angle += (target_angle - self.sled_angle) * k;
        self.tumble_spin = (self.tumble_spin - raw_dt * TAU / 0.75).max(0.0);

        self.fov_kick = (self.fov_kick - raw_dt * 1.8).max(0.0);
        self.flash = (self.flash - raw_dt * 2.5).max(0.0);
        self.cheer = (self.cheer - raw_dt).max(0.0);
        self.collect_timer = (self.collect_timer - raw_dt).max(0.0);

        // Tuck when diving, stretch out when floating, spread right out in a glide.
        let stance = sim.stance();
        let wobble_target = if !playing {
            0.0
        } else if sim.grounded {
            if sim.hold { -0.2 } else { 0.0 }
        } else {
            match stance {
                Stance::Dive => -0.2,
                Stance::Neutral => 0.14,
                Stance::Glide => 0.3,
            }
        };
        let mut left = raw_dt;
        while left > 1e-5 {
            let h = left.min(1.0 / 120.0);
            self.wobble_v += ((wobble_target - self.wobble) * 170.0 - self.wobble_v * 11.0) * h;
            self.wobble = (self.wobble + self.wobble_v * h).clamp(-0.4, 0.45);
            left -= h;
        }

        // Cosmetic sack bouncing along behind on its strap, fattening with loot.
        let fwd = Vec2::new(self.sled_angle.cos(), self.sled_angle.sin());
        let up = Vec2::new(-fwd.y, fwd.x);
        let hitch = sim.pos + up * 0.7 - fwd * 0.9;
        let target_r = sack_radius(sim.sack_count);
        self.sack_r += (target_r - self.sack_r) * (1.0 - (-7.0 * raw_dt).exp());
        let link = 0.8 + self.sack_r;
        let mut left = raw_dt;
        while left > 1e-5 {
            let h = left.min(1.0 / 120.0);
            self.sack_vel.y -= 30.0 * h;
            self.sack_vel *= 1.0 - 1.2 * h;
            let mut p = self.sack_pos + self.sack_vel * h;
            let d = p - hitch;
            let dist = d.length();
            if dist > link {
                p = hitch + d * (link / dist);
            }
            let floor = sim.world.height(p.x) + self.sack_r * 0.8;
            if p.y < floor {
                p.y = floor;
            }
            self.sack_vel = (p - self.sack_pos) / h;
            if p.y <= floor + 1e-3 && self.sack_vel.y < 0.0 {
                self.sack_vel.y *= -0.35;
            }
            self.sack_pos = p;
            left -= h;
        }

        let (pos, hold, grounded, mult_now, phase_now) = (sim.pos, sim.hold, sim.grounded, sim.mult(), sim.phase);
        let gliding = playing && !grounded && stance == Stance::Glide;
        let lead = sim.lead();
        let ava_x = sim.avalanche_x;
        let ava_y = sim.world.height(ava_x);
        // Snow spray off the runners; a huge plume when the nose digs in up a hill.
        self.spray_timer -= raw_dt;
        if playing && grounded && self.spray_timer <= 0.0 && speed > 6.0 {
            let digging = hold && slope > 0.05;
            self.spray_timer = if digging { 0.012 } else { (0.6 / speed).max(0.02) };
            let col = MULT_COLORS[(mult_now as usize - 1).min(MULT_COLORS.len() - 1)];
            let at = Vec3::new(pos.x - fwd.x * 0.8, pos.y + 0.15, self.fx_rng.range_f32(-0.4, 0.4));
            if digging {
                self.spawn_sparks(at, 2, &SNOW_PUFF, 5.0, Vec3::new(speed * 0.5, 4.0, 0.0), 14.0);
            } else {
                let pal = [col, SNOW_PUFF[0]];
                self.spawn_sparks(at, 1, &pal, 1.6, Vec3::new(speed * 0.15, 1.2, 0.0), 8.0);
            }
        } else if gliding && self.spray_timer <= 0.0 {
            // Air streaming off the flared-out yeti.
            self.spray_timer = 0.035;
            let at = Vec3::new(
                pos.x - fwd.x * 0.6,
                pos.y + self.fx_rng.range_f32(0.6, 2.2),
                self.fx_rng.range_f32(-0.9, 0.9),
            );
            self.spawn_sparks(at, 1, &[[0.75, 0.95, 1.0]], 0.8, Vec3::new(-speed * 0.2, 0.2, 0.0), 1.0);
        } else if playing && !grounded && self.spray_timer <= 0.0 && mult_now >= 3 {
            self.spray_timer = 0.03;
            let col = MULT_COLORS[(mult_now as usize - 1).min(MULT_COLORS.len() - 1)];
            let at = Vec3::new(pos.x - fwd.x, pos.y + 0.8, self.fx_rng.range_f32(-0.4, 0.4));
            self.spawn_sparks(at, 1, &[col], 0.8, Vec3::ZERO, 0.5);
        }

        // Avalanche front: churning spray, rumble and shake as it closes in.
        let danger = if phase_now == Phase::Ready {
            0.0
        } else {
            (1.0 - lead / MAX_LEAD).clamp(0.0, 1.0)
        };
        self.ava_spray_timer -= raw_dt;
        if phase_now != Phase::Ready && self.ava_spray_timer <= 0.0 && lead < 70.0 {
            self.ava_spray_timer = 0.03;
            let (ax, ay) = (ava_x, ava_y);
            let z = self.fx_rng.range_f32(-9.0, 1.5);
            let rise = self.fx_rng.range_f32(0.0, 5.0);
            self.spawn_sparks(
                Vec3::new(ax + 0.5, ay + rise, z),
                2,
                &SNOW_PUFF,
                7.0,
                Vec3::new(9.0, 4.0, 0.0),
                13.0,
            );
        }
        if playing {
            self.audio
                .set_roll_rumble((danger * 0.85 + speed / MAX_SPEED * 0.25).clamp(0.05, 1.0), true);
            self.cam_shake = self.cam_shake.max(danger * danger * 0.13);
        }

        for flake in &mut self.snow {
            flake.pos.y -= flake.fall_speed * raw_dt;
            flake.pos.x += (self.time * 0.8 + flake.drift_phase).sin() * 0.45 * raw_dt;
            let dy = flake.pos.y - self.cam_y;
            if dy < -22.0 {
                flake.pos.y += 44.0;
            } else if dy > 22.0 {
                flake.pos.y -= 44.0;
            }
            let dx = flake.pos.x - self.cam_x;
            if dx > 38.0 {
                flake.pos.x -= 76.0;
            } else if dx < -38.0 {
                flake.pos.x += 76.0;
            }
        }

        for p in &mut self.sparks {
            p.ttl -= raw_dt;
            p.vel.y -= p.gravity * raw_dt;
            p.pos += p.vel * raw_dt;
        }
        self.sparks.retain(|p| p.ttl > 0.0);

        let world = &self.sim.world;
        for d in &mut self.debris {
            d.ttl -= raw_dt;
            if let Some(home) = d.home {
                let pull = (1.0 - (-9.0 * raw_dt).exp()).clamp(0.0, 1.0);
                d.vel *= 1.0 - 3.0 * raw_dt;
                d.pos += d.vel * raw_dt;
                d.pos += (home - d.pos) * pull;
            } else {
                d.vel.y -= 22.0 * raw_dt;
                d.pos += d.vel * raw_dt;
                let floor = world.height(d.pos.x) + d.radius;
                if d.pos.y < floor {
                    d.pos.y = floor;
                    d.vel = Vec3::new(d.vel.x * 0.6, d.vel.y.abs() * 0.4, d.vel.z * 0.6);
                    d.spin *= 0.6;
                }
            }
        }
        self.debris.retain(|d| d.ttl > 0.0);

        for p in &mut self.popups {
            p.ttl -= raw_dt;
        }
        self.popups.retain(|p| p.ttl > 0.0);
        self.cam_shake = (self.cam_shake - raw_dt * 0.9).max(0.0);

        self.sync_hud(now_ms);
        let view_proj = self.render(raw_dt);
        self.sync_popups(view_proj);
    }

    fn sync_hud(&mut self, now_ms: f64) {
        let sim = &self.sim;
        let best_str = self.best.map(fmt_n).unwrap_or_else(|| "—".to_string());
        let pins = format!(
            "Best: {best_str} stashed{}",
            match self.best_stash {
                Some(n) if n > 0 => format!(" • furthest cave: {n}"),
                _ => String::new(),
            }
        );
        if pins != self.last_pins {
            if let Some(el) = &self.hud.pins {
                el.set_text_content(Some(&pins));
            }
            self.last_pins = pins;
        }

        if sim.banked != self.last_banked {
            if let Some(el) = &self.hud.banked {
                el.set_text_content(Some(&fmt_n(sim.banked)));
            }
            self.last_banked = sim.banked;
        }
        if sim.sack_points != self.last_sack {
            if let Some(el) = &self.hud.sack {
                el.set_text_content(Some(&fmt_n(sim.sack_points)));
            }
            self.last_sack = sim.sack_points;
        }
        let mult = sim.mult();
        if mult != self.last_mult {
            if let Some(el) = &self.hud.mult {
                el.set_text_content(Some(&format!("×{mult}")));
                el.set_class_name(&format!("heist-mult heist-mult-{mult}"));
            }
            self.last_mult = mult;
        }

        let lead = sim.lead();
        let danger_pct = if sim.phase == Phase::Ready {
            0.0
        } else {
            (1.0 - lead / MAX_LEAD).clamp(0.0, 1.0) * 100.0
        };
        if let Some(el) = &self.hud.danger_fill {
            let _ = el.set_attribute("style", &format!("width:{danger_pct:.1}%"));
        }
        let close = sim.phase == Phase::Playing && lead < 16.0;
        if close != self.last_danger_close {
            if let Some(el) = &self.hud.danger {
                el.set_class_name(if close {
                    "heist-track heist-danger is-close"
                } else {
                    "heist-track heist-danger"
                });
            }
            self.last_danger_close = close;
        }
        let danger_label = match sim.phase {
            Phase::Ready => "Avalanche: asleep".to_string(),
            Phase::Buried => "Buried".to_string(),
            Phase::Playing if close => format!("AVALANCHE {:.0} m BEHIND!", lead.max(0.0)),
            Phase::Playing => format!("Avalanche {:.0} m behind", (lead / 5.0).round() * 5.0),
        };
        if danger_label != self.last_danger_label {
            if let Some(el) = &self.hud.danger_label {
                el.set_text_content(Some(&danger_label));
            }
            self.last_danger_label = danger_label;
        }

        let (leg_pct, leg_label) = match sim.next_stash() {
            Some(s) => {
                let len = crate::world::leg_length(s.number);
                let to_go = (s.x - sim.pos.x).max(0.0);
                (
                    (1.0 - to_go / len).clamp(0.0, 1.0) * 100.0,
                    format!("Cave {} in {:.0} m", s.number, (to_go / 10.0).ceil() * 10.0),
                )
            }
            None => {
                let n = sim.stashes_reached + 1;
                let len = crate::world::leg_length(n);
                let to_go = (sim.world.planned_stash_x() - sim.pos.x).max(0.0);
                (
                    (1.0 - to_go / len).clamp(0.0, 1.0) * 100.0,
                    format!("Cave {n} in {:.0} m", (to_go / 10.0).ceil() * 10.0),
                )
            }
        };
        if let Some(el) = &self.hud.leg_fill {
            let _ = el.set_attribute("style", &format!("width:{leg_pct:.1}%"));
        }
        if leg_label != self.last_leg_label {
            if let Some(el) = &self.hud.leg_label {
                el.set_text_content(Some(&leg_label));
            }
            self.last_leg_label = leg_label;
        }

        let (coach, cue) = self.coach_prompt();
        if coach != self.last_coach {
            if let Some(el) = &self.hud.coach {
                el.set_inner_html(coach);
                el.set_class_name(match cue {
                    Cue::Tuck => "heist-coach is-hold",
                    Cue::Lift => "heist-coach is-lift",
                    Cue::Release => "heist-coach is-release",
                    Cue::None => "heist-coach",
                });
            }
            self.last_coach = coach;
        }

        // The pads: what each side does right now, which are held, and which the coach wants.
        let mut pads = String::from("heist-pads");
        let mut flag = |on: bool, class: &str| {
            if on {
                pads.push(' ');
                pads.push_str(class);
            }
        };
        flag(sim.phase == Phase::Ready, "is-ready");
        flag(sim.phase == Phase::Buried, "is-over");
        flag(sim.phase == Phase::Playing && !sim.grounded, "in-air");
        flag(sim.hold, "tuck-down");
        flag(sim.lift, "lift-down");
        flag(cue == Cue::Tuck, "cue-tuck");
        flag(cue == Cue::Lift, "cue-lift");
        flag(cue == Cue::Release, "warn-tuck");
        if pads != self.last_pads {
            if let Some(el) = &self.hud.pads {
                el.set_class_name(&pads);
            }
            self.last_pads = pads;
        }
        // The pop pad fills as the legs load; in the air it is the glide and always ready.
        let charge = if sim.phase == Phase::Playing && sim.grounded {
            (sim.pop_charge() * 10.0).round() as i32
        } else {
            10
        };
        if charge != self.last_charge {
            if let Some(el) = &self.hud.pad_charge {
                let _ = el.set_attribute("style", &format!("transform:scaleY({:.1})", charge as f32 * 0.1));
            }
            self.last_charge = charge;
        }

        // The coach and the HUD carry the run; the banner only speaks between runs.
        let status = match sim.phase {
            Phase::Ready => {
                // The pads name the two sides; the banner only has to say go.
                if self.canvas.client_width() < self.canvas.client_height() {
                    "Press either side to go! (sideways sees further)".to_string()
                } else {
                    "Press either side to go!".to_string()
                }
            }
            Phase::Playing => String::new(),
            Phase::Buried => {
                if now_ms - self.over_at_ms > RETRY_DELAY_MS {
                    "Buried! Press to go again".to_string()
                } else {
                    "BURIED!".to_string()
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
        let mut html = String::new();
        for p in &self.popups {
            let age = p.max_ttl - p.ttl;
            let world = p.pos + Vec3::Y * (age * 1.6) - self.origin;
            let clip = view_proj * Vec4::new(world.x, world.y, world.z, 1.0);
            if clip.w <= 0.1 {
                continue;
            }
            let ndc = clip.truncate() / clip.w;
            let margin_x = if p.html.len() > 40 || vw < 520.0 {
                (vw * 0.45).min(250.0)
            } else {
                (vw * 0.25).min(130.0)
            };
            let px = ((ndc.x * 0.5 + 0.5) * vw).clamp(margin_x, (vw - margin_x).max(margin_x));
            let top = (vh * 0.3).clamp(120.0, 160.0);
            let py = ((1.0 - (ndc.y * 0.5 + 0.5)) * vh).clamp(top, (vh - 90.0).max(top));
            let opacity = (p.ttl / 0.35).clamp(0.0, 1.0);
            let pop = 1.0 + 0.45 * (1.0 - (age / 0.16).clamp(0.0, 1.0));
            html.push_str(&format!(
                r#"<div class="{}" style="left:{px:.1}px;top:{py:.1}px;opacity:{opacity:.2};transform:translate(-50%,-100%) scale({pop:.2});">{}</div>"#,
                p.class, p.html
            ));
        }
        if html != self.last_popups_html {
            layer.set_inner_html(&html);
            self.last_popups_html = html;
        }
    }

    fn sync_chunks(&mut self, min_x: f32, max_x: f32) {
        let lo = (min_x / scene::CHUNK_LEN).floor() as i32;
        let hi = (max_x / scene::CHUNK_LEN).floor() as i32;
        let mut i = 0;
        while i < self.chunks.len() {
            let idx = self.chunks[i].index;
            if idx < lo - 1 || idx > hi + 1 {
                let c = self.chunks.swap_remove(i);
                self.renderer.delete_mesh(c.mesh);
            } else {
                i += 1;
            }
        }
        let world = &self.sim.world;
        let first_x = world.keys.first().map(|k| k.x).unwrap_or(0.0);
        for idx in lo..=hi {
            let x0 = idx as f32 * scene::CHUNK_LEN;
            if self.chunks.iter().any(|c| c.index == idx) || x0 + scene::CHUNK_LEN > world.end_x() || x0 < first_x {
                continue;
            }
            let base_y = world.height(x0);
            if let Ok(mesh) = self
                .renderer
                .upload_mesh(&scene::build_terrain_chunk(world, idx, base_y))
            {
                self.chunks.push(Chunk {
                    index: idx,
                    base_y,
                    mesh,
                });
            }
        }
    }

    fn draw_strap(&self, a: Vec3, b: Vec3, thickness: f32, tint: [f32; 3]) {
        let d = b - a;
        let len = d.truncate().length();
        if len < 0.01 {
            return;
        }
        let m = Mat4::from_translation(a)
            * Mat4::from_rotation_z(d.y.atan2(d.x))
            * Mat4::from_scale(Vec3::new(len, thickness, thickness));
        self.renderer.draw_mesh(&self.rope_mesh, m, tint, 0.1, 0.05);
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
        let yeti = self.sim.pos;
        let vel = self.sim.vel;
        let phase = self.sim.phase;
        let aspect = (target_w as f32) / (target_h.max(1) as f32);
        let altitude = self.sim.altitude();
        let lead = self.sim.lead();

        // The flight still to come, flown as the yeti is holding it now: the camera frames it
        // and it is drawn as a dotted arc down to the snow.
        let mut path = std::mem::take(&mut self.path);
        let flight = self
            .sim
            .flight_path(PATH_DOT_SECS, &mut path)
            .filter(|_| self.sim.air_time > 0.1);
        let flying = flight.map(|f| Flight::new(yeti, f.pos, &path));

        // Camera: looks ahead down the slope, pulls back with speed, and in the air pulls back
        // as far as it takes to hold the whole flight — sled, arc and landing — in frame. It
        // glances back when the avalanche is breathing down.
        let slow_k = (1.0 - (-2.4 * raw_dt).exp()).clamp(0.0, 1.0);
        let zoom_target = match phase {
            Phase::Playing => {
                (((vel.length() - 12.0) / (MAX_SPEED - 12.0)).max(0.0) * 0.55 + (altitude / 20.0) * 0.6).clamp(0.0, 1.0)
            }
            Phase::Ready => 0.0,
            Phase::Buried => 0.1,
        };
        self.cam_zoom += (zoom_target - self.cam_zoom) * slow_k;
        // Rush: pace beyond a brisk cruise. It widens the lens while the framing holds (so the
        // camera closes in and the slope whips past) and smears the snowfall into streaks.
        let rush_target = match phase {
            Phase::Playing => ((vel.length() - 24.0) / (MAX_SPEED - 24.0)).clamp(0.0, 1.0),
            _ => 0.0,
        };
        self.rush += (rush_target - self.rush) * (1.0 - (-3.0 * raw_dt).exp());

        // Frame by look-ahead: the yeti sits near the left edge with a fixed stretch of slope
        // visible in front of it, whatever the screen shape. Phones in portrait pull way back.
        let portrait = aspect < 1.0;
        let fov = (if portrait { 62.0 } else { 52.0 } + 8.0 * self.cam_zoom + 12.0 * self.rush + 5.0 * self.fov_kick)
            .to_radians();
        let glance = match phase {
            Phase::Playing => ((30.0 - lead) / 20.0).clamp(0.0, 1.0),
            _ => 0.0,
        };
        let (frac, ahead) = match phase {
            Phase::Ready => (0.36, 20.0),
            Phase::Buried => (0.5, 14.0),
            Phase::Playing => {
                // The faster the sled, the further back in the frame it rides.
                let pace = ((vel.length() - 18.0) / (MAX_SPEED - 18.0)).clamp(0.0, 1.0);
                let mut base = if portrait { 0.16 } else { 0.3 } - 0.05 * pace;
                let mut ahead = if portrait { 19.0 } else { 30.0 } + if portrait { 8.0 } else { 14.0 } * self.cam_zoom;
                if let Some(f) = flying {
                    // A flight that outgrows the usual view slides the yeti back in the frame
                    // and then pulls the camera out until the landing is in it.
                    let limit = if portrait { CAM_MAX_AHEAD.1 } else { CAM_MAX_AHEAD.0 };
                    let big = ((f.ahead_needed(base, aspect) / ahead - 1.0) / 0.5).clamp(0.0, 1.0);
                    base = base.min(base + (CAM_AIR_FRAC - base) * big);
                    ahead = ahead.max(f.ahead_needed(base, aspect).min(limit));
                }
                (base + (0.5 - base) * glance * 0.85, ahead)
            }
        };
        self.cam_frac += (frac - self.cam_frac) * slow_k;
        // Pull back smartly when a flight opens up, and ease in again slowly: every press
        // moves the landing, and the view must not pump in and out with the player's thumbs.
        let ahead_rate = if ahead > self.cam_ahead {
            4.5
        } else if flying.is_some() {
            1.1
        } else {
            2.4
        };
        self.cam_ahead += (ahead - self.cam_ahead) * (1.0 - (-ahead_rate * raw_dt).exp()).clamp(0.0, 1.0);
        let view = framing::half_extent(self.cam_ahead, self.cam_frac.min(0.36), aspect);
        let (half_w, half_h) = (view.x, view.y);
        let dist = half_h / (fov * 0.5).tan();

        // Framing is kept relative to the yeti, so the view ahead never shrinks with speed.
        let frame_x = framing::lead(half_w, self.cam_frac);
        let frame_y = match phase {
            Phase::Ready => 3.4,
            Phase::Playing => {
                let look = self.sim.world.height(yeti.x + self.cam_ahead * 0.6);
                // Portrait has height to spare: sit the slope in the lower third and leave the
                // sky for big air.
                let riding = (look - yeti.y) * 0.4 + 2.6 + if portrait { half_h * 0.22 } else { 0.0 };
                // In the air, aim between the top of the arc and the landing instead. The
                // last moments of a flight hand back to the riding view.
                match (flying, flight) {
                    (Some(f), Some(land)) => {
                        let air = ((land.time - 0.15) / 0.45).clamp(0.0, 1.0);
                        riding + (f.aim() - riding) * air
                    }
                    _ => riding,
                }
            }
            Phase::Buried => 3.5,
        };
        let kx = (1.0 - (-5.0 * raw_dt).exp()).clamp(0.0, 1.0);
        let ky = (1.0 - (-if flying.is_some() { 4.5 } else { 7.0 } * raw_dt).exp()).clamp(0.0, 1.0);
        self.cam_off.x += (frame_x - self.cam_off.x) * kx;
        self.cam_off.y += (frame_y - self.cam_off.y) * ky;

        // Momentum: the camera is a weight towed behind the yeti on a spring. Every change in
        // the sled's velocity swings it the other way — it hangs back when a dive bites or a
        // slick kicks, sails on past when a wipeout stops the sled dead, and dips with the
        // thump of a landing — then it settles back onto its framing.
        let dv = if phase == Phase::Ready {
            Vec2::ZERO
        } else {
            vel - self.cam_prev_vel
        };
        self.cam_prev_vel = vel;
        self.cam_swing_v -= dv * Vec2::new(CAM_INERTIA_X, CAM_INERTIA_Y);
        let mut left = raw_dt;
        while left > 1e-5 {
            let h = left.min(1.0 / 120.0);
            let pull =
                -self.cam_swing * (CAM_SPRING * CAM_SPRING) - self.cam_swing_v * (2.0 * CAM_DAMPING * CAM_SPRING);
            self.cam_swing_v += pull * h;
            self.cam_swing += self.cam_swing_v * h;
            left -= h;
        }
        // The spring has stops, so the yeti can never be swung out of the frame.
        let stop = Vec2::new(half_w * 0.24, half_h * 0.3);
        for axis in 0..2 {
            if self.cam_swing[axis].abs() > stop[axis] {
                self.cam_swing[axis] = self.cam_swing[axis].clamp(-stop[axis], stop[axis]);
                self.cam_swing_v[axis] = 0.0;
            }
        }
        // And it banks with the flight path: the horizon tips to exaggerate every plunge
        // and climb.
        let roll_target = match phase {
            Phase::Playing => {
                let pitch = vel.y.atan2(vel.x.max(1.0));
                (-pitch * CAM_ROLL).clamp(-CAM_ROLL_MAX, CAM_ROLL_MAX) * (vel.length() / 24.0).clamp(0.0, 1.0)
            }
            _ => 0.0,
        };
        self.cam_roll += (roll_target - self.cam_roll) * (1.0 - (-3.5 * raw_dt).exp());

        self.cam_x = yeti.x + self.cam_off.x + self.cam_swing.x;
        self.cam_y = yeti.y + self.cam_off.y + self.cam_swing.y;
        // Never let the yeti leave the frame vertically.
        self.cam_y = self
            .cam_y
            .clamp(yeti.y + 3.0 - half_h * 0.72, yeti.y - 1.0 + half_h * 0.72);

        let cam_x = self.cam_x;
        let cam_y = self.cam_y;
        // Everything is drawn relative to a moving origin so the endless descent never runs
        // into float precision or the shader's ground-contact shading band.
        let origin = Vec3::new(cam_x.round(), cam_y.round() - 80.0, 0.0);
        self.origin = origin;
        let w = |x: f32, y: f32, z: f32| Vec3::new(x, y, z) - origin;

        let shake = if self.cam_shake > 0.002 {
            Vec3::new(
                (t * 58.0).sin() * self.cam_shake,
                (t * 49.0).cos() * self.cam_shake * 0.8,
                0.0,
            )
        } else {
            Vec3::ZERO
        };
        let cam_pos = w(cam_x, cam_y + 2.2, dist) + shake;
        let cam_target = w(cam_x, cam_y, 0.0) + shake * 0.4;
        // The shader fogs by distance from the camera; when the camera pulls far back (phones)
        // it is told a nearer eye point so the racing line stays crisp.
        let lit_cam = cam_target + (cam_pos - cam_target).normalize_or_zero() * dist.min(30.0);
        let proj = glam::camera::rh::proj::opengl::perspective(fov, aspect, 0.5, 320.0);
        let cam_up = Vec3::new(-self.cam_roll.sin(), self.cam_roll.cos(), 0.0);
        let view = glam::camera::rh::view::look_at_mat4(cam_pos, cam_target, cam_up);
        let view_proj = proj * view;

        self.sync_chunks(cam_x - half_w - 34.0, cam_x + half_w + 30.0);

        let forecast = self.sim.dive_forecast();
        let mult = self.sim.mult();
        let mult_col = MULT_COLORS[(mult as usize - 1).min(MULT_COLORS.len() - 1)];

        let mut point_pos = [Vec3::new(0.0, -500.0, 0.0); 4];
        let mut point_col = [[0.0_f32; 3]; 4];
        point_pos[0] = w(yeti.x, yeti.y + 1.6, 3.4);
        point_col[0] = lerp3([0.40, 0.52, 0.85], mult_col, 0.35 + 0.5 * self.flash);
        if let Some(s) = self
            .sim
            .world
            .stashes
            .iter()
            .find(|s| (s.x - cam_x).abs() < half_w + 20.0)
        {
            point_pos[1] = w(s.x, s.y + 2.0, -1.0);
            point_col[1] = [1.5, 0.9, 0.4];
        }
        if cam_x - half_w < 20.0 {
            point_pos[2] = w(-8.0, self.sim.world.height(-8.0) + 2.5, -2.5);
            point_col[2] = [1.3, 0.85, 0.4];
        }
        let env = LightingEnv {
            clear_color: [0.04, 0.075, 0.19],
            fog_color: [0.07, 0.12, 0.27],
            light_dir: Vec3::new(-0.34, 0.80, 0.54).normalize(),
            key_color: [0.90, 0.95, 1.05],
            sky_color: [0.42, 0.58, 0.92],
            ground_color: [0.22, 0.28, 0.46],
            point_pos,
            point_col,
        };
        self.renderer
            .begin_frame_env(target_w as i32, target_h as i32, &env, view_proj, lit_cam);

        // Sky, moon and far peaks glued to the camera.
        let twinkle = 0.9 + 0.1 * (t * 2.2).sin();
        self.renderer.draw_mesh(
            &self.sky_mesh,
            Mat4::from_translation(w(cam_x, cam_y - 6.0, 0.0)),
            [twinkle, twinkle, twinkle],
            0.0,
            1.0,
        );
        let parallax = 0.86;
        let base = (cam_x * (1.0 - parallax) / scene::MOUNTAIN_PERIOD).floor();
        for n in -2..=2 {
            let x = cam_x * parallax + (base + n as f32) * scene::MOUNTAIN_PERIOD;
            self.renderer.draw_mesh(
                &self.mountain_mesh,
                Mat4::from_translation(w(x, cam_y - 19.0, 0.0)),
                white,
                0.05,
                0.05,
            );
        }

        // The slope.
        for c in &self.chunks {
            let x0 = c.index as f32 * scene::CHUNK_LEN;
            self.renderer
                .draw_mesh(&c.mesh, Mat4::from_translation(w(x0, c.base_y, 0.0)), white, 0.3, 0.06);
        }

        // Summit workshop the sack came from.
        if cam_x - half_w < 30.0 {
            let m = Mat4::from_translation(w(-9.0, self.sim.world.height(-9.0), 0.0));
            self.renderer.draw_mesh(&self.workshop_mesh, m, white, 0.1, 0.05);
            let alarm = if phase == Phase::Ready {
                1.0
            } else {
                0.6 + 0.4 * (t * 14.0).sin()
            };
            let tint = if phase == Phase::Ready {
                white
            } else {
                [1.0, alarm * 0.5, alarm * 0.4]
            };
            self.renderer.draw_mesh(&self.workshop_glow_mesh, m, tint, 0.0, 1.0);
        }

        // Stash caves with cheering yeti cubs.
        for s in &self.sim.world.stashes {
            if (s.x - cam_x).abs() > half_w + 26.0 {
                continue;
            }
            let m = Mat4::from_translation(w(s.x, s.y, 0.0));
            self.renderer.draw_mesh(&self.cave_mesh, m, white, 0.12, 0.05);
            let flick = 0.85 + 0.15 * (t * 9.0 + s.x).sin();
            self.renderer
                .draw_mesh(&self.cave_glow_mesh, m, [flick, flick, flick], 0.0, 1.0);
            let reached = s.number <= self.sim.stashes_reached;
            for (k, dx) in [-2.6_f32, 2.4].into_iter().enumerate() {
                let hop_rate = if reached && self.cheer > 0.0 { 13.0 } else { 5.0 };
                let hop =
                    (t * hop_rate + k as f32 * 1.7).sin().abs() * if reached && self.cheer > 0.0 { 1.3 } else { 0.35 };
                let cub = Mat4::from_translation(w(s.x + dx, s.y + 0.52 + hop, -3.4))
                    * Mat4::from_rotation_y(-0.5 + k as f32)
                    * Mat4::from_scale(Vec3::splat(0.62));
                self.renderer.draw_mesh(&self.yeti_mesh, cub, white, 0.2, 0.3);
            }
        }

        // Presents.
        for g in &self.sim.world.gifts {
            if (g.pos.x - cam_x).abs() > half_w + 6.0 || (g.pos.y - cam_y).abs() > half_h + 8.0 {
                continue;
            }
            let bob = (t * 2.2 + g.id as f32 * 0.7).sin() * 0.14;
            let yaw = t * 1.4 + g.id as f32 * 0.8;
            let (mesh, r, glow) = if g.gold {
                (&self.gold_gift_mesh, 0.78, 0.75 + 0.2 * (t * 5.0 + g.id as f32).sin())
            } else {
                (&self.gift_meshes[g.style as usize % self.gift_meshes.len()], 0.5, 0.5)
            };
            let m = Mat4::from_translation(w(g.pos.x, g.pos.y + bob, 0.0))
                * Mat4::from_rotation_y(yaw)
                * Mat4::from_rotation_z((t * 1.7 + g.id as f32).sin() * 0.2)
                * Mat4::from_scale(Vec3::splat(r));
            self.renderer.draw_mesh(mesh, m, white, 0.55, glow);
        }

        // Shadow blob on the snow under an airborne yeti.
        if phase == Phase::Playing && altitude > 0.4 {
            let gx = yeti.x;
            let gy = self.sim.world.height(gx);
            let slope = self.sim.world.slope(gx);
            let s = (1.5 - altitude * 0.035).max(0.6);
            let m = Mat4::from_translation(w(gx, gy + 0.06, 0.0))
                * Mat4::from_rotation_z(slope.atan())
                * Mat4::from_scale(Vec3::new(s, 1.0, s * 0.8));
            self.renderer
                .draw_mesh(&self.blob_mesh, m, [0.16, 0.22, 0.42], 0.0, 0.7);
        }

        // The avalanche: a wall of tumbling snow boulders.
        if phase != Phase::Ready && self.sim.avalanche_x > cam_x - half_w - 30.0 {
            let ax = self.sim.avalanche_x;
            for k in 0..16 {
                let kf = k as f32;
                let r = 2.8 + (k % 4) as f32 * 0.95 + (kf * 1.3).sin().abs();
                let bx = ax - r * 0.55 - (k / 2) as f32 * 3.4 + (t * 2.3 + kf).sin() * 0.7;
                let hop = (t * (3.0 + (k % 3) as f32) + kf * 1.7).sin().abs() * 1.6;
                let by = self.sim.world.height(bx) + r * 0.45 + hop + (k % 2) as f32 * 2.2;
                let z = [0.6, -3.5, -8.0, -1.6, -11.5, 1.2][k % 6];
                let m = Mat4::from_translation(w(bx, by, z))
                    * Mat4::from_rotation_z(-t * (2.0 + (k % 3) as f32) + kf)
                    * Mat4::from_rotation_x(kf * 0.9)
                    * Mat4::from_scale(Vec3::splat(r));
                self.renderer.draw_mesh(&self.boulder_mesh, m, white, 0.15, 0.22);
            }
        }

        // Yeti on the stolen sled, sack in tow.
        let edge_dust = if phase == Phase::Playing {
            {
                let near = (1.0 - lead / (MAX_LEAD * 0.75)).clamp(0.0, 1.0);
                0.04 + 0.96 * near * near.sqrt()
            }
        } else {
            0.0
        };
        let angle = self.sled_angle + self.tumble_spin;
        let fwd = Vec2::new(angle.cos(), angle.sin());
        let up = Vec2::new(-fwd.y, fwd.x);
        let tall = 1.0 + self.wobble;
        let wide = 1.0 / tall.max(0.5).sqrt();
        let buried = phase == Phase::Buried;
        if !buried {
            let lift = if self.tumble_spin > 0.0 { 1.2 } else { 0.0 };
            let base = yeti + Vec2::Y * lift;
            let sled_m = Mat4::from_translation(w(base.x, base.y, 0.0))
                * Mat4::from_rotation_z(angle)
                * Mat4::from_scale(Vec3::splat(SLED_SCALE));
            self.renderer.draw_mesh(&self.sled_mesh, sled_m, white, 0.5, 0.25);

            let lean = match (self.sim.grounded, self.sim.stance()) {
                (true, _) if self.sim.hold => -0.32,
                (true, _) => 0.0,
                (false, Stance::Dive) => -0.32,
                (false, Stance::Neutral) => 0.16,
                (false, Stance::Glide) => 0.30,
            };
            let seat = base + up * (0.2 * SLED_SCALE + 0.80 * YETI_SCALE * tall);
            let yeti_m = Mat4::from_translation(w(seat.x, seat.y, 0.0))
                * Mat4::from_rotation_z(angle + lean)
                * Mat4::from_scale(Vec3::new(YETI_SCALE * wide, YETI_SCALE * tall, YETI_SCALE * wide));
            let glow = 0.5 + 0.3 * self.flash;
            self.renderer.draw_mesh(
                &self.yeti_mesh,
                yeti_m,
                lerp3(white, mult_col, 0.25 * self.flash),
                0.28,
                glow,
            );

            let hitch = base + up * 0.7 - fwd * 0.9;
            self.draw_strap(
                w(hitch.x, hitch.y, -0.2),
                w(self.sack_pos.x, self.sack_pos.y, -0.3),
                0.8,
                [0.46, 0.32, 0.17],
            );
        } else {
            // Only the feet stick out of the snow.
            let kick = (t * 22.0).sin() * 0.2;
            let m = Mat4::from_translation(w(yeti.x, yeti.y + 0.35, 0.4))
                * Mat4::from_rotation_z(std::f32::consts::PI + kick)
                * Mat4::from_scale(Vec3::splat(YETI_SCALE));
            self.renderer.draw_mesh(&self.yeti_mesh, m, white, 0.28, 0.36);
        }
        if !buried {
            let to_hitch = yeti + up * 0.7 - self.sack_pos;
            let sack_m = Mat4::from_translation(w(self.sack_pos.x, self.sack_pos.y, -0.3))
                * Mat4::from_rotation_z(to_hitch.y.atan2(to_hitch.x) - FRAC_PI_2)
                * Mat4::from_scale(Vec3::new(self.sack_r, self.sack_r * 0.94, self.sack_r));
            self.renderer.draw_mesh(&self.sack_mesh, sack_m, white, 0.12, 0.14);
        }

        // Loose presents.
        for d in &self.debris {
            let fade = (d.ttl / 0.3).clamp(0.0, 1.0);
            let m = Mat4::from_translation(d.pos - origin)
                * Mat4::from_rotation_z(d.spin * d.ttl)
                * Mat4::from_scale(Vec3::splat(d.radius * fade));
            self.renderer.draw_mesh(&self.gift_meshes[d.style], m, white, 0.45, 0.4);
        }

        for p in &self.sparks {
            let frac = (p.ttl / p.max_ttl).clamp(0.0, 1.0);
            let s = p.scale * (0.3 + 0.7 * frac);
            let rot = Quat::from_euler(glam::EulerRot::YXZ, t * 7.0 + p.spin_phase, t * 5.0 + p.spin_phase, 0.0);
            let m = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, p.pos - origin);
            self.renderer.draw_mesh(&self.spark_mesh, m, p.color, 0.1, 0.85);
        }

        // At pace the flakes smear into streaks along the sled's line of flight.
        let streak = Mat4::from_rotation_z(vel.y.atan2(vel.x.max(1.0)))
            * Mat4::from_scale(Vec3::new(1.0 + 18.0 * self.rush * self.rush, 1.0, 1.0));
        for flake in &self.snow {
            self.renderer.draw_mesh(
                &self.snow_mesh,
                Mat4::from_translation(flake.pos - origin) * streak,
                [0.96, 0.98, 1.0],
                0.0,
                0.85,
            );
        }

        // Aurora ribbons in the far sky.
        let aurora_parallax = 0.8;
        let abase = (cam_x * (1.0 - aurora_parallax) / scene::AURORA_PERIOD).floor();
        for n in -2..=2 {
            let x = cam_x * aurora_parallax + (abase + n as f32) * scene::AURORA_PERIOD;
            self.renderer.draw_translucent(
                &self.aurora_mesh,
                Mat4::from_translation(w(x, cam_y + 4.0 + (t * 0.7).sin() * 1.5, 0.0)),
                white,
                0.96,
                0.07 + 0.02 * (t * 1.4).sin(),
            );
        }

        // Snow dust boiling in from the left edge: the avalanche is never far behind, and the
        // thicker the dust, the closer it is.
        if edge_dust > 0.02 {
            let left = cam_x - half_w;
            for k in 0..7 {
                let kf = k as f32;
                let y = cam_y - half_h + (kf + 0.5) / 7.0 * 2.0 * half_h;
                let r = half_h * (0.22 + 0.12 * (t * 1.7 + kf * 2.1).sin().abs());
                let reach = half_w * (0.02 + 0.30 * edge_dust) + (t * 2.6 + kf).sin() * 1.2;
                let m = Mat4::from_translation(w(left - r * 0.75 + reach, y, 2.5))
                    * Mat4::from_rotation_z(-t * 1.3 + kf)
                    * Mat4::from_scale(Vec3::splat(r));
                self.renderer
                    .draw_translucent(&self.boulder_mesh, m, [1.0, 1.0, 1.0], 0.9, 0.10 + 0.34 * edge_dust);
            }
        }

        // Flight path: a dotted arc from the sled to where it comes down if nothing changes.
        // The dots are evenly spaced in time, so they spread out where the sled is fast.
        if let Some(land) = flight
            && land.time > 0.3
        {
            let size = (half_w / 22.0).max(1.0);
            // Sized against the screen, not the slope, so they survive the pull-back.
            let dot = half_w.min(half_h) * 0.016;
            for p in path.iter().filter(|p| p.x > yeti.x + 1.6) {
                let m = Mat4::from_translation(w(p.x, p.y + 0.5, 0.6)) * Mat4::from_scale(Vec3::splat(dot));
                self.renderer
                    .draw_overlay(&self.boulder_mesh, m, [0.82, 0.92, 1.0], 0.8);
            }
            // A float has no marker of its own: cap its arc with one. (A dive ends on the
            // landing marker and a glide on the reach chevron, both drawn below.)
            if self.sim.stance() == Stance::Neutral && land.pos.x < cam_x + half_w * 0.9 {
                let col = if land.kind == Landing::Bump {
                    [1.0, 0.72, 0.25]
                } else {
                    [0.92, 0.95, 1.0]
                };
                let m = Mat4::from_translation(w(land.pos.x, land.pos.y + 0.25, 0.6))
                    * Mat4::from_rotation_z(self.sim.world.slope(land.pos.x).atan())
                    * Mat4::from_scale(Vec3::new(1.7, 1.0, 2.6) * (size * 0.6));
                self.renderer.draw_overlay(&self.marker_mesh, m, col, 0.8);
            }
        }
        self.path = path;

        // Landing marker: where a dive from this instant comes down, and what it would be.
        // Green = slick, red = wipeout. Pinned to the screen edge as an arrow when it is ahead
        // of the view.
        if let Some(f) = forecast
            && self.sim.air_time > 0.1
            && f.time > 0.08
        {
            let col = match f.kind {
                Landing::Slick => [0.30, 1.0, 0.50],
                Landing::Wipeout => [1.0, 0.25, 0.22],
                Landing::Thud => [1.0, 0.62, 0.20],
                _ => [0.92, 0.95, 1.0],
            };
            let pulse = 1.0 + 0.12 * (t * 10.0).sin();
            let edge = cam_x + half_w * 0.9;
            let size = (half_w / 22.0).max(1.0);
            let m = if f.pos.x > edge {
                let y = f.pos.y.clamp(cam_y - half_h * 0.7, cam_y + half_h * 0.6) + 1.5;
                Mat4::from_translation(w(edge, y, 0.6))
                    * Mat4::from_rotation_x(FRAC_PI_2)
                    * Mat4::from_scale(Vec3::splat(1.6 * size * pulse))
            } else {
                let slope = self.sim.world.slope(f.pos.x);
                Mat4::from_translation(w(f.pos.x, f.pos.y + 0.25, 0.6))
                    * Mat4::from_rotation_z(slope.atan())
                    * Mat4::from_scale(Vec3::new(1.7 * pulse, 1.0, 2.6 * pulse) * size)
            };
            self.renderer.draw_overlay(&self.marker_mesh, m, col, 0.95);
        }

        // Glide reach: a pale chevron where a full glide would set down. Between it and the
        // dive marker is the stretch of slope the yeti can still choose from.
        if self.sim.air_time > 0.1
            && self.sim.stance() != Stance::Dive
            && let Some(f) = self.sim.glide_forecast()
        {
            let edge = cam_x + half_w * 0.9;
            if f.time > 0.12 && f.pos.x < edge {
                let size = (half_w / 22.0).max(1.0) * 0.6;
                let slope = self.sim.world.slope(f.pos.x);
                let col = if f.kind == Landing::Bump {
                    [1.0, 0.72, 0.25]
                } else {
                    [0.55, 0.9, 1.0]
                };
                let m = Mat4::from_translation(w(f.pos.x, f.pos.y + 0.25, 0.6))
                    * Mat4::from_rotation_z(slope.atan())
                    * Mat4::from_scale(Vec3::new(1.7, 1.0, 2.6) * size);
                self.renderer.draw_overlay(&self.marker_mesh, m, col, 0.7);
            }
        }

        if self.sim.stance() == Stance::Neutral
            && self.sim.air_time > 0.1
            && let Some(f) = self.sim.float_forecast()
        {
            let edge = cam_x + half_w * 0.9;
            if f.kind == Landing::Bump && f.time > 0.12 && f.pos.x < edge {
                let size = (half_w / 22.0).max(1.0) * 0.6;
                let slope = self.sim.world.slope(f.pos.x);
                let m = Mat4::from_translation(w(f.pos.x, f.pos.y + 0.25, 0.6))
                    * Mat4::from_rotation_z(slope.atan())
                    * Mat4::from_scale(Vec3::new(1.7, 1.0, 2.6) * size);
                self.renderer.draw_overlay(&self.marker_mesh, m, [1.0, 0.72, 0.25], 0.8);
            }
        }

        view_proj
    }
}

fn seed_from_clock(window: &Window) -> u64 {
    let ms = window.performance().map(|p| p.now()).unwrap_or(0.0);
    let wall = js_sys::Date::now();
    ((wall as u64) ^ ((ms * 1000.0) as u64).rotate_left(17)) | 1
}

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
    // Pointers pick their input by which half of the canvas they land on, matching the pads
    // (left: pop / glide, right: tuck / dive). The mouse's second button is always the pop, so
    // one hand on the mouse can still do both.
    let touches: Rc<RefCell<Vec<(i32, bool)>>> = Rc::new(RefCell::new(Vec::new()));
    // What the mouse holds: the side its main button went down on (`Some(is_lift)`), and
    // whether its second button is down.
    let mouse_held: Rc<std::cell::Cell<(Option<bool>, bool)>> = Rc::new(std::cell::Cell::new((None, false)));
    // Fold the buttons now down into what the mouse holds. `side` is where the pointer is,
    // when the event can tell.
    let mouse_state = |held: (Option<bool>, bool), buttons: u16, side: Option<bool>| {
        let main = if buttons & 1 != 0 {
            held.0.or(side).or(Some(false))
        } else {
            None
        };
        (main, buttons & 2 != 0)
    };
    let now_ms = {
        let perf = perf.clone();
        move || perf.as_ref().map(|p| p.now()).unwrap_or(0.0)
    };
    let push_pointers = {
        let st = Rc::clone(&state);
        let touches = Rc::clone(&touches);
        let mouse = Rc::clone(&mouse_held);
        let now_ms = now_ms.clone();
        move || {
            let (main, second) = mouse.get();
            let (mut tuck, mut lift) = (main == Some(false), main == Some(true) || second);
            for &(_, is_lift) in touches.borrow().iter() {
                tuck |= !is_lift;
                lift |= is_lift;
            }
            st.borrow_mut().set_pointers(tuck, lift, now_ms());
        }
    };

    {
        let touches = Rc::clone(&touches);
        let mouse = Rc::clone(&mouse_held);
        let push = push_pointers.clone();
        let canvas_el = canvas.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            ev.prevent_default();
            let is_lift = ev.offset_x() * 2 < canvas_el.client_width();
            if ev.pointer_type() == "mouse" {
                mouse.set(mouse_state(mouse.get(), ev.buttons(), Some(is_lift)));
            } else {
                let id = ev.pointer_id();
                let mut held = touches.borrow_mut();
                held.retain(|&(other, _)| other != id);
                held.push((id, is_lift));
            }
            push();
        });
        canvas
            .add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointerdown bind failed: {e:?}"))?;
        cb.forget();
    }

    {
        // A second mouse button going down or up mid-hold arrives as a move, not a down/up.
        let mouse = Rc::clone(&mouse_held);
        let push = push_pointers.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            let held = mouse.get();
            if ev.pointer_type() == "mouse" && held != (None, false) {
                let next = mouse_state(held, ev.buttons(), None);
                if next != held {
                    mouse.set(next);
                    push();
                }
            }
        });
        window
            .add_event_listener_with_callback("pointermove", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointermove bind failed: {e:?}"))?;
        cb.forget();
    }

    {
        let touches = Rc::clone(&touches);
        let mouse = Rc::clone(&mouse_held);
        let push = push_pointers.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            if ev.pointer_type() == "mouse" {
                if mouse.get() == (None, false) {
                    return;
                }
                mouse.set(mouse_state(mouse.get(), ev.buttons(), None));
            } else {
                let id = ev.pointer_id();
                touches.borrow_mut().retain(|&(other, _)| other != id);
            }
            push();
        });
        window
            .add_event_listener_with_callback("pointerup", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointerup bind failed: {e:?}"))?;
        window
            .add_event_listener_with_callback("pointercancel", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointercancel bind failed: {e:?}"))?;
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
        let cb = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
            st.borrow_mut().on_key_up(&ev, now_ms());
        });
        window
            .add_event_listener_with_callback("keyup", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("keyup bind failed: {e:?}"))?;
        cb.forget();
    }

    {
        let st = Rc::clone(&state);
        let touches = Rc::clone(&touches);
        let mouse = Rc::clone(&mouse_held);
        let cb = Closure::<dyn FnMut()>::new(move || {
            touches.borrow_mut().clear();
            mouse.set((None, false));
            st.borrow_mut().release_all();
        });
        window
            .add_event_listener_with_callback("blur", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("blur bind failed: {e:?}"))?;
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
