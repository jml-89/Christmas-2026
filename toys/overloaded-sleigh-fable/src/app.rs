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

use crate::scene;
use crate::sim::{
    DECK_Y, GiftKind, GiftState, MAX_TILT, Mode, PIVOT, Phase, PreviewOutcome, SleighEvent,
    SleighSim,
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
    popups: Option<HtmlElement>,
    mode_btn: Option<HtmlElement>,
    results: Option<HtmlElement>,
    mute_btn: Option<HtmlElement>,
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
    window: Window,
    canvas: HtmlCanvasElement,
    hud: HudRefs,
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
    popups: Vec<Popup>,
    fx_rng: Rng,

    last_hud_pins: String,
    last_hud_status: String,
    last_popups_html: String,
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
            mode_btn: get_el("btn-alley"),
            results: get_el("hud-scoreboard"),
            mute_btn: get_el("btn-mute"),
        };
        if let Some(reset_btn) = get_el("btn-reset") {
            reset_btn.set_text_content(Some("Restart"));
        }
        if let Some(results) = &hud.results {
            let _ = results.set_attribute("aria-label", "Run results");
        }

        let renderer = Renderer::from_canvas(&canvas)?;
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

        let best_scores = Mode::ALL.map(|m| load_best(&window, m));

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
            window,
            canvas,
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
            popups: Vec::new(),
            fx_rng: Rng::new(2026_888),
            last_hud_pins: String::new(),
            last_hud_status: String::new(),
            last_popups_html: String::new(),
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
        let Some(el) = &self.hud.results else { return };
        let o = self.sim.orders;
        el.set_inner_html(&format!(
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

    fn sync_mode_button(&self) {
        if let Some(btn) = &self.hud.mode_btn {
            let mode = self.sim.mode;
            btn.set_text_content(Some(&format!("Mode: {} ▸", mode.name())));
            let _ = btn.set_attribute(
                "title",
                &format!("{} — Click or press 1-3 to switch mode", mode.subtitle()),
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

    fn push_popup(&mut self, pos: Vec3, html: String, class: &'static str, ttl: f32) {
        if self.popups.len() >= 8 {
            self.popups.remove(0);
        }
        self.popups.push(Popup {
            pos,
            html,
            class,
            ttl,
            max_ttl: ttl,
        });
    }

    fn handle_events(&mut self, now_ms: f64) {
        for ev in self.sim.drain_events() {
            match ev {
                SleighEvent::Dropped => {
                    self.audio.play_gift_drop();
                    if self.briefing {
                        self.briefing = false;
                        if let Some(el) = &self.hud.results {
                            el.set_inner_html("");
                        }
                    }
                }
                SleighEvent::Slipped => {
                    if let Some((_, pos)) = self.sim.gifts.last().map(|g| (g.id, g.pos)) {
                        self.push_popup(
                            Vec3::new(pos.x, pos.y, 0.6),
                            "Slipped!".to_string(),
                            "score-pop tone-miss",
                            0.9,
                        );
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
                    self.push_popup(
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
                    self.push_popup(p, "Clipped the edge!".to_string(), "score-pop tone-miss", 0.9);
                }
                SleighEvent::Toppled { pos } => {
                    self.audio.play_elf_panic(self.fx_rng.range_f32(-0.4, 0.4));
                    self.push_popup(
                        Vec3::new(pos.x, pos.y + 0.6, 0.6),
                        "Whoa!".to_string(),
                        "score-pop tone-miss",
                        0.9,
                    );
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
                    self.push_popup(p + Vec3::Y * 1.0, text, "score-pop tone-miss", 1.4);
                }
                SleighEvent::Finished { score } => {
                    self.finished_at_ms = now_ms;
                    let idx = self.sim.mode as usize;
                    self.new_best =
                        score > 0 && self.best_scores[idx].map(|b| score > b).unwrap_or(true);
                    if self.new_best {
                        self.best_scores[idx] = Some(score);
                        save_best(&self.window, self.sim.mode, score);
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

    fn show_results(&self) {
        let Some(el) = &self.hud.results else { return };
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
        el.set_inner_html(&format!(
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
        for p in &mut self.popups {
            p.ttl -= raw_dt;
        }
        self.popups.retain(|p| p.ttl > 0.0);

        self.sync_hud(now_ms);
        let view_proj = self.render();
        self.sync_popups(view_proj);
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
        if pins_text != self.last_hud_pins {
            if let Some(el) = &self.hud.pins {
                el.set_text_content(Some(&pins_text));
            }
            self.last_hud_pins = pins_text;
        }

        let status_text = match self.sim.phase {
            Phase::Playing => {
                let w = self.sim.wind();
                let wind_str = if let Some(dir) = self.sim.gust_warning() {
                    format!("Gust incoming {}!", if dir > 0.0 { "→" } else { "←" })
                } else if w.abs() < 0.3 {
                    "Wind: calm".to_string()
                } else {
                    let n = if w.abs() > 2.6 { 3 } else if w.abs() > 1.2 { 2 } else { 1 };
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
                    "{grip}{wind_str} • Spills {spills} • {:.1} m • {} pts • Next: {}",
                    self.sim.stack_height(),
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
        if status_text != self.last_hud_status {
            if let Some(el) = &self.hud.status {
                el.set_text_content(Some(&status_text));
            }
            self.last_hud_status = status_text;
        }
    }

    fn sync_popups(&mut self, view_proj: Mat4) {
        let Some(layer) = &self.hud.popups else {
            return;
        };
        if self.popups.is_empty() {
            if !self.last_popups_html.is_empty() {
                layer.set_inner_html("");
                self.last_popups_html.clear();
            }
            return;
        }
        let vw = self.canvas.client_width().max(1) as f32;
        let vh = self.canvas.client_height().max(1) as f32;
        let mut html = String::new();
        for p in &self.popups {
            let age = p.max_ttl - p.ttl;
            let world = p.pos + Vec3::Y * (age * 1.5);
            let clip = view_proj * Vec4::new(world.x, world.y, world.z, 1.0);
            if clip.w <= 0.1 {
                continue;
            }
            let ndc = clip.truncate() / clip.w;
            let px = ((ndc.x * 0.5 + 0.5) * vw).clamp(60.0, (vw - 60.0).max(60.0));
            let py = ((1.0 - (ndc.y * 0.5 + 0.5)) * vh).clamp(70.0, (vh - 90.0).max(70.0));
            let opacity = (p.ttl / 0.35).clamp(0.0, 1.0);
            let pop = 1.0 + 0.5 * (1.0 - (age / 0.16).clamp(0.0, 1.0));
            html.push_str(&format!(
                r#"<div class="{}" style="left:{px:.1}px;top:{py:.1}px;opacity:{opacity:.2};transform:translate(-50%,-100%) scale({pop:.2});">{}</div>"#,
                p.class, p.html
            ));
        }
        if html != self.last_popups_html {
            layer.set_inner_html(&html);
            self.last_popups_html = html;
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
        let aspect = (target_w as f32) / (target_h.max(1) as f32);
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
            .begin_frame_env(target_w as i32, target_h as i32, &env, view_proj, cam_pos);

        let white = [1.0, 1.0, 1.0];
        self.renderer
            .draw_mesh(&self.world_mesh, Mat4::IDENTITY, white, 0.22, 0.0);
        let twinkle = 0.9 + 0.1 * (t * 2.2).sin();
        self.renderer.draw_mesh(
            &self.sky_mesh,
            Mat4::IDENTITY,
            [twinkle, twinkle, twinkle],
            0.0,
            1.0,
        );

        // The sleigh rocks about its deck pivot (positive tilt dips the +x side).
        let sleigh = Mat4::from_translation(Vec3::new(PIVOT.x, PIVOT.y, 0.0))
            * Mat4::from_rotation_z(-tilt);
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
                GiftState::Lost => (
                    Vec2::new(g.pos.x, g.pos.y - 0.12),
                    g.angle,
                    [0.62, 0.68, 0.82],
                    0.0,
                ),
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
        let rail = Mat4::from_translation(Vec3::new(0.0, rail_y + 0.3, 0.0))
            * Mat4::from_scale(Vec3::new(30.0, 1.0, 1.0));
        self.renderer.draw_mesh(&self.rail_mesh, rail, white, 0.5, 0.12);
        let trolley = Mat4::from_translation(Vec3::new(hook_x, rail_y, 0.0));
        self.renderer
            .draw_mesh(&self.trolley_mesh, trolley, white, 0.4, 0.1);
        let hook_origin = Vec3::new(hook_x, hook_y - 0.14, 0.0);
        let cable = Mat4::from_translation(hook_origin + Vec3::new(-0.2, 0.7, 0.0))
            * Mat4::from_scale(Vec3::new(1.0, rail_y - hook_origin.y - 0.7, 1.0));
        self.renderer.draw_mesh(&self.cable_mesh, cable, white, 0.3, 0.1);
        self.renderer.draw_mesh(
            &self.hook_mesh,
            Mat4::from_translation(hook_origin),
            white,
            0.6,
            0.12,
        );
        if let Some((kind, pos)) = self.sim.held_pos() {
            // The gift starts to wriggle loose as the hook's grip runs out.
            let slip = self.sim.grip_fraction().map_or(0.0, |f| (1.0 - f * 4.0).max(0.0));
            let sway = -self.sim.crane_vx() * 0.02 + (t * 38.0).sin() * 0.16 * slip;
            let m = Mat4::from_translation(Vec3::new(pos.x, pos.y, 0.0))
                * Mat4::from_rotation_z(sway);
            self.renderer
                .draw_mesh(&self.gift_meshes[kind_index(kind)], m, white, 0.4, 0.2);
        }

        // Confetti & snow puffs
        for p in &self.sparks {
            let frac = (p.ttl / p.max_ttl).clamp(0.0, 1.0);
            let s = p.scale * (0.3 + 0.7 * frac);
            let rot = Quat::from_euler(
                glam::EulerRot::YXZ,
                t * 7.0 + p.spin_phase,
                t * 5.0 + p.spin_phase,
                0.0,
            );
            let m = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, p.pos);
            self.renderer.draw_mesh(&self.spark_mesh, m, p.color, 0.1, 0.8);
        }

        // Falling snow, streaked sideways by gusts
        let streak = Vec3::new(1.0 + wind.abs() * 0.9, 1.0, 1.0);
        for flake in &self.snow {
            let m = Mat4::from_translation(flake.pos) * Mat4::from_scale(streak);
            self.renderer
                .draw_mesh(&self.snow_mesh, m, [0.96, 0.98, 1.0], 0.0, 0.8);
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
                self.renderer
                    .draw_overlay(&self.guides.dash_outer, m, white, 0.5);
                self.renderer
                    .draw_overlay(&self.guides.dash_inner, m, tint, 0.98);
            }
            if let (Some(end), Some(kind)) = (pts.last(), self.sim.held) {
                let good = matches!(preview.outcome, PreviewOutcome::Rest(_));
                let s = if good {
                    1.2 + 0.15 * (t * 12.0).sin()
                } else {
                    1.0 + 0.08 * (t * 6.0).sin()
                };
                let m = Mat4::from_translation(Vec3::new(
                    end.x,
                    end.y - kind.spec().h * 0.5,
                    0.7,
                )) * Mat4::from_scale(Vec3::splat(s));
                self.renderer
                    .draw_overlay(&self.guides.target_outer, m, white, 0.5);
                self.renderer
                    .draw_overlay(&self.guides.target_inner, m, tint, 0.98);
            }
        }

        view_proj
    }
}

fn run_seed(runs: u64) -> u64 {
    (js_sys::Date::now() as u64) ^ runs.wrapping_mul(0x9E37_79B9) ^ 0x51E1_6400
}

fn load_best(window: &Window, mode: Mode) -> Option<u32> {
    let storage = window.local_storage().ok()??;
    storage.get_item(mode.storage_key()).ok()??.parse::<u32>().ok()
}

fn save_best(window: &Window, mode: Mode, score: u32) {
    if let Ok(Some(storage)) = window.local_storage() {
        let _ = storage.set_item(mode.storage_key(), &score.to_string());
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
                st.borrow_mut().handle_primary_tap(now_ms());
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
    bind_button("btn-alley", AppState::cycle_mode)?;
    bind_button("btn-reset", AppState::restart)?;
    bind_button("btn-mute", AppState::toggle_mute)?;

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
