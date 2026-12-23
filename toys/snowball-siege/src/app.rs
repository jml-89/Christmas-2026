use std::cell::RefCell;
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec2, Vec3};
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

struct BlastRing {
    pos: Vec2,
    max_radius: f32,
    ttl: f32,
    max_ttl: f32,
}

struct GpuGuides {
    dash_outer: GpuMesh,
    dash_inner: GpuMesh,
}

struct HudRefs {
    pins: Option<HtmlElement>,
    status: Option<HtmlElement>,
    fort_btn: Option<HtmlElement>,
    ammo_btn: Option<HtmlElement>,
    meter: Option<HtmlElement>,
    meter_track: Option<HtmlElement>,
    meter_needle: Option<HtmlElement>,
    meter_left: Option<HtmlElement>,
    mute_btn: Option<HtmlElement>,
}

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
    wind_pole: GpuMesh,
    wind_pennant: GpuMesh,
    gingerbread_mesh: GpuMesh,
    ice_mesh: GpuMesh,
    candy_beam_mesh: GpuMesh,
    fruitcake_mesh: GpuMesh,
    marshmallow_mesh: GpuMesh,
    ornament_keg_mesh: GpuMesh,
    crack_mesh: GpuMesh,
    snowball_mesh: GpuMesh,
    bomb_mesh: GpuMesh,
    elf_meshes: [GpuMesh; 5],
    helmet_mesh: GpuMesh,
    blast_ring_mesh: GpuMesh,
    guides: GpuGuides,
    snow_mesh: GpuMesh,
    debris_mesh: GpuMesh,

    // Game state
    sim: SiegeSim,
    catapult: TwoTapCatapult,
    best_scores: [Option<u32>; 5],
    timestep: FixedTimestep,
    last_tap_ms: f64,
    last_time_ms: Option<f64>,

    // Camera & particles
    cam_pos: Vec3,
    cam_target: Vec3,
    cam_shake: f32,
    snow: Vec<SnowParticle>,
    debris: Vec<DebrisParticle>,
    blast_rings: Vec<BlastRing>,
    fx_rng: Rng,

    // Cached HUD strings
    last_hud_pins: String,
    last_hud_status: String,
    last_status_visible: Option<bool>,
    last_meter_stage: Option<AimStage>,
    last_meter_visible: Option<bool>,
    last_meter_label: String,
    last_ammo_label: String,
    last_ammo_class: String,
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

        // Enable minimal uncluttered HUD styling for Snowball Siege (leaving Elf Bowling untouched!)
        if let Some(body) = document.body() {
            body.set_class_name("toy-page toy-minimal-hud");
        }

        // Hide unused bubble layer & secondary meter labels to eliminate hovering clutter
        if let Some(bubbles) = get_el("hud-bubbles") {
            bubbles.set_hidden(true);
            bubbles.set_inner_html("");
        }
        if let Some(el) = get_el("meter-center") {
            el.set_hidden(true);
        }
        if let Some(el) = get_el("meter-right") {
            el.set_hidden(true);
        }
        if let Some(reset_btn) = get_el("btn-reset") {
            reset_btn.set_text_content(Some("Reset"));
        }

        // Add compact clickable Ammo pill in top-left next to Fort switcher
        let mut ammo_btn = get_el("btn-ammo");
        if ammo_btn.is_none() {
            if let Some(fort_btn) = get_el("btn-alley") {
                if let Some(parent) = fort_btn.parent_element() {
                    if let Ok(btn) = document.create_element("button") {
                        let _ = btn.set_attribute("id", "btn-ammo");
                        let _ = btn.set_attribute("type", "button");
                        let _ = btn.set_attribute("class", "pill-btn");
                        let _ = btn.set_attribute("title", "Swap ammo (Q)");
                        let _ = parent.append_child(&btn);
                        ammo_btn = btn.dyn_into::<HtmlElement>().ok();
                    }
                }
            }
        }

        let hud = HudRefs {
            pins: get_el("hud-pins"),
            status: get_el("hud-status"),
            fort_btn: get_el("btn-alley"),
            ammo_btn,
            meter: get_el("hud-meter"),
            meter_track: get_el("meter-track"),
            meter_needle: get_el("meter-needle"),
            meter_left: get_el("meter-left"),
            mute_btn: get_el("btn-mute"),
        };

        let renderer = Renderer::from_canvas(&canvas)?;
        let world_mesh = renderer.upload_mesh(&scene::build_siege_world())?;
        let lights_mesh = renderer.upload_mesh(&scene::build_siege_lights())?;
        let aurora_mesh = renderer.upload_mesh(&scene::build_siege_aurora())?;
        let catapult_base = renderer.upload_mesh(&scene::build_catapult_base())?;
        let catapult_arm = renderer.upload_mesh(&scene::build_catapult_arm())?;
        let wind_pole = renderer.upload_mesh(&scene::build_wind_pole())?;
        let wind_pennant = renderer.upload_mesh(&scene::build_wind_pennant())?;
        let gingerbread_mesh = renderer.upload_mesh(&scene::build_gingerbread_unit_block())?;
        let ice_mesh = renderer.upload_mesh(&scene::build_ice_unit_block())?;
        let candy_beam_mesh = renderer.upload_mesh(&scene::build_candy_unit_beam())?;
        let fruitcake_mesh = renderer.upload_mesh(&scene::build_fruitcake_stone_unit_block())?;
        let marshmallow_mesh = renderer.upload_mesh(&scene::build_marshmallow_unit_block())?;
        let ornament_keg_mesh = renderer.upload_mesh(&scene::build_ornament_keg_unit())?;
        let crack_mesh = renderer.upload_mesh(&scene::build_crack_overlay_unit())?;
        let snowball_mesh = renderer.upload_mesh(&scene::build_snowball_projectile())?;
        let bomb_mesh = renderer.upload_mesh(&scene::build_ornament_bomb_projectile())?;
        let elf_meshes = [
            renderer.upload_mesh(&scene::build_garrison_elf(0))?,
            renderer.upload_mesh(&scene::build_garrison_elf(1))?,
            renderer.upload_mesh(&scene::build_garrison_elf(2))?,
            renderer.upload_mesh(&scene::build_garrison_elf(3))?,
            renderer.upload_mesh(&scene::build_garrison_elf(4))?,
        ];
        let helmet_mesh = renderer.upload_mesh(&scene::build_captain_helmet())?;
        let blast_ring_mesh = renderer.upload_mesh(&scene::build_blast_ring())?;

        let g = scene::build_siege_guides();
        let guides = GpuGuides {
            dash_outer: renderer.upload_mesh(&g.dash_outer)?,
            dash_inner: renderer.upload_mesh(&g.dash_inner)?,
        };
        let snow_mesh = renderer.upload_mesh(&scene::build_snowflake())?;
        let debris_mesh = renderer.upload_mesh(&scene::build_debris_chunk())?;

        let mut snow_rng = Rng::new(2026_2512);
        let mut snow = Vec::with_capacity(120);
        for _ in 0..120 {
            snow.push(SnowParticle {
                pos: Vec3::new(
                    snow_rng.range_f32(-22.0, 24.0),
                    snow_rng.range_f32(0.4, 13.5),
                    snow_rng.range_f32(-14.0, 6.0),
                ),
                fall_speed: snow_rng.range_f32(0.70, 1.55),
                drift_phase: snow_rng.range_f32(0.0, std::f32::consts::TAU),
            });
        }

        let best_scores = [
            load_best(&window, FortId::GingerbreadGate),
            load_best(&window, FortId::FrostingTower),
            load_best(&window, FortId::MarshmallowBastion),
            load_best(&window, FortId::CandyCitadel),
            load_best(&window, FortId::KrampusKeep),
        ];

        let sim = SiegeSim::new(2026);
        let mut catapult = TwoTapCatapult::new();
        catapult.set_speed_scale(sim.fort.meter_speed_scale());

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
            wind_pole,
            wind_pennant,
            gingerbread_mesh,
            ice_mesh,
            candy_beam_mesh,
            fruitcake_mesh,
            marshmallow_mesh,
            ornament_keg_mesh,
            crack_mesh,
            snowball_mesh,
            bomb_mesh,
            elf_meshes,
            helmet_mesh,
            blast_ring_mesh,
            guides,
            snow_mesh,
            debris_mesh,
            sim,
            catapult,
            best_scores,
            timestep: FixedTimestep::new(1.0 / 120.0),
            last_tap_ms: -1000.0,
            last_time_ms: None,
            cam_pos: Vec3::new(-0.1, 5.4, 20.2),
            cam_target: Vec3::new(0.6, 3.1, 0.0),
            cam_shake: 0.0,
            snow,
            debris: Vec::with_capacity(220),
            blast_rings: Vec::with_capacity(8),
            fx_rng: Rng::new(2026_999),
            last_hud_pins: String::new(),
            last_hud_status: String::new(),
            last_status_visible: None,
            last_meter_stage: None,
            last_meter_visible: None,
            last_meter_label: String::new(),
            last_ammo_label: String::new(),
            last_ammo_class: String::new(),
        };
        state.sync_fort_button();
        Ok(state)
    }

    fn select_fort(&mut self, fort: FortId) {
        self.sim.load_fort(fort);
        self.catapult.reset();
        self.catapult.set_ammo(AmmoKind::Snowball);
        self.catapult.set_speed_scale(fort.meter_speed_scale());
        self.debris.clear();
        self.blast_rings.clear();
        self.cam_shake = 0.0;
        self.sync_fort_button();
    }

    fn cycle_fort(&mut self) {
        self.select_fort(self.sim.fort.next());
    }

    fn reset_fort(&mut self) {
        self.select_fort(self.sim.fort);
    }

    fn toggle_ammo(&mut self) {
        if self.sim.phase == SiegePhase::Aiming {
            self.catapult.toggle_ammo(self.sim.bombs_left);
            self.audio.play_meter_lock(0);
        }
    }

    fn sync_fort_button(&self) {
        if let Some(btn) = &self.hud.fort_btn {
            let num = (self.sim.fort as usize) + 1;
            let total = FortId::ALL.len();
            btn.set_text_content(Some(&format!("{num}/{total} {} ▸", self.sim.fort.name())));
            let _ = btn.set_attribute(
                "title",
                &format!(
                    "{} — Click or press 1-5 to switch fort",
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
                        self.catapult.sync_ammo_availability(self.sim.bombs_left);
                    }
                }
            },
            SiegePhase::InFlight => {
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
                self.toggle_ammo();
            }
            "1" => self.select_fort(FortId::GingerbreadGate),
            "2" => self.select_fort(FortId::FrostingTower),
            "3" => self.select_fort(FortId::MarshmallowBastion),
            "4" => self.select_fort(FortId::CandyCitadel),
            "5" => self.select_fort(FortId::KrampusKeep),
            "r" | "R" => self.reset_fort(),
            "m" | "M" => self.toggle_mute(),
            _ => {}
        }
    }

    fn spawn_debris(&mut self, origin: Vec2, count: usize, palette: &[[f32; 3]], speed_scale: f32) {
        for i in 0..count {
            if self.debris.len() >= 240 {
                self.debris.remove(0);
            }
            let ang = self.fx_rng.range_f32(0.0, std::f32::consts::TAU);
            let spd = self.fx_rng.range_f32(2.2, 6.6) * speed_scale;
            let vz = self.fx_rng.range_f32(-2.2, 2.2);
            let life = self.fx_rng.range_f32(0.50, 1.25);
            self.debris.push(DebrisParticle {
                pos: Vec3::new(origin.x, origin.y.max(0.15), self.fx_rng.range_f32(-0.3, 0.3)),
                vel: Vec3::new(ang.cos() * spd, ang.sin().abs() * spd + 1.8, vz),
                color: palette[i % palette.len()],
                scale: self.fx_rng.range_f32(0.60, 1.40),
                ttl: life,
                max_ttl: life,
                gravity: 12.2,
                spin_phase: self.fx_rng.range_f32(0.0, std::f32::consts::TAU),
            });
        }
    }

    fn material_palette(material: BlockMaterial) -> &'static [[f32; 3]] {
        match material {
            BlockMaterial::Ice => &[[0.58, 0.90, 1.0], [0.95, 0.99, 1.0]],
            BlockMaterial::Gingerbread => &[[0.70, 0.42, 0.19], [0.98, 0.96, 0.94]],
            BlockMaterial::CandyBeam => &[[0.92, 0.16, 0.22], [0.98, 0.98, 1.0]],
            BlockMaterial::FruitcakeStone => &[
                [0.32, 0.20, 0.27],
                [0.92, 0.18, 0.32],
                [0.16, 0.78, 0.46],
                [0.96, 0.70, 0.16],
            ],
            BlockMaterial::Marshmallow => &[[0.99, 0.93, 0.94], [0.98, 0.78, 0.84]],
            BlockMaterial::OrnamentKeg => &[[1.0, 0.76, 0.16], [1.0, 0.26, 0.20]],
        }
    }

    fn frame(&mut self, now_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);

        if self.sim.phase == SiegePhase::Aiming {
            self.catapult.sync_ammo_availability(self.sim.bombs_left);
            self.catapult.advance(raw_dt);
        }

        let sim = &mut self.sim;
        self.timestep.advance(raw_dt, |dt| sim.step(dt));

        // Emit sizzling sparks from any primed Ornament Kegs!
        let primed_positions: Vec<Vec2> = self
            .sim
            .blocks
            .iter()
            .filter(|b| !b.destroyed && b.fuse_timer.is_some())
            .map(|b| b.pos + Vec2::new(0.0, b.half.y))
            .collect();
        for pos in primed_positions {
            self.spawn_debris(pos, 2, &[[1.0, 0.88, 0.24], [1.0, 0.42, 0.12]], 0.75);
        }

        // Process simulation events into material-distinct SFX, debris, shockwave rings & camera shake
        let events = self.sim.drain_events();
        for ev in events {
            match ev {
                SiegeEvent::CatapultFired { .. } => {
                    self.audio.play_catapult_launch();
                }
                SiegeEvent::BlockImpact {
                    pos,
                    intensity,
                    material,
                } => {
                    match material {
                        BlockMaterial::Marshmallow => self.audio.play_bumper_boing(intensity),
                        BlockMaterial::FruitcakeStone => self.audio.play_wood_thump(intensity),
                        BlockMaterial::Ice => self.audio.play_block_crack(intensity, true),
                        _ => self.audio.play_block_crack(intensity, false),
                    }
                    let count = if material == BlockMaterial::Marshmallow {
                        3
                    } else {
                        7
                    };
                    self.spawn_debris(pos, count, Self::material_palette(material), 0.65 + intensity * 0.45);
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
                    let count = if fractured { 10 } else { 16 };
                    self.spawn_debris(pos, count, Self::material_palette(material), 1.05);
                    self.cam_shake = (self.cam_shake + 0.16).min(0.32);
                }
                SiegeEvent::KegPrimed { pos } => {
                    self.audio.play_meter_lock(2);
                    self.spawn_debris(pos, 10, &[[1.0, 0.86, 0.24], [1.0, 0.35, 0.12]], 0.9);
                }
                SiegeEvent::Explosion { pos, radius } => {
                    self.audio.play_explosion();
                    self.blast_rings.push(BlastRing {
                        pos,
                        max_radius: radius * 0.92,
                        ttl: 0.36,
                        max_ttl: 0.36,
                    });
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
                SiegeEvent::HelmetPopped { pos, .. } => {
                    self.audio.play_bumper_boing(0.88);
                    self.audio.play_block_crack(0.65, true);
                    self.spawn_debris(
                        pos + Vec2::new(0.0, 0.35),
                        10,
                        &[[0.98, 0.80, 0.22], [0.90, 0.18, 0.24], [1.0, 0.98, 0.92]],
                        1.1,
                    );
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
                        38,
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

        // Wind-driven snowfall & debris simulation
        let t = self.sim.elapsed;
        let wind_x = self.sim.current_wind_x();
        for flake in &mut self.snow {
            flake.pos.y -= flake.fall_speed * raw_dt;
            flake.pos.x += (wind_x * 2.1 + (t * 0.9 + flake.drift_phase).sin() * 0.38) * raw_dt;
            if flake.pos.y < 0.05 {
                flake.pos.y = 13.5;
            }
            if flake.pos.x > 24.0 {
                flake.pos.x = -22.0;
            } else if flake.pos.x < -22.0 {
                flake.pos.x = 24.0;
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

        for r in &mut self.blast_rings {
            r.ttl -= raw_dt;
        }
        self.blast_rings.retain(|r| r.ttl > 0.0);
        self.cam_shake = (self.cam_shake - raw_dt * 1.15).max(0.0);

        // Adaptive diorama camera: full battlefield overview while aiming -> smooth pan onto fort on impact
        let (desired_pos, desired_target) = match self.sim.phase {
            SiegePhase::Aiming => (Vec3::new(0.2, 5.5, 20.6), Vec3::new(0.8, 3.1, 0.0)),
            SiegePhase::InFlight => {
                if let Some(proj) = &self.sim.projectile {
                    let px = proj.pos.x.clamp(-6.0, 10.0);
                    let py = proj.pos.y.clamp(1.5, 9.0);
                    (
                        Vec3::new(px * 0.45 + 1.8, 5.0 + py * 0.18, 18.2),
                        Vec3::new(px * 0.55 + 3.0, 2.8 + py * 0.15, 0.0),
                    )
                } else {
                    (Vec3::new(5.5, 5.1, 17.0), Vec3::new(9.5, 2.8, 0.0))
                }
            }
            SiegePhase::Settling | SiegePhase::Victory | SiegePhase::OutOfAmmo => (
                Vec3::new(6.0 + 0.5 * (t * 0.5).sin(), 5.1, 16.4),
                Vec3::new(9.6, 2.7, 0.0),
            ),
        };
        let cam_lerp = (1.0 - (-4.2 * raw_dt).exp()).clamp(0.0, 1.0);
        self.cam_pos = self.cam_pos.lerp(desired_pos, cam_lerp);
        self.cam_target = self.cam_target.lerp(desired_target, cam_lerp);

        self.sync_hud();
        self.render();
    }

    fn sync_hud(&mut self) {
        // 1. Compact clickable Ammo pill
        let (ammo_label, ammo_cls) = match (self.catapult.ammo(), self.sim.bombs_left) {
            (AmmoKind::OrnamentBomb, n) if n > 0 => (
                format!("Bomb ×{n} [Q]"),
                "pill-btn pill-ammo-bomb".to_string(),
            ),
            (_, 0) => ("Snowball".to_string(), "pill-btn pill-ammo-empty".to_string()),
            (_, n) => (format!("Snowball · {n}B [Q]"), "pill-btn".to_string()),
        };
        if ammo_label != self.last_ammo_label {
            if let Some(btn) = &self.hud.ammo_btn {
                btn.set_text_content(Some(&ammo_label));
            }
            self.last_ammo_label = ammo_label;
        }
        if ammo_cls != self.last_ammo_class {
            if let Some(btn) = &self.hud.ammo_btn {
                btn.set_class_name(&ammo_cls);
            }
            self.last_ammo_class = ammo_cls;
        }

        // 2. Slim single-line top stat strip
        let wind = self.sim.current_wind_x();
        let wind_str = if wind.abs() < 0.12 {
            "Calm".to_string()
        } else if wind > 0.0 {
            format!("Wind → {:.1}", wind)
        } else {
            format!("Wind ← {:.1}", -wind)
        };
        let best_suffix = self.best_scores[self.sim.fort as usize]
            .map(|b| format!(" ({b})"))
            .unwrap_or_default();
        let pins_text = format!(
            "Elves {}/{} • Shots {} • {} • {}{}",
            self.sim.remaining_elves(),
            self.sim.elves.len(),
            self.sim.shots_left,
            wind_str,
            self.sim.score,
            best_suffix
        );
        if pins_text != self.last_hud_pins {
            if let Some(el) = &self.hud.pins {
                el.set_text_content(Some(&pins_text));
            }
            self.last_hud_pins = pins_text;
        }

        // 3. Minimal slim bottom gauge (visible ONLY while Aiming; completely gone in flight!)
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
                self.last_meter_stage = Some(stage);
            }

            let lbl = match stage {
                AimStage::Angle => {
                    let deg = self.catapult.current_angle_rad().to_degrees().round() as u32;
                    format!("ANG {deg}°")
                }
                AimStage::Power => {
                    let pct = (self.catapult.current_power() * 100.0).round() as u32;
                    format!("PWR {pct}%")
                }
            };
            if lbl != self.last_meter_label {
                if let Some(el) = &self.hud.meter_left {
                    el.set_text_content(Some(&lbl));
                }
                self.last_meter_label = lbl;
            }

            if let Some(needle) = &self.hud.meter_needle {
                let pct = (self.catapult.normalized_needle() * 100.0).clamp(1.0, 99.0);
                let _ = needle.set_attribute("style", &format!("left: {pct:.1}%;"));
            }
        }

        // 4. Hide bottom status banner during active gameplay; show concise prompt ONLY on Victory / OutOfAmmo!
        let (status_visible, status_text) = match self.sim.phase {
            SiegePhase::Victory => (
                true,
                format!(
                    "FORT CLEARED • {} pts — Tap/Space for next fort",
                    self.sim.score
                ),
            ),
            SiegePhase::OutOfAmmo => (
                true,
                format!(
                    "{} elf(s) left — Tap/Space to retry",
                    self.sim.remaining_elves()
                ),
            ),
            _ => (false, String::new()),
        };

        if self.last_status_visible != Some(status_visible) {
            if let Some(el) = &self.hud.status {
                el.set_hidden(!status_visible);
            }
            self.last_status_visible = Some(status_visible);
        }
        if status_visible && status_text != self.last_hud_status {
            if let Some(el) = &self.hud.status {
                el.set_text_content(Some(&status_text));
            }
            self.last_hud_status = status_text;
        }
    }

    fn render(&mut self) {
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

        // Diegetic 3D wind pennant pole beside the catapult!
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

        // Catapult chassis + animated throwing arm
        let cat_base_m = Mat4::from_translation(Vec3::new(CATAPULT_PIVOT.x, 0.0, 0.0));
        self.renderer.draw_shadow(&self.catapult_base, cat_base_m, 0.0);
        self.renderer
            .draw_mesh(&self.catapult_base, cat_base_m, [1.0, 1.0, 1.0], 0.22, 0.0);

        let arm_angle = if self.sim.catapult_arm_anim > 0.0 {
            let f = self.sim.catapult_arm_anim;
            -1.15 * f + 0.25 * (1.0 - f)
        } else if self.sim.phase == SiegePhase::Aiming && self.catapult.stage() == AimStage::Power {
            0.18 + self.catapult.current_power() * 0.36
        } else {
            0.25
        };
        let arm_m = Mat4::from_translation(Vec3::new(CATAPULT_PIVOT.x, CATAPULT_PIVOT.y, 0.0))
            * Mat4::from_rotation_z(arm_angle);
        self.renderer.draw_shadow(&self.catapult_arm, arm_m, 0.0);
        self.renderer
            .draw_mesh(&self.catapult_arm, arm_m, [1.0, 1.0, 1.0], 0.25, 0.0);

        // Loaded projectile sitting in the catapult scoop while aiming
        if self.sim.phase == SiegePhase::Aiming {
            let cup_world = arm_m.transform_point3(Vec3::new(-1.82, 0.48, 0.0));
            let (ammo_mesh, emissive) = match self.catapult.ammo() {
                AmmoKind::Snowball => (&self.snowball_mesh, 0.05),
                AmmoKind::OrnamentBomb => (&self.bomb_mesh, 0.26),
            };
            let load_m = Mat4::from_translation(cup_world);
            self.renderer
                .draw_mesh(ammo_mesh, load_m, [1.0, 1.0, 1.0], 0.42, emissive);
        }

        // Destructible Fort Blocks (6 materials + structural crack overlays + fusing keg glow!)
        for b in &self.sim.blocks {
            if b.destroyed {
                continue;
            }
            let depth = match b.material {
                BlockMaterial::OrnamentKeg => b.half.x * 2.0,
                BlockMaterial::CandyBeam => 0.94,
                BlockMaterial::FruitcakeStone => 1.12,
                BlockMaterial::Marshmallow => 1.08,
                _ => 1.02,
            };
            let m = Mat4::from_translation(Vec3::new(b.pos.x, b.pos.y, 0.0))
                * Mat4::from_rotation_z(b.angle)
                * Mat4::from_scale(Vec3::new(b.half.x * 2.0, b.half.y * 2.0, depth));

            let (mesh, spec, emissive) = match b.material {
                BlockMaterial::Gingerbread => (&self.gingerbread_mesh, 0.16, 0.0),
                BlockMaterial::Ice => (&self.ice_mesh, 0.84, 0.14),
                BlockMaterial::CandyBeam => (&self.candy_beam_mesh, 0.30, 0.04),
                BlockMaterial::FruitcakeStone => (&self.fruitcake_mesh, 0.24, 0.02),
                BlockMaterial::Marshmallow => (&self.marshmallow_mesh, 0.10, 0.06),
                BlockMaterial::OrnamentKeg => {
                    let glow = if b.fuse_timer.is_some() {
                        0.65 + 0.30 * (t * 36.0).sin().abs()
                    } else {
                        0.18 + 0.10 * (t * 6.0).sin().abs()
                    };
                    (&self.ornament_keg_mesh, 0.52, glow)
                }
            };
            let dmg = b.damage_ratio();
            let tint = if b.fuse_timer.is_some() {
                [1.25, 0.92, 0.58]
            } else {
                [1.0 - dmg * 0.22, 1.0 - dmg * 0.28, 1.0 - dmg * 0.28]
            };
            self.renderer.draw_shadow(mesh, m, 0.0);
            self.renderer.draw_mesh(mesh, m, tint, spec, emissive);

            // Visible fracture cracks on damaged masonry / ice / candy beams!
            if dmg > 0.28 && b.material != BlockMaterial::OrnamentKeg {
                self.renderer
                    .draw_mesh(&self.crack_mesh, m, [1.0, 1.0, 1.0], 0.0, 0.0);
            }
        }

        // Garrison Elves (diegetic 3D panic/taunt motion + gleaming Captain helmets!)
        let incoming_danger = self.sim.phase == SiegePhase::InFlight;
        for elf in &self.sim.elves {
            let mesh = &self.elf_meshes[(elf.archetype as usize) % self.elf_meshes.len()];
            let (bob, sway) = if !elf.knocked && !elf.awake {
                if incoming_danger {
                    (
                        ((t * 14.0 + elf.idle_phase).sin().abs()) * 0.12,
                        (t * 18.0 + elf.idle_phase).sin() * 0.16,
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
            let m = Mat4::from_translation(Vec3::new(elf.pos.x, elf.pos.y - elf.radius + bob, 0.0))
                * Mat4::from_rotation_z(elf.angle + sway);
            self.renderer.draw_shadow(mesh, m, 0.0);
            self.renderer
                .draw_mesh(mesh, m, [1.0, 1.0, 1.0], 0.16, 0.0);

            if elf.helmet_intact {
                self.renderer
                    .draw_mesh(&self.helmet_mesh, m, [1.0, 1.0, 1.0], 0.72, 0.12);
            }
        }

        // Active flying / rolling projectile (scaled dynamically as snowball sheds snow!)
        if let Some(proj) = &self.sim.projectile {
            if proj.active {
                let mesh = match proj.ammo {
                    AmmoKind::Snowball => &self.snowball_mesh,
                    AmmoKind::OrnamentBomb => &self.bomb_mesh,
                };
                let scale = (proj.radius / proj.base_radius).clamp(0.75, 1.0);
                let m = Mat4::from_translation(Vec3::new(proj.pos.x, proj.pos.y, 0.0))
                    * Mat4::from_rotation_z(proj.angle)
                    * Mat4::from_scale(Vec3::splat(scale));
                self.renderer.draw_shadow(mesh, m, 0.0);
                let emissive = if proj.ammo == AmmoKind::OrnamentBomb {
                    0.26 + 0.14 * (t * 16.0).sin().abs()
                } else {
                    0.04
                };
                self.renderer
                    .draw_mesh(mesh, m, [1.0, 1.0, 1.0], 0.45, emissive);
            }
        }

        // Short partial 3D launch arc (guides angle & power near the catapult without spoiling impact!)
        if self.sim.phase == SiegePhase::Aiming {
            let cmd = self.catapult.preview_command();
            let stage = self.catapult.stage();
            let (count, tint) = match stage {
                AimStage::Angle => (10, [1.0, 0.80, 0.10]),
                AimStage::Power => {
                    let hot = cmd.power;
                    (13, [1.0, (0.58 - hot * 0.44).max(0.10), 0.10])
                }
            };
            let pts = SiegeSim::predict_trajectory_partial(cmd, count);
            if pts.len() >= 2 {
                let seg_total = (pts.len() - 1) as f32;
                for i in 0..(pts.len() - 1) {
                    let p0 = pts[i];
                    let p1 = pts[i + 1];
                    let delta = p1 - p0;
                    let len = delta.length();
                    if len < 0.04 {
                        continue;
                    }
                    let taper = 1.0 - (i as f32 / seg_total) * 0.45;
                    let ang = delta.y.atan2(delta.x);
                    let mid = (p0 + p1) * 0.5;
                    let m = Mat4::from_translation(mid)
                        * Mat4::from_rotation_z(ang)
                        * Mat4::from_scale(Vec3::new(len * 0.62, taper, taper));
                    self.renderer
                        .draw_mesh(&self.guides.dash_outer, m, [1.0, 1.0, 1.0], 0.05, 0.50);
                    self.renderer
                        .draw_mesh(&self.guides.dash_inner, m, tint, 0.10, 0.95);
                }
            }
        }

        // Expanding 3D blast shockwave rings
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
                .draw_mesh(&self.debris_mesh, m, p.color, 0.15, 0.65);
        }

        // Falling snow
        for flake in &self.snow {
            let m = Mat4::from_translation(flake.pos);
            self.renderer
                .draw_mesh(&self.snow_mesh, m, [0.96, 0.98, 1.0], 0.0, 0.80);
        }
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

    if let Some(btn) = document.get_element_by_id("btn-ammo") {
        let st = Rc::clone(&state);
        let btn_el = btn.clone().dyn_into::<HtmlElement>().ok();
        let cb = Closure::<dyn FnMut()>::new(move || {
            if let Some(el) = &btn_el {
                let _ = el.blur();
            }
            st.borrow_mut().toggle_ammo();
        });
        btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("ammo button bind failed: {e:?}"))?;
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
