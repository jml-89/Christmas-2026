use std::cell::RefCell;
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::controls::{AimStage, AimTapResult, TwoTapCatapult};
use crate::forts::{BlockMaterial, FortId};
use crate::scene;
use crate::sim::{AmmoKind, CATAPULT_PIVOT, SiegeEvent, SiegePhase, SiegeSim};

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
}

struct GpuGuides {
    dash_outer: GpuMesh,
    dash_inner: GpuMesh,
    target_outer: GpuMesh,
    target_inner: GpuMesh,
}

struct HudRefs {
    pins: Option<HtmlElement>,
    status: Option<HtmlElement>,
    bubbles: Option<HtmlElement>,
    fort_btn: Option<HtmlElement>,
    meter: Option<HtmlElement>,
    meter_track: Option<HtmlElement>,
    meter_needle: Option<HtmlElement>,
    meter_left: Option<HtmlElement>,
    meter_center: Option<HtmlElement>,
    meter_right: Option<HtmlElement>,
    steps: [Option<HtmlElement>; 4],
    mute_btn: Option<HtmlElement>,
}

const TAUNT_QUIPS: [&str; 6] = [
    "Our frosting mortar is invincible!",
    "You call THAT a siege?",
    "Bet you can't reach this tower!",
    "Fresh gingerbread—try and crack it!",
    "Watch the icing, rookie!",
    "Santa approved this building permit!",
];

const PANIC_QUIPS: [&str; 4] = [
    "INCOMING SNOWBALL!!",
    "TIMBERRRRR!!",
    "My gingerbread roof!!",
    "Batten the candy hatches!",
];

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    hud: HudRefs,
    renderer: Renderer,
    audio: SynthAudio,

    // GPU meshes
    world_mesh: GpuMesh,
    lights_mesh: GpuMesh,
    aurora_mesh: GpuMesh,
    catapult_base: GpuMesh,
    catapult_arm: GpuMesh,
    gingerbread_mesh: GpuMesh,
    ice_mesh: GpuMesh,
    candy_beam_mesh: GpuMesh,
    ornament_keg_mesh: GpuMesh,
    snowball_mesh: GpuMesh,
    bomb_mesh: GpuMesh,
    elf_meshes: [GpuMesh; 5],
    guides: GpuGuides,
    snow_mesh: GpuMesh,
    debris_mesh: GpuMesh,

    // Game state
    sim: SiegeSim,
    catapult: TwoTapCatapult,
    best_scores: [Option<u32>; 3],
    timestep: FixedTimestep,
    last_tap_ms: f64,
    last_time_ms: Option<f64>,

    // Camera, particles & elf chatter
    cam_pos: Vec3,
    cam_target: Vec3,
    cam_shake: f32,
    active_quip: Option<(usize, &'static str, f32, bool)>,
    quip_cooldown: f32,
    snow: Vec<SnowParticle>,
    debris: Vec<DebrisParticle>,
    fx_rng: Rng,

    // Cached HUD strings
    last_hud_pins: String,
    last_hud_status: String,
    last_bubbles_html: String,
    last_meter_stage: Option<AimStage>,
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
            bubbles: get_el("hud-bubbles"),
            fort_btn: get_el("btn-alley"),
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

        // Configure shared toy.html 4-step meter cleanly into a crisp 2-step catapult meter!
        if let Some(s0) = &hud.steps[0] {
            s0.set_text_content(Some("1 ANGLE"));
            if let Some(parent) = s0.parent_element() {
                parent.set_class_name("meter-steps is-two-step");
            }
        }
        if let Some(s1) = &hud.steps[1] {
            s1.set_text_content(Some("2 POWER"));
        }
        if let Some(s2) = &hud.steps[2] {
            s2.set_hidden(true);
        }
        if let Some(s3) = &hud.steps[3] {
            s3.set_hidden(true);
        }
        if let Some(reset_btn) = get_el("btn-reset") {
            reset_btn.set_text_content(Some("Reset Fort"));
        }

        let renderer = Renderer::from_canvas(&canvas)?;
        let world_mesh = renderer.upload_mesh(&scene::build_siege_world())?;
        let lights_mesh = renderer.upload_mesh(&scene::build_siege_lights())?;
        let aurora_mesh = renderer.upload_mesh(&scene::build_siege_aurora())?;
        let catapult_base = renderer.upload_mesh(&scene::build_catapult_base())?;
        let catapult_arm = renderer.upload_mesh(&scene::build_catapult_arm())?;
        let gingerbread_mesh = renderer.upload_mesh(&scene::build_gingerbread_unit_block())?;
        let ice_mesh = renderer.upload_mesh(&scene::build_ice_unit_block())?;
        let candy_beam_mesh = renderer.upload_mesh(&scene::build_candy_unit_beam())?;
        let ornament_keg_mesh = renderer.upload_mesh(&scene::build_ornament_keg_unit())?;
        let snowball_mesh = renderer.upload_mesh(&scene::build_snowball_projectile())?;
        let bomb_mesh = renderer.upload_mesh(&scene::build_ornament_bomb_projectile())?;
        let elf_meshes = [
            renderer.upload_mesh(&scene::build_garrison_elf(0))?,
            renderer.upload_mesh(&scene::build_garrison_elf(1))?,
            renderer.upload_mesh(&scene::build_garrison_elf(2))?,
            renderer.upload_mesh(&scene::build_garrison_elf(3))?,
            renderer.upload_mesh(&scene::build_garrison_elf(4))?,
        ];

        let g = scene::build_siege_guides();
        let guides = GpuGuides {
            dash_outer: renderer.upload_mesh(&g.dash_outer)?,
            dash_inner: renderer.upload_mesh(&g.dash_inner)?,
            target_outer: renderer.upload_mesh(&g.target_outer)?,
            target_inner: renderer.upload_mesh(&g.target_inner)?,
        };
        let snow_mesh = renderer.upload_mesh(&scene::build_snowflake())?;
        let debris_mesh = renderer.upload_mesh(&scene::build_debris_chunk())?;

        let mut snow_rng = Rng::new(2026_2512);
        let mut snow = Vec::with_capacity(110);
        for _ in 0..110 {
            snow.push(SnowParticle {
                pos: Vec3::new(
                    snow_rng.range_f32(-20.0, 22.0),
                    snow_rng.range_f32(0.4, 13.0),
                    snow_rng.range_f32(-14.0, 6.0),
                ),
                fall_speed: snow_rng.range_f32(0.65, 1.45),
                drift_phase: snow_rng.range_f32(0.0, std::f32::consts::TAU),
            });
        }

        let best_scores = [
            load_best(&window, FortId::GingerbreadGate),
            load_best(&window, FortId::FrostingTower),
            load_best(&window, FortId::CandyCitadel),
        ];

        let state = Self {
            window,
            canvas,
            hud,
            renderer,
            audio: SynthAudio::new(),
            world_mesh,
            lights_mesh,
            aurora_mesh,
            catapult_base,
            catapult_arm,
            gingerbread_mesh,
            ice_mesh,
            candy_beam_mesh,
            ornament_keg_mesh,
            snowball_mesh,
            bomb_mesh,
            elf_meshes,
            guides,
            snow_mesh,
            debris_mesh,
            sim: SiegeSim::new(2026),
            catapult: TwoTapCatapult::new(),
            best_scores,
            timestep: FixedTimestep::new(1.0 / 120.0),
            last_tap_ms: -1000.0,
            last_time_ms: None,
            cam_pos: Vec3::new(-0.2, 5.4, 18.8),
            cam_target: Vec3::new(0.4, 3.0, 0.0),
            cam_shake: 0.0,
            active_quip: None,
            quip_cooldown: 1.0,
            snow,
            debris: Vec::with_capacity(180),
            fx_rng: Rng::new(2026_999),
            last_hud_pins: String::new(),
            last_hud_status: String::new(),
            last_bubbles_html: String::new(),
            last_meter_stage: None,
            last_meter_visible: None,
        };
        state.sync_fort_button();
        Ok(state)
    }

    fn select_fort(&mut self, fort: FortId) {
        self.sim.load_fort(fort);
        self.catapult.reset();
        self.debris.clear();
        self.active_quip = None;
        self.quip_cooldown = 0.6;
        self.cam_shake = 0.0;
        self.sync_fort_button();
    }

    fn cycle_fort(&mut self) {
        self.select_fort(self.sim.fort.next());
    }

    fn reset_fort(&mut self) {
        self.select_fort(self.sim.fort);
    }

    fn sync_fort_button(&self) {
        if let Some(btn) = &self.hud.fort_btn {
            btn.set_text_content(Some(&format!("Fort: {} ▸", self.sim.fort.name())));
            let _ = btn.set_attribute(
                "title",
                &format!(
                    "{} — Click or press 1-3 to switch fort",
                    self.sim.fort.subtitle()
                ),
            );
        }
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
            SiegePhase::Aiming => match self.catapult.tap() {
                AimTapResult::LockedAngle => {
                    self.audio.play_meter_lock(1);
                }
                AimTapResult::Fire(cmd) => {
                    if self.sim.fire(cmd) {
                        self.trigger_panic_quip();
                    }
                }
            },
            SiegePhase::InFlight => {
                // Mid-air detonation if firing an Ornament Bomb!
                let _ = self.sim.detonate_active_bomb();
            }
            SiegePhase::Settling => {}
            SiegePhase::Victory => {
                self.cycle_fort();
                self.audio.play_meter_lock(0);
            }
            SiegePhase::OutOfAmmo => {
                self.reset_fort();
                self.audio.play_meter_lock(0);
            }
        }
    }

    fn on_pointer_down(&mut self, ev: &PointerEvent, now_ms: f64) {
        if ev.button() == 2 {
            if self.sim.phase == SiegePhase::Aiming {
                self.catapult.step_back();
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
                if self.sim.phase == SiegePhase::Aiming {
                    self.catapult.step_back();
                }
            }
            "q" | "Q" | "Tab" => {
                ev.prevent_default();
                if self.sim.phase == SiegePhase::Aiming {
                    self.catapult.toggle_ammo();
                    self.audio.play_meter_lock(0);
                }
            }
            "1" => self.select_fort(FortId::GingerbreadGate),
            "2" => self.select_fort(FortId::FrostingTower),
            "3" => self.select_fort(FortId::CandyCitadel),
            "r" | "R" => self.reset_fort(),
            "m" | "M" => self.toggle_mute(),
            _ => {}
        }
    }

    fn trigger_panic_quip(&mut self) {
        let standing: Vec<usize> = self
            .sim
            .elves
            .iter()
            .filter(|e| !e.knocked)
            .map(|e| e.id)
            .collect();
        if standing.is_empty() {
            return;
        }
        let idx = ((self.fx_rng.next_f32() * standing.len() as f32) as usize).min(standing.len() - 1);
        let q_idx = ((self.fx_rng.next_f32() * PANIC_QUIPS.len() as f32) as usize)
            .min(PANIC_QUIPS.len() - 1);
        self.active_quip = Some((standing[idx], PANIC_QUIPS[q_idx], 2.1, true));
    }

    fn spawn_debris(&mut self, origin: Vec2, count: usize, palette: &[[f32; 3]], speed_scale: f32) {
        for i in 0..count {
            if self.debris.len() >= 220 {
                self.debris.remove(0);
            }
            let ang = self.fx_rng.range_f32(0.0, std::f32::consts::TAU);
            let spd = self.fx_rng.range_f32(2.2, 6.4) * speed_scale;
            let vz = self.fx_rng.range_f32(-2.2, 2.2);
            let life = self.fx_rng.range_f32(0.55, 1.25);
            self.debris.push(DebrisParticle {
                pos: Vec3::new(origin.x, origin.y.max(0.15), self.fx_rng.range_f32(-0.3, 0.3)),
                vel: Vec3::new(ang.cos() * spd, ang.sin().abs() * spd + 1.8, vz),
                color: palette[i % palette.len()],
                scale: self.fx_rng.range_f32(0.65, 1.45),
                ttl: life,
                max_ttl: life,
                gravity: 12.0,
                spin_phase: self.fx_rng.range_f32(0.0, std::f32::consts::TAU),
            });
        }
    }

    fn frame(&mut self, now_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);

        if self.sim.phase == SiegePhase::Aiming {
            self.catapult.advance(raw_dt);
        }

        let sim = &mut self.sim;
        self.timestep.advance(raw_dt, |dt| sim.step(dt));

        // Process simulation events into audio, sparks, debris & camera shake!
        let events = self.sim.drain_events();
        for ev in events {
            match ev {
                SiegeEvent::CatapultFired { .. } => {
                    self.audio.play_catapult_launch();
                }
                SiegeEvent::BlockImpact { pos, intensity, icy } => {
                    self.audio.play_block_crack(intensity, icy);
                    let pal = if icy {
                        &[[0.64, 0.92, 1.0], [0.95, 0.99, 1.0]]
                    } else {
                        &[[0.70, 0.42, 0.19], [0.98, 0.96, 0.94]]
                    };
                    self.spawn_debris(pos, 6, pal, 0.65 + intensity * 0.4);
                    self.cam_shake = (self.cam_shake + intensity * 0.12).min(0.24);
                }
                SiegeEvent::BlockBroken { pos, material } => {
                    let icy = material == BlockMaterial::Ice;
                    self.audio.play_block_crack(0.95, icy);
                    let pal: &[[f32; 3]] = match material {
                        BlockMaterial::Ice => &[[0.55, 0.88, 1.0], [0.96, 0.99, 1.0]],
                        BlockMaterial::Gingerbread => &[[0.70, 0.42, 0.19], [0.98, 0.96, 0.94]],
                        BlockMaterial::CandyBeam => &[[0.92, 0.16, 0.22], [0.98, 0.98, 1.0]],
                        BlockMaterial::OrnamentKeg => &[[1.0, 0.76, 0.16], [1.0, 0.26, 0.20]],
                    };
                    self.spawn_debris(pos, 14, pal, 1.0);
                    self.cam_shake = (self.cam_shake + 0.16).min(0.32);
                }
                SiegeEvent::Explosion { pos, .. } => {
                    self.audio.play_explosion();
                    self.spawn_debris(
                        pos,
                        32,
                        &[
                            [1.0, 0.82, 0.22],
                            [1.0, 0.36, 0.12],
                            [1.0, 0.16, 0.24],
                            [1.0, 0.98, 0.90],
                        ],
                        1.65,
                    );
                    self.cam_shake = 0.45;
                }
                SiegeEvent::ElfKnocked { elf_id, pos } => {
                    let pitch = -0.3 + ((elf_id % 5) as f32) * 0.18;
                    self.audio.play_pin_hit(0.85, pitch, true);
                    self.spawn_debris(
                        pos,
                        12,
                        &[[1.0, 0.84, 0.22], [0.22, 0.94, 0.56], [1.0, 0.98, 0.96]],
                        0.95,
                    );
                }
                SiegeEvent::Victory { .. } => {
                    self.audio.play_fanfare(FanfareKind::Strike);
                    let idx = self.sim.fort as usize;
                    let score = self.sim.score;
                    if self.best_scores[idx].map(|b| score > b).unwrap_or(true) {
                        self.best_scores[idx] = Some(score);
                        save_best(&self.window, self.sim.fort, score);
                    }
                    self.spawn_debris(
                        Vec2::new(9.5, 4.5),
                        36,
                        &[
                            [1.0, 0.24, 0.30],
                            [1.0, 0.82, 0.22],
                            [0.20, 0.92, 0.54],
                            [0.42, 0.86, 1.0],
                        ],
                        1.25,
                    );
                }
                SiegeEvent::OutOfAmmo => {
                    self.audio.play_fanfare(FanfareKind::Gutter);
                    self.audio.play_elf_giggle(0.25);
                }
            }
        }

        // Update heckling elf speech bubbles
        if let Some((_, _, ref mut ttl, _)) = self.active_quip {
            *ttl -= raw_dt;
            if *ttl <= 0.0 {
                self.active_quip = None;
                self.quip_cooldown = 1.6;
            }
        } else {
            self.quip_cooldown -= raw_dt;
            if self.quip_cooldown <= 0.0 && self.sim.phase == SiegePhase::Aiming {
                let standing: Vec<usize> = self
                    .sim
                    .elves
                    .iter()
                    .filter(|e| !e.knocked)
                    .map(|e| e.id)
                    .collect();
                if !standing.is_empty() {
                    let e_idx = ((self.fx_rng.next_f32() * standing.len() as f32) as usize)
                        .min(standing.len() - 1);
                    let q_idx = ((self.fx_rng.next_f32() * TAUNT_QUIPS.len() as f32) as usize)
                        .min(TAUNT_QUIPS.len() - 1);
                    let e_id = standing[e_idx];
                    let q = TAUNT_QUIPS[q_idx];
                    self.active_quip = Some((e_id, q, 3.0, false));
                }
            }
        }

        // Snow & debris animation
        let t = self.sim.elapsed;
        for flake in &mut self.snow {
            flake.pos.y -= flake.fall_speed * raw_dt;
            flake.pos.x += (t * 0.8 + flake.drift_phase).sin() * 0.4 * raw_dt;
            if flake.pos.y < 0.05 {
                flake.pos.y = 13.0;
            }
        }
        for p in &mut self.debris {
            p.ttl -= raw_dt;
            p.vel.y -= p.gravity * raw_dt;
            p.pos += p.vel * raw_dt;
            if p.pos.y < 0.08 {
                p.pos.y = 0.08;
                p.vel.y = -p.vel.y * 0.35;
                p.vel.x *= 0.72;
                p.vel.z *= 0.72;
            }
        }
        self.debris.retain(|p| p.ttl > 0.0);
        self.cam_shake = (self.cam_shake - raw_dt * 1.15).max(0.0);

        // Adaptive diorama camera: full battlefield overview while aiming -> smooth pan onto fort on impact!
        let (desired_pos, desired_target) = match self.sim.phase {
            SiegePhase::Aiming => (Vec3::new(-0.2, 5.4, 19.6), Vec3::new(0.4, 3.1, 0.0)),
            SiegePhase::InFlight => {
                if let Some(proj) = &self.sim.projectile {
                    let px = proj.pos.x.clamp(-6.0, 9.5);
                    let py = proj.pos.y.clamp(1.5, 9.0);
                    (
                        Vec3::new(px * 0.45 + 1.5, 4.9 + py * 0.18, 17.8),
                        Vec3::new(px * 0.55 + 2.8, 2.8 + py * 0.15, 0.0),
                    )
                } else {
                    (Vec3::new(5.2, 5.1, 16.5), Vec3::new(9.2, 2.8, 0.0))
                }
            }
            SiegePhase::Settling | SiegePhase::Victory | SiegePhase::OutOfAmmo => (
                Vec3::new(5.8 + 0.6 * (t * 0.5).sin(), 5.0, 15.6),
                Vec3::new(9.4, 2.6, 0.0),
            ),
        };
        let cam_lerp = (1.0 - (-4.2 * raw_dt).exp()).clamp(0.0, 1.0);
        self.cam_pos = self.cam_pos.lerp(desired_pos, cam_lerp);
        self.cam_target = self.cam_target.lerp(desired_target, cam_lerp);

        self.sync_hud();
        let view_proj = self.render();
        self.sync_speech_bubbles(view_proj);
    }

    fn sync_hud(&mut self) {
        let ammo_lbl = match self.catapult.ammo() {
            AmmoKind::Snowball => "Snowball",
            AmmoKind::OrnamentBomb => "Bomb",
        };
        let best_str = self.best_scores[self.sim.fort as usize]
            .map(|b| b.to_string())
            .unwrap_or_else(|| "—".to_string());
        let pins_text = format!(
            "Elves: {}/{} • Shots: {} • Score: {} (Best: {best_str}) • Ammo: {ammo_lbl} [Q]",
            self.sim.remaining_elves(),
            self.sim.elves.len(),
            self.sim.shots_left,
            self.sim.score
        );
        if pins_text != self.last_hud_pins {
            if let Some(el) = &self.hud.pins {
                el.set_text_content(Some(&pins_text));
            }
            self.last_hud_pins = pins_text;
        }

        let meter_visible = self.sim.phase == SiegePhase::Aiming;
        if self.last_meter_visible != Some(meter_visible) {
            if let Some(el) = &self.hud.meter {
                el.set_hidden(!meter_visible);
            }
            self.last_meter_visible = Some(meter_visible);
        }

        if meter_visible {
            let stage = self.catapult.stage();
            if self.last_meter_stage != Some(stage) {
                let active_idx = stage as usize;
                for (i, step_el) in self.hud.steps.iter().take(2).enumerate() {
                    if let Some(el) = step_el {
                        let cls = if i < active_idx {
                            "meter-step is-done"
                        } else if i == active_idx {
                            "meter-step is-active"
                        } else {
                            "meter-step"
                        };
                        el.set_class_name(cls);
                    }
                }
                if let Some(meter_el) = &self.hud.meter {
                    meter_el.set_class_name(match stage {
                        AimStage::Angle => "timing-meter stage-dir",
                        AimStage::Power => "timing-meter stage-power",
                    });
                }
                if let Some(track) = &self.hud.meter_track {
                    track.set_class_name(match stage {
                        AimStage::Angle => "meter-track",
                        AimStage::Power => "meter-track mode-power",
                    });
                }
                let (l, c, r) = match stage {
                    AimStage::Angle => ("LOW 15°", "ARC 40°", "HIGH 64°"),
                    AimStage::Power => ("SOFT", "STRONG", "MAX TENSION"),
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
                let pct = (self.catapult.normalized_needle() * 100.0).clamp(1.0, 99.0);
                let _ = needle.set_attribute("style", &format!("left: {pct:.1}%;"));
            }
        }

        let status_text = match self.sim.phase {
            SiegePhase::Aiming => match self.catapult.stage() {
                AimStage::Angle => {
                    let deg = self.catapult.current_angle_rad().to_degrees().round() as u32;
                    format!(
                        "ANGLE: {deg}° ({ammo_lbl}) • Tap/Space (1/2) to lock • Q swap ammo"
                    )
                }
                AimStage::Power => {
                    let pct = (self.catapult.current_power() * 100.0).round() as u32;
                    format!(
                        "POWER: {pct}% ({ammo_lbl}) • Tap/Space (2/2) to FIRE! • Esc back"
                    )
                }
            },
            SiegePhase::InFlight => {
                if self
                    .sim
                    .projectile
                    .as_ref()
                    .map(|p| p.ammo == AmmoKind::OrnamentBomb && p.active)
                    .unwrap_or(false)
                {
                    "ORNAMENT BOMB IN FLIGHT! Tap or Space for mid-air KABOOM!".to_string()
                } else {
                    "Incoming snowball! Brace for impact!".to_string()
                }
            }
            SiegePhase::Settling => "Timber! Watching the gingerbread crumble...".to_string(),
            SiegePhase::Victory => format!(
                "FORT DEMOLISHED! Score: {} • Tap or Space for next fort!",
                self.sim.score
            ),
            SiegePhase::OutOfAmmo => format!(
                "{} elf(s) survived on {} — Tap, Space, or R to retry!",
                self.sim.remaining_elves(),
                self.sim.fort.name()
            ),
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
        let Some((elf_id, text, _, is_panic)) = self.active_quip else {
            if !self.last_bubbles_html.is_empty() {
                layer.set_inner_html("");
                self.last_bubbles_html.clear();
            }
            return;
        };
        let Some(elf) = self.sim.elves.get(elf_id) else {
            return;
        };
        let vw = self.canvas.client_width().max(1) as f32;
        let vh = self.canvas.client_height().max(1) as f32;
        let head = Vec3::new(elf.pos.x, elf.pos.y + 0.95, 0.0);
        let clip = view_proj * Vec4::new(head.x, head.y, head.z, 1.0);
        if clip.w <= 0.1 {
            return;
        }
        let ndc = clip.truncate() / clip.w;
        let px = ((ndc.x * 0.5 + 0.5) * vw).clamp(150.0, (vw - 150.0).max(150.0));
        let py = (((1.0 - (ndc.y * 0.5 + 0.5)) * vh) - 10.0).clamp(88.0, (vh - 165.0).max(88.0));
        let tone = if is_panic { "tone-panic" } else { "tone-quip" };
        let html = format!(
            r#"<div class="elf-bubble {tone}" style="left:{px:.1}px;top:{py:.1}px;"><span class="elf-bubble-name">{}:</span>{text}</div>"#,
            elf.name
        );
        if html != self.last_bubbles_html {
            layer.set_inner_html(&html);
            self.last_bubbles_html = html;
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
        let shake = if self.cam_shake > 0.002 {
            Vec3::new(
                (t * 58.0).sin() * self.cam_shake,
                (t * 49.0).cos() * self.cam_shake * 0.8,
                0.0,
            )
        } else {
            Vec3::ZERO
        };
        let cam_pos = self.cam_pos + shake;
        let cam_target = self.cam_target + shake * 0.4;

        let aspect = (target_w as f32) / (target_h.max(1) as f32);
        let proj =
            glam::camera::rh::proj::opengl::perspective(46.0_f32.to_radians(), aspect, 0.1, 110.0);
        let view = glam::camera::rh::view::look_at_mat4(cam_pos, cam_target, Vec3::Y);
        let view_proj = proj * view;

        let env = LightingEnv {
            clear_color: [0.05, 0.09, 0.20],
            fog_color: [0.07, 0.12, 0.25],
            light_dir: Vec3::new(-0.32, 0.86, 0.42).normalize(),
            key_color: [1.06, 0.96, 0.86],
            sky_color: [0.42, 0.62, 0.92],
            ground_color: [0.18, 0.24, 0.40],
            point_pos: [
                Vec3::new(9.5, 4.8, 2.2),
                Vec3::new(-10.5, 3.6, 2.0),
                Vec3::new(0.0, 4.2, -2.5),
                Vec3::new(13.0, 3.0, -2.0),
            ],
            point_col: [
                [1.05, 0.78, 0.42],
                [0.85, 0.62, 0.36],
                [0.32, 0.88, 0.78],
                [0.92, 0.40, 0.32],
            ],
        };

        self.renderer
            .begin_frame_env(target_w as i32, target_h as i32, &env, view_proj, cam_pos);

        // World, lights, and shimmering aurora
        self.renderer
            .draw_mesh(&self.world_mesh, Mat4::IDENTITY, [1.0, 1.0, 1.0], 0.24, 0.0);
        let pulse = 0.88 + 0.12 * (t * 2.6).sin();
        self.renderer.draw_mesh(
            &self.lights_mesh,
            Mat4::IDENTITY,
            [pulse, pulse, pulse],
            0.1,
            0.95,
        );
        let aurora_xform = Mat4::from_translation(Vec3::new((t * 0.35).sin() * 0.9, 0.0, 0.0));
        self.renderer.draw_translucent(
            &self.aurora_mesh,
            aurora_xform,
            [0.24, 0.96, 0.70],
            0.96,
            0.34 * (0.85 + 0.15 * (t * 1.1).sin()),
        );

        // Catapult chassis + animated swinging throwing arm!
        let cat_base_m = Mat4::from_translation(Vec3::new(CATAPULT_PIVOT.x, 0.0, 0.0));
        self.renderer.draw_shadow(&self.catapult_base, cat_base_m, 0.0);
        self.renderer
            .draw_mesh(&self.catapult_base, cat_base_m, [1.0, 1.0, 1.0], 0.22, 0.0);

        let arm_angle = if self.sim.catapult_arm_anim > 0.0 {
            // Whip forward from cocked (+0.32) to stop (-1.18), then ease back
            let f = self.sim.catapult_arm_anim;
            -1.15 * f + 0.25 * (1.0 - f)
        } else if self.sim.phase == SiegePhase::Aiming && self.catapult.stage() == AimStage::Power {
            // Pull further back as power tension rises!
            0.18 + self.catapult.current_power() * 0.32
        } else {
            0.25
        };
        let arm_m = Mat4::from_translation(Vec3::new(CATAPULT_PIVOT.x, CATAPULT_PIVOT.y, 0.0))
            * Mat4::from_rotation_z(arm_angle);
        self.renderer.draw_shadow(&self.catapult_arm, arm_m, 0.0);
        self.renderer
            .draw_mesh(&self.catapult_arm, arm_m, [1.0, 1.0, 1.0], 0.25, 0.0);

        // Loaded projectile sitting inside the catapult scoop while aiming!
        if self.sim.phase == SiegePhase::Aiming {
            let cup_world = arm_m.transform_point3(Vec3::new(-1.82, 0.48, 0.0));
            let ammo_mesh = match self.catapult.ammo() {
                AmmoKind::Snowball => &self.snowball_mesh,
                AmmoKind::OrnamentBomb => &self.bomb_mesh,
            };
            let load_m = Mat4::from_translation(cup_world);
            self.renderer
                .draw_mesh(ammo_mesh, load_m, [1.0, 1.0, 1.0], 0.42, 0.05);
        }

        // Destructible Fort Blocks (with planar shadows & subtle damage darkening!)
        for b in &self.sim.blocks {
            if b.destroyed {
                continue;
            }
            let depth = match b.material {
                BlockMaterial::OrnamentKeg => b.half.x * 2.0,
                BlockMaterial::CandyBeam => 0.96,
                _ => 1.04,
            };
            let m = Mat4::from_translation(Vec3::new(b.pos.x, b.pos.y, 0.0))
                * Mat4::from_rotation_z(b.angle)
                * Mat4::from_scale(Vec3::new(b.half.x * 2.0, b.half.y * 2.0, depth));

            let (mesh, spec, emissive) = match b.material {
                BlockMaterial::Gingerbread => (&self.gingerbread_mesh, 0.16, 0.0),
                BlockMaterial::Ice => (&self.ice_mesh, 0.64, 0.12),
                BlockMaterial::CandyBeam => (&self.candy_beam_mesh, 0.30, 0.04),
                BlockMaterial::OrnamentKeg => (
                    &self.ornament_keg_mesh,
                    0.50,
                    0.18 + 0.10 * (t * 6.0).sin().abs(),
                ),
            };
            let dmg = b.damage_ratio();
            let tint = [1.0 - dmg * 0.25, 1.0 - dmg * 0.32, 1.0 - dmg * 0.32];
            self.renderer.draw_shadow(mesh, m, 0.0);
            self.renderer.draw_mesh(mesh, m, tint, spec, emissive);
        }

        // Garrison Elves
        for elf in &self.sim.elves {
            let mesh = &self.elf_meshes[(elf.archetype as usize) % self.elf_meshes.len()];
            let bob = if !elf.knocked && !elf.awake {
                ((t * 4.4 + elf.idle_phase).sin().abs()) * 0.07
            } else {
                0.0
            };
            let sway = if !elf.knocked && !elf.awake {
                (t * 2.8 + elf.idle_phase).sin() * 0.09
            } else {
                0.0
            };
            let m = Mat4::from_translation(Vec3::new(elf.pos.x, elf.pos.y - elf.radius + bob, 0.0))
                * Mat4::from_rotation_z(elf.angle + sway);
            self.renderer.draw_shadow(mesh, m, 0.0);
            self.renderer
                .draw_mesh(mesh, m, [1.0, 1.0, 1.0], 0.16, 0.0);
        }

        // Active flying / rolling projectile
        if let Some(proj) = &self.sim.projectile {
            if proj.active {
                let mesh = match proj.ammo {
                    AmmoKind::Snowball => &self.snowball_mesh,
                    AmmoKind::OrnamentBomb => &self.bomb_mesh,
                };
                let m = Mat4::from_translation(Vec3::new(proj.pos.x, proj.pos.y, 0.0))
                    * Mat4::from_rotation_z(proj.angle);
                self.renderer.draw_shadow(mesh, m, 0.0);
                let emissive = if proj.ammo == AmmoKind::OrnamentBomb {
                    0.22
                } else {
                    0.04
                };
                self.renderer
                    .draw_mesh(mesh, m, [1.0, 1.0, 1.0], 0.45, emissive);
            }
        }

        // High-contrast dark-rimmed 3D parabolic trajectory ribbon + target bullseye!
        if self.sim.phase == SiegePhase::Aiming {
            let cmd = self.catapult.preview_command();
            let stage = self.catapult.stage();
            let (count, tint) = match stage {
                AimStage::Angle => (18, [1.0, 0.78, 0.04]),
                AimStage::Power => {
                    let hot = cmd.power;
                    (28, [1.0, (0.58 - hot * 0.44).max(0.10), 0.08])
                }
            };
            let pts = SiegeSim::predict_trajectory(cmd, count);
            if pts.len() >= 2 {
                for i in 0..(pts.len() - 1) {
                    let p0 = pts[i];
                    let p1 = pts[i + 1];
                    let delta = p1 - p0;
                    let len = delta.length();
                    if len < 0.05 {
                        continue;
                    }
                    let ang = delta.y.atan2(delta.x);
                    let mid = (p0 + p1) * 0.5;
                    let m = Mat4::from_translation(mid)
                        * Mat4::from_rotation_z(ang)
                        * Mat4::from_scale(Vec3::new(len * 0.68, 1.0, 1.0));
                    self.renderer
                        .draw_mesh(&self.guides.dash_outer, m, [1.0, 1.0, 1.0], 0.05, 0.55);
                    self.renderer
                        .draw_mesh(&self.guides.dash_inner, m, tint, 0.10, 0.98);
                }
            }
            if let Some(&end_pt) = pts.last() {
                let s = 1.0 + 0.09 * (t * 6.5).sin();
                let tm = Mat4::from_translation(end_pt) * Mat4::from_scale(Vec3::splat(s));
                self.renderer
                    .draw_mesh(&self.guides.target_outer, tm, [1.0, 1.0, 1.0], 0.05, 0.55);
                self.renderer
                    .draw_mesh(&self.guides.target_inner, tm, tint, 0.10, 0.98);
            }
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
                .draw_mesh(&self.debris_mesh, m, p.color, 0.15, 0.65);
        }

        // Falling snow
        for flake in &self.snow {
            let m = Mat4::from_translation(flake.pos);
            self.renderer
                .draw_mesh(&self.snow_mesh, m, [0.96, 0.98, 1.0], 0.0, 0.80);
        }

        view_proj
    }
}

fn load_best(window: &Window, fort: FortId) -> Option<u32> {
    let storage = window.local_storage().ok()??;
    storage.get_item(fort.storage_key()).ok()??.parse::<u32>().ok()
}

fn save_best(window: &Window, fort: FortId, score: u32) {
    if let Ok(Some(storage)) = window.local_storage() {
        let _ = storage.set_item(fort.storage_key(), &score.to_string());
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
            st.borrow_mut().cycle_fort();
        });
        btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("fort button bind failed: {e:?}"))?;
        cb.forget();
    }

    if let Some(btn) = document.get_element_by_id("btn-reset") {
        let st = Rc::clone(&state);
        let btn_el = btn.clone().dyn_into::<HtmlElement>().ok();
        let cb = Closure::<dyn FnMut()>::new(move || {
            if let Some(el) = &btn_el {
                let _ = el.blur();
            }
            st.borrow_mut().reset_fort();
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
