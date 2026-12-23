use std::cell::RefCell;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::{FixedTimestep, Rng};
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::courses::CourseId;
use crate::scene;
use crate::sim::{
    DropEvent, DropPhase, DropSim, GiftState, PreviewOutcome, ShotKind, SurfaceKind,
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

/// Meshes that depend on the generated street and are rebuilt per course.
struct CourseMeshes {
    world: GpuMesh,
    sky: GpuMesh,
    glows: Vec<GpuMesh>,
}

struct HudRefs {
    pins: Option<HtmlElement>,
    status: Option<HtmlElement>,
    popups: Option<HtmlElement>,
    course_btn: Option<HtmlElement>,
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

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    hud: HudRefs,
    renderer: Renderer,
    audio: SynthAudio,

    course_meshes: CourseMeshes,
    sleigh_mesh: GpuMesh,
    reindeer_mesh: GpuMesh,
    lead_mesh: GpuMesh,
    rein_mesh: GpuMesh,
    gift_meshes: Vec<GpuMesh>,
    vane_mesh: GpuMesh,
    guides: GpuGuides,
    snow_mesh: GpuMesh,
    spark_mesh: GpuMesh,
    puff_mesh: GpuMesh,

    sim: DropSim,
    best_scores: [Option<u32>; 4],
    new_best: bool,
    timestep: FixedTimestep,
    last_tap_ms: f64,
    last_time_ms: Option<f64>,
    finished_at_ms: f64,

    cam_x: f32,
    cam_shake: f32,
    vane_yaw: f32,
    /// Seconds since each house lit up (drives the celebratory flash).
    lit_age: Vec<f32>,
    snow: Vec<SnowParticle>,
    sparks: Vec<Spark>,
    popups: Vec<Popup>,
    fx_rng: Rng,

    last_hud_pins: String,
    last_hud_status: String,
    last_popups_html: String,
}

fn upload_course(renderer: &Renderer, sim: &DropSim) -> Result<CourseMeshes, String> {
    let world = renderer.upload_mesh(&scene::build_world(&sim.course))?;
    let sky = renderer.upload_mesh(&scene::build_sky(&sim.course))?;
    let mut glows = Vec::with_capacity(sim.course.houses.len());
    for h in &sim.course.houses {
        glows.push(renderer.upload_mesh(&scene::build_house_glow(h))?);
    }
    Ok(CourseMeshes { world, sky, glows })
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
            course_btn: get_el("btn-alley"),
            results: get_el("hud-scoreboard"),
            mute_btn: get_el("btn-mute"),
        };
        if let Some(reset_btn) = get_el("btn-reset") {
            reset_btn.set_text_content(Some("Restart"));
        }
        if let Some(results) = &hud.results {
            let _ = results.set_attribute("aria-label", "Course results");
        }

        let renderer = Renderer::from_canvas(&canvas)?;
        let sim = DropSim::new(CourseId::CalmSuburbia);
        let course_meshes = upload_course(&renderer, &sim)?;

        let mut gift_meshes = Vec::with_capacity(scene::GIFT_STYLES);
        for style in 0..scene::GIFT_STYLES {
            gift_meshes.push(renderer.upload_mesh(&scene::build_gift(style))?);
        }
        let g = scene::build_guides();
        let guides = GpuGuides {
            dash_outer: renderer.upload_mesh(&g.dash_outer)?,
            dash_inner: renderer.upload_mesh(&g.dash_inner)?,
            target_outer: renderer.upload_mesh(&g.target_outer)?,
            target_inner: renderer.upload_mesh(&g.target_inner)?,
        };

        let mut snow_rng = Rng::new(2026_1224);
        let mut snow = Vec::with_capacity(170);
        for _ in 0..170 {
            snow.push(SnowParticle {
                pos: Vec3::new(
                    snow_rng.range_f32(-26.0, 26.0),
                    snow_rng.range_f32(0.2, 20.0),
                    snow_rng.range_f32(-9.0, 9.0),
                ),
                fall_speed: snow_rng.range_f32(0.8, 1.9),
                drift_phase: snow_rng.range_f32(0.0, TAU),
            });
        }

        let best_scores = CourseId::ALL.map(|id| load_best(&window, id));
        let lit_age = vec![0.0; sim.course.houses.len()];

        let state = Self {
            sleigh_mesh: renderer.upload_mesh(&scene::build_sleigh())?,
            reindeer_mesh: renderer.upload_mesh(&scene::build_reindeer(false))?,
            lead_mesh: renderer.upload_mesh(&scene::build_reindeer(true))?,
            rein_mesh: renderer.upload_mesh(&scene::build_rein())?,
            vane_mesh: renderer.upload_mesh(&scene::build_vane())?,
            snow_mesh: renderer.upload_mesh(&scene::build_snowflake())?,
            spark_mesh: renderer.upload_mesh(&scene::build_spark())?,
            puff_mesh: renderer.upload_mesh(&scene::build_puff())?,
            window,
            canvas,
            hud,
            renderer,
            audio: SynthAudio::new(),
            course_meshes,
            gift_meshes,
            guides,
            cam_x: sim.sleigh_x + 3.0,
            sim,
            best_scores,
            new_best: false,
            timestep: FixedTimestep::new(1.0 / 120.0),
            last_tap_ms: -1000.0,
            last_time_ms: None,
            finished_at_ms: 0.0,
            cam_shake: 0.0,
            vane_yaw: 0.0,
            lit_age,
            snow,
            sparks: Vec::with_capacity(220),
            popups: Vec::new(),
            fx_rng: Rng::new(2026_777),
            last_hud_pins: String::new(),
            last_hud_status: String::new(),
            last_popups_html: String::new(),
        };
        state.sync_course_button();
        Ok(state)
    }

    fn select_course(&mut self, id: CourseId) {
        let rebuild = id != self.sim.course.id;
        self.sim = DropSim::new(id);
        if rebuild {
            match upload_course(&self.renderer, &self.sim) {
                Ok(meshes) => {
                    let old = std::mem::replace(&mut self.course_meshes, meshes);
                    self.renderer.delete_mesh(old.world);
                    self.renderer.delete_mesh(old.sky);
                    for m in old.glows {
                        self.renderer.delete_mesh(m);
                    }
                }
                Err(e) => web_sys::console::error_1(&e.into()),
            }
        }
        self.lit_age = vec![0.0; self.sim.course.houses.len()];
        self.cam_x = self.sim.sleigh_x + 3.0;
        self.cam_shake = 0.0;
        self.new_best = false;
        self.sparks.clear();
        self.popups.clear();
        self.timestep.reset();
        if let Some(el) = &self.hud.results {
            el.set_inner_html("");
        }
        self.sync_course_button();
    }

    fn cycle_course(&mut self) {
        self.select_course(self.sim.course.id.next());
    }

    fn restart(&mut self) {
        self.select_course(self.sim.course.id);
    }

    fn sync_course_button(&self) {
        if let Some(btn) = &self.hud.course_btn {
            let id = self.sim.course.id;
            btn.set_text_content(Some(&format!("Course: {} ▸", id.name())));
            let _ = btn.set_attribute(
                "title",
                &format!("{} — Click or press 1-4 to switch course", id.subtitle()),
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
            DropPhase::Flying => {
                let _ = self.sim.drop_gift();
            }
            DropPhase::Finished => {
                // Brief guard so a frantic last tap doesn't skip the results.
                if now_ms - self.finished_at_ms > 900.0 {
                    if self.sim.stars >= 1 {
                        self.cycle_course();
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
            "1" => self.select_course(CourseId::CalmSuburbia),
            "2" => self.select_course(CourseId::AlpineRoofs),
            "3" => self.select_course(CourseId::BlusteryAlley),
            "4" => self.select_course(CourseId::ReindeerBlitz),
            "n" | "N" => self.cycle_course(),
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
                DropEvent::Dropped => self.audio.play_gift_drop(),
                DropEvent::Bounce { pos, speed, kind } => {
                    let intensity = (speed / 16.0).clamp(0.1, 1.0);
                    let p = Vec3::new(pos.x, pos.y, 0.0);
                    match kind {
                        SurfaceKind::Roof => {
                            self.audio.play_wood_thump(intensity);
                            self.spawn_sparks(p, 7, &[[0.95, 0.98, 1.0]], 2.4, 0.8, 7.0);
                        }
                        SurfaceKind::Wall | SurfaceKind::Chimney => {
                            self.audio.play_pin_hit(intensity, 0.0, false);
                            self.spawn_sparks(p, 4, &[[0.74, 0.34, 0.26], [0.9, 0.9, 0.95]], 2.0, 0.6, 9.0);
                        }
                        SurfaceKind::Awning | SurfaceKind::Snowman => {
                            self.audio.play_bumper_boing(intensity);
                            self.spawn_sparks(p, 12, &[[0.95, 0.98, 1.0], [1.0, 0.82, 0.22]], 3.6, 1.2, 8.0);
                            if speed > 6.0 {
                                self.push_popup(p, "BOING!".to_string(), "score-pop tone-miss", 0.8);
                            }
                        }
                        SurfaceKind::Ground => {
                            self.audio.play_snow_plop();
                            self.spawn_sparks(p, 12, &[[0.95, 0.98, 1.0], [0.78, 0.88, 1.0]], 3.0, 1.4, 9.0);
                        }
                    }
                }
                DropEvent::Delivered {
                    house,
                    pos,
                    points,
                    multiplier,
                    shot,
                    repeat,
                } => {
                    let p = Vec3::new(pos.x, pos.y, 0.0);
                    self.audio
                        .play_chimney_chime(multiplier.saturating_sub(1), shot != ShotKind::RimIn);
                    let fancy = matches!(shot, ShotKind::BankShot | ShotKind::TrickShot);
                    let count = if repeat { 10 } else if fancy { 44 } else { 26 };
                    self.spawn_sparks(p, count, &CONFETTI, 5.5, 4.2, 9.0);
                    if let Some(age) = self.lit_age.get_mut(house) {
                        if !repeat {
                            *age = 0.0;
                        }
                    }
                    let label = if repeat {
                        "Extra gift!".to_string()
                    } else if multiplier > 1 {
                        format!("{} ×{multiplier}", shot.label())
                    } else {
                        shot.label().to_string()
                    };
                    let class = if fancy || multiplier >= 4 {
                        "score-pop tone-big"
                    } else {
                        "score-pop"
                    };
                    self.push_popup(
                        p + Vec3::Y * 0.6,
                        format!("+{points}<small>{label}</small>"),
                        class,
                        1.6,
                    );
                    if fancy {
                        self.cam_shake = (self.cam_shake + 0.12).min(0.2);
                    }
                }
                DropEvent::Missed { pos, streak_lost } => {
                    let text = if streak_lost >= 2 {
                        format!("Missed — ×{} combo lost!", (streak_lost + 1).min(8))
                    } else {
                        "Missed!".to_string()
                    };
                    self.push_popup(
                        Vec3::new(pos.x, pos.y + 0.8, 0.0),
                        text,
                        "score-pop tone-miss",
                        1.2,
                    );
                    if streak_lost >= 2 {
                        self.audio.play_elf_giggle(-0.6);
                    }
                }
                DropEvent::Finished { stars, bonus } => {
                    self.finished_at_ms = now_ms;
                    self.audio.play_fanfare(match stars {
                        3 => FanfareKind::Strike,
                        1 | 2 => FanfareKind::Spare,
                        _ => FanfareKind::Gutter,
                    });
                    let idx = self.sim.course.id as usize;
                    let score = self.sim.score;
                    self.new_best = score > 0 && self.best_scores[idx].map(|b| score > b).unwrap_or(true);
                    if self.new_best {
                        self.best_scores[idx] = Some(score);
                        save_best(&self.window, self.sim.course.id, score);
                    }
                    if stars == 3 {
                        let c = Vec3::new(self.cam_x, 11.0, 0.0);
                        self.spawn_sparks(c, 70, &CONFETTI, 9.0, 3.0, 6.0);
                    }
                    self.show_results(stars, bonus);
                }
            }
        }
    }

    fn show_results(&self, stars: u8, bonus: u32) {
        let Some(el) = &self.hud.results else { return };
        let star_str: String = (0..3).map(|i| if i < stars { '★' } else { '☆' }).collect();
        let verdict = match stars {
            3 => "Every chimney filled — a perfect Christmas Eve!",
            2 => "Nearly the whole street is glowing!",
            1 => "A few happy households. Santa can do better!",
            _ => "Coal for Santa. The street stayed dark…",
        };
        let bonus_line = if bonus > 0 {
            format!("<div>Spare gift bonus: +{bonus}</div>")
        } else {
            String::new()
        };
        let best_line = if self.new_best {
            "<div class=\"result-new\">New best score!</div>".to_string()
        } else {
            match self.best_scores[self.sim.course.id as usize] {
                Some(b) => format!("<div>Best: {b}</div>"),
                None => String::new(),
            }
        };
        el.set_inner_html(&format!(
            "<div class=\"result-card\"><div class=\"result-stars\">{star_str}</div>\
             <div>{verdict}</div>\
             <div class=\"result-score\">{} / {} houses • Score {}</div>\
             {bonus_line}{best_line}\
             <div>Best combo: ×{}</div></div>",
            self.sim.lit_count(),
            self.sim.lit.len(),
            self.sim.score,
            self.sim.best_streak.clamp(1, 8),
        ));
    }

    fn frame(&mut self, now_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);

        let sim = &mut self.sim;
        self.timestep.advance(raw_dt, |dt| sim.step(dt));
        self.handle_events(now_ms);

        let t = self.sim.elapsed;
        let wind = self.sim.wind();
        for age in &mut self.lit_age {
            *age += raw_dt;
        }

        // Weathervanes swing round to point downwind, jittering in light air.
        let vane_target = if wind >= 0.0 { 0.0 } else { PI };
        let follow = (1.0 - (-(1.2 + wind.abs()) * raw_dt).exp()).clamp(0.0, 1.0);
        self.vane_yaw += (vane_target - self.vane_yaw) * follow;

        // Camera leads the sleigh in its direction of travel.
        let speed = self.sim.course.spec.sleigh_speed.max(0.1);
        let lead = (self.sim.sleigh_vx / speed).clamp(-1.0, 1.0) * 4.0;
        let desired = (self.sim.sleigh_x + lead).clamp(-2.0, self.sim.course.length + 2.0);
        let k = (1.0 - (-3.2 * raw_dt).exp()).clamp(0.0, 1.0);
        self.cam_x += (desired - self.cam_x) * k;
        self.cam_shake = (self.cam_shake - raw_dt * 0.9).max(0.0);

        // Snow rides the wind and wraps around the camera.
        for flake in &mut self.snow {
            flake.pos.y -= flake.fall_speed * raw_dt;
            flake.pos.x += ((t * 0.8 + flake.drift_phase).sin() * 0.4 + wind * 0.75) * raw_dt;
            if flake.pos.y < 0.05 {
                flake.pos.y = 20.0;
            }
            let rel = flake.pos.x - self.cam_x;
            if rel > 26.0 {
                flake.pos.x -= 52.0;
            } else if rel < -26.0 {
                flake.pos.x += 52.0;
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
        let best_str = self.best_scores[self.sim.course.id as usize]
            .map(|b| b.to_string())
            .unwrap_or_else(|| "—".to_string());
        let pins_text = format!(
            "Lit: {}/{} • Gifts: {} • Score: {} (Best: {best_str}) • Combo ×{}",
            self.sim.lit_count(),
            self.sim.lit.len(),
            self.sim.gifts_left,
            self.sim.score,
            self.sim.multiplier(),
        );
        if pins_text != self.last_hud_pins {
            if let Some(el) = &self.hud.pins {
                el.set_text_content(Some(&pins_text));
            }
            self.last_hud_pins = pins_text;
        }

        let status_text = match self.sim.phase {
            DropPhase::Flying => {
                let w = self.sim.wind();
                let wind_str = if w.abs() < 0.35 {
                    "Wind: calm".to_string()
                } else {
                    let n = if w.abs() > 3.2 { 3 } else if w.abs() > 1.4 { 2 } else { 1 };
                    let arrow = if w > 0.0 { "→" } else { "←" };
                    format!("Wind: {}", arrow.repeat(n))
                };
                // Compact stats live here too: the top bar subtitle is hidden on phones.
                let gifts = self.sim.gifts_left;
                let lit = format!("{}/{} lit", self.sim.lit_count(), self.sim.lit.len());
                if gifts == 0 {
                    format!("{wind_str} • {lit} • Sack's empty — fingers crossed!")
                } else if self.sim.multiplier() > 1 {
                    format!(
                        "{wind_str} • {gifts} gifts • {lit} • Combo ×{} — tap to drop!",
                        self.sim.multiplier()
                    )
                } else {
                    format!("{wind_str} • {gifts} gifts • {lit} • Tap or Space to drop!")
                }
            }
            DropPhase::Finished => {
                let ready = now_ms - self.finished_at_ms > 900.0;
                if !ready {
                    "Ho ho ho!".to_string()
                } else if self.sim.stars >= 1 {
                    "Tap or Space for the next course • R to replay".to_string()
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
        let shake = if self.cam_shake > 0.002 {
            Vec3::new(
                (t * 58.0).sin() * self.cam_shake,
                (t * 49.0).cos() * self.cam_shake * 0.8,
                0.0,
            )
        } else {
            Vec3::ZERO
        };

        // Pull the camera back on narrow (portrait) screens so the drop arc stays in view.
        let aspect = (target_w as f32) / (target_h.max(1) as f32);
        let dist = 23.0 * (1.55 / aspect).clamp(1.0, 1.75);
        let cam_pos = Vec3::new(self.cam_x, 9.8, dist) + shake;
        let cam_target = Vec3::new(self.cam_x, 8.1, 0.0) + shake * 0.4;
        let proj =
            glam::camera::rh::proj::opengl::perspective(50.0_f32.to_radians(), aspect, 0.1, 170.0);
        let view = glam::camera::rh::view::look_at_mat4(cam_pos, cam_target, Vec3::Y);
        let view_proj = proj * view;

        let sleigh_pos = Vec3::new(self.sim.sleigh_x, self.sim.sleigh_y(), 0.0);

        // Warm window light spills from the lit houses nearest the camera.
        let mut point_pos = [Vec3::new(0.0, -50.0, 0.0); 4];
        let mut point_col = [[0.0_f32; 3]; 4];
        point_pos[0] = sleigh_pos + Vec3::new(0.0, -0.6, 1.6);
        point_col[0] = [1.0, 0.72, 0.38];
        let mut lit: Vec<(f32, usize)> = self
            .sim
            .course
            .houses
            .iter()
            .enumerate()
            .filter(|(i, _)| self.sim.lit[*i])
            .map(|(i, h)| ((h.x - self.cam_x).abs(), i))
            .collect();
        lit.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (slot, (_, i)) in lit.iter().take(3).enumerate() {
            let h = &self.sim.course.houses[*i];
            point_pos[slot + 1] = Vec3::new(h.x, h.wall_h * 0.5, scene::HOUSE_HALF_D + 2.4);
            point_col[slot + 1] = [1.15, 0.78, 0.40];
        }

        let env = LightingEnv {
            clear_color: [0.035, 0.06, 0.16],
            fog_color: [0.06, 0.10, 0.23],
            light_dir: Vec3::new(-0.36, 0.78, 0.56).normalize(),
            key_color: [0.84, 0.90, 1.04],
            sky_color: [0.40, 0.56, 0.90],
            ground_color: [0.20, 0.26, 0.44],
            point_pos,
            point_col,
        };
        self.renderer
            .begin_frame_env(target_w as i32, target_h as i32, &env, view_proj, cam_pos);

        let white = [1.0, 1.0, 1.0];
        self.renderer
            .draw_mesh(&self.course_meshes.world, Mat4::IDENTITY, white, 0.22, 0.0);
        let twinkle = 0.9 + 0.1 * (t * 2.2).sin();
        self.renderer.draw_mesh(
            &self.course_meshes.sky,
            Mat4::IDENTITY,
            [twinkle, twinkle, twinkle],
            0.0,
            1.0,
        );

        // House windows + fairy lights: dim until delivered, then flash on and twinkle.
        for (i, glow) in self.course_meshes.glows.iter().enumerate() {
            if self.sim.lit[i] {
                let flash = 1.0 + 0.9 * (-3.5 * self.lit_age[i]).exp();
                let tw = flash * (0.92 + 0.08 * (t * 5.0 + i as f32 * 1.7).sin());
                self.renderer
                    .draw_mesh(glow, Mat4::IDENTITY, [tw, tw, tw], 0.1, 0.96);
            } else {
                self.renderer
                    .draw_mesh(glow, Mat4::IDENTITY, [0.20, 0.23, 0.34], 0.3, 0.0);
            }
        }

        // Weathervanes
        let wobble = (t * 7.0).sin() * 0.35 / (1.0 + wind.abs() * 1.5);
        for h in self.sim.course.houses.iter().filter(|h| h.has_vane) {
            let m = Mat4::from_translation(scene::vane_pivot(h))
                * Mat4::from_rotation_y(self.vane_yaw + wobble);
            self.renderer.draw_mesh(&self.vane_mesh, m, white, 0.6, 0.25);
        }

        // Santa's sleigh + reindeer team, banking through the turn at each end of the street.
        let speed = self.sim.course.spec.sleigh_speed.max(0.1);
        let heading = (self.sim.sleigh_vx / speed).clamp(-1.0, 1.0);
        let yaw = heading.acos();
        let team = Mat4::from_translation(sleigh_pos)
            * Mat4::from_rotation_y(yaw)
            * Mat4::from_rotation_x(-yaw.sin() * 0.3)
            * Mat4::from_rotation_z(0.04 * (t * 1.4 + 1.2).sin());
        self.renderer
            .draw_mesh(&self.sleigh_mesh, team, white, 0.4, 0.08);
        let gallop = 7.0 + speed * 0.5;
        for (i, x) in [2.7_f32, 4.15, 5.6].into_iter().enumerate() {
            let phase = t * gallop + i as f32 * 1.3;
            let local = Mat4::from_translation(Vec3::new(x, 0.15 + 0.12 * phase.sin(), 0.0))
                * Mat4::from_rotation_z(0.10 * phase.cos());
            let mesh = if i == 2 { &self.lead_mesh } else { &self.reindeer_mesh };
            self.renderer
                .draw_mesh(mesh, team * local, white, 0.2, if i == 2 { 0.12 } else { 0.04 });
        }
        for z in [-0.2_f32, 0.2] {
            let rein = team
                * Mat4::from_translation(Vec3::new(1.05, 0.62, z))
                * Mat4::from_rotation_z(-0.085)
                * Mat4::from_scale(Vec3::new(4.9, 1.0, 1.0));
            self.renderer.draw_mesh(&self.rein_mesh, rein, white, 0.1, 0.0);
        }

        // Tumbling gifts
        for g in &self.sim.gifts {
            let mesh = &self.gift_meshes[g.style as usize % self.gift_meshes.len()];
            let m = Mat4::from_translation(Vec3::new(g.pos.x, g.pos.y, 0.0))
                * Mat4::from_rotation_z(g.angle)
                * Mat4::from_rotation_y(g.angle * 0.37 + g.id as f32);
            if g.pos.y < 3.5 {
                self.renderer.draw_shadow(mesh, m, 0.0);
            }
            let (tint, emissive) = if g.state == GiftState::Live {
                (white, 0.22)
            } else {
                ([0.62, 0.66, 0.78], 0.0)
            };
            self.renderer.draw_mesh(mesh, m, tint, 0.45, emissive);
        }

        // Confetti, snow puffs & sparkles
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
        let streak = Vec3::new(1.0 + wind.abs() * 0.55, 1.0, 1.0);
        for flake in &self.snow {
            let m = Mat4::from_translation(flake.pos) * Mat4::from_scale(streak);
            self.renderer
                .draw_mesh(&self.snow_mesh, m, [0.96, 0.98, 1.0], 0.0, 0.8);
        }

        // Chimney smoke from every house still waiting for its gift (drifts with the wind)
        for (i, h) in self.sim.course.houses.iter().enumerate() {
            if self.sim.lit[i] {
                continue;
            }
            for k in 0..3 {
                let phase = (t * 0.42 + k as f32 / 3.0 + i as f32 * 0.37).fract();
                let rise = phase * 2.6;
                let pos = Vec3::new(
                    h.chimney_x + wind * 0.22 * rise * rise + (t * 1.3 + k as f32 * 2.0).sin() * 0.08,
                    h.chimney_top + 0.2 + rise,
                    0.0,
                );
                let m = Mat4::from_translation(pos) * Mat4::from_scale(Vec3::splat(0.5 + phase * 0.9));
                self.renderer.draw_translucent(
                    &self.puff_mesh,
                    m,
                    [0.78, 0.82, 0.92],
                    0.55,
                    0.30 * (1.0 - phase),
                );
            }
        }

        // Bombsight: predicted drop arc + landing ring (green when it's a clean swish)
        if self.sim.phase == DropPhase::Flying && self.sim.gifts_left > 0 {
            let preview = self.sim.predict_drop();
            let tint = match preview.outcome {
                PreviewOutcome::Chimney(i) if !self.sim.lit[i] => [0.30, 1.0, 0.48],
                PreviewOutcome::Chimney(_) => [0.55, 0.80, 0.62],
                PreviewOutcome::Surface => [1.0, 0.80, 0.22],
                PreviewOutcome::Ground => [0.82, 0.88, 1.0],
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
                let m = Mat4::from_translation(Vec3::new(mid.x, mid.y, 0.0))
                    * Mat4::from_rotation_z(delta.y.atan2(delta.x))
                    * Mat4::from_scale(Vec3::new(len.min(0.6), 1.0, 1.0));
                self.renderer
                    .draw_overlay(&self.guides.dash_outer, m, white, 0.5);
                self.renderer
                    .draw_overlay(&self.guides.dash_inner, m, tint, 0.98);
            }
            if let Some(end) = pts.last() {
                let on_target = matches!(preview.outcome, PreviewOutcome::Chimney(_));
                let s = if on_target {
                    1.35 + 0.2 * (t * 14.0).sin()
                } else {
                    1.0 + 0.08 * (t * 6.0).sin()
                };
                let m = Mat4::from_translation(Vec3::new(end.x, end.y, 0.0))
                    * Mat4::from_scale(Vec3::splat(s));
                self.renderer
                    .draw_overlay(&self.guides.target_outer, m, white, 0.5);
                self.renderer
                    .draw_overlay(&self.guides.target_inner, m, tint, 0.98);
            }
        }

        view_proj
    }
}

fn load_best(window: &Window, id: CourseId) -> Option<u32> {
    let storage = window.local_storage().ok()??;
    storage.get_item(id.storage_key()).ok()??.parse::<u32>().ok()
}

fn save_best(window: &Window, id: CourseId, score: u32) {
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
    bind_button("btn-alley", AppState::cycle_course)?;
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
