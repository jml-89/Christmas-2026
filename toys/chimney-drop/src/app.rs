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
use crate::route::{Night, NightEvent, Perk, Stage};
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

const NIGHT_BEST_KEY: &str = "chimney-drop.best.night";
/// Seconds over which the picture fades back in after the sleigh arrives somewhere new.
const FADE_IN: f32 = 0.35;
/// The tail of an intermission over which the picture fades out.
const FADE_OUT: f32 = 0.25;
/// How long drops stay locked after the sleigh arrives at a new street or the depot.
const ARRIVAL_LOCK_MS: f64 = 600.0;
/// How long a results card must be up before a tap can dismiss it.
const RESULTS_GUARD_MS: f64 = 900.0;
const NIGHT_RESULTS_GUARD_MS: f64 = 2200.0;
const CARD_CLASS: &str = "scoreboard-wrap drop-card";
const TOAST_CLASS: &str = "scoreboard-wrap drop-card is-toast";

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
    /// The Christmas Eve Route in progress; `None` on a practice street.
    night: Option<Night>,
    night_serial: u32,
    night_best: Option<u32>,
    nights_started: u32,
    /// Seconds left on the message card under the top bar, if one is showing.
    toast: Option<f32>,
    /// 1 right after a street swap, easing to 0 as the picture fades back in.
    fade_in: f32,
    last_opacity: f32,
    /// Smoothed copy of the night's dawn glow so bought-back time doesn't pop the sky.
    dawn_vis: f32,
    /// `?demo` in the URL lets Santa fly himself — handy for previews.
    demo: bool,
    /// Latest animation-frame timestamp: the one clock every tap guard is measured on.
    now_ms: f64,
    /// Drops are ignored until this time, so a tap that hurried the reindeer along can't
    /// also throw a gift at a street the player hasn't seen yet.
    input_lock_until_ms: f64,
    /// Perk picked at the depot, announced again on the next street's card.
    fresh_perk: Option<Perk>,
    /// Set once the player has dropped a gift, to retire the "tap to drop" prompt.
    has_dropped: bool,
    last_perk_legend: String,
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
            let _ = results.set_attribute("aria-label", "Game messages and results");
            let _ = results.set_attribute("role", "status");
            let _ = results.set_attribute("aria-live", "polite");
            results.set_class_name(CARD_CLASS);
        }
        let _ = canvas.set_attribute(
            "aria-label",
            "Santa's Chimney Drop: tap or press Space to drop a gift from the sleigh",
        );
        if let Some(body) = document.body() {
            body.set_class_name(&format!("{} drop-toy", body.class_name()));
        }

        let url = document.url().unwrap_or_default();
        let demo = url.contains("?demo") || url.contains("&demo");

        let renderer = Renderer::from_canvas(&canvas)?;
        let (night, sim) = Night::begin(night_seed(0));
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

        let best_scores = CourseId::ALL.map(|id| load_best(&window, id.storage_key()));
        let night_best = load_best(&window, NIGHT_BEST_KEY);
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
            night_serial: night.serial,
            night: Some(night),
            night_best,
            nights_started: 1,
            toast: None,
            fade_in: 0.0,
            last_opacity: 1.0,
            dawn_vis: 0.0,
            demo,
            now_ms: 0.0,
            input_lock_until_ms: 0.0,
            fresh_perk: None,
            has_dropped: false,
            last_perk_legend: String::new(),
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

    /// Uploads the active street's meshes and frees the previous street's.
    fn rebuild_course_meshes(&mut self) {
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

    /// Resets everything that belongs to the street just left behind.
    fn enter_street(&mut self) {
        self.lit_age = vec![0.0; self.sim.course.houses.len()];
        self.cam_x = if self.sim.course.depot {
            self.depot_centre()
        } else {
            self.sim.sleigh_x + 3.0
        };
        self.cam_shake = 0.0;
        self.sparks.clear();
        self.popups.clear();
        self.fade_in = 1.0;
        self.input_lock_until_ms = self.now_ms + ARRIVAL_LOCK_MS;
    }

    /// Shows `html` in the card under the top bar (`toast` cards sit low, clear of the sleigh).
    fn set_results_html(&self, html: &str, toast: bool) {
        if let Some(el) = &self.hud.results {
            el.set_class_name(if toast { TOAST_CLASS } else { CARD_CLASS });
            el.set_inner_html(html);
        }
    }

    /// Leaving a night early still counts what it earned toward the best night.
    fn bank_night_best(&mut self) -> bool {
        let Some(night) = &self.night else {
            return false;
        };
        let score = night.total_score(&self.sim);
        let new_best = score > 0 && self.night_best.map(|b| score > b).unwrap_or(true);
        if new_best {
            self.night_best = Some(score);
            save_best(&self.window, NIGHT_BEST_KEY, score);
        }
        new_best
    }

    /// Leaves the night route (if any) for a free-play practice street.
    fn select_course(&mut self, id: CourseId) {
        let rebuild = self.night.is_some() || id != self.sim.course.id;
        self.bank_night_best();
        self.night = None;
        self.fresh_perk = None;
        self.sim = DropSim::new(id);
        if rebuild {
            self.rebuild_course_meshes();
        }
        self.enter_street();
        self.new_best = false;
        self.toast = None;
        self.timestep.reset();
        self.set_results_html("", false);
        self.sync_course_button();
    }

    /// Starts a fresh Christmas Eve Route from its first street.
    fn start_night(&mut self) {
        self.bank_night_best();
        self.fresh_perk = None;
        let (night, sim) = Night::begin(night_seed(self.nights_started));
        self.nights_started += 1;
        self.sim = sim;
        self.night_serial = night.serial;
        self.night = Some(night);
        self.rebuild_course_meshes();
        self.enter_street();
        self.new_best = false;
        self.toast = None;
        self.timestep.reset();
        self.set_results_html("", false);
        self.sync_course_button();
    }

    /// Night Route → the four practice streets → back to the Night Route.
    fn cycle_course(&mut self) {
        if self.night.is_some() {
            self.select_course(CourseId::ALL[0]);
        } else if self.sim.course.id == CourseId::ALL[CourseId::ALL.len() - 1] {
            self.start_night();
        } else {
            self.select_course(self.sim.course.id.next());
        }
    }

    fn restart(&mut self) {
        if self.night.is_some() {
            self.start_night();
        } else {
            self.select_course(self.sim.course.id);
        }
    }

    /// Street position midway between the outer depot chimneys.
    fn depot_centre(&self) -> f32 {
        let houses = &self.sim.course.houses;
        match (houses.first(), houses.last()) {
            (Some(a), Some(b)) => (a.chimney_x + b.chimney_x) * 0.5,
            _ => self.sim.course.length * 0.5,
        }
    }

    fn depot_half_span(&self) -> f32 {
        let houses = &self.sim.course.houses;
        match (houses.first(), houses.last()) {
            (Some(a), Some(b)) => (b.chimney_x - a.chimney_x) * 0.5,
            _ => 8.0,
        }
    }

    fn sync_course_button(&self) {
        let Some(btn) = &self.hud.course_btn else {
            return;
        };
        if self.night.is_some() {
            btn.set_text_content(Some("Night Route ▸"));
            let _ = btn.set_attribute(
                "title",
                "Light street after street before dawn — click or press 1-4 for a practice street",
            );
        } else {
            let id = self.sim.course.id;
            btn.set_text_content(Some(&format!("{} ▸", id.name())));
            let _ = btn.set_attribute(
                "title",
                &format!(
                    "Practice street: {} — click or press 1-4 to switch street, 0 for the Night Route",
                    id.subtitle()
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

    fn handle_primary_tap(&mut self) {
        let now_ms = self.now_ms;
        if now_ms - self.last_tap_ms < 60.0 {
            return;
        }
        self.last_tap_ms = now_ms;
        self.audio.unlock();
        let arriving = now_ms < self.input_lock_until_ms;

        if let Some(night) = &mut self.night {
            if night.stage == Stage::Over {
                // Guard so the taps of a frantic finish don't skip the results.
                if now_ms - self.finished_at_ms > NIGHT_RESULTS_GUARD_MS {
                    self.start_night();
                    self.audio.play_meter_lock(0);
                }
            } else if night.in_intermission() {
                night.skip_intermission();
            } else if !arriving && self.sim.drop_gift() {
                self.has_dropped = true;
            }
            return;
        }

        match self.sim.phase {
            DropPhase::Flying => {
                if !arriving && self.sim.drop_gift() {
                    self.has_dropped = true;
                }
            }
            DropPhase::Finished => {
                if now_ms - self.finished_at_ms > RESULTS_GUARD_MS {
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

    /// Demo pilot: drops whenever the bombsight shows a chimney still waiting for its gift.
    fn demo_autopilot(&mut self) {
        let now_ms = self.now_ms;
        let finished = match &self.night {
            Some(night) => night.stage == Stage::Over,
            None => self.sim.phase == DropPhase::Finished,
        };
        if finished {
            if now_ms - self.finished_at_ms > 4000.0 {
                self.handle_primary_tap();
            }
            return;
        }
        if now_ms < self.input_lock_until_ms || !self.sim.can_drop() || self.sim.live_gifts() > 0 {
            return;
        }
        if let PreviewOutcome::Chimney(i) = self.sim.predict_drop().outcome {
            if !self.sim.lit[i] {
                let _ = self.sim.drop_gift();
            }
        }
    }

    fn on_key_down(&mut self, ev: &KeyboardEvent) {
        if ev.repeat() || ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        // A focused button or link keeps Space/Enter for itself.
        let on_control = self
            .window
            .document()
            .and_then(|d| d.active_element())
            .map(|el| matches!(el.tag_name().as_str(), "BUTTON" | "A" | "INPUT" | "SELECT" | "TEXTAREA"))
            .unwrap_or(false);
        match ev.key().as_str() {
            " " | "Enter" | "ArrowDown" => {
                if on_control {
                    return;
                }
                ev.prevent_default();
                self.handle_primary_tap();
            }
            "0" => self.start_night(),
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
        let on_route = self.night.is_some();
        let at_depot = self.sim.course.depot;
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
                    if at_depot {
                        // The night's PerkGained event announces what the drop chose.
                        continue;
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
                DropEvent::Missed {
                    pos,
                    streak_lost,
                    guarded,
                } => {
                    let text = if at_depot {
                        "Missed the lot!".to_string()
                    } else if guarded {
                        "Missed — mittens saved the combo!".to_string()
                    } else if streak_lost >= 2 {
                        format!(
                            "Missed — ×{} combo lost!",
                            (streak_lost + 1).min(self.sim.mods.max_multiplier)
                        )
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
                DropEvent::Finished { .. } if on_route => {
                    // Streets on the route are scored by the night, not by stars.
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
                        save_best(&self.window, self.sim.course.id.storage_key(), score);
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

    fn show_toast(&mut self, html: String, ttl: f32) {
        self.set_results_html(&format!("<div class=\"result-card\">{html}</div>"), true);
        self.toast = Some(ttl);
    }

    fn handle_night_events(&mut self, now_ms: f64) {
        let Some(night) = &mut self.night else {
            return;
        };
        let events = night.drain_events();
        let night_offer = night.offer;
        for ev in events {
            match ev {
                NightEvent::StreetStart { number } => {
                    let spec = &self.sim.course.spec;
                    let goal = if number == 1 {
                        "Light every house to buy time before dawn"
                    } else {
                        spec.subtitle
                    };
                    // Repeat the perk just picked: its own card is cut short by the flight on.
                    let perk_line = match self.fresh_perk.take() {
                        Some(perk) => format!(
                            "<div class=\"result-new\">{} {}: {}</div>",
                            perk.icon(),
                            perk.name(),
                            perk.blurb()
                        ),
                        None => String::new(),
                    };
                    let manifest = format!(
                        "{} houses • {} gifts in the sack",
                        self.sim.course.houses.len(),
                        self.sim.gifts_left
                    );
                    self.show_toast(
                        format!(
                            "<div class=\"result-score\">Street {number} · {}</div>\
                             <div>{goal}</div><div>{manifest}</div>{perk_line}",
                            spec.name
                        ),
                        3.2,
                    );
                }
                NightEvent::StreetLit {
                    flawless,
                    seconds,
                    gifts,
                    points,
                } => {
                    self.audio.play_fanfare(if flawless {
                        FanfareKind::Strike
                    } else {
                        FanfareKind::Spare
                    });
                    let c = Vec3::new(self.cam_x, 11.0, 0.0);
                    self.spawn_sparks(c, if flawless { 60 } else { 30 }, &CONFETTI, 8.0, 3.0, 6.0);
                    let title = if flawless { "Flawless street!" } else { "Street lit!" };
                    let time_line = if seconds >= 0.5 {
                        format!("+{seconds:.0}s before dawn")
                    } else {
                        "Clock already full".to_string()
                    };
                    let gift_line = if gifts > 0 {
                        format!(" • +{gifts} gift")
                    } else {
                        String::new()
                    };
                    let lost = self.sim.misses;
                    let hint = if flawless {
                        "Not a gift lost! Next stop: the elf depot".to_string()
                    } else {
                        format!(
                            "{lost} gift{} lost — lose none for a bigger bonus. Next: the elf depot",
                            if lost == 1 { "" } else { "s" }
                        )
                    };
                    self.show_toast(
                        format!(
                            "<div class=\"result-score\">{title}</div>\
                             <div class=\"result-new\">{time_line} • +{points}{gift_line}</div>\
                             <div>{hint}</div>"
                        ),
                        3.0,
                    );
                }
                NightEvent::StreetLeftDark { dark } => {
                    self.audio.play_fanfare(FanfareKind::Gutter);
                    let houses = if dark == 1 { "house" } else { "houses" };
                    self.show_toast(
                        format!(
                            "<div class=\"result-score\">Sack's empty!</div>\
                             <div>{dark} {houses} left dark — no time bonus, no depot</div>\
                             <div>The elves slip you 2 extra gifts for the next street</div>"
                        ),
                        3.0,
                    );
                }
                NightEvent::DepotOpen => {
                    let offers: Vec<String> = night_offer
                        .iter()
                        .map(|p| format!("{} {}", p.icon(), p.name()))
                        .collect();
                    self.show_toast(
                        format!(
                            "<div class=\"result-score\">Elf Depot</div>\
                             <div>The clock is stopped — take a lap and read the signs</div>\
                             <div>{}</div>",
                            offers.join(" · ")
                        ),
                        5.0,
                    );
                }
                NightEvent::PerkGained { perk, hut } => {
                    self.fresh_perk = Some(perk);
                    self.audio.play_fanfare(FanfareKind::Spare);
                    if let Some(h) = self.sim.course.houses.get(hut) {
                        let p = Vec3::new(h.chimney_x, h.chimney_top, 0.0);
                        self.spawn_sparks(p, 40, &CONFETTI, 6.0, 4.2, 9.0);
                    }
                    self.show_toast(
                        format!(
                            "<div class=\"result-score\">{} {}</div><div class=\"result-new\">{}</div>",
                            perk.icon(),
                            perk.name(),
                            perk.blurb()
                        ),
                        3.0,
                    );
                }
                NightEvent::PerkMissed => {
                    self.audio.play_elf_giggle(-0.4);
                    self.show_toast(
                        "<div class=\"result-score\">No perk this time</div>\
                         <div>The elves shrug and wave you on</div>"
                            .to_string(),
                        3.0,
                    );
                }
                NightEvent::DawnWarning { seconds } => {
                    self.audio.play_meter_lock(if seconds <= 10 { 2 } else { 1 });
                    let p = Vec3::new(self.sim.sleigh_x, self.sim.sleigh_y() + 1.6, 0.0);
                    self.push_popup(
                        p,
                        format!("{seconds} seconds to dawn!"),
                        "score-pop tone-big",
                        1.8,
                    );
                }
                NightEvent::Dawn => {
                    self.finished_at_ms = now_ms;
                    self.show_night_results();
                }
            }
        }
    }

    fn show_night_results(&mut self) {
        let new_best = self.bank_night_best();
        self.new_best = new_best;
        let Some(night) = &self.night else { return };
        let score = night.total_score(&self.sim);
        self.audio.play_fanfare(if night.streets_lit >= 3 {
            FanfareKind::Strike
        } else if night.streets_lit >= 1 {
            FanfareKind::Spare
        } else {
            FanfareKind::Gutter
        });
        let verdict = match night.streets_lit {
            0 => "Dawn already? The reindeer need a word.",
            1..=3 => "A good start — the village woke up smiling.",
            4..=7 => "Street after street aglow. Fine sleigh work!",
            _ => "A legendary Christmas Eve. Ho ho ho!",
        };
        let perks = perk_chips(night);
        let perk_line = if perks.is_empty() {
            String::new()
        } else {
            format!("<div>Perks: {perks}</div>")
        };
        let best_line = if new_best {
            "<div class=\"result-new\">New best night!</div>".to_string()
        } else {
            match self.night_best {
                Some(b) => format!("<div>Best night: {b}</div>"),
                None => String::new(),
            }
        };
        let streets = if night.streets_lit == 1 { "street" } else { "streets" };
        let reached = night.street_number();
        let html = format!(
            "<div class=\"result-card\"><div class=\"result-stars\">🌅</div>\
             <div>{verdict}</div>\
             <div class=\"result-score\">Score {score}</div>\
             <div>{} houses lit • {} {streets} fully lit</div>\
             <div>Reached street {reached} • Best combo ×{}</div>\
             {perk_line}{best_line}</div>",
            night.total_houses(&self.sim),
            night.streets_lit,
            night.best_streak.clamp(1, night.perks.mods().max_multiplier),
        );
        self.toast = None;
        self.set_results_html(&html, false);
        if night.streets_lit >= 3 {
            let c = Vec3::new(self.cam_x, 11.0, 0.0);
            self.spawn_sparks(c, 70, &CONFETTI, 9.0, 3.0, 6.0);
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
        el.set_class_name(CARD_CLASS);
        el.set_inner_html(&format!(
            "<div class=\"result-card\"><div class=\"result-stars\">{star_str}</div>\
             <div>{verdict}</div>\
             <div class=\"result-score\">Score {2}</div>\
             <div>{0} / {1} houses lit</div>\
             {bonus_line}{best_line}\
             <div>Best combo: ×{3}</div></div>",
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
        self.now_ms = now_ms;

        if self.demo {
            self.demo_autopilot();
        }

        let sim = &mut self.sim;
        let night = &mut self.night;
        self.timestep.advance(raw_dt, |dt| match night {
            Some(night) => night.step(sim, dt),
            None => sim.step(dt),
        });
        self.handle_events(now_ms);

        // The night swapped in a new street or the depot: rebuild the scenery around it.
        // (Checked before the night's own events so their toasts land on the new street.)
        if let Some(serial) = self.night.as_ref().map(|n| n.serial) {
            if serial != self.night_serial {
                self.night_serial = serial;
                self.rebuild_course_meshes();
                self.enter_street();
            }
        }
        self.handle_night_events(now_ms);

        if let Some(ttl) = &mut self.toast {
            *ttl -= raw_dt;
            if *ttl <= 0.0 {
                self.toast = None;
                self.set_results_html("", true);
            }
        }

        // Dip to black across a street change.
        self.fade_in = (self.fade_in - raw_dt / FADE_IN).max(0.0);
        let fade_out = match &self.night {
            Some(n) if n.in_intermission() => {
                (1.0 - n.intermission_left() / FADE_OUT).clamp(0.0, 1.0)
            }
            _ => 0.0,
        };
        let opacity = 1.0 - self.fade_in.max(fade_out);
        if opacity != self.last_opacity
            && ((opacity - self.last_opacity).abs() > 0.004 || opacity >= 1.0)
        {
            // The canvas carries no other inline style, so the attribute is ours to own.
            if opacity >= 1.0 {
                let _ = self.canvas.remove_attribute("style");
            } else {
                let _ = self
                    .canvas
                    .set_attribute("style", &format!("opacity:{opacity:.3}"));
            }
            self.last_opacity = opacity;
        }
        // Hold the sky short of full dawn while gifts can still be dropped, so the snow and
        // smoke that telegraph the wind stay readable to the last second.
        let dawn_target = match &self.night {
            Some(n) if n.stage == Stage::Over => 1.0,
            Some(n) => n.dawn_glow() * 0.7,
            None => 0.0,
        };
        self.dawn_vis += (dawn_target - self.dawn_vis) * (1.0 - (-1.5 * raw_dt).exp());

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
        let desired = if self.sim.course.depot {
            // Hold all three huts and their signs in frame rather than chasing the sleigh.
            self.depot_centre()
        } else {
            (self.sim.sleigh_x + lead).clamp(-2.0, self.sim.course.length + 2.0)
        };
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
        let clock = self.night.as_ref().map(|n| {
            let secs = n.clock.ceil() as u32;
            format!("{}:{:02}", secs / 60, secs % 60)
        });
        let pins_text = if let (Some(night), Some(clock)) = (&self.night, &clock) {
            let perks = perk_chips(night);
            // Spell the icons out for hover and assistive tech.
            let legend = night
                .perks
                .owned()
                .map(|(p, n)| format!("{} {} ×{n}: {}", p.icon(), p.name(), p.blurb()))
                .collect::<Vec<_>>()
                .join("\n");
            if legend != self.last_perk_legend {
                if let Some(el) = &self.hud.pins {
                    let _ = el.set_attribute("title", &legend);
                }
                self.last_perk_legend = legend;
            }
            format!(
                "Street {} • Dawn in {clock} • Gifts: {} • Score: {} • Combo ×{} {perks}",
                night.street_number(),
                night.gifts(&self.sim),
                night.total_score(&self.sim),
                night.multiplier(&self.sim),
            )
        } else {
            let best_str = self.best_scores[self.sim.course.id as usize]
                .map(|b| b.to_string())
                .unwrap_or_else(|| "—".to_string());
            format!(
                "Lit: {}/{} • Gifts: {} • Score: {} (Best: {best_str}) • Combo ×{}",
                self.sim.lit_count(),
                self.sim.lit.len(),
                self.sim.gifts_left,
                self.sim.score,
                self.sim.multiplier(),
            )
        };
        if pins_text != self.last_hud_pins {
            if let Some(el) = &self.hud.pins {
                el.set_text_content(Some(&pins_text));
            }
            self.last_hud_pins = pins_text;
        }

        let night_status = self.night.as_ref().and_then(|night| {
            let ready = now_ms - self.finished_at_ms > NIGHT_RESULTS_GUARD_MS;
            match night.stage {
                Stage::Over if ready => Some("Tap or Space to fly a new night!".to_string()),
                Stage::Over => Some("Dawn breaks!".to_string()),
                Stage::Depot if self.sim.phase == DropPhase::Flying => Some(
                    if self.sim.gifts_left > 0 {
                        "Elf Depot • Clock stopped • One free gift — drop it down the chimney of the perk you want!"
                    } else {
                        "Elf Depot • Fingers crossed…"
                    }
                    .to_string(),
                ),
                _ if night.in_intermission() => Some("Onward! Tap to hurry the reindeer".to_string()),
                _ => None,
            }
        });
        let status_text = match self.sim.phase {
            _ if night_status.is_some() => night_status.unwrap_or_default(),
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
                let combo = self.sim.multiplier();
                if let (Some(night), Some(clock)) = (&self.night, &clock) {
                    // The top bar subtitle is hidden on phones, so the whole night rides here.
                    let head = format!(
                        "Street {} • {} pts • 🌅 {clock}",
                        night.street_number(),
                        night.total_score(&self.sim)
                    );
                    let tail = if self.sim.is_closed() {
                        "Dawn! Last gifts falling…".to_string()
                    } else if gifts == 0 {
                        "Sack's empty — fingers crossed!".to_string()
                    } else if !self.has_dropped {
                        format!("{gifts} gifts • Tap or Space to drop!")
                    } else {
                        format!("{gifts} gifts • Combo ×{combo}")
                    };
                    format!("{head} • {wind_str} • {lit} • {tail}")
                } else if gifts == 0 {
                    format!("{wind_str} • {lit} • Sack's empty — fingers crossed!")
                } else if combo > 1 {
                    format!("{wind_str} • {gifts} gifts • {lit} • Combo ×{combo} — tap to drop!")
                } else {
                    format!("{wind_str} • {gifts} gifts • {lit} • Tap or Space to drop!")
                }
            }
            DropPhase::Finished => {
                let ready = now_ms - self.finished_at_ms > RESULTS_GUARD_MS;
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
        let owned_perks = self.night.as_ref().map(|n| n.perks).unwrap_or_default();
        let depot_offer = match &self.night {
            Some(n) if n.stage == Stage::Depot && self.sim.course.depot => Some(n.offer),
            _ => None,
        };
        if self.popups.is_empty() && depot_offer.is_none() {
            if !self.last_popups_html.is_empty() {
                layer.set_inner_html("");
                self.last_popups_html.clear();
            }
            return;
        }
        let vw = self.canvas.client_width().max(1) as f32;
        let vh = self.canvas.client_height().max(1) as f32;
        let mut html = String::new();
        // Perk signs floating over the depot chimneys.
        if let Some(offer) = depot_offer {
            let chosen = self.sim.lit.iter().position(|l| *l);
            let decided = self.sim.phase == DropPhase::Finished;
            for (i, (h, perk)) in self.sim.course.houses.iter().zip(offer).enumerate() {
                let clip = view_proj * Vec4::new(h.chimney_x, h.chimney_top + 1.5, 0.0, 1.0);
                if clip.w <= 0.1 {
                    continue;
                }
                let ndc = clip.truncate() / clip.w;
                if ndc.x.abs() > 1.0 {
                    continue;
                }
                let px = ((ndc.x * 0.5 + 0.5) * vw).clamp(70.0, (vw - 70.0).max(70.0));
                let py = (1.0 - (ndc.y * 0.5 + 0.5)) * vh;
                let state = if chosen == Some(i) {
                    " is-chosen"
                } else if decided {
                    " is-passed"
                } else {
                    ""
                };
                let tick = if chosen == Some(i) { "✓ " } else { "" };
                let stacks = match (owned_perks.count(perk), perk.max_stacks()) {
                    (0, _) => String::new(),
                    (n, Some(max)) => format!(" · have {n}/{max}"),
                    (n, None) => format!(" · have {n}"),
                };
                html.push_str(&format!(
                    r#"<div class="perk-tag{state}" style="left:{px:.0}px;top:{py:.0}px;"><b>{tick}{} {}</b><small>{}{stacks}</small></div>"#,
                    perk.icon(),
                    perk.name(),
                    perk.blurb()
                ));
            }
        }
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
        let mut dist = 23.0 * (1.55 / aspect).clamp(1.0, 1.75);
        if self.sim.course.depot {
            // Far enough back that the outer huts' signs fit across a narrow screen.
            let half_span = self.depot_half_span() + 3.2;
            dist = dist.max(half_span / (25.0_f32.to_radians().tan() * aspect));
        }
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

        // The sky warms from deep night to a peach dawn as the route's clock runs out.
        let dawn = self.dawn_vis.clamp(0.0, 1.0);
        let mix = |night: [f32; 3], day: [f32; 3]| {
            [
                night[0] + (day[0] - night[0]) * dawn,
                night[1] + (day[1] - night[1]) * dawn,
                night[2] + (day[2] - night[2]) * dawn,
            ]
        };
        let env = LightingEnv {
            clear_color: mix([0.035, 0.06, 0.16], [0.80, 0.46, 0.40]),
            fog_color: mix([0.06, 0.10, 0.23], [0.86, 0.56, 0.48]),
            light_dir: Vec3::new(-0.36, 0.78, 0.56).normalize(),
            key_color: mix([0.84, 0.90, 1.04], [1.10, 0.86, 0.66]),
            sky_color: mix([0.40, 0.56, 0.90], [0.78, 0.62, 0.66]),
            ground_color: mix([0.20, 0.26, 0.44], [0.46, 0.34, 0.36]),
            point_pos,
            point_col,
        };
        self.renderer
            .begin_frame_env(target_w as i32, target_h as i32, &env, view_proj, cam_pos);

        let white = [1.0, 1.0, 1.0];
        self.renderer
            .draw_mesh(&self.course_meshes.world, Mat4::IDENTITY, white, 0.22, 0.0);
        // Stars and moon pale into the brightening sky with the dawn.
        let twinkle = 0.9 + 0.1 * (t * 2.2).sin();
        let sky_tint = mix([twinkle; 3], [1.0, 0.90, 0.84]);
        if dawn < 0.85 {
            self.renderer.draw_mesh(
                &self.course_meshes.sky,
                Mat4::IDENTITY,
                sky_tint,
                0.0,
                1.0,
            );
        }

        // House windows + fairy lights: dim until delivered, then flash on and twinkle.
        // (Zipped so a failed mesh rebuild can never index past the new street's houses.)
        let lit_flags = self.sim.lit.iter().zip(&self.lit_age);
        for (i, (glow, (lit, age))) in self.course_meshes.glows.iter().zip(lit_flags).enumerate() {
            if *lit {
                let flash = 1.0 + 0.9 * (-3.5 * age).exp();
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
                    mix([0.78, 0.82, 0.92], [0.40, 0.34, 0.40]),
                    0.55,
                    (0.30 + 0.25 * dawn) * (1.0 - phase),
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

/// Owned perks as compact chips: an icon, with a count once stacked.
fn perk_chips(night: &Night) -> String {
    night
        .perks
        .owned()
        .map(|(p, n)| {
            if n > 1 {
                format!("{}×{n}", p.icon())
            } else {
                p.icon().to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn load_best(window: &Window, key: &str) -> Option<u32> {
    let storage = window.local_storage().ok()??;
    storage.get_item(key).ok()??.parse::<u32>().ok()
}

fn save_best(window: &Window, key: &str, score: u32) {
    if let Ok(Some(storage)) = window.local_storage() {
        let _ = storage.set_item(key, &score.to_string());
    }
}

/// A fresh seed for every night, so no two Christmas Eves fly the same streets.
fn night_seed(nights_started: u32) -> u64 {
    (js_sys::Date::now() as u64) ^ ((nights_started as u64) << 44) ^ 0x5A27_A000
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
    {
        let st = Rc::clone(&state);
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            ev.prevent_default();
            if ev.button() == 0 {
                st.borrow_mut().handle_primary_tap();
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
        let cb = Closure::<dyn FnMut(KeyboardEvent)>::new(move |ev: KeyboardEvent| {
            st.borrow_mut().on_key_down(&ev);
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
