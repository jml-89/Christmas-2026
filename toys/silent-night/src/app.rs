use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use engine::ui::{App, Node, Page, PopupLook, Popups, Projector, Store, clamp_span};
use glam::{Mat4, Quat, Vec3, Vec4};
use web_sys::{KeyboardEvent, PointerEvent};

use crate::levels::{LevelId, WatcherKind};
use crate::scene::{self, CAT_Y, CAT_Z, DOG_Z, KID_Y, KID_Z, LANE_HALF};
use crate::sim::{Gaze, LossReason, Mode, START_COOKIES, SneakEvent, SneakSim, Threat, Watcher};

const WHITE: [f32; 3] = [1.0, 1.0, 1.0];
const CONFETTI: [[f32; 3]; 5] = [
    [1.0, 0.24, 0.30],
    [1.0, 0.82, 0.22],
    [0.20, 0.92, 0.54],
    [0.42, 0.86, 1.0],
    [1.0, 0.98, 0.92],
];
const GOLD_SPARKS: [[f32; 3]; 2] = [[1.0, 0.84, 0.3], [1.0, 0.96, 0.7]];
const SOOT: [[f32; 3]; 2] = [[0.22, 0.2, 0.22], [0.4, 0.38, 0.4]];
/// Floor height of the carpet runner's surface.
const FLOOR_Y: f32 = 0.036;
/// Holding the button this long turns a tap-to-freeze into hold-to-freeze (release resumes).
const HOLD_MS: f64 = 600.0;
/// How late the `?demo` autopilot's hands are, in fixed steps.
const DEMO_REACTION: f32 = 0.2;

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

/// Expanding ring on the floor showing how far a noise carried.
struct NoiseRing {
    x: f32,
    radius: f32,
    age: f32,
}

struct RoomMeshes {
    world: GpuMesh,
    windows: GpuMesh,
    tree_bulbs: Vec<(Vec3, usize)>,
    garland: Vec<(Vec3, usize)>,
}

struct Meshes {
    santa_body: GpuMesh,
    santa_leg: GpuMesh,
    santa_arm: GpuMesh,
    sack: GpuMesh,
    dog_body: GpuMesh,
    dog_head: GpuMesh,
    dog_tail: GpuMesh,
    cat_body: GpuMesh,
    cat_head: GpuMesh,
    cat_tail: GpuMesh,
    eye: GpuMesh,
    kid: GpuMesh,
    cone: GpuMesh,
    pyramid: GpuMesh,
    disc: GpuMesh,
    ring: GpuMesh,
    unit_box: GpuMesh,
    glyph_z: GpuMesh,
    glyph_q: GpuMesh,
    glyph_bang: GpuMesh,
    bulb: GpuMesh,
    spark: GpuMesh,
    flame: GpuMesh,
    star: GpuMesh,
    presents: Vec<GpuMesh>,
}

struct Hud {
    pins: Node,
    status: Node,
    popups: Node,
    level_btn: Node,
    results: Node,
    mute_btn: Node,
}

/// Santa as a marionette: joint angles in radians, positive = swung forward.
#[derive(Clone, Copy, Default)]
struct Pose {
    y: f32,
    lean: f32,
    yaw: f32,
    arm_l: f32,
    arm_r: f32,
    leg_l: f32,
    leg_r: f32,
}

impl Pose {
    fn lerp(self, o: Pose, t: f32) -> Pose {
        let l = |a: f32, b: f32| a + (b - a) * t;
        Pose {
            y: l(self.y, o.y),
            lean: l(self.lean, o.lean),
            yaw: l(self.yaw, o.yaw),
            arm_l: l(self.arm_l, o.arm_l),
            arm_r: l(self.arm_r, o.arm_r),
            leg_l: l(self.leg_l, o.leg_l),
            leg_r: l(self.leg_r, o.leg_r),
        }
    }
}

/// "I'm a coat rack", "I'm a sleepwalker", "I'm a disco trophy", "I'm a little teapot".
const FREEZE_POSES: [Pose; 4] = [
    Pose {
        y: 0.0,
        lean: -0.05,
        yaw: 0.0,
        arm_l: 2.9,
        arm_r: -2.5,
        leg_l: 0.95,
        leg_r: 0.0,
    },
    Pose {
        y: 0.0,
        lean: -0.04,
        yaw: 0.0,
        arm_l: 1.57,
        arm_r: 1.57,
        leg_l: 0.0,
        leg_r: 1.2,
    },
    Pose {
        y: 0.0,
        lean: -0.12,
        yaw: 0.0,
        arm_l: 2.6,
        arm_r: -0.7,
        leg_l: 0.0,
        leg_r: 0.95,
    },
    Pose {
        y: 0.0,
        lean: 0.0,
        yaw: 0.0,
        arm_l: 3.0,
        arm_r: 3.0,
        leg_l: 0.0,
        leg_r: 0.0,
    },
];

struct AppState {
    page: Page,
    store: Store,
    hud: Hud,
    renderer: Renderer,
    audio: SynthAudio,

    room: RoomMeshes,
    meshes: Meshes,

    sim: SneakSim,
    runs: u64,
    best_scores: [Option<u32>; 4],
    new_best: bool,
    timestep: FixedTimestep,
    last_tap_ms: f64,
    last_time_ms: Option<f64>,
    finished_at_ms: f64,
    /// When the current press froze Santa (for hold-to-freeze).
    press_froze_ms: Option<f64>,
    /// The finger currently on the glass; other fingers are ignored until it lifts.
    active_pointer: Option<(i32, f64)>,
    /// Presses are ignored until this time (after a refused hold-release).
    ignore_until_ms: f64,
    /// `?demo` in the URL lets Santa sneak by himself — handy for previews.
    demo: bool,
    demo_queue: VecDeque<bool>,

    cam_x: f32,
    snap_camera: bool,
    cam_shake: f32,
    pose_blend: f32,
    caught_age: f32,
    deliver_age: Option<f32>,
    step_alt: bool,
    sparks: Vec<Spark>,
    popups: Popups,
    rings: Vec<NoiseRing>,
    fx_rng: Rng,
}

fn upload_room(renderer: &Renderer, sim: &SneakSim) -> Result<RoomMeshes, String> {
    Ok(RoomMeshes {
        world: renderer.upload_mesh(&scene::build_room(&sim.spec))?,
        windows: renderer.upload_mesh(&scene::build_windows(&sim.spec))?,
        tree_bulbs: scene::tree_bulbs(&sim.spec),
        garland: scene::garland_bulbs(&sim.spec),
    })
}

fn watcher_name(kind: WatcherKind) -> &'static str {
    match kind {
        WatcherKind::Dog => "The dog",
        WatcherKind::Cat => "The cat",
        WatcherKind::Kid => "The flashlight",
    }
}

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

impl AppState {
    fn new(page: &Page) -> Result<Self, String> {
        let mut hud = Hud {
            pins: page.node("hud-pins"),
            status: page.node("hud-status"),
            popups: page.node("hud-bubbles"),
            level_btn: page.node("btn-alley"),
            results: page.node("hud-scoreboard"),
            mute_btn: page.node("btn-mute"),
        };
        page.node("btn-reset").text("Restart");
        hud.results.attr("aria-label", "Delivery report");
        page.set_body_class("toy-page toy-minimal-hud toy-silent-night");

        let url = page.url();
        let demo = url.contains("?demo") || url.contains("&demo");
        let level = url
            .split("level=")
            .nth(1)
            .and_then(|s| s.chars().next())
            .and_then(|c| c.to_digit(10))
            .and_then(|n| LevelId::ALL.get((n as usize).wrapping_sub(1)).copied())
            .unwrap_or(LevelId::Cottage);

        let renderer = Renderer::from_canvas(&page.canvas)?;
        let sim = SneakSim::new(level);
        let room = upload_room(&renderer, &sim)?;
        let up = |data| renderer.upload_mesh(&data);
        let mut presents = Vec::new();
        for style in 0..scene::PRESENT_STYLES {
            presents.push(up(scene::build_present(style))?);
        }
        let meshes = Meshes {
            santa_body: up(scene::build_santa_body())?,
            santa_leg: up(scene::build_santa_leg())?,
            santa_arm: up(scene::build_santa_arm())?,
            sack: up(scene::build_sack())?,
            dog_body: up(scene::build_dog_body())?,
            dog_head: up(scene::build_dog_head())?,
            dog_tail: up(scene::build_dog_tail())?,
            cat_body: up(scene::build_cat_body())?,
            cat_head: up(scene::build_cat_head())?,
            cat_tail: up(scene::build_cat_tail())?,
            eye: up(scene::build_eye())?,
            kid: up(scene::build_kid())?,
            cone: up(scene::build_light_cone())?,
            pyramid: up(scene::build_gaze_pyramid())?,
            disc: up(scene::build_disc())?,
            ring: up(scene::build_ring(0.86))?,
            unit_box: up(scene::build_unit_box())?,
            glyph_z: up(scene::build_glyph_z())?,
            glyph_q: up(scene::build_glyph_question())?,
            glyph_bang: up(scene::build_glyph_bang())?,
            bulb: up(scene::build_bulb())?,
            spark: up(scene::build_spark())?,
            flame: up(scene::build_flame())?,
            star: up(scene::build_star())?,
            presents,
        };

        let store = page.store();
        let best_scores = LevelId::ALL.map(|id| store.get(id.storage_key()));
        let mut state = Self {
            page: page.clone(),
            store,
            hud,
            renderer,
            audio: SynthAudio::new(),
            room,
            meshes,
            sim,
            runs: 0,
            best_scores,
            new_best: false,
            timestep: FixedTimestep::new(1.0 / 120.0),
            last_tap_ms: -1000.0,
            last_time_ms: None,
            finished_at_ms: 0.0,
            press_froze_ms: None,
            active_pointer: None,
            ignore_until_ms: 0.0,
            demo,
            demo_queue: VecDeque::new(),
            cam_x: 1.5,
            snap_camera: true,
            cam_shake: 0.0,
            pose_blend: 0.0,
            caught_age: 0.0,
            deliver_age: None,
            step_alt: false,
            sparks: Vec::with_capacity(260),
            popups: Popups::new(8),
            rings: Vec::new(),
            fx_rng: Rng::new(2026_1224),
        };
        state.sync_level_button();
        Ok(state)
    }

    fn select_level(&mut self, id: LevelId) {
        let rebuild = id != self.sim.level;
        self.runs += 1;
        self.sim = SneakSim::with_seed(id, self.runs);
        if rebuild {
            match upload_room(&self.renderer, &self.sim) {
                Ok(room) => {
                    let old = std::mem::replace(&mut self.room, room);
                    self.renderer.delete_mesh(old.world);
                    self.renderer.delete_mesh(old.windows);
                }
                Err(e) => web_sys::console::error_1(&e.into()),
            }
        }
        self.cam_shake = 0.0;
        self.snap_camera = true;
        self.new_best = false;
        self.pose_blend = 0.0;
        self.deliver_age = None;
        self.press_froze_ms = None;
        self.active_pointer = None;
        self.ignore_until_ms = 0.0;
        self.demo_queue.clear();
        self.sparks.clear();
        self.popups.clear();
        self.rings.clear();
        self.timestep.reset();
        self.hud.results.html("");
        self.sync_level_button();
    }

    fn cycle_level(&mut self) {
        self.select_level(self.sim.level.next());
    }

    fn restart(&mut self) {
        self.select_level(self.sim.level);
    }

    fn sync_level_button(&mut self) {
        let id = self.sim.level;
        self.hud.level_btn.text(&format!("House: {} ▸", id.name()));
        self.hud.level_btn.attr(
            "title",
            &format!("{} — Click or press 1-4 to switch house", id.subtitle()),
        );
    }

    fn toggle_mute(&mut self) {
        let muted = self.audio.toggle_mute();
        self.hud.mute_btn.text(if muted { "SFX: OFF" } else { "SFX: ON" });
    }

    /// Button / finger / spacebar goes down.
    fn press(&mut self, now_ms: f64) {
        if now_ms - self.last_tap_ms < 40.0 || now_ms < self.ignore_until_ms {
            return;
        }
        self.last_tap_ms = now_ms;
        self.audio.unlock();
        self.press_froze_ms = None;

        match self.sim.mode {
            Mode::Sneaking => {
                if self.sim.freeze() {
                    self.press_froze_ms = Some(now_ms);
                }
            }
            Mode::Frozen => {
                self.sim.resume();
            }
            Mode::Finished => {
                // Brief guard so a frantic last tap doesn't skip the results.
                if now_ms - self.finished_at_ms > 900.0 {
                    if self.sim.won {
                        self.cycle_level();
                    } else {
                        self.restart();
                    }
                    self.audio.play_meter_lock(0);
                }
            }
            _ => {}
        }
    }

    /// ...and comes back up. A long press is "hold your breath": letting go sets Santa off again.
    fn release(&mut self, now_ms: f64) {
        if let Some(t) = self.press_froze_ms.take() {
            // Letting go only sets him off if the coast is clear; otherwise he stays a statue
            // and the next tap releases him.
            if now_ms - t > HOLD_MS && self.sim.mode == Mode::Frozen {
                if self.sim.threat_ahead() == Threat::Clear {
                    self.sim.resume();
                } else {
                    self.ignore_until_ms = now_ms + 700.0;
                    self.popups.push(
                        self.santa_head(),
                        "Still frozen — tap when it's clear",
                        "score-pop tone-miss",
                        1.4,
                    );
                }
            }
        }
    }

    fn pointer_down(&mut self, id: i32, now_ms: f64) {
        // A second finger is ignored, but a press whose release got lost must not lock input.
        if let Some((_, since)) = self.active_pointer {
            // ...and a new finger never un-freezes a hold that is still in progress.
            if now_ms - since < 1500.0 || self.press_froze_ms.is_some() {
                if now_ms - since >= 1500.0 {
                    self.active_pointer = Some((id, now_ms));
                }
                return;
            }
        }
        self.active_pointer = Some((id, now_ms));
        self.press(now_ms);
    }

    fn pointer_up(&mut self, id: i32, now_ms: f64) {
        if self.active_pointer.map(|(p, _)| p) == Some(id) {
            self.active_pointer = None;
            self.release(now_ms);
        }
    }

    fn on_key_down(&mut self, ev: &KeyboardEvent, now_ms: f64) {
        if ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        if ev.repeat() {
            if matches!(ev.key().as_str(), " " | "ArrowDown") {
                ev.prevent_default();
            }
            return;
        }
        match ev.key().as_str() {
            " " | "ArrowDown" => {
                ev.prevent_default();
                self.press(now_ms);
            }
            "1" => self.select_level(LevelId::Cottage),
            "2" => self.select_level(LevelId::Townhouse),
            "3" => self.select_level(LevelId::Manor),
            "4" => self.select_level(LevelId::GrandLodge),
            "n" | "N" => self.cycle_level(),
            "r" | "R" => self.restart(),
            "m" | "M" => self.toggle_mute(),
            _ => {}
        }
    }

    fn on_key_up(&mut self, ev: &KeyboardEvent, now_ms: f64) {
        if matches!(ev.key().as_str(), " " | "ArrowDown") {
            self.release(now_ms);
        }
    }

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
            if self.sparks.len() >= 260 {
                self.sparks.remove(0);
            }
            let ang = self.fx_rng.range_f32(0.0, TAU);
            let spd = self.fx_rng.range_f32(0.35, 1.0) * speed;
            let life = self.fx_rng.range_f32(0.5, 1.1);
            self.sparks.push(Spark {
                pos: origin,
                vel: Vec3::new(
                    ang.cos() * spd,
                    ang.sin().abs() * spd + up_bias,
                    self.fx_rng.range_f32(-1.0, 1.0) * spd * 0.5,
                ),
                color: palette[i % palette.len()],
                scale: self.fx_rng.range_f32(0.6, 1.4),
                ttl: life,
                max_ttl: life,
                gravity,
                spin_phase: self.fx_rng.range_f32(0.0, TAU),
            });
        }
    }

    fn santa_head(&self) -> Vec3 {
        Vec3::new(self.sim.x, 1.9, 0.0)
    }

    fn watcher_head(&self, w: &Watcher) -> Vec3 {
        match w.spec.kind {
            WatcherKind::Dog => Vec3::new(w.spec.x - 0.45, 0.62, DOG_Z),
            WatcherKind::Cat => Vec3::new(w.spec.x, CAT_Y + 0.3, CAT_Z - 0.2),
            WatcherKind::Kid => Vec3::new(w.spec.x, KID_Y + 1.0, KID_Z),
        }
    }

    fn handle_events(&mut self, now_ms: f64) {
        for ev in self.sim.drain_events() {
            match ev {
                SneakEvent::Step { scurry } => {
                    self.step_alt = !self.step_alt;
                    self.audio.play_tiptoe(scurry, self.step_alt);
                }
                SneakEvent::Froze { loudness } => {
                    self.audio.play_breath_hold();
                    if loudness > 0.0 {
                        self.audio.play_bell_jingle(loudness);
                        let p = Vec3::new(self.sim.x - 0.3, 0.9, 0.2);
                        self.spawn_sparks(p, 6 + (loudness * 8.0) as usize, &GOLD_SPARKS, 2.4, 1.2, 6.0);
                        self.rings.push(NoiseRing {
                            x: self.sim.x,
                            radius: 3.0 + 3.5 * loudness,
                            age: 0.0,
                        });
                        self.popups
                            .push(self.santa_head(), "♪ jingle ♪", "score-pop tone-miss", 0.9);
                    }
                }
                SneakEvent::Resumed => {}
                SneakEvent::Stirring { idx } => {
                    let kind = self.sim.watchers[idx].spec.kind;
                    self.audio
                        .play_creature_stir(if kind == WatcherKind::Dog { 0 } else { 1 });
                }
                SneakEvent::LookStart { .. } | SneakEvent::LookEnd { .. } => {}
                SneakEvent::DoubleTake { .. } => {}
                SneakEvent::Investigate { idx } => {
                    let p = self.watcher_head(&self.sim.watchers[idx]);
                    self.popups.push(p, "What was that?", "score-pop tone-miss", 1.2);
                }
                SneakEvent::CloseCall { points, combo } => {
                    self.audio.play_chimney_chime(combo.saturating_sub(1), combo >= 2);
                    let p = self.santa_head();
                    self.spawn_sparks(p, 10 + 3 * combo.min(5) as usize, &CONFETTI, 3.0, 1.8, 8.0);
                    let label = if combo > 1 {
                        format!("Phew! ×{combo}")
                    } else {
                        "Phew!".to_string()
                    };
                    let class = if combo >= 3 { "score-pop tone-big" } else { "score-pop" };
                    self.popups
                        .push(p, format!("+{points}<small>{label}</small>"), class, 1.3);
                }
                SneakEvent::Slick { points, combo } => {
                    self.audio.play_chimney_chime(combo.saturating_sub(1), false);
                    let label = if combo > 1 {
                        format!("Smooth ×{combo}")
                    } else {
                        "Smooth!".to_string()
                    };
                    self.popups.push(
                        self.santa_head(),
                        format!("+{points}<small>{label}</small>"),
                        "score-pop",
                        1.1,
                    );
                }
                SneakEvent::ZoneCleared { idx, ghosted, points } => {
                    self.audio.play_meter_lock(if ghosted { 3 } else { 2 });
                    let who = match self.sim.watchers[idx].spec.kind {
                        WatcherKind::Dog => "dog",
                        WatcherKind::Cat => "cat",
                        WatcherKind::Kid => "flashlight",
                    };
                    let label = if ghosted {
                        format!("Ghosted the {who}!")
                    } else {
                        format!("Past the {who}")
                    };
                    self.popups.push(
                        self.santa_head() + Vec3::Y * 0.5,
                        format!("+{points}<small>{label}</small>"),
                        if ghosted { "score-pop tone-big" } else { "score-pop" },
                        1.4,
                    );
                }
                SneakEvent::Wobble => {
                    self.audio.play_creak_warning();
                    self.popups
                        .push(self.santa_head(), "Wobbling… move soon!", "score-pop tone-miss", 1.4);
                }
                SneakEvent::Stumble => {
                    self.audio.play_wood_thump(0.6);
                    self.audio.play_bell_jingle(0.7);
                    self.rings.push(NoiseRing {
                        x: self.sim.x,
                        radius: 5.0,
                        age: 0.0,
                    });
                    self.popups
                        .push(self.santa_head(), "Whoops!", "score-pop tone-miss", 1.0);
                    self.cam_shake = 0.06;
                }
                SneakEvent::Caught {
                    idx,
                    cookies_left,
                    skidding,
                } => {
                    let w = &self.sim.watchers[idx];
                    let (creature, shout) = match w.spec.kind {
                        WatcherKind::Dog => (0, "WOOF! WOOF!"),
                        WatcherKind::Cat => (1, "MRRROWW!"),
                        WatcherKind::Kid => (2, "SANTA?!"),
                    };
                    let head = self.watcher_head(w);
                    self.audio.play_creature_alarm(creature);
                    self.audio.play_bell_jingle(1.0);
                    self.caught_age = 0.0;
                    self.cam_shake = 0.16;
                    self.popups.push(head + Vec3::Y * 0.4, shout, "score-pop tone-big", 1.5);
                    let how = if skidding { "Skidded into view" } else { "Spotted" };
                    let text = match cookies_left {
                        0 => format!("{how} — out of cookies!"),
                        1 => format!("{how}! One cookie left"),
                        n => format!("{how}! {n} cookies left"),
                    };
                    self.popups.push(self.santa_head(), text, "score-pop tone-miss", 1.6);
                }
                SneakEvent::Respawned => {
                    self.audio.play_snow_plop();
                    let p = Vec3::new(self.sim.x, 0.8, 0.0);
                    self.spawn_sparks(p, 16, &SOOT, 2.4, 1.0, 3.0);
                    self.pose_blend = 0.0;
                    self.demo_queue.clear();
                    self.snap_camera = true;
                    self.popups
                        .push(self.santa_head(), "Tap to sneak again", "score-pop tone-miss", 1.8);
                }
                SneakEvent::Arrived => {
                    self.deliver_age = Some(0.0);
                    self.audio.play_fanfare(FanfareKind::Spare);
                }
                SneakEvent::Finished {
                    won,
                    stars,
                    reason,
                    time_bonus,
                    cookie_bonus,
                } => {
                    self.finished_at_ms = now_ms;
                    if won {
                        self.audio.play_fanfare(FanfareKind::Strike);
                        let top = scene::tree_top(&self.sim.spec);
                        self.spawn_sparks(top, 60, &CONFETTI, 6.0, 3.0, 6.0);
                    } else {
                        self.audio.play_fanfare(FanfareKind::Gutter);
                    }
                    let idx = self.sim.level as usize;
                    let score = self.sim.score;
                    self.new_best = won && !self.demo && self.best_scores[idx].map(|b| score > b).unwrap_or(true);
                    if self.new_best {
                        self.best_scores[idx] = Some(score);
                        self.store.set(self.sim.level.storage_key(), score);
                    }
                    self.show_results(won, stars, reason, time_bonus, cookie_bonus);
                }
            }
        }
    }

    fn show_results(&mut self, won: bool, stars: u8, reason: Option<LossReason>, time_bonus: u32, cookie_bonus: u32) {
        let star_str = engine::ui::stars(stars as usize, 3);
        let verdict = match (won, reason) {
            (false, Some(LossReason::Sunrise)) => {
                "Sunrise! The family is waking up — Santa has to dash. Keep moving next time!"
            }
            (false, _) => "Caught red-suited, and the cookies are all gone. Shhh… try again!",
            _ => match stars {
                3 => "Not a creature was stirring. A flawless delivery!",
                2 => "Presents delivered — and hardly anyone noticed a thing.",
                _ => "A noisy night, but the presents are under the tree!",
            },
        };
        let bonus_line = if won {
            format!("<div>Before-dawn bonus +{time_bonus} • Cookies kept +{cookie_bonus}</div>")
        } else {
            String::new()
        };
        let best_line = if self.new_best {
            "<div class=\"result-new\">New best score!</div>".to_string()
        } else {
            match self.best_scores[self.sim.level as usize] {
                Some(b) => format!("<div>Best: {b}</div>"),
                None => String::new(),
            }
        };
        let nerve_line = if self.sim.best_combo > 1 || self.sim.close_calls > 0 {
            format!(
                "<div>{} close calls • nerve streak ×{}</div>",
                self.sim.close_calls,
                self.sim.best_combo.max(1)
            )
        } else {
            String::new()
        };
        let star_line = if won {
            format!("<div class=\"result-stars\">{star_str}</div>")
        } else {
            String::new()
        };
        self.hud.results.html(&format!(
            "<div class=\"result-card\">{star_line}\
             <div>{verdict}</div>\
             <div class=\"result-score\">Score {}</div>\
             {bonus_line}{best_line}\
             {nerve_line}</div>",
            self.sim.score,
        ));
    }

    fn frame(&mut self, now_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);

        let sim = &mut self.sim;
        let demo = self.demo;
        let queue = &mut self.demo_queue;
        let delay = (DEMO_REACTION * 120.0) as usize;
        self.timestep.advance(raw_dt, |dt| {
            if demo && matches!(sim.mode, Mode::Sneaking | Mode::Frozen) {
                queue.push_back(sim.advice(0.6, DEMO_REACTION));
                if queue.len() > delay {
                    let want = queue.pop_front().unwrap_or(false);
                    if want != sim.is_frozen() {
                        sim.tap();
                    }
                }
            }
            sim.step(dt);
        });
        self.handle_events(now_ms);
        if demo && self.sim.mode == Mode::Finished && now_ms - self.finished_at_ms > 3500.0 {
            self.cycle_level();
        }

        // Santa's pose eases between the walk cycle and whatever statue he is pretending to be.
        let frozen = matches!(self.sim.mode, Mode::Frozen)
            && !self.sim.waiting_to_start()
            && !self.sim.resting
            && !self.sim.is_moving();
        // Heels dug in, carpet dust flying: a skid has to look like a skid.
        if self.sim.mode == Mode::Frozen && self.sim.is_moving() && self.fx_rng.next_f32() < raw_dt * 40.0 {
            let p = Vec3::new(self.sim.x + 0.3, 0.12, 0.0);
            self.spawn_sparks(p, 1, &[[0.85, 0.8, 0.75], [0.7, 0.62, 0.6]], 1.2, 0.4, 3.0);
        }
        let target = if frozen { 1.0 } else { 0.0 };
        let k = (1.0 - (-18.0 * raw_dt).exp()).clamp(0.0, 1.0);
        self.pose_blend += (target - self.pose_blend) * k;
        self.caught_age += raw_dt;
        if let Some(age) = &mut self.deliver_age {
            *age += raw_dt;
        }
        if self.sim.won && self.fx_rng.next_f32() < raw_dt * 4.0 {
            let top = scene::tree_top(&self.sim.spec);
            let p = top + Vec3::new(self.fx_rng.range_f32(-3.0, 2.0), self.fx_rng.range_f32(-1.5, 0.8), 1.5);
            self.spawn_sparks(p, 12, &CONFETTI, 3.5, 1.2, 5.0);
        }

        self.cam_shake = (self.cam_shake - raw_dt * 0.5).max(0.0);
        for p in &mut self.sparks {
            p.ttl -= raw_dt;
            p.vel.y -= p.gravity * raw_dt;
            p.pos += p.vel * raw_dt;
        }
        self.sparks.retain(|p| p.ttl > 0.0 && p.pos.y > 0.0);
        self.popups.tick(raw_dt);
        for r in &mut self.rings {
            r.age += raw_dt;
        }
        self.rings.retain(|r| r.age < 0.8);

        self.sync_hud(now_ms);
        let cam = self.render(raw_dt);
        self.sync_popups(&cam);
    }

    /// Who is the biggest worry on the stretch of floor Santa is on (or about to step onto)?
    fn worst_watcher(&self) -> Option<(WatcherKind, Threat)> {
        let x = self.sim.x;
        self.sim
            .watchers
            .iter()
            .map(|w| (w.spec.kind, w.threat_at(x).max(w.threat_at(x + 0.6))))
            .filter(|(_, t)| *t != Threat::Clear)
            .max_by_key(|(_, t)| *t)
    }

    fn sync_hud(&mut self, now_ms: f64) {
        let best_str = self.best_scores[self.sim.level as usize]
            .map(|b| b.to_string())
            .unwrap_or_else(|| "—".to_string());
        let cookies: String = (0..START_COOKIES)
            .map(|i| if i < self.sim.cookies { "🍪" } else { "·" })
            .collect();
        let secs = self.sim.time_left.ceil() as u32;
        let clock = format!("{}:{:02}", secs / 60, secs % 60);
        let pins_text = format!(
            "{cookies} • Sunrise in {clock} • Score {} (Best {best_str})",
            self.sim.score
        );
        self.hud.pins.text(&pins_text);

        let watched = self.sim.watchers.iter().any(|w| w.sees(self.sim.x));
        let worry = self.worst_watcher();
        let prompt: String = match self.sim.mode {
            _ if self.sim.waiting_to_start() => {
                "Tap to tiptoe out of the fireplace — tap again to FREEZE when anything stirs".to_string()
            }
            Mode::Sneaking => match worry {
                Some((kind, Threat::Watching)) => format!("{} is looking — FREEZE!", watcher_name(kind)),
                Some((kind, Threat::Stirring)) => {
                    if kind == WatcherKind::Kid {
                        "Flashlight coming — tap to FREEZE!".to_string()
                    } else {
                        format!("{} is stirring — tap to FREEZE!", watcher_name(kind))
                    }
                }
                _ if self.sim.jingle_risk() => "Scurrying! Stopping now will skid and jingle".to_string(),
                _ => "Tiptoeing… tap to freeze".to_string(),
            },
            Mode::Frozen if self.sim.resting => {
                if self.sim.checkpoint > 0.0 {
                    "Safe behind the furniture — tap to sneak again".to_string()
                } else {
                    "Back at the fireplace — tap to sneak again".to_string()
                }
            }
            Mode::Frozen => {
                let hunted = self
                    .sim
                    .watchers
                    .iter()
                    .any(|w| w.investigate > 0.0 && (w.beam_x - self.sim.x).abs() < w.spec.beam_half + 3.5);
                if self.sim.is_moving() {
                    "Skidding…".to_string()
                } else if watched {
                    "Shhh… just a decoration. Hold still!".to_string()
                } else if hunted {
                    "The light is hunting that jingle — hold still!".to_string()
                } else if self.sim.wobble() > 0.0 {
                    "Losing balance — tap to move!".to_string()
                } else if worry.is_some() {
                    "Wait for it…".to_string()
                } else {
                    "Coast is clear — tap to tiptoe".to_string()
                }
            }
            Mode::Stumbling => "Whoops!".to_string(),
            Mode::Caught => "Spotted!".to_string(),
            Mode::Delivering => "Presents under the tree…".to_string(),
            Mode::Finished => {
                let ready = now_ms - self.finished_at_ms > 900.0;
                if !ready {
                    if self.sim.won { "Merry Christmas!" } else { "Oh no!" }.to_string()
                } else if self.sim.won {
                    "Tap or Space for the next house • R to replay".to_string()
                } else {
                    "Tap, Space, or R to try again".to_string()
                }
            }
        };
        // Compact stats live here too: the top bar subtitle is hidden on phones.
        let status_text = match self.sim.mode {
            Mode::Finished => prompt,
            _ if self.sim.waiting_to_start() => prompt,
            _ => format!("{cookies} {clock} • {prompt}"),
        };
        self.hud.status.text(&status_text);
    }

    fn sync_popups(&mut self, cam: &Projector) {
        let (vw, vh) = (cam.size.x, cam.size.y);
        let mut html = String::new();
        self.popups.write(&mut html, cam, PopupLook::rise(0.7), |p| {
            // Keep the whole label on screen: estimate its half-width from its text.
            let per_char = if p.popup.class.contains("tone-big") { 9.5 } else { 5.2 };
            let half = (p.popup.html.chars().count() as f32 * per_char * p.scale).clamp(40.0, vw * 0.5 - 6.0) + 8.0;
            p.x = clamp_span(p.x, half, vw - half);
            p.y = clamp_span(p.y, 70.0, vh - 90.0);
        });
        self.hud.popups.html(&html);
    }

    fn santa_pose(&self) -> Pose {
        let sim = &self.sim;
        let t = sim.elapsed;
        let h = sim.hurry();
        let phase = sim.stride * PI;
        let s = phase.sin();
        let amp = 0.5 + 0.3 * h;
        // Tiptoe: hands held up like a cartoon burglar. Scurry: arms pumping.
        let walk = Pose {
            y: 0.05 * s.abs() + 0.04 * (1.0 - h),
            lean: 0.10 + 0.22 * h,
            yaw: 0.0,
            arm_l: (1.2 - 0.25 * s) * (1.0 - h) + (-0.9 * s) * h,
            arm_r: (1.0 + 0.25 * s) * (1.0 - h) + (0.9 * s) * h,
            leg_l: amp * s,
            leg_r: -amp * s,
        };
        match sim.mode {
            _ if sim.waiting_to_start() || sim.resting => Pose {
                y: 0.012 * (t * 2.0).sin(),
                arm_l: 0.15,
                arm_r: -0.1,
                ..Pose::default()
            },
            Mode::Caught => {
                let u = self.caught_age;
                let jump = (u / 0.5).min(1.0);
                let tremble = if u > 0.5 { (t * 38.0).sin() * 0.05 } else { 0.0 };
                Pose {
                    y: 0.9 * (jump * PI).sin(),
                    lean: tremble,
                    yaw: -PI * 0.5 * smooth(u / 0.2),
                    arm_l: 2.9 + tremble,
                    arm_r: 2.9 - tremble,
                    leg_l: 0.55,
                    leg_r: -0.55,
                }
            }
            Mode::Stumbling => Pose {
                y: 0.0,
                lean: 0.5,
                yaw: 0.0,
                arm_l: 2.0 + (t * 30.0).sin(),
                arm_r: -1.0 + (t * 27.0).cos(),
                leg_l: 0.8 * (t * 28.0).sin(),
                leg_r: -0.8 * (t * 28.0).sin(),
            },
            Mode::Delivering | Mode::Finished if sim.won || sim.mode == Mode::Delivering => {
                let u = self.deliver_age.unwrap_or(0.0);
                let place = Pose {
                    lean: 0.75,
                    arm_l: 1.0,
                    arm_r: 0.8,
                    leg_l: 0.3,
                    leg_r: -0.2,
                    ..Pose::default()
                };
                let cheer = Pose {
                    y: 0.12 * (t * 9.0).sin().abs(),
                    lean: 0.0,
                    yaw: -PI * 0.5,
                    arm_l: 2.8 + 0.3 * (t * 9.0).sin(),
                    arm_r: 2.8 - 0.3 * (t * 9.0).sin(),
                    leg_l: 0.0,
                    leg_r: 0.0,
                };
                place.lerp(cheer, smooth((u - 1.3) / 0.4))
            }
            Mode::Finished => Pose {
                lean: 0.35,
                arm_l: 0.2,
                arm_r: 0.1,
                ..Pose::default()
            },
            Mode::Frozen if sim.is_moving() => {
                // Leaning back on his heels, arms windmilling.
                let skid = Pose {
                    y: 0.0,
                    lean: -0.38,
                    yaw: 0.0,
                    arm_l: -1.6 + (t * 26.0).sin() * 0.5,
                    arm_r: 2.2 + (t * 23.0).cos() * 0.5,
                    leg_l: 0.75,
                    leg_r: 0.5,
                };
                walk.lerp(skid, smooth(sim.freeze_age / 0.07))
            }
            _ => {
                let mut pose = walk.lerp(FREEZE_POSES[sim.pose as usize % FREEZE_POSES.len()], self.pose_blend);
                let w = sim.wobble();
                if w > 0.0 {
                    pose.lean += (t * 8.0).sin() * 0.14 * w;
                    pose.arm_l += (t * 13.0).sin() * 0.5 * w;
                    pose.arm_r += (t * 11.0).cos() * 0.5 * w;
                }
                pose
            }
        }
    }

    fn draw_santa(&self, lit: f32) {
        let pose = self.santa_pose();
        let r = &self.renderer;
        let m = &self.meshes;
        let root = Mat4::from_translation(Vec3::new(self.sim.x, FLOOR_Y + pose.y, 0.0))
            * Mat4::from_rotation_y(pose.yaw)
            * Mat4::from_rotation_z(-pose.lean);
        // A frozen Santa goes cool and still like a porcelain ornament.
        let statue = self.pose_blend * (1.0 - lit);
        let tint = [
            1.0 + lit * 0.5 - 0.22 * statue,
            1.0 - lit * 0.35 - 0.10 * statue,
            1.0 - lit * 0.35 + 0.12 * statue,
        ];
        let part = |mesh: &GpuMesh, model: Mat4, shadow: bool| {
            if shadow {
                r.draw_shadow(mesh, model, FLOOR_Y);
            }
            r.draw_mesh(mesh, model, tint, 0.25, 0.10 + lit * 0.3);
        };
        for (side, leg) in [(1.0, pose.leg_l), (-1.0, pose.leg_r)] {
            let model = root
                * Mat4::from_translation(Vec3::new(0.0, scene::HIP_Y, side * scene::HIP_Z))
                * Mat4::from_rotation_z(leg);
            part(&m.santa_leg, model, true);
        }
        let sack = root * Mat4::from_translation(scene::SACK_ANCHOR) * Mat4::from_rotation_z(self.sim.sack_angle);
        part(&m.sack, sack, true);
        part(&m.santa_body, root, true);
        for (side, arm) in [(1.0, pose.arm_l), (-1.0, pose.arm_r)] {
            let model = root
                * Mat4::from_translation(Vec3::new(0.02, scene::SHOULDER_Y, side * scene::SHOULDER_Z))
                * Mat4::from_rotation_z(arm);
            part(&m.santa_arm, model, false);
        }
    }

    fn draw_dog(&self, w: &Watcher, barking: bool) {
        let r = &self.renderer;
        let m = &self.meshes;
        let t = self.sim.elapsed;
        let base = Vec3::new(w.spec.x, 0.13, DOG_Z);
        let ease = smooth(w.state_age / 0.18);
        let (pitch, yaw, drop, breathe) = match w.state {
            Gaze::Asleep => (
                0.5 * ease - 0.3 * (1.0 - ease),
                0.0,
                0.16 * ease,
                0.035 * (t * 1.7 + w.spec.x).sin(),
            ),
            Gaze::Stirring => (
                0.5 - 0.45 * ease + (t * 46.0).sin() * 0.07,
                0.25 * ease,
                0.16 * (1.0 - ease),
                0.0,
            ),
            Gaze::Alert => {
                let bark = if barking { (t * 22.0).sin() * 0.22 } else { 0.0 };
                (-0.3 + bark, 0.75 + 0.45 * (w.state_age * 3.2).sin(), 0.0, 0.0)
            }
        };
        let body = Mat4::from_translation(base) * Mat4::from_scale(Vec3::new(1.0, 1.0 + breathe, 1.0));
        r.draw_shadow(&m.dog_body, body, 0.16);
        r.draw_mesh(&m.dog_body, body, WHITE, 0.15, 0.06);
        let head = Mat4::from_translation(base + Vec3::new(-0.42, 0.42 - drop, 0.0))
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_rotation_z(pitch);
        r.draw_mesh(&m.dog_head, head, WHITE, 0.15, 0.06);
        let wag = if w.state == Gaze::Alert {
            (t * 14.0).sin() * 0.5
        } else {
            0.0
        };
        let tail = Mat4::from_translation(base + Vec3::new(0.62, 0.36, 0.0))
            * Mat4::from_rotation_y(wag)
            * Mat4::from_rotation_z(-0.9);
        r.draw_mesh(&m.dog_tail, tail, WHITE, 0.15, 0.06);
    }

    fn draw_cat(&self, w: &Watcher, hissing: bool) {
        let r = &self.renderer;
        let m = &self.meshes;
        let t = self.sim.elapsed;
        let base = Vec3::new(w.spec.x, CAT_Y, CAT_Z - 0.2);
        let ease = smooth(w.state_age / 0.14);
        let arch = if hissing { 1.35 } else { 1.0 };
        let body = Mat4::from_translation(base) * Mat4::from_scale(Vec3::new(1.0, arch, 1.0));
        r.draw_mesh(&m.cat_body, body, WHITE, 0.2, 0.05);
        let (open, glow, tilt) = match w.state {
            Gaze::Asleep if w.peeking => (0.5, 0.7, 0.0),
            Gaze::Asleep => (0.10 + 0.5 * (1.0 - ease), 0.25, 0.0),
            Gaze::Stirring => (0.35 + 0.25 * (t * 30.0).sin().abs(), 0.6, 0.12 * (t * 40.0).sin()),
            Gaze::Alert => (1.0, 1.0, 0.0),
        };
        let look = if w.state == Gaze::Alert {
            0.35 * (w.state_age * 4.0).sin()
        } else {
            0.0
        };
        let head = Mat4::from_translation(base + Vec3::new(0.0, 0.20 * arch, 0.12))
            * Mat4::from_rotation_y(look)
            * Mat4::from_rotation_z(tilt);
        r.draw_mesh(&m.cat_head, head, WHITE, 0.2, 0.05);
        for x in [-0.065, 0.065] {
            let eye = head
                * Mat4::from_translation(Vec3::new(x, 0.15, 0.145))
                * Mat4::from_scale(Vec3::new(0.036, 0.036 * open, 0.02));
            r.draw_mesh(
                &m.eye,
                eye,
                [0.75 * glow + 0.2, 1.0 * glow + 0.15, 0.25 * glow],
                0.0,
                1.0,
            );
        }
        let swish = if w.state == Gaze::Asleep {
            (t * 1.4 + w.spec.x).sin() * 0.3
        } else {
            (t * 17.0).sin() * 0.22
        };
        let tail = Mat4::from_translation(base + Vec3::new(0.3, 0.12, 0.16)) * Mat4::from_rotation_z(swish);
        r.draw_mesh(&m.cat_tail, tail, WHITE, 0.2, 0.05);
    }

    /// Transform for a kid on the landing, turned to follow the beam. Returns (model, torch position).
    fn kid_pose(&self, w: &Watcher) -> (Mat4, Vec3) {
        let pos = Vec3::new(w.spec.x, KID_Y, KID_Z);
        let yaw = (w.beam_x - w.spec.x).atan2(-KID_Z + 0.6);
        let model = Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw) * Mat4::from_rotation_x(0.3);
        (model, model.transform_point3(scene::KID_TORCH))
    }

    /// An emissive floating sign over a creature's head.
    fn draw_glyph(&self, mesh: &GpuMesh, pos: Vec3, scale: f32, roll: f32, tint: [f32; 3]) {
        let model = Mat4::from_translation(pos)
            * Mat4::from_rotation_x(-0.25)
            * Mat4::from_rotation_z(roll)
            * Mat4::from_scale(Vec3::splat(scale));
        self.renderer.draw_mesh(mesh, model, tint, 0.0, 1.0);
    }

    fn render(&mut self, raw_dt: f32) -> Projector {
        let vp = self.page.fit_canvas();

        let t = self.sim.elapsed;
        let spec_goal = self.sim.spec.goal_x;
        let aspect = vp.aspect();
        // Pull back on narrow (portrait) screens so there is always floor ahead to read.
        let portrait = aspect < 1.0;
        let dist = (9.4 / aspect).clamp(9.0, 15.5);
        let half_w = dist * 25.0_f32.to_radians().tan() * aspect;
        let done = matches!(self.sim.mode, Mode::Delivering | Mode::Finished) && self.deliver_age.is_some();
        // The narrower the view, the further left Santa stands so the floor ahead stays readable.
        let lead = if portrait { 0.5 } else { 0.38 };
        // On short, wide screens the result card sits on the right, so frame the tree to the left.
        let short = vp.css.y < 480.0;
        let desired = if done {
            spec_goal + 0.6 + if short { half_w * 0.35 } else { 0.0 }
        } else {
            self.sim.x + half_w * lead
        };
        let k = (1.0 - (-6.0 * raw_dt).exp()).clamp(0.0, 1.0);
        if self.snap_camera {
            self.snap_camera = false;
            self.cam_x = desired;
        } else {
            self.cam_x += (desired - self.cam_x) * k;
        }

        let shake = if self.cam_shake > 0.002 {
            Vec3::new((t * 58.0).sin(), (t * 49.0).cos() * 0.8, 0.0) * self.cam_shake
        } else {
            Vec3::ZERO
        };
        // Portrait looks further down so the room fills the tall screen instead of a thin band.
        let (cam_h, look_y) = if portrait { (5.6, 1.5) } else { (4.5, 1.45) };
        let cam_pos = Vec3::new(self.cam_x, cam_h, dist * 0.95) + shake;
        let cam_target = Vec3::new(self.cam_x, look_y, -1.0) + shake * 0.4;
        let proj = glam::camera::rh::proj::opengl::perspective(50.0_f32.to_radians(), aspect, 0.1, 170.0);
        let view = glam::camera::rh::view::look_at_mat4(cam_pos, cam_target, Vec3::Y);
        let view_proj = proj * view;

        // --- Lighting: moonlit room, flickering hearth, the flashlight, the tree ---
        let dawn = smooth((1.0 - self.sim.time_left / self.sim.spec.time_limit - 0.55) / 0.45);
        let caught = self.sim.mode == Mode::Caught;
        let flash = if caught {
            (1.0 - self.caught_age / 0.6).max(0.0)
        } else {
            0.0
        };
        let flicker = 0.82 + 0.12 * (t * 9.0).sin() + 0.08 * (t * 23.0).sin();
        let delivered = self.deliver_age.map(|a| smooth((a - 1.0) / 0.6)).unwrap_or(0.0);
        let santa_x = self.sim.x;
        let nearest_beam = self
            .sim
            .watchers
            .iter()
            .filter(|w| w.spec.kind == WatcherKind::Kid)
            .min_by(|a, b| {
                (a.beam_x - santa_x)
                    .abs()
                    .partial_cmp(&(b.beam_x - santa_x).abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|w| w.beam_x);
        let mut point_pos = [Vec3::new(0.0, -50.0, 0.0); 4];
        let mut point_col = [[0.0_f32; 3]; 4];
        point_pos[0] = Vec3::new(scene::FIRE_X, 0.9, -1.9);
        point_col[0] = [1.5 * flicker, 0.72 * flicker, 0.28 * flicker];
        point_pos[1] = Vec3::new(scene::tree_x(&self.sim.spec) - 0.4, 2.0, 0.2);
        point_col[1] = [0.9 + 0.9 * delivered, 0.7 + 0.7 * delivered, 0.36 + 0.3 * delivered];
        if let Some(bx) = nearest_beam {
            point_pos[2] = Vec3::new(bx, 0.9, 0.2);
            point_col[2] = [1.25, 1.1, 0.62];
        }
        point_pos[3] = Vec3::new(santa_x + 0.3, 2.3, 2.2);
        point_col[3] = [0.62 + flash * 1.6, 0.56, 0.62];

        let lerp3 = |a: [f32; 3], b: [f32; 3], u: f32| {
            [
                a[0] + (b[0] - a[0]) * u,
                a[1] + (b[1] - a[1]) * u,
                a[2] + (b[2] - a[2]) * u,
            ]
        };
        let env = LightingEnv {
            clear_color: lerp3([0.012, 0.018, 0.04], [0.10, 0.07, 0.08], dawn),
            fog_color: lerp3([0.02, 0.03, 0.065], [0.16, 0.11, 0.11], dawn),
            light_dir: Vec3::new(-0.3, 0.8, 0.62).normalize(),
            key_color: lerp3([0.50, 0.58, 0.82], [0.95, 0.74, 0.58], dawn),
            sky_color: lerp3([0.30, 0.36, 0.58], [0.60, 0.48, 0.46], dawn),
            ground_color: [0.20, 0.15, 0.15],
            point_pos,
            point_col,
        };
        self.renderer
            .begin_frame_env(vp.width as i32, vp.height as i32, &env, view_proj, cam_pos);

        let r = &self.renderer;
        let m = &self.meshes;
        r.draw_mesh(&self.room.world, Mat4::IDENTITY, WHITE, 0.15, 0.0);
        let night = [0.16, 0.24, 0.52];
        let sunrise = [1.25, 0.72, 0.50];
        r.draw_mesh(
            &self.room.windows,
            Mat4::IDENTITY,
            lerp3(night, sunrise, dawn),
            0.4,
            1.0,
        );

        // Fire in the grate
        for (i, dx) in [-0.32_f32, 0.0, 0.3].into_iter().enumerate() {
            let f = 0.8 + 0.25 * (t * (11.0 + i as f32 * 3.0) + i as f32).sin();
            let model = Mat4::from_translation(Vec3::new(scene::FIRE_X + dx, 0.2, scene::WALL_Z + 0.75))
                * Mat4::from_scale(Vec3::new(1.0, f * (1.2 - 0.25 * (i % 2) as f32), 1.0));
            r.draw_mesh(&m.flame, model, [1.3, 0.62 + 0.2 * f, 0.16], 0.0, 1.0);
        }

        // Garland and tree lights: the tree goes wild once the presents are down.
        for (i, (pos, ci)) in self.room.garland.iter().enumerate() {
            let c = scene::BULB_COLORS[*ci];
            let tw = 0.55 + 0.12 * (t * 1.6 + i as f32 * 0.9).sin();
            r.draw_mesh(
                &m.bulb,
                Mat4::from_translation(*pos),
                [c[0] * tw, c[1] * tw, c[2] * tw],
                0.0,
                1.0,
            );
        }
        for (i, (pos, ci)) in self.room.tree_bulbs.iter().enumerate() {
            let c = scene::BULB_COLORS[*ci];
            let tw = (0.75 + 0.2 * (t * (2.4 + 7.0 * delivered) + i as f32 * 1.9).sin()) * (1.0 + 0.6 * delivered);
            let model = Mat4::from_translation(*pos) * Mat4::from_scale(Vec3::splat(1.0 + 0.5 * delivered));
            r.draw_mesh(&m.bulb, model, [c[0] * tw, c[1] * tw, c[2] * tw], 0.0, 1.0);
        }
        let star = Mat4::from_translation(scene::tree_top(&self.sim.spec))
            * Mat4::from_rotation_y(t * (0.6 + 3.0 * delivered))
            * Mat4::from_scale(Vec3::splat(1.0 + 0.5 * delivered + 0.06 * (t * 5.0).sin()));
        r.draw_mesh(
            &m.star,
            star,
            [1.1 + delivered * 0.4, 1.0 + delivered * 0.3, 0.8],
            0.6,
            0.9,
        );

        // Presents appear under the tree one by one
        if let Some(age) = self.deliver_age {
            for (i, mesh) in m.presents.iter().enumerate() {
                let s = smooth((age - 0.25 - 0.3 * i as f32) / 0.25);
                if s > 0.0 {
                    let pos = Vec3::new(spec_goal + 0.75 + 0.5 * i as f32, FLOOR_Y, -0.35 - 0.3 * (i % 2) as f32);
                    let model = Mat4::from_translation(pos)
                        * Mat4::from_rotation_y(0.4 * i as f32)
                        * Mat4::from_scale(Vec3::splat(s * (1.0 + 0.25 * (1.0 - s))));
                    r.draw_shadow(mesh, model, FLOOR_Y);
                    r.draw_mesh(mesh, model, WHITE, 0.4, 0.15);
                }
            }
        }

        // The residents
        let caught_by = if caught { self.sim.caught_by } else { None };
        for (idx, w) in self.sim.watchers.iter().enumerate() {
            let alarmed = caught_by == Some(idx);
            match w.spec.kind {
                WatcherKind::Dog => self.draw_dog(w, alarmed),
                WatcherKind::Cat => self.draw_cat(w, alarmed),
                WatcherKind::Kid => {
                    let (model, _) = self.kid_pose(w);
                    let hop = if alarmed { 0.12 * (t * 16.0).sin().abs() } else { 0.0 };
                    r.draw_mesh(&m.kid, Mat4::from_translation(Vec3::Y * hop) * model, WHITE, 0.2, 0.12);
                }
            }
        }

        // Santa: flushes red when someone has started to notice him.
        let notice = (self.sim.exposure / crate::sim::GRACE).clamp(0.0, 1.0).max(flash);
        self.draw_santa(notice);

        // Confetti, soot, bell sparkles
        for p in &self.sparks {
            let frac = (p.ttl / p.max_ttl).clamp(0.0, 1.0);
            let s = p.scale * (0.3 + 0.7 * frac);
            let rot = Quat::from_euler(glam::EulerRot::YXZ, t * 7.0 + p.spin_phase, t * 5.0 + p.spin_phase, 0.0);
            let model = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, p.pos);
            r.draw_mesh(&m.spark, model, p.color, 0.1, 0.8);
        }

        // --- Translucent layer: watched floor, gazes, light ---
        let strip_y = FLOOR_Y + 0.012;
        for w in &self.sim.watchers {
            let (z0, z1) = w.spec.zone;
            let strip = Mat4::from_translation(Vec3::new((z0 + z1) * 0.5, strip_y, 0.0))
                * Mat4::from_scale(Vec3::new(z1 - z0, 0.012, LANE_HALF * 2.0));
            if w.spec.kind == WatcherKind::Kid {
                r.draw_translucent(&m.unit_box, strip, [1.0, 0.92, 0.55], 1.0, 0.05);
                continue;
            }
            let pulse = 0.5 + 0.5 * (t * 14.0).sin();
            let (tint, alpha) = match w.state {
                Gaze::Asleep => {
                    let c = if w.spec.kind == WatcherKind::Dog {
                        [0.45, 0.65, 1.0]
                    } else {
                        [0.78, 0.55, 1.0]
                    };
                    (c, 0.10)
                }
                Gaze::Stirring => ([1.0, 0.72, 0.15], 0.30 + 0.25 * pulse),
                Gaze::Alert => ([1.0, 0.16, 0.14], 0.50 + 0.08 * pulse),
            };
            r.draw_translucent(&m.unit_box, strip, tint, 1.0, alpha);
            if w.state != Gaze::Asleep {
                // A wedge of attention from the creature's eyes down onto its stretch of floor.
                let apex = self.watcher_head(w);
                let base = Vec3::new((z0 + z1) * 0.5, strip_y, 0.0);
                let model = Mat4::from_cols(
                    Vec4::new((z1 - z0) * 0.5, 0.0, 0.0, 0.0),
                    (apex - base).extend(0.0),
                    Vec4::new(0.0, 0.0, LANE_HALF, 0.0),
                    apex.extend(1.0),
                );
                let a = if w.state == Gaze::Alert {
                    0.10
                } else {
                    0.03 + 0.03 * pulse
                };
                r.draw_translucent(&m.pyramid, model, tint, 1.0, a);
            }
        }
        for (idx, w) in self.sim.watchers.iter().enumerate() {
            if w.spec.kind != WatcherKind::Kid {
                continue;
            }
            let (_, torch) = self.kid_pose(w);
            let hot = caught_by == Some(idx) || (w.sees(santa_x) && self.sim.is_moving());
            let tint = if hot {
                [1.0, 0.3, 0.22]
            } else if w.investigate > 0.0 {
                [1.0, 0.62, 0.2]
            } else {
                [1.0, 0.93, 0.62]
            };
            // A fading smear behind the pool of light shows which way it is travelling.
            for i in 1..=3 {
                let back = -w.beam_v * 0.11 * i as f32;
                if back.abs() > 0.05 {
                    let trail = Mat4::from_translation(Vec3::new(w.beam_x + back, strip_y + 0.006, 0.0))
                        * Mat4::from_scale(Vec3::new(w.spec.beam_half, 1.0, LANE_HALF * 1.08));
                    r.draw_translucent(&m.disc, trail, tint, 1.0, 0.30 - 0.07 * i as f32);
                }
            }
            let base = Vec3::new(w.beam_x, strip_y + 0.01, 0.0);
            let spot =
                Mat4::from_translation(base) * Mat4::from_scale(Vec3::new(w.spec.beam_half, 1.0, LANE_HALF * 1.08));
            r.draw_translucent(&m.disc, spot, tint, 1.0, 0.34);
            let cone = Mat4::from_cols(
                Vec4::new(w.spec.beam_half, 0.0, 0.0, 0.0),
                (torch - base).extend(0.0),
                Vec4::new(0.0, 0.0, LANE_HALF * 1.08, 0.0),
                torch.extend(1.0),
            );
            r.draw_translucent(&m.cone, cone, tint, 1.0, 0.11);
        }
        // Statue ring: the unmistakable "he is frozen" cue, right at his feet.
        if self.pose_blend > 0.05 && matches!(self.sim.mode, Mode::Frozen) && !self.sim.is_moving() {
            let s = 0.62 + 0.04 * (t * 3.0).sin();
            let model = Mat4::from_translation(Vec3::new(santa_x, strip_y + 0.04, 0.0))
                * Mat4::from_scale(Vec3::new(s, 1.0, s * 0.8));
            let w = self.sim.wobble();
            let tint = [0.55 + 0.6 * w, 0.85 - 0.3 * w, 1.2 - 0.9 * w];
            r.draw_translucent(&m.ring, model, tint, 1.0, 0.85 * self.pose_blend);
        }
        // Bell warning: a gold bell swings over the sack once a stop would jingle.
        if self.sim.jingle_risk() {
            let swing = (t * 16.0).sin() * 0.25;
            // Hung on the sack itself (camera side) so it reads as "the bells are about to go".
            for (dx, dy) in [(-0.55, 0.62), (-0.2, 0.5)] {
                let model = Mat4::from_translation(Vec3::new(santa_x + dx + swing * 0.2, dy + swing.abs() * 0.3, 0.46))
                    * Mat4::from_scale(Vec3::splat(1.5 + 0.5 * (t * 16.0).cos().abs()));
                r.draw_mesh(&m.bulb, model, [1.4, 1.0, 0.2], 0.0, 1.0);
            }
        }
        for ring in &self.rings {
            let u = (ring.age / 0.6).min(1.0);
            let s = ring.radius * (1.0 - (1.0 - u) * (1.0 - u));
            let model = Mat4::from_translation(Vec3::new(ring.x, strip_y + 0.03, 0.0))
                * Mat4::from_scale(Vec3::new(s, 1.0, s * 0.45));
            r.draw_translucent(&m.ring, model, [1.0, 0.86, 0.4], 1.0, 0.55 * (1.0 - ring.age / 0.8));
        }

        // --- Signs over heads: Zzz, ?, ! ---
        for (idx, w) in self.sim.watchers.iter().enumerate() {
            let head = self.watcher_head(w);
            if w.spec.kind == WatcherKind::Kid {
                if caught_by == Some(idx) {
                    self.draw_glyph(&m.glyph_bang, head + Vec3::Y * 0.55, 1.3, 0.0, [1.3, 0.25, 0.2]);
                } else if w.investigate > 0.0 {
                    self.draw_glyph(&m.glyph_q, head + Vec3::Y * 0.5, 1.0, 0.0, [1.2, 0.85, 0.2]);
                }
                continue;
            }
            let above = head + Vec3::new(0.0, 0.55, 0.0);
            match w.state {
                Gaze::Asleep if w.peeking => {}
                Gaze::Asleep => {
                    for i in 0..3 {
                        let u = (t * 0.45 + i as f32 / 3.0 + w.spec.x * 0.37).fract();
                        let pos = above + Vec3::new(0.25 + u * 0.5, u * 0.9, 0.0);
                        let fade = (1.0 - u) * smooth(u * 5.0);
                        self.draw_glyph(
                            &m.glyph_z,
                            pos,
                            (0.5 + 0.55 * u) * fade.max(0.01),
                            0.2 * (t * 1.3 + i as f32).sin(),
                            [0.55, 0.72, 1.1],
                        );
                    }
                }
                Gaze::Stirring => {
                    let pop = 1.1 + 0.25 * (t * 14.0).sin();
                    self.draw_glyph(
                        &m.glyph_q,
                        above + Vec3::Y * 0.1,
                        pop,
                        0.12 * (t * 20.0).sin(),
                        [1.3, 0.85, 0.15],
                    );
                }
                Gaze::Alert => {
                    let pop = 1.3 + 0.5 * (1.0 - smooth(w.state_age / 0.2));
                    self.draw_glyph(&m.glyph_bang, above + Vec3::Y * 0.15, pop, 0.0, [1.35, 0.22, 0.18]);
                }
            }
        }

        vp.projector(view_proj)
    }
}

pub fn run() -> Result<(), String> {
    let app = App::build(AppState::new)?;
    let page = app.page.clone();
    let now_ms = move || page.now_ms();

    app.on_canvas("pointerdown", {
        let now_ms = now_ms.clone();
        move |s, ev: PointerEvent| {
            ev.prevent_default();
            if ev.button() == 0 {
                s.pointer_down(ev.pointer_id(), now_ms());
            }
        }
    })?;
    for name in ["pointerup", "pointercancel"] {
        let now_ms = now_ms.clone();
        app.on_window(name, move |s, ev: PointerEvent| s.pointer_up(ev.pointer_id(), now_ms()))?;
    }
    app.no_context_menu()?;
    app.on_window("keydown", {
        let now_ms = now_ms.clone();
        move |s, ev: KeyboardEvent| s.on_key_down(&ev, now_ms())
    })?;
    app.on_window("keyup", move |s, ev: KeyboardEvent| s.on_key_up(&ev, now_ms()))?;

    app.on_click("btn-alley", AppState::cycle_level)?;
    app.on_click("btn-reset", AppState::restart)?;
    app.on_click("btn-mute", AppState::toggle_mute)?;

    app.run(AppState::frame)
}
