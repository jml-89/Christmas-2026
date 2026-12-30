use std::f32::consts::TAU;
use std::fmt::Write as _;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use engine::ui::{App, Node, Page, PopupLook, Popups, Projector, Store};
use glam::{Mat3, Mat4, Quat, Vec3};
use wasm_bindgen::JsCast;
use web_sys::{Element, Event, KeyboardEvent, PointerEvent};

use crate::controls::{Style, Surfer};
use crate::scene;
use crate::shape;
use crate::sim::{
    BAIL_TIME, COUNTING_WAVES, Card, FALL_PENALTY, Judge, MEDAL_TENTHS, Medal, POCKET, Phase, SHOULDER_START,
    SectionKind, SurfEvent, SurfSim, TUMBLE_TIME, TurnKind, WAVES_PER_HEAT, Wave, critical, medal_for,
};

/// Best heat total, in tenths of a point.
const BEST_KEY: &str = "yeti-surflympics-best-heat";
const HEATS_KEY: &str = "yeti-surflympics-heats-surfed";
/// Milliseconds after the heat ends before a press starts the next one.
const RETRY_DELAY_MS: f64 = 1400.0;

/// Render units per metre. The engine's haze starts 20 units from the camera and is thick by
/// 58, so the scene is drawn small enough to see a long way down the wave through it.
const S: f32 = 0.3;
const YETI_SCALE: f32 = 1.35;

const HUD_HTML: &str = r#"
<div class="surf-map" aria-hidden="true">
  <div id="surf-map-track" class="surf-map-track"></div>
  <i id="surf-map-foam" class="surf-map-foam"></i>
  <i id="surf-map-yeti" class="surf-map-yeti"></i>
</div>
<div class="surf-judges">
  <div id="surf-judge-0" class="surf-judge is-rip"><small>Rip &middot; turns</small><b id="surf-j0">0.0</b><i><u id="surf-j0-bar"></u></i></div>
  <div id="surf-judge-1" class="surf-judge is-loft"><small>Loft &middot; airs</small><b id="surf-j1">0.0</b><i><u id="surf-j1-bar"></u></i></div>
  <div id="surf-judge-2" class="surf-judge is-deep"><small>Deep &middot; tube</small><b id="surf-j2">0.0</b><i><u id="surf-j2-bar"></u></i></div>
</div>
<div id="surf-crit" class="surf-crit"><b id="surf-crit-x"></b><small id="surf-crit-where"></small></div>
"#;

const LEGEND: &str = "Hold: climb the wave &bull; Let go: drop &bull; Tap in the air: spin";

/// What to try next, by which judge liked the last wave least ([`Judge::ALL`] order).
const TIPS: [&str; 3] = [
    "Rip wants turns: hold up the face, then let go just under the lip.",
    "Loft wants airs: hold right through the lip, then tap for each spin.",
    "Deep wants the tube: in a purple barrel, let the lip come over you. Under it, high is fast and low is deep.",
];
const TIP_CURL: &str = "Everything scores more close to the curl. Let go and wait on the flats to let it catch up.";

const SPRAY: [[f32; 3]; 3] = [[0.96, 1.0, 1.0], [0.70, 0.94, 1.0], [0.48, 0.84, 0.98]];
const CONFETTI: [[f32; 3]; 4] = [
    [1.0, 0.82, 0.30],
    [0.74, 0.50, 1.0],
    [0.40, 0.95, 0.80],
    [1.0, 0.45, 0.50],
];

struct Spark {
    pos: Vec3,
    vel: Vec3,
    life: f32,
    max_life: f32,
    size: f32,
    col: [f32; 3],
    gravity: f32,
}

struct Flake {
    pos: Vec3,
    speed: f32,
    phase: f32,
}

struct Hud {
    pins: Node,
    status: Node,
    popups: Node,
    panel: Node,
    mute_btn: Node,
    root: Node,
    map_track: Node,
    map_foam: Node,
    map_yeti: Node,
    judges: [Node; 3],
    scores: [Node; 3],
    bars: [Node; 3],
    crit: Node,
    crit_x: Node,
    crit_where: Node,
}

struct Meshes {
    yeti: GpuMesh,
    board: GpuMesh,
    quad: GpuMesh,
    blob: GpuMesh,
    sky: GpuMesh,
    stars: GpuMesh,
    moon: GpuMesh,
    aurora: GpuMesh,
    bergs: GpuMesh,
    floe: GpuMesh,
    penguin: GpuMesh,
    sleigh: GpuMesh,
    spark: GpuMesh,
}

struct AppState {
    page: Page,
    store: Store,
    hud: Hud,
    renderer: Renderer,
    audio: SynthAudio,
    meshes: Meshes,

    sim: SurfSim,
    bot: Surfer,
    demo: bool,
    /// A seed pinned in the URL; otherwise every heat draws a fresh one.
    fixed_seed: Option<u64>,
    best: Option<u32>,
    new_best: bool,
    heats: u32,
    timestep: FixedTimestep,
    last_time_ms: Option<f64>,
    over_at_ms: f64,
    time: f32,

    /// The fingers and keys holding the button down right now.
    holders: Vec<String>,
    /// Where along the wave the camera is looking, and how far it has lifted for an air.
    cam_x: f32,
    cam_lift: f32,
    cam_shake: f32,
    /// How fast the yeti is going, 0..=1 and eased: the camera opens up with it.
    cam_rush: f32,
    /// Board roll into the turn, eased.
    roll: f32,
    /// Seconds since the last landing, for the squash.
    since_landing: f32,
    /// The wave whose section map is on the HUD.
    map_wave: Option<usize>,
    /// Seconds the legend stays up after dropping in.
    legend_time: f32,
    sparks: Vec<Spark>,
    flakes: Vec<Flake>,
    popups: Popups,
    fx_rng: Rng,
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn points(tenths: u32) -> String {
    format!("{}.{}", tenths / 10, tenths % 10)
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

fn section_class(kind: SectionKind) -> &'static str {
    match kind {
        SectionKind::Wall => "is-wall",
        SectionKind::Bowl => "is-bowl",
        SectionKind::Barrel => "is-barrel",
    }
}

/// The wave's sections as a strip of coloured spans, widths in proportion.
fn map_html(wave: &Wave) -> String {
    let mut out = String::new();
    for s in &wave.sections {
        let _ = write!(
            out,
            r#"<span class="{}" style="flex:{:.0}"></span>"#,
            section_class(s.kind),
            s.x1 - s.x0
        );
    }
    out
}

fn wave_blurb(wave: &Wave) -> String {
    let count = |kind| wave.sections.iter().filter(|s| s.kind == kind).count();
    let (barrels, bowls) = (count(SectionKind::Barrel), count(SectionKind::Bowl));
    let size = if wave.face > 9.0 {
        "The set wave"
    } else if wave.face > 8.0 {
        "A solid one"
    } else {
        "A small one"
    };
    format!(
        "{size}: {barrels} barrel{}, {bowls} bowl{}",
        if barrels == 1 { "" } else { "s" },
        if bowls == 1 { "" } else { "s" }
    )
}

impl AppState {
    fn new(page: &Page) -> Result<Self, String> {
        page.set_body_class("toy-page toy-minimal-hud toy-surf");
        page.add("surf-hud", "surf-hud", HUD_HTML);
        page.node("btn-reset").text("Restart");
        page.node("hud-meter").show(false);
        page.node("btn-alley").show(false);

        let mut hud = Hud {
            pins: page.node("hud-pins"),
            status: page.node("hud-status"),
            popups: page.node("hud-bubbles"),
            panel: page.node("hud-scoreboard"),
            mute_btn: page.node("btn-mute"),
            root: page.node("surf-hud"),
            map_track: page.node("surf-map-track"),
            map_foam: page.node("surf-map-foam"),
            map_yeti: page.node("surf-map-yeti"),
            judges: [0, 1, 2].map(|i| page.node(&format!("surf-judge-{i}"))),
            scores: [0, 1, 2].map(|i| page.node(&format!("surf-j{i}"))),
            bars: [0, 1, 2].map(|i| page.node(&format!("surf-j{i}-bar"))),
            crit: page.node("surf-crit"),
            crit_x: page.node("surf-crit-x"),
            crit_where: page.node("surf-crit-where"),
        };
        hud.panel.attr("aria-label", "Judges' cards");
        hud.panel.class("scoreboard-wrap surf-panel");

        let renderer = Renderer::from_canvas(&page.canvas)?;
        let up = |data| renderer.upload_mesh(&data);
        let meshes = Meshes {
            yeti: up(scene::build_yeti())?,
            board: up(scene::build_board())?,
            quad: up(scene::build_quad())?,
            blob: up(scene::build_blob())?,
            sky: up(scene::build_sky())?,
            stars: up(scene::build_stars())?,
            moon: up(scene::build_moon())?,
            aurora: up(scene::build_aurora())?,
            bergs: up(scene::build_icebergs())?,
            floe: up(scene::build_floe())?,
            penguin: up(scene::build_penguin())?,
            sleigh: up(scene::build_sleigh())?,
            spark: up(scene::build_spark())?,
        };

        let mut rng = Rng::new(2026_1225);
        let flakes = (0..90)
            .map(|_| Flake {
                pos: Vec3::new(
                    rng.range_f32(0.0, 90.0),
                    rng.range_f32(0.0, 26.0),
                    rng.range_f32(-12.0, 30.0),
                ),
                speed: rng.range_f32(1.2, 3.0),
                phase: rng.range_f32(0.0, TAU),
            })
            .collect();

        let store = page.store();
        let fixed_seed = page.url_param("seed").and_then(|s| s.parse().ok());
        let seed = fixed_seed.unwrap_or_else(|| page.seed_from_clock());
        Ok(Self {
            best: store.get(BEST_KEY),
            heats: store.get(HEATS_KEY).unwrap_or(0),
            demo: page.url_param("demo").is_some(),
            fixed_seed,
            page: page.clone(),
            store,
            hud,
            renderer,
            audio: SynthAudio::new(),
            meshes,
            sim: SurfSim::with_seed(seed),
            bot: Surfer::new(Style::Complete),
            new_best: false,
            timestep: FixedTimestep::new(1.0 / 120.0),
            last_time_ms: None,
            over_at_ms: 0.0,
            time: 0.0,
            holders: Vec::new(),
            cam_x: 0.0,
            cam_lift: 0.0,
            cam_shake: 0.0,
            cam_rush: 0.0,
            roll: 0.0,
            since_landing: 9.0,
            map_wave: None,
            legend_time: 0.0,
            sparks: Vec::with_capacity(400),
            flakes,
            popups: Popups::new(5),
            fx_rng: Rng::new(2026_777),
        })
    }

    fn restart(&mut self) {
        let seed = self.fixed_seed.unwrap_or_else(|| self.page.seed_from_clock());
        self.sim = SurfSim::with_seed(seed);
        self.bot = Surfer::new(Style::Complete);
        self.new_best = false;
        self.cam_shake = 0.0;
        self.cam_lift = 0.0;
        self.roll = 0.0;
        self.map_wave = None;
        self.sparks.clear();
        self.popups.clear();
        self.timestep.reset();
        self.audio.set_roll_rumble(0.0, false);
        self.hud.panel.html("");
    }

    fn toggle_mute(&mut self) {
        let muted = self.audio.toggle_mute();
        self.hud.mute_btn.text(if muted { "SFX: OFF" } else { "SFX: ON" });
    }

    /// The one and only button goes down. `source` names the finger or key, so two of them
    /// held count as one hold.
    fn button_down(&mut self, source: String, now_ms: f64) {
        if self.holders.contains(&source) {
            return;
        }
        self.holders.push(source);
        if self.holders.len() > 1 || self.demo {
            return;
        }
        self.audio.unlock();
        if self.sim.phase == Phase::Done {
            if now_ms - self.over_at_ms >= RETRY_DELAY_MS {
                self.restart();
                self.sim.press();
            }
            return;
        }
        self.sim.press();
    }

    /// A finger or key comes up; once the last one has, the button is up.
    fn button_up(&mut self, source: &str) {
        let before = self.holders.len();
        self.holders.retain(|h| h != source);
        if before > 0 && self.holders.is_empty() && !self.demo {
            self.sim.release();
        }
    }

    /// Every finger and key is taken to be up (the window lost focus).
    fn all_buttons_up(&mut self) {
        if !self.holders.is_empty() {
            self.holders.clear();
            if !self.demo {
                self.sim.release();
            }
        }
    }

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
        if ev.repeat() || ev.ctrl_key() || ev.meta_key() || ev.alt_key() || self.page.focus_on_control() {
            return;
        }
        let key = ev.key();
        if let Some(source) = Self::button_key(&key) {
            ev.prevent_default();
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

    /// Where the yeti is in space, and the board's forward and up directions there.
    fn yeti_pose(&self) -> (Vec3, Vec3, Vec3) {
        let sim = &self.sim;
        let r = &sim.ride;
        let face = sim.face_at(r.x).max(0.3);
        if sim.phase == Phase::Tumble {
            // Rolled along in the foam just behind the curl.
            let t = sim.phase_time;
            let x = r.curl_x - 2.5 - t * 2.0;
            let p = shape::foam_point(face, 0.35);
            let pos = Vec3::new(x, p.y + 0.3 + 0.5 * (t * 9.0).sin().abs(), p.x + 1.0);
            let spin = Quat::from_euler(glam::EulerRot::ZXY, t * 7.0, t * 5.0, t * 3.0);
            return (pos, spin * Vec3::X, spin * Vec3::Y);
        }
        if let Some(air) = &r.air {
            let lip = shape::face_point(face, face);
            // Drift a little shoreward so the yeti comes down on the face it left.
            let pos = Vec3::new(r.x, lip.y + air.y + 0.15, lip.x + (air.time * 1.6).min(1.2));
            let pitch = (air.vy / air.vx.max(4.0)).atan().clamp(-0.9, 0.9) * 0.7;
            let turn = Quat::from_rotation_y(air.spun) * Quat::from_rotation_z(pitch);
            return (pos, turn * Vec3::X, turn * Vec3::Y);
        }
        let p = shape::face_point(face, r.u);
        let (up_face, out) = shape::face_frame(face, r.u);
        let forward = (Vec3::X * r.heading.cos() + up_face * r.heading.sin()).normalize();
        let pos = Vec3::new(r.x, p.y, p.x) + out * 0.14;
        // Bank into the turn, and flail after a bail.
        let flail = (self.time * 24.0).sin() * 0.55 * (r.stumble / BAIL_TIME).clamp(0.0, 1.0);
        let up = (Quat::from_axis_angle(forward, flail - self.roll) * out).normalize();
        (pos, forward, up)
    }

    fn spawn(&mut self, pos: Vec3, vel: Vec3, spread: f32, count: usize, life: f32, size: f32, palette: &[[f32; 3]]) {
        for _ in 0..count {
            if self.sparks.len() >= 400 {
                self.sparks.remove(0);
            }
            let rng = &mut self.fx_rng;
            let jitter = Vec3::new(
                rng.range_f32(-1.0, 1.0),
                rng.range_f32(-0.4, 1.0),
                rng.range_f32(-1.0, 1.0),
            ) * spread;
            let life = life * rng.range_f32(0.6, 1.2);
            self.sparks.push(Spark {
                pos,
                vel: vel + jitter,
                life,
                max_life: life,
                size: size * rng.range_f32(0.6, 1.3),
                col: palette[(rng.next_f32() * palette.len() as f32) as usize % palette.len()],
                gravity: 12.0,
            });
        }
    }

    fn pop(&mut self, html: String, class: &'static str, ttl: f32) {
        let (pos, _, _) = self.yeti_pose();
        self.popups.push((pos + Vec3::Y * 3.2) * S, html, class, ttl);
    }

    fn handle_events(&mut self, now_ms: f64) {
        for ev in self.sim.drain_events() {
            let (pos, forward, _) = self.yeti_pose();
            match ev {
                SurfEvent::DropIn { wave } => {
                    self.cam_x = self.sim.ride.x;
                    self.hud.panel.html("");
                    self.popups.clear();
                    self.legend_time = if self.heats == 0 && wave == 0 { 14.0 } else { 0.0 };
                    self.audio.play_note(1, 300.0, 520.0, 0.0, 0.18, 0.05);
                    self.audio.play_noise(900.0, 0.8, 0.0, 0.35, 0.06);
                }
                SurfEvent::BottomTurn { speed } => {
                    self.spawn(pos, -forward * 3.0 + Vec3::Y * 2.0, 2.0, 8, 0.5, 0.2, &SPRAY);
                    self.audio.play_noise(700.0 + speed * 30.0, 1.2, 0.0, 0.16, 0.03);
                }
                SurfEvent::TopTurn { kind, gain, .. } => {
                    let big = kind == TurnKind::OffTheLip;
                    self.spawn(
                        pos,
                        forward * 4.0 + Vec3::new(0.0, 6.0, -3.0),
                        3.5,
                        if big { 34 } else { 16 },
                        0.8,
                        0.26,
                        &SPRAY,
                    );
                    self.audio
                        .play_noise(2200.0, 0.9, 0.0, 0.22, if big { 0.09 } else { 0.05 });
                    if big {
                        self.audio.play_note(1, 660.0, 880.0, 0.0, 0.09, 0.035);
                    }
                    if gain >= 0.05 {
                        self.pop(
                            format!("{}<small>Rip +{gain:.1}</small>", kind.name().to_uppercase()),
                            if big {
                                "score-pop surf-pop tone-big"
                            } else {
                                "score-pop surf-pop"
                            },
                            1.0,
                        );
                    }
                }
                SurfEvent::Launch { air_time, .. } => {
                    self.spawn(pos, Vec3::new(2.0, 7.0, 0.0), 3.0, 20, 0.7, 0.24, &SPRAY);
                    let lift = (air_time / 1.8).clamp(0.3, 1.0);
                    self.audio
                        .play_note(1, 320.0, 320.0 + 520.0 * lift, 0.0, 0.2 + 0.2 * lift as f64, 0.05);
                }
                SurfEvent::SpinQueued { count } => {
                    let f = 520.0 * 1.26_f32.powi(count as i32);
                    self.audio.play_note(0, f, f * 1.12, 0.0, 0.07, 0.06);
                    self.pop(format!("{}", count * 360), "score-pop surf-pop tone-call", 0.55);
                }
                SurfEvent::Bailed { spins } => {
                    self.since_landing = 0.0;
                    self.cam_shake = 0.35;
                    self.spawn(pos, Vec3::new(1.0, 5.0, 2.0), 5.0, 40, 0.9, 0.3, &SPRAY);
                    self.audio.play_noise(360.0, 0.7, 0.0, 0.4, 0.12);
                    self.audio.play_note(2, 260.0, 120.0, 0.0, 0.3, 0.05);
                    self.pop(
                        format!("BAIL<small>the {} did not come round</small>", spins * 360),
                        "score-pop surf-pop tone-miss",
                        1.3,
                    );
                }
                SurfEvent::CloseCall { gain } => {
                    self.audio.play_note(1, 523.0, 1046.0, 0.0, 0.16, 0.05);
                    self.spawn(pos, forward * 6.0 + Vec3::Y * 3.0, 3.0, 18, 0.7, 0.22, &CONFETTI);
                    self.pop(
                        format!("CLOSE CALL<small>Deep +{gain:.1}</small>"),
                        "score-pop surf-pop",
                        1.2,
                    );
                }
                SurfEvent::Landed {
                    spins,
                    apex,
                    sketchy,
                    gain,
                } => {
                    self.since_landing = 0.0;
                    self.cam_shake = (0.12 + 0.1 * spins as f32).min(0.4);
                    self.spawn(
                        pos,
                        Vec3::new(3.0, 5.0, 2.0),
                        4.0,
                        18 + 10 * spins as usize,
                        0.8,
                        0.26,
                        &SPRAY,
                    );
                    self.audio.play_noise(420.0, 0.8, 0.0, 0.24, 0.1);
                    if spins > 0 {
                        self.audio.play_chimney_chime(spins, spins >= 2);
                        self.spawn(
                            pos + Vec3::Y,
                            Vec3::Y * 5.0,
                            5.0,
                            8 * spins as usize,
                            1.0,
                            0.2,
                            &CONFETTI,
                        );
                    }
                    let name = match (spins, sketchy) {
                        (0, _) if apex < 1.2 => "HOP".to_string(),
                        (0, _) => "STRAIGHT AIR".to_string(),
                        (n, true) => format!("SKETCHY {}", n * 360),
                        (n, false) => format!("{}!", n * 360),
                    };
                    if gain >= 0.05 {
                        self.pop(
                            format!("{name}<small>Loft +{gain:.1}</small>"),
                            if spins >= 2 {
                                "score-pop surf-pop tone-big"
                            } else {
                                "score-pop surf-pop"
                            },
                            1.3,
                        );
                    }
                }
                SurfEvent::TubeEnter => {
                    self.audio.play_noise(240.0, 1.6, 0.0, 0.5, 0.09);
                    self.audio.play_note(0, 196.0, 262.0, 0.0, 0.35, 0.04);
                }
                SurfEvent::TubeExit { seconds, gain } => {
                    if seconds >= 0.5 && self.sim.riding() {
                        self.spawn(pos, forward * 7.0 + Vec3::Y * 2.0, 3.0, 26, 0.7, 0.24, &SPRAY);
                        self.audio.play_note(1, 392.0, 784.0, 0.0, 0.2, 0.05);
                        self.pop(
                            format!("TUBE {seconds:.1} s<small>Deep +{gain:.1}</small>"),
                            if seconds >= 2.0 {
                                "score-pop surf-pop tone-big"
                            } else {
                                "score-pop surf-pop"
                            },
                            1.4,
                        );
                    }
                }
                SurfEvent::Wipeout { cause } => {
                    self.cam_shake = 0.5;
                    self.spawn(pos, Vec3::Y * 6.0, 6.0, 60, 1.1, 0.3, &SPRAY);
                    self.audio.play_noise(300.0, 0.6, 0.0, 0.7, 0.14);
                    self.audio.play_note(2, 300.0, 70.0, 0.0, 0.5, 0.05);
                    self.pop(
                        format!(
                            "{}<small>wipeout &minus;{FALL_PENALTY:.1}</small>",
                            cause.name().to_uppercase()
                        ),
                        "score-pop surf-pop tone-miss",
                        TUMBLE_TIME,
                    );
                }
                SurfEvent::Scored { wave, card, completed } => {
                    self.audio.set_roll_rumble(0.0, false);
                    for (i, score) in card.judges.iter().enumerate() {
                        let f = 392.0 + 40.0 * score;
                        self.audio.play_note(1, f, f * 1.01, 0.25 + 0.3 * i as f64, 0.16, 0.05);
                    }
                    if self.sim.phase != Phase::Done {
                        self.show_cards(wave, card, completed);
                    }
                }
                SurfEvent::HeatOver { total } => {
                    self.over_at_ms = now_ms;
                    self.heats += 1;
                    self.store.set(HEATS_KEY, self.heats);
                    self.new_best = self.best.is_none_or(|b| total > b);
                    if self.new_best && !self.demo {
                        self.best = Some(total);
                        self.store.set(BEST_KEY, total);
                    }
                    self.audio.play_fanfare(match medal_for(total) {
                        Medal::Gold | Medal::Platinum => FanfareKind::Strike,
                        Medal::Silver | Medal::Bronze => FanfareKind::Spare,
                        Medal::None => FanfareKind::GameOver,
                    });
                    self.show_results(total);
                }
            }
        }
    }

    fn card_html(card: &Card) -> String {
        let mut out = String::from(r#"<div class="surf-paddles">"#);
        for (judge, score) in Judge::ALL.iter().zip(card.judges) {
            let _ = write!(
                out,
                r#"<div class="surf-paddle is-{}"><small>{} &middot; {}</small><b>{score:.1}</b></div>"#,
                judge.name().to_lowercase(),
                judge.name(),
                judge.wants()
            );
        }
        out.push_str("</div>");
        out
    }

    fn heat_line(&self) -> String {
        let cards = &self.sim.cards;
        let mut order: Vec<usize> = (0..cards.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(cards[i].tenths));
        let counting = &order[..order.len().min(COUNTING_WAVES)];
        let mut out = String::from(r#"<div class="surf-heat">"#);
        for i in 0..WAVES_PER_HEAT {
            match cards.get(i) {
                Some(c) => {
                    let _ = write!(
                        out,
                        r#"<span class="{}">Wave {} <b>{}</b></span>"#,
                        if counting.contains(&i) {
                            "is-counting"
                        } else {
                            "is-dropped"
                        },
                        i + 1,
                        points(c.tenths)
                    );
                }
                None => {
                    let _ = write!(out, r#"<span class="is-todo">Wave {} <b>&ndash;</b></span>"#, i + 1);
                }
            }
        }
        out.push_str("</div>");
        out
    }

    fn show_cards(&mut self, wave: usize, card: Card, completed: bool) {
        let next = &self.sim.waves[wave + 1];
        let verdict = if card.fell {
            format!("Wipeout &minus;{FALL_PENALTY:.1}")
        } else if completed {
            "Ridden out".to_string()
        } else {
            String::new()
        };
        let fell = if card.fell { " is-fell" } else { "" };
        // Coach the judge that saw least, or the curl once all three have seen something.
        let least = (0..3)
            .min_by(|&a, &b| card.judges[a].total_cmp(&card.judges[b]))
            .unwrap_or(0);
        let tip = if card.judges[least] >= 3.0 {
            TIP_CURL
        } else {
            TIPS[least]
        };
        let html = format!(
            r#"<div class="surf-result{fell}">
<div class="surf-result-head">Wave {} of {WAVES_PER_HEAT}<span>{verdict}</span></div>
{}
<div class="surf-wave-score">{}</div>
{}
<div class="surf-tip">{tip}</div>
<div class="surf-next"><small>Next &middot; {}</small><div class="surf-map-track">{}</div></div>
<div class="surf-go">Press to paddle out</div>
</div>"#,
            wave + 1,
            Self::card_html(&card),
            points(card.tenths),
            self.heat_line(),
            wave_blurb(next),
            map_html(next),
        );
        self.hud.panel.html(&html);
    }

    fn show_results(&mut self, total: u32) {
        let (medal, class) = medal_label(medal_for(total));
        let stats = self.sim.stats;
        let next = MEDAL_TENTHS
            .iter()
            .find(|&&t| total < t)
            .map(|&t| format!("{} more for {}", points(t - total), medal_label(medal_for(t)).0))
            .unwrap_or_else(|| "Top of the podium".to_string());
        let best = match (self.new_best, self.best) {
            (true, _) => "New personal best!".to_string(),
            (false, Some(b)) => format!("Best {}", points(b)),
            (false, None) => String::new(),
        };
        let html = format!(
            r#"<div class="surf-result">
<div class="surf-result-head">Heat over<span>best {COUNTING_WAVES} of {WAVES_PER_HEAT} waves</span></div>
<div class="surf-medal {class}">{medal}</div>
<div class="surf-wave-score">{}<small>/ 20</small></div>
{}
<div class="surf-stats">{} turns &bull; {} airs (biggest {}) &bull; {:.1} s in the tube &bull; {} close call{} &bull; {} wipeout{}</div>
<div class="surf-stats">{next} &bull; {best}</div>
<div class="surf-go">Press to surf again</div>
</div>"#,
            points(total),
            self.heat_line(),
            stats.turns,
            stats.airs,
            stats.most_spins * 360,
            stats.tube_seconds,
            stats.close_calls,
            if stats.close_calls == 1 { "" } else { "s" },
            stats.wipeouts,
            if stats.wipeouts == 1 { "" } else { "s" },
        );
        self.hud.panel.html(&html);
    }

    fn frame(&mut self, now_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);
        self.time += raw_dt;

        if self.demo && self.sim.phase == Phase::Done && now_ms - self.over_at_ms > 6000.0 {
            self.restart();
        }
        {
            let (sim, bot, demo) = (&mut self.sim, &mut self.bot, self.demo);
            self.timestep.advance(raw_dt, |dt| {
                if demo {
                    // Give the cards a moment before the bot paddles back out.
                    let waiting = sim.phase == Phase::Lineup && sim.phase_time < 3.0;
                    let down = !waiting && bot.decide(sim);
                    sim.set_hold(down);
                }
                sim.step(dt);
            });
        }
        self.handle_events(now_ms);
        self.animate(raw_dt);
        let cam = self.render(raw_dt);
        self.sync_hud();
        let mut html = String::new();
        self.popups.write_within(
            &mut html,
            &cam,
            PopupLook {
                rise: 1.2 * S,
                pop: 0.45,
                fade: 0.3,
            },
            105.0,
            150.0,
            60.0,
        );
        self.hud.popups.html(&html);
    }

    /// Spray, snow and everything else that moves without the simulation's say-so.
    fn animate(&mut self, dt: f32) {
        let sim = &self.sim;
        let riding = sim.riding();
        let r = &sim.ride;
        self.popups.tick(dt);
        self.since_landing += dt;
        self.legend_time = (self.legend_time - dt).max(0.0);
        self.cam_shake = (self.cam_shake - dt * 1.6).max(0.0);
        let roll_target = if riding && r.air.is_none() { r.turn * 0.16 } else { 0.0 };
        self.roll += (roll_target - self.roll) * (1.0 - (-10.0 * dt).exp());

        let on_face = riding && r.air.is_none();
        let (speed, turn, in_tube, depth) = (r.speed, r.turn, r.in_tube, sim.tube_depth());
        let (curl_x, face_curl) = (r.curl_x, sim.current_wave().face_at(r.curl_x));
        let throw = sim.lip_throw(r.curl_x + 1.0);
        let breaking = matches!(sim.phase, Phase::Riding | Phase::Tumble);
        let close = 1.0 - (r.gap() / 30.0).clamp(0.0, 1.0);
        let (pos, forward, up) = self.yeti_pose();

        // Wake off the tail, heavier the harder the board is turning.
        if on_face {
            let rate = (speed * 0.9 + turn.abs() * speed * 0.7) * dt;
            let n = rate as usize + usize::from(self.fx_rng.next_f32() < rate.fract());
            let throw_out = up * (2.0 + turn.abs() * 1.4) - forward * (speed * 0.25);
            self.spawn(pos - forward * 1.4, throw_out, 1.4, n, 0.45, 0.17, &SPRAY);
            if in_tube && self.fx_rng.next_f32() < (4.0 + 14.0 * depth) * dt {
                self.spawn(pos + Vec3::Y * 2.5, Vec3::X * 6.0, 2.5, 1, 0.6, 0.16, &CONFETTI[1..3]);
            }
        }
        // The curl throws spray as it breaks.
        if breaking {
            let n = (36.0 * dt) as usize + usize::from(self.fx_rng.next_f32() < (36.0 * dt).fract());
            for _ in 0..n {
                let v = self.fx_rng.range_f32(0.2, 1.0);
                let p = shape::face_point(face_curl, face_curl * v);
                let at = Vec3::new(curl_x + self.fx_rng.range_f32(-1.5, 1.0), p.y, p.x + 2.0 * throw);
                self.spawn(at, Vec3::new(7.0, 3.0 + 3.0 * v, 3.0), 2.5, 1, 0.9, 0.3, &SPRAY[..2]);
            }
        }

        for s in &mut self.sparks {
            s.life -= dt;
            s.vel.y -= s.gravity * dt;
            s.pos += s.vel * dt;
        }
        self.sparks.retain(|s| s.life > 0.0);

        // Water noise: louder with speed and with the curl close behind.
        if riding {
            self.audio
                .set_roll_rumble((0.2 + 0.4 * speed / 24.0 + 0.4 * close).min(1.0), true);
        } else {
            self.audio.set_roll_rumble(0.0, false);
        }
    }

    fn sync_hud(&mut self) {
        let sim = &self.sim;
        let mut pins = match sim.phase {
            Phase::Ready => format!("{WAVES_PER_HEAT} waves, best {COUNTING_WAVES} count"),
            Phase::Done => format!("Heat {}", points(sim.total())),
            _ => format!(
                "Wave {}/{WAVES_PER_HEAT} &bull; Heat {}",
                (sim.cards.len() + 1).min(WAVES_PER_HEAT),
                points(sim.total())
            ),
        };
        if let Some(b) = self.best {
            let _ = write!(pins, " &bull; Best {} {}", points(b), medal_label(medal_for(b)).0);
        }
        self.hud.pins.html(&pins);

        let riding = matches!(sim.phase, Phase::Riding | Phase::Tumble);
        self.hud.root.toggle("is-idle", !riding && sim.phase != Phase::Ready);
        if self.map_wave != Some(sim.wave) {
            self.map_wave = Some(sim.wave);
            self.hud.map_track.html(&map_html(sim.current_wave()));
        }
        let length = sim.current_wave().length;
        let pct = |x: f32| (x / length * 100.0).clamp(0.0, 100.0);
        self.hud.map_foam.style(&format!("width:{:.2}%", pct(sim.ride.curl_x)));
        self.hud.map_yeti.style(&format!("left:{:.2}%", pct(sim.ride.x)));

        let scores = sim.judges();
        let lit = [
            sim.riding() && sim.ride.air.is_none() && sim.ride.heading.abs() > 0.5,
            sim.in_air(),
            sim.ride.in_tube,
        ];
        for i in 0..3 {
            self.hud.scores[i].text(&format!("{:.1}", scores[i]));
            self.hud.bars[i].style(&format!("width:{:.1}%", scores[i] * 10.0));
            self.hud.judges[i].toggle("is-lit", lit[i]);
        }

        // How much a move is worth right here, and why.
        let gap = sim.ride.gap();
        let crit = critical(gap);
        self.hud.crit.show(sim.riding());
        self.hud.crit_x.text(&format!("\u{d7}{crit:.1}"));
        self.hud.crit_where.text(if sim.ride.in_tube {
            "in the tube"
        } else if gap <= POCKET {
            "in the pocket"
        } else if gap > SHOULDER_START {
            "out on the shoulder: let the curl catch up"
        } else {
            "ahead of the pocket"
        });
        self.hud.crit.toggle("is-hot", crit >= 1.2);
        self.hud.crit.toggle("is-cold", crit < 0.85);
        self.hud
            .root
            .toggle("is-danger", sim.riding() && gap < 3.0 && !sim.ride.in_tube);

        let status = match sim.phase {
            Phase::Ready => Some(format!("Press to drop in &bull; {LEGEND}")),
            Phase::Riding if self.legend_time > 0.0 => Some(LEGEND.to_string()),
            _ => None,
        };
        match status {
            Some(text) if !self.demo => {
                self.hud.status.show(true);
                self.hud.status.html(&text);
            }
            _ => self.hud.status.show(false),
        }
    }

    fn render(&mut self, dt: f32) -> Projector {
        let vp = self.page.fit_canvas();
        let aspect = vp.aspect();
        let t = self.time;
        let white = [1.0, 1.0, 1.0];
        let scale = Mat4::from_scale(Vec3::splat(S));

        let (pos, forward, up) = self.yeti_pose();
        let sim = &self.sim;
        let r = &sim.ride;

        // The camera stands on the shore side, behind the yeti's shoulder, and looks down the
        // line: the curl stays in frame on the left and the sections ahead run off to the
        // right. A tall screen gets a steeper, more down-the-line view of the same thing.
        let follow = 1.0 - (-7.0 * dt).exp();
        self.cam_x += (r.x - self.cam_x) * follow;
        let lift_target = r.air.map_or(0.0, |a| a.y * 0.45);
        self.cam_lift += (lift_target - self.cam_lift) * (1.0 - (-5.0 * dt).exp());
        let wide = smoothstep(0.62, 1.35, aspect);
        let lerp = |a: f32, b: f32| a + (b - a) * wide;
        let focus = Vec3::new(self.cam_x, self.cam_lift, 0.0);
        let shake = Vec3::new((t * 61.0).sin(), (t * 53.0).cos(), 0.0) * self.cam_shake * 0.5;
        let eye = focus + Vec3::new(lerp(-30.0, -9.0), lerp(15.0, 9.5), lerp(25.0, 36.0)) + shake;
        let target = focus + Vec3::new(lerp(13.0, 14.0), lerp(1.0, 2.4), -3.0) + shake;
        let rush = if sim.riding() {
            ((r.speed - 9.0) / 14.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.cam_rush += (rush - self.cam_rush) * (1.0 - (-2.5 * dt).exp());
        let fov = (lerp(58.0, 44.0) + 9.0 * self.cam_rush).to_radians();
        let proj = glam::camera::rh::proj::opengl::perspective(fov, aspect, 0.3, 400.0);
        let view = glam::camera::rh::view::look_at_mat4(eye * S, target * S, Vec3::Y);
        let view_proj = proj * view;

        let horizon = [0.16, 0.30, 0.52];
        let mut point_pos = [Vec3::new(0.0, -5000.0, 0.0); 4];
        let mut point_col = [[0.0_f32; 3]; 4];
        point_pos[0] = (pos + Vec3::new(0.0, 2.5, 4.0)) * S;
        point_col[0] = [0.45, 0.55, 0.75];
        let env = LightingEnv {
            clear_color: [0.02, 0.04, 0.12],
            fog_color: horizon,
            light_dir: Vec3::new(-0.25, 0.80, 0.55).normalize(),
            key_color: [0.92, 0.97, 1.08],
            sky_color: [0.42, 0.60, 0.95],
            ground_color: [0.12, 0.30, 0.46],
            point_pos,
            point_col,
        };
        self.renderer
            .begin_frame_env(vp.width as i32, vp.height as i32, &env, view_proj, eye * S);
        let m = &self.meshes;
        let rd = &self.renderer;
        let cx = self.cam_x;

        // Sky, stars, moon and aurora: far enough away to ride along with the camera.
        let far = -260.0;
        rd.draw_mesh(
            &m.sky,
            scale
                * Mat4::from_translation(Vec3::new(cx + 60.0, -1.0, far))
                * Mat4::from_scale(Vec3::new(900.0, 420.0, 1.0)),
            white,
            0.0,
            1.0,
        );
        let twinkle = 0.85 + 0.15 * (t * 2.1).sin();
        for (dx, dy) in [(-1.0, 0.0), (0.0, 0.0), (1.0, 0.0), (-1.0, 1.0), (0.0, 1.0), (1.0, 1.0)] {
            let span = scene::STAR_SPAN * 2.4;
            rd.draw_mesh(
                &m.stars,
                scale
                    * Mat4::from_translation(Vec3::new(cx + 60.0 + dx * span, 190.0 + dy * span, far + 2.0))
                    * Mat4::from_scale(Vec3::splat(2.4)),
                [twinkle, twinkle, twinkle],
                0.0,
                1.0,
            );
        }
        rd.draw_mesh(
            &m.moon,
            scale
                * Mat4::from_translation(Vec3::new(cx + 175.0, 105.0, far + 6.0))
                * Mat4::from_rotation_y(0.4)
                * Mat4::from_scale(Vec3::splat(17.0)),
            white,
            0.0,
            0.9,
        );
        let drift = (cx * 0.06 + t * 1.5).rem_euclid(scene::AURORA_PERIOD * 3.0);
        for n in -1..=1 {
            let x = cx + 60.0 - drift + n as f32 * scene::AURORA_PERIOD * 3.0;
            rd.draw_translucent(
                &m.aurora,
                scale * Mat4::from_translation(Vec3::new(x, 38.0, far + 10.0)) * Mat4::from_scale(Vec3::splat(3.0)),
                white,
                1.0,
                0.34 + 0.08 * (t * 0.7 + n as f32).sin(),
            );
        }
        // Santa crosses the sky every so often.
        let sweep = (t * 0.035).fract();
        rd.draw_mesh(
            &m.sleigh,
            scale
                * Mat4::from_translation(Vec3::new(
                    cx - 260.0 + sweep * 700.0,
                    78.0 + (t * 0.9).sin() * 2.0,
                    -190.0,
                ))
                * Mat4::from_rotation_z(0.07)
                * Mat4::from_scale(Vec3::splat(5.0)),
            white,
            0.2,
            0.6,
        );
        // Icebergs on the horizon, half as fast as the wave goes by.
        let berg_shift = cx * 0.5;
        let base = ((cx - berg_shift) / scene::BERG_PERIOD).floor();
        for n in -1..=2 {
            let x = berg_shift + (base + n as f32) * scene::BERG_PERIOD;
            rd.draw_mesh(
                &m.bergs,
                scale * Mat4::from_translation(Vec3::new(x, 0.0, -150.0)),
                white,
                0.2,
                0.55,
            );
        }
        // Open sea out to the horizon.
        rd.draw_mesh(
            &m.quad,
            scale
                * Mat4::from_translation(Vec3::new(cx + 60.0, -0.05, -90.0))
                * Mat4::from_rotation_x(-TAU / 4.0)
                * Mat4::from_scale(Vec3::new(1400.0, 360.0, 1.0)),
            [0.03, 0.13, 0.27],
            0.0,
            0.6,
        );

        // The wave, skinned as it stands this frame.
        let built = scene::build_wave(sim, cx - 46.0, cx + 210.0, t);
        let uploaded = [&built.water, &built.lip, &built.veil].map(|d| rd.upload_mesh(d));
        if let [Ok(water), Ok(lip), Ok(veil)] = uploaded {
            rd.draw_mesh(&water, scale, white, 0.55, 0.42);
            rd.draw_mesh(&lip, scale, white, 0.3, 0.92);

            // Floes on the flat water in front, with penguins that hop as the yeti goes by.
            let spacing = 44.0;
            let first = ((cx - 60.0) / spacing).floor() as i32;
            for n in first..first + 6 {
                let h = (n as f32 * 12.9898).sin() * 43_758.547;
                let (h1, h2) = (h.fract().abs(), (h * 1.7).fract().abs());
                let at = Vec3::new(n as f32 * spacing + h1 * 20.0, 0.25, 13.0 + h2 * 9.0);
                let bob = (t * 1.3 + n as f32).sin() * 0.12;
                rd.draw_mesh(
                    &m.floe,
                    scale * Mat4::from_translation(at + Vec3::Y * bob) * Mat4::from_rotation_y(h1 * TAU),
                    white,
                    0.4,
                    0.3,
                );
                if n.rem_euclid(2) == 0 {
                    let near = 1.0 - ((at.x - pos.x).abs() / 16.0).clamp(0.0, 1.0);
                    let hop = (t * 11.0 + n as f32).sin().abs() * 0.8 * near;
                    rd.draw_mesh(
                        &m.penguin,
                        scale * Mat4::from_translation(at + Vec3::Y * (bob + hop)) * Mat4::from_scale(Vec3::splat(1.5)),
                        white,
                        0.3,
                        0.25,
                    );
                }
            }

            // The yeti and its board.
            let shown = sim.phase != Phase::Lineup && sim.phase != Phase::Done || r.fell.is_none();
            if shown {
                let right = forward.cross(up).normalize();
                let basis = Mat4::from_mat3(Mat3::from_cols(forward, up, right));
                let squash = 1.0 - 0.22 * (1.0 - (self.since_landing / 0.25).clamp(0.0, 1.0));
                let model = scale
                    * Mat4::from_translation(pos)
                    * basis
                    * Mat4::from_scale(Vec3::new(YETI_SCALE, YETI_SCALE * squash, YETI_SCALE));
                // A pale outline keeps the yeti readable against foam and night sea alike.
                rd.draw_outline(&m.yeti, model * Mat4::from_scale(Vec3::splat(1.07)), [0.02, 0.05, 0.14]);
                rd.draw_mesh(&m.board, model, white, 0.5, 0.3);
                rd.draw_mesh(&m.yeti, model, white, 0.25, 0.3);
            }
            // In the air: a shadow on the lip where the yeti will come down.
            if let Some(air) = &r.air {
                let left = air.time_left();
                let land_x = r.x + air.vx * left;
                let face = sim.face_at(land_x).max(0.3);
                let p = shape::face_point(face, face * 0.93);
                let (_, out) = shape::face_frame(face, face * 0.93);
                let size = 1.0 + 0.5 * (air.y / 4.0).min(1.5);
                let turn = Quat::from_rotation_arc(Vec3::Y, out);
                rd.draw_translucent(
                    &m.blob,
                    scale
                        * Mat4::from_translation(Vec3::new(land_x, p.y, p.x) + out * 0.1)
                        * Mat4::from_quat(turn)
                        * Mat4::from_scale(Vec3::new(size * 1.6, 1.0, size)),
                    // Dark while the spins asked for still fit, red once they do not.
                    if air.spin_left() > left + 0.02 {
                        [0.9, 0.1, 0.1]
                    } else {
                        [0.0, 0.02, 0.08]
                    },
                    0.6,
                    0.5,
                );
            }

            for s in &self.sparks {
                let k = (s.life / s.max_life).clamp(0.0, 1.0);
                rd.draw_mesh(
                    &m.spark,
                    scale
                        * Mat4::from_translation(s.pos)
                        * Mat4::from_scale(Vec3::splat(s.size * (0.4 + 0.6 * k) * 6.0)),
                    s.col,
                    0.0,
                    1.0,
                );
            }
            // Snow drifting through.
            for f in &self.flakes {
                let x = cx - 30.0 + (f.pos.x - cx * 0.9).rem_euclid(90.0);
                let y = (f.pos.y - t * f.speed).rem_euclid(26.0);
                let z = f.pos.z + (t * 0.8 + f.phase).sin() * 0.8;
                rd.draw_mesh(
                    &m.spark,
                    scale * Mat4::from_translation(Vec3::new(x, y, z)) * Mat4::from_scale(Vec3::splat(0.55)),
                    [0.9, 0.96, 1.0],
                    0.0,
                    1.0,
                );
            }

            // The thrown lip goes on last: everything inside the tube shows through it.
            rd.draw_translucent(&veil, scale, white, 0.55, 0.5);
            for mesh in [water, lip, veil] {
                rd.delete_mesh(mesh);
            }
        }
        vp.projector(view_proj)
    }
}

/// Whether a pointer event landed on one of the page's own controls rather than the game.
fn on_control(ev: &PointerEvent) -> bool {
    ev.target()
        .and_then(|t| t.dyn_into::<Element>().ok())
        .is_some_and(|el| matches!(el.closest("button, a, .toy-topbar, .fs-tip"), Ok(Some(_))))
}

pub fn run() -> Result<(), String> {
    let app = App::build(AppState::new)?;
    let page = app.page.clone();

    // One button: a finger or the mouse held anywhere on the game...
    {
        let page = page.clone();
        app.on_window("pointerdown", move |s, ev: PointerEvent| {
            if ev.button() == 0 && !on_control(&ev) {
                ev.prevent_default();
                s.button_down(format!("pointer:{}", ev.pointer_id()), page.now_ms());
            }
        })?;
    }
    // ...until it comes up again, wherever on the page that happens.
    for kind in ["pointerup", "pointercancel"] {
        app.on_window(kind, |s, ev: PointerEvent| {
            s.button_up(&format!("pointer:{}", ev.pointer_id()));
        })?;
    }
    // A key or finger that comes up while the window is elsewhere is never heard from.
    app.on_window("blur", |s, _: Event| s.all_buttons_up())?;
    app.no_context_menu()?;

    app.on_window("keydown", move |s, ev: KeyboardEvent| s.on_key_down(&ev, page.now_ms()))?;
    app.on_window("keyup", |s, ev: KeyboardEvent| s.on_key_up(&ev))?;

    app.on_click("btn-reset", AppState::restart)?;
    app.on_click("btn-mute", AppState::toggle_mute)?;

    app.run(AppState::frame)
}
