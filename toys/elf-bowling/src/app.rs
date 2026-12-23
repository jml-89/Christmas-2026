use std::cell::RefCell;
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::controls::{FourTapMeter, TapResult, TapStage};
use crate::levels::{AlleyId, HazardKind};
use crate::personality::{BubbleTone, ChatterDirector, profile_for};
use crate::rules::{RollOutcome, Scoreboard};
use crate::scene::{self, LEFT_SHOULDER, RIGHT_SHOULDER};
use crate::sim::{BALL_START_Z, BowlingSim, Phase, SimEvent};

struct SnowParticle {
    pos: Vec3,
    fall_speed: f32,
    drift_phase: f32,
}

struct FxParticle {
    pos: Vec3,
    vel: Vec3,
    color: [f32; 3],
    scale: f32,
    ttl: f32,
    max_ttl: f32,
    gravity: f32,
    spin_phase: f32,
}

struct GpuAlleyBundle {
    world: GpuMesh,
    lights: GpuMesh,
    aurora: GpuMesh,
    ball: GpuMesh,
}

struct GpuElfArchetype {
    body: GpuMesh,
    left_arm: GpuMesh,
    right_arm: GpuMesh,
}

struct GpuHazardMeshes {
    peppermint_bumper: GpuMesh,
    crystal_bumper: GpuMesh,
    moving_gift: GpuMesh,
    turbo_boost: GpuMesh,
    center_ramp: GpuMesh,
    side_ramp: GpuMesh,
}

struct GpuAimGuides {
    dash_outer: GpuMesh,
    dash_inner: GpuMesh,
    bead_outer: GpuMesh,
    bead_inner: GpuMesh,
    target_outer: GpuMesh,
    target_inner: GpuMesh,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ElfMood {
    Idle,
    Panic,
    Taunt,
}

struct HudRefs {
    pins: Option<HtmlElement>,
    status: Option<HtmlElement>,
    scoreboard: Option<HtmlElement>,
    bubbles: Option<HtmlElement>,
    alley_btn: Option<HtmlElement>,
    meter: Option<HtmlElement>,
    meter_track: Option<HtmlElement>,
    meter_needle: Option<HtmlElement>,
    meter_left: Option<HtmlElement>,
    meter_center: Option<HtmlElement>,
    meter_right: Option<HtmlElement>,
    steps: [Option<HtmlElement>; 4],
    mute_btn: Option<HtmlElement>,
}

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    hud: HudRefs,
    renderer: Renderer,
    audio: SynthAudio,

    // GPU meshes (all 6 alleys, hazards & launch ramps pre-uploaded for instant zero-hitch switching)
    alley_bundles: [GpuAlleyBundle; 6],
    elf_archetypes: [GpuElfArchetype; 5],
    hazard_meshes: GpuHazardMeshes,
    aim_guides: GpuAimGuides,
    snow_mesh: GpuMesh,
    spark_mesh: GpuMesh,

    // Game & level state
    alley: AlleyId,
    best_scores: [Option<u16>; 6],
    sim: BowlingSim,
    scoreboard: Scoreboard,
    meter: FourTapMeter,
    chatter: ChatterDirector,
    timestep: FixedTimestep,
    roll_recorded: bool,
    last_outcome: Option<RollOutcome>,
    last_tap_ms: f64,

    // Camera, particles & juice
    cam_pos: Vec3,
    cam_target: Vec3,
    cam_shake: f32,
    hitstop_timer: f32,
    hitstop_used_this_roll: bool,
    trail_timer: f32,
    snow: Vec<SnowParticle>,
    fx: Vec<FxParticle>,
    fx_rng: Rng,
    last_time_ms: Option<f64>,
    last_hud_pins: String,
    last_hud_status: String,
    last_scoreboard_html: String,
    last_bubbles_html: String,
    last_meter_stage: Option<TapStage>,
    last_meter_visible: Option<bool>,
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
            scoreboard: get_el("hud-scoreboard"),
            bubbles: get_el("hud-bubbles"),
            alley_btn: get_el("btn-alley"),
            meter: get_el("hud-meter"),
            meter_track: get_el("meter-track"),
            meter_needle: get_el("meter-needle"),
            meter_left: get_el("meter-left"),
            meter_center: get_el("meter-center"),
            meter_right: get_el("meter-right"),
            steps: [
                get_el("step-0"),
                get_el("step-1"),
                get_el("step-2"),
                get_el("step-3"),
            ],
            mute_btn: get_el("btn-mute"),
        };

        let renderer = Renderer::from_canvas(&canvas)?;

        let upload_alley = |id: AlleyId| -> Result<GpuAlleyBundle, String> {
            let s = scene::build_alley_scene(id);
            Ok(GpuAlleyBundle {
                world: renderer.upload_mesh(&s.world)?,
                lights: renderer.upload_mesh(&s.lights)?,
                aurora: renderer.upload_mesh(&s.aurora)?,
                ball: renderer.upload_mesh(&s.ball)?,
            })
        };
        let alley_bundles = [
            upload_alley(AlleyId::PineLodge)?,
            upload_alley(AlleyId::GlacierCavern)?,
            upload_alley(AlleyId::SantasWorkshop)?,
            upload_alley(AlleyId::CandyRamps)?,
            upload_alley(AlleyId::AlpineMoguls)?,
            upload_alley(AlleyId::SkiJump)?,
        ];

        let upload_elf = |arch: u8| -> Result<GpuElfArchetype, String> {
            let e = scene::build_elf_archetype(arch);
            Ok(GpuElfArchetype {
                body: renderer.upload_mesh(&e.body)?,
                left_arm: renderer.upload_mesh(&e.left_arm)?,
                right_arm: renderer.upload_mesh(&e.right_arm)?,
            })
        };
        let elf_archetypes = [
            upload_elf(0)?,
            upload_elf(1)?,
            upload_elf(2)?,
            upload_elf(3)?,
            upload_elf(4)?,
        ];

        let hazard_meshes = GpuHazardMeshes {
            peppermint_bumper: renderer.upload_mesh(&scene::build_peppermint_bumper())?,
            crystal_bumper: renderer.upload_mesh(&scene::build_crystal_bumper())?,
            moving_gift: renderer.upload_mesh(&scene::build_moving_gift_blocker())?,
            turbo_boost: renderer.upload_mesh(&scene::build_turbo_boost_pad())?,
            center_ramp: renderer.upload_mesh(&scene::build_candy_ramp_mesh(0.50, 1.60, 0.30))?,
            side_ramp: renderer.upload_mesh(&scene::build_candy_ramp_mesh(0.32, 1.20, 0.22))?,
        };

        let guide_data = scene::build_aim_guide_meshes();
        let aim_guides = GpuAimGuides {
            dash_outer: renderer.upload_mesh(&guide_data.dash_outer)?,
            dash_inner: renderer.upload_mesh(&guide_data.dash_inner)?,
            bead_outer: renderer.upload_mesh(&guide_data.bead_outer)?,
            bead_inner: renderer.upload_mesh(&guide_data.bead_inner)?,
            target_outer: renderer.upload_mesh(&guide_data.target_outer)?,
            target_inner: renderer.upload_mesh(&guide_data.target_inner)?,
        };
        let snow_mesh = renderer.upload_mesh(&scene::build_snowflake())?;
        let spark_mesh = renderer.upload_mesh(&scene::build_spark_particle())?;

        let mut snow_rng = Rng::new(2026_1225);
        let mut snow = Vec::with_capacity(130);
        for _ in 0..130 {
            snow.push(SnowParticle {
                pos: Vec3::new(
                    snow_rng.range_f32(-9.5, 9.5),
                    snow_rng.range_f32(-3.8, 8.6),
                    snow_rng.range_f32(-34.0, 3.5),
                ),
                fall_speed: snow_rng.range_f32(0.55, 1.35),
                drift_phase: snow_rng.range_f32(0.0, std::f32::consts::TAU),
            });
        }

        let best_scores = [
            load_best_score(&window, AlleyId::PineLodge),
            load_best_score(&window, AlleyId::GlacierCavern),
            load_best_score(&window, AlleyId::SantasWorkshop),
            load_best_score(&window, AlleyId::CandyRamps),
            load_best_score(&window, AlleyId::AlpineMoguls),
            load_best_score(&window, AlleyId::SkiJump),
        ];

        let initial_alley = AlleyId::PineLodge;
        let mut sim = BowlingSim::new(2026);
        sim.set_alley(initial_alley);

        let mut state = Self {
            window,
            canvas,
            hud,
            renderer,
            audio: SynthAudio::new(),
            alley_bundles,
            elf_archetypes,
            hazard_meshes,
            aim_guides,
            snow_mesh,
            spark_mesh,
            alley: initial_alley,
            best_scores,
            sim,
            scoreboard: Scoreboard::new(),
            meter: FourTapMeter::new(),
            chatter: ChatterDirector::new(1225),
            timestep: FixedTimestep::new(1.0 / 120.0),
            roll_recorded: false,
            last_outcome: None,
            last_tap_ms: -1000.0,
            cam_pos: Vec3::new(0.0, 2.38, 5.55),
            cam_target: Vec3::new(0.0, 0.22, -6.2),
            cam_shake: 0.0,
            hitstop_timer: 0.0,
            hitstop_used_this_roll: false,
            trail_timer: 0.0,
            snow,
            fx: Vec::with_capacity(140),
            fx_rng: Rng::new(2026_777),
            last_time_ms: None,
            last_hud_pins: String::new(),
            last_hud_status: String::new(),
            last_scoreboard_html: String::new(),
            last_bubbles_html: String::new(),
            last_meter_stage: None,
            last_meter_visible: None,
        };
        state.sync_alley_button();
        state.sync_scoreboard_dom();
        Ok(state)
    }

    fn select_alley(&mut self, alley: AlleyId) {
        self.alley = alley;
        self.sim.set_alley(alley);
        self.sync_alley_button();
        self.new_game();
    }

    fn cycle_alley(&mut self) {
        self.select_alley(self.alley.next());
    }

    fn sync_alley_button(&self) {
        if let Some(btn) = &self.hud.alley_btn {
            btn.set_text_content(Some(&format!("Alley: {} ▸", self.alley.name())));
            let _ = btn.set_attribute(
                "title",
                &format!(
                    "{} — Click or press 1-6 to switch alley",
                    self.alley.subtitle()
                ),
            );
        }
    }

    fn new_game(&mut self) {
        self.scoreboard.reset();
        self.sim.reset_rack();
        self.meter.reset();
        self.chatter.clear();
        self.fx.clear();
        self.roll_recorded = false;
        self.last_outcome = None;
        self.cam_shake = 0.0;
        self.hitstop_timer = 0.0;
        self.hitstop_used_this_roll = false;
        self.audio.set_roll_rumble(0.0, false);
        self.sync_scoreboard_dom();
    }

    fn toggle_mute(&mut self) {
        let muted = self.audio.toggle_mute();
        if let Some(btn) = &self.hud.mute_btn {
            btn.set_text_content(Some(if muted { "SFX: OFF" } else { "SFX: ON" }));
        }
    }

    fn handle_primary_tap(&mut self, now_ms: f64) {
        if now_ms - self.last_tap_ms < 85.0 {
            return;
        }
        self.last_tap_ms = now_ms;
        self.audio.unlock();

        match self.sim.phase {
            Phase::Aiming => match self.meter.tap() {
                TapResult::Locked { stage } => {
                    self.audio.play_meter_lock(stage as u8);
                }
                TapResult::Launch(cmd) => {
                    self.audio.play_meter_lock(3);
                    self.roll_recorded = false;
                    self.last_outcome = None;
                    self.hitstop_used_this_roll = false;
                    self.chatter.reset_for_new_roll();
                    self.sim.launch(cmd);
                }
            },
            Phase::Rolling => {}
            Phase::Result => {
                if self.scoreboard.is_game_over() {
                    self.new_game();
                } else {
                    let full_rack = self
                        .last_outcome
                        .map(|o| o.needs_full_rack)
                        .unwrap_or(true);
                    self.sim.prepare_next_roll(full_rack);
                    self.meter.reset();
                    self.chatter.clear();
                    self.roll_recorded = false;
                    self.last_outcome = None;
                    self.audio.play_meter_lock(0);
                }
            }
        }
    }

    fn on_pointer_down(&mut self, ev: &PointerEvent, now_ms: f64) {
        if ev.button() == 2 {
            if self.sim.phase == Phase::Aiming {
                self.meter.step_back();
            }
            return;
        }
        self.handle_primary_tap(now_ms);
    }

    fn on_key_down(&mut self, ev: &KeyboardEvent, now_ms: f64) {
        if ev.repeat() {
            return;
        }
        match ev.key().as_str() {
            " " | "Enter" => {
                ev.prevent_default();
                self.handle_primary_tap(now_ms);
            }
            "Escape" | "Backspace" => {
                if self.sim.phase == Phase::Aiming {
                    self.meter.step_back();
                }
            }
            "1" => self.select_alley(AlleyId::PineLodge),
            "2" => self.select_alley(AlleyId::GlacierCavern),
            "3" => self.select_alley(AlleyId::SantasWorkshop),
            "4" => self.select_alley(AlleyId::CandyRamps),
            "5" => self.select_alley(AlleyId::AlpineMoguls),
            "6" => self.select_alley(AlleyId::SkiJump),
            "r" | "R" => self.new_game(),
            "m" | "M" => self.toggle_mute(),
            _ => {}
        }
    }

    fn spawn_impact_sparks(&mut self, origin: Vec3, count: usize, intensity: f32) {
        let palette = [
            [1.0, 0.88, 0.35],
            [1.0, 0.98, 0.92],
            [0.98, 0.32, 0.35],
            [0.45, 0.94, 1.0],
        ];
        for i in 0..count {
            if self.fx.len() >= 180 {
                self.fx.remove(0);
            }
            let ang = self.fx_rng.range_f32(0.0, std::f32::consts::TAU);
            let spd = self.fx_rng.range_f32(1.4, 3.8) * (0.6 + intensity * 0.6);
            let vy = self.fx_rng.range_f32(1.8, 4.6);
            self.fx.push(FxParticle {
                pos: origin + Vec3::new(0.0, 0.22, 0.0),
                vel: Vec3::new(ang.cos() * spd, vy, ang.sin() * spd),
                color: palette[i % palette.len()],
                scale: self.fx_rng.range_f32(0.55, 1.15),
                ttl: self.fx_rng.range_f32(0.45, 0.85),
                max_ttl: 0.85,
                gravity: 9.5,
                spin_phase: self.fx_rng.range_f32(0.0, std::f32::consts::TAU),
            });
        }
    }

    fn spawn_celebration_confetti(&mut self, count: usize) {
        let palette = [
            [1.0, 0.22, 0.28],
            [1.0, 0.82, 0.22],
            [0.20, 0.92, 0.54],
            [0.42, 0.86, 1.0],
            [0.98, 0.98, 1.0],
        ];
        let head_z = self.sim.layout.head_pin_z;
        let deck_x = self.sim.layout.pin_deck_x();
        let deck_y = self.sim.layout.deck_y();
        for i in 0..count {
            if self.fx.len() >= 220 {
                self.fx.remove(0);
            }
            let x = deck_x + self.fx_rng.range_f32(-1.45, 1.45);
            let z = self.fx_rng.range_f32(head_z - 1.7, head_z + 0.3);
            let vx = self.fx_rng.range_f32(-1.8, 1.8);
            let vy = self.fx_rng.range_f32(3.2, 6.2);
            let vz = self.fx_rng.range_f32(-1.6, 2.0);
            let life = self.fx_rng.range_f32(1.4, 2.3);
            self.fx.push(FxParticle {
                pos: Vec3::new(x, deck_y + 1.65, z),
                vel: Vec3::new(vx, vy, vz),
                color: palette[i % palette.len()],
                scale: self.fx_rng.range_f32(0.85, 1.55),
                ttl: life,
                max_ttl: life,
                gravity: 4.8,
                spin_phase: self.fx_rng.range_f32(0.0, std::f32::consts::TAU),
            });
        }
    }

    fn standing_elf_ids(&self) -> Vec<usize> {
        self.sim
            .elves
            .iter()
            .filter(|e| !e.removed && !e.knocked)
            .map(|e| e.id)
            .collect()
    }

    fn frame(&mut self, now_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);

        let sim_dt = if self.hitstop_timer > 0.0 {
            self.hitstop_timer = (self.hitstop_timer - raw_dt).max(0.0);
            raw_dt * 0.42
        } else {
            raw_dt
        };

        if self.sim.phase == Phase::Aiming {
            self.meter.advance(raw_dt);
            self.sim.set_start_x(self.meter.current_x());
        }

        let prev_phase = self.sim.phase;
        let sim = &mut self.sim;
        self.timestep.advance(sim_dt, |dt| sim.step(dt));

        self.chatter.tick(raw_dt);
        let standing_ids = self.standing_elf_ids();
        let panic_z = self.sim.layout.head_pin_z
            + if self.sim.layout.is_ski_jump() { 9.5 } else { 6.5 };
        match self.sim.phase {
            Phase::Aiming => {
                self.chatter.maybe_idle_quip(&standing_ids);
            }
            Phase::Rolling => {
                if !self.sim.ball.in_gutter
                    && self.sim.ball.pos.z < panic_z
                    && self.sim.impacts == 0
                {
                    if let Some(elf_id) = self.chatter.trigger_panic(&standing_ids) {
                        self.audio.play_elf_panic(profile_for(elf_id).voice_pitch);
                    }
                }
            }
            Phase::Result => {}
        }

        let events = self.sim.drain_events();
        for ev in events {
            match ev {
                SimEvent::BallLanded { intensity } => {
                    self.audio.play_wood_thump(intensity);
                }
                SimEvent::BallElfHit { intensity, elf_id } => {
                    let pitch = profile_for(elf_id).voice_pitch;
                    self.audio.play_pin_hit(intensity, pitch, true);
                    let hit_pos = self.sim.elves[elf_id].com;
                    self.spawn_impact_sparks(hit_pos, 8, intensity);
                    self.chatter.trigger_hit_yelp(elf_id);
                    self.cam_shake = (self.cam_shake + intensity * 0.09).min(0.14);
                    if !self.hitstop_used_this_roll && intensity > 0.68 {
                        self.hitstop_used_this_roll = true;
                        self.hitstop_timer = 0.16;
                    }
                }
                SimEvent::ElfElfHit { intensity } => {
                    let jitter = (self.sim.elapsed * 19.0).sin();
                    self.audio.play_pin_hit(intensity * 0.85, jitter, false);
                }
                SimEvent::KickbackHit { intensity } => {
                    self.audio.play_pin_hit(intensity * 0.72, -0.65, false);
                }
                SimEvent::BumperHit { intensity, pos } => {
                    self.audio.play_bumper_boing(intensity);
                    self.spawn_impact_sparks(pos, 10, intensity);
                    self.cam_shake = (self.cam_shake + intensity * 0.06).min(0.10);
                }
                SimEvent::BoostPad { pos } => {
                    self.audio.play_boost_whoosh();
                    self.spawn_impact_sparks(pos, 12, 0.9);
                }
                SimEvent::RampLaunch { pos } => {
                    self.audio.play_ramp_launch();
                    self.spawn_impact_sparks(pos, 14, 0.95);
                }
                SimEvent::GutterEntered => {
                    self.audio.play_fanfare(FanfareKind::Gutter);
                    if let Some(elf_id) = self.chatter.trigger_gutter_taunt(&standing_ids) {
                        self.audio.play_elf_giggle(profile_for(elf_id).voice_pitch);
                    }
                }
            }
        }

        let rolling_on_wood = self.sim.phase == Phase::Rolling
            && self.sim.ball.grounded
            && !self.sim.ball.in_gutter
            && self.sim.ball.pos.z > self.sim.layout.deck_end_z;
        let speed_norm = (self.sim.ball.vel.length() / 14.5).clamp(0.0, 1.0);
        self.audio.set_roll_rumble(speed_norm, rolling_on_wood);

        // Emit frosty snow/spark trail during dry backend, mogul carving, or big Ski Jump flight!
        let emit_trail = (rolling_on_wood && self.sim.ball.pos.z < self.sim.oil.oil_end_z + 0.8)
            || (self.sim.phase == Phase::Rolling
                && self.sim.layout.is_ski_jump()
                && !self.sim.ball.grounded
                && self.sim.ball.pos.z < -9.2
                && self.sim.ball.pos.z > self.sim.layout.deck_end_z);
        if emit_trail {
            self.trail_timer += raw_dt;
            if self.trail_timer >= 0.028 {
                self.trail_timer = 0.0;
                let trail_col = self.alley.visuals().trail_color;
                if self.fx.len() < 190 {
                    self.fx.push(FxParticle {
                        pos: self.sim.ball.pos
                            + Vec3::new(self.fx_rng.range_f32(-0.07, 0.07), -0.08, 0.12),
                        vel: Vec3::new(
                            self.fx_rng.range_f32(-0.35, 0.35),
                            self.fx_rng.range_f32(0.25, 0.85),
                            self.fx_rng.range_f32(0.2, 0.8),
                        ),
                        color: trail_col,
                        scale: self.fx_rng.range_f32(0.38, 0.72),
                        ttl: 0.42,
                        max_ttl: 0.42,
                        gravity: 1.4,
                        spin_phase: self.fx_rng.range_f32(0.0, std::f32::consts::TAU),
                    });
                }
            }
        }

        if prev_phase == Phase::Rolling && self.sim.phase == Phase::Result && !self.roll_recorded {
            let knocked = self.sim.knocked_this_roll();
            let outcome = self.scoreboard.record_roll(knocked);
            self.last_outcome = Some(outcome);
            self.roll_recorded = true;
            self.sync_scoreboard_dom();

            if outcome.game_over {
                let final_score = self.scoreboard.current_total();
                let idx = self.alley as usize;
                let is_new_best = self.best_scores[idx]
                    .map(|b| final_score > b)
                    .unwrap_or(true);
                if is_new_best {
                    self.best_scores[idx] = Some(final_score);
                    save_best_score(&self.window, self.alley, final_score);
                }
                self.audio.play_fanfare(FanfareKind::GameOver);
                self.spawn_celebration_confetti(44);
            } else if outcome.is_strike {
                self.audio.play_fanfare(FanfareKind::Strike);
                self.spawn_celebration_confetti(48);
            } else if outcome.is_spare {
                self.audio.play_fanfare(FanfareKind::Spare);
                self.spawn_celebration_confetti(28);
            } else if outcome.is_gutter && !self.sim.ball.in_gutter {
                self.audio.play_fanfare(FanfareKind::Gutter);
                if let Some(elf_id) = self.chatter.trigger_gutter_taunt(&standing_ids) {
                    self.audio.play_elf_giggle(profile_for(elf_id).voice_pitch);
                }
            }
        }

        let t = self.sim.elapsed;
        let snow_floor = self.sim.layout.yonder_floor_y() + 0.05;
        for flake in &mut self.snow {
            flake.pos.y -= flake.fall_speed * raw_dt;
            flake.pos.x += (t * 0.9 + flake.drift_phase).sin() * 0.35 * raw_dt;
            if flake.pos.y < snow_floor {
                flake.pos.y = 8.4;
            }
        }
        let fx_floor = self.sim.layout.deck_y().min(0.0) + 0.04;
        for p in &mut self.fx {
            p.ttl -= raw_dt;
            p.vel.y -= p.gravity * raw_dt;
            p.pos += p.vel * raw_dt;
            if p.pos.y < fx_floor {
                p.pos.y = fx_floor;
                p.vel.y = -p.vel.y * 0.35;
                p.vel.x *= 0.7;
                p.vel.z *= 0.7;
            }
        }
        self.fx.retain(|p| p.ttl > 0.0);

        self.cam_shake = (self.cam_shake - raw_dt * 0.55).max(0.0);

        // Adaptive follow camera across all 6 alleys:
        // - Glacier Curve: elevated pan showing the full single leftward sweep
        // - Alpine Moguls: alpine slope overlook following the ball down the mountainside
        // - North Pole Ski Jump: top-of-the-tower vista -> Olympic 3/4 side-broadcast flight angle over the chasm!
        let layout = self.sim.layout;
        let deck_x = layout.pin_deck_x();
        let deck_y = layout.deck_y();
        let is_curved = layout.is_curved();
        let is_ski_jump = layout.is_ski_jump();
        let is_sloped = layout.is_sloped();
        let has_ramps = !self.sim.ramps.is_empty();
        let (desired_pos, desired_target) = match self.sim.phase {
            Phase::Aiming => {
                if is_ski_jump {
                    (
                        Vec3::new(self.sim.start_x * 0.30, 3.15, 5.95),
                        Vec3::new(self.sim.start_x * 0.16, -1.65, -13.5),
                    )
                } else if is_sloped {
                    (
                        Vec3::new(self.sim.start_x * 0.32, 2.95, 5.90),
                        Vec3::new(self.sim.start_x * 0.18, -0.88, -10.5),
                    )
                } else {
                    let aim_y = if is_curved {
                        2.72
                    } else if has_ramps {
                        2.58
                    } else {
                        2.38
                    };
                    let aim_z = if is_curved {
                        5.82
                    } else if has_ramps {
                        5.68
                    } else {
                        5.55
                    };
                    let look_z = layout.head_pin_z * 0.54;
                    let look_x = deck_x * 0.42 + self.sim.start_x * 0.18;
                    (
                        Vec3::new(self.sim.start_x * 0.32 + deck_x * 0.14, aim_y, aim_z),
                        Vec3::new(look_x, 0.22, look_z),
                    )
                }
            }
            Phase::Rolling => {
                let bz = self.sim.ball.pos.z;
                let by = self.sim.ball.pos.y;
                if is_ski_jump {
                    let over_chasm = layout.base_y(bz).is_none();
                    let side_sweep = if over_chasm { 2.25 } else { 0.0 };
                    let follow_z = (bz + if over_chasm { 5.2 } else { 4.1 })
                        .clamp(layout.head_pin_z + 4.8, BALL_START_Z + 4.2);
                    let follow_y = (by + 2.35).max(deck_y + 2.15);
                    (
                        Vec3::new(self.sim.ball.pos.x * 0.55 + side_sweep, follow_y, follow_z),
                        Vec3::new(
                            self.sim.ball.pos.x * 0.45,
                            by.max(deck_y + 0.35),
                            (bz - 4.2).max(layout.head_pin_z - 2.6),
                        ),
                    )
                } else if is_sloped {
                    let follow_z = (bz + 3.9).clamp(layout.head_pin_z + 4.6, BALL_START_Z + 4.2);
                    let follow_y = (by + 2.30).max(deck_y + 2.10);
                    (
                        Vec3::new(self.sim.ball.pos.x * 0.58, follow_y, follow_z),
                        Vec3::new(
                            self.sim.ball.pos.x * 0.40,
                            (by - 0.35).max(deck_y + 0.35),
                            (bz - 4.8).max(layout.head_pin_z - 2.8),
                        ),
                    )
                } else {
                    let lane_len = (BALL_START_Z - layout.head_pin_z).max(8.0);
                    let follow_z = (bz + 3.7).clamp(layout.head_pin_z + 4.5, BALL_START_Z + 4.0);
                    let follow_x = self.sim.ball.pos.x * 0.62;
                    let air_lift = (by - 0.165).max(0.0) * 0.45;
                    let follow_y =
                        2.25 + ((BALL_START_Z - bz) / lane_len).clamp(0.0, 1.0) * 0.45 + air_lift;
                    (
                        Vec3::new(follow_x, follow_y, follow_z),
                        Vec3::new(
                            self.sim.ball.pos.x * 0.45 + deck_x * 0.20,
                            0.42 + air_lift * 0.5,
                            (bz - 4.4).max(layout.head_pin_z - 3.0),
                        ),
                    )
                }
            }
            Phase::Result => (
                Vec3::new(
                    deck_x + 0.70 * (t * 0.45).sin(),
                    deck_y + 2.48,
                    layout.head_pin_z + 4.8,
                ),
                Vec3::new(deck_x, deck_y + 0.38, layout.head_pin_z - 2.2),
            ),
        };
        let cam_lerp = (1.0 - (-5.4 * raw_dt).exp()).clamp(0.0, 1.0);
        self.cam_pos = self.cam_pos.lerp(desired_pos, cam_lerp);
        self.cam_target = self.cam_target.lerp(desired_target, cam_lerp);

        self.sync_hud();
        let view_proj = self.render();
        self.sync_speech_bubbles(view_proj);
    }

    fn sync_scoreboard_dom(&mut self) {
        let frames = self.scoreboard.frames();
        let total = self.scoreboard.current_total();
        let mut html = String::with_capacity(1400);

        for f in &frames {
            let mut classes = String::from("sb-frame");
            if f.number == 10 {
                classes.push_str(" sb-frame-10");
            }
            if f.is_current {
                classes.push_str(" is-current");
            }
            html.push_str(&format!(
                r#"<div class="{classes}"><div class="sb-head">{}</div><div class="sb-rolls">"#,
                f.number
            ));
            for slot in f.slots.iter().take(f.slot_count) {
                let mark_cls = if slot == "X" || slot == "/" {
                    " is-mark"
                } else {
                    ""
                };
                let text = if slot.is_empty() { "&nbsp;" } else { slot.as_str() };
                html.push_str(&format!(r#"<span class="sb-slot{mark_cls}">{text}</span>"#));
            }
            let cum = f
                .cumulative
                .map(|v| v.to_string())
                .unwrap_or_else(|| "&nbsp;".to_string());
            html.push_str(&format!(r#"</div><div class="sb-total">{cum}</div></div>"#));
        }

        html.push_str(&format!(
            r#"<div class="sb-summary"><span class="sb-summary-lbl">TOTAL</span><span class="sb-summary-val">{total}</span></div>"#
        ));

        if html != self.last_scoreboard_html {
            if let Some(el) = &self.hud.scoreboard {
                el.set_inner_html(&html);
            }
            self.last_scoreboard_html = html;
        }
    }

    fn sync_hud(&mut self) {
        let frame = self.scoreboard.current_frame();
        let best = self.best_scores[self.alley as usize];
        let best_str = best
            .map(|b| format!("{b}"))
            .unwrap_or_else(|| "—".to_string());
        let pins_text = if self.scoreboard.is_game_over() {
            format!(
                "Final: {} • Best: {best_str}",
                self.scoreboard.current_total()
            )
        } else {
            format!("Frame {frame}/10 • Best: {best_str}")
        };
        if pins_text != self.last_hud_pins {
            if let Some(el) = &self.hud.pins {
                el.set_text_content(Some(&pins_text));
            }
            self.last_hud_pins = pins_text;
        }

        let meter_visible = self.sim.phase == Phase::Aiming && !self.scoreboard.is_game_over();
        if self.last_meter_visible != Some(meter_visible) {
            if let Some(meter_el) = &self.hud.meter {
                meter_el.set_hidden(!meter_visible);
            }
            self.last_meter_visible = Some(meter_visible);
        }

        if meter_visible {
            let stage = self.meter.stage();
            if self.last_meter_stage != Some(stage) {
                let stage_idx = stage as usize;
                for (i, step_el) in self.hud.steps.iter().enumerate() {
                    if let Some(el) = step_el {
                        let cls = if i < stage_idx {
                            "meter-step is-done"
                        } else if i == stage_idx {
                            "meter-step is-active"
                        } else {
                            "meter-step"
                        };
                        el.set_class_name(cls);
                    }
                }
                if let Some(meter_el) = &self.hud.meter {
                    let stage_cls = match stage {
                        TapStage::Position => "timing-meter stage-pos",
                        TapStage::Direction => "timing-meter stage-dir",
                        TapStage::Spin => "timing-meter stage-spin",
                        TapStage::Power => "timing-meter stage-power",
                    };
                    meter_el.set_class_name(stage_cls);
                }
                if let Some(track) = &self.hud.meter_track {
                    let track_cls = match stage {
                        TapStage::Spin => "meter-track mode-spin",
                        TapStage::Power => "meter-track mode-power",
                        _ => "meter-track",
                    };
                    track.set_class_name(track_cls);
                }
                let (l, c, r) = match stage {
                    TapStage::Position => ("LEFT LANE", "CENTER", "RIGHT LANE"),
                    TapStage::Direction => ("AIM LEFT", "STRAIGHT", "AIM RIGHT"),
                    TapStage::Spin => ("HOOK LEFT", "NO SPIN", "HOOK RIGHT"),
                    TapStage::Power => ("SOFT", "STRONG", "MAX POWER"),
                };
                if let Some(el) = &self.hud.meter_left {
                    el.set_text_content(Some(l));
                }
                if let Some(el) = &self.hud.meter_center {
                    el.set_text_content(Some(c));
                }
                if let Some(el) = &self.hud.meter_right {
                    el.set_text_content(Some(r));
                }
                self.last_meter_stage = Some(stage);
            }

            if let Some(needle) = &self.hud.meter_needle {
                let pct = (self.meter.normalized_needle() * 100.0).clamp(1.0, 99.0);
                let _ = needle.set_attribute("style", &format!("left: {pct:.1}%;"));
            }
        }

        let status_text = match self.sim.phase {
            Phase::Aiming => {
                let cmd = self.meter.preview_command();
                match self.meter.stage() {
                    TapStage::Position => format!(
                        "{} • Tap or Space (1/4) to lock position",
                        self.alley.name()
                    ),
                    TapStage::Direction => {
                        let deg = cmd.aim_angle.to_degrees();
                        let dir_str = if deg.abs() < 0.8 {
                            "STRAIGHT".to_string()
                        } else if deg < 0.0 {
                            format!("{:.0}° LEFT", deg.abs())
                        } else {
                            format!("{:.0}° RIGHT", deg)
                        };
                        format!("AIM: {dir_str} • Tap/Space (2/4) to lock • Esc back")
                    }
                    TapStage::Spin => {
                        let pct = (cmd.spin.abs() * 100.0).round() as u32;
                        let spin_str = if pct < 6 {
                            "NO SPIN".to_string()
                        } else if cmd.spin < 0.0 {
                            format!("{pct}% HOOK LEFT")
                        } else {
                            format!("{pct}% HOOK RIGHT")
                        };
                        format!("SPIN: {spin_str} • Tap/Space (3/4) to lock • Esc back")
                    }
                    TapStage::Power => {
                        let pct = (self.meter.current_power() * 100.0).round() as u32;
                        format!("POWER: {pct}% • Tap or Space (4/4) to LAUNCH!")
                    }
                }
            }
            Phase::Rolling => {
                if self.sim.ball.in_gutter {
                    "Gutter ball! The elves are laughing at you...".to_string()
                } else {
                    "Here it comes!".to_string()
                }
            }
            Phase::Result => match self.last_outcome {
                Some(o) if o.game_over => format!(
                    "GAME OVER! Final Score: {} on {} — Tap or Space to play again!",
                    self.scoreboard.current_total(),
                    self.alley.name()
                ),
                Some(o) if o.is_strike => format!(
                    "STRIKE! All 10 elves bowled over! Tap or Space for Frame {}",
                    self.scoreboard.current_frame()
                ),
                Some(o) if o.is_spare => format!(
                    "SPARE! Clean pickup! Tap or Space for Frame {}",
                    self.scoreboard.current_frame()
                ),
                Some(o) if o.is_gutter => {
                    if o.needs_full_rack {
                        format!(
                            "Gutter ball! Tap or Space for Frame {}",
                            self.scoreboard.current_frame()
                        )
                    } else {
                        "Gutter ball! Tap or Space for Roll 2 spare attempt.".to_string()
                    }
                }
                Some(o) => {
                    if o.needs_full_rack {
                        format!(
                            "{} knocked! Tap or Space for Frame {}",
                            o.knocked,
                            self.scoreboard.current_frame()
                        )
                    } else {
                        format!(
                            "{} knocked — {} left! Tap or Space for Roll 2 spare attempt.",
                            o.knocked,
                            self.sim.standing_count()
                        )
                    }
                }
                None => "Tap or Space to continue".to_string(),
            },
        };

        if status_text != self.last_hud_status {
            if let Some(el) = &self.hud.status {
                el.set_text_content(Some(&status_text));
            }
            self.last_hud_status = status_text;
        }
    }

    fn sync_speech_bubbles(&mut self, view_proj: Mat4) {
        let Some(layer) = &self.hud.bubbles else {
            return;
        };
        let bubbles = self.chatter.bubbles();
        if bubbles.is_empty() {
            if !self.last_bubbles_html.is_empty() {
                layer.set_inner_html("");
                self.last_bubbles_html.clear();
            }
            return;
        }

        let vw = self.canvas.client_width().max(1) as f32;
        let vh = self.canvas.client_height().max(1) as f32;
        let mut html = String::with_capacity(512);

        for (slot_idx, b) in bubbles.iter().enumerate() {
            let Some(elf) = self.sim.elves.get(b.elf_id) else {
                continue;
            };
            if elf.removed {
                continue;
            }
            let head_world = elf.com + Vec3::new(0.0, 0.72, 0.0);
            let clip = view_proj * Vec4::new(head_world.x, head_world.y, head_world.z, 1.0);
            if clip.w <= 0.1 {
                continue;
            }
            let ndc = clip.truncate() / clip.w;
            let px = ((ndc.x * 0.5 + 0.5) * vw).clamp(150.0, (vw - 150.0).max(150.0));
            let py = (((1.0 - (ndc.y * 0.5 + 0.5)) * vh) - 10.0 - (slot_idx as f32) * 34.0)
                .clamp(138.0, (vh - 165.0).max(138.0));

            let tone_cls = match b.tone {
                BubbleTone::Quip => "tone-quip",
                BubbleTone::Panic => "tone-panic",
                BubbleTone::Hit => "tone-hit",
                BubbleTone::Taunt => "tone-taunt",
            };
            html.push_str(&format!(
                r#"<div class="elf-bubble {tone_cls}" style="left:{px:.1}px;top:{py:.1}px;"><span class="elf-bubble-name">{}:</span>{}</div>"#,
                b.speaker, b.text
            ));
        }

        if html != self.last_bubbles_html {
            layer.set_inner_html(&html);
            self.last_bubbles_html = html;
        }
    }

    fn current_elf_mood(&self) -> ElfMood {
        let panic_z = self.sim.layout.head_pin_z + 6.5;
        match self.sim.phase {
            Phase::Rolling => {
                if self.sim.ball.in_gutter {
                    ElfMood::Taunt
                } else if self.sim.ball.pos.z < panic_z && self.sim.impacts == 0 {
                    ElfMood::Panic
                } else {
                    ElfMood::Idle
                }
            }
            Phase::Result => {
                if self.sim.ball.in_gutter
                    || self.last_outcome.map(|o| o.is_gutter).unwrap_or(false)
                {
                    ElfMood::Taunt
                } else {
                    ElfMood::Idle
                }
            }
            Phase::Aiming => ElfMood::Idle,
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
        let shake_offset = if self.cam_shake > 0.001 {
            Vec3::new(
                (t * 54.0).sin() * self.cam_shake,
                (t * 47.0).cos() * self.cam_shake * 0.7,
                0.0,
            )
        } else {
            Vec3::ZERO
        };
        let cam_pos = self.cam_pos + shake_offset;
        let cam_target = self.cam_target + shake_offset * 0.35;

        let aspect = (target_w as f32) / (target_h.max(1) as f32);
        let proj =
            glam::camera::rh::proj::opengl::perspective(52.0_f32.to_radians(), aspect, 0.1, 130.0);
        let view = glam::camera::rh::view::look_at_mat4(cam_pos, cam_target, Vec3::Y);
        let view_proj = proj * view;

        let visuals = self.alley.visuals();
        let twinkle_a = 0.90 + 0.14 * (t * 2.4).sin();
        let twinkle_b = 0.90 + 0.14 * (t * 3.1 + 1.4).sin();
        let mut point_col = visuals.point_col;
        for c in &mut point_col[1] {
            *c *= twinkle_a;
        }
        for c in &mut point_col[2] {
            *c *= twinkle_b;
        }

        let env = LightingEnv {
            clear_color: visuals.clear_color,
            fog_color: visuals.fog_color,
            light_dir: visuals.light_dir,
            key_color: visuals.key_color,
            sky_color: visuals.sky_color,
            ground_color: visuals.ground_color,
            point_pos: visuals.point_pos,
            point_col,
        };

        self.renderer
            .begin_frame_env(target_w as i32, target_h as i32, &env, view_proj, cam_pos);

        let bundle = &self.alley_bundles[self.alley as usize];

        self.renderer.draw_mesh(
            &bundle.world,
            Mat4::IDENTITY,
            [1.0, 1.0, 1.0],
            visuals.lane_specular,
            0.0,
        );

        let light_pulse = 0.88 + 0.12 * (t * 2.8).sin();
        self.renderer.draw_mesh(
            &bundle.lights,
            Mat4::IDENTITY,
            [light_pulse, light_pulse, light_pulse],
            0.12,
            0.94,
        );

        let aurora_sway = Mat4::from_translation(Vec3::new(
            (t * 0.35).sin() * 0.8,
            (t * 0.5).cos() * 0.25,
            0.0,
        ));
        self.renderer.draw_translucent(
            &bundle.aurora,
            aurora_sway,
            visuals.aurora_tint,
            0.96,
            visuals.aurora_alpha * (0.85 + 0.15 * (t * 1.1).sin()),
        );

        // Draw 3D candy launch ramps
        let layout = self.sim.layout;
        for r in &self.sim.ramps {
            let rx = r.world_x(&layout);
            let model = Mat4::from_translation(Vec3::new(rx, 0.0, r.z_start));
            let mesh = if r.half_width > 0.40 {
                &self.hazard_meshes.center_ramp
            } else {
                &self.hazard_meshes.side_ramp
            };
            self.renderer.draw_shadow(mesh, model, 0.0);
            self.renderer
                .draw_mesh(mesh, model, [1.0, 1.0, 1.0], 0.36, 0.08);
        }

        // Draw interactive lane hazards (bumpers, sliding gift blocker, glowing turbo boost pads!)
        for h in &self.sim.hazards {
            let hx = h.world_x(&layout, t);
            let hy = layout.base_y(h.z).unwrap_or(0.0);
            let model = Mat4::from_translation(Vec3::new(hx, hy, h.z));
            match h.kind {
                HazardKind::PeppermintBumper => {
                    self.renderer
                        .draw_shadow(&self.hazard_meshes.peppermint_bumper, model, hy);
                    let pulse = 1.0 + 0.03 * (t * 4.0 + h.z).sin();
                    let m = model * Mat4::from_scale(Vec3::new(pulse, 1.0, pulse));
                    self.renderer.draw_mesh(
                        &self.hazard_meshes.peppermint_bumper,
                        m,
                        [1.0, 1.0, 1.0],
                        0.45,
                        0.08,
                    );
                }
                HazardKind::CrystalBumper => {
                    self.renderer
                        .draw_shadow(&self.hazard_meshes.crystal_bumper, model, hy);
                    let spin = Mat4::from_rotation_y(t * 0.8 + h.z);
                    self.renderer.draw_mesh(
                        &self.hazard_meshes.crystal_bumper,
                        model * spin,
                        [1.0, 1.0, 1.0],
                        0.65,
                        0.28,
                    );
                }
                HazardKind::MovingGift => {
                    self.renderer
                        .draw_shadow(&self.hazard_meshes.moving_gift, model, hy);
                    self.renderer.draw_mesh(
                        &self.hazard_meshes.moving_gift,
                        model,
                        [1.0, 1.0, 1.0],
                        0.28,
                        0.05,
                    );
                }
                HazardKind::TurboBoost => {
                    let glow = 0.82 + 0.18 * (t * 6.5).sin();
                    self.renderer.draw_mesh(
                        &self.hazard_meshes.turbo_boost,
                        model,
                        [glow, 1.0, 1.0],
                        0.3,
                        0.82,
                    );
                }
            }
        }

        let mood = self.current_elf_mood();
        let ball_pos = self.sim.ball.pos;
        let ball_rolling = self.sim.phase == Phase::Rolling;

        // Elevation-aware planar ground shadows for elves & ball (flat decks, ski-jump chasm valley, yonder snow!)
        for elf in &self.sim.elves {
            if elf.removed {
                continue;
            }
            let body_mat = elf_body_matrix(elf, t, mood, ball_pos, ball_rolling);
            let arch = &self.elf_archetypes[(elf.variant as usize) % self.elf_archetypes.len()];
            let ground_y = self.sim.surface_y_for_shadow(elf.com.x, elf.com.z);
            self.renderer.draw_shadow(&arch.body, body_mat, ground_y);
        }
        let ball_model = Mat4::from_rotation_translation(self.sim.ball.rot, self.sim.ball.pos);
        let on_steep_slope =
            layout.base_dy_dz(self.sim.ball.pos.z).abs() > 0.08 && self.sim.ball.grounded;
        if !self.sim.ball.in_gutter && !on_steep_slope {
            let ground_y = self
                .sim
                .surface_y_for_shadow(self.sim.ball.pos.x, self.sim.ball.pos.z);
            self.renderer.draw_shadow(&bundle.ball, ball_model, ground_y);
        }

        // Draw articulated elves
        for elf in &self.sim.elves {
            if elf.removed {
                continue;
            }
            let body_mat = elf_body_matrix(elf, t, mood, ball_pos, ball_rolling);
            let (l_arm_rot, r_arm_rot) = elf_arm_rotations(elf, t, mood);
            let arch = &self.elf_archetypes[(elf.variant as usize) % self.elf_archetypes.len()];

            self.renderer
                .draw_mesh(&arch.body, body_mat, [1.0, 1.0, 1.0], 0.14, 0.0);
            let l_mat = body_mat * Mat4::from_translation(LEFT_SHOULDER) * Mat4::from_quat(l_arm_rot);
            let r_mat = body_mat * Mat4::from_translation(RIGHT_SHOULDER) * Mat4::from_quat(r_arm_rot);
            self.renderer
                .draw_mesh(&arch.left_arm, l_mat, [1.0, 1.0, 1.0], 0.12, 0.0);
            self.renderer
                .draw_mesh(&arch.right_arm, r_mat, [1.0, 1.0, 1.0], 0.12, 0.0);
        }

        self.renderer
            .draw_mesh(&bundle.ball, ball_model, [1.0, 1.0, 1.0], 0.72, 0.0);

        // Live high-contrast 3D aim / hook / ramp-arc / mogul / ski-jump guide ribbon + landing bullseye!
        if self.sim.phase == Phase::Aiming && !self.scoreboard.is_game_over() {
            let preview_cmd = self.meter.preview_command();
            let stage = self.meter.stage();
            let extra_dots = if layout.is_ski_jump() {
                12
            } else if layout.is_sloped() {
                6
            } else {
                0
            };
            let (dot_count, tint) = match stage {
                TapStage::Position => (9 + extra_dots / 3, [0.06, 0.86, 1.0]),
                TapStage::Direction => (20 + extra_dots, [1.0, 0.78, 0.04]),
                TapStage::Spin => (22 + extra_dots, [1.0, 0.16, 0.70]),
                TapStage::Power => {
                    let base = if layout.is_ski_jump() {
                        (18.0 + preview_cmd.power * 16.0).round() as usize
                    } else {
                        (12.0 + preview_cmd.power * 14.0).round() as usize + extra_dots
                    };
                    let hot = preview_cmd.power;
                    (base, [1.0, (0.58 - hot * 0.44).max(0.10), 0.08])
                }
            };
            let pts = BowlingSim::predict_preview_points_for_alley(
                preview_cmd,
                dot_count,
                self.sim.oil,
                self.sim.layout,
                &self.sim.hazards,
                &self.sim.ramps,
                &self.sim.moguls,
            );

            // 1. Dark-rimmed luminous 3D trajectory dashes connecting consecutive points
            if pts.len() >= 2 {
                for idx in 0..(pts.len() - 1) {
                    let p0 = pts[idx];
                    let p1 = pts[idx + 1];
                    let delta = p1 - p0;
                    let seg_len = delta.length();
                    if seg_len < 0.03 {
                        continue;
                    }
                    let dir = delta / seg_len;
                    let mid = (p0 + p1) * 0.5;
                    let rot = Quat::from_rotation_arc(Vec3::NEG_Z, dir);
                    // Gently widen distant dashes so perspective never makes them disappear on 18m-24m hills!
                    let dist_boost = 1.0 + (idx as f32 * 0.022).min(0.55);
                    let dash_len = (seg_len * 0.72).max(0.18);
                    let m = Mat4::from_scale_rotation_translation(
                        Vec3::new(dist_boost, dist_boost, dash_len),
                        rot,
                        mid,
                    );
                    self.renderer.draw_mesh(
                        &self.aim_guides.dash_outer,
                        m,
                        [1.0, 1.0, 1.0],
                        0.05,
                        0.55,
                    );
                    self.renderer
                        .draw_mesh(&self.aim_guides.dash_inner, m, tint, 0.12, 0.98);
                }
            }

            // 2. Dark-rimmed contrast beads on Position stage (and rhythmic milestone beads on longer stages)
            let bead_stride = if stage == TapStage::Position { 1 } else { 3 };
            for (idx, pt) in pts.iter().enumerate() {
                if idx % bead_stride != 0 {
                    continue;
                }
                let dist_boost = 1.0 + (idx as f32 * 0.018).min(0.45);
                let bead_m =
                    Mat4::from_translation(*pt) * Mat4::from_scale(Vec3::splat(dist_boost));
                self.renderer.draw_mesh(
                    &self.aim_guides.bead_outer,
                    bead_m,
                    [1.0, 1.0, 1.0],
                    0.05,
                    0.55,
                );
                self.renderer
                    .draw_mesh(&self.aim_guides.bead_inner, bead_m, tint, 0.12, 0.98);
            }

            // 3. Pulsing dark-rimmed 3D landing target bullseye reticle at the trajectory endpoint!
            if let Some(&end_pt) = pts.last() {
                let pulse = 1.04 + 0.09 * (t * 6.5).sin();
                let dist_scale = (1.0 + (pts.len() as f32 * 0.015).min(0.42)) * pulse;
                let target_m =
                    Mat4::from_translation(end_pt) * Mat4::from_scale(Vec3::splat(dist_scale));
                self.renderer.draw_mesh(
                    &self.aim_guides.target_outer,
                    target_m,
                    [1.0, 1.0, 1.0],
                    0.05,
                    0.55,
                );
                self.renderer
                    .draw_mesh(&self.aim_guides.target_inner, target_m, tint, 0.12, 0.98);
            }
        }

        for p in &self.fx {
            let life_frac = (p.ttl / p.max_ttl).clamp(0.0, 1.0);
            let s = p.scale * (0.35 + 0.65 * life_frac);
            let rot = Quat::from_euler(
                glam::EulerRot::YXZ,
                t * 6.0 + p.spin_phase,
                t * 4.5 + p.spin_phase,
                0.0,
            );
            let m = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, p.pos);
            self.renderer
                .draw_mesh(&self.spark_mesh, m, p.color, 0.1, 0.92);
        }

        for flake in &self.snow {
            let m = Mat4::from_translation(flake.pos);
            self.renderer
                .draw_mesh(&self.snow_mesh, m, visuals.snow_color, 0.0, 0.78);
        }

        view_proj
    }
}

fn elf_body_matrix(
    elf: &crate::sim::ElfPin,
    elapsed: f32,
    mood: ElfMood,
    ball_pos: Vec3,
    ball_rolling: bool,
) -> Mat4 {
    if !elf.hit && !elf.knocked {
        let base = elf.boots_pos();
        let style = profile_for(elf.id).idle_style;

        let look_yaw = if ball_rolling && ball_pos.z > elf.com.z {
            let to_ball = ball_pos - elf.com;
            to_ball.x.atan2(to_ball.z).clamp(-0.55, 0.55)
        } else {
            0.0
        };

        match mood {
            ElfMood::Idle => {
                let (bob, sway, yaw) = match style {
                    0 => (
                        ((elapsed * 3.4 + elf.idle_phase).sin() * 0.5 + 0.5) * 0.025,
                        (elapsed * 2.1 + elf.idle_phase).sin() * 0.06,
                        (elapsed * 1.1 + elf.idle_phase).sin() * 0.12,
                    ),
                    1 => (
                        ((elapsed * 2.6 + elf.idle_phase).sin() * 0.5 + 0.5) * 0.018,
                        (elapsed * 2.8 + elf.idle_phase).sin() * 0.09,
                        (elapsed * 1.6 + elf.idle_phase).cos() * 0.16,
                    ),
                    _ => (
                        ((elapsed * 4.4 + elf.idle_phase).sin().abs()) * 0.042,
                        (elapsed * 2.2 + elf.idle_phase).sin() * 0.05,
                        0.0,
                    ),
                };
                let pos = base + Vec3::new(0.0, bob, 0.0);
                let rot = Quat::from_rotation_y(yaw + look_yaw) * Quat::from_rotation_z(sway);
                Mat4::from_rotation_translation(rot, pos)
            }
            ElfMood::Panic => {
                let hop = ((elapsed * 17.0 + elf.idle_phase).sin().abs()) * 0.075;
                let shiver = (elapsed * 30.0 + elf.idle_phase).sin() * 0.16;
                let pos = base + Vec3::new(0.0, hop, 0.0);
                let rot = Quat::from_rotation_y(look_yaw) * Quat::from_rotation_z(shiver);
                Mat4::from_rotation_translation(rot, pos)
            }
            ElfMood::Taunt => {
                let jump = ((elapsed * 8.8 + elf.idle_phase).sin().abs()) * 0.16;
                let spin = (elapsed * 6.8 + elf.idle_phase).sin() * 0.52;
                let tilt = (elapsed * 8.8 + elf.idle_phase).cos() * 0.15;
                let pos = base + Vec3::new(0.0, jump, 0.0);
                let rot = Quat::from_rotation_y(spin) * Quat::from_rotation_z(tilt);
                Mat4::from_rotation_translation(rot, pos)
            }
        }
    } else {
        elf.render_transform()
    }
}

fn elf_arm_rotations(elf: &crate::sim::ElfPin, elapsed: f32, mood: ElfMood) -> (Quat, Quat) {
    if elf.hit || elf.knocked {
        let flail = (elf.ang_vel.length() * 0.15).clamp(0.4, 2.2);
        let wave = (elapsed * 18.0 + elf.idle_phase).sin() * 0.45 * flail;
        let l = Quat::from_rotation_z(-1.55 - wave) * Quat::from_rotation_x(0.35);
        let r = Quat::from_rotation_z(1.55 - wave) * Quat::from_rotation_x(-0.35);
        return (l, r);
    }

    let style = profile_for(elf.id).idle_style;
    match mood {
        ElfMood::Idle => match style {
            0 => {
                let wave = (elapsed * 5.2 + elf.idle_phase).sin() * 0.32;
                let l = Quat::from_rotation_z(-0.42);
                let r = Quat::from_rotation_z(2.25 + wave) * Quat::from_rotation_x(-0.2);
                (l, r)
            }
            1 => {
                let s = (elapsed * 2.8 + elf.idle_phase).sin() * 0.25;
                (
                    Quat::from_rotation_z(-0.55 + s) * Quat::from_rotation_x(0.25),
                    Quat::from_rotation_z(0.55 + s) * Quat::from_rotation_x(0.25),
                )
            }
            _ => {
                let b = (elapsed * 4.4 + elf.idle_phase).sin().abs() * 0.45;
                (
                    Quat::from_rotation_z(-0.75 - b),
                    Quat::from_rotation_z(0.75 + b),
                )
            }
        },
        ElfMood::Panic => {
            let flap = (elapsed * 24.0 + elf.idle_phase).sin() * 0.35;
            (
                Quat::from_rotation_z(-2.72 + flap) * Quat::from_rotation_x(-0.2),
                Quat::from_rotation_z(2.72 - flap) * Quat::from_rotation_x(-0.2),
            )
        }
        ElfMood::Taunt => {
            let jack = ((elapsed * 8.8 + elf.idle_phase).sin() * 0.5 + 0.5) * 1.9;
            (
                Quat::from_rotation_z(-0.65 - jack),
                Quat::from_rotation_z(0.65 + jack),
            )
        }
    }
}

fn load_best_score(window: &Window, alley: AlleyId) -> Option<u16> {
    let storage = window.local_storage().ok()??;
    let raw = storage.get_item(alley.storage_key()).ok()??;
    raw.parse::<u16>().ok()
}

fn save_best_score(window: &Window, alley: AlleyId, score: u16) {
    if let Ok(Some(storage)) = window.local_storage() {
        let _ = storage.set_item(alley.storage_key(), &score.to_string());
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
            st.borrow_mut().on_pointer_down(&ev, now_ms());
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

    if let Some(btn) = document.get_element_by_id("btn-alley") {
        let st = Rc::clone(&state);
        let btn_el = btn.clone().dyn_into::<HtmlElement>().ok();
        let cb = Closure::<dyn FnMut()>::new(move || {
            if let Some(el) = &btn_el {
                let _ = el.blur();
            }
            st.borrow_mut().cycle_alley();
        });
        btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("alley button bind failed: {e:?}"))?;
        cb.forget();
    }

    if let Some(btn) = document.get_element_by_id("btn-reset") {
        let st = Rc::clone(&state);
        let btn_el = btn.clone().dyn_into::<HtmlElement>().ok();
        let cb = Closure::<dyn FnMut()>::new(move || {
            if let Some(el) = &btn_el {
                let _ = el.blur();
            }
            st.borrow_mut().new_game();
        });
        btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("reset button bind failed: {e:?}"))?;
        cb.forget();
    }

    if let Some(btn) = document.get_element_by_id("btn-mute") {
        let st = Rc::clone(&state);
        let btn_el = btn.clone().dyn_into::<HtmlElement>().ok();
        let cb = Closure::<dyn FnMut()>::new(move || {
            if let Some(el) = &btn_el {
                let _ = el.blur();
            }
            st.borrow_mut().toggle_mute();
        });
        btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("mute button bind failed: {e:?}"))?;
        cb.forget();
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
