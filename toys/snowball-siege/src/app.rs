use std::cell::RefCell;
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::chatter::{BubbleTone, ElfChatterInfo, SiegeChatterDirector, voice_pitch_for};
use crate::campaign::Campaign;
use crate::controls::{AimRelease, DirectAim};
use crate::forts::{BlockMaterial, FortId};
use crate::scene;
use crate::sim::{
    AmmoKind, CATAPULT_PIVOT, ELF_COM_Y, LaunchCommand, SiegeEvent, SiegePhase, SiegeSim,
};

/// End-of-level banners ignore taps for this long so a stray tap cannot skip them.
const RESULT_MIN_DISPLAY_MS: f64 = 900.0;

/// Floating "+500 BONK!" text spawned from `SiegeEvent::ScorePopup`.
struct ScorePopupFx {
    pos: Vec2,
    text: String,
    ttl: f32,
}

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

struct HudRefs {
    pins: Option<HtmlElement>,
    status: Option<HtmlElement>,
    bubbles: Option<HtmlElement>,
    fort_btn: Option<HtmlElement>,
    ammo_btn: Option<HtmlElement>,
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
    crack_mesh: GpuMesh,
    snowball_mesh: GpuMesh,
    bomb_mesh: GpuMesh,
    elf_meshes: [GpuMesh; 5],
    helmet_mesh: GpuMesh,
    dizzy_star_mesh: GpuMesh,
    blast_ring_mesh: GpuMesh,
    guides: GpuGuides,
    snow_mesh: GpuMesh,
    debris_mesh: GpuMesh,

    // Game state
    sim: SiegeSim,
    aim: DirectAim,
    campaign: Campaign,
    chatter: SiegeChatterDirector,
    timestep: FixedTimestep,
    last_tap_ms: f64,
    last_time_ms: Option<f64>,
    /// When the current Victory / OutOfAmmo banner appeared (for the minimum display time).
    result_since_ms: Option<f64>,
    popups: Vec<ScorePopupFx>,

    // Cinematic camera & particles
    cam_pos: Vec3,
    cam_target: Vec3,
    cam_fov_deg: f32,
    cam_shake: f32,
    action_focus: Vec2,
    flight_elapsed: f32,
    intro_sweep_timer: f32,
    slowmo_timer: f32,
    slowmo_cooldown: f32,
    snow: Vec<SnowParticle>,
    debris: Vec<DebrisParticle>,
    flying_helmets: Vec<FlyingHelmet>,
    blast_rings: Vec<BlastRing>,
    fx_rng: Rng,

    // Cached HUD strings
    last_hud_pins: String,
    last_hud_status: String,
    last_status_visible: Option<bool>,
    last_bubbles_html: String,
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

        // Permanently hide the floating timing meter: angle & power are communicated purely via the 3D trajectory line!
        if let Some(meter) = get_el("hud-meter") {
            meter.set_hidden(true);
        }
        // Enable the 3D-projected elf speech bubble layer (à la Elf Bowling!)
        let bubbles = get_el("hud-bubbles");
        if let Some(el) = &bubbles {
            el.set_hidden(false);
            el.set_inner_html("");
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
                        let _ = btn.set_attribute("title", "Next ammo (Q, or 1-4)");
                        let _ = parent.append_child(&btn);
                        ammo_btn = btn.dyn_into::<HtmlElement>().ok();
                    }
                }
            }
        }

        let hud = HudRefs {
            pins: get_el("hud-pins"),
            status: get_el("hud-status"),
            bubbles,
            fort_btn: get_el("btn-alley"),
            ammo_btn,
            mute_btn: get_el("btn-mute"),
        };

        let renderer = Renderer::from_canvas(&canvas)?;
        let world_mesh = renderer.upload_mesh(&scene::build_siege_world())?;
        let fort_pad_mesh = renderer.upload_mesh(&scene::build_fort_pad_unit())?;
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
        let dizzy_star_mesh = renderer.upload_mesh(&scene::build_dizzy_star())?;
        let blast_ring_mesh = renderer.upload_mesh(&scene::build_blast_ring())?;

        let g = scene::build_siege_guides();
        let guides = GpuGuides {
            dash_outer: renderer.upload_mesh(&g.dash_outer)?,
            dash_inner: renderer.upload_mesh(&g.dash_inner)?,
            tip_outer: renderer.upload_mesh(&g.tip_outer)?,
            tip_inner: renderer.upload_mesh(&g.tip_inner)?,
            ghost_dot: renderer.upload_mesh(&g.ghost_dot)?,
        };
        let snow_mesh = renderer.upload_mesh(&scene::build_snowflake())?;
        let debris_mesh = renderer.upload_mesh(&scene::build_debris_chunk())?;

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

        let campaign = load_campaign(&window);
        let sim = SiegeSim::new(2026);
        let aim = DirectAim::new();
        let fort_cx = sim.fort_center_x();
        let (aim_pos, aim_target) = Self::aiming_camera_for(&sim);

        let state = Self {
            window,
            canvas,
            hud,
            renderer,
            audio: SynthAudio::new(),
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
            crack_mesh,
            snowball_mesh,
            bomb_mesh,
            elf_meshes,
            helmet_mesh,
            dizzy_star_mesh,
            blast_ring_mesh,
            guides,
            snow_mesh,
            debris_mesh,
            sim,
            aim,
            campaign,
            chatter: SiegeChatterDirector::new(2026_1225),
            timestep: FixedTimestep::new(crate::sim::STEP_DT),
            last_tap_ms: -1000.0,
            last_time_ms: None,
            result_since_ms: None,
            popups: Vec::new(),
            cam_pos: aim_pos,
            cam_target: aim_target,
            cam_fov_deg: 46.0,
            cam_shake: 0.0,
            action_focus: Vec2::new(fort_cx, 2.8),
            flight_elapsed: 0.0,
            intro_sweep_timer: 0.95,
            slowmo_timer: 0.0,
            slowmo_cooldown: 0.0,
            snow,
            debris: Vec::with_capacity(240),
            flying_helmets: Vec::with_capacity(6),
            blast_rings: Vec::with_capacity(8),
            fx_rng: Rng::new(2026_999),
            last_hud_pins: String::new(),
            last_hud_status: String::new(),
            last_status_visible: None,
            last_bubbles_html: String::new(),
            last_ammo_label: String::new(),
            last_ammo_class: String::new(),
        };
        state.sync_fort_button();
        Ok(state)
    }

    fn aiming_camera_for(sim: &SiegeSim) -> (Vec3, Vec3) {
        let left_x = CATAPULT_PIVOT.x - 1.4;
        let right_x = sim.fort_max_x + 1.4;
        let span = (right_x - left_x).max(16.0);
        let mid_x = 0.5 * (left_x + right_x);
        let cam_z = (span * 0.62 + 6.0).clamp(18.6, 29.8);
        let cam_y = (4.6 + sim.fort_max_y * 0.25).clamp(5.2, 7.6);
        let look_y = (2.2 + sim.fort_max_y * 0.22).clamp(2.8, 4.6);
        (
            Vec3::new(mid_x - span * 0.035, cam_y, cam_z),
            Vec3::new(mid_x + 0.4, look_y, 0.0),
        )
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

    fn select_fort(&mut self, fort: FortId) {
        // Locked forts cannot be selected (fort n+1 unlocks when fort n is cleared).
        if !self.campaign.is_unlocked(fort) {
            return;
        }
        self.sim.load_fort(fort);
        self.aim.cancel_drag();
        self.aim.set_ammo(AmmoKind::Snowball);
        self.aim.sync_ammo(&self.sim.ammo_left);
        self.result_since_ms = None;
        self.popups.clear();
        self.chatter.clear();
        self.debris.clear();
        self.flying_helmets.clear();
        self.blast_rings.clear();
        self.cam_shake = 0.0;
        self.slowmo_timer = 0.0;
        self.slowmo_cooldown = 0.0;
        self.flight_elapsed = 0.0;
        self.action_focus = Vec2::new(self.sim.fort_center_x(), (self.sim.fort_max_y * 0.45).max(2.4));
        // Brief heroic establishing pan from the new fort back to the battlefield overview!
        self.intro_sweep_timer = 1.05;
        self.cam_pos = Vec3::new(
            self.sim.fort_center_x() - 2.6,
            (self.sim.fort_max_y * 0.55 + 2.4).clamp(4.4, 7.4),
            14.2,
        );
        self.cam_target = Vec3::new(
            self.sim.fort_center_x(),
            (self.sim.fort_max_y * 0.42).clamp(2.2, 4.6),
            0.0,
        );
        self.sync_fort_button();
    }

    /// Fort button: step through the unlocked forts (wrapping back to the first).
    fn cycle_fort(&mut self) {
        let next = self
            .campaign
            .next_unlocked(self.sim.fort)
            .unwrap_or(FortId::ALL[0]);
        self.select_fort(next);
    }

    fn prev_fort(&mut self) {
        if let Some(prev) = self.sim.fort.prev() {
            self.select_fort(prev);
        }
    }

    fn next_fort(&mut self) {
        if let Some(next) = self.campaign.next_unlocked(self.sim.fort) {
            self.select_fort(next);
        }
    }

    fn reset_fort(&mut self) {
        self.select_fort(self.sim.fort);
    }

    fn after_ammo_change(&mut self, changed_to: AmmoKind) {
        self.audio.play_meter_lock(0);
        if changed_to == AmmoKind::OrnamentBomb {
            let info = self.elf_chatter_snapshot();
            if let Some(elf_id) = self.chatter.trigger_bomb_selected(&info) {
                self.audio.play_elf_panic(voice_pitch_for(elf_id));
            }
        }
    }

    /// Q / ammo button: cycle to the next ammo kind that still has shots.
    fn cycle_ammo(&mut self) {
        if self.sim.phase == SiegePhase::Aiming {
            let before = self.aim.ammo();
            let now = self.aim.cycle_ammo(&self.sim.ammo_left);
            if now != before {
                self.after_ammo_change(now);
            }
        }
    }

    /// 1-4: pick an ammo kind directly (ignored if that slot is empty).
    fn select_ammo(&mut self, kind: AmmoKind) {
        if self.sim.phase == SiegePhase::Aiming
            && kind != self.aim.ammo()
            && self.aim.select_ammo(kind, &self.sim.ammo_left)
        {
            self.after_ammo_change(kind);
        }
    }

    fn try_fire(&mut self, cmd: LaunchCommand) {
        if self.sim.fire(cmd) {
            self.flight_elapsed = 0.0;
            self.slowmo_timer = 0.0;
            self.action_focus = Vec2::new(self.sim.fort_center_x(), 2.8);
            self.chatter.reset_for_new_shot();
        }
    }

    fn use_ability(&mut self) {
        if self.sim.trigger_ability() {
            self.audio.play_meter_lock(2);
        }
    }

    /// Tap / Space on an end-of-level banner (after its minimum display time).
    fn advance_from_result(&mut self, now_ms: f64) {
        let shown_long_enough = self
            .result_since_ms
            .is_some_and(|t| now_ms - t >= RESULT_MIN_DISPLAY_MS);
        if !shown_long_enough {
            return;
        }
        match self.sim.phase {
            SiegePhase::Victory => {
                // Next unlocked fort; after the last fort there is no wrap-around: replay it.
                match self.campaign.next_unlocked(self.sim.fort) {
                    Some(next) => self.select_fort(next),
                    None => self.reset_fort(),
                }
                self.audio.play_meter_lock(0);
            }
            SiegePhase::OutOfAmmo => {
                self.reset_fort();
                self.audio.play_meter_lock(0);
            }
            _ => {}
        }
    }

    fn sync_fort_button(&self) {
        if let Some(btn) = &self.hud.fort_btn {
            let num = (self.sim.fort as usize) + 1;
            let total = FortId::ALL.len();
            let stars = self.campaign.best_stars(self.sim.fort);
            let star_str: String = (0..3).map(|i| if i < stars { '★' } else { '☆' }).collect();
            btn.set_text_content(Some(&format!(
                "{num}/{total} {} {star_str} ▸",
                self.sim.fort.name()
            )));
            let _ = btn.set_attribute(
                "title",
                &format!(
                    "{} — Click or press [ / ] to switch between unlocked forts",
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

    fn full_pull_px(&self) -> f32 {
        let w = self.canvas.client_width().max(1) as f32;
        let h = self.canvas.client_height().max(1) as f32;
        (w.min(h) * 0.32).clamp(90.0, 320.0)
    }

    fn on_pointer_down(&mut self, ev: &PointerEvent, now_ms: f64) {
        // Only the primary pointer aims; extra fingers are ignored.
        if !ev.is_primary() {
            return;
        }
        if ev.button() == 2 {
            self.aim.cancel_drag();
            return;
        }
        self.audio.unlock();
        self.intro_sweep_timer = 0.0;
        match self.sim.phase {
            SiegePhase::Aiming => {
                let pos = Vec2::new(ev.client_x() as f32, ev.client_y() as f32);
                let full = self.full_pull_px();
                self.aim.begin_drag(pos, full);
                let _ = self.canvas.set_pointer_capture(ev.pointer_id());
            }
            SiegePhase::InFlight => {
                if now_ms - self.last_tap_ms >= 85.0 {
                    self.use_ability();
                }
            }
            SiegePhase::Settling => {}
            SiegePhase::Victory | SiegePhase::OutOfAmmo => self.advance_from_result(now_ms),
        }
        self.last_tap_ms = now_ms;
    }

    fn on_pointer_move(&mut self, ev: &PointerEvent) {
        if ev.is_primary() && self.aim.is_dragging() {
            self.aim
                .drag_to(Vec2::new(ev.client_x() as f32, ev.client_y() as f32));
        }
    }

    fn on_pointer_up(&mut self, ev: &PointerEvent) {
        if !ev.is_primary() || !self.aim.is_dragging() {
            return;
        }
        self.aim
            .drag_to(Vec2::new(ev.client_x() as f32, ev.client_y() as f32));
        if self.sim.phase != SiegePhase::Aiming {
            self.aim.cancel_drag();
            return;
        }
        if let AimRelease::Fire(cmd) = self.aim.end_drag() {
            self.try_fire(cmd);
        }
    }

    fn on_pointer_cancel(&mut self) {
        self.aim.cancel_drag();
    }

    fn on_key_down(&mut self, ev: &KeyboardEvent, now_ms: f64) {
        // Never hijack browser / OS shortcuts.
        if ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        let key = ev.key();
        let coarse = ev.shift_key();
        let aiming = self.sim.phase == SiegePhase::Aiming;
        // Arrow keys auto-repeat for smooth fine adjustment; everything else is edge-triggered.
        match key.as_str() {
            "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" => {
                ev.prevent_default();
                if aiming {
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
                ev.prevent_default();
                self.audio.unlock();
                self.intro_sweep_timer = 0.0;
                match self.sim.phase {
                    SiegePhase::Aiming => {
                        self.aim.cancel_drag();
                        let cmd = self.aim.command();
                        self.try_fire(cmd);
                    }
                    SiegePhase::InFlight => self.use_ability(),
                    SiegePhase::Settling => {}
                    SiegePhase::Victory | SiegePhase::OutOfAmmo => self.advance_from_result(now_ms),
                }
            }
            "Escape" => self.aim.cancel_drag(),
            "q" | "Q" => self.cycle_ammo(),
            "1" => self.select_ammo(AmmoKind::Snowball),
            "2" => self.select_ammo(AmmoKind::Splitter),
            "3" => self.select_ammo(AmmoKind::OrnamentBomb),
            "4" => self.select_ammo(AmmoKind::Icicle),
            "[" | "," => self.prev_fort(),
            "]" | "." => self.next_fort(),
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

    fn trigger_impact_slowmo(&mut self, duration: f32) {
        if self.slowmo_cooldown <= 0.0 {
            self.slowmo_timer = self.slowmo_timer.max(duration);
            self.slowmo_cooldown = 0.85;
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
            BlockMaterial::Bedrock => &[[0.80, 0.86, 0.96], [0.52, 0.58, 0.72]],
        }
    }

    /// Placeholder visuals per ammo kind: (mesh, tint, non-uniform scale, emissive).
    fn ammo_visual(&self, ammo: AmmoKind, fragment: bool, t: f32) -> (&GpuMesh, [f32; 3], Vec3, f32) {
        match ammo {
            AmmoKind::Snowball => (&self.snowball_mesh, [1.0, 1.0, 1.0], Vec3::ONE, 0.05),
            AmmoKind::Splitter => {
                let s = if fragment { 0.58 } else { 0.86 };
                (&self.snowball_mesh, [0.62, 1.0, 0.72], Vec3::splat(s), 0.16)
            }
            AmmoKind::OrnamentBomb => (
                &self.bomb_mesh,
                [1.0, 1.0, 1.0],
                Vec3::ONE,
                0.28 + 0.10 * (t * 14.0).sin().abs(),
            ),
            AmmoKind::Icicle => (
                &self.snowball_mesh,
                [0.55, 0.86, 1.25],
                Vec3::new(1.45, 0.42, 0.42),
                0.22,
            ),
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

    fn frame(&mut self, now_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);

        let prev_phase = self.sim.phase;

        if self.intro_sweep_timer > 0.0 {
            self.intro_sweep_timer = (self.intro_sweep_timer - raw_dt).max(0.0);
        }
        if self.slowmo_cooldown > 0.0 {
            self.slowmo_cooldown = (self.slowmo_cooldown - raw_dt).max(0.0);
        }
        let sim_dt = if self.slowmo_timer > 0.0 {
            self.slowmo_timer = (self.slowmo_timer - raw_dt).max(0.0);
            raw_dt * 0.38
        } else {
            raw_dt
        };

        if self.sim.phase == SiegePhase::Aiming {
            self.aim.sync_ammo(&self.sim.ammo_left);
        } else if matches!(self.sim.phase, SiegePhase::InFlight | SiegePhase::Settling) {
            self.flight_elapsed += raw_dt;
        }

        let sim = &mut self.sim;
        self.timestep.advance(sim_dt, |dt| sim.step(dt));

        // Tick elf chatter director & emit situational Elf-Bowling-style dialogue!
        self.chatter.tick(raw_dt);
        let chatter_info = self.elf_chatter_snapshot();
        match self.sim.phase {
            SiegePhase::Aiming => {
                let wind = self.sim.current_wind_x();
                let dist = self.sim.fort_distance();
                let bomb_armed = self.aim.ammo() == AmmoKind::OrnamentBomb;
                self.chatter
                    .maybe_idle_quip(&chatter_info, wind, dist, bomb_armed);
            }
            SiegePhase::InFlight => {
                if let Some(proj) = self.sim.primary_projectile() {
                    if proj.active
                        && !proj.impacted
                        && proj.pos.x > self.sim.fort_min_x - 8.5
                        && proj.pos.x < self.sim.fort_max_x + 2.0
                    {
                        let is_bomb = proj.ammo == AmmoKind::OrnamentBomb;
                        if let Some(elf_id) =
                            self.chatter.trigger_panic(&chatter_info, is_bomb, proj.pos.x)
                        {
                            self.audio.play_elf_panic(voice_pitch_for(elf_id));
                        }
                    }
                }
            }
            _ => {}
        }

        if matches!(self.sim.phase, SiegePhase::Victory | SiegePhase::OutOfAmmo) {
            if self.result_since_ms.is_none() {
                self.result_since_ms = Some(now_ms);
            }
            self.aim.cancel_drag();
        } else {
            self.result_since_ms = None;
        }
        let _ = prev_phase;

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

        // Process simulation events into SFX, debris, flying helmets, dialogue, shockwave rings & impact slow-mo!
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
                        BlockMaterial::Marshmallow => {
                            self.audio.play_bumper_boing(intensity);
                            if intensity > 0.35 {
                                let info = self.elf_chatter_snapshot();
                                if let Some(elf_id) = self.chatter.trigger_marshmallow_boing(&info) {
                                    self.audio.play_elf_giggle(voice_pitch_for(elf_id));
                                }
                            }
                        }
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
                SiegeEvent::Explosion { pos, radius, .. } => {
                    self.audio.play_explosion();
                    self.trigger_impact_slowmo(0.24);
                    self.blast_rings.push(BlastRing {
                        pos,
                        max_radius: radius * 0.92,
                        ttl: 0.38,
                        max_ttl: 0.38,
                    });
                    self.spawn_debris(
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
                    self.spawn_debris(
                        pos + Vec2::new(0.0, 0.15),
                        10,
                        &[[0.98, 0.80, 0.22], [0.90, 0.18, 0.24], [1.0, 0.98, 0.92]],
                        1.1,
                    );
                }
                SiegeEvent::ElfWobbled { elf_id, .. } => {
                    if let Some(elf) = self.sim.elves.get(elf_id) {
                        if self.chatter.trigger_wobble_shout(elf_id, elf.name) {
                            self.audio.play_elf_panic(voice_pitch_for(elf_id));
                        }
                    }
                }
                SiegeEvent::ElfKnocked { elf_id, pos, .. } => {
                    let pitch = voice_pitch_for(elf_id);
                    self.audio.play_pin_hit(0.88, pitch, true);
                    self.trigger_impact_slowmo(0.18);
                    if let Some(elf) = self.sim.elves.get(elf_id) {
                        self.chatter.trigger_hit_yelp(elf_id, elf.name);
                    }
                    self.spawn_debris(
                        pos,
                        14,
                        &[[1.0, 0.84, 0.22], [0.22, 0.94, 0.56], [1.0, 0.98, 0.96]],
                        1.05,
                    );
                }
                SiegeEvent::AbilityTriggered { pos, .. } => {
                    self.spawn_debris(pos, 8, &[[0.92, 0.98, 1.0], [0.60, 0.88, 1.0]], 0.9);
                }
                SiegeEvent::ScorePopup { pos, pts, tag } => {
                    if self.popups.len() >= 8 {
                        self.popups.remove(0);
                    }
                    self.popups.push(ScorePopupFx {
                        pos,
                        text: format!("+{pts} {tag}"),
                        ttl: 1.6,
                    });
                }
                SiegeEvent::WindChanged { .. } => {}
                SiegeEvent::ShotResolved { summary } => {
                    // A shot that knocked nobody out earns a taunt from the survivors.
                    if summary.kos == 0 && self.sim.phase == SiegePhase::Aiming {
                        let info = self.elf_chatter_snapshot();
                        if let Some(elf_id) = self.chatter.trigger_miss_taunt(&info, false) {
                            self.audio.play_elf_giggle(voice_pitch_for(elf_id));
                        }
                    }
                }
                SiegeEvent::Victory { result } => {
                    self.audio.play_fanfare(FanfareKind::Strike);
                    self.campaign.record(self.sim.fort, result.score, result.stars);
                    save_campaign(&self.window, &self.campaign);
                    self.sync_fort_button();
                    self.spawn_debris(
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
                SiegeEvent::OutOfAmmo { .. } => {
                    self.audio.play_fanfare(FanfareKind::Gutter);
                    let info = self.elf_chatter_snapshot();
                    if let Some(elf_id) = self.chatter.trigger_miss_taunt(&info, true) {
                        self.audio.play_elf_giggle(voice_pitch_for(elf_id));
                    } else {
                        self.audio.play_elf_giggle(0.25);
                    }
                }
            }
        }

        // Wind-driven snowfall, debris, and flying 3D captain helmets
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
            p.ttl -= sim_dt;
            p.vel.y -= p.gravity * sim_dt;
            p.pos += p.vel * sim_dt;
            if p.pos.y < 0.08 {
                p.pos.y = 0.08;
                p.vel.y = -p.vel.y * 0.35;
                p.vel.x *= 0.72;
                p.vel.z *= 0.72;
            }
        }
        self.debris.retain(|p| p.ttl > 0.0);

        for h in &mut self.flying_helmets {
            h.ttl -= sim_dt;
            h.vel.y -= 12.4 * sim_dt;
            h.pos += h.vel * sim_dt;
            h.rot_z += h.ang_vel * sim_dt;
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
            p.ttl -= raw_dt;
            p.pos.y += raw_dt * 0.9;
        }
        self.popups.retain(|p| p.ttl > 0.0);

        for r in &mut self.blast_rings {
            r.ttl -= sim_dt;
        }
        self.blast_rings.retain(|r| r.ttl > 0.0);
        self.cam_shake = (self.cam_shake - raw_dt * 1.15).max(0.0);

        // Smoothly update weighted active destruction focus
        let live_focus = self.compute_action_focus();
        let focus_lerp = (1.0 - (-5.2 * raw_dt).exp()).clamp(0.0, 1.0);
        self.action_focus = self.action_focus.lerp(live_focus, focus_lerp);

        // Cinematic multi-beat camera director!
        let (desired_pos, desired_target, desired_fov) = self.compute_cinematic_camera(t);
        let cam_speed = match self.sim.phase {
            SiegePhase::InFlight => 6.4,
            SiegePhase::Settling => 4.4,
            SiegePhase::Aiming if self.intro_sweep_timer > 0.0 => 3.2,
            _ => 4.2,
        };
        let cam_lerp = (1.0 - (-cam_speed * raw_dt).exp()).clamp(0.0, 1.0);
        self.cam_pos = self.cam_pos.lerp(desired_pos, cam_lerp);
        self.cam_target = self.cam_target.lerp(desired_target, cam_lerp);
        self.cam_fov_deg += (desired_fov - self.cam_fov_deg) * cam_lerp;

        self.sync_hud();
        let view_proj = self.render();
        self.sync_speech_bubbles(view_proj);
    }

    fn compute_cinematic_camera(&self, t: f32) -> (Vec3, Vec3, f32) {
        let fort_cx = self.sim.fort_center_x();
        let fort_w = (self.sim.fort_max_x - self.sim.fort_min_x).max(6.0);
        let fort_h = self.sim.fort_max_y.max(4.5);

        match self.sim.phase {
            SiegePhase::Aiming => {
                if self.intro_sweep_timer > 0.48 {
                    // Brief heroic close-up establishing the new fort before pulling back to aim!
                    (
                        Vec3::new(fort_cx - 2.2, (fort_h * 0.55 + 2.0).clamp(4.2, 7.2), 14.4),
                        Vec3::new(fort_cx, (fort_h * 0.42).clamp(2.2, 4.4), 0.0),
                        44.0,
                    )
                } else {
                    let (pos, target) = Self::aiming_camera_for(&self.sim);
                    // Subtle living handheld breathing sway
                    let breathe = Vec3::new((t * 0.42).sin() * 0.14, (t * 0.65).cos() * 0.08, 0.0);
                    (pos + breathe, target, 46.0)
                }
            }
            SiegePhase::InFlight => {
                if let Some(proj) = self.sim.primary_projectile() {
                    if proj.impacted {
                        // Dramatic 3/4 impact close-up tracking active mayhem!
                        let f = self.action_focus;
                        let z = (11.2 + fort_w * 0.24).clamp(11.8, 15.6);
                        (
                            Vec3::new(f.x - 3.4, (f.y * 0.48 + 3.2).clamp(3.6, 7.0), z),
                            Vec3::new(f.x + 0.7, f.y.clamp(1.6, 5.2), 0.0),
                            43.0,
                        )
                    } else if self.flight_elapsed < 0.34 {
                        // Beat 1: Low-angle heroic launch push beside the catapult!
                        let lead = proj.pos + proj.vel * 0.20;
                        (
                            Vec3::new(CATAPULT_PIVOT.x - 1.5, 3.1 + proj.pos.y * 0.14, 12.2),
                            Vec3::new(lead.x + 2.4, (lead.y * 0.72 + 1.2).clamp(2.4, 8.0), 0.0),
                            49.0,
                        )
                    } else if proj.pos.x < self.sim.fort_min_x - 6.2 {
                        // Beat 2: Sweeping 3/4 oblique chase camera riding alongside the snowball arc!
                        let spd = proj.vel.length();
                        let lead_x = proj.pos.x + proj.vel.x * 0.24 + 2.6;
                        let lead_y = (proj.pos.y * 0.72 + 1.5).clamp(2.2, 9.8);
                        let chase_z = (11.4 + proj.pos.y * 0.34).clamp(11.4, 15.8);
                        let fov = (46.0 + ((spd - 12.0) * 0.32).clamp(0.0, 5.5)).min(52.0);
                        (
                            Vec3::new(
                                proj.pos.x - 5.2,
                                (2.8 + proj.pos.y * 0.52).clamp(3.2, 11.2),
                                chase_z,
                            ),
                            Vec3::new(lead_x.min(fort_cx), lead_y, 0.0),
                            fov,
                        )
                    } else {
                        // Beat 3: Terminal approach! Swing smoothly into an angled 3/4 fortress impact shot!
                        let blend_x = proj.pos.x.clamp(self.sim.fort_min_x - 5.5, fort_cx + 1.0);
                        let focus_x = blend_x * 0.52 + fort_cx * 0.48;
                        let z = (11.8 + fort_w * 0.26).clamp(12.4, 16.4);
                        (
                            Vec3::new(focus_x - 4.0, (3.6 + proj.pos.y * 0.28).clamp(3.8, 7.6), z),
                            Vec3::new(
                                focus_x + 1.2,
                                (proj.pos.y * 0.42 + fort_h * 0.24).clamp(2.2, 6.2),
                                0.0,
                            ),
                            44.5,
                        )
                    }
                } else {
                    let f = self.action_focus;
                    let z = (11.8 + fort_w * 0.26).clamp(12.2, 16.0);
                    (
                        Vec3::new(f.x - 3.2, (f.y * 0.45 + 3.4).clamp(3.6, 6.8), z),
                        Vec3::new(f.x + 0.6, f.y.clamp(1.8, 5.0), 0.0),
                        43.5,
                    )
                }
            }
            SiegePhase::Settling => {
                // Dramatic 3/4 crane shot hovering over the collapsing rubble & tumbling elves!
                let f = self.action_focus;
                let z = (12.0 + fort_w * 0.28).clamp(12.4, 16.6);
                (
                    Vec3::new(
                        f.x - 3.0 + 0.9 * (t * 0.55).sin(),
                        (f.y * 0.42 + 3.6).clamp(3.8, 7.2),
                        z,
                    ),
                    Vec3::new(f.x + 0.5, f.y.clamp(1.6, 5.0), 0.0),
                    43.5,
                )
            }
            SiegePhase::Victory => {
                // Heroic victory crane sweep around the conquered fort!
                let z = (12.8 + fort_w * 0.30).clamp(13.2, 17.4);
                (
                    Vec3::new(
                        fort_cx + 2.4 * (t * 0.45).sin(),
                        (fort_h * 0.48 + 3.2).clamp(4.5, 7.4),
                        z,
                    ),
                    Vec3::new(fort_cx, (fort_h * 0.35).clamp(2.0, 4.2), 0.0),
                    44.0,
                )
            }
            SiegePhase::OutOfAmmo => {
                // Close-up on the mocking surviving garrison!
                let z = (12.4 + fort_w * 0.28).clamp(12.6, 16.8);
                (
                    Vec3::new(fort_cx - 2.0 + 0.8 * (t * 0.5).sin(), 4.8, z),
                    Vec3::new(fort_cx, (fort_h * 0.38).clamp(2.2, 4.2), 0.0),
                    44.5,
                )
            }
        }
    }

    fn sync_hud(&mut self) {
        // 1. Compact clickable Ammo pill: selected kind and how many are left
        let sel = self.aim.ammo();
        let sel_spec = sel.spec();
        let sel_count = self.sim.ammo_count(sel);
        let ammo_label = format!("{} ×{sel_count} [Q]", sel_spec.name);
        let ammo_cls = match (sel, sel_count) {
            (_, 0) => "pill-btn pill-ammo-empty".to_string(),
            (AmmoKind::OrnamentBomb, _) => "pill-btn pill-ammo-bomb".to_string(),
            _ => "pill-btn".to_string(),
        };
        if ammo_label != self.last_ammo_label {
            if let Some(btn) = &self.hud.ammo_btn {
                btn.set_text_content(Some(&ammo_label));
                let _ = btn.set_attribute(
                    "title",
                    &format!("{} — tap in flight: {}", sel_spec.role, sel_spec.ability_name),
                );
            }
            self.last_ammo_label = ammo_label;
        }
        if ammo_cls != self.last_ammo_class {
            if let Some(btn) = &self.hud.ammo_btn {
                btn.set_class_name(&ammo_cls);
            }
            self.last_ammo_class = ammo_cls;
        }

        // 2. Slim single-line top stat strip: elves, full loadout, latched wind, score
        let wind = self.sim.current_wind_x();
        let wind_str = if wind.abs() < 0.12 {
            "Calm".to_string()
        } else if wind > 0.0 {
            format!("Wind → {:.1}", wind)
        } else {
            format!("Wind ← {:.1}", -wind)
        };
        let loadout: Vec<String> = AmmoKind::ALL
            .iter()
            .enumerate()
            .filter(|(_, k)| self.sim.fort.def().loadout.count(**k) > 0)
            .map(|(i, k)| format!("{}:{}×{}", i + 1, k.spec().short_name, self.sim.ammo_count(*k)))
            .collect();
        let best_suffix = self
            .campaign
            .best_score(self.sim.fort)
            .map(|b| format!(" (best {b})"))
            .unwrap_or_default();
        let pins_text = format!(
            "Elves {}/{} • {} • {} • {}{}",
            self.sim.remaining_elves(),
            self.sim.elves.len(),
            loadout.join(" "),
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

        // 3. Bottom banner: aim readout, in-flight ability prompt, and the level result.
        let (status_visible, status_text) = match self.sim.phase {
            SiegePhase::Aiming => {
                let hint = if self.sim.shots_fired == 0 && !self.aim.is_dragging() {
                    format!(" — {}", self.sim.fort.def().intro)
                } else if self.aim.is_dragging() && !self.aim.drag_armed() {
                    " — release to cancel".to_string()
                } else {
                    String::new()
                };
                (
                    true,
                    format!(
                        "{:.1}° • {:.0}% power{hint}",
                        self.aim.angle_deg(),
                        self.aim.power() * 100.0
                    ),
                )
            }
            SiegePhase::InFlight if self.sim.ability_ready() => {
                let name = self
                    .sim
                    .primary_projectile()
                    .map(|p| p.spec().ability_name)
                    .unwrap_or("");
                (true, format!("TAP / SPACE: {name}"))
            }
            SiegePhase::Victory => {
                let r = self.sim.result;
                let stars = r.map(|r| r.stars).unwrap_or(1);
                let star_str: String = (0..3).map(|i| if i < stars { '★' } else { '☆' }).collect();
                let detail = r
                    .map(|r| {
                        let challenge = r
                            .challenge
                            .map(|c| {
                                format!(
                                    " • {} {}",
                                    c.describe(),
                                    if r.challenge_met { "✓" } else { "✗" }
                                )
                            })
                            .unwrap_or_default();
                        format!(
                            "{} shots (par {}){challenge}",
                            r.shots_used, r.par_shots
                        )
                    })
                    .unwrap_or_default();
                let next = if self.campaign.next_unlocked(self.sim.fort).is_some() {
                    "Tap/Space for next fort"
                } else {
                    "Campaign complete! Tap/Space to replay"
                };
                (
                    true,
                    format!(
                        "FORT CLEARED {star_str} • {} pts • {detail} — {next}",
                        self.sim.score
                    ),
                )
            }
            SiegePhase::OutOfAmmo => (
                true,
                format!(
                    "OUT OF AMMO • {} elf(s) left — Tap/Space to retry",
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

    fn sync_speech_bubbles(&mut self, view_proj: Mat4) {
        let Some(layer) = &self.hud.bubbles else {
            return;
        };
        let bubbles = self.chatter.bubbles();
        if bubbles.is_empty() && self.popups.is_empty() {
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
            let head2 = elf.head_world_pos();
            let head_world = Vec3::new(head2.x, head2.y + 0.34, 0.0);
            let clip = view_proj * Vec4::new(head_world.x, head_world.y, head_world.z, 1.0);
            if clip.w <= 0.1 {
                continue;
            }
            let ndc = clip.truncate() / clip.w;
            let px = ((ndc.x * 0.5 + 0.5) * vw).clamp(145.0, (vw - 145.0).max(145.0));
            let py = (((1.0 - (ndc.y * 0.5 + 0.5)) * vh) - 10.0 - (slot_idx as f32) * 36.0)
                .clamp(68.0, (vh - 76.0).max(68.0));

            let tone_cls = match b.tone {
                BubbleTone::Quip => "tone-quip",
                BubbleTone::Panic => "tone-panic",
                BubbleTone::Hit => "tone-hit",
                BubbleTone::Taunt => "tone-taunt",
                BubbleTone::Captain => "tone-captain",
            };
            html.push_str(&format!(
                r#"<div class="elf-bubble {tone_cls}" style="left:{px:.1}px;top:{py:.1}px;"><span class="elf-bubble-name">{}:</span>{}</div>"#,
                b.speaker, b.text
            ));
        }

        // Minimal score popups (KOs, combos, keg chains) reusing the bubble layer.
        for p in &self.popups {
            let clip = view_proj * Vec4::new(p.pos.x, p.pos.y, 0.0, 1.0);
            if clip.w <= 0.1 {
                continue;
            }
            let ndc = clip.truncate() / clip.w;
            let px = ((ndc.x * 0.5 + 0.5) * vw).clamp(60.0, (vw - 60.0).max(60.0));
            let py = ((1.0 - (ndc.y * 0.5 + 0.5)) * vh).clamp(60.0, (vh - 60.0).max(60.0));
            let alpha = (p.ttl / 0.5).clamp(0.0, 1.0);
            html.push_str(&format!(
                r#"<div class="elf-bubble tone-hit" style="left:{px:.0}px;top:{py:.0}px;opacity:{alpha:.2};font-weight:800;">{}</div>"#,
                p.text
            ));
        }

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
        let proj = glam::camera::rh::proj::opengl::perspective(
            self.cam_fov_deg.to_radians(),
            aspect,
            0.1,
            135.0,
        );
        let view = glam::camera::rh::view::look_at_mat4(cam_pos, cam_target, Vec3::Y);
        let view_proj = proj * view;

        let fort_cx = self.sim.fort_center_x();
        let fort_rx = self.sim.fort_max_x;
        let env = LightingEnv {
            clear_color: [0.05, 0.09, 0.20],
            fog_color: [0.07, 0.12, 0.25],
            light_dir: Vec3::new(-0.32, 0.86, 0.42).normalize(),
            key_color: [1.06, 0.96, 0.86],
            sky_color: [0.42, 0.62, 0.92],
            ground_color: [0.18, 0.24, 0.40],
            point_pos: [
                Vec3::new(fort_cx, 5.2, 2.6),
                Vec3::new(CATAPULT_PIVOT.x + 0.3, 3.6, 2.0),
                Vec3::new(0.5 * (CATAPULT_PIVOT.x + fort_cx), 4.6, -2.5),
                Vec3::new(fort_rx + 1.0, 3.8, -2.0),
            ],
            point_col: [
                [1.10, 0.80, 0.44],
                [0.88, 0.64, 0.38],
                [0.32, 0.88, 0.78],
                [0.95, 0.44, 0.34],
            ],
        };

        self.renderer
            .begin_frame_env(target_w as i32, target_h as i32, &env, view_proj, cam_pos);

        // World, dynamic fort cobblestone pad, lights, and shimmering aurora
        self.renderer
            .draw_mesh(&self.world_mesh, Mat4::IDENTITY, [1.0, 1.0, 1.0], 0.24, 0.0);

        let pad_w = (self.sim.fort_max_x - self.sim.fort_min_x) + 2.4;
        let pad_m = Mat4::from_translation(Vec3::new(fort_cx, 0.0, 0.0))
            * Mat4::from_scale(Vec3::new(pad_w, 1.0, 3.4));
        self.renderer
            .draw_mesh(&self.fort_pad_mesh, pad_m, [1.0, 1.0, 1.0], 0.22, 0.0);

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

        // Catapult chassis + tension-animated throwing arm
        let cat_base_m = Mat4::from_translation(Vec3::new(CATAPULT_PIVOT.x, 0.0, 0.0));
        self.renderer.draw_shadow(&self.catapult_base, cat_base_m, 0.0);
        self.renderer
            .draw_mesh(&self.catapult_base, cat_base_m, [1.0, 1.0, 1.0], 0.22, 0.0);

        let arm_angle = if self.sim.catapult_arm_anim > 0.0 {
            let f = self.sim.catapult_arm_anim;
            -1.20 * f + 0.24 * (1.0 - f)
        } else if self.sim.phase == SiegePhase::Aiming {
            // Pulls further back as power rises so catapult tension reads visually!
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
        if self.sim.phase == SiegePhase::Aiming {
            let cup_world = arm_m.transform_point3(Vec3::new(-1.82, 0.48, 0.0));
            let (ammo_mesh, tint, shape, emissive) = self.ammo_visual(self.aim.ammo(), false, t);
            let load_m = Mat4::from_translation(cup_world) * Mat4::from_scale(shape);
            self.renderer.draw_mesh(ammo_mesh, load_m, tint, 0.42, emissive);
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
                // Static terrain: placeholder look (snow-dusted stone) until it gets its own mesh.
                BlockMaterial::Bedrock => (&self.fruitcake_mesh, 0.10, 0.0),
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
            } else if b.material == BlockMaterial::Bedrock {
                [0.62, 0.72, 0.92]
            } else {
                [1.0 - dmg * 0.22, 1.0 - dmg * 0.28, 1.0 - dmg * 0.28]
            };
            self.renderer.draw_shadow(mesh, m, 0.0);
            self.renderer.draw_mesh(mesh, m, tint, spec, emissive);

            if dmg > 0.28 && b.material != BlockMaterial::OrnamentKeg {
                self.renderer
                    .draw_mesh(&self.crack_mesh, m, [1.0, 1.0, 1.0], 0.0, 0.0);
            }
        }

        // Garrison Elves rendered around true Center of Mass (`ELF_COM_Y`) matching 2D capsule physics!
        let incoming_danger = self.sim.phase == SiegePhase::InFlight;
        for elf in &self.sim.elves {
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
            let m = Mat4::from_translation(Vec3::new(elf.pos.x, elf.pos.y + bob, 0.0))
                * Mat4::from_rotation_z(elf.angle + sway)
                * Mat4::from_translation(Vec3::new(0.0, -ELF_COM_Y, 0.0));
            self.renderer.draw_shadow(mesh, m, 0.0);
            self.renderer
                .draw_mesh(mesh, m, [1.0, 1.0, 1.0], 0.16, 0.0);

            if elf.helmet_intact {
                let hm = m * Mat4::from_translation(Vec3::new(0.0, 0.63, 0.0));
                self.renderer
                    .draw_mesh(&self.helmet_mesh, hm, [1.0, 1.0, 1.0], 0.72, 0.12);
            }

            // Orbiting golden dizzy stars above freshly knocked-out elves!
            if elf.knocked && elf.ko_time < 4.0 {
                let h = elf.head_world_pos();
                for s in 0..2 {
                    let ang = t * 5.6 + (s as f32) * std::f32::consts::PI;
                    let star_pos = Vec3::new(
                        h.x + ang.cos() * 0.24,
                        h.y + 0.18 + (ang * 2.0).sin() * 0.04,
                        ang.sin() * 0.20,
                    );
                    let sm = Mat4::from_translation(star_pos) * Mat4::from_rotation_y(ang);
                    self.renderer
                        .draw_mesh(&self.dizzy_star_mesh, sm, [1.0, 0.90, 0.30], 0.4, 0.95);
                }
            }
        }

        // Tumbling 3D Captain Helmets popped off in combat!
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
            let (mesh, tint, shape, emissive) = self.ammo_visual(proj.ammo, proj.is_fragment, t);
            let scale = (proj.radius / proj.base_radius).clamp(0.75, 1.0);
            // Icicles point along their velocity; everything else tumbles.
            let rot = if proj.ammo == AmmoKind::Icicle && proj.vel.length_squared() > 0.5 {
                proj.vel.y.atan2(proj.vel.x)
            } else {
                proj.angle
            };
            let m = Mat4::from_translation(Vec3::new(proj.pos.x, proj.pos.y, 0.0))
                * Mat4::from_rotation_z(rot)
                * Mat4::from_scale(shape * scale);
            self.renderer.draw_shadow(mesh, m, 0.0);
            self.renderer.draw_mesh(mesh, m, tint, 0.45, emissive);
        }

        // Aim guide: wind-aware preview from the sim's own integrator + the real path of the last shot.
        if self.sim.phase == SiegePhase::Aiming {
            // Ghost trail: the path the previous shot actually flew, and where it first landed.
            for pt in self.sim.last_flight_path.iter().skip(2).step_by(3) {
                let dm = Mat4::from_translation(Vec3::new(pt.x, pt.y, -0.08));
                self.renderer.draw_translucent(
                    &self.guides.ghost_dot,
                    dm,
                    [0.72, 0.88, 1.0],
                    0.85,
                    0.42,
                );
            }
            if let (Some(hit), false) = (self.sim.first_impact_pos, self.sim.last_flight_path.is_empty()) {
                let dm = Mat4::from_translation(Vec3::new(hit.x, hit.y, -0.06))
                    * Mat4::from_scale(Vec3::splat(2.2));
                self.renderer.draw_translucent(
                    &self.guides.ghost_dot,
                    dm,
                    [1.0, 0.86, 0.50],
                    0.85,
                    0.55,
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

            if pts.len() >= 2 {
                let seg_total = (pts.len() - 1) as f32;
                let thickness = 0.92 + cmd.power * 0.30;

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
                    self.renderer
                        .draw_mesh(&self.guides.dash_outer, m, [1.0, 1.0, 1.0], 0.05, 0.50);
                    self.renderer
                        .draw_mesh(&self.guides.dash_inner, m, tint, 0.10, 0.96);
                }

                // Crisp leading directional chevron tip at the end of the drawn trajectory line!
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

        view_proj
    }
}

fn load_campaign(window: &Window) -> Campaign {
    let text = window
        .local_storage()
        .ok()
        .flatten()
        .and_then(|storage| storage.get_item(Campaign::STORAGE_KEY).ok().flatten());
    Campaign::decode_or_new(text.as_deref())
}

fn save_campaign(window: &Window, campaign: &Campaign) {
    if let Ok(Some(storage)) = window.local_storage() {
        let _ = storage.set_item(Campaign::STORAGE_KEY, &campaign.encode());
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
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            st.borrow_mut().on_pointer_move(&ev);
        });
        canvas
            .add_event_listener_with_callback("pointermove", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointermove bind failed: {e:?}"))?;
        cb.forget();
    }

    {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            st.borrow_mut().on_pointer_up(&ev);
        });
        canvas
            .add_event_listener_with_callback("pointerup", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointerup bind failed: {e:?}"))?;
        cb.forget();
    }

    {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |_ev: PointerEvent| {
            st.borrow_mut().on_pointer_cancel();
        });
        canvas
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
            st.borrow_mut().cycle_ammo();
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
