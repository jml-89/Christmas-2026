use std::cell::RefCell;
use std::rc::Rc;

use engine::gl::{GpuMesh, Renderer};
use engine::sim::{DragFlickTracker, FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec2, Vec3};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::scene;
use crate::sim::{BALL_START_Z, BowlingSim, HEAD_PIN_Z, Phase, ThrowCommand};

struct SnowParticle {
    pos: Vec3,
    fall_speed: f32,
    drift_phase: f32,
}

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    hud_pins: Option<HtmlElement>,
    hud_status: Option<HtmlElement>,
    renderer: Renderer,

    // GPU meshes
    alley_mesh: GpuMesh,
    lights_mesh: GpuMesh,
    ball_mesh: GpuMesh,
    elf_meshes: [GpuMesh; 3],
    aim_dot_mesh: GpuMesh,
    snow_mesh: GpuMesh,

    // Simulation & input
    sim: BowlingSim,
    timestep: FixedTimestep,
    flick: DragFlickTracker,
    active_pointer_id: Option<i32>,
    move_left: bool,
    move_right: bool,

    // Camera & ambient visuals
    cam_pos: Vec3,
    cam_target: Vec3,
    snow: Vec<SnowParticle>,
    last_time_ms: Option<f64>,
    last_hud_pins: String,
    last_hud_status: String,
}

impl AppState {
    fn new(window: Window, canvas: HtmlCanvasElement) -> Result<Self, String> {
        let document = window
            .document()
            .ok_or_else(|| "window has no document".to_string())?;
        let hud_pins = document
            .get_element_by_id("hud-pins")
            .and_then(|e| e.dyn_into::<HtmlElement>().ok());
        let hud_status = document
            .get_element_by_id("hud-status")
            .and_then(|e| e.dyn_into::<HtmlElement>().ok());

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

        Ok(Self {
            window,
            canvas,
            hud_pins,
            hud_status,
            renderer,
            alley_mesh,
            lights_mesh,
            ball_mesh,
            elf_meshes,
            aim_dot_mesh,
            snow_mesh,
            sim: BowlingSim::new(2026),
            timestep: FixedTimestep::new(1.0 / 120.0),
            flick: DragFlickTracker::new(),
            active_pointer_id: None,
            move_left: false,
            move_right: false,
            cam_pos: Vec3::new(0.0, 2.15, 4.75),
            cam_target: Vec3::new(0.0, 0.35, -7.0),
            snow,
            last_time_ms: None,
            last_hud_pins: String::new(),
            last_hud_status: String::new(),
        })
    }

    fn reset(&mut self) {
        self.sim.reset_rack();
        self.flick.cancel();
        self.active_pointer_id = None;
    }

    fn pointer_norm(&self, ev: &PointerEvent) -> Vec2 {
        let rect = self.canvas.get_bounding_client_rect();
        let w = rect.width().max(1.0) as f32;
        let h = rect.height().max(1.0) as f32;
        let x = ((ev.client_x() as f32) - (rect.left() as f32)) / w;
        let y = ((ev.client_y() as f32) - (rect.top() as f32)) / h;
        Vec2::new(x.clamp(0.0, 1.0), y.clamp(0.0, 1.0))
    }

    fn on_pointer_down(&mut self, ev: &PointerEvent, time_s: f32) {
        if self.sim.phase == Phase::Result {
            // Clicking canvas on Result quickly resets the rack for the next throw
            self.reset();
            return;
        }
        if self.sim.phase != Phase::Aiming || self.active_pointer_id.is_some() {
            return;
        }
        let norm = self.pointer_norm(ev);
        // Allow lining up across the lane based on where you start your drag horizontally
        let mapped_x = ((norm.x - 0.5) * 2.1).clamp(-0.58, 0.58);
        self.sim.set_start_x(mapped_x);

        self.active_pointer_id = Some(ev.pointer_id());
        self.flick.begin(norm, time_s);
        let _ = self.canvas.set_pointer_capture(ev.pointer_id());
    }

    fn on_pointer_move(&mut self, ev: &PointerEvent, time_s: f32) {
        if self.active_pointer_id != Some(ev.pointer_id()) {
            return;
        }
        let norm = self.pointer_norm(ev);
        self.flick.update(norm, time_s);
    }

    fn on_pointer_up(&mut self, ev: &PointerEvent, time_s: f32) {
        if self.active_pointer_id != Some(ev.pointer_id()) {
            return;
        }
        let norm = self.pointer_norm(ev);
        self.active_pointer_id = None;
        let _ = self.canvas.release_pointer_capture(ev.pointer_id());

        if let Some(preview) = self.flick.end(norm, time_s) {
            self.sim.launch(ThrowCommand {
                start_x: self.sim.start_x,
                power: preview.power,
                aim_angle: preview.aim_angle,
                spin: preview.spin,
            });
        }
    }

    fn on_key(&mut self, key: &str, down: bool) {
        match key {
            "ArrowLeft" | "a" | "A" => self.move_left = down,
            "ArrowRight" | "d" | "D" => self.move_right = down,
            "r" | "R" if down => self.reset(),
            " " | "Enter" if down && self.sim.phase == Phase::Result => self.reset(),
            _ => {}
        }
    }

    fn frame(&mut self, now_ms: f64) {
        let frame_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);

        // Keyboard lateral positioning while aiming
        if self.sim.phase == Phase::Aiming {
            let move_dir = (self.move_right as i32 - self.move_left as i32) as f32;
            if move_dir != 0.0 {
                self.sim.nudge_start_x(move_dir * 1.15 * frame_dt);
            }
        }

        // Fixed-timestep physics update
        let sim = &mut self.sim;
        self.timestep.advance(frame_dt, |dt| sim.step(dt));

        // Update drifting ambient snow
        let t = self.sim.elapsed;
        for flake in &mut self.snow {
            flake.pos.y -= flake.fall_speed * frame_dt;
            flake.pos.x += (t * 0.9 + flake.drift_phase).sin() * 0.35 * frame_dt;
            if flake.pos.y < 0.05 {
                flake.pos.y = 7.4;
            }
        }

        // Smooth follow camera
        let (desired_pos, desired_target) = match self.sim.phase {
            Phase::Aiming => (
                Vec3::new(self.sim.start_x * 0.45, 2.15, 4.75),
                Vec3::new(self.sim.start_x * 0.25, 0.35, -7.0),
            ),
            Phase::Rolling => {
                let bz = self.sim.ball.pos.z;
                let follow_z = (bz + 3.6).clamp(HEAD_PIN_Z + 4.4, BALL_START_Z + 3.4);
                let follow_x = self.sim.ball.pos.x * 0.42;
                let follow_y = 2.15 + ((BALL_START_Z - bz) / 14.0).clamp(0.0, 1.0) * 0.45;
                (
                    Vec3::new(follow_x, follow_y, follow_z),
                    Vec3::new(self.sim.ball.pos.x * 0.25, 0.45, (bz - 4.2).max(HEAD_PIN_Z - 1.2)),
                )
            }
            Phase::Result => (
                Vec3::new(0.65 * (t * 0.45).sin(), 2.45, HEAD_PIN_Z + 4.5),
                Vec3::new(0.0, 0.42, HEAD_PIN_Z - 0.8),
            ),
        };
        let cam_lerp = (1.0 - (-5.2 * frame_dt).exp()).clamp(0.0, 1.0);
        self.cam_pos = self.cam_pos.lerp(desired_pos, cam_lerp);
        self.cam_target = self.cam_target.lerp(desired_target, cam_lerp);

        self.sync_hud();
        self.render();
    }

    fn sync_hud(&mut self) {
        let standing = self.sim.standing_count();
        let knocked = self.sim.knocked_count();
        let pins_text = format!("Elves: {standing} / 10");
        if pins_text != self.last_hud_pins {
            if let Some(el) = &self.hud_pins {
                el.set_text_content(Some(&pins_text));
            }
            self.last_hud_pins = pins_text;
        }

        let status_text = match self.sim.phase {
            Phase::Aiming => {
                if let Some(p) = self.flick.preview() {
                    if p.is_valid_throw {
                        let spin_label = if p.spin < -0.18 {
                            "Left Hook"
                        } else if p.spin > 0.18 {
                            "Right Hook"
                        } else {
                            "Straight"
                        };
                        format!(
                            "Power: {}% • {} — Release to launch!",
                            (p.power * 100.0).round() as u32,
                            spin_label
                        )
                    } else {
                        "Drag UP toward the elves to build power...".to_string()
                    }
                } else {
                    "Click & drag UP to flick (curl for spin) • A/D to slide • R to reset"
                        .to_string()
                }
            }
            Phase::Rolling => {
                if self.sim.ball.in_gutter {
                    "Gutter ball! The elves are safe this time...".to_string()
                } else {
                    "Here it comes!".to_string()
                }
            }
            Phase::Result => {
                if knocked == 10 {
                    "STRIKE! All 10 elves bowled over! Click anywhere or press R for a fresh rack."
                        .to_string()
                } else if knocked == 0 {
                    "0 / 10 elves knocked — Gutter Ball! Click anywhere or press R to try again."
                        .to_string()
                } else {
                    format!(
                        "{knocked} / 10 elves knocked down! Click anywhere or press R for a fresh rack."
                    )
                }
            }
        };

        if status_text != self.last_hud_status {
            if let Some(el) = &self.hud_status {
                el.set_text_content(Some(&status_text));
            }
            self.last_hud_status = status_text;
        }
    }

    fn render(&self) {
        // Resize backing buffer to match CSS pixels * DPR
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

        // Static North Pole lane & trees (waxed wood catches gentle specular sheen)
        self.renderer
            .draw_mesh(&self.alley_mesh, Mat4::IDENTITY, [1.0, 1.0, 1.0], 0.26, 0.0);

        // Glowing fairy lights
        self.renderer
            .draw_mesh(&self.lights_mesh, Mat4::IDENTITY, [1.0, 1.0, 1.0], 0.1, 0.92);

        // Ground shadows for elves & ball on the lane surface
        let t = self.sim.elapsed;
        for elf in &self.sim.elves {
            let model = elf_model_matrix(elf, t);
            let mesh = &self.elf_meshes[(elf.variant as usize) % self.elf_meshes.len()];
            self.renderer.draw_shadow(mesh, model, 0.0);
        }
        let ball_model = Mat4::from_rotation_translation(self.sim.ball.rot, self.sim.ball.pos);
        if !self.sim.ball.in_gutter {
            self.renderer.draw_shadow(&self.ball_mesh, ball_model, 0.0);
        }

        // Draw elves
        for elf in &self.sim.elves {
            let model = elf_model_matrix(elf, t);
            let mesh = &self.elf_meshes[(elf.variant as usize) % self.elf_meshes.len()];
            self.renderer
                .draw_mesh(mesh, model, [1.0, 1.0, 1.0], 0.12, 0.0);
        }

        // Draw glossy swirled bowling ball
        self.renderer
            .draw_mesh(&self.ball_mesh, ball_model, [1.0, 1.0, 1.0], 0.65, 0.0);

        // Live curved drag-flick aim preview dots while dragging
        if self.sim.phase == Phase::Aiming {
            if let Some(preview) = self.flick.preview() {
                if preview.is_valid_throw {
                    let pts = BowlingSim::predict_preview_points(
                        ThrowCommand {
                            start_x: self.sim.start_x,
                            power: preview.power,
                            aim_angle: preview.aim_angle,
                            spin: preview.spin,
                        },
                        16,
                    );
                    for (idx, pt) in pts.iter().enumerate() {
                        let scale = 1.0 - (idx as f32) * 0.035;
                        let dot_model =
                            Mat4::from_translation(*pt) * Mat4::from_scale(Vec3::splat(scale));
                        self.renderer
                            .draw_mesh(&self.aim_dot_mesh, dot_model, [1.0, 0.95, 0.6], 0.1, 0.9);
                    }
                }
            }
        }

        // Drifting ambient snowflakes
        for flake in &self.snow {
            let m = Mat4::from_translation(flake.pos);
            self.renderer
                .draw_mesh(&self.snow_mesh, m, [1.0, 1.0, 1.0], 0.0, 0.75);
        }
    }
}

fn elf_model_matrix(elf: &crate::sim::ElfPin, elapsed: f32) -> Mat4 {
    if !elf.hit && !elf.knocked {
        // Playful idle holiday bounce & sway while waiting for the ball
        let bob = ((elapsed * 3.4 + elf.idle_phase).sin() * 0.5 + 0.5) * 0.025;
        let sway = (elapsed * 2.1 + elf.idle_phase).sin() * 0.06;
        let pos = elf.pos + Vec3::new(0.0, bob, 0.0);
        let rot = Quat::from_rotation_z(sway);
        Mat4::from_rotation_translation(rot, pos)
    } else {
        Mat4::from_rotation_translation(elf.rot, elf.pos)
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

    let now_sec = {
        let perf = perf.clone();
        move || perf.as_ref().map(|p| (p.now() * 0.001) as f32).unwrap_or(0.0)
    };

    // Pointer events for drag-flick aiming
    {
        let st = Rc::clone(&state);
        let now_sec = now_sec.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            ev.prevent_default();
            st.borrow_mut().on_pointer_down(&ev, now_sec());
        });
        canvas
            .add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointerdown bind failed: {e:?}"))?;
        cb.forget();
    }
    {
        let st = Rc::clone(&state);
        let now_sec = now_sec.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            st.borrow_mut().on_pointer_move(&ev, now_sec());
        });
        canvas
            .add_event_listener_with_callback("pointermove", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointermove bind failed: {e:?}"))?;
        cb.forget();
    }
    {
        let st = Rc::clone(&state);
        let now_sec = now_sec.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            st.borrow_mut().on_pointer_up(&ev, now_sec());
        });
        canvas
            .add_event_listener_with_callback("pointerup", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointerup bind failed: {e:?}"))?;
        cb.forget();
    }
    {
        let st = Rc::clone(&state);
        let now_sec = now_sec.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            st.borrow_mut().on_pointer_up(&ev, now_sec());
        });
        canvas
            .add_event_listener_with_callback("pointercancel", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("pointercancel bind failed: {e:?}"))?;
        cb.forget();
    }

    // Keyboard controls (A/D / Arrows to slide, R / Space to reset)
    {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
            st.borrow_mut().on_key(&ev.key(), true);
        });
        window
            .add_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("keydown bind failed: {e:?}"))?;
        cb.forget();
    }
    {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
            st.borrow_mut().on_key(&ev.key(), false);
        });
        window
            .add_event_listener_with_callback("keyup", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("keyup bind failed: {e:?}"))?;
        cb.forget();
    }

    // Reset Rack button
    if let Some(btn) = document.get_element_by_id("btn-reset") {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut()>::new(move || {
            st.borrow_mut().reset();
        });
        btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("reset button bind failed: {e:?}"))?;
        cb.forget();
    }

    // requestAnimationFrame loop
    let raf_cell: Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>> = Rc::new(RefCell::new(None));
    let raf_clone = Rc::clone(&raf_cell);
    let win_loop = window.clone();
    let st_loop = Rc::clone(&state);

    *raf_cell.borrow_mut() = Some(Closure::new(move |now_ms: f64| {
        st_loop.borrow_mut().frame(now_ms);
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
