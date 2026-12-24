use std::cell::RefCell;
use std::f32::consts::TAU;
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::cargo::{CargoKind, GIFT_STYLES, ShiftMode, altitude_zone};
use crate::scene;
use crate::sim::{
    DropAlignment, GameOverReason, MAX_MISSES, Phase, SLEIGH_BED_Y, SLEIGH_PIVOT_Y, SNOW_Y,
    SimEvent, SleighSim, WindPhase, lean_up,
};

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

struct Popup {
    pos: Vec3,
    html: String,
    class: &'static str,
    ttl: f32,
    max_ttl: f32,
    rise: f32,
}

struct SpeechBubble {
    world_pos: Vec3,
    speaker: &'static str,
    text: String,
    tone: &'static str,
    ttl: f32,
}

struct HudRefs {
    pins: Option<HtmlElement>,
    status: Option<HtmlElement>,
    popups: Option<HtmlElement>,
    results: Option<HtmlElement>,
    mode_btn: Option<HtmlElement>,
    mute_btn: Option<HtmlElement>,
}

const CONFETTI: [[f32; 3]; 5] = [
    [1.0, 0.24, 0.30],
    [1.0, 0.84, 0.22],
    [0.24, 0.94, 0.56],
    [0.42, 0.90, 1.0],
    [1.0, 0.96, 0.86],
];
const SNOW_PUFF: [[f32; 3]; 2] = [[0.96, 0.98, 1.0], [0.78, 0.88, 1.0]];
const CLUTCH_SPARKS: [[f32; 3]; 3] = [
    [0.34, 1.0, 0.78],
    [0.52, 0.92, 1.0],
    [1.0, 0.90, 0.44],
];

struct CargoMeshes {
    gift_boxes: Vec<GpuMesh>,
    long_parcels: Vec<GpuMesh>,
    fruitcake: GpuMesh,
    snowman: GpuMesh,
    pine_tree: GpuMesh,
    gingerbread: GpuMesh,
    ornament: GpuMesh,
}

impl CargoMeshes {
    fn upload(renderer: &Renderer) -> Result<Self, String> {
        let mut gift_boxes = Vec::with_capacity(GIFT_STYLES as usize);
        let mut long_parcels = Vec::with_capacity(GIFT_STYLES as usize);
        for style in 0..GIFT_STYLES {
            gift_boxes.push(renderer.upload_mesh(&scene::build_cargo_mesh(CargoKind::GiftBox, style))?);
            long_parcels.push(renderer.upload_mesh(&scene::build_cargo_mesh(CargoKind::LongParcel, style))?);
        }
        Ok(Self {
            gift_boxes,
            long_parcels,
            fruitcake: renderer.upload_mesh(&scene::build_cargo_mesh(CargoKind::Fruitcake, 0))?,
            snowman: renderer.upload_mesh(&scene::build_cargo_mesh(CargoKind::Snowman, 0))?,
            pine_tree: renderer.upload_mesh(&scene::build_cargo_mesh(CargoKind::PineTree, 0))?,
            gingerbread: renderer.upload_mesh(&scene::build_cargo_mesh(CargoKind::GingerbreadHouse, 0))?,
            ornament: renderer.upload_mesh(&scene::build_cargo_mesh(CargoKind::OrnamentCrate, 0))?,
        })
    }

    fn get(&self, kind: CargoKind, style: u8) -> &GpuMesh {
        let idx = (style as usize) % GIFT_STYLES as usize;
        match kind {
            CargoKind::GiftBox => &self.gift_boxes[idx],
            CargoKind::LongParcel => &self.long_parcels[idx],
            CargoKind::Fruitcake => &self.fruitcake,
            CargoKind::Snowman => &self.snowman,
            CargoKind::PineTree => &self.pine_tree,
            CargoKind::GingerbreadHouse => &self.gingerbread,
            CargoKind::OrnamentCrate => &self.ornament,
        }
    }
}

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    hud: HudRefs,
    renderer: Renderer,
    audio: SynthAudio,

    // GPU Meshes
    world_mesh: GpuMesh,
    world_glow_mesh: GpuMesh,
    clouds_mesh: GpuMesh,
    aurora_mesh: GpuMesh,
    stars_mesh: GpuMesh,
    sleigh_mesh: GpuMesh,
    sleigh_glow_mesh: GpuMesh,
    reindeer_mesh: GpuMesh,
    rudolph_mesh: GpuMesh,
    rudolph_nose_mesh: GpuMesh,
    crane_mast_mesh: GpuMesh,
    crane_jib_mesh: GpuMesh,
    crane_trolley_mesh: GpuMesh,
    rope_mesh: GpuMesh,
    hook_mesh: GpuMesh,
    target_ring_mesh: GpuMesh,
    drop_dot_mesh: GpuMesh,
    wind_ribbon_mesh: GpuMesh,
    spark_mesh: GpuMesh,
    snow_mesh: GpuMesh,
    cargo_meshes: CargoMeshes,

    // Simulation & records
    sim: SleighSim,
    best_scores: [Option<u32>; 3],
    best_heights_dm: [Option<u32>; 3],
    new_best: bool,
    timestep: FixedTimestep,
    last_time_ms: Option<f64>,
    last_tap_ms: f64,
    over_at_ms: f64,
    time: f32,

    // Camera & visual juice
    cam_x: f32,
    cam_y: f32,
    cam_z: f32,
    cam_shake: f32,
    snow: Vec<SnowParticle>,
    sparks: Vec<Spark>,
    popups: Vec<Popup>,
    bubbles: Vec<SpeechBubble>,
    fx_rng: Rng,

    // Cached HUD strings to minimize DOM churn
    last_hud_pins: String,
    last_hud_status: String,
    last_popups_html: String,
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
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
            popups: get_el("hud-bubbles"),
            results: get_el("hud-scoreboard"),
            mode_btn: get_el("btn-alley"),
            mute_btn: get_el("btn-mute"),
        };
        if let Some(reset_btn) = get_el("btn-reset") {
            reset_btn.set_text_content(Some("Restart"));
        }
        if let Some(mode_btn) = &hud.mode_btn {
            let _ = mode_btn.set_attribute("title", "Switch loading shift (or press 1-3)");
        }
        if let Some(results) = &hud.results {
            let _ = results.set_attribute("aria-label", "Overloaded Sleigh results");
        }

        let renderer = Renderer::from_canvas(&canvas)?;
        let cargo_meshes = CargoMeshes::upload(&renderer)?;

        let mut snow_rng = Rng::new(2026_1225);
        let mut snow = Vec::with_capacity(165);
        for _ in 0..165 {
            snow.push(SnowParticle {
                pos: Vec3::new(
                    snow_rng.range_f32(-18.0, 18.0),
                    snow_rng.range_f32(0.2, 22.0),
                    snow_rng.range_f32(-10.0, 7.0),
                ),
                fall_speed: snow_rng.range_f32(1.0, 2.3),
                drift_phase: snow_rng.range_f32(0.0, TAU),
            });
        }

        let mode = ShiftMode::CalmShift;
        let sim = SleighSim::new(mode, seed_from_clock(&window));
        let best_scores = ShiftMode::ALL.map(|m| load_u32(&window, &score_key(m)));
        let best_heights_dm = ShiftMode::ALL.map(|m| load_u32(&window, &height_key(m)));

        let mut state = Self {
            world_mesh: renderer.upload_mesh(&scene::build_world())?,
            world_glow_mesh: renderer.upload_mesh(&scene::build_world_glow())?,
            clouds_mesh: renderer.upload_mesh(&scene::build_clouds())?,
            aurora_mesh: renderer.upload_mesh(&scene::build_aurora())?,
            stars_mesh: renderer.upload_mesh(&scene::build_starfield())?,
            sleigh_mesh: renderer.upload_mesh(&scene::build_sleigh())?,
            sleigh_glow_mesh: renderer.upload_mesh(&scene::build_sleigh_glow())?,
            reindeer_mesh: renderer.upload_mesh(&scene::build_reindeer(false))?,
            rudolph_mesh: renderer.upload_mesh(&scene::build_reindeer(true))?,
            rudolph_nose_mesh: renderer.upload_mesh(&scene::build_rudolph_nose())?,
            crane_mast_mesh: renderer.upload_mesh(&scene::build_crane_mast())?,
            crane_jib_mesh: renderer.upload_mesh(&scene::build_crane_jib())?,
            crane_trolley_mesh: renderer.upload_mesh(&scene::build_crane_trolley())?,
            rope_mesh: renderer.upload_mesh(&scene::build_unit_rope())?,
            hook_mesh: renderer.upload_mesh(&scene::build_hook())?,
            target_ring_mesh: renderer.upload_mesh(&scene::build_target_ring())?,
            drop_dot_mesh: renderer.upload_mesh(&scene::build_drop_dot())?,
            wind_ribbon_mesh: renderer.upload_mesh(&scene::build_wind_ribbon())?,
            spark_mesh: renderer.upload_mesh(&scene::build_spark())?,
            snow_mesh: renderer.upload_mesh(&scene::build_snowflake())?,
            cargo_meshes,
            window,
            canvas,
            hud,
            renderer,
            audio: SynthAudio::new(),
            sim,
            best_scores,
            best_heights_dm,
            new_best: false,
            timestep: FixedTimestep::new(1.0 / 120.0),
            last_time_ms: None,
            last_tap_ms: -1000.0,
            over_at_ms: 0.0,
            time: 0.0,
            cam_x: 1.0,
            cam_y: 4.0,
            cam_z: 14.2,
            cam_shake: 0.0,
            snow,
            sparks: Vec::with_capacity(220),
            popups: Vec::new(),
            bubbles: Vec::new(),
            fx_rng: Rng::new(2026_888),
            last_hud_pins: String::new(),
            last_hud_status: String::new(),
            last_popups_html: String::new(),
        };
        state.sync_mode_button();
        state.sync_hud();
        Ok(state)
    }

    fn select_mode(&mut self, mode: ShiftMode) {
        self.sim = SleighSim::new(mode, seed_from_clock(&self.window));
        self.reset_fx();
        self.sync_mode_button();
        self.sync_hud();
    }

    fn cycle_mode(&mut self) {
        let next = self.sim.mode.next();
        self.select_mode(next);
    }

    fn restart(&mut self) {
        let mode = self.sim.mode;
        self.sim = SleighSim::new(mode, seed_from_clock(&self.window));
        self.reset_fx();
        self.sync_hud();
    }

    fn reset_fx(&mut self) {
        self.new_best = false;
        self.cam_x = 1.0;
        self.cam_y = 4.0;
        self.cam_z = 14.2;
        self.cam_shake = 0.0;
        self.sparks.clear();
        self.popups.clear();
        self.bubbles.clear();
        self.timestep.reset();
        self.last_hud_pins.clear();
        self.last_hud_status.clear();
        self.last_popups_html.clear();
        if let Some(el) = &self.hud.results {
            el.set_inner_html("");
        }
        if let Some(el) = &self.hud.popups {
            el.set_inner_html("");
        }
    }

    fn toggle_mute(&mut self) {
        let muted = self.audio.toggle_mute();
        if let Some(btn) = &self.hud.mute_btn {
            btn.set_text_content(Some(if muted { "SFX: OFF" } else { "SFX: ON" }));
        }
    }

    fn sync_mode_button(&self) {
        if let Some(btn) = &self.hud.mode_btn {
            btn.set_text_content(Some(&format!(
                "Shift: {} ▸",
                self.sim.mode.short_name()
            )));
        }
    }

    fn handle_action(&mut self, now_ms: f64) {
        if now_ms - self.last_tap_ms < 85.0 {
            return;
        }
        self.last_tap_ms = now_ms;
        self.audio.unlock();

        match self.sim.phase {
            Phase::Playing => {
                self.sim.release_cargo();
            }
            Phase::Collapsing => {}
            Phase::Over => {
                if now_ms - self.over_at_ms > 650.0 {
                    self.restart();
                }
            }
        }
    }

    fn on_key_down(&mut self, ev: &KeyboardEvent, now_ms: f64) {
        if ev.repeat() || ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        match ev.key().as_str() {
            " " | "Enter" | "ArrowDown" => {
                ev.prevent_default();
                self.handle_action(now_ms);
            }
            "r" | "R" => {
                ev.prevent_default();
                self.restart();
            }
            "m" | "M" => {
                ev.prevent_default();
                self.toggle_mute();
            }
            "1" => self.select_mode(ShiftMode::CalmShift),
            "2" => self.select_mode(ShiftMode::BlizzardRush),
            "3" => self.select_mode(ShiftMode::FruitcakeExpress),
            _ => {}
        }
    }

    fn frame(&mut self, now_ms: f64) {
        let dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001) as f32,
            None => 1.0 / 60.0,
        }
        .clamp(0.0, 0.08);
        self.last_time_ms = Some(now_ms);
        self.time += dt;

        self.timestep.advance(dt, |step_dt| {
            self.sim.step(step_dt);
        });

        let events = self.sim.drain_events();
        for ev in events {
            self.handle_event(ev, now_ms);
        }

        self.update_camera(dt);
        self.update_fx(dt);
        self.sync_hud();

        let view_proj = self.render();
        self.sync_overlay_dom(view_proj);
    }

    fn handle_event(&mut self, ev: SimEvent, now_ms: f64) {
        match ev {
            SimEvent::CargoReleased { pos, .. } => {
                self.audio.play_crane_release();
                self.spawn_burst(
                    Vec3::new(pos.x, pos.y + 0.5, 0.0),
                    6,
                    &[[1.0, 0.90, 0.52]],
                    2.6,
                    0.35,
                    0.55,
                );
            }
            SimEvent::CargoLanded {
                pos,
                kind,
                points,
                perfect,
                clutch_save,
                streak,
                ..
            } => {
                let spec = kind.spec();
                self.audio.play_stack_land(
                    kind.mass_norm(),
                    perfect,
                    clutch_save,
                    spec.bouncy,
                    streak,
                );
                self.cam_shake = self.cam_shake.max(0.08 + kind.mass_norm() * 0.24);

                let world = Vec3::new(pos.x, pos.y, 0.0);
                if clutch_save {
                    self.spawn_burst(world, 26, &CLUTCH_SPARKS, 6.2, 0.95, 1.05);
                    self.push_popup(
                        world + Vec3::Y * 0.9,
                        format!("+{points}<small>CLUTCH SAVE!</small>"),
                        "score-pop tone-big",
                        1.45,
                    );
                    self.push_santa_bubble("NICE COUNTERBALANCE!", "tone-hit", 2.0);
                } else if perfect {
                    self.spawn_burst(world, 22, &CONFETTI, 5.5, 0.85, 0.95);
                    let tag = if streak >= 2 {
                        format!("DEAD CENTER ×{streak}!")
                    } else {
                        "DEAD CENTER!".to_string()
                    };
                    self.push_popup(
                        world + Vec3::Y * 0.85,
                        format!("+{points}<small>{tag}</small>"),
                        "score-pop tone-big",
                        1.30,
                    );
                } else {
                    self.spawn_burst(
                        Vec3::new(pos.x, pos.y - spec.height * 0.45, 0.0),
                        10,
                        &SNOW_PUFF,
                        3.2,
                        0.55,
                        0.75,
                    );
                    let sub = if kind == CargoKind::Fruitcake {
                        "<small>HEAVY THUMP!</small>"
                    } else if kind == CargoKind::OrnamentCrate {
                        "<small>2× BONUS!</small>"
                    } else {
                        ""
                    };
                    self.push_popup(
                        world + Vec3::Y * 0.75,
                        format!("+{points}{sub}"),
                        "score-pop",
                        1.05,
                    );
                }

                if kind == CargoKind::Fruitcake && !clutch_save {
                    self.push_santa_bubble("WHOA, GRANDMA'S FRUITCAKE!", "tone-hit", 2.1);
                } else if kind == CargoKind::Snowman && self.sim.loaded_count % 2 == 0 {
                    self.push_rudolph_bubble("HE'S HEAVY ON THE ANTLERS!", "tone-captain", 1.9);
                }
            }
            SimEvent::ZoneReached {
                zone_name,
                height_m,
                ..
            } => {
                self.audio.play_fanfare(FanfareKind::Spare);
                self.push_popup(
                    Vec3::new(0.0, height_m + SLEIGH_BED_Y + 1.4, 0.4),
                    format!("★ {} ★<small>{:.1}m ALTITUDE</small>", zone_name.to_uppercase(), height_m),
                    "score-pop tone-big",
                    1.9,
                );
            }
            SimEvent::EdgeGlance { pos } => {
                self.audio.play_bumper_boing(0.65);
                self.cam_shake = self.cam_shake.max(0.18);
                self.spawn_burst(Vec3::new(pos.x, pos.y, 0.0), 12, &SNOW_PUFF, 4.2, 0.6, 0.8);
            }
            SimEvent::SantaHatBonk { pos } => {
                self.audio.play_elf_panic(0.3);
                self.spawn_burst(Vec3::new(pos.x, pos.y, 0.0), 14, &CONFETTI, 4.5, 0.7, 0.8);
                self.push_santa_bubble("HO-WHOA! WATCH THE HAT!", "tone-panic", 2.2);
            }
            SimEvent::CargoMissed {
                pos,
                misses,
                glanced,
            } => {
                if !glanced {
                    self.audio.play_snow_plop();
                }
                let left = MAX_MISSES.saturating_sub(misses);
                let title = if glanced { "GLANCED OFF!" } else { "DROPPED!" };
                self.push_popup(
                    Vec3::new(pos.x.clamp(-5.0, 5.0), pos.y.max(1.4) + 0.5, 0.2),
                    format!("{title}<small>{left} LEFT</small>"),
                    "score-pop tone-miss",
                    1.2,
                );
            }
            SimEvent::WindWarning { direction, .. } => {
                self.audio.play_wind_gust(0.42);
                let txt = if direction > 0.0 {
                    "GUST RIGHT INCOMING!"
                } else {
                    "GUST LEFT INCOMING!"
                };
                self.push_rudolph_bubble(txt, "tone-captain", 1.8);
            }
            SimEvent::WindGustStarted { strength, .. } => {
                self.audio.play_wind_gust((strength / 4.5).clamp(0.45, 1.0));
            }
            SimEvent::CreakWarning { lean_sign, .. } => {
                self.audio.play_creak_warning();
                let txt = if lean_sign > 0.0 {
                    "TILTING RIGHT — DROP LEFT!"
                } else {
                    "TILTING LEFT — DROP RIGHT!"
                };
                self.push_santa_bubble(txt, "tone-panic", 1.7);
            }
            SimEvent::Avalanche {
                pivot_pos,
                blocks_lost,
                ..
            } => {
                self.audio.play_avalanche();
                self.cam_shake = 0.52;
                self.spawn_burst(
                    Vec3::new(pivot_pos.x, pivot_pos.y, 0.0),
                    36,
                    &CONFETTI,
                    7.5,
                    1.3,
                    1.2,
                );
                self.push_popup(
                    Vec3::new(pivot_pos.x, pivot_pos.y + 1.2, 0.5),
                    format!("TIMBERRR!!<small>{blocks_lost} GIFTS TUMBLING!</small>"),
                    "score-pop tone-big",
                    2.1,
                );
                self.push_rudolph_bubble("EVERY DEER FOR HIMSELF!!", "tone-taunt", 2.6);
                self.push_santa_bubble("HO-HO-NOOOO!!", "tone-panic", 2.6);
            }
            SimEvent::DebrisSnowHit { pos, speed } => {
                let k = (speed / 12.0).clamp(0.25, 1.0);
                self.audio.play_snow_plop();
                self.spawn_burst(
                    Vec3::new(pos.x, SNOW_Y + 0.15, 0.0),
                    (7.0 + k * 10.0) as usize,
                    &SNOW_PUFF,
                    3.2 + k * 2.5,
                    0.65,
                    0.9,
                );
            }
            SimEvent::GameOver {
                reason,
                score,
                peak_height,
                loaded_count,
            } => {
                self.over_at_ms = now_ms;
                self.audio.play_fanfare(if score >= 1200 {
                    FanfareKind::GameOver
                } else {
                    FanfareKind::Gutter
                });

                let idx = self.sim.mode.index();
                let height_dm = (peak_height * 10.0).round() as u32;
                let mut is_new = false;
                if self.best_scores[idx].is_none_or(|b| score > b) {
                    self.best_scores[idx] = Some(score);
                    save_u32(&self.window, &score_key(self.sim.mode), score);
                    is_new = true;
                }
                if self.best_heights_dm[idx].is_none_or(|b| height_dm > b) {
                    self.best_heights_dm[idx] = Some(height_dm);
                    save_u32(&self.window, &height_key(self.sim.mode), height_dm);
                    is_new = true;
                }
                self.new_best = is_new;
                self.render_results_card(reason, score, peak_height, loaded_count);
            }
        }
    }

    fn push_popup(&mut self, pos: Vec3, html: String, class: &'static str, ttl: f32) {
        self.popups.push(Popup {
            pos,
            html,
            class,
            ttl,
            max_ttl: ttl,
            rise: 1.4,
        });
    }

    fn push_santa_bubble(&mut self, text: &str, tone: &'static str, ttl: f32) {
        self.bubbles.retain(|b| b.speaker != "SANTA");
        self.bubbles.push(SpeechBubble {
            world_pos: Vec3::new(2.1, SLEIGH_BED_Y + 2.05, 0.0),
            speaker: "SANTA",
            text: text.to_string(),
            tone,
            ttl,
        });
    }

    fn push_rudolph_bubble(&mut self, text: &str, tone: &'static str, ttl: f32) {
        self.bubbles.retain(|b| b.speaker != "RUDOLPH");
        self.bubbles.push(SpeechBubble {
            world_pos: Vec3::new(5.6 + self.sim.reindeer_bolt_x, 2.25, 0.0),
            speaker: "RUDOLPH",
            text: text.to_string(),
            tone,
            ttl,
        });
    }

    fn spawn_burst(
        &mut self,
        origin: Vec3,
        count: usize,
        palette: &[[f32; 3]],
        speed: f32,
        ttl: f32,
        scale: f32,
    ) {
        for _ in 0..count {
            let ang = self.fx_rng.range_f32(0.0, TAU);
            let elev = self.fx_rng.range_f32(0.1, 1.0);
            let spd = speed * self.fx_rng.range_f32(0.45, 1.15);
            let vel = Vec3::new(
                ang.cos() * spd * 0.85,
                elev * spd,
                ang.sin() * spd * 0.55,
            );
            let col = palette[(self.fx_rng.next_u64() as usize) % palette.len()];
            let life = ttl * self.fx_rng.range_f32(0.7, 1.15);
            self.sparks.push(Spark {
                pos: origin,
                vel,
                color: col,
                scale: scale * self.fx_rng.range_f32(0.65, 1.25),
                ttl: life,
                max_ttl: life,
                gravity: 11.5,
                spin_phase: self.fx_rng.range_f32(0.0, TAU),
            });
        }
    }

    fn update_camera(&mut self, dt: f32) {
        let height = self.sim.stack_height();
        let (target_x, target_y, target_z) = match self.sim.phase {
            Phase::Playing => {
                // Keep sleigh + reindeer framed low, smoothly track stack + crane as tower climbs!
                let low_t = (1.0 - (height / 8.0).clamp(0.0, 1.0)).powf(1.2);
                let tx = 1.05 * low_t + (self.sim.crane_anchor.x * 0.25);
                let ty = (height + 3.55).max(3.95);
                let tz = 13.8 + (height * 0.20).min(5.4);
                (tx, ty, tz)
            }
            Phase::Collapsing | Phase::Over => {
                // Pull back slightly and descend toward the snowbank so the full avalanche is glorious!
                let focus_y = (self.sim.peak_height * 0.42 + 2.4).clamp(3.6, 11.5);
                let tz = (15.8 + self.sim.peak_height * 0.35).min(24.0);
                (0.6, focus_y, tz)
            }
        };

        let k = (dt * 4.2).min(1.0);
        self.cam_x += (target_x - self.cam_x) * k;
        self.cam_y += (target_y - self.cam_y) * k;
        self.cam_z += (target_z - self.cam_z) * k;
        self.cam_shake = (self.cam_shake - dt * 1.45).max(0.0);
    }

    fn update_fx(&mut self, dt: f32) {
        let wind = self.sim.wind_current;
        for flake in &mut self.snow {
            flake.pos.y -= flake.fall_speed * dt;
            flake.pos.x += (wind * 2.2 + (self.time * 1.4 + flake.drift_phase).sin() * 0.45) * dt;
            if flake.pos.y < self.cam_y - 11.0 {
                flake.pos.y = self.cam_y + 11.0;
                flake.pos.x = self.cam_x + self.fx_rng.range_f32(-18.0, 18.0);
            }
            if flake.pos.x > self.cam_x + 19.0 {
                flake.pos.x -= 38.0;
            } else if flake.pos.x < self.cam_x - 19.0 {
                flake.pos.x += 38.0;
            }
        }

        for p in &mut self.sparks {
            p.ttl -= dt;
            p.vel.y -= p.gravity * dt;
            p.pos += p.vel * dt;
        }
        self.sparks.retain(|p| p.ttl > 0.0);

        for pop in &mut self.popups {
            pop.ttl -= dt;
            pop.pos.y += pop.rise * dt;
        }
        self.popups.retain(|p| p.ttl > 0.0);

        for b in &mut self.bubbles {
            b.ttl -= dt;
        }
        self.bubbles.retain(|b| b.ttl > 0.0);
    }

    fn sync_hud(&mut self) {
        let idx = self.sim.mode.index();
        let best_h = self.best_heights_dm[idx]
            .map(|dm| format!("{:.1}m", dm as f32 * 0.1))
            .unwrap_or_else(|| "—".to_string());
        let lives_left = MAX_MISSES.saturating_sub(self.sim.misses) as usize;
        let hearts: String = (0..MAX_MISSES as usize)
            .map(|i| if i < lives_left { '♥' } else { '♡' })
            .collect();
        let (_, zone_name, _) = altitude_zone(self.sim.stack_height());

        let pins_text = format!(
            "Score: {} • {:.1}m ({}) • {} • Best: {}",
            self.sim.score,
            self.sim.stack_height(),
            zone_name,
            hearts,
            best_h
        );
        if pins_text != self.last_hud_pins {
            if let Some(el) = &self.hud.pins {
                el.set_text_content(Some(&pins_text));
            }
            self.last_hud_pins = pins_text;
        }

        let status_text = match self.sim.phase {
            Phase::Playing => {
                let cargo_part = if let Some((kind, _)) = self.sim.hanging {
                    let sp = kind.spec();
                    format!("{} ({})", sp.name, sp.tag)
                } else {
                    let sp = self.sim.next_preview.0.spec();
                    format!("Next: {} ({})", sp.name, sp.tag)
                };

                let alert = if self.sim.max_stress >= 0.65 {
                    if self.sim.stress_lean_sign > 0.0 {
                        " • ⚠ LEANING RIGHT — DROP LEFT!"
                    } else {
                        " • ⚠ LEANING LEFT — DROP RIGHT!"
                    }
                } else {
                    match self.sim.wind_phase {
                        WindPhase::Warning => {
                            if self.sim.wind_target > 0.0 {
                                " • 💨 Gust Right incoming!"
                            } else {
                                " • 💨 Gust Left incoming!"
                            }
                        }
                        WindPhase::Gusting => {
                            if self.sim.wind_current > 0.0 {
                                " • 💨 Strong Wind →"
                            } else {
                                " • 💨 Strong Wind ←"
                            }
                        }
                        WindPhase::Calm => " • Tap / Space to Drop",
                    }
                };
                format!("{cargo_part}{alert}")
            }
            Phase::Collapsing => "TIMBERRR!! Slow-motion present avalanche!".to_string(),
            Phase::Over => "Tap anywhere or press Space / R to load another sleigh!".to_string(),
        };

        if status_text != self.last_hud_status {
            if let Some(el) = &self.hud.status {
                el.set_text_content(Some(&status_text));
            }
            self.last_hud_status = status_text;
        }
    }

    fn render_results_card(
        &self,
        reason: GameOverReason,
        score: u32,
        peak_height: f32,
        loaded_count: u32,
    ) {
        let Some(el) = &self.hud.results else { return };
        let (_, _, rank) = altitude_zone(peak_height);
        let stars = if peak_height >= 18.0 || score >= 2600 {
            "★★★"
        } else if peak_height >= 9.0 || score >= 1100 {
            "★★☆"
        } else if score > 0 {
            "★☆☆"
        } else {
            "☆☆☆"
        };
        let headline = match reason {
            GameOverReason::Avalanche => "SLEIGH AVALANCHE!",
            GameOverReason::TooManyDrops => "SHIFT COMPLETE!",
        };
        let new_badge = if self.new_best {
            " <span class=\"result-new\">• NEW RECORD!</span>"
        } else {
            ""
        };
        let html = format!(
            "<div class=\"result-card\">\
               <div class=\"result-stars\">{stars}</div>\
               <div class=\"result-score\">{headline} — {score} pts{new_badge}</div>\
               <div>Peak Height: <strong>{peak_height:.1}m</strong> • Cargo Loaded: <strong>{loaded_count}</strong> • Best Streak: <strong>×{}</strong></div>\
               <div>Rank: <strong>{rank}</strong> ({})</div>\
             </div>",
            self.sim.best_streak,
            self.sim.mode.short_name()
        );
        el.set_inner_html(&html);
    }

    fn render(&mut self) -> Mat4 {
        let dpr = self.window.device_pixel_ratio().clamp(1.0, 2.0);
        let css_w = self.canvas.client_width().max(1);
        let css_h = self.canvas.client_height().max(1);
        let width = ((css_w as f64) * dpr).round() as u32;
        let height = ((css_h as f64) * dpr).round() as u32;
        if self.canvas.width() != width || self.canvas.height() != height {
            self.canvas.set_width(width);
            self.canvas.set_height(height);
        }

        let aspect = (width as f32) / (height.max(1) as f32);
        let proj =
            glam::camera::rh::proj::opengl::perspective(44.0_f32.to_radians(), aspect, 0.2, 140.0);

        let shake_x = (self.time * 43.0).sin() * self.cam_shake * 0.28;
        let shake_y = (self.time * 37.0).cos() * self.cam_shake * 0.22;
        let cam_pos = Vec3::new(self.cam_x + shake_x, self.cam_y + shake_y, self.cam_z);
        let look_at = Vec3::new(self.cam_x * 0.65, self.cam_y - 0.55, 0.0);
        let view = glam::camera::rh::view::look_at_mat4(cam_pos, look_at, Vec3::Y);
        let view_proj = proj * view;

        // Dynamic sky & lighting transition from cozy Courtyard -> Aurora Borealis!
        let alt_t = ((self.cam_y - 5.0) / 22.0).clamp(0.0, 1.0);
        let sleigh_pivot = self.sim.sleigh_pivot();
        let lantern_pos = Vec3::new(
            sleigh_pivot.x + 3.08,
            sleigh_pivot.y + (SLEIGH_BED_Y - SLEIGH_PIVOT_Y) + 0.68,
            0.35,
        );
        let rudolph_pos = Vec3::new(6.9 + self.sim.reindeer_bolt_x, 1.35, 0.25);
        let cargo_light_pos = self
            .sim
            .hanging_state()
            .map(|(_, _, p, _, _)| Vec3::new(p.x, p.y, 1.8))
            .unwrap_or_else(|| Vec3::new(0.0, self.sim.stack_height() + 3.0, 1.8));

        let env = LightingEnv {
            clear_color: lerp3([0.06, 0.11, 0.22], [0.02, 0.06, 0.13], alt_t),
            fog_color: lerp3([0.08, 0.14, 0.27], [0.03, 0.09, 0.17], alt_t),
            light_dir: Vec3::new(0.45, 0.86, 0.52).normalize(),
            key_color: lerp3([1.05, 0.94, 0.82], [0.80, 0.98, 0.96], alt_t),
            sky_color: lerp3([0.38, 0.56, 0.82], [0.24, 0.72, 0.68], alt_t),
            ground_color: [0.18, 0.24, 0.38],
            point_pos: [
                lantern_pos,
                rudolph_pos,
                Vec3::new(-6.0, 3.2, -5.0),
                cargo_light_pos,
            ],
            point_col: [
                [0.95, 0.72, 0.34],
                [0.92, 0.20, 0.22],
                [0.75, 0.52, 0.24],
                lerp3([0.48, 0.56, 0.74], [0.35, 0.86, 0.78], alt_t),
            ],
        };

        self.renderer
            .begin_frame_env(width as i32, height as i32, &env, view_proj, cam_pos);

        let white = [1.0, 1.0, 1.0];
        let t = self.time;

        // 1. Background starfield, world courtyard, workshop glow, clouds
        self.renderer
            .draw_mesh(&self.stars_mesh, Mat4::IDENTITY, white, 0.0, 0.95);
        self.renderer
            .draw_mesh(&self.world_mesh, Mat4::IDENTITY, white, 0.12, 0.0);
        self.renderer
            .draw_mesh(&self.world_glow_mesh, Mat4::IDENTITY, white, 0.0, 0.95);

        let cloud_drift = (t * 0.22) % 12.0;
        self.renderer.draw_mesh(
            &self.clouds_mesh,
            Mat4::from_translation(Vec3::new((cloud_drift - 6.0) * 0.35, 0.0, 0.0)),
            white,
            0.05,
            0.12,
        );

        // 2. Candy-cane crane mast, overhead jib, and sliding pulley trolley
        self.renderer.draw_mesh(
            &self.crane_mast_mesh,
            Mat4::from_translation(Vec3::new(-7.8, 0.0, 0.0)),
            white,
            0.22,
            0.04,
        );
        let crane_y = self.sim.crane_anchor.y;
        self.renderer.draw_mesh(
            &self.crane_jib_mesh,
            Mat4::from_translation(Vec3::new(0.0, crane_y + 0.14, 0.0)),
            white,
            0.26,
            0.06,
        );
        self.renderer.draw_mesh(
            &self.crane_trolley_mesh,
            Mat4::from_translation(Vec3::new(self.sim.crane_anchor.x, crane_y + 0.04, 0.0)),
            white,
            0.35,
            0.08,
        );

        // 3. Santa's spring-suspended Sleigh & Reindeer team
        let sleigh_mat = Mat4::from_translation(Vec3::new(sleigh_pivot.x, sleigh_pivot.y, 0.0))
            * Mat4::from_rotation_z(-self.sim.sleigh_lean);
        self.renderer
            .draw_shadow(&self.sleigh_mesh, sleigh_mat, SNOW_Y);
        self.renderer
            .draw_mesh(&self.sleigh_mesh, sleigh_mat, white, 0.34, 0.04);
        self.renderer
            .draw_mesh(&self.sleigh_glow_mesh, sleigh_mat, white, 0.0, 0.98);

        // Dasher & Rudolph hitched ahead of the sleigh
        let panic = self.sim.reindeer_panic;
        let bolt = self.sim.reindeer_bolt_x;
        let bob1 = (t * (3.2 + panic * 9.0)).sin().abs() * (0.04 + panic * 0.14);
        let bob2 = (t * (3.2 + panic * 9.0) + 1.4).sin().abs() * (0.04 + panic * 0.14);
        let dasher_m = Mat4::from_translation(Vec3::new(4.35 + bolt * 0.8, bob1, -0.34))
            * Mat4::from_rotation_z(panic * 0.14 * (t * 14.0).sin());
        let rudolph_m = Mat4::from_translation(Vec3::new(6.05 + bolt, bob2, 0.30))
            * Mat4::from_rotation_z(panic * 0.16 * (t * 16.0).cos());

        self.renderer.draw_shadow(&self.reindeer_mesh, dasher_m, SNOW_Y);
        self.renderer.draw_shadow(&self.rudolph_mesh, rudolph_m, SNOW_Y);
        self.renderer
            .draw_mesh(&self.reindeer_mesh, dasher_m, white, 0.18, 0.02);
        self.renderer
            .draw_mesh(&self.rudolph_mesh, rudolph_m, white, 0.18, 0.02);
        self.renderer
            .draw_mesh(&self.rudolph_nose_mesh, rudolph_m, white, 0.1, 0.98);

        // Golden reins linking Santa's hands to Dasher and Rudolph
        let rein_start = sleigh_pivot
            + lean_up(self.sim.sleigh_lean) * (SLEIGH_BED_Y - SLEIGH_PIVOT_Y + 0.65)
            + Vec2::new(2.55, 0.0);
        self.draw_rope_3d(
            Vec3::new(rein_start.x, rein_start.y, -0.25),
            Vec3::new(4.52 + bolt * 0.8, 0.95 + bob1, -0.34),
            0.55,
            [0.88, 0.68, 0.28],
            0.05,
        );
        self.draw_rope_3d(
            Vec3::new(rein_start.x, rein_start.y, 0.25),
            Vec3::new(6.22 + bolt, 0.95 + bob2, 0.30),
            0.55,
            [0.88, 0.68, 0.28],
            0.05,
        );

        // 4. Stacked Cargo Tower!
        for b in &self.sim.stack {
            let stress_warn = ((b.joint_stress - 0.62) / 0.38).clamp(0.0, 1.0);
            let pulse = if stress_warn > 0.0 {
                (0.5 + 0.5 * (t * 15.0).sin()) * stress_warn
            } else {
                0.0
            };
            let shiver = if stress_warn > 0.25 {
                (t * 48.0).sin() * 0.022 * stress_warn
            } else {
                0.0
            };
            let m = scene::cargo_transform(
                Vec3::new(b.world_pos.x + shiver, b.world_pos.y, 0.0),
                b.world_angle,
                b.squish,
            );
            let tint = lerp3(white, [1.0, 0.54, 0.42], pulse * 0.55);
            let spec = if b.kind == CargoKind::OrnamentCrate { 0.72 } else { 0.28 };
            let emissive = if b.kind == CargoKind::GingerbreadHouse {
                0.16 + pulse * 0.22
            } else {
                0.04 + pulse * 0.28
            };
            self.renderer
                .draw_mesh(self.cargo_meshes.get(b.kind, b.style), m, tint, spec, emissive);
        }

        // 5. Crane Rope, Hook & Currently Hanging Cargo
        let hook_pos = self.sim.hook_pos();
        self.draw_rope_3d(
            Vec3::new(self.sim.crane_anchor.x, self.sim.crane_anchor.y - 0.14, 0.0),
            Vec3::new(hook_pos.x, hook_pos.y, 0.0),
            0.95,
            [0.98, 0.84, 0.42],
            0.15,
        );
        let hook_m = Mat4::from_translation(Vec3::new(hook_pos.x, hook_pos.y, 0.0))
            * Mat4::from_rotation_z(self.sim.swing_angle);
        self.renderer
            .draw_mesh(&self.hook_mesh, hook_m, white, 0.45, 0.12);

        if let Some((kind, style, pos, _, angle)) = self.sim.hanging_state() {
            let m = scene::cargo_transform(Vec3::new(pos.x, pos.y, 0.0), angle, 0.0);
            let spec = if kind == CargoKind::OrnamentCrate { 0.75 } else { 0.30 };
            self.renderer
                .draw_mesh(self.cargo_meshes.get(kind, style), m, white, spec, 0.12);
        }

        // 6. Actively Falling Cargo
        if let Some(drop) = &self.sim.active_drop {
            let m = scene::cargo_transform(Vec3::new(drop.pos.x, drop.pos.y, 0.0), drop.angle, 0.0);
            self.renderer.draw_mesh(
                self.cargo_meshes.get(drop.kind, drop.style),
                m,
                white,
                0.35,
                0.12,
            );
        }

        // 7. Tumbling Avalanche & Missed Debris
        for d in &self.sim.debris {
            let m = scene::cargo_transform(
                Vec3::new(d.pos.x, d.pos.y, d.z_offset),
                d.angle,
                0.0,
            );
            let mesh = self.cargo_meshes.get(d.kind, d.style);
            self.renderer.draw_shadow(mesh, m, SNOW_Y);
            self.renderer.draw_mesh(mesh, m, white, 0.28, 0.06);
        }

        // 8. Sparks, Confetti & Snowflakes
        for p in &self.sparks {
            let frac = (p.ttl / p.max_ttl).clamp(0.0, 1.0);
            let s = p.scale * (0.25 + 0.75 * frac);
            let rot = Quat::from_euler(
                glam::EulerRot::YXZ,
                t * 7.5 + p.spin_phase,
                t * 5.0 + p.spin_phase,
                0.0,
            );
            let m = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, p.pos);
            self.renderer
                .draw_mesh(&self.spark_mesh, m, p.color, 0.1, 0.90);
        }

        for flake in &self.snow {
            self.renderer.draw_mesh(
                &self.snow_mesh,
                Mat4::from_translation(flake.pos),
                [0.95, 0.98, 1.0],
                0.0,
                0.82,
            );
        }

        // 9. Translucent Aurora Borealis Curtains (glowing brighter as you climb!)
        let aurora_alpha = (0.14 + alt_t * 0.24) * (0.85 + 0.15 * (t * 1.3).sin());
        let wave_y = (t * 0.65).sin() * 1.2;
        self.renderer.draw_translucent(
            &self.aurora_mesh,
            Mat4::from_translation(Vec3::new(0.0, wave_y, 0.0)),
            white,
            0.96,
            aurora_alpha,
        );

        // 10. In-world Wind Gust Ribbons when warning or gusting
        let wind_vis = match self.sim.wind_phase {
            WindPhase::Warning => Some((self.sim.wind_target.signum(), 0.38_f32)),
            WindPhase::Gusting => Some((self.sim.wind_current.signum(), 0.68_f32)),
            WindPhase::Calm => None,
        };
        if let Some((dir, alpha)) = wind_vis {
            let rot = if dir >= 0.0 { 0.0 } else { std::f32::consts::PI };
            for i in 0..4 {
                let speed = if self.sim.wind_phase == WindPhase::Gusting { 7.5 } else { 3.6 };
                let phase = ((t * speed + i as f32 * 4.5) % 16.0) - 8.0;
                let wx = phase * dir;
                let wy = self.cam_y - 2.2 + i as f32 * 1.65;
                let m = Mat4::from_translation(Vec3::new(wx, wy, 1.2))
                    * Mat4::from_rotation_z(rot);
                self.renderer.draw_translucent(
                    &self.wind_ribbon_mesh,
                    m,
                    [0.72, 0.96, 1.0],
                    0.95,
                    alpha,
                );
            }
        }

        // 11. Translucent Drop Plumb-Line & Color-Coded Landing Halo
        if let Some(preview) = self.sim.predict_drop() {
            let (guide_col, halo_scale) = match preview.alignment {
                DropAlignment::DeadCenter => ([0.28, 1.0, 0.56], 1.15),
                DropAlignment::Counterbalance => ([0.36, 0.96, 1.0], 1.20),
                DropAlignment::Safe => ([1.0, 0.84, 0.34], 1.0),
                DropAlignment::Risky => ([1.0, 0.54, 0.24], 0.95),
                DropAlignment::Miss => ([1.0, 0.30, 0.34], 0.85),
            };
            // Subtle fade at high altitude so experts still feel the skill curve
            let guide_alpha = (0.72 - (self.sim.stack_height() * 0.012)).clamp(0.32, 0.72);
            for (i, pt) in preview.points.iter().enumerate() {
                if i == 0 {
                    continue;
                }
                let s = 0.72 + 0.12 * (t * 7.0 - i as f32 * 0.6).sin();
                self.renderer.draw_translucent(
                    &self.drop_dot_mesh,
                    Mat4::from_translation(Vec3::new(pt.x, pt.y, 0.85)) * Mat4::from_scale(Vec3::splat(s)),
                    guide_col,
                    0.95,
                    guide_alpha * 0.85,
                );
            }

            let (_, top_angle, _) = self.sim.top_target();
            let pulse = halo_scale * (1.0 + 0.08 * (t * 8.0).sin());
            let ring_m = Mat4::from_translation(Vec3::new(preview.landing.x, preview.landing.y + 0.04, 0.0))
                * Mat4::from_rotation_z(-top_angle)
                * Mat4::from_scale(Vec3::new(pulse, 1.0, pulse));
            self.renderer.draw_translucent(
                &self.target_ring_mesh,
                ring_m,
                guide_col,
                0.98,
                guide_alpha,
            );
        }

        view_proj
    }

    fn draw_rope_3d(&self, from: Vec3, to: Vec3, thickness: f32, tint: [f32; 3], emissive: f32) {
        let delta = to - from;
        let len = delta.length();
        if len < 1e-4 {
            return;
        }
        let dir = delta / len;
        let rot = Quat::from_rotation_arc(Vec3::Y, dir);
        let m = Mat4::from_scale_rotation_translation(Vec3::new(thickness, len, thickness), rot, from);
        self.renderer.draw_mesh(&self.rope_mesh, m, tint, 0.2, emissive);
    }

    fn sync_overlay_dom(&mut self, view_proj: Mat4) {
        let Some(container) = &self.hud.popups else {
            return;
        };
        if self.popups.is_empty() && self.bubbles.is_empty() {
            if !self.last_popups_html.is_empty() {
                container.set_inner_html("");
                self.last_popups_html.clear();
            }
            return;
        }

        let css_w = self.canvas.client_width().max(1) as f32;
        let css_h = self.canvas.client_height().max(1) as f32;
        let mut html = String::new();

        for pop in &self.popups {
            if let Some((sx, sy)) = project_to_screen(pop.pos, view_proj, css_w, css_h) {
                let alpha = (pop.ttl / (pop.max_ttl * 0.35)).clamp(0.0, 1.0);
                html.push_str(&format!(
                    "<div class=\"{}\" style=\"left:{sx:.1}px;top:{sy:.1}px;opacity:{alpha:.2}\">{}</div>",
                    pop.class, pop.html
                ));
            }
        }

        for b in &self.bubbles {
            if let Some((sx, sy)) = project_to_screen(b.world_pos, view_proj, css_w, css_h) {
                let sx = sx.clamp(90.0, (css_w - 90.0).max(90.0));
                let sy = sy.clamp(82.0, (css_h - 60.0).max(82.0));
                let alpha = (b.ttl / 0.35).clamp(0.0, 1.0);
                html.push_str(&format!(
                    "<div class=\"elf-bubble {}\" style=\"left:{sx:.1}px;top:{sy:.1}px;opacity:{alpha:.2}\"><span class=\"elf-bubble-name\">{}:</span>{}</div>",
                    b.tone, b.speaker, b.text
                ));
            }
        }

        if html != self.last_popups_html {
            container.set_inner_html(&html);
            self.last_popups_html = html;
        }
    }
}

fn project_to_screen(world: Vec3, view_proj: Mat4, w: f32, h: f32) -> Option<(f32, f32)> {
    let clip = view_proj * Vec4::new(world.x, world.y, world.z, 1.0);
    if clip.w <= 0.01 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    let sx = (ndc.x * 0.5 + 0.5) * w;
    let sy = (0.5 - ndc.y * 0.5) * h;
    Some((sx, sy))
}

fn score_key(mode: ShiftMode) -> String {
    format!("overloaded-sleigh-best-score-{}", mode.storage_suffix())
}

fn height_key(mode: ShiftMode) -> String {
    format!("overloaded-sleigh-best-height-{}", mode.storage_suffix())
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
            if ev.button() == 0 {
                st.borrow_mut().handle_action(now_ms());
            }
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
    bind_button("btn-alley", AppState::cycle_mode)?;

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
