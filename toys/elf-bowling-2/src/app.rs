use std::cell::RefCell;
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Document, HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::balls::BallKind;
use crate::controls::{FourTapMeter, TapResult, TapStage};
use crate::personality::{BubbleTone, ChatterDirector, profile_for};
use crate::rules::{GameMode, RollReport, RunPhase, RunState};
use crate::scene::{self, LEFT_SHOULDER, RIGHT_SHOULDER};
use crate::sim::{AimPreviewEnd, BALL_RADIUS, BALL_START_Z, Bowling2Sim, ElfKind, ElfPin, Phase, SimEvent};
use crate::stages::{HazardKind, OVERKILL_MAX_LEVEL, StageId};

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

struct ShockwaveFx {
    pos: Vec3,
    max_radius: f32,
    color: [f32; 3],
    age: f32,
    duration: f32,
}

struct FlyingCrown {
    scale: f32,
    pos: Vec3,
    vel: Vec3,
    rot: Quat,
    ang_vel: Vec3,
    ttl: f32,
}

/// How long the `?demo` autopilot waits on the power tap for the aim guide to show a hit.
const DEMO_PATIENCE_SECS: f32 = 7.0;

/// Seconds from the lane breaking to the end screen: long enough to watch it all go.
const LANE_BREAK_SHOW_SECS: f32 = 4.2;

struct GpuStageBundle {
    world: GpuMesh,
    /// Lane pieces of a breakable stage, each with the point it tumbles about.
    chunks: Vec<(GpuMesh, Vec3)>,
    lights: GpuMesh,
    aurora: GpuMesh,
    rails: Option<GpuMesh>,
    seesaw: Option<GpuMesh>,
}

struct GpuElfMesh {
    body: GpuMesh,
    left_arm: GpuMesh,
    right_arm: GpuMesh,
}

struct GpuHazardMeshes {
    peppermint_bumper: GpuMesh,
    crystal_bumper: GpuMesh,
    orbit_bumper: GpuMesh,
    moving_gift: GpuMesh,
    sliding_gate: GpuMesh,
    turbo_boost: GpuMesh,
    spring_pad: GpuMesh,
    wind_streak: GpuMesh,
}

struct GpuAimGuides {
    dash_outer: GpuMesh,
    dash_inner: GpuMesh,
    target_outer: GpuMesh,
    target_inner: GpuMesh,
    miss_outer: GpuMesh,
    miss_inner: GpuMesh,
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
    mode_btn: Option<HtmlElement>,
    meter: Option<HtmlElement>,
    meter_track: Option<HtmlElement>,
    meter_needle: Option<HtmlElement>,
    meter_left: Option<HtmlElement>,
    meter_center: Option<HtmlElement>,
    meter_right: Option<HtmlElement>,
    steps: [Option<HtmlElement>; 4],
    mute_btn: Option<HtmlElement>,
    ball_rack: Option<HtmlElement>,
    ball_btns: [Option<HtmlElement>; BallKind::ALL.len()],
    shop_overlay: Option<HtmlElement>,
    shop_title: Option<HtmlElement>,
    shop_cards: [Option<HtmlElement>; 3],
    end_overlay: Option<HtmlElement>,
    end_body: Option<HtmlElement>,
}

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    hud: HudRefs,
    renderer: Renderer,
    audio: SynthAudio,

    // Pre-uploaded GPU meshes
    stage_bundles: Vec<GpuStageBundle>,
    /// The Overkill arena is different every level, so it is built when the level loads.
    overkill_bundle: Option<(u8, GpuStageBundle)>,
    ball_meshes: [GpuMesh; BallKind::ALL.len()],
    regular_elf_meshes: [GpuElfMesh; 3],
    dodger_elf_mesh: GpuElfMesh,
    heavy_elf_mesh: GpuElfMesh,
    cracker_elf_mesh: GpuElfMesh,
    kingpin_elf_mesh: GpuElfMesh,
    colossus_elf_mesh: GpuElfMesh,
    kingpin_crown_mesh: GpuMesh,
    singularity_mesh: GpuMesh,
    hazard_meshes: GpuHazardMeshes,
    aim_guides: GpuAimGuides,
    shockwave_mesh: GpuMesh,
    snow_mesh: GpuMesh,
    spark_mesh: GpuMesh,

    // Game & progression state
    run: RunState,
    best_score: Option<u32>,
    sim: Bowling2Sim,
    meter: FourTapMeter,
    chatter: ChatterDirector,
    timestep: FixedTimestep,
    roll_recorded: bool,
    last_report: Option<RollReport>,
    last_tap_ms: f64,
    demo_mode: bool,
    demo_timer: f32,
    /// How much longer the autopilot will hold a throw waiting for a line that reaches the rack.
    demo_patience: f32,

    // Camera, FX & UI caching
    cam_pos: Vec3,
    cam_target: Vec3,
    cam_shake: f32,
    hitstop_timer: f32,
    trail_timer: f32,
    snow: Vec<SnowParticle>,
    fx: Vec<FxParticle>,
    shockwaves: Vec<ShockwaveFx>,
    flying_crown: Option<FlyingCrown>,
    fx_rng: Rng,
    last_time_ms: Option<f64>,
    last_hud_pins: String,
    last_hud_status: String,
    last_scoreboard_html: String,
    last_bubbles_html: String,
    last_meter_stage: Option<TapStage>,
    last_meter_visible: Option<bool>,
    last_shop_visible: bool,
    last_end_visible: bool,
}

impl AppState {
    fn new(window: Window, canvas: HtmlCanvasElement) -> Result<Self, String> {
        let document = window.document().ok_or_else(|| "window has no document".to_string())?;
        if let Some(body) = document.body() {
            body.set_class_name(&format!("{} toy-eb2", body.class_name()));
        }

        let url = document.url().unwrap_or_default();
        let demo_mode = url.contains("?demo") || url.contains("&demo");

        let hud = build_hud_refs(&document);
        let renderer = Renderer::from_canvas(&canvas)?;

        let stage_bundles = StageId::ALL
            .iter()
            .map(|&id| upload_stage(&renderer, id))
            .collect::<Result<Vec<_>, _>>()?;

        let ball_meshes = [
            renderer.upload_mesh(&scene::build_ball_mesh(BallKind::TripleSplit))?,
            renderer.upload_mesh(&scene::build_ball_mesh(BallKind::Avalanche))?,
            renderer.upload_mesh(&scene::build_ball_mesh(BallKind::CrackerBomb))?,
            renderer.upload_mesh(&scene::build_ball_mesh(BallKind::StarPinball))?,
            renderer.upload_mesh(&scene::build_ball_mesh(BallKind::BlackHole))?,
            renderer.upload_mesh(&scene::build_ball_mesh(BallKind::JumboJingle))?,
        ];

        let upload_elf = |kind: ElfKind, variant: u8| -> Result<GpuElfMesh, String> {
            let e = scene::build_elf_mesh(kind, variant);
            Ok(GpuElfMesh {
                body: renderer.upload_mesh(&e.body)?,
                left_arm: renderer.upload_mesh(&e.left_arm)?,
                right_arm: renderer.upload_mesh(&e.right_arm)?,
            })
        };
        let regular_elf_meshes = [
            upload_elf(ElfKind::Regular, 0)?,
            upload_elf(ElfKind::Regular, 1)?,
            upload_elf(ElfKind::Regular, 2)?,
        ];
        let dodger_elf_mesh = upload_elf(ElfKind::Dodger, 0)?;
        let heavy_elf_mesh = upload_elf(ElfKind::Heavy, 0)?;
        let cracker_elf_mesh = upload_elf(ElfKind::Cracker, 0)?;
        let kingpin_elf_mesh = upload_elf(ElfKind::Kingpin, 0)?;
        let colossus_elf_mesh = upload_elf(ElfKind::Colossus, 0)?;
        let kingpin_crown_mesh = renderer.upload_mesh(&scene::build_kingpin_crown())?;
        let singularity_mesh = renderer.upload_mesh(&scene::build_singularity())?;

        let hazard_meshes = GpuHazardMeshes {
            peppermint_bumper: renderer.upload_mesh(&scene::build_peppermint_bumper())?,
            crystal_bumper: renderer.upload_mesh(&scene::build_crystal_bumper())?,
            orbit_bumper: renderer.upload_mesh(&scene::build_orbit_bumper())?,
            moving_gift: renderer.upload_mesh(&scene::build_moving_gift_blocker())?,
            sliding_gate: renderer.upload_mesh(&scene::build_sliding_gate_mesh())?,
            turbo_boost: renderer.upload_mesh(&scene::build_turbo_boost_pad())?,
            spring_pad: renderer.upload_mesh(&scene::build_spring_pad_mesh())?,
            wind_streak: renderer.upload_mesh(&scene::build_wind_streak_mesh())?,
        };

        let guides = scene::build_aim_guide_meshes();
        let aim_guides = GpuAimGuides {
            dash_outer: renderer.upload_mesh(&guides.dash_outer)?,
            dash_inner: renderer.upload_mesh(&guides.dash_inner)?,
            target_outer: renderer.upload_mesh(&guides.target_outer)?,
            target_inner: renderer.upload_mesh(&guides.target_inner)?,
            miss_outer: renderer.upload_mesh(&guides.miss_outer)?,
            miss_inner: renderer.upload_mesh(&guides.miss_inner)?,
        };
        let shockwave_mesh = renderer.upload_mesh(&scene::build_shockwave_ring())?;
        let snow_mesh = renderer.upload_mesh(&scene::build_snowflake())?;
        let spark_mesh = renderer.upload_mesh(&scene::build_spark_particle())?;

        let mut snow_rng = Rng::new(2026_2026);
        let mut snow = Vec::with_capacity(130);
        for _ in 0..130 {
            snow.push(SnowParticle {
                pos: Vec3::new(
                    snow_rng.range_f32(-9.5, 9.5),
                    snow_rng.range_f32(-3.2, 8.4),
                    snow_rng.range_f32(-30.0, 3.5),
                ),
                fall_speed: snow_rng.range_f32(0.55, 1.30),
                drift_phase: snow_rng.range_f32(0.0, std::f32::consts::TAU),
            });
        }

        // `?mode=endless` / `?mode=overkill` open straight into that mode, and `&level=N` drops an
        // Overkill run in at level N (no perks drafted): shortcuts for demos and for testing.
        let initial_mode = if url.contains("mode=overkill") {
            GameMode::Overkill
        } else if url.contains("mode=endless") {
            GameMode::Endless
        } else {
            GameMode::Championship
        };
        let best_score = load_best_score(&window, initial_mode);
        let mut run = RunState::new(initial_mode, 2026);
        if initial_mode == GameMode::Overkill
            && let Some(level) = url
                .split("level=")
                .nth(1)
                .and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next())
                .and_then(|digits| digits.parse::<usize>().ok())
        {
            run.round = level.clamp(1, OVERKILL_MAX_LEVEL as usize);
        }
        let sim = Bowling2Sim::new(2026);

        let mut state = Self {
            window,
            canvas,
            hud,
            renderer,
            audio: SynthAudio::new(),
            stage_bundles,
            overkill_bundle: None,
            ball_meshes,
            regular_elf_meshes,
            dodger_elf_mesh,
            heavy_elf_mesh,
            cracker_elf_mesh,
            kingpin_elf_mesh,
            colossus_elf_mesh,
            kingpin_crown_mesh,
            singularity_mesh,
            hazard_meshes,
            aim_guides,
            shockwave_mesh,
            snow_mesh,
            spark_mesh,
            run,
            best_score,
            sim,
            meter: FourTapMeter::new(),
            chatter: ChatterDirector::new(2026),
            timestep: FixedTimestep::new(1.0 / 120.0),
            roll_recorded: false,
            last_report: None,
            last_tap_ms: -1000.0,
            demo_mode,
            demo_timer: 0.6,
            demo_patience: DEMO_PATIENCE_SECS,
            cam_pos: Vec3::new(0.0, 2.20, 5.30),
            cam_target: Vec3::new(0.0, -0.35, -3.50),
            cam_shake: 0.0,
            hitstop_timer: 0.0,
            trail_timer: 0.0,
            snow,
            fx: Vec::with_capacity(260),
            shockwaves: Vec::with_capacity(12),
            flying_crown: None,
            fx_rng: Rng::new(777_888),
            last_time_ms: None,
            last_hud_pins: String::new(),
            last_hud_status: String::new(),
            last_scoreboard_html: String::new(),
            last_bubbles_html: String::new(),
            last_meter_stage: None,
            last_meter_visible: None,
            last_shop_visible: false,
            last_end_visible: false,
        };

        state.load_current_stage();
        state.snap_camera_to_stage();
        state.sync_mode_button();
        state.sync_ball_rack_ui();
        state.sync_hud(true);
        Ok(state)
    }

    /// Racks the stage the run is on, and builds its arena first if that is an Overkill level.
    fn load_current_stage(&mut self) {
        let stage = self.run.current_stage();
        self.sim
            .load_stage_with_intensity(stage, self.run.perks.clone(), self.run.hazard_speed_mult());
        self.run.begin_round_with_elf_count(self.sim.elves.len());

        let Some(level) = stage.overkill_level() else { return };
        if self.overkill_bundle.as_ref().is_some_and(|(built, _)| *built == level) {
            return;
        }
        if let Some((_, old)) = self.overkill_bundle.take() {
            let GpuStageBundle {
                world,
                chunks,
                lights,
                aurora,
                rails,
                seesaw,
            } = old;
            let pieces = chunks.into_iter().map(|(mesh, _)| mesh);
            for mesh in [world, lights, aurora]
                .into_iter()
                .chain(rails)
                .chain(seesaw)
                .chain(pieces)
            {
                self.renderer.delete_mesh(mesh);
            }
        }
        // If the upload fails the level still plays, on the Workshop's backdrop.
        self.overkill_bundle = upload_stage(&self.renderer, stage).ok().map(|bundle| (level, bundle));
    }

    fn stage_bundle(&self) -> &GpuStageBundle {
        match (&self.overkill_bundle, self.sim.stage.overkill_level()) {
            (Some((_, bundle)), Some(_)) => bundle,
            _ => &self.stage_bundles[self.sim.stage.index().min(self.stage_bundles.len() - 1)],
        }
    }

    /// The lane is mid-collapse: hold the end screen (and the restart tap) until it has been seen.
    fn lane_break_playing(&self) -> bool {
        self.sim.lane_broken && self.sim.break_clock < LANE_BREAK_SHOW_SECS
    }

    fn start_new_run(&mut self, mode: GameMode) {
        self.audio.unlock();
        self.audio.set_roll_rumble(0.0, false);
        let seed = (self.fx_rng.next_u64() ^ 0x2026_BEEF).max(1);
        self.run = RunState::new(mode, seed);
        self.best_score = load_best_score(&self.window, mode);
        self.load_current_stage();
        self.meter.reset();
        self.chatter.clear();
        self.roll_recorded = false;
        self.last_report = None;
        self.fx.clear();
        self.shockwaves.clear();
        self.flying_crown = None;
        self.cam_shake = 0.0;
        self.hitstop_timer = 0.0;
        self.snap_camera_to_stage();
        self.sync_mode_button();
        self.sync_ball_rack_ui();
        self.sync_overlays();
        self.sync_hud(true);
    }

    fn cycle_mode(&mut self) {
        let next = self.run.mode.cycle_next();
        self.start_new_run(next);
        self.audio.play_meter_lock(1);
    }

    fn select_ball(&mut self, kind: BallKind) {
        if self.sim.phase != Phase::Aiming || self.run.phase != RunPhase::Playing {
            return;
        }
        self.audio.unlock();
        self.sim.set_selected_ball(kind);
        self.audio.play_meter_lock(0);
        self.sync_ball_rack_ui();
        self.sync_hud(true);
    }

    fn pick_shop_perk(&mut self, idx: usize) {
        if self.run.phase != RunPhase::ProShop {
            return;
        }
        self.audio.unlock();
        if let Some(_perk) = self.run.pick_shop_perk(idx) {
            self.audio.play_chimney_chime(4, true);
            self.load_current_stage();
            self.meter.reset();
            self.chatter.clear();
            self.roll_recorded = false;
            self.last_report = None;
            self.flying_crown = None;
            self.snap_camera_to_stage();
            self.sync_ball_rack_ui();
            self.sync_overlays();
            self.sync_hud(true);
        }
    }

    fn toggle_mute(&mut self) {
        let muted = self.audio.toggle_mute();
        if let Some(btn) = &self.hud.mute_btn {
            btn.set_text_content(Some(if muted { "SFX: OFF" } else { "SFX: ON" }));
        }
    }

    fn snap_camera_to_stage(&mut self) {
        let layout = self.sim.layout;
        self.cam_pos = Vec3::new(0.0, 2.20, 5.30);
        self.cam_target = Vec3::new(layout.pin_deck_x() * 0.25, layout.deck_y() * 0.35 - 0.35, -3.50);
    }

    fn handle_primary_tap(&mut self, now_ms: f64) {
        if now_ms - self.last_tap_ms < 70.0 {
            return;
        }
        self.last_tap_ms = now_ms;
        self.audio.unlock();

        if self.run.phase == RunPhase::ProShop {
            return;
        }
        if matches!(self.run.phase, RunPhase::Victory | RunPhase::GameOver) {
            if !self.lane_break_playing() {
                self.start_new_run(self.run.mode);
            }
            return;
        }

        match self.sim.phase {
            Phase::Aiming => match self.meter.tap() {
                TapResult::Locked { stage } => {
                    self.audio.play_meter_lock(stage as u8);
                    self.sync_hud(true);
                }
                TapResult::Launch(cmd) => {
                    self.audio.play_meter_lock(3);
                    self.sim.launch(cmd);
                    self.roll_recorded = false;
                    self.last_report = None;
                    self.chatter.reset_for_new_roll();
                    self.sync_ball_rack_ui();
                    self.sync_hud(true);
                }
            },
            Phase::Rolling => {
                // THE SEQUEL 5TH TAP: MID-ROLL SUPER POWER!
                if self.sim.trigger_power() {
                    self.sync_hud(true);
                }
            }
            Phase::Result => {
                self.advance_after_result();
            }
        }
    }

    fn advance_after_result(&mut self) {
        if !self.roll_recorded {
            return;
        }
        match self.run.phase {
            RunPhase::Playing => {
                let full_rack = self.run.needs_full_rack();
                if full_rack {
                    self.load_current_stage();
                    self.flying_crown = None;
                } else {
                    self.sim.prepare_next_roll(false);
                }
                self.meter.reset();
                self.chatter.reset_for_new_roll();
                self.roll_recorded = false;
                self.last_report = None;
                self.sync_ball_rack_ui();
                self.sync_overlays();
                self.sync_hud(true);
            }
            RunPhase::ProShop | RunPhase::Victory | RunPhase::GameOver => {
                self.sync_overlays();
                self.sync_hud(true);
            }
        }
    }

    fn on_pointer_down(&mut self, ev: &PointerEvent, now_ms: f64) {
        if ev.button() == 2 {
            if self.sim.phase == Phase::Aiming && self.meter.step_back() {
                self.audio.play_meter_lock(0);
                self.sync_hud(true);
            }
            return;
        }
        if ev.button() != 0 {
            return;
        }
        self.handle_primary_tap(now_ms);
    }

    fn on_key_down(&mut self, ev: &KeyboardEvent, now_ms: f64) {
        if ev.repeat() {
            return;
        }
        let key = ev.key();
        match key.as_str() {
            " " | "Enter" => {
                ev.prevent_default();
                if self.run.phase == RunPhase::ProShop {
                    self.pick_shop_perk(0);
                } else {
                    self.handle_primary_tap(now_ms);
                }
            }
            "Escape" | "Backspace" => {
                if self.sim.phase == Phase::Aiming && self.meter.step_back() {
                    ev.prevent_default();
                    self.audio.play_meter_lock(0);
                    self.sync_hud(true);
                }
            }
            "1" => {
                if self.run.phase == RunPhase::ProShop {
                    self.pick_shop_perk(0);
                } else {
                    self.select_ball(BallKind::TripleSplit);
                }
            }
            "2" => {
                if self.run.phase == RunPhase::ProShop {
                    self.pick_shop_perk(1);
                } else {
                    self.select_ball(BallKind::Avalanche);
                }
            }
            "3" => {
                if self.run.phase == RunPhase::ProShop {
                    self.pick_shop_perk(2);
                } else {
                    self.select_ball(BallKind::CrackerBomb);
                }
            }
            "4" => {
                if self.run.phase == RunPhase::Playing {
                    self.select_ball(BallKind::StarPinball);
                }
            }
            "5" => self.select_ball(BallKind::BlackHole),
            "6" => self.select_ball(BallKind::JumboJingle),
            "q" | "Q" => self.select_ball(self.sim.selected_ball.prev()),
            "e" | "E" => self.select_ball(self.sim.selected_ball.next()),
            "r" | "R" => self.start_new_run(self.run.mode),
            "m" | "M" => self.toggle_mute(),
            _ => {}
        }
    }

    fn step_demo_autopilot(&mut self, dt: f32, now_ms: f64) {
        if !self.demo_mode {
            return;
        }
        self.demo_timer -= dt;
        if self.demo_timer > 0.0 {
            return;
        }
        match self.run.phase {
            RunPhase::ProShop => {
                let choice = (self.fx_rng.next_u64() as usize) % self.run.shop_choices.len().max(1);
                self.pick_shop_perk(choice);
                self.demo_timer = 0.8;
            }
            RunPhase::Victory | RunPhase::GameOver => {
                if !self.lane_break_playing() {
                    self.start_new_run(self.run.mode);
                }
                self.demo_timer = 2.5;
            }
            RunPhase::Playing => match self.sim.phase {
                Phase::Aiming => {
                    // Pick recommended ball at stage start
                    if self.meter.stage() == TapStage::Position {
                        let rec = self.sim.stage.recommended_ball();
                        if self.sim.selected_ball != rec {
                            self.select_ball(rec);
                        }
                    }
                    let target_x = match self.sim.stage {
                        StageId::FrostyTwinSplit | StageId::CandyLaunchCarnival => 0.52,
                        StageId::ColossusColiseum => -0.40,
                        _ => 0.0,
                    };
                    let ready = match self.meter.stage() {
                        TapStage::Position => (self.meter.current_x() - target_x).abs() < 0.12,
                        TapStage::Direction => self.meter.current_angle().abs() < 0.06,
                        TapStage::Spin => self.meter.current_spin().abs() < 0.25,
                        TapStage::Power => {
                            // Let go only when the aim guide shows this throw reaching the rack
                            // (moving gifts and gates open and shut), or when patience runs out.
                            self.demo_patience -= dt;
                            self.meter.current_power() > 0.82
                                && (self.demo_patience <= 0.0
                                    || self.sim.preview_trajectory(self.meter.preview_command()).end
                                        == AimPreviewEnd::ElfImpact)
                        }
                    };
                    if ready {
                        if self.meter.stage() == TapStage::Power {
                            self.demo_patience = DEMO_PATIENCE_SECS;
                        }
                        self.handle_primary_tap(now_ms);
                        self.demo_timer = 0.28;
                    }
                }
                Phase::Rolling => {
                    if self.sim.can_trigger_power() {
                        let trigger_z = match self.sim.selected_ball {
                            BallKind::TripleSplit => self.sim.layout.head_pin_z + 4.2,
                            BallKind::CrackerBomb => self.sim.layout.head_pin_z + 0.5,
                            BallKind::Avalanche => self.sim.layout.head_pin_z + 1.1,
                            BallKind::StarPinball => self.sim.layout.head_pin_z + 3.4,
                            BallKind::BlackHole => self.sim.layout.head_pin_z - self.sim.layout.deck_depth() * 0.30,
                            BallKind::JumboJingle => self.sim.layout.head_pin_z + 1.6,
                        };
                        if let Some(b) = self.sim.primary_ball()
                            && b.pos.z <= trigger_z
                        {
                            self.handle_primary_tap(now_ms);
                            self.demo_timer = 0.5;
                        }
                    }
                }
                Phase::Result => {
                    self.advance_after_result();
                    self.demo_timer = 0.9;
                }
            },
        }
    }

    fn frame(&mut self, t_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((t_ms - prev) * 0.001) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(t_ms);
        let dt = raw_dt.clamp(0.0, 0.05);

        self.step_demo_autopilot(dt, t_ms);

        // Hitstop freeze-frame for punchy bomb/Kingpin impact crunch
        let sim_dt = if self.hitstop_timer > 0.0 {
            self.hitstop_timer = (self.hitstop_timer - dt).max(0.0);
            dt * 0.14
        } else {
            dt
        };

        if self.sim.phase == Phase::Aiming && self.run.phase == RunPhase::Playing {
            self.meter.advance_with_speed(dt, self.run.meter_speed_mult());
            self.sim.set_start_x(self.meter.current_x());
        }

        self.timestep.advance(sim_dt, |step_dt| {
            self.sim.step(step_dt);
        });

        let events = self.sim.drain_events();
        self.process_sim_events(events);

        // Rolling rumble audio
        let max_ground_speed = self
            .sim
            .balls
            .iter()
            .filter(|b| b.grounded && !b.fell_out && b.pos.z > self.sim.layout.deck_end_z - 0.5)
            .map(|b| Vec3::new(b.vel.x, 0.0, b.vel.z).length())
            .fold(0.0_f32, f32::max);
        let rolling_active = self.sim.phase == Phase::Rolling && max_ground_speed > 0.6;
        self.audio
            .set_roll_rumble((max_ground_speed / 14.0).clamp(0.0, 1.0), rolling_active);

        // Chatter & elf panic triggers
        self.chatter.tick(dt);
        let standing: Vec<(usize, ElfKind)> = self
            .sim
            .elves
            .iter()
            .filter(|e| !e.removed && !e.knocked)
            .map(|e| (e.id, e.kind))
            .collect();
        if self.sim.phase == Phase::Aiming && self.run.phase == RunPhase::Playing {
            self.chatter.maybe_idle_quip(&standing);
        } else if self.sim.phase == Phase::Rolling {
            let head_z = self.sim.layout.head_pin_z;
            let approaching = self
                .sim
                .balls
                .iter()
                .any(|b| !b.in_gutter && !b.fell_out && b.pos.z < head_z + 3.6 && b.pos.z > head_z - 0.8);
            if approaching && let Some((eid, ekind)) = self.chatter.trigger_panic(&standing) {
                self.audio.play_elf_panic(profile_for(eid, ekind).voice_pitch);
            }
        }

        // Record roll when sim settles into Result
        if self.sim.phase == Phase::Result && !self.roll_recorded {
            self.roll_recorded = true;
            let stats = self.sim.compute_roll_style_stats();
            let report = self.run.record_roll(&stats);
            self.on_roll_recorded(&report, &standing);
            self.last_report = Some(report);
            self.sync_overlays();
            self.sync_hud(true);
        }
        // The end screen waits for the lane to finish falling.
        if self.sim.lane_broken && !self.last_end_visible && !self.lane_break_playing() {
            self.sync_overlays();
            self.sync_hud(true);
        }

        self.update_particles(dt);
        self.update_camera(dt);
        let view_proj = self.render_scene();
        self.sync_bubbles(&view_proj);
        self.sync_hud(false);
    }

    fn process_sim_events(&mut self, events: Vec<SimEvent>) {
        for ev in events {
            match ev {
                SimEvent::BallLanded { intensity } => {
                    self.audio.play_wood_thump(intensity);
                }
                SimEvent::BallElfHit {
                    intensity,
                    elf_id,
                    elf_kind,
                } => {
                    let pitch = profile_for(elf_id, elf_kind).voice_pitch;
                    self.audio.play_pin_hit(intensity, pitch, true);
                    self.chatter.trigger_hit_yelp(elf_id, elf_kind);
                    if let Some(elf) = self.sim.elves.get(elf_id) {
                        self.spawn_burst(elf.com, [1.0, 0.92, 0.55], 8, 4.2);
                    }
                    if intensity > 0.72 {
                        self.cam_shake = self.cam_shake.max(0.11 * intensity);
                    }
                }
                SimEvent::ElfElfHit { intensity } => {
                    let jitter = self.fx_rng.range_f32(-0.4, 0.4);
                    self.audio.play_pin_hit(intensity * 0.85, jitter, false);
                }
                SimEvent::RailBank { intensity, pos } => {
                    self.audio.play_bumper_boing(intensity);
                    self.spawn_burst(pos, [1.0, 0.38, 0.52], 10, 4.5);
                    self.cam_shake = self.cam_shake.max(0.06);
                }
                SimEvent::EdgeSave { pos } => {
                    self.audio.play_bumper_boing(0.95);
                    self.spawn_shockwave(pos, 1.1, [1.0, 0.86, 0.24], 0.30);
                    self.spawn_burst(pos, [1.0, 0.88, 0.28], 18, 5.4);
                    self.cam_shake = self.cam_shake.max(0.08);
                }
                SimEvent::BumperHit { intensity, pos } => {
                    self.audio.play_bumper_boing(intensity);
                    self.spawn_burst(pos, [0.42, 0.96, 1.0], 12, 5.2);
                    self.cam_shake = self.cam_shake.max(0.08);
                }
                SimEvent::BoostPad { pos } => {
                    self.audio.play_boost_whoosh();
                    self.spawn_burst(pos, [0.32, 0.96, 1.0], 14, 5.0);
                }
                SimEvent::SpringPadBounce { pos } => {
                    self.audio.play_ramp_launch();
                    self.spawn_shockwave(pos, 1.2, [0.20, 0.95, 0.58], 0.32);
                    self.spawn_burst(pos, [0.22, 0.96, 0.62], 18, 5.6);
                }
                SimEvent::RampLaunch { pos } => {
                    self.audio.play_ramp_launch();
                    self.spawn_burst(pos, [1.0, 0.52, 0.78], 14, 5.5);
                }
                SimEvent::PowerTriggered { kind, pos, .. } => match kind {
                    BallKind::TripleSplit => {
                        self.audio.play_chimney_chime(5, true);
                        self.spawn_shockwave(pos, 1.5, [0.28, 0.88, 1.0], 0.36);
                        self.spawn_burst(pos, [0.32, 0.90, 1.0], 22, 6.5);
                    }
                    BallKind::Avalanche => {
                        self.audio.play_avalanche();
                        self.hitstop_timer = 0.04;
                        self.cam_shake = self.cam_shake.max(0.20);
                    }
                    BallKind::CrackerBomb => {
                        self.audio.play_explosion();
                        self.hitstop_timer = 0.05;
                        self.cam_shake = self.cam_shake.max(0.24);
                    }
                    BallKind::StarPinball => {
                        self.audio.play_boost_whoosh();
                        self.spawn_shockwave(pos, 1.3, [1.0, 0.88, 0.28], 0.32);
                        self.spawn_burst(pos, [1.0, 0.88, 0.28], 20, 6.2);
                    }
                    BallKind::BlackHole => {
                        self.audio.play_boost_whoosh();
                        self.hitstop_timer = 0.05;
                        self.cam_shake = self.cam_shake.max(0.14);
                    }
                    BallKind::JumboJingle => {
                        self.audio.play_ramp_launch();
                        self.audio.play_chimney_chime(3, true);
                        self.spawn_burst(pos, [1.0, 0.30, 0.36], 26, 6.8);
                        self.spawn_burst(pos, [1.0, 0.88, 0.28], 18, 6.0);
                        self.cam_shake = self.cam_shake.max(0.22);
                    }
                },
                SimEvent::GravityWellOpened { pos, radius } => {
                    self.audio.play_avalanche();
                    self.spawn_shockwave(pos, radius, [0.66, 0.36, 1.0], 0.95);
                    self.spawn_burst(pos, [0.72, 0.42, 1.0], 24, 5.0);
                }
                SimEvent::GravityWellCollapsed { pos, radius } => {
                    self.audio.play_explosion();
                    self.spawn_shockwave(pos, radius * 1.3, [0.80, 0.50, 1.0], 0.50);
                    self.spawn_burst(pos, [0.74, 0.44, 1.0], 34, 8.4);
                    self.spawn_burst(pos, [1.0, 0.56, 0.86], 22, 7.2);
                    self.cam_shake = self.cam_shake.max(0.30);
                    self.hitstop_timer = self.hitstop_timer.max(0.06);
                }
                SimEvent::PopcornPop { pos, radius } => {
                    self.audio.play_bumper_boing(0.8);
                    self.spawn_shockwave(pos, radius, [1.0, 0.94, 0.62], 0.26);
                    self.spawn_burst(pos, [1.0, 0.96, 0.70], 10, 5.6);
                    self.cam_shake = self.cam_shake.max(0.08);
                }
                SimEvent::PartingGift { pos, radius } => {
                    self.audio.play_explosion();
                    self.spawn_shockwave(pos, radius, [0.30, 0.95, 0.52], 0.44);
                    self.spawn_burst(pos, [0.30, 0.95, 0.52], 26, 7.4);
                    self.spawn_burst(pos, [1.0, 0.26, 0.30], 18, 6.6);
                    self.cam_shake = self.cam_shake.max(0.22);
                }
                SimEvent::LaneBroken => {
                    self.audio.play_avalanche();
                    self.audio.play_explosion();
                    self.audio.play_fanfare(FanfareKind::Strike);
                    let layout = self.sim.layout;
                    let (cx, cy) = (layout.pin_deck_x(), layout.deck_y() + 0.4);
                    for k in 0..5 {
                        let z = layout.head_pin_z - layout.deck_depth() * (k as f32 / 4.0);
                        let x = cx + (k as f32 - 2.0) * layout.deck_half_width() * 0.3;
                        self.spawn_burst(Vec3::new(x, cy, z), [1.0, 0.70, 0.24], 30, 9.0);
                        self.spawn_burst(Vec3::new(-x, cy, z), [1.0, 0.30, 0.26], 20, 8.0);
                    }
                    self.cam_shake = 0.55;
                    self.hitstop_timer = 0.12;
                }
                SimEvent::CrackerExploded { pos, radius } => {
                    self.audio.play_explosion();
                    self.spawn_shockwave(pos, radius, [1.0, 0.44, 0.20], 0.40);
                    self.spawn_burst(pos, [1.0, 0.78, 0.22], 22, 6.8);
                    self.spawn_burst(pos, [1.0, 0.24, 0.28], 14, 6.2);
                    self.cam_shake = self.cam_shake.max(0.20);
                    self.hitstop_timer = self.hitstop_timer.max(0.036);
                }
                SimEvent::BombExploded { pos, radius } => {
                    self.audio.play_explosion();
                    self.spawn_shockwave(pos, radius, [1.0, 0.34, 0.24], 0.46);
                    self.spawn_burst(pos, [1.0, 0.86, 0.26], 28, 7.6);
                    self.spawn_burst(pos, [1.0, 0.26, 0.36], 20, 6.8);
                    self.cam_shake = self.cam_shake.max(0.24);
                    self.hitstop_timer = self.hitstop_timer.max(0.048);
                }
                SimEvent::ShockwaveSlam { pos, radius } => {
                    self.audio.play_wood_thump(1.0);
                    self.spawn_shockwave(pos, radius, [0.76, 0.94, 1.0], 0.42);
                    self.spawn_burst(pos, [0.92, 0.98, 1.0], 24, 6.5);
                    self.cam_shake = self.cam_shake.max(0.20);
                }
                SimEvent::KingpinArmorCrack { pos } => {
                    self.audio.play_bumper_boing(1.0);
                    self.spawn_shockwave(pos, 1.6, [0.68, 0.36, 1.0], 0.36);
                    self.spawn_burst(pos, [0.78, 0.42, 1.0], 22, 6.0);
                    self.cam_shake = self.cam_shake.max(0.16);
                }
                SimEvent::KingpinCrownPop { pos, giant } => {
                    self.audio.play_chimney_chime(6, true);
                    self.spawn_burst(pos, [1.0, 0.88, 0.24], 26, 6.4);
                    self.flying_crown = Some(FlyingCrown {
                        scale: if giant { colossus_crown_scale() } else { 1.0 },
                        pos,
                        vel: Vec3::new(self.fx_rng.range_f32(-1.6, 1.6), 4.8, -1.8),
                        rot: Quat::IDENTITY,
                        ang_vel: Vec3::new(6.5, 9.0, 5.0),
                        ttl: 3.2,
                    });
                    self.cam_shake = self.cam_shake.max(0.18);
                }
                SimEvent::KingpinDown { pos, giant } => {
                    let big = if giant { 1.7 } else { 1.0 };
                    self.audio.play_fanfare(FanfareKind::Strike);
                    if giant {
                        self.audio.play_avalanche();
                    }
                    self.spawn_shockwave(pos, 2.8 * big, [1.0, 0.86, 0.24], 0.55 * big);
                    self.spawn_burst(pos, [1.0, 0.86, 0.24], 38, 8.2 * big);
                    self.spawn_burst(pos, [0.72, 0.38, 1.0], 26, 7.4 * big);
                    self.cam_shake = self.cam_shake.max(0.28 * big);
                    self.hitstop_timer = 0.06 * big;
                }
                SimEvent::GutterEntered => {
                    self.audio.play_wood_thump(0.35);
                }
                SimEvent::FallOut { pos } => {
                    self.audio.play_wood_thump(0.85);
                    self.spawn_burst(pos, [0.56, 0.88, 1.0], 18, 4.8);
                    self.cam_shake = self.cam_shake.max(0.10);
                }
            }
        }
    }

    fn on_roll_recorded(&mut self, report: &RollReport, standing: &[(usize, ElfKind)]) {
        if self.best_score.is_none_or(|b| self.run.score > b) {
            self.best_score = Some(self.run.score);
            save_best_score(&self.window, self.run.mode, self.run.score);
        }

        if report.is_strike {
            self.audio.play_fanfare(FanfareKind::Strike);
            let center = Vec3::new(
                self.sim.layout.pin_deck_x(),
                self.sim.layout.deck_y() + 0.8,
                self.sim.layout.head_pin_z - 0.8,
            );
            self.spawn_burst(center, [1.0, 0.86, 0.24], 34, 7.2);
            self.spawn_burst(center, [0.32, 0.94, 0.84], 24, 6.6);
        } else if report.is_spare {
            self.audio.play_fanfare(FanfareKind::Spare);
        } else if report.is_gutter || report.is_fall_out {
            self.audio.play_fanfare(FanfareKind::Gutter);
            if let Some((eid, ekind)) = self.chatter.trigger_gutter_taunt(standing) {
                self.audio.play_elf_giggle(profile_for(eid, ekind).voice_pitch);
            }
        }
        if report.lane_broken {
            // Two hundred elves was one rack too many: the lane gives way under the lot.
            self.sim.break_lane();
        } else if matches!(report.next_phase, RunPhase::Victory | RunPhase::GameOver) {
            self.audio.play_fanfare(FanfareKind::GameOver);
        }
    }

    fn spawn_burst(&mut self, center: Vec3, color: [f32; 3], count: usize, speed: f32) {
        for _ in 0..count {
            let a = self.fx_rng.range_f32(0.0, std::f32::consts::TAU);
            let s = self.fx_rng.range_f32(0.35, 1.0) * speed;
            let vy = self.fx_rng.range_f32(1.4, speed * 0.92);
            let ttl = self.fx_rng.range_f32(0.45, 0.95);
            self.fx.push(FxParticle {
                pos: center,
                vel: Vec3::new(a.cos() * s, vy, a.sin() * s),
                color,
                scale: self.fx_rng.range_f32(0.75, 1.45),
                ttl,
                max_ttl: ttl,
                gravity: 9.2,
                spin_phase: self.fx_rng.range_f32(0.0, std::f32::consts::TAU),
            });
        }
        if self.fx.len() > 420 {
            let excess = self.fx.len() - 420;
            self.fx.drain(0..excess);
        }
    }

    fn spawn_shockwave(&mut self, pos: Vec3, max_radius: f32, color: [f32; 3], duration: f32) {
        let floor_y = self.sim.surface_y_for_shadow(pos.x, pos.z);
        self.shockwaves.push(ShockwaveFx {
            pos: Vec3::new(pos.x, floor_y + 0.04, pos.z),
            max_radius,
            color,
            age: 0.0,
            duration,
        });
    }

    fn update_particles(&mut self, dt: f32) {
        let elapsed = self.sim.elapsed;
        for flake in &mut self.snow {
            flake.pos.y -= flake.fall_speed * dt;
            flake.pos.x += (elapsed * 0.9 + flake.drift_phase).sin() * 0.25 * dt;
            if flake.pos.y < self.sim.layout.yonder_floor_y() - 0.5 {
                flake.pos.y = 8.4;
            }
        }

        // Colored trail sparks behind every rolling ball!
        if self.sim.phase == Phase::Rolling {
            self.trail_timer -= dt;
            if self.trail_timer <= 0.0 {
                self.trail_timer = 0.028;
                let balls_copy: Vec<(Vec3, BallKind, f32)> = self
                    .sim
                    .balls
                    .iter()
                    .filter(|b| b.vel.length() > 2.0 && b.pos.z > self.sim.layout.deck_end_z - 2.0)
                    .map(|b| (b.pos, b.kind, b.radius))
                    .collect();
                for (pos, kind, r) in balls_copy {
                    self.fx.push(FxParticle {
                        pos: pos - Vec3::new(0.0, r * 0.35, -0.05),
                        vel: Vec3::new(
                            self.fx_rng.range_f32(-0.5, 0.5),
                            self.fx_rng.range_f32(0.3, 1.1),
                            self.fx_rng.range_f32(0.2, 0.8),
                        ),
                        color: kind.trail_rgb(),
                        scale: 0.72,
                        ttl: 0.34,
                        max_ttl: 0.34,
                        gravity: 2.2,
                        spin_phase: self.fx_rng.range_f32(0.0, std::f32::consts::TAU),
                    });
                }
            }
        }

        for p in &mut self.fx {
            p.ttl -= dt;
            p.vel.y -= p.gravity * dt;
            p.pos += p.vel * dt;
        }
        self.fx.retain(|p| p.ttl > 0.0);

        for sw in &mut self.shockwaves {
            sw.age += dt;
        }
        self.shockwaves.retain(|sw| sw.age < sw.duration);

        if let Some(crown) = &mut self.flying_crown {
            crown.ttl -= dt;
            crown.vel.y -= 10.5 * dt;
            crown.pos += crown.vel * dt;
            let floor_y = self.sim.surface_y_for_shadow(crown.pos.x, crown.pos.z) + 0.05;
            if crown.pos.y < floor_y {
                crown.pos.y = floor_y;
                crown.vel.y = (-crown.vel.y * 0.35).max(0.0);
                crown.vel.x *= 0.72;
                crown.vel.z *= 0.72;
            }
            let w = crown.ang_vel.length();
            if w > 1e-4 {
                crown.rot = (Quat::from_axis_angle(crown.ang_vel / w, w * dt) * crown.rot).normalize();
            }
            if crown.ttl <= 0.0 {
                self.flying_crown = None;
            }
        }
    }

    fn update_camera(&mut self, dt: f32) {
        let layout = self.sim.layout;
        let deck_x = layout.pin_deck_x();
        let deck_y = layout.deck_y();
        // Stadium decks are wider and deeper than a lane: back off far enough to see all of one.
        let extra_w = layout.deck_half_width() - crate::sim::LANE_HALF_WIDTH;
        let extra_d = (layout.deck_depth() - 2.2).max(0.0);
        let pull = extra_w * 1.15 + extra_d * 0.42;

        let (desired_pos, desired_target) = match self.sim.phase {
            Phase::Aiming => {
                let bx = self.sim.primary_ball().map(|b| b.pos.x).unwrap_or(0.0);
                let pos = Vec3::new(bx * 0.36, 2.20, 5.30);
                let tgt = Vec3::new(deck_x * 0.25 + bx * 0.16, deck_y * 0.35 - 0.35, -3.50);
                (pos, tgt)
            }
            Phase::Rolling => {
                // Follow centroid of active balls, pulling back when multi-ball splits fan wide!
                let mut sum = Vec3::ZERO;
                let mut count = 0.0_f32;
                let mut max_spread = 0.0_f32;
                for b in &self.sim.balls {
                    if b.pos.z > layout.deck_end_z - 3.5 {
                        sum += b.pos;
                        count += 1.0;
                    }
                }
                let focus = if count > 0.0 {
                    sum / count
                } else {
                    Vec3::new(deck_x, deck_y + 0.3, layout.head_pin_z)
                };
                if self.sim.balls.len() > 1 {
                    for b in &self.sim.balls {
                        max_spread = max_spread.max((b.pos.x - focus.x).abs());
                    }
                }
                let spread_pull = (max_spread * 1.4).clamp(0.0, 2.0);
                // The pull-back for a stadium deck eases in over the last stretch before the rack.
                let near_deck = ((layout.head_pin_z + 9.0 - focus.z) / 6.0).clamp(0.0, 1.0);
                let deck_pull = pull * near_deck;
                let clamped_z = focus.z.max(layout.head_pin_z + 2.4 + deck_pull * 0.75);
                let cam_z = (clamped_z + 4.2 + spread_pull).min(4.2);
                let cam_y = (focus.y + 1.95 + spread_pull * 0.45 + deck_pull * 0.62).max(deck_y + 1.85);
                let cam_x = focus.x * 0.55;
                let tgt = Vec3::new(
                    focus.x * 0.45 + deck_x * 0.55,
                    deck_y + 0.42,
                    (focus.z - 4.4).max(layout.head_pin_z - 1.2 - extra_d * 0.35),
                );
                (Vec3::new(cam_x, cam_y, cam_z), tgt)
            }
            Phase::Result if self.sim.lane_broken => {
                // Step right back and look down into the hole where the lane was.
                let t = (self.sim.break_clock / LANE_BREAK_SHOW_SECS).clamp(0.0, 1.0);
                let pos = Vec3::new(
                    deck_x + 1.2,
                    deck_y + 3.4 + pull * 0.7 + t * 1.2,
                    layout.head_pin_z + 6.4 + pull * 0.8,
                );
                let tgt = Vec3::new(deck_x, deck_y - 0.4 - t * 1.6, layout.head_pin_z - 0.8 - extra_d * 0.4);
                (pos, tgt)
            }
            Phase::Result => {
                let pos = Vec3::new(
                    deck_x + 0.45,
                    deck_y + 2.45 + pull * 0.62,
                    layout.head_pin_z + 5.2 + pull * 0.75,
                );
                let tgt = Vec3::new(deck_x, deck_y + 0.38, layout.head_pin_z - 0.8 - extra_d * 0.35);
                (pos, tgt)
            }
        };

        let lerp_t = (1.0 - (-dt * 6.5).exp()).clamp(0.0, 1.0);
        self.cam_pos = self.cam_pos.lerp(desired_pos, lerp_t);
        self.cam_target = self.cam_target.lerp(desired_target, lerp_t);
        self.cam_shake = (self.cam_shake - dt * 0.65).max(0.0);
    }

    fn render_scene(&mut self) -> Mat4 {
        let dpr = self.window.device_pixel_ratio().clamp(1.0, 2.0);
        let cw = (self.canvas.client_width().max(1) as f64 * dpr).round() as u32;
        let ch = (self.canvas.client_height().max(1) as f64 * dpr).round() as u32;
        if self.canvas.width() != cw || self.canvas.height() != ch {
            self.canvas.set_width(cw);
            self.canvas.set_height(ch);
        }

        let aspect = (cw as f32) / (ch.max(1) as f32);
        let fov = if aspect < 0.85 {
            56.0_f32.to_radians()
        } else {
            47.0_f32.to_radians()
        };
        let shake_offset = if self.cam_shake > 0.001 {
            let t = self.sim.elapsed * 55.0;
            Vec3::new(t.sin(), (t * 1.37).cos(), 0.0) * self.cam_shake
        } else {
            Vec3::ZERO
        };
        let eye = self.cam_pos + shake_offset;
        let view = glam::camera::rh::view::look_at_mat4(eye, self.cam_target, Vec3::Y);
        let proj = glam::camera::rh::proj::opengl::perspective(fov, aspect, 0.1, 80.0);
        let view_proj = proj * view;

        let env = self.sim.stage.lighting();
        self.renderer
            .begin_frame_env(cw as i32, ch as i32, &env, view_proj, eye);

        let bundle = self.stage_bundle();
        let broken = self.sim.lane_broken;
        self.renderer
            .draw_mesh(&bundle.world, Mat4::IDENTITY, [1.0, 1.0, 1.0], 0.24, 0.0);
        // A breakable lane is drawn piece by piece; once it breaks the pieces drop out one after
        // another, back of the deck first, each tumbling about its own middle.
        let piece_count = bundle.chunks.len().max(1) as f32;
        for (i, (mesh, pivot)) in bundle.chunks.iter().enumerate() {
            let model = if broken {
                let delay = (piece_count - 1.0 - i as f32) * (1.5 / piece_count);
                let t = (self.sim.break_clock - delay).max(0.0);
                let drop = 0.5 * 11.0 * t * t;
                if drop > 40.0 {
                    continue;
                }
                let seed = i as f32 * 2.399;
                let axis = Vec3::new(seed.sin(), 0.25 * (seed * 1.7).cos(), (seed * 0.6).cos()).normalize_or(Vec3::X);
                let spin = Quat::from_axis_angle(axis, t * (1.3 + 0.9 * (seed * 3.1).sin().abs()));
                Mat4::from_translation(*pivot - Vec3::Y * drop)
                    * Mat4::from_quat(spin)
                    * Mat4::from_translation(-*pivot)
            } else {
                Mat4::IDENTITY
            };
            self.renderer.draw_mesh(mesh, model, [1.0, 1.0, 1.0], 0.24, 0.0);
        }
        if !broken {
            self.renderer
                .draw_mesh(&bundle.lights, Mat4::IDENTITY, [1.0, 1.0, 1.0], 0.0, 0.95);
        }
        self.renderer
            .draw_translucent(&bundle.aurora, Mat4::IDENTITY, [1.0, 1.0, 1.0], 0.95, 0.34);

        // Draw Tactical Partial Bank Rails (only where the stage actually has bank-shot walls!)
        if let Some(rails) = &bundle.rails
            && !broken
        {
            self.renderer
                .draw_mesh(rails, Mat4::IDENTITY, [1.0, 1.0, 1.0], 0.35, 0.08);
        }

        // Draw Live Rocking Seesaw Deck synced to simulation clock!
        let layout = self.sim.layout;
        let elapsed = self.sim.elapsed;
        let h_clock = self.sim.hazard_clock();
        if let (Some(seesaw_mesh), Some((z_start, z_end, slope))) = (&bundle.seesaw, layout.seesaw_state(h_clock)) {
            let z_mid = 0.5 * (z_start + z_end);
            let cx = layout.center_x(z_mid);
            let by = layout.base_elevation(z_mid).0;
            let tilt_angle = slope.atan();
            let m = Mat4::from_translation(Vec3::new(cx, by, z_mid)) * Mat4::from_rotation_z(tilt_angle);
            self.renderer.draw_mesh(seesaw_mesh, m, [1.0, 1.0, 1.0], 0.28, 0.05);
        }

        // Draw Animated Crosswind Streaks across Wind Zones so players can visually read gusts!
        for wz in &self.sim.wind_zones {
            let fx = wz.force_x(0.5 * (wz.z_start + wz.z_end), h_clock);
            let dir_sign = if fx >= 0.0 { 1.0_f32 } else { -1.0_f32 };
            let speed = fx.abs() * 1.45;
            for i in 0..8 {
                let frac_z = (i as f32 + 0.5) / 8.0;
                let z = wz.z_start + (wz.z_end - wz.z_start) * frac_z;
                let cx = layout.center_x(z);
                let by = layout.base_elevation(z).0;
                let phase = ((elapsed * speed + i as f32 * 0.67).rem_euclid(2.6)) - 1.3;
                let x = cx + phase * dir_sign;
                let y = by + 0.24 + (i % 3) as f32 * 0.14;
                let alpha = (1.0 - (phase.abs() / 1.35)).clamp(0.24, 0.78);
                let m = Mat4::from_translation(Vec3::new(x, y, z)) * Mat4::from_scale(Vec3::new(dir_sign, 1.0, 1.0));
                self.renderer
                    .draw_translucent(&self.hazard_meshes.wind_streak, m, [0.72, 0.96, 1.0], 0.95, alpha);
            }
        }

        // Draw Interactive Hazards (Bumpers, Orbiters, Gifts, Sliding Gates, Boosts, Spring Pads)
        for h in self.sim.hazards.iter().filter(|_| !broken) {
            let (hx, hz) = h.world_pos_xz(&layout, h_clock);
            let hy = layout.sample_surface_at(hx, hz, &self.sim.moguls, h_clock).0;
            let pos = Vec3::new(hx, hy, hz);
            match h.kind {
                HazardKind::PeppermintBumper => {
                    let m = Mat4::from_translation(pos) * Mat4::from_rotation_y(elapsed * 1.4);
                    self.renderer
                        .draw_mesh(&self.hazard_meshes.peppermint_bumper, m, [1.0, 1.0, 1.0], 0.38, 0.05);
                }
                HazardKind::CrystalBumper => {
                    let m = Mat4::from_translation(pos) * Mat4::from_rotation_y(elapsed * 0.9);
                    self.renderer
                        .draw_mesh(&self.hazard_meshes.crystal_bumper, m, [1.0, 1.0, 1.0], 0.65, 0.16);
                }
                HazardKind::OrbitBumper => {
                    let m = Mat4::from_translation(pos) * Mat4::from_rotation_y(elapsed * 3.2);
                    self.renderer
                        .draw_mesh(&self.hazard_meshes.orbit_bumper, m, [1.0, 1.0, 1.0], 0.45, 0.22);
                }
                HazardKind::MovingGift => {
                    let bob = (elapsed * 4.0).sin().abs() * 0.04;
                    let m = Mat4::from_translation(pos + Vec3::new(0.0, bob, 0.0));
                    self.renderer
                        .draw_mesh(&self.hazard_meshes.moving_gift, m, [1.0, 1.0, 1.0], 0.25, 0.05);
                }
                HazardKind::SlidingGate => {
                    let m = Mat4::from_translation(pos) * Mat4::from_scale(Vec3::new(h.radius, 1.0, 1.0));
                    self.renderer
                        .draw_mesh(&self.hazard_meshes.sliding_gate, m, [1.0, 1.0, 1.0], 0.30, 0.14);
                }
                HazardKind::TurboBoost => {
                    let m = Mat4::from_translation(pos);
                    self.renderer
                        .draw_mesh(&self.hazard_meshes.turbo_boost, m, [1.0, 1.0, 1.0], 0.20, 0.52);
                }
                HazardKind::SpringPad => {
                    let pulse = 1.0 + (elapsed * 7.0).sin() * 0.08;
                    let m = Mat4::from_translation(pos) * Mat4::from_scale(Vec3::new(1.0, pulse, 1.0));
                    self.renderer
                        .draw_mesh(&self.hazard_meshes.spring_pad, m, [1.0, 1.0, 1.0], 0.35, 0.30);
                }
            }
        }

        // Aim guide: the whole path this throw takes if launched now, bounces and all, ending in a
        // bullseye on the first elf it reaches or a red X where the throw is lost.
        if self.sim.phase == Phase::Aiming && self.run.phase == RunPhase::Playing {
            let preview = self.sim.preview_trajectory(self.meter.preview_command());
            let accent = self.sim.selected_ball.trail_rgb();
            let white = [1.0, 1.0, 1.0];
            for pair in preview.points.windows(2) {
                let dir = pair[1] - pair[0];
                let yaw = dir.x.atan2(dir.z);
                // Tilt each dash along the path so it lies on slopes and ramps and follows jumps.
                let pitch = dir.y.atan2(Vec3::new(dir.x, 0.0, dir.z).length());
                let xform =
                    Mat4::from_translation(pair[0]) * Mat4::from_rotation_y(yaw) * Mat4::from_rotation_x(-pitch);
                self.renderer
                    .draw_mesh(&self.aim_guides.dash_outer, xform, white, 0.0, 0.25);
                self.renderer
                    .draw_mesh(&self.aim_guides.dash_inner, xform, accent, 0.0, 0.92);
            }
            for &bounce in &preview.bounces {
                let xform = Mat4::from_translation(bounce) * Mat4::from_scale(Vec3::splat(0.6));
                self.renderer
                    .draw_mesh(&self.aim_guides.target_outer, xform, white, 0.0, 0.30);
                self.renderer
                    .draw_mesh(&self.aim_guides.target_inner, xform, white, 0.0, 0.95);
            }
            if let Some(&end_pt) = preview.points.last() {
                let pulse = 1.0 + (elapsed * 6.0).sin() * 0.09;
                let xform = Mat4::from_translation(end_pt) * Mat4::from_scale(Vec3::splat(pulse));
                if preview.end.is_miss() {
                    self.renderer
                        .draw_mesh(&self.aim_guides.miss_outer, xform, white, 0.0, 0.30);
                    self.renderer
                        .draw_mesh(&self.aim_guides.miss_inner, xform, white, 0.0, 0.95);
                } else if preview.end == AimPreviewEnd::ElfImpact {
                    self.renderer
                        .draw_mesh(&self.aim_guides.target_outer, xform, white, 0.0, 0.30);
                    self.renderer
                        .draw_mesh(&self.aim_guides.target_inner, xform, accent, 0.0, 0.95);
                }
            }
        }

        // Draw All Elves (Regular, Dodger, Heavy Baker, Cracker, Giant Kingpin Boss!)
        let lead_ball_pos = self
            .sim
            .primary_ball()
            .map(|b| b.pos)
            .unwrap_or(Vec3::new(0.0, 0.2, BALL_START_Z));
        let rolling = self.sim.phase == Phase::Rolling;
        let panic_zone = rolling
            && self.sim.balls.iter().any(|b| {
                !b.in_gutter && !b.fell_out && b.pos.z < layout.head_pin_z + 4.2 && b.pos.z > layout.deck_end_z
            });
        let taunt_mode =
            self.sim.phase == Phase::Result && self.last_report.as_ref().is_some_and(|r| r.is_gutter || r.is_fall_out);

        for elf in &self.sim.elves {
            if elf.removed {
                continue;
            }
            let mood = if taunt_mode {
                ElfMood::Taunt
            } else if panic_zone {
                ElfMood::Panic
            } else {
                ElfMood::Idle
            };

            let mesh = match elf.kind {
                ElfKind::Regular => &self.regular_elf_meshes[(elf.variant as usize) % 3],
                ElfKind::Dodger => &self.dodger_elf_mesh,
                ElfKind::Heavy => &self.heavy_elf_mesh,
                ElfKind::Cracker => &self.cracker_elf_mesh,
                ElfKind::Kingpin => &self.kingpin_elf_mesh,
                ElfKind::Colossus => &self.colossus_elf_mesh,
            };

            let body_mat = elf_body_matrix(elf, elapsed, mood, lead_ball_pos, rolling);
            let (l_rot, r_rot) = elf_arm_rotations(elf, elapsed, mood);
            let scale = elf.kind.visual_scale();
            let left_mat = body_mat * Mat4::from_translation(LEFT_SHOULDER * scale) * Mat4::from_quat(l_rot);
            let right_mat = body_mat * Mat4::from_translation(RIGHT_SHOULDER * scale) * Mat4::from_quat(r_rot);

            let shadow_y = self.sim.surface_y_for_shadow(elf.com.x, elf.com.z);
            self.renderer.draw_shadow(&mesh.body, body_mat, shadow_y);

            // Tint Golden VIP elves radiant gold, and flash Cracker elves when their fuse is burning!
            let (tint, emissive) = if elf.cracker_fuse.is_some() {
                let flash = if ((elapsed * 32.0).sin()) > 0.0 { 0.85 } else { 0.15 };
                ([1.0, 0.92, 0.45], flash)
            } else if elf.is_golden {
                ([1.15, 0.96, 0.34], 0.30)
            } else {
                ([1.0, 1.0, 1.0], 0.02)
            };

            self.renderer.draw_mesh(&mesh.body, body_mat, tint, 0.20, emissive);
            self.renderer.draw_mesh(&mesh.left_arm, left_mat, tint, 0.18, emissive);
            self.renderer
                .draw_mesh(&mesh.right_arm, right_mat, tint, 0.18, emissive);

            // Detachable Golden Crown on the Giant Kingpin while his armor is intact!
            if elf.kind.is_boss() && elf.armor > 0 {
                let crown_scale = if elf.kind == ElfKind::Colossus {
                    colossus_crown_scale()
                } else {
                    1.0
                };
                let crown_mat = body_mat
                    * Mat4::from_translation(Vec3::new(0.0, 0.635 * scale, 0.0))
                    * Mat4::from_scale(Vec3::splat(crown_scale));
                self.renderer
                    .draw_mesh(&self.kingpin_crown_mesh, crown_mat, [1.0, 1.0, 1.0], 0.72, 0.24);
            }
        }

        // Popped flying Kingpin Crown!
        if let Some(crown) = &self.flying_crown {
            let m = Mat4::from_scale_rotation_translation(Vec3::splat(crown.scale), crown.rot, crown.pos);
            self.renderer
                .draw_mesh(&self.kingpin_crown_mesh, m, [1.0, 1.0, 1.0], 0.75, 0.35);
        }

        // Draw ALL Live Bowling Balls (supports 1 to 7 simultaneous rigid-body balls + dynamic Avalanche scaling!)
        for ball in &self.sim.balls {
            let scale = ball.radius / BALL_RADIUS;
            let model = Mat4::from_scale_rotation_translation(Vec3::splat(scale), ball.rot, ball.pos);
            let mesh = &self.ball_meshes[ball.kind as usize];
            let shadow_y = self.sim.surface_y_for_shadow(ball.pos.x, ball.pos.z);
            self.renderer.draw_shadow(mesh, model, shadow_y);

            let emissive = if ball.kind == BallKind::CrackerBomb && !ball.exploded {
                0.15 + ((elapsed * 14.0).sin() * 0.5 + 0.5) * 0.18
            } else if matches!(ball.kind, BallKind::StarPinball | BallKind::BlackHole) {
                0.22
            } else {
                0.06
            };
            self.renderer.draw_mesh(mesh, model, [1.0, 1.0, 1.0], 0.62, emissive);
        }

        // An open Black Hole Bauble well: the core swells, spins up and blinks out on the collapse.
        for well in &self.sim.wells {
            let t = (well.age / well.duration).clamp(0.0, 1.0);
            let size = well.radius * (0.35 + 0.45 * t) * (1.0 + 0.06 * (elapsed * 30.0).sin());
            let spin = Quat::from_rotation_y(elapsed * (5.0 + 14.0 * t)) * Quat::from_rotation_z(0.3);
            let m = Mat4::from_scale_rotation_translation(Vec3::splat(size), spin, well.pos);
            self.renderer
                .draw_mesh(&self.singularity_mesh, m, [1.0, 1.0, 1.0], 0.2, 0.75);
            let ring = well.radius * (1.0 - t);
            let floor = Vec3::new(
                well.pos.x,
                self.sim.surface_y_for_shadow(well.pos.x, well.pos.z) + 0.05,
                well.pos.z,
            );
            let rm = Mat4::from_translation(floor) * Mat4::from_scale(Vec3::new(ring, 1.0, ring));
            self.renderer
                .draw_translucent(&self.shockwave_mesh, rm, [0.66, 0.36, 1.0], 0.95, 0.30 + 0.45 * t);
        }

        // Draw Expanding Translucent 3D Shockwave Rings
        for sw in &self.shockwaves {
            let t = (sw.age / sw.duration).clamp(0.0, 1.0);
            let radius = 0.25 + sw.max_radius * (1.0 - (1.0 - t) * (1.0 - t));
            let alpha = (1.0 - t) * 0.78;
            let m = Mat4::from_translation(sw.pos) * Mat4::from_scale(Vec3::new(radius, 1.0, radius));
            self.renderer
                .draw_translucent(&self.shockwave_mesh, m, sw.color, 0.95, alpha);
        }

        // Draw Sparks & Falling Snow
        for p in &self.fx {
            let life = (p.ttl / p.max_ttl).clamp(0.0, 1.0);
            let s = p.scale * life;
            let rot = Quat::from_rotation_y(elapsed * 8.0 + p.spin_phase) * Quat::from_rotation_x(elapsed * 6.0);
            let m = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, p.pos);
            self.renderer.draw_mesh(&self.spark_mesh, m, p.color, 0.0, 0.92);
        }

        for flake in &self.snow {
            let m = Mat4::from_translation(flake.pos);
            self.renderer.draw_mesh(&self.snow_mesh, m, [1.0, 1.0, 1.0], 0.0, 0.55);
        }

        view_proj
    }

    fn sync_bubbles(&mut self, view_proj: &Mat4) {
        let Some(layer) = &self.hud.bubbles else { return };
        if self.chatter.bubbles().is_empty() || self.run.phase != RunPhase::Playing {
            if !self.last_bubbles_html.is_empty() {
                layer.set_inner_html("");
                self.last_bubbles_html.clear();
            }
            return;
        }
        let w = self.canvas.client_width().max(1) as f32;
        let h = self.canvas.client_height().max(1) as f32;

        let mut html = String::new();
        for b in self.chatter.bubbles() {
            let Some(elf) = self.sim.elves.get(b.elf_id) else {
                continue;
            };
            if elf.removed {
                continue;
            }
            let world = elf.com + Vec3::new(0.0, elf.kind.height() * 0.62, 0.0);
            let clip = *view_proj * Vec4::new(world.x, world.y, world.z, 1.0);
            if clip.w <= 0.1 {
                continue;
            }
            let ndc = clip.truncate() / clip.w;
            if ndc.x.abs() > 1.05 || ndc.y.abs() > 1.05 {
                continue;
            }
            let sx = ((ndc.x * 0.5 + 0.5) * w).clamp(80.0, (w - 80.0).max(80.0));
            let sy = ((0.5 - ndc.y * 0.5) * h).clamp(72.0, (h - 140.0).max(72.0));
            let tone_cls = match b.tone {
                BubbleTone::Quip => "tone-quip",
                BubbleTone::Panic => "tone-panic",
                BubbleTone::Hit => "tone-hit",
                BubbleTone::Taunt => "tone-taunt",
                BubbleTone::Boss => "tone-boss",
            };
            html.push_str(&format!(
                r#"<div class="elf-bubble {tone_cls}" style="left:{sx:.1}px;top:{sy:.1}px;"><span class="elf-bubble-name">{speaker}:</span> {text}</div>"#,
                speaker = b.speaker,
                text = b.text,
            ));
        }

        if html != self.last_bubbles_html {
            layer.set_inner_html(&html);
            self.last_bubbles_html = html;
        }
    }

    fn sync_mode_button(&self) {
        if let Some(btn) = &self.hud.mode_btn {
            btn.set_text_content(Some(&format!("Mode: {} \u{25B8}", self.run.mode.label())));
        }
    }

    fn sync_ball_rack_ui(&self) {
        let Some(rack) = &self.hud.ball_rack else { return };
        let visible = self.sim.phase == Phase::Aiming && self.run.phase == RunPhase::Playing;
        rack.set_hidden(!visible);
        let rec = self.sim.stage.recommended_ball();
        for (kind, btn) in BallKind::ALL.into_iter().zip(&self.hud.ball_btns) {
            if let Some(btn) = btn {
                let mut cls = String::from("eb2-ball-btn");
                if self.sim.selected_ball == kind {
                    cls.push_str(" is-selected");
                }
                if rec == kind {
                    cls.push_str(" is-recommended");
                }
                btn.set_class_name(&cls);
            }
        }
    }

    fn sync_overlays(&mut self) {
        let show_shop = self.run.phase == RunPhase::ProShop;
        if let Some(shop) = &self.hud.shop_overlay {
            shop.set_hidden(!show_shop);
            if show_shop && !self.last_shop_visible {
                if let Some(title) = &self.hud.shop_title {
                    let text = if self.run.mode == GameMode::Overkill {
                        let next = StageId::Overkill((self.run.round + 1).min(OVERKILL_MAX_LEVEL as usize) as u8);
                        format!("OVERKILL Pro Shop — No Caps! Next: {} Elves", next.formation().len())
                    } else {
                        format!("Workshop Pro Shop — Pick 1 Upgrade for Round {}", self.run.round + 1)
                    };
                    title.set_text_content(Some(&text));
                }
                for i in 0..3 {
                    if let Some(card) = &self.hud.shop_cards[i] {
                        if let Some(&perk) = self.run.shop_choices.get(i) {
                            card.set_hidden(false);
                            let cur = self.run.perks.count(perk);
                            let lv_tag = if cur > 0 {
                                format!("Lv {} \u{2192} {}", cur, cur + 1)
                            } else {
                                "NEW".to_string()
                            };
                            card.set_inner_html(&format!(
                                r#"<div class="eb2-card-top"><span class="eb2-card-badge">{badge}</span><span class="eb2-card-lv">{lv}</span></div><div class="eb2-card-name">{name}</div><div class="eb2-card-desc">{desc}</div><div class="eb2-card-key">Click or press {key}</div>"#,
                                badge = perk.badge(),
                                lv = lv_tag,
                                name = perk.name(),
                                desc = perk.description(),
                                key = i + 1,
                            ));
                        } else {
                            card.set_hidden(true);
                        }
                    }
                }
            }
        }
        self.last_shop_visible = show_shop;

        let show_end = matches!(self.run.phase, RunPhase::Victory | RunPhase::GameOver) && !self.lane_break_playing();
        if let Some(end) = &self.hud.end_overlay {
            end.set_hidden(!show_end);
            if show_end
                && !self.last_end_visible
                && let Some(body) = &self.hud.end_body
            {
                let heading = match (self.run.mode, self.run.phase) {
                    (GameMode::Overkill, RunPhase::Victory) => "💥 YOU BROKE THE LANE! 💥",
                    (GameMode::Overkill, _) => "🧨 OVERKILL OVER!",
                    (_, RunPhase::Victory) => "🏆 NORTH POLE CHAMPION!",
                    (GameMode::Championship, _) => "❄️ CHAMPIONSHIP FAILED!",
                    _ => "❄️ ENDLESS RUN COMPLETE!",
                };
                let elves_down: usize = self.run.history.iter().map(|h| h.knocked).sum();
                let strikes = self.run.history.iter().filter(|h| h.is_strike).count();
                let best_text = self
                    .best_score
                    .map(|b| b.to_string())
                    .unwrap_or_else(|| "—".to_string());
                let perks_html = if self.run.perks.total_perks() == 0 {
                    "<span class=\"eb2-perk-chip\">Pure Vanilla</span>".to_string()
                } else {
                    self.run
                        .perks
                        .summary_badges()
                        .into_iter()
                        .map(|(p, c)| {
                            if c > 1 {
                                format!("<span class=\"eb2-perk-chip\">{} x{}</span>", p.name(), c)
                            } else {
                                format!("<span class=\"eb2-perk-chip\">{}</span>", p.name())
                            }
                        })
                        .collect::<String>()
                };
                body.set_inner_html(&format!(
                    r#"<h2 class="eb2-end-title">{heading}</h2>
                        <div class="eb2-end-score">{score} PTS</div>
                        <div class="eb2-end-meta">Best: {best} &bull; Rounds: {rounds} &bull; Strikes: {strikes} &bull; Elves Down: {elves_down}</div>
                        <div class="eb2-end-perks">{perks}</div>"#,
                    score = self.run.score,
                    best = best_text,
                    rounds = self.run.history.len(),
                    perks = perks_html,
                ));
            }
        }
        self.last_end_visible = show_end;
    }

    fn sync_hud(&mut self, force: bool) {
        // 1. Topbar subtitle (shows Hearts in both Championship and Endless!)
        let best_str = self
            .best_score
            .map(|b| b.to_string())
            .unwrap_or_else(|| "—".to_string());
        let hearts_str = if self.run.hearts > 0 {
            "❤️".repeat(self.run.hearts as usize)
        } else {
            "💔".to_string()
        };
        let pins_text = match self.run.mode {
            GameMode::Championship | GameMode::Overkill => {
                let total = self.run.total_rounds().unwrap_or(1);
                format!(
                    "{} {}/{} • {} • Score {} • Best {}",
                    if self.run.mode == GameMode::Overkill {
                        "Level"
                    } else {
                        "Round"
                    },
                    self.run.round.min(total),
                    total,
                    hearts_str,
                    self.run.score,
                    best_str
                )
            }
            GameMode::Endless => format!(
                "Round {} • {} • Score {} • Best {}",
                self.run.round, hearts_str, self.run.score, best_str
            ),
            GameMode::Practice(_) => format!("Rack {} • Score {} • Best {}", self.run.round, self.run.score, best_str),
        };
        if force || pins_text != self.last_hud_pins {
            if let Some(el) = &self.hud.pins {
                el.set_text_content(Some(&pins_text));
            }
            self.last_hud_pins = pins_text;
        }

        // 2. Scoreboard strip: Stage title + Quota + Course Condition Pills + Round pips + Perks
        let stage = self.sim.stage;
        let total = self.sim.elves.len();
        let knocked_total = self.sim.knocked_count();
        let req_clears = self.run.required_clears();
        let boss_up = self.sim.boss_standing();
        let saves_left = self.sim.primary_ball().map(|b| b.edge_saves_left).unwrap_or(0);

        let mut board_html = String::with_capacity(820);
        board_html.push_str("<div class=\"eb2-strip\">");
        board_html.push_str("<div class=\"eb2-strip-top\">");
        board_html.push_str(&format!(
            "<span class=\"eb2-stage-name\">{}{}: {}</span>",
            if self.run.mode == GameMode::Overkill { "L" } else { "R" },
            self.run.round,
            stage.name()
        ));
        if req_clears > 0 {
            let boss_req = self.run.mode == GameMode::Championship && stage.boss_kind().is_some();
            let met = knocked_total >= req_clears && (!boss_req || !boss_up);
            let q_cls = if met { "eb2-quota-pill is-met" } else { "eb2-quota-pill" };
            let boss_suffix = if boss_req { " + 👑" } else { "" };
            board_html.push_str(&format!(
                "<span class=\"{q_cls}\">Quota {knocked_total}/{req_clears}{boss_suffix}</span>"
            ));
        }
        let shield_suffix = if saves_left > 0 {
            format!(" &bull; 🛡️x{saves_left}")
        } else {
            String::new()
        };
        board_html.push_str(&format!(
            "<span class=\"eb2-roll-pill\">Roll {}/{} &bull; {}/{} Down{shield_suffix}</span>",
            self.run.roll_in_round,
            self.run.max_rolls(),
            knocked_total,
            total
        ));
        board_html.push_str("</div>");

        // Super Monkey Ball Course Condition Tags!
        board_html.push_str("<div class=\"eb2-conds-row\">");
        for tag in stage.condition_tags() {
            board_html.push_str(&format!("<span class=\"eb2-cond-chip\">{tag}</span>"));
        }
        board_html.push_str("</div>");

        // Run progress: one pip per Championship round or Overkill level.
        if let Some(total_rounds) = self.run.total_rounds() {
            let overkill = self.run.mode == GameMode::Overkill;
            board_html.push_str(if overkill {
                "<div class=\"eb2-rounds is-overkill\">"
            } else {
                "<div class=\"eb2-rounds\">"
            });
            for r in 1..=total_rounds {
                let hist = self.run.history.iter().rev().find(|h| h.round == r);
                let idle = if overkill {
                    if r == total_rounds { "💥" } else { "" }
                } else if StageId::from_index(r - 1).boss_kind().is_some() {
                    "👑"
                } else {
                    ""
                };
                let (cls, mark) = if let Some(h) = hist {
                    if h.is_strike {
                        ("is-strike", "X")
                    } else if h.is_spare {
                        ("is-spare", "/")
                    } else if !h.quota_met {
                        ("is-missed", "✗")
                    } else {
                        ("is-done", "✓")
                    }
                } else if r == self.run.round {
                    ("is-current", if idle.is_empty() { "•" } else { idle })
                } else {
                    ("", idle)
                };
                let tag = if overkill { "L" } else { "R" };
                board_html.push_str(&format!("<span class=\"eb2-rpip {cls}\">{tag}{r} {mark}</span>"));
            }
            board_html.push_str("</div>");
        }
        if self.run.mode != GameMode::Championship {
            board_html.push_str(&format!("<div class=\"eb2-stage-sub\">{}</div>", stage.subtitle()));
        }

        if self.run.perks.total_perks() > 0 {
            board_html.push_str("<div class=\"eb2-perks-row\">");
            for (p, count) in self.run.perks.summary_badges() {
                if count > 1 {
                    board_html.push_str(&format!(
                        "<span class=\"eb2-perk-chip\">{} x{}</span>",
                        p.badge(),
                        count
                    ));
                } else {
                    board_html.push_str(&format!("<span class=\"eb2-perk-chip\">{}</span>", p.badge()));
                }
            }
            board_html.push_str("</div>");
        }
        board_html.push_str("</div>");

        if force || board_html != self.last_scoreboard_html {
            if let Some(el) = &self.hud.scoreboard {
                el.set_inner_html(&board_html);
            }
            self.last_scoreboard_html = board_html;
        }

        // 3. 4-Tap Timing Meter
        let meter_visible = self.sim.phase == Phase::Aiming && self.run.phase == RunPhase::Playing;
        if force || self.last_meter_visible != Some(meter_visible) {
            if let Some(m) = &self.hud.meter {
                m.set_hidden(!meter_visible);
            }
            self.last_meter_visible = Some(meter_visible);
        }
        if meter_visible {
            let stage_now = self.meter.stage();
            if force || self.last_meter_stage != Some(stage_now) {
                if let Some(m) = &self.hud.meter {
                    let stage_cls = match stage_now {
                        TapStage::Position => "timing-meter stage-pos",
                        TapStage::Direction => "timing-meter stage-dir",
                        TapStage::Spin => "timing-meter stage-spin",
                        TapStage::Power => "timing-meter stage-power",
                    };
                    m.set_class_name(stage_cls);
                }
                if let Some(track) = &self.hud.meter_track {
                    track.set_class_name(if stage_now == TapStage::Power {
                        "meter-track is-power"
                    } else {
                        "meter-track"
                    });
                }
                for (i, step_el) in self.hud.steps.iter().enumerate() {
                    if let Some(el) = step_el {
                        let cls = if i == stage_now as usize {
                            "meter-step is-active"
                        } else if i < stage_now as usize {
                            "meter-step is-done"
                        } else {
                            "meter-step"
                        };
                        el.set_class_name(cls);
                    }
                }
                let (l, c, r) = match stage_now {
                    TapStage::Position => ("LEFT", "CENTER", "RIGHT"),
                    TapStage::Direction => ("AIM L", "STRAIGHT", "AIM R"),
                    TapStage::Spin => ("HOOK L", "FLAT", "HOOK R"),
                    TapStage::Power => ("SOFT", "STRONG", "MAX PWR"),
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
                self.last_meter_stage = Some(stage_now);
            }
            if let Some(needle) = &self.hud.meter_needle {
                let pct = (self.meter.normalized_needle() * 100.0).clamp(0.0, 100.0);
                let _ = needle.set_attribute("style", &format!("left: {pct:.2}%;"));
            }
        }

        // 4. Bottom Status / 5th-Tap Power Action Flash!
        let power_ready = self.sim.can_trigger_power();
        let status_text = if self.lane_break_playing() {
            "💥 TOO MANY ELVES. THE LANE BROKE! 💥".to_string()
        } else if self.run.phase == RunPhase::ProShop {
            "Choose 1 Workshop Upgrade (Click card or press 1 / 2 / 3)".to_string()
        } else if matches!(self.run.phase, RunPhase::Victory | RunPhase::GameOver) {
            "Run complete! Click Play Again or press Space.".to_string()
        } else {
            match self.sim.phase {
                Phase::Aiming => {
                    let step_hint = match self.meter.stage() {
                        TapStage::Position => "Tap 1/4: Position",
                        TapStage::Direction => "Tap 2/4: Aim",
                        TapStage::Spin => "Tap 3/4: Spin",
                        TapStage::Power => "Tap 4/4: Power & LAUNCH!",
                    };
                    format!("{} • {}", step_hint, self.sim.selected_ball.tip())
                }
                Phase::Rolling => {
                    if power_ready {
                        format!("⚡ TAP / SPACE NOW — {} ⚡", self.sim.selected_ball.power_verb())
                    } else if self.sim.lane_broken {
                        "💥 THE LANE IS BREAKING!".to_string()
                    } else if self.sim.power_used {
                        format!("{} UNLEASHED! Watch the chaos!", self.sim.selected_ball.power_verb())
                    } else {
                        "Navigating the sky-course...".to_string()
                    }
                }
                Phase::Result => {
                    if let Some(rep) = &self.last_report {
                        let headline = if rep.is_strike {
                            "🔥 STRIKE!!"
                        } else if rep.is_spare {
                            "✨ SPARE!!"
                        } else if rep.is_fall_out {
                            "💨 FALL OUT!"
                        } else if rep.is_gutter {
                            "❄️ GUTTER BALL!"
                        } else {
                            "💥 NICE HIT!"
                        };
                        let callout_str = if rep.callouts.is_empty() {
                            String::new()
                        } else {
                            format!(" • {}", rep.callouts.join(" • "))
                        };
                        let next_hint = if rep.lane_broken {
                            "TOO MANY ELVES. THE LANE BROKE!"
                        } else if rep.next_phase == RunPhase::ProShop {
                            "Pick an upgrade!"
                        } else if rep.retrying_boss {
                            "Tap to try that again!"
                        } else if rep.round_finished {
                            "Tap for next round!"
                        } else {
                            "Tap for next roll!"
                        };
                        format!("{} +{} pts{} — {}", headline, rep.points_earned, callout_str, next_hint)
                    } else {
                        "Tap to continue!".to_string()
                    }
                }
            }
        };

        if force || status_text != self.last_hud_status {
            if let Some(el) = &self.hud.status {
                el.set_text_content(Some(&status_text));
                el.set_class_name(if power_ready {
                    "hud-banner is-power-ready"
                } else {
                    "hud-banner"
                });
            }
            self.last_hud_status = status_text;
        }
    }
}

fn build_hud_refs(document: &Document) -> HudRefs {
    let get_el = |id: &str| {
        document
            .get_element_by_id(id)
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
    };

    // Inject compact ball rack pill into .toy-bottom-hud above #hud-meter
    let mut ball_rack: Option<HtmlElement> = None;
    let mut ball_btns: [Option<HtmlElement>; BallKind::ALL.len()] = Default::default();
    if let Some(bottom) = document.query_selector(".toy-bottom-hud").ok().flatten()
        && let Ok(rack_el) = document.create_element("div")
    {
        rack_el.set_id("eb2-ball-rack");
        rack_el.set_class_name("eb2-ball-rack");
        for (i, kind) in BallKind::ALL.into_iter().enumerate() {
            if let Ok(btn) = document.create_element("button") {
                btn.set_id(&format!("eb2-ball-{i}"));
                btn.set_class_name("eb2-ball-btn");
                let _ = btn.set_attribute("type", "button");
                let _ = btn.set_attribute("style", &format!("--ball-accent:{};", kind.accent_css()));
                btn.set_inner_html(&format!(
                    "<span class=\"eb2-ball-key\">{}</span><span class=\"eb2-ball-name\">{}</span>",
                    i + 1,
                    kind.short_label()
                ));
                let _ = rack_el.append_child(&btn);
                ball_btns[i] = btn.dyn_into::<HtmlElement>().ok();
            }
        }
        let meter_node = document.get_element_by_id("hud-meter");
        let _ = bottom.insert_before(&rack_el, meter_node.as_ref().map(|e| e.as_ref()));
        ball_rack = rack_el.dyn_into::<HtmlElement>().ok();
    }

    // Inject Pro Shop Overlay
    let mut shop_overlay: Option<HtmlElement> = None;
    let mut shop_title: Option<HtmlElement> = None;
    let mut shop_cards: [Option<HtmlElement>; 3] = [None, None, None];
    if let Some(body) = document.body()
        && let Ok(wrap) = document.create_element("div")
    {
        wrap.set_id("eb2-shop");
        wrap.set_class_name("eb2-modal");
        let _ = wrap.set_attribute("hidden", "");
        if let Ok(panel) = document.create_element("div") {
            panel.set_class_name("eb2-modal-panel");
            if let Ok(h2) = document.create_element("h2") {
                h2.set_id("eb2-shop-title");
                h2.set_class_name("eb2-modal-title");
                h2.set_text_content(Some("Workshop Pro Shop"));
                let _ = panel.append_child(&h2);
                shop_title = h2.dyn_into::<HtmlElement>().ok();
            }
            if let Ok(grid) = document.create_element("div") {
                grid.set_class_name("eb2-shop-grid");
                for (i, slot) in shop_cards.iter_mut().enumerate() {
                    if let Ok(card) = document.create_element("button") {
                        card.set_id(&format!("eb2-shop-card-{i}"));
                        card.set_class_name("eb2-shop-card");
                        let _ = card.set_attribute("type", "button");
                        let _ = grid.append_child(&card);
                        *slot = card.dyn_into::<HtmlElement>().ok();
                    }
                }
                let _ = panel.append_child(&grid);
            }
            let _ = wrap.append_child(&panel);
        }
        let _ = body.append_child(&wrap);
        shop_overlay = wrap.dyn_into::<HtmlElement>().ok();
    }

    // Inject Victory / GameOver Overlay
    let mut end_overlay: Option<HtmlElement> = None;
    let mut end_body: Option<HtmlElement> = None;
    if let Some(body) = document.body()
        && let Ok(wrap) = document.create_element("div")
    {
        wrap.set_id("eb2-end");
        wrap.set_class_name("eb2-modal");
        let _ = wrap.set_attribute("hidden", "");
        if let Ok(panel) = document.create_element("div") {
            panel.set_class_name("eb2-modal-panel eb2-end-panel");
            if let Ok(inner) = document.create_element("div") {
                inner.set_id("eb2-end-body");
                let _ = panel.append_child(&inner);
                end_body = inner.dyn_into::<HtmlElement>().ok();
            }
            if let Ok(actions) = document.create_element("div") {
                actions.set_class_name("eb2-end-actions");
                if let Ok(b1) = document.create_element("button") {
                    b1.set_id("eb2-play-again");
                    b1.set_class_name("pill-btn pill-primary");
                    let _ = b1.set_attribute("type", "button");
                    b1.set_text_content(Some("Play Again"));
                    let _ = actions.append_child(&b1);
                }
                if let Ok(b2) = document.create_element("button") {
                    b2.set_id("eb2-try-endless");
                    b2.set_class_name("pill-btn");
                    let _ = b2.set_attribute("type", "button");
                    b2.set_text_content(Some("Endless Chaos"));
                    let _ = actions.append_child(&b2);
                }
                if let Ok(b3) = document.create_element("button") {
                    b3.set_id("eb2-try-overkill");
                    b3.set_class_name("pill-btn eb2-overkill-btn");
                    let _ = b3.set_attribute("type", "button");
                    b3.set_text_content(Some("OVERKILL"));
                    let _ = actions.append_child(&b3);
                }
                let _ = panel.append_child(&actions);
            }
            let _ = wrap.append_child(&panel);
        }
        let _ = body.append_child(&wrap);
        end_overlay = wrap.dyn_into::<HtmlElement>().ok();
    }

    HudRefs {
        pins: get_el("hud-pins"),
        status: get_el("hud-status"),
        scoreboard: get_el("hud-scoreboard"),
        bubbles: get_el("hud-bubbles"),
        mode_btn: get_el("btn-alley"),
        meter: get_el("hud-meter"),
        meter_track: get_el("meter-track"),
        meter_needle: get_el("meter-needle"),
        meter_left: get_el("meter-left"),
        meter_center: get_el("meter-center"),
        meter_right: get_el("meter-right"),
        steps: [get_el("step-0"), get_el("step-1"), get_el("step-2"), get_el("step-3")],
        mute_btn: get_el("btn-mute"),
        ball_rack,
        ball_btns,
        shop_overlay,
        shop_title,
        shop_cards,
        end_overlay,
        end_body,
    }
}

fn upload_stage(renderer: &Renderer, id: StageId) -> Result<GpuStageBundle, String> {
    let s = scene::build_stage_scene(id);
    let rails = if s.rails.is_empty() {
        None
    } else {
        Some(renderer.upload_mesh(&s.rails)?)
    };
    let seesaw = match s.seesaw {
        Some(m) if !m.is_empty() => Some(renderer.upload_mesh(&m)?),
        _ => None,
    };
    let chunks = s
        .chunks
        .iter()
        .filter(|(mesh, _)| !mesh.is_empty())
        .map(|(mesh, pivot)| Ok((renderer.upload_mesh(mesh)?, *pivot)))
        .collect::<Result<Vec<_>, String>>()?;
    Ok(GpuStageBundle {
        world: renderer.upload_mesh(&s.world)?,
        chunks,
        lights: renderer.upload_mesh(&s.lights)?,
        aurora: renderer.upload_mesh(&s.aurora)?,
        rails,
        seesaw,
    })
}

/// The crown mesh is cut for the Kingpin; the Colossus wears the same one, scaled up to fit.
fn colossus_crown_scale() -> f32 {
    ElfKind::Colossus.visual_scale() / ElfKind::Kingpin.visual_scale()
}

fn elf_body_matrix(elf: &ElfPin, elapsed: f32, mood: ElfMood, ball_pos: Vec3, ball_rolling: bool) -> Mat4 {
    if !elf.hit && !elf.knocked {
        let base = elf.boots_pos();
        let look_yaw = if ball_rolling && ball_pos.z > elf.com.z {
            let to_ball = ball_pos - elf.com;
            to_ball.x.atan2(to_ball.z).clamp(-0.55, 0.55)
        } else {
            0.0
        };

        // Dodger elves lean enthusiastically into their lateral scurry!
        let scurry_lean = if elf.kind == ElfKind::Dodger && elf.dodge_amp > 0.0 {
            -(elapsed * elf.dodge_speed + elf.idle_phase).cos() * 0.22
        } else {
            0.0
        };

        match mood {
            ElfMood::Idle => {
                let speed = if elf.kind == ElfKind::Dodger { 8.5 } else { 3.4 };
                let bob = ((elapsed * speed + elf.idle_phase).sin() * 0.5 + 0.5)
                    * if elf.kind == ElfKind::Dodger { 0.045 } else { 0.025 };
                let sway = (elapsed * 2.2 + elf.idle_phase).sin() * 0.06 + scurry_lean;
                let yaw = (elapsed * 1.2 + elf.idle_phase).sin() * 0.12 + look_yaw;
                Mat4::from_rotation_translation(
                    Quat::from_rotation_y(yaw) * Quat::from_rotation_z(sway),
                    base + Vec3::new(0.0, bob, 0.0),
                )
            }
            ElfMood::Panic => {
                let hop = ((elapsed * 17.0 + elf.idle_phase).sin().abs()) * 0.075;
                let shiver = (elapsed * 30.0 + elf.idle_phase).sin() * 0.16 + scurry_lean;
                Mat4::from_rotation_translation(
                    Quat::from_rotation_y(look_yaw) * Quat::from_rotation_z(shiver),
                    base + Vec3::new(0.0, hop, 0.0),
                )
            }
            ElfMood::Taunt => {
                let jump = ((elapsed * 8.8 + elf.idle_phase).sin().abs()) * 0.16;
                let spin = (elapsed * 6.8 + elf.idle_phase).sin() * 0.52;
                let tilt = (elapsed * 8.8 + elf.idle_phase).cos() * 0.15;
                Mat4::from_rotation_translation(
                    Quat::from_rotation_y(spin) * Quat::from_rotation_z(tilt),
                    base + Vec3::new(0.0, jump, 0.0),
                )
            }
        }
    } else {
        elf.render_transform()
    }
}

fn elf_arm_rotations(elf: &ElfPin, elapsed: f32, mood: ElfMood) -> (Quat, Quat) {
    if elf.hit || elf.knocked {
        let flail = (elf.ang_vel.length() * 0.15).clamp(0.4, 2.2);
        let wave = (elapsed * 18.0 + elf.idle_phase).sin() * 0.45 * flail;
        return (
            Quat::from_rotation_z(-1.55 - wave) * Quat::from_rotation_x(0.35),
            Quat::from_rotation_z(1.55 - wave) * Quat::from_rotation_x(-0.35),
        );
    }
    match mood {
        ElfMood::Idle => {
            if elf.kind == ElfKind::Heavy {
                // Holding the fruitcake firmly in front!
                (
                    Quat::from_rotation_x(-0.95) * Quat::from_rotation_z(-0.22),
                    Quat::from_rotation_x(-0.95) * Quat::from_rotation_z(0.22),
                )
            } else if elf.kind.is_boss() {
                // Regal imperious wave!
                let w = (elapsed * 3.8).sin() * 0.25;
                (Quat::from_rotation_z(-0.55), Quat::from_rotation_z(2.15 + w))
            } else {
                let wave = (elapsed * 5.0 + elf.idle_phase).sin() * 0.30;
                (
                    Quat::from_rotation_z(-0.48 - wave * 0.4),
                    Quat::from_rotation_z(1.85 + wave),
                )
            }
        }
        ElfMood::Panic => {
            let flap = (elapsed * 24.0 + elf.idle_phase).sin() * 0.35;
            (
                Quat::from_rotation_z(-2.72 + flap) * Quat::from_rotation_x(-0.2),
                Quat::from_rotation_z(2.72 - flap) * Quat::from_rotation_x(-0.2),
            )
        }
        ElfMood::Taunt => {
            let jack = ((elapsed * 8.8 + elf.idle_phase).sin() * 0.5 + 0.5) * 1.9;
            (Quat::from_rotation_z(-0.65 - jack), Quat::from_rotation_z(0.65 + jack))
        }
    }
}

fn load_best_score(window: &Window, mode: GameMode) -> Option<u32> {
    let storage = window.local_storage().ok()??;
    let raw = storage.get_item(mode.storage_key()).ok()??;
    raw.parse::<u32>().ok()
}

fn save_best_score(window: &Window, mode: GameMode, score: u32) {
    if let Ok(Some(storage)) = window.local_storage() {
        let _ = storage.set_item(mode.storage_key(), &score.to_string());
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
            st.borrow_mut().cycle_mode();
        });
        btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("mode button bind failed: {e:?}"))?;
        cb.forget();
    }

    if let Some(btn) = document.get_element_by_id("btn-reset") {
        let st = Rc::clone(&state);
        let btn_el = btn.clone().dyn_into::<HtmlElement>().ok();
        let cb = Closure::<dyn FnMut()>::new(move || {
            if let Some(el) = &btn_el {
                let _ = el.blur();
            }
            let mode = st.borrow().run.mode;
            st.borrow_mut().start_new_run(mode);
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

    // Bind Ball Rack buttons
    for (i, kind) in BallKind::ALL.into_iter().enumerate() {
        if let Some(btn) = document.get_element_by_id(&format!("eb2-ball-{i}")) {
            let st = Rc::clone(&state);
            let btn_el = btn.clone().dyn_into::<HtmlElement>().ok();
            let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
                ev.stop_propagation();
                if let Some(el) = &btn_el {
                    let _ = el.blur();
                }
                st.borrow_mut().select_ball(kind);
            });
            btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
                .map_err(|e| format!("ball button bind failed: {e:?}"))?;
            cb.forget();
        }
    }

    // Bind 3 Pro Shop card buttons
    for i in 0..3 {
        if let Some(card) = document.get_element_by_id(&format!("eb2-shop-card-{i}")) {
            let st = Rc::clone(&state);
            let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
                ev.stop_propagation();
                st.borrow_mut().pick_shop_perk(i);
            });
            card.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
                .map_err(|e| format!("shop card bind failed: {e:?}"))?;
            cb.forget();
        }
    }

    // Bind End Screen buttons
    if let Some(btn) = document.get_element_by_id("eb2-play-again") {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
            ev.stop_propagation();
            let mode = st.borrow().run.mode;
            st.borrow_mut().start_new_run(mode);
        });
        btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("play-again bind failed: {e:?}"))?;
        cb.forget();
    }
    if let Some(btn) = document.get_element_by_id("eb2-try-endless") {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
            ev.stop_propagation();
            st.borrow_mut().start_new_run(GameMode::Endless);
        });
        btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("endless bind failed: {e:?}"))?;
        cb.forget();
    }
    if let Some(btn) = document.get_element_by_id("eb2-try-overkill") {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
            ev.stop_propagation();
            st.borrow_mut().start_new_run(GameMode::Overkill);
        });
        btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("overkill bind failed: {e:?}"))?;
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
