use std::cell::RefCell;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::levels::LevelId;
use crate::scene::{self, TreeLayout};
use crate::sim::{FallerState, Landing, PITCH, Phase, SquadEvent, SquadSim, START_LIVES};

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

struct LevelMeshes {
    world: GpuMesh,
    tree: TreeLayout,
    bulbs: Vec<(Vec3, usize)>,
}

struct HudRefs {
    pins: Option<HtmlElement>,
    status: Option<HtmlElement>,
    popups: Option<HtmlElement>,
    level_btn: Option<HtmlElement>,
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
const WHITE: [f32; 3] = [1.0, 1.0, 1.0];

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    hud: HudRefs,
    renderer: Renderer,
    audio: SynthAudio,

    level_meshes: LevelMeshes,
    sky_mesh: GpuMesh,
    elf_meshes: Vec<GpuMesh>,
    balloon_mesh: GpuMesh,
    star_mesh: GpuMesh,
    bulb_mesh: GpuMesh,
    ring_mesh: GpuMesh,
    ring_thin_mesh: GpuMesh,
    snow_mesh: GpuMesh,
    spark_mesh: GpuMesh,

    sim: SquadSim,
    best_scores: [Option<u32>; 4],
    new_best: bool,
    timestep: FixedTimestep,
    last_tap_ms: f64,
    last_time_ms: Option<f64>,
    finished_at_ms: f64,
    /// Seconds since the star was planted (None until the squad wins).
    star_age: Option<f32>,
    /// `?demo` (or `?demo=sloppy`) in the URL lets the squad play itself — handy for previews.
    demo: Option<bool>,

    cam_y: f32,
    cam_shake: f32,
    snow: Vec<SnowParticle>,
    sparks: Vec<Spark>,
    popups: Vec<Popup>,
    fx_rng: Rng,

    last_hud_pins: String,
    last_hud_status: String,
    last_popups_html: String,
}

fn upload_level(renderer: &Renderer, sim: &SquadSim) -> Result<LevelMeshes, String> {
    let tree = TreeLayout::new(&sim.spec);
    Ok(LevelMeshes {
        world: renderer.upload_mesh(&scene::build_world(&sim.spec))?,
        bulbs: tree.bulbs(),
        tree,
    })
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
            level_btn: get_el("btn-alley"),
            results: get_el("hud-scoreboard"),
            mute_btn: get_el("btn-mute"),
        };
        if let Some(reset_btn) = get_el("btn-reset") {
            reset_btn.set_text_content(Some("Restart"));
        }
        if let Some(results) = &hud.results {
            let _ = results.set_attribute("aria-label", "Mission results");
        }

        let renderer = Renderer::from_canvas(&canvas)?;
        let sim = SquadSim::new(LevelId::CottageFir);
        let level_meshes = upload_level(&renderer, &sim)?;

        let mut elf_meshes = Vec::with_capacity(scene::ELF_STYLES);
        for style in 0..scene::ELF_STYLES {
            elf_meshes.push(renderer.upload_mesh(&scene::build_elf(style))?);
        }

        let mut snow_rng = Rng::new(2026_1225);
        let mut snow = Vec::with_capacity(150);
        for _ in 0..150 {
            snow.push(SnowParticle {
                pos: Vec3::new(
                    snow_rng.range_f32(-16.0, 16.0),
                    snow_rng.range_f32(0.0, 26.0),
                    snow_rng.range_f32(-8.0, 6.0),
                ),
                fall_speed: snow_rng.range_f32(0.8, 1.9),
                drift_phase: snow_rng.range_f32(0.0, TAU),
            });
        }

        let best_scores = LevelId::ALL.map(|id| load_best(&window, id));
        let url = document.url().unwrap_or_default();
        let demo = if url.contains("demo=sloppy") {
            Some(true)
        } else if url.contains("?demo") || url.contains("&demo") {
            Some(false)
        } else {
            None
        };

        let state = Self {
            sky_mesh: renderer.upload_mesh(&scene::build_sky())?,
            balloon_mesh: renderer.upload_mesh(&scene::build_balloon())?,
            star_mesh: renderer.upload_mesh(&scene::build_star())?,
            bulb_mesh: renderer.upload_mesh(&scene::build_bulb())?,
            ring_mesh: renderer.upload_mesh(&scene::build_ring(0.20, 0.32))?,
            ring_thin_mesh: renderer.upload_mesh(&scene::build_ring(0.34, 0.40))?,
            snow_mesh: renderer.upload_mesh(&scene::build_snowflake())?,
            spark_mesh: renderer.upload_mesh(&scene::build_spark())?,
            window,
            canvas,
            hud,
            renderer,
            audio: SynthAudio::new(),
            level_meshes,
            elf_meshes,
            sim,
            best_scores,
            new_best: false,
            timestep: FixedTimestep::new(1.0 / 120.0),
            last_tap_ms: -1000.0,
            last_time_ms: None,
            finished_at_ms: 0.0,
            star_age: None,
            demo,
            cam_y: 2.0,
            cam_shake: 0.0,
            snow,
            sparks: Vec::with_capacity(260),
            popups: Vec::new(),
            fx_rng: Rng::new(2026_778),
            last_hud_pins: String::new(),
            last_hud_status: String::new(),
            last_popups_html: String::new(),
        };
        state.sync_level_button();
        Ok(state)
    }

    fn select_level(&mut self, id: LevelId) {
        let rebuild = id != self.sim.level;
        self.sim = SquadSim::new(id);
        if rebuild {
            match upload_level(&self.renderer, &self.sim) {
                Ok(meshes) => {
                    let old = std::mem::replace(&mut self.level_meshes, meshes);
                    self.renderer.delete_mesh(old.world);
                }
                Err(e) => web_sys::console::error_1(&e.into()),
            }
        }
        self.cam_shake = 0.0;
        self.new_best = false;
        self.star_age = None;
        self.sparks.clear();
        self.popups.clear();
        self.timestep.reset();
        if let Some(el) = &self.hud.results {
            el.set_inner_html("");
        }
        self.sync_level_button();
    }

    fn cycle_level(&mut self) {
        self.select_level(self.sim.level.next());
    }

    fn restart(&mut self) {
        self.select_level(self.sim.level);
    }

    fn sync_level_button(&self) {
        if let Some(btn) = &self.hud.level_btn {
            let id = self.sim.level;
            btn.set_text_content(Some(&format!("Tree: {} ▸", id.name())));
            let _ = btn.set_attribute(
                "title",
                &format!("{} — Click or press 1-4 to switch tree", id.subtitle()),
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
            Phase::Stacking => {
                let _ = self.sim.drop_elf();
            }
            Phase::Collapsing => {}
            Phase::Finished => {
                // Brief guard so a frantic last tap doesn't skip the results.
                if now_ms - self.finished_at_ms > 900.0 {
                    if self.sim.won {
                        self.cycle_level();
                    } else {
                        self.restart();
                    }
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
            "1" => self.select_level(LevelId::CottageFir),
            "2" => self.select_level(LevelId::VillageSpruce),
            "3" => self.select_level(LevelId::WorkshopPine),
            "4" => self.select_level(LevelId::NorthPoleGiant),
            "n" | "N" => self.cycle_level(),
            "r" | "R" => self.restart(),
            "m" | "M" => self.toggle_mute(),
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
            if self.sparks.len() >= 260 {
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
                SquadEvent::Dropped => self.audio.play_gift_drop(),
                SquadEvent::Landed {
                    pos,
                    perfect,
                    points,
                    combo,
                    height,
                } => {
                    let p = Vec3::new(pos.x, pos.y, 0.3);
                    if perfect {
                        self.audio.play_chimney_chime(combo.saturating_sub(1), combo >= 2);
                        self.spawn_sparks(p, 14 + 4 * combo as usize, &CONFETTI, 3.6, 2.4, 9.0);
                    } else {
                        self.audio.play_wood_thump(0.55);
                        self.audio.play_elf_giggle(height as f32 * 0.08 - 0.4);
                        self.spawn_sparks(p, 6, &SNOW_PUFF, 2.0, 1.0, 8.0);
                        self.cam_shake = (self.cam_shake + 0.04).min(0.12);
                    }
                    let label = if perfect && combo > 1 {
                        format!("Perfect ×{combo}")
                    } else if perfect {
                        "Perfect!".to_string()
                    } else {
                        "Wobbly!".to_string()
                    };
                    let class = if perfect && combo >= 3 {
                        "score-pop tone-big"
                    } else {
                        "score-pop"
                    };
                    self.push_popup(
                        p + Vec3::new(1.1, 0.4, 0.0),
                        format!("+{points}<small>{label}</small>"),
                        class,
                        1.4,
                    );
                }
                SquadEvent::Bonk { pos } => {
                    self.audio.play_bumper_boing(0.8);
                    let p = Vec3::new(pos.x, pos.y, 0.3);
                    self.spawn_sparks(p, 8, &[[1.0, 0.82, 0.22], WHITE], 3.0, 1.2, 8.0);
                    self.push_popup(p, "BONK!".to_string(), "score-pop tone-miss", 0.8);
                    self.cam_shake = (self.cam_shake + 0.08).min(0.16);
                }
                SquadEvent::Missed { pos, lives_left } => {
                    self.audio.play_elf_panic(-0.4);
                    let text = match lives_left {
                        0 => "Out of spare elves!".to_string(),
                        1 => "Whoops — last spare elf!".to_string(),
                        n => format!("Whoops — {n} spares left"),
                    };
                    self.push_popup(
                        Vec3::new(pos.x, pos.y + 1.2, 0.3),
                        text,
                        "score-pop tone-miss",
                        1.3,
                    );
                }
                SquadEvent::Plop { pos } => {
                    self.audio.play_snow_plop();
                    let p = Vec3::new(pos.x, 0.1, 0.3);
                    self.spawn_sparks(p, 12, &SNOW_PUFF, 3.0, 1.6, 9.0);
                }
                SquadEvent::Teeter => {
                    self.audio.play_elf_panic(0.6);
                    let top = self.sim.top_world();
                    self.push_popup(
                        Vec3::new(top.x - 1.3, top.y, 0.3),
                        "Whoa-oa-oa!".to_string(),
                        "score-pop tone-miss",
                        1.0,
                    );
                }
                SquadEvent::Toppled => {
                    self.audio.play_elf_panic(0.9);
                    self.audio.play_fanfare(FanfareKind::Gutter);
                    self.cam_shake = 0.2;
                    self.push_popup(
                        Vec3::new(0.0, self.cam_y, 0.3),
                        "TIMBER!".to_string(),
                        "score-pop tone-miss",
                        1.6,
                    );
                }
                SquadEvent::StarPlaced { pos } => {
                    self.star_age = Some(0.0);
                    self.audio.play_fanfare(FanfareKind::Strike);
                    self.spawn_sparks(Vec3::new(pos.x, pos.y + 1.0, 0.3), 60, &CONFETTI, 7.0, 3.5, 7.0);
                }
                SquadEvent::Finished { won, stars, bonus } => {
                    self.finished_at_ms = now_ms;
                    if !won && self.sim.lives == 0 {
                        self.audio.play_fanfare(FanfareKind::Gutter);
                    }
                    let idx = self.sim.level as usize;
                    let score = self.sim.score;
                    self.new_best =
                        won && self.best_scores[idx].map(|b| score > b).unwrap_or(true);
                    if self.new_best {
                        self.best_scores[idx] = Some(score);
                        save_best(&self.window, self.sim.level, score);
                    }
                    self.show_results(won, stars, bonus);
                }
            }
        }
    }

    fn show_results(&self, won: bool, stars: u8, bonus: u32) {
        let Some(el) = &self.hud.results else { return };
        let star_str: String = (0..3).map(|i| if i < stars { '★' } else { '☆' }).collect();
        let verdict = if !won && self.sim.lives == 0 {
            "The whole reserve squad is in the snowbank. Dust off and try again!"
        } else if !won {
            "Timber! Even heroes take a tumble — the star still needs you."
        } else {
            match stars {
                3 => "Flawless! The star shines and the elves saved Christmas!",
                2 => "The star is back on top — heroes, every one of them!",
                _ => "A wobbly rescue, but the star is home. Well done, squad!",
            }
        };
        let bonus_line = if bonus > 0 {
            format!("<div>Spare elf bonus: +{bonus}</div>")
        } else {
            String::new()
        };
        let best_line = if self.new_best {
            "<div class=\"result-new\">New best score!</div>".to_string()
        } else {
            match self.best_scores[self.sim.level as usize] {
                Some(b) => format!("<div>Best: {b}</div>"),
                None => String::new(),
            }
        };
        el.set_inner_html(&format!(
            "<div class=\"result-card\"><div class=\"result-stars\">{star_str}</div>\
             <div>{verdict}</div>\
             <div class=\"result-score\">{} perfect landings • Score {}</div>\
             {bonus_line}{best_line}\
             <div>Best combo: ×{}</div></div>",
            self.sim.perfects,
            self.sim.score,
            self.sim.best_combo.max(1),
        ));
    }

    fn frame(&mut self, now_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);

        let sim = &mut self.sim;
        let demo = self.demo;
        self.timestep.advance(raw_dt, |dt| {
            if let Some(sloppy) = demo {
                if sim.recruit_ready() {
                    let dx = sim.predict_drop().dx.abs();
                    if dx < if sloppy { 0.42 } else { 0.06 } {
                        sim.drop_elf();
                    }
                }
            }
            sim.step(dt);
        });
        self.handle_events(now_ms);

        let t = self.sim.elapsed;
        let wind = self.sim.wind();
        if let Some(age) = &mut self.star_age {
            *age += raw_dt;
            // Fireworks of confetti over the crowned tree
            if *age < 4.0 && self.fx_rng.next_f32() < raw_dt * 5.0 {
                let star = self.level_meshes.tree.star_pos();
                let p = star
                    + Vec3::new(
                        self.fx_rng.range_f32(-3.5, 3.5),
                        self.fx_rng.range_f32(-2.5, 1.5),
                        2.5,
                    );
                self.spawn_sparks(p, 16, &CONFETTI, 4.5, 1.5, 5.0);
            }
        }

        // Camera rides up with the tower, and drops to the wreckage when it falls.
        let desired = if self.sim.tower.is_empty() {
            2.2
        } else {
            (self.sim.tower.len() as f32 * PITCH + 1.4).max(3.2)
        };
        let k = (1.0 - (-2.6 * raw_dt).exp()).clamp(0.0, 1.0);
        self.cam_y += (desired - self.cam_y) * k;
        self.cam_shake = (self.cam_shake - raw_dt * 0.9).max(0.0);

        for flake in &mut self.snow {
            flake.pos.y -= flake.fall_speed * raw_dt;
            flake.pos.x += ((t * 0.8 + flake.drift_phase).sin() * 0.4 + wind * 0.9) * raw_dt;
            let rel_y = flake.pos.y - self.cam_y;
            if rel_y < -13.0 || flake.pos.y < 0.0 {
                flake.pos.y = self.cam_y + 13.0;
            } else if rel_y > 13.5 {
                flake.pos.y = (self.cam_y - 12.5).max(0.1);
            }
            if flake.pos.x > 16.0 {
                flake.pos.x -= 32.0;
            } else if flake.pos.x < -16.0 {
                flake.pos.x += 32.0;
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
        let best_str = self.best_scores[self.sim.level as usize]
            .map(|b| b.to_string())
            .unwrap_or_else(|| "—".to_string());
        let hearts: String = (0..START_LIVES)
            .map(|i| if i < self.sim.lives { '♥' } else { '♡' })
            .collect();
        let height = self.sim.tower.len();
        let goal = self.sim.spec.tower_height;
        let pins_text = format!(
            "Tower {height}/{goal} • {hearts} • Score {} (Best {best_str}) • Combo ×{}",
            self.sim.score,
            self.sim.combo.max(1),
        );
        if pins_text != self.last_hud_pins {
            if let Some(el) = &self.hud.pins {
                el.set_text_content(Some(&pins_text));
            }
            self.last_hud_pins = pins_text;
        }

        let status_text = match self.sim.phase {
            Phase::Stacking => {
                let w = self.sim.wind();
                let wind_str = if w.abs() < 0.3 {
                    "Wind: calm".to_string()
                } else {
                    let n = if w.abs() > 1.6 { 3 } else if w.abs() > 0.8 { 2 } else { 1 };
                    let arrow = if w > 0.0 { "→" } else { "←" };
                    format!("Wind: {}", arrow.repeat(n))
                };
                let danger = self.sim.danger();
                let mood = if danger > 0.72 {
                    "TEETERING!"
                } else if danger > 0.4 {
                    "Wobbly"
                } else {
                    "Steady"
                };
                let next = if self.sim.next.star {
                    "Next: ★ Star Bearer".to_string()
                } else {
                    format!("Next: {}", self.sim.next.recruit_label())
                };
                // Compact stats live here too: the top bar subtitle is hidden on phones.
                format!("{height}/{goal} • {hearts} • {wind_str} • {mood} • {next} — tap to drop!")
            }
            Phase::Collapsing => "Timber!".to_string(),
            Phase::Finished => {
                let ready = now_ms - self.finished_at_ms > 900.0;
                if !ready {
                    if self.sim.won { "Hooray!" } else { "Oof!" }.to_string()
                } else if self.sim.won {
                    "Tap or Space for the next tree • R to replay".to_string()
                } else {
                    "Tap, Space, or R to try again!".to_string()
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
            let world = p.pos + Vec3::Y * (age * 1.2);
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

    fn elf_mesh(&self, style: u8) -> &GpuMesh {
        &self.elf_meshes[style as usize % self.elf_meshes.len()]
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
        let shake = if self.cam_shake > 0.002 {
            Vec3::new(
                (t * 58.0).sin() * self.cam_shake,
                (t * 49.0).cos() * self.cam_shake * 0.8,
                0.0,
            )
        } else {
            Vec3::ZERO
        };

        // Pull the camera back on narrow (portrait) screens so the whole sweep stays in view.
        let aspect = (target_w as f32) / (target_h.max(1) as f32);
        let dist = (8.2 / aspect).clamp(10.5, 22.0);
        let cam_pos = Vec3::new(0.0, self.cam_y + 0.8, dist) + shake;
        let cam_target = Vec3::new(0.0, self.cam_y, 0.0) + shake * 0.4;
        let proj =
            glam::camera::rh::proj::opengl::perspective(50.0_f32.to_radians(), aspect, 0.1, 170.0);
        let view = glam::camera::rh::view::look_at_mat4(cam_pos, cam_target, Vec3::Y);
        let view_proj = proj * view;

        let tree_star = self.level_meshes.tree.star_pos();
        let top = self.sim.top_world();
        let carrier = Vec3::new(self.sim.carrier_x(), self.sim.carrier_y, 0.0);
        let won_glow = self.star_age.map(|a| (a / 0.9).clamp(0.0, 1.0)).unwrap_or(0.0);

        let mut point_pos = [Vec3::new(0.0, -50.0, 0.0); 4];
        let mut point_col = [[0.0_f32; 3]; 4];
        point_pos[0] = carrier + Vec3::new(0.0, 1.4, 1.6);
        point_col[0] = [0.9, 0.62, 0.36];
        point_pos[1] = Vec3::new(-4.6, 2.9, 0.2);
        point_col[1] = [0.9, 0.62, 0.30];
        point_pos[2] = Vec3::new(4.6, 2.9, 0.2);
        point_col[2] = [0.9, 0.62, 0.30];
        point_pos[3] = Vec3::new(top.x, top.y + 0.4, 1.8);
        point_col[3] = [0.3 + won_glow, 0.36 + 0.7 * won_glow, 0.5];

        let env = LightingEnv {
            clear_color: [0.03, 0.055, 0.15],
            fog_color: [0.06, 0.10, 0.23],
            light_dir: Vec3::new(-0.36, 0.78, 0.56).normalize(),
            key_color: [0.86, 0.92, 1.04],
            sky_color: [0.40, 0.56, 0.90],
            ground_color: [0.20, 0.26, 0.44],
            point_pos,
            point_col,
        };
        self.renderer
            .begin_frame_env(target_w as i32, target_h as i32, &env, view_proj, cam_pos);

        self.renderer
            .draw_mesh(&self.level_meshes.world, Mat4::IDENTITY, WHITE, 0.2, 0.0);
        let twinkle = 0.9 + 0.1 * (t * 2.2).sin();
        // The sky is a distant backdrop that climbs with the camera at a slow parallax.
        self.renderer.draw_mesh(
            &self.sky_mesh,
            Mat4::from_translation(Vec3::Y * (self.cam_y * 0.75)),
            [twinkle, twinkle, twinkle],
            0.0,
            1.0,
        );

        // Fairy lights switch on tier by tier as the tower climbs past them.
        let lit_to = if self.sim.won {
            f32::MAX
        } else {
            self.sim.tower.len() as f32 * PITCH
        };
        for (i, (pos, ci)) in self.level_meshes.bulbs.iter().enumerate() {
            let m = Mat4::from_translation(*pos);
            if pos.y <= lit_to {
                let c = scene::BULB_COLORS[*ci];
                let tw = (0.85 + 0.25 * (t * (3.0 + won_glow * 6.0) + i as f32 * 1.9).sin())
                    * (1.0 + 0.5 * won_glow);
                self.renderer
                    .draw_mesh(&self.bulb_mesh, m, [c[0] * tw, c[1] * tw, c[2] * tw], 0.0, 1.0);
            } else {
                let c = scene::BULB_COLORS[*ci];
                let dim = [c[0] * 0.3 + 0.08, c[1] * 0.3 + 0.08, c[2] * 0.3 + 0.1];
                self.renderer.draw_mesh(&self.bulb_mesh, m, dim, 0.3, 0.0);
            }
        }

        // The elf tower
        let lean_rot = Mat4::from_rotation_z(-self.sim.lean);
        let danger = self.sim.danger();
        let cheer = self.star_age.is_some();
        for (i, e) in self.sim.tower.iter().enumerate() {
            let p = self.sim.elf_world(i);
            let w = e.recruit.kind.width();
            // Squash on landing, knees knocking when the tower teeters, bouncing when they win.
            let squash = 1.0 - 0.22 * (-e.land_age * 9.0).exp() * (e.land_age * 22.0).cos();
            let jitter = (t * 17.0 + i as f32 * 2.1).sin() * 0.035 * (danger - 0.4).clamp(0.0, 1.0);
            let hop = if cheer {
                1.0 + 0.07 * (t * 9.0 + i as f32 * 0.9).sin()
            } else {
                1.0
            };
            let h = if e.recruit.kind == crate::sim::ElfKind::Apprentice { 0.88 } else { 1.0 };
            let m = Mat4::from_translation(Vec3::new(p.x, p.y, 0.0))
                * lean_rot
                * Mat4::from_rotation_z(jitter)
                * Mat4::from_scale(Vec3::new(w / squash.sqrt(), h * squash * hop, w.sqrt()));
            let mesh = self.elf_mesh(e.recruit.style);
            if i < 4 {
                self.renderer.draw_shadow(mesh, m, 0.0);
            }
            self.renderer.draw_mesh(mesh, m, WHITE, 0.3, 0.06);
        }

        // Balloon + the next recruit dangling underneath
        if self.sim.phase == Phase::Stacking {
            let swing = -(self.sim.carrier_vx() * 0.035).clamp(-0.35, 0.35);
            let hang = Mat4::from_translation(carrier + Vec3::Y * 1.02)
                * Mat4::from_rotation_z(swing)
                * Mat4::from_translation(-Vec3::Y * 1.02);
            self.renderer.draw_mesh(&self.balloon_mesh, hang, WHITE, 0.6, 0.15);
            if self.sim.recruit_ready() {
                let r = self.sim.next;
                let w = r.kind.width();
                let kick = (t * 6.0).sin() * 0.06;
                let m = hang
                    * Mat4::from_rotation_z(kick)
                    * Mat4::from_scale(Vec3::new(w, 1.0, w.sqrt()));
                self.renderer.draw_mesh(self.elf_mesh(r.style), m, WHITE, 0.3, 0.1);
                if r.star {
                    let sm = hang
                        * Mat4::from_translation(Vec3::new(0.0, 1.5, 0.35))
                        * Mat4::from_rotation_y((t * 2.0).sin() * 0.5);
                    self.renderer.draw_mesh(&self.star_mesh, sm, WHITE, 0.8, 0.85);
                }
            }
        }

        // Elves in the air and elves in the snow
        for f in &self.sim.fallers {
            let w = f.recruit.kind.width();
            let scale = Mat4::from_scale(Vec3::new(w, 1.0, w.sqrt()));
            let mesh = self.elf_mesh(f.recruit.style);
            let m = match f.state {
                FallerState::Stuck => {
                    // Head-first in the snowbank, boots kicking.
                    let kick = (t * 15.0 + f.pos.x * 3.0).sin() * 0.16;
                    Mat4::from_translation(Vec3::new(f.pos.x, 0.12, 0.25))
                        * Mat4::from_rotation_z(PI + kick)
                        * Mat4::from_translation(Vec3::new(0.0, -0.5, 0.0))
                        * scale
                }
                _ => {
                    let flail = if f.state == FallerState::Live {
                        (t * 20.0).sin() * 0.12
                    } else {
                        0.0
                    };
                    Mat4::from_translation(Vec3::new(f.pos.x, f.pos.y + 0.5, 0.25))
                        * Mat4::from_rotation_z(f.angle + flail)
                        * Mat4::from_translation(Vec3::new(0.0, -0.5, 0.0))
                        * scale
                }
            };
            if f.pos.y < 3.0 {
                self.renderer.draw_shadow(mesh, m, 0.0);
            }
            self.renderer.draw_mesh(mesh, m, WHITE, 0.3, 0.08);
            if f.recruit.star && f.state != FallerState::Stuck {
                let sm = m * Mat4::from_translation(Vec3::new(0.0, 1.45, 0.3));
                self.renderer.draw_mesh(&self.star_mesh, sm, WHITE, 0.8, 0.85);
            }
        }

        // The star: held aloft by the Star Bearer, then flying home to the treetop.
        if let Some(age) = self.star_age {
            let hands = Vec3::new(top.x, top.y + 0.45, 0.35);
            let u = (age / 0.9).clamp(0.0, 1.0);
            let ease = u * u * (3.0 - 2.0 * u);
            let pos = hands.lerp(tree_star, ease) + Vec3::Y * (1.6 * (u * PI).sin());
            let pulse = 1.25 + 0.5 * ease + 0.12 * (t * 6.0).sin();
            let m = Mat4::from_translation(pos)
                * Mat4::from_rotation_y((1.0 - ease) * TAU * 2.0)
                * Mat4::from_scale(Vec3::splat(pulse));
            self.renderer.draw_mesh(&self.star_mesh, m, [1.2, 1.1, 0.8], 0.8, 1.0);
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

        // Falling snow, streaked sideways by strong gusts
        let streak = Vec3::new(1.0 + wind.abs() * 0.7, 1.0, 1.0);
        for flake in &self.snow {
            let m = Mat4::from_translation(flake.pos) * Mat4::from_scale(streak);
            self.renderer
                .draw_mesh(&self.snow_mesh, m, [0.96, 0.98, 1.0], 0.0, 0.8);
        }

        // Landing guide: a target halo on the top shoulders and a marker where the recruit
        // would touch down if dropped right now.
        if self.sim.recruit_ready() {
            let preview = self.sim.predict_drop();
            let tint = match preview.outcome {
                Landing::Perfect => [0.30, 1.0, 0.48],
                Landing::Good => [1.0, 0.82, 0.24],
                Landing::Bonk | Landing::Miss => [1.0, 0.36, 0.34],
            };
            let halo = Mat4::from_translation(Vec3::new(top.x, top.y + 0.05, 0.4))
                * lean_rot
                * Mat4::from_scale(Vec3::new(1.5, 0.55, 1.0));
            self.renderer.draw_overlay(&self.ring_thin_mesh, halo, WHITE, 0.6);
            let on_target = matches!(preview.outcome, Landing::Perfect | Landing::Good);
            let s = if preview.outcome == Landing::Perfect {
                1.3 + 0.2 * (t * 14.0).sin()
            } else {
                1.0
            };
            let y = if on_target { preview.land.y + 0.05 } else { preview.land.y + 0.25 };
            let m = Mat4::from_translation(Vec3::new(preview.land.x, y, 0.45))
                * Mat4::from_scale(Vec3::new(s, s * 0.55, 1.0));
            self.renderer.draw_overlay(&self.ring_mesh, m, tint, 0.98);
        }

        view_proj
    }
}

fn load_best(window: &Window, id: LevelId) -> Option<u32> {
    let storage = window.local_storage().ok()??;
    storage.get_item(id.storage_key()).ok()??.parse::<u32>().ok()
}

fn save_best(window: &Window, id: LevelId, score: u32) {
    if let Ok(Some(storage)) = window.local_storage() {
        let _ = storage.set_item(id.storage_key(), &score.to_string());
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
    bind_button("btn-alley", AppState::cycle_level)?;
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
