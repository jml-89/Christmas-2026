use std::f32::consts::TAU;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use engine::ui::{App, Node, Page, PopupLook, Popups, Projector, Store};
use glam::{Mat4, Quat, Vec2, Vec3};
use web_sys::{KeyboardEvent, PointerEvent};

use crate::scene;
use crate::sim::{DECK_Y, GiftKind, GiftState, MAX_TILT, Mode, PIVOT, Phase, PreviewOutcome, SleighEvent, SleighSim};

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

struct GpuGuides {
    dash_outer: GpuMesh,
    dash_inner: GpuMesh,
    target_outer: GpuMesh,
    target_inner: GpuMesh,
}

struct Hud {
    pins: Node,
    status: Node,
    popups: Node,
    mode_btn: Node,
    results: Node,
    mute_btn: Node,
}

const CONFETTI: [[f32; 3]; 5] = [
    [1.0, 0.24, 0.30],
    [1.0, 0.82, 0.22],
    [0.20, 0.92, 0.54],
    [0.42, 0.86, 1.0],
    [1.0, 0.98, 0.92],
];
const SNOW_PUFF: [[f32; 3]; 2] = [[0.95, 0.98, 1.0], [0.78, 0.88, 1.0]];

fn kind_index(kind: GiftKind) -> usize {
    GiftKind::ALL.iter().position(|k| *k == kind).unwrap_or(0)
}

struct AppState {
    page: Page,
    store: Store,
    hud: Hud,
    renderer: Renderer,
    audio: SynthAudio,

    world_mesh: GpuMesh,
    sky_mesh: GpuMesh,
    sleigh_mesh: GpuMesh,
    gift_meshes: Vec<GpuMesh>,
    hook_mesh: GpuMesh,
    cable_mesh: GpuMesh,
    trolley_mesh: GpuMesh,
    rail_mesh: GpuMesh,
    guides: GpuGuides,
    snow_mesh: GpuMesh,
    spark_mesh: GpuMesh,

    sim: SleighSim,
    best_scores: [Option<u32>; 3],
    new_best: bool,
    runs: u64,
    briefing: bool,
    timestep: FixedTimestep,
    last_tap_ms: f64,
    last_time_ms: Option<f64>,
    finished_at_ms: f64,

    /// Demo autopilot (toggle with A): a cautious elf works the crane.
    autopilot: bool,
    cam_top: f32,
    cam_shake: f32,
    snow: Vec<SnowParticle>,
    sparks: Vec<Spark>,
    popups: Popups,
    fx_rng: Rng,
}

impl AppState {
    fn new(page: &Page) -> Result<Self, String> {
        let mut hud = Hud {
            pins: page.node("hud-pins"),
            status: page.node("hud-status"),
            popups: page.node("hud-bubbles"),
            mode_btn: page.node("btn-alley"),
            results: page.node("hud-scoreboard"),
            mute_btn: page.node("btn-mute"),
        };
        page.node("btn-reset").text("Restart");
        hud.results.attr("aria-label", "Run results");

        let renderer = Renderer::from_canvas(&page.canvas)?;
        let sim = SleighSim::with_rolled_orders(Mode::Classic, run_seed(0));

        let mut gift_meshes = Vec::with_capacity(GiftKind::ALL.len());
        for kind in GiftKind::ALL {
            gift_meshes.push(renderer.upload_mesh(&scene::build_gift(kind))?);
        }
        let g = scene::build_guides();
        let guides = GpuGuides {
            dash_outer: renderer.upload_mesh(&g.dash_outer)?,
            dash_inner: renderer.upload_mesh(&g.dash_inner)?,
            target_outer: renderer.upload_mesh(&g.target_outer)?,
            target_inner: renderer.upload_mesh(&g.target_inner)?,
        };

        let mut snow_rng = Rng::new(2026_1225);
        let mut snow = Vec::with_capacity(190);
        for _ in 0..190 {
            snow.push(SnowParticle {
                pos: Vec3::new(
                    snow_rng.range_f32(-24.0, 24.0),
                    snow_rng.range_f32(0.0, 34.0),
                    snow_rng.range_f32(-9.0, 9.0),
                ),
                fall_speed: snow_rng.range_f32(0.8, 1.9),
                drift_phase: snow_rng.range_f32(0.0, TAU),
            });
        }

        let store = page.store();
        let best_scores = Mode::ALL.map(|m| store.get(m.storage_key()));

        let mut state = Self {
            world_mesh: renderer.upload_mesh(&scene::build_world())?,
            sky_mesh: renderer.upload_mesh(&scene::build_sky())?,
            sleigh_mesh: renderer.upload_mesh(&scene::build_sleigh())?,
            hook_mesh: renderer.upload_mesh(&scene::build_hook())?,
            cable_mesh: renderer.upload_mesh(&scene::build_cable())?,
            trolley_mesh: renderer.upload_mesh(&scene::build_trolley())?,
            rail_mesh: renderer.upload_mesh(&scene::build_rail())?,
            snow_mesh: renderer.upload_mesh(&scene::build_snowflake())?,
            spark_mesh: renderer.upload_mesh(&scene::build_spark())?,
            page: page.clone(),
            store,
            hud,
            renderer,
            audio: SynthAudio::new(),
            gift_meshes,
            guides,
            cam_top: sim.hook_y + 3.4,
            sim,
            best_scores,
            new_best: false,
            runs: 0,
            briefing: false,
            timestep: FixedTimestep::new(1.0 / 120.0),
            last_tap_ms: -1000.0,
            last_time_ms: None,
            finished_at_ms: 0.0,
            autopilot: false,
            cam_shake: 0.0,
            snow,
            sparks: Vec::with_capacity(260),
            popups: Popups::new(8),
            fx_rng: Rng::new(2026_888),
        };
        state.sync_mode_button();
        state.show_briefing();
        Ok(state)
    }

    fn select_mode(&mut self, mode: Mode) {
        self.runs += 1;
        self.sim = SleighSim::with_rolled_orders(mode, run_seed(self.runs));
        self.cam_shake = 0.0;
        self.new_best = false;
        self.sparks.clear();
        self.popups.clear();
        self.timestep.reset();
        self.sync_mode_button();
        self.show_briefing();
    }

    /// The night's orders stay on screen until the first gift leaves the hook.
    fn show_briefing(&mut self) {
        self.briefing = true;
        let o = self.sim.orders;
        self.hud.results.html(&format!(
            "<div class=\"result-card\"><div class=\"result-new\">TONIGHT'S ORDERS</div>\
             <div>{}</div><div>{}</div>\
             <div class=\"result-score\">{}</div><div>{}</div>\
             <div>Plan your pile, then tap — the hook waits for your first drop.</div></div>",
            o.sack_line(),
            o.wind_line(),
            o.bounty.name(),
            o.bounty.blurb(),
        ));
    }

    fn cycle_mode(&mut self) {
        self.select_mode(self.sim.mode.next());
    }

    fn restart(&mut self) {
        self.select_mode(self.sim.mode);
    }

    fn sync_mode_button(&mut self) {
        let mode = self.sim.mode;
        self.hud.mode_btn.text(&format!("Mode: {} ▸", mode.name()));
        self.hud.mode_btn.attr(
            "title",
            &format!("{} — Click or press 1-3 to switch mode", mode.subtitle()),
        );
    }

    fn toggle_mute(&mut self) {
        let muted = self.audio.toggle_mute();
        self.hud.mute_btn.text(if muted { "SFX: OFF" } else { "SFX: ON" });
    }

    fn handle_primary_tap(&mut self, now_ms: f64) {
        if now_ms - self.last_tap_ms < 60.0 {
            return;
        }
        self.last_tap_ms = now_ms;
        self.audio.unlock();

        match self.sim.phase {
            Phase::Playing => {
                let _ = self.sim.drop_gift();
            }
            Phase::Collapsing => {}
            Phase::Finished => {
                // Brief guard so a frantic last tap doesn't skip the results.
                if now_ms - self.finished_at_ms > 900.0 {
                    self.restart();
                    self.audio.play_meter_lock(0);
                }
            }
        }
    }

    fn on_key_down(&mut self, ev: &KeyboardEvent, now_ms: f64) {
        if ev.repeat() {
            return;
        }
        match ev.key().as_str() {
            " " | "Enter" | "ArrowDown" => {
                ev.prevent_default();
                self.handle_primary_tap(now_ms);
            }
            "1" => self.select_mode(Mode::Classic),
            "2" => self.select_mode(Mode::Blizzard),
            "3" => self.select_mode(Mode::HeavyHaul),
            "n" | "N" => self.cycle_mode(),
            "r" | "R" => self.restart(),
            "m" | "M" => self.toggle_mute(),
            "a" | "A" => self.autopilot = !self.autopilot,
            _ => {}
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
            if self.sparks.len() >= 280 {
                self.sparks.remove(0);
            }
            let ang = self.fx_rng.range_f32(0.0, TAU);
            let spd = self.fx_rng.range_f32(0.35, 1.0) * speed;
            let life = self.fx_rng.range_f32(0.5, 1.2);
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

    fn handle_events(&mut self, now_ms: f64) {
        for ev in self.sim.drain_events() {
            match ev {
                SleighEvent::Dropped => {
                    self.audio.play_gift_drop();
                    if self.briefing {
                        self.briefing = false;
                        self.hud.results.html("");
                    }
                }
                SleighEvent::Slipped => {
                    if let Some((_, pos)) = self.sim.gifts.last().map(|g| (g.id, g.pos)) {
                        self.popups
                            .push(Vec3::new(pos.x, pos.y, 0.6), "Slipped!", "score-pop tone-miss", 0.9);
                    }
                }
                SleighEvent::Landed {
                    pos,
                    speed,
                    points,
                    perfect,
                    combo,
                    heavy,
                } => {
                    let p = Vec3::new(pos.x, pos.y, 0.6);
                    let intensity = (speed / 12.0).clamp(0.2, 1.0);
                    self.audio.play_wood_thump(if heavy { 1.0 } else { intensity });
                    if perfect {
                        self.audio.play_chimney_chime(combo.saturating_sub(1), true);
                        self.spawn_sparks(p, 22 + 6 * combo.min(5) as usize, &CONFETTI, 4.6, 3.0, 9.0);
                    } else {
                        self.spawn_sparks(p, 8, &SNOW_PUFF, 2.4, 0.8, 8.0);
                    }
                    if heavy {
                        self.cam_shake = (self.cam_shake + 0.14).min(0.24);
                    }
                    let label = if perfect && combo > 1 {
                        format!("Perfect ×{combo}")
                    } else if perfect {
                        "Perfect!".to_string()
                    } else if heavy {
                        "THUD".to_string()
                    } else {
                        "Stacked".to_string()
                    };
                    self.popups.push(
                        p + Vec3::Y * 0.7,
                        format!("+{points}<small>{label}</small>"),
                        if perfect { "score-pop tone-big" } else { "score-pop" },
                        1.4,
                    );
                }
                SleighEvent::Settled { pos, speed } => {
                    self.audio.play_wood_thump((speed / 12.0).clamp(0.15, 0.8));
                    self.spawn_sparks(Vec3::new(pos.x, pos.y, 0.6), 5, &SNOW_PUFF, 2.0, 0.6, 8.0);
                }
                SleighEvent::Clipped { pos } => {
                    self.audio.play_bumper_boing(0.6);
                    let p = Vec3::new(pos.x, pos.y, 0.6);
                    self.spawn_sparks(p, 8, &[[1.0, 0.82, 0.22], [0.95, 0.98, 1.0]], 3.0, 1.0, 8.0);
                    self.popups.push(p, "Clipped the edge!", "score-pop tone-miss", 0.9);
                }
                SleighEvent::Toppled { pos } => {
                    self.audio.play_elf_panic(self.fx_rng.range_f32(-0.4, 0.4));
                    self.popups
                        .push(Vec3::new(pos.x, pos.y + 0.6, 0.6), "Whoa!", "score-pop tone-miss", 0.9);
                }
                SleighEvent::Lost { pos, lives_left } => {
                    self.audio.play_snow_plop();
                    let p = Vec3::new(pos.x, 0.3, 0.6);
                    self.spawn_sparks(p, 16, &SNOW_PUFF, 3.4, 1.6, 9.0);
                    self.cam_shake = (self.cam_shake + 0.08).min(0.24);
                    let text = match lives_left {
                        0 => "Avalanche!".to_string(),
                        1 => "Lost! Last chance…".to_string(),
                        n => format!("Lost! {n} spills left"),
                    };
                    self.popups.push(p + Vec3::Y * 1.0, text, "score-pop tone-miss", 1.4);
                }
                SleighEvent::Finished { score } => {
                    self.finished_at_ms = now_ms;
                    let idx = self.sim.mode as usize;
                    self.new_best = score > 0 && self.best_scores[idx].map(|b| score > b).unwrap_or(true);
                    if self.new_best {
                        self.best_scores[idx] = Some(score);
                        self.store.set(self.sim.mode.storage_key(), score);
                    }
                    self.audio.play_fanfare(if self.new_best {
                        FanfareKind::Strike
                    } else {
                        FanfareKind::GameOver
                    });
                    if self.new_best {
                        let c = Vec3::new(0.0, self.cam_top * 0.6, 1.0);
                        self.spawn_sparks(c, 70, &CONFETTI, 9.0, 3.0, 6.0);
                    }
                    self.show_results();
                }
            }
        }
    }

    fn show_results(&mut self) {
        let height = self.sim.best_height;
        let verdict = if height >= 12.0 {
            "A teetering tower of legend — the reindeer are speechless!"
        } else if height >= 7.0 {
            "A mighty heap! Santa will need a bigger sleigh."
        } else if height >= 3.5 {
            "A respectable load before greed got the better of you."
        } else {
            "The elves are still digging gifts out of the snow…"
        };
        let best_line = if self.new_best {
            "<div class=\"result-new\">New best score!</div>".to_string()
        } else {
            match self.best_scores[self.sim.mode as usize] {
                Some(b) => format!("<div>Best: {b}</div>"),
                None => String::new(),
            }
        };
        self.hud.results.html(&format!(
            "<div class=\"result-card\"><div class=\"result-stars\">AVALANCHE!</div>\
             <div>{verdict}</div>\
             <div class=\"result-score\">Score {} • {} gifts • {:.1} m high</div>\
             {best_line}\
             <div>Best perfect streak: ×{}</div></div>",
            self.sim.score, self.sim.landed, height, self.sim.best_combo,
        ));
    }

    fn frame(&mut self, now_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);

        if self.autopilot && self.sim.safe_to_drop() {
            self.sim.drop_gift();
        }
        let sim = &mut self.sim;
        self.timestep.advance(raw_dt, |dt| sim.step(dt));
        self.handle_events(now_ms);

        let t = self.sim.elapsed;
        let wind = self.sim.wind();

        // Camera frames everything from the snow up to the crane gantry.
        let desired_top = self.sim.hook_y + 3.4;
        let k = (1.0 - (-2.6 * raw_dt).exp()).clamp(0.0, 1.0);
        self.cam_top += (desired_top - self.cam_top) * k;
        self.cam_shake = (self.cam_shake - raw_dt * 0.9).max(0.0);

        let ceiling = self.cam_top + 4.0;
        for flake in &mut self.snow {
            flake.pos.y -= flake.fall_speed * raw_dt;
            flake.pos.x += ((t * 0.8 + flake.drift_phase).sin() * 0.4 + wind * 1.4) * raw_dt;
            if flake.pos.y < 0.05 {
                flake.pos.y = ceiling;
            }
            if flake.pos.x > 24.0 {
                flake.pos.x -= 48.0;
            } else if flake.pos.x < -24.0 {
                flake.pos.x += 48.0;
            }
        }
        for p in &mut self.sparks {
            p.ttl -= raw_dt;
            p.vel.y -= p.gravity * raw_dt;
            p.pos += p.vel * raw_dt;
        }
        self.sparks.retain(|p| p.ttl > 0.0 && p.pos.y > -0.2);
        self.popups.tick(raw_dt);

        self.sync_hud(now_ms);
        let cam = self.render();
        self.sync_popups(&cam);
    }

    fn sync_hud(&mut self, now_ms: f64) {
        let best_str = self.best_scores[self.sim.mode as usize]
            .map(|b| b.to_string())
            .unwrap_or_else(|| "—".to_string());
        let pins_text = format!(
            "{} • Gifts: {} • Score: {} (Best: {best_str})",
            self.sim.orders.summary(),
            self.sim.landed,
            self.sim.score,
        );
        self.hud.pins.text(&pins_text);

        let status_text = match self.sim.phase {
            Phase::Playing => {
                let w = self.sim.wind();
                let wind_str = if let Some(dir) = self.sim.gust_warning() {
                    format!("Gust incoming {}!", if dir > 0.0 { "→" } else { "←" })
                } else if w.abs() < 0.3 {
                    "Wind: calm".to_string()
                } else {
                    let n = if w.abs() > 2.6 {
                        3
                    } else if w.abs() > 1.2 {
                        2
                    } else {
                        1
                    };
                    let arrow = if w > 0.0 { "→" } else { "←" };
                    format!("Wind: {}", arrow.repeat(n))
                };
                let spills = "●".repeat(self.sim.lives_left() as usize)
                    + &"○".repeat(self.sim.lost.min(self.sim.lives) as usize);
                // Compact stats live here too: the top bar subtitle is hidden on phones.
                let grip = match self.sim.grip_fraction() {
                    Some(f) => {
                        let n = (f * 5.0).ceil() as usize;
                        format!("Grip {}{} • ", "▮".repeat(n), "▯".repeat(5 - n))
                    }
                    None => String::new(),
                };
                format!(
                    "{grip}{wind_str} • Spills {spills} • {} pts • Next: {}",
                    self.sim.score,
                    self.sim.next_kind.spec().name,
                )
            }
            Phase::Collapsing => "AVALANCHE!".to_string(),
            Phase::Finished => {
                if now_ms - self.finished_at_ms > 900.0 {
                    "Tap, Space, or R to load a fresh sleigh!".to_string()
                } else {
                    "Ho ho… oh no.".to_string()
                }
            }
        };
        self.hud.status.text(&status_text);
    }

    fn sync_popups(&mut self, cam: &Projector) {
        let mut html = String::new();
        self.popups
            .write_within(&mut html, cam, PopupLook::rise(1.5), 60.0, 70.0, 90.0);
        self.hud.popups.html(&html);
    }

    fn render(&mut self) -> Projector {
        let vp = self.page.fit_canvas();

        let t = self.sim.elapsed;
        let wind = self.sim.wind();
        let tilt = self.sim.tilt;
        let shake = if self.cam_shake > 0.002 {
            Vec3::new(
                (t * 58.0).sin() * self.cam_shake,
                (t * 49.0).cos() * self.cam_shake * 0.8,
                0.0,
            )
        } else {
            Vec3::ZERO
        };

        // Fit the whole scene (snow to gantry) vertically, and the deck horizontally on
        // narrow portrait screens. Very tall piles scroll the base off the bottom.
        let aspect = vp.aspect();
        let fov = 46.0_f32.to_radians();
        let half_tan = (fov * 0.5).tan();
        let view_h = (self.cam_top + 0.9).clamp(9.0, 30.0).max(11.5 / aspect);
        let dist = view_h * 0.5 / half_tan;
        // Spare vertical room (portrait phones) is split so the yard sits a little low.
        let slack = (view_h - (self.cam_top + 0.9)).max(0.0);
        let centre_y = (self.cam_top - view_h * 0.5).max(view_h * 0.5 - 0.9 - slack * 0.45);
        let cam_pos = Vec3::new(0.0, centre_y + 0.8, dist) + shake;
        let cam_target = Vec3::new(0.0, centre_y, 0.0) + shake * 0.4;
        let proj = glam::camera::rh::proj::opengl::perspective(fov, aspect, 0.1, 190.0);
        let view = glam::camera::rh::view::look_at_mat4(cam_pos, cam_target, Vec3::Y);
        let view_proj = proj * view;

        let hook_x = self.sim.crane_x();
        let hook_y = self.sim.hook_y;
        let stack_mid = DECK_Y + self.sim.stack_height() * 0.5;

        let env = LightingEnv {
            clear_color: [0.035, 0.06, 0.16],
            fog_color: [0.07, 0.11, 0.24],
            light_dir: Vec3::new(-0.36, 0.78, 0.56).normalize(),
            key_color: [0.88, 0.92, 1.04],
            sky_color: [0.42, 0.58, 0.92],
            ground_color: [0.22, 0.28, 0.46],
            point_pos: [
                Vec3::new(-9.0, 1.6, -4.6),
                Vec3::new(hook_x, hook_y + 0.4, 1.6),
                Vec3::new(-3.4, stack_mid, 2.6),
                Vec3::new(3.4, stack_mid, 2.6),
            ],
            point_col: [
                [1.1, 0.74, 0.36],
                [0.9, 0.62, 0.34],
                [0.34, 0.26, 0.18],
                [0.34, 0.26, 0.18],
            ],
        };
        self.renderer
            .begin_frame_env(vp.width as i32, vp.height as i32, &env, view_proj, cam_pos);

        let white = [1.0, 1.0, 1.0];
        self.renderer
            .draw_mesh(&self.world_mesh, Mat4::IDENTITY, white, 0.22, 0.0);
        let twinkle = 0.9 + 0.1 * (t * 2.2).sin();
        self.renderer
            .draw_mesh(&self.sky_mesh, Mat4::IDENTITY, [twinkle, twinkle, twinkle], 0.0, 1.0);

        // The sleigh rocks about its deck pivot (positive tilt dips the +x side).
        let sleigh = Mat4::from_translation(Vec3::new(PIVOT.x, PIVOT.y, 0.0)) * Mat4::from_rotation_z(-tilt);
        self.renderer.draw_shadow(&self.sleigh_mesh, sleigh, 0.24);
        let strain = (tilt.abs() / MAX_TILT).clamp(0.0, 1.0);
        self.renderer.draw_mesh(
            &self.sleigh_mesh,
            sleigh,
            [1.0, 1.0 - 0.25 * strain, 1.0 - 0.25 * strain],
            0.5,
            0.06,
        );

        // Gifts: stacked, tumbling and buried.
        for g in &self.sim.gifts {
            let mesh = &self.gift_meshes[kind_index(g.kind)];
            let z = ((g.id as f32) * 1.9).sin() * 0.16;
            let (pos, angle, tint, emissive) = match g.state {
                GiftState::Resting => (g.pos, g.angle, white, 0.10),
                GiftState::Falling => (g.pos, g.angle, white, 0.22),
                GiftState::Lost => (Vec2::new(g.pos.x, g.pos.y - 0.12), g.angle, [0.62, 0.68, 0.82], 0.0),
            };
            let m = Mat4::from_translation(Vec3::new(pos.x, pos.y, z)) * Mat4::from_rotation_z(angle);
            if g.state != GiftState::Resting && pos.y < 4.0 {
                self.renderer.draw_shadow(mesh, m, 0.24);
            }
            let spec = if g.kind == GiftKind::IceBlock { 0.95 } else { 0.4 };
            self.renderer.draw_mesh(mesh, m, tint, spec, emissive);
        }

        // Candy-cane gantry crane
        let rail_y = hook_y + 2.3;
        let rail =
            Mat4::from_translation(Vec3::new(0.0, rail_y + 0.3, 0.0)) * Mat4::from_scale(Vec3::new(30.0, 1.0, 1.0));
        self.renderer.draw_mesh(&self.rail_mesh, rail, white, 0.5, 0.12);
        let trolley = Mat4::from_translation(Vec3::new(hook_x, rail_y, 0.0));
        self.renderer.draw_mesh(&self.trolley_mesh, trolley, white, 0.4, 0.1);
        let hook_origin = Vec3::new(hook_x, hook_y - 0.14, 0.0);
        let cable = Mat4::from_translation(hook_origin + Vec3::new(-0.2, 0.7, 0.0))
            * Mat4::from_scale(Vec3::new(1.0, rail_y - hook_origin.y - 0.7, 1.0));
        self.renderer.draw_mesh(&self.cable_mesh, cable, white, 0.3, 0.1);
        self.renderer
            .draw_mesh(&self.hook_mesh, Mat4::from_translation(hook_origin), white, 0.6, 0.12);
        if let Some((kind, pos)) = self.sim.held_pos() {
            // The gift starts to wriggle loose as the hook's grip runs out.
            let slip = self.sim.grip_fraction().map_or(0.0, |f| (1.0 - f * 4.0).max(0.0));
            let sway = -self.sim.crane_vx() * 0.02 + (t * 38.0).sin() * 0.16 * slip;
            let m = Mat4::from_translation(Vec3::new(pos.x, pos.y, 0.0)) * Mat4::from_rotation_z(sway);
            self.renderer
                .draw_mesh(&self.gift_meshes[kind_index(kind)], m, white, 0.4, 0.2);
        }

        // Confetti & snow puffs
        for p in &self.sparks {
            let frac = (p.ttl / p.max_ttl).clamp(0.0, 1.0);
            let s = p.scale * (0.3 + 0.7 * frac);
            let rot = Quat::from_euler(glam::EulerRot::YXZ, t * 7.0 + p.spin_phase, t * 5.0 + p.spin_phase, 0.0);
            let m = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, p.pos);
            self.renderer.draw_mesh(&self.spark_mesh, m, p.color, 0.1, 0.8);
        }

        // Falling snow, streaked sideways by gusts
        let streak = Vec3::new(1.0 + wind.abs() * 0.9, 1.0, 1.0);
        for flake in &self.snow {
            let m = Mat4::from_translation(flake.pos) * Mat4::from_scale(streak);
            self.renderer.draw_mesh(&self.snow_mesh, m, [0.96, 0.98, 1.0], 0.0, 0.8);
        }

        // Drop line: predicted fall + landing marker (green = it'll stay, gold = perfect,
        // amber = clips an edge, red = straight into the snow).
        if let Some(preview) = self.sim.predict_drop() {
            let tint = match preview.outcome {
                PreviewOutcome::Rest(true) => [1.0, 0.86, 0.30],
                PreviewOutcome::Rest(false) => [0.30, 1.0, 0.48],
                PreviewOutcome::Clip => [1.0, 0.58, 0.18],
                PreviewOutcome::Miss => [1.0, 0.30, 0.30],
            };
            let pts = &preview.points;
            for i in 1..pts.len().saturating_sub(1) {
                if i % 2 == 0 {
                    continue;
                }
                let (p0, p1): (Vec2, Vec2) = (pts[i], pts[i + 1]);
                let delta = p1 - p0;
                let len = delta.length();
                if len < 0.05 {
                    continue;
                }
                let mid = (p0 + p1) * 0.5;
                let m = Mat4::from_translation(Vec3::new(mid.x, mid.y, 0.7))
                    * Mat4::from_rotation_z(delta.y.atan2(delta.x))
                    * Mat4::from_scale(Vec3::new(len.min(0.5), 1.0, 1.0));
                self.renderer.draw_overlay(&self.guides.dash_outer, m, white, 0.5);
                self.renderer.draw_overlay(&self.guides.dash_inner, m, tint, 0.98);
            }
            if let (Some(end), Some(kind)) = (pts.last(), self.sim.held) {
                let good = matches!(preview.outcome, PreviewOutcome::Rest(_));
                let s = if good {
                    1.2 + 0.15 * (t * 12.0).sin()
                } else {
                    1.0 + 0.08 * (t * 6.0).sin()
                };
                let m = Mat4::from_translation(Vec3::new(end.x, end.y - kind.spec().h * 0.5, 0.7))
                    * Mat4::from_scale(Vec3::splat(s));
                self.renderer.draw_overlay(&self.guides.target_outer, m, white, 0.5);
                self.renderer.draw_overlay(&self.guides.target_inner, m, tint, 0.98);
            }
        }

        vp.projector(view_proj)
    }
}

fn run_seed(runs: u64) -> u64 {
    (js_sys::Date::now() as u64) ^ runs.wrapping_mul(0x9E37_79B9) ^ 0x51E1_6400
}

pub fn run() -> Result<(), String> {
    let app = App::build(AppState::new)?;
    let page = app.page.clone();

    app.on_canvas("pointerdown", {
        let page = page.clone();
        move |s, ev: PointerEvent| {
            ev.prevent_default();
            if ev.button() == 0 {
                s.handle_primary_tap(page.now_ms());
            }
        }
    })?;
    app.no_context_menu()?;
    app.on_window("keydown", move |s, ev: KeyboardEvent| s.on_key_down(&ev, page.now_ms()))?;

    app.on_click("btn-alley", AppState::cycle_mode)?;
    app.on_click("btn-reset", AppState::restart)?;
    app.on_click("btn-mute", AppState::toggle_mute)?;

    app.run(AppState::frame)
}
