use std::cell::RefCell;
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec3};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::controls::{FourTapMeter, TapResult, TapStage};
use crate::rules::{RollOutcome, Scoreboard};
use crate::scene;
use crate::sim::{BALL_START_Z, BowlingSim, HEAD_PIN_Z, PIT_BACK_Z, Phase, SimEvent};

struct SnowParticle {
    pos: Vec3,
    fall_speed: f32,
    drift_phase: f32,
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

    // GPU meshes
    alley_mesh: GpuMesh,
    lights_mesh: GpuMesh,
    ball_mesh: GpuMesh,
    elf_meshes: [GpuMesh; 3],
    aim_dot_mesh: GpuMesh,
    snow_mesh: GpuMesh,

    // Game state
    sim: BowlingSim,
    scoreboard: Scoreboard,
    meter: FourTapMeter,
    timestep: FixedTimestep,
    roll_recorded: bool,
    last_outcome: Option<RollOutcome>,
    last_tap_ms: f64,

    // Camera & ambient visuals
    cam_pos: Vec3,
    cam_target: Vec3,
    snow: Vec<SnowParticle>,
    last_time_ms: Option<f64>,
    last_hud_pins: String,
    last_hud_status: String,
    last_scoreboard_html: String,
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
        let alley_mesh = renderer.upload_mesh(&scene::build_north_pole_alley())?;
        let lights_mesh = renderer.upload_mesh(&scene::build_fairy_lights())?;
        let ball_mesh = renderer.upload_mesh(&scene::build_bowling_ball())?;
        let elf_meshes = [
            renderer.upload_mesh(&scene::build_elf_mesh(0))?,
            renderer.upload_mesh(&scene::build_elf_mesh(1))?,
            renderer.upload_mesh(&scene::build_elf_mesh(2))?,
        ];
        let aim_dot_mesh = renderer.upload_mesh(&scene::build_aim_dot())?;
        let snow_mesh = renderer.upload_mesh(&scene::build_snowflake())?;

        let mut snow_rng = Rng::new(2026_1225);
        let mut snow = Vec::with_capacity(90);
        for _ in 0..90 {
            snow.push(SnowParticle {
                pos: Vec3::new(
                    snow_rng.range_f32(-6.5, 6.5),
                    snow_rng.range_f32(0.4, 7.5),
                    snow_rng.range_f32(-17.0, 3.0),
                ),
                fall_speed: snow_rng.range_f32(0.65, 1.45),
                drift_phase: snow_rng.range_f32(0.0, std::f32::consts::TAU),
            });
        }

        let mut state = Self {
            window,
            canvas,
            hud,
            renderer,
            audio: SynthAudio::new(),
            alley_mesh,
            lights_mesh,
            ball_mesh,
            elf_meshes,
            aim_dot_mesh,
            snow_mesh,
            sim: BowlingSim::new(2026),
            scoreboard: Scoreboard::new(),
            meter: FourTapMeter::new(),
            timestep: FixedTimestep::new(1.0 / 120.0),
            roll_recorded: false,
            last_outcome: None,
            last_tap_ms: -1000.0,
            cam_pos: Vec3::new(0.0, 2.30, 5.20),
            cam_target: Vec3::new(0.0, 0.25, -6.5),
            snow,
            last_time_ms: None,
            last_hud_pins: String::new(),
            last_hud_status: String::new(),
            last_scoreboard_html: String::new(),
            last_meter_stage: None,
            last_meter_visible: None,
        };
        state.sync_scoreboard_dom();
        Ok(state)
    }

    fn new_game(&mut self) {
        self.scoreboard.reset();
        self.sim.reset_rack();
        self.meter.reset();
        self.roll_recorded = false;
        self.last_outcome = None;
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
        // Brief debounce to avoid accidental double-triggers on touch + mouse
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
                    self.sim.launch(cmd);
                }
            },
            Phase::Rolling => {
                // Ignore taps while the ball is in flight
            }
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
                    self.roll_recorded = false;
                    self.last_outcome = None;
                    self.audio.play_meter_lock(0);
                }
            }
        }
    }

    fn on_pointer_down(&mut self, ev: &PointerEvent, now_ms: f64) {
        if ev.button() == 2 {
            // Right-click steps back one meter stage during aiming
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
            "r" | "R" => self.new_game(),
            "m" | "M" => self.toggle_mute(),
            _ => {}
        }
    }

    fn frame(&mut self, now_ms: f64) {
        let frame_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);

        // Advance the 4-tap golf meter while aiming and sync the ball's approach X
        if self.sim.phase == Phase::Aiming {
            self.meter.advance(frame_dt);
            self.sim.set_start_x(self.meter.current_x());
        }

        // Fixed-timestep physics update
        let prev_phase = self.sim.phase;
        let sim = &mut self.sim;
        self.timestep.advance(frame_dt, |dt| sim.step(dt));

        // Drain physics events to trigger procedural Web Audio SFX
        let events = self.sim.drain_events();
        for ev in events {
            match ev {
                SimEvent::BallLanded { intensity } => {
                    self.audio.play_wood_thump(intensity);
                }
                SimEvent::BallElfHit { intensity, elf_id } => {
                    let jitter = ((elf_id as f32) * 0.37).sin();
                    self.audio.play_pin_hit(intensity, jitter, true);
                }
                SimEvent::ElfElfHit { intensity } => {
                    let jitter = (self.sim.elapsed * 19.0).sin();
                    self.audio.play_pin_hit(intensity * 0.85, jitter, false);
                }
                SimEvent::KickbackHit { intensity } => {
                    self.audio.play_pin_hit(intensity * 0.72, -0.65, false);
                }
                SimEvent::GutterEntered => {
                    self.audio.play_fanfare(FanfareKind::Gutter);
                }
            }
        }

        // Continuous wood-lane rolling rumble once the lofted ball lands on the maple planks
        let rolling_on_wood = self.sim.phase == Phase::Rolling
            && self.sim.ball.grounded
            && !self.sim.ball.in_gutter
            && self.sim.ball.pos.z > PIT_BACK_Z + 0.35;
        let speed_norm = (self.sim.ball.vel.length() / 14.5).clamp(0.0, 1.0);
        self.audio.set_roll_rumble(speed_norm, rolling_on_wood);

        // Record roll in the 10-frame scoreboard the moment physics settles into Result
        if prev_phase == Phase::Rolling && self.sim.phase == Phase::Result && !self.roll_recorded {
            let knocked = self.sim.knocked_this_roll();
            let outcome = self.scoreboard.record_roll(knocked);
            self.last_outcome = Some(outcome);
            self.roll_recorded = true;
            self.sync_scoreboard_dom();

            if outcome.game_over {
                self.audio.play_fanfare(FanfareKind::GameOver);
            } else if outcome.is_strike {
                self.audio.play_fanfare(FanfareKind::Strike);
            } else if outcome.is_spare {
                self.audio.play_fanfare(FanfareKind::Spare);
            } else if outcome.is_gutter && !self.sim.ball.in_gutter {
                self.audio.play_fanfare(FanfareKind::Gutter);
            }
        }

        // Update drifting ambient snow
        let t = self.sim.elapsed;
        for flake in &mut self.snow {
            flake.pos.y -= flake.fall_speed * frame_dt;
            flake.pos.x += (t * 0.9 + flake.drift_phase).sin() * 0.35 * frame_dt;
            if flake.pos.y < 0.05 {
                flake.pos.y = 7.4;
            }
        }

        // Smooth follow camera (pulled slightly back while aiming so ball sits cleanly above the 4-tap meter)
        let (desired_pos, desired_target) = match self.sim.phase {
            Phase::Aiming => (
                Vec3::new(self.sim.start_x * 0.38, 2.30, 5.20),
                Vec3::new(self.sim.start_x * 0.22, 0.25, -6.5),
            ),
            Phase::Rolling => {
                let bz = self.sim.ball.pos.z;
                let follow_z = (bz + 3.6).clamp(HEAD_PIN_Z + 4.4, BALL_START_Z + 3.8);
                let follow_x = self.sim.ball.pos.x * 0.42;
                let follow_y = 2.15 + ((BALL_START_Z - bz) / 14.0).clamp(0.0, 1.0) * 0.45;
                (
                    Vec3::new(follow_x, follow_y, follow_z),
                    Vec3::new(
                        self.sim.ball.pos.x * 0.25,
                        0.45,
                        (bz - 4.2).max(HEAD_PIN_Z - 1.2),
                    ),
                )
            }
            Phase::Result => (
                Vec3::new(0.65 * (t * 0.45).sin(), 2.40, HEAD_PIN_Z + 4.4),
                Vec3::new(0.0, 0.42, HEAD_PIN_Z - 0.7),
            ),
        };
        let cam_lerp = (1.0 - (-5.4 * frame_dt).exp()).clamp(0.0, 1.0);
        self.cam_pos = self.cam_pos.lerp(desired_pos, cam_lerp);
        self.cam_target = self.cam_target.lerp(desired_target, cam_lerp);

        self.sync_hud();
        self.render();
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
        let standing = self.sim.standing_count();
        let pins_text = if self.scoreboard.is_game_over() {
            format!("Final Score: {}", self.scoreboard.current_total())
        } else {
            format!("Frame {frame}/10 • Elves: {standing}")
        };
        if pins_text != self.last_hud_pins {
            if let Some(el) = &self.hud.pins {
                el.set_text_content(Some(&pins_text));
            }
            self.last_hud_pins = pins_text;
        }

        // Toggle & update the 4-tap timing meter HUD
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
                if let Some(track) = &self.hud.meter_track {
                    track.set_class_name(if stage == TapStage::Power {
                        "meter-track mode-power"
                    } else {
                        "meter-track"
                    });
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
            Phase::Aiming => match self.meter.stage() {
                TapStage::Position => "Tap or Space (1/4) — Lock ball position".to_string(),
                TapStage::Direction => {
                    "Tap or Space (2/4) — Lock aim direction • Esc to step back".to_string()
                }
                TapStage::Spin => {
                    "Tap or Space (3/4) — Lock hook spin • Esc to step back".to_string()
                }
                TapStage::Power => {
                    let pct = (self.meter.current_power() * 100.0).round() as u32;
                    format!("Tap or Space (4/4) — Lock power ({pct}%) & LAUNCH!")
                }
            },
            Phase::Rolling => {
                if self.sim.ball.in_gutter {
                    "Gutter ball! The elves are laughing at you...".to_string()
                } else {
                    "Here it comes!".to_string()
                }
            }
            Phase::Result => match self.last_outcome {
                Some(o) if o.game_over => format!(
                    "GAME OVER! Final Score: {} — Tap or Space to play again!",
                    self.scoreboard.current_total()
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

    fn current_elf_mood(&self) -> ElfMood {
        match self.sim.phase {
            Phase::Rolling => {
                if self.sim.ball.in_gutter {
                    ElfMood::Taunt
                } else if self.sim.ball.pos.z < -4.0 && self.sim.impacts == 0 {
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

    fn render(&self) {
        let dpr = self.window.device_pixel_ratio().clamp(1.0, 2.0);
        let css_w = self.canvas.client_width().max(1) as f64;
        let css_h = self.canvas.client_height().max(1) as f64;
        let target_w = (css_w * dpr).round() as u32;
        let target_h = (css_h * dpr).round() as u32;
        if self.canvas.width() != target_w || self.canvas.height() != target_h {
            self.canvas.set_width(target_w);
            self.canvas.set_height(target_h);
        }

        let aspect = (target_w as f32) / (target_h.max(1) as f32);
        let proj =
            glam::camera::rh::proj::opengl::perspective(52.0_f32.to_radians(), aspect, 0.1, 80.0);
        let view = glam::camera::rh::view::look_at_mat4(self.cam_pos, self.cam_target, Vec3::Y);
        let view_proj = proj * view;

        let sky = [0.06, 0.11, 0.21];
        self.renderer.begin_frame(
            target_w as i32,
            target_h as i32,
            sky,
            view_proj,
            self.cam_pos,
        );

        // Static North Pole alley, candy-cane curbs, pine trees, and lodge arch
        self.renderer
            .draw_mesh(&self.alley_mesh, Mat4::IDENTITY, [1.0, 1.0, 1.0], 0.26, 0.0);

        // Glowing fairy lights
        self.renderer
            .draw_mesh(&self.lights_mesh, Mat4::IDENTITY, [1.0, 1.0, 1.0], 0.1, 0.92);

        let t = self.sim.elapsed;
        let mood = self.current_elf_mood();

        // Ground shadows for active elves & ball
        for elf in &self.sim.elves {
            if elf.removed {
                continue;
            }
            let model = elf_model_matrix(elf, t, mood);
            let mesh = &self.elf_meshes[(elf.variant as usize) % self.elf_meshes.len()];
            self.renderer.draw_shadow(mesh, model, 0.0);
        }
        let ball_model = Mat4::from_rotation_translation(self.sim.ball.rot, self.sim.ball.pos);
        if !self.sim.ball.in_gutter {
            self.renderer.draw_shadow(&self.ball_mesh, ball_model, 0.0);
        }

        // Draw active elves
        for elf in &self.sim.elves {
            if elf.removed {
                continue;
            }
            let model = elf_model_matrix(elf, t, mood);
            let mesh = &self.elf_meshes[(elf.variant as usize) % self.elf_meshes.len()];
            self.renderer
                .draw_mesh(mesh, model, [1.0, 1.0, 1.0], 0.12, 0.0);
        }

        // Draw swirled bowling ball
        self.renderer
            .draw_mesh(&self.ball_mesh, ball_model, [1.0, 1.0, 1.0], 0.65, 0.0);

        // Live 3D diegetic aim / curve / power preview dots during the 4-tap aiming sequence
        if self.sim.phase == Phase::Aiming && !self.scoreboard.is_game_over() {
            let preview_cmd = self.meter.preview_command();
            let stage = self.meter.stage();
            let (dot_count, tint) = match stage {
                TapStage::Position => (6, [0.75, 0.92, 1.0]),
                TapStage::Direction => (15, [1.0, 0.94, 0.55]),
                TapStage::Spin => (16, [0.45, 0.98, 0.72]),
                TapStage::Power => {
                    let count = (6.0 + preview_cmd.power * 11.0).round() as usize;
                    let hot = preview_cmd.power;
                    (count, [1.0, 1.0 - hot * 0.55, 0.25])
                }
            };
            let pts = BowlingSim::predict_preview_points(preview_cmd, dot_count);
            for (idx, pt) in pts.iter().enumerate() {
                let scale = (1.0 - (idx as f32) * 0.035).max(0.45);
                let dot_model =
                    Mat4::from_translation(*pt) * Mat4::from_scale(Vec3::splat(scale));
                self.renderer
                    .draw_mesh(&self.aim_dot_mesh, dot_model, tint, 0.1, 0.92);
            }
        }

        // Ambient drifting snow
        for flake in &self.snow {
            let m = Mat4::from_translation(flake.pos);
            self.renderer
                .draw_mesh(&self.snow_mesh, m, [1.0, 1.0, 1.0], 0.0, 0.75);
        }
    }
}

fn elf_model_matrix(elf: &crate::sim::ElfPin, elapsed: f32, mood: ElfMood) -> Mat4 {
    if !elf.hit && !elf.knocked {
        let base = elf.boots_pos();
        match mood {
            ElfMood::Idle => {
                let bob = ((elapsed * 3.4 + elf.idle_phase).sin() * 0.5 + 0.5) * 0.025;
                let sway = (elapsed * 2.1 + elf.idle_phase).sin() * 0.06;
                let pos = base + Vec3::new(0.0, bob, 0.0);
                let rot = Quat::from_rotation_z(sway);
                Mat4::from_rotation_translation(rot, pos)
            }
            ElfMood::Panic => {
                // Startled jittery shivering & nervous little hops as the ball closes in!
                let hop = ((elapsed * 16.0 + elf.idle_phase).sin().abs()) * 0.065;
                let shiver = (elapsed * 28.0 + elf.idle_phase).sin() * 0.14;
                let pos = base + Vec3::new(0.0, hop, 0.0);
                let rot = Quat::from_rotation_z(shiver);
                Mat4::from_rotation_translation(rot, pos)
            }
            ElfMood::Taunt => {
                // Cheeky celebratory jumping & mocking wiggle after a gutter ball!
                let jump = ((elapsed * 8.5 + elf.idle_phase).sin().abs()) * 0.15;
                let spin = (elapsed * 6.5 + elf.idle_phase).sin() * 0.45;
                let tilt = (elapsed * 8.5 + elf.idle_phase).cos() * 0.14;
                let pos = base + Vec3::new(0.0, jump, 0.0);
                let rot = Quat::from_rotation_y(spin) * Quat::from_rotation_z(tilt);
                Mat4::from_rotation_translation(rot, pos)
            }
        }
    } else {
        elf.render_transform()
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

    // Canvas pointer tap for the 4-tap golf meter & result continuation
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

    // Prevent browser context menu on right-click step-back
    {
        let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
            ev.prevent_default();
        });
        canvas
            .add_event_listener_with_callback("contextmenu", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("contextmenu bind failed: {e:?}"))?;
        cb.forget();
    }

    // Keyboard controls (Space/Enter = tap, Esc = step back, R = new game, M = mute)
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

    // New Game button
    if let Some(btn) = document.get_element_by_id("btn-reset") {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut()>::new(move || {
            st.borrow_mut().new_game();
        });
        btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("reset button bind failed: {e:?}"))?;
        cb.forget();
    }

    // SFX Mute toggle button
    if let Some(btn) = document.get_element_by_id("btn-mute") {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut()>::new(move || {
            st.borrow_mut().toggle_mute();
        });
        btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("mute button bind failed: {e:?}"))?;
        cb.forget();
    }

    // requestAnimationFrame loop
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
