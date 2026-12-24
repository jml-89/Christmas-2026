use std::cell::RefCell;
use std::f32::consts::{FRAC_PI_2, TAU};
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
    EndReason, HeistEvent, HeistSim, Phase, sack_visual_radius,
};
use crate::world::{GIFT_STYLES, GiftKind};

const BEST_KEY: &str = "yeti-heist-best";
/// The yeti is drawn larger than life so it reads against the busy skyline.
const YETI_SCALE: f32 = 1.5;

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

/// A present tumbling out of the sack (purely cosmetic).
struct Debris {
    pos: Vec3,
    vel: Vec3,
    radius: f32,
    style: usize,
    spin: f32,
    ttl: f32,
}

struct Popup {
    pos: Vec3,
    html: String,
    class: &'static str,
    ttl: f32,
    max_ttl: f32,
}

struct BuildingMeshes {
    id: u32,
    body: GpuMesh,
    windows: GpuMesh,
    lights: GpuMesh,
}

struct HudRefs {
    pins: Option<HtmlElement>,
    status: Option<HtmlElement>,
    popups: Option<HtmlElement>,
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

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    hud: HudRefs,
    renderer: Renderer,
    audio: SynthAudio,

    buildings: Vec<BuildingMeshes>,
    yeti_mesh: GpuMesh,
    sack_mesh: GpuMesh,
    rope_mesh: GpuMesh,
    lamp_mesh: GpuMesh,
    star_mesh: GpuMesh,
    reticle_mesh: GpuMesh,
    gift_meshes: Vec<GpuMesh>,
    balloon_mesh: GpuMesh,
    sled_mesh: GpuMesh,
    sled_glow_mesh: GpuMesh,
    beam_mesh: GpuMesh,
    curtain_mesh: GpuMesh,
    sky_mesh: GpuMesh,
    mountain_mesh: GpuMesh,
    backdrop_mesh: GpuMesh,
    ground_mesh: GpuMesh,
    snow_mesh: GpuMesh,
    spark_mesh: GpuMesh,

    sim: HeistSim,
    best: Option<u32>,
    new_best: bool,
    timestep: FixedTimestep,
    last_tap_ms: f64,
    last_time_ms: Option<f64>,
    over_at_ms: f64,
    time: f32,

    cam_x: f32,
    cam_shake: f32,
    yeti_angle: f32,
    hook_flash: f32,
    /// Smoothed camera rise and pull-back as the yeti flies high and fast.
    cam_lift: f32,
    cam_zoom: f32,
    /// Brief field-of-view punch on a fling or a sled launch.
    fov_kick: f32,
    /// Squash-and-stretch spring: positive is stretched tall, negative is squashed.
    wobble: f32,
    wobble_v: f32,
    streak_timer: f32,
    snow: Vec<SnowParticle>,
    sparks: Vec<Spark>,
    debris: Vec<Debris>,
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
            results: get_el("hud-scoreboard"),
            mute_btn: get_el("btn-mute"),
        };
        if let Some(reset_btn) = get_el("btn-reset") {
            reset_btn.set_text_content(Some("Restart"));
        }
        // One endless skyline: no course picker.
        if let Some(alley_btn) = get_el("btn-alley") {
            let _ = alley_btn.set_attribute("style", "display:none");
        }
        if let Some(results) = &hud.results {
            let _ = results.set_attribute("aria-label", "Heist results");
        }

        let renderer = Renderer::from_canvas(&canvas)?;

        let mut gift_meshes = Vec::with_capacity(GIFT_STYLES as usize);
        for style in 0..GIFT_STYLES as usize {
            gift_meshes.push(renderer.upload_mesh(&scene::build_gift(style))?);
        }

        let mut snow_rng = Rng::new(2026_1224);
        let mut snow = Vec::with_capacity(170);
        for _ in 0..170 {
            snow.push(SnowParticle {
                pos: Vec3::new(
                    snow_rng.range_f32(-28.0, 28.0),
                    snow_rng.range_f32(0.2, 21.0),
                    snow_rng.range_f32(-9.0, 9.0),
                ),
                fall_speed: snow_rng.range_f32(0.8, 1.9),
                drift_phase: snow_rng.range_f32(0.0, TAU),
            });
        }

        let seed = seed_from_clock(&window);
        let sim = HeistSim::new(seed);
        let best = load_best(&window);

        Ok(Self {
            yeti_mesh: renderer.upload_mesh(&scene::build_yeti())?,
            sack_mesh: renderer.upload_mesh(&scene::build_sack())?,
            rope_mesh: renderer.upload_mesh(&scene::build_rope())?,
            lamp_mesh: renderer.upload_mesh(&scene::build_lamp())?,
            star_mesh: renderer.upload_mesh(&scene::build_star())?,
            reticle_mesh: renderer.upload_mesh(&scene::build_reticle())?,
            balloon_mesh: renderer.upload_mesh(&scene::build_balloon())?,
            sled_mesh: renderer.upload_mesh(&scene::build_sled())?,
            sled_glow_mesh: renderer.upload_mesh(&scene::build_sled_glow())?,
            beam_mesh: renderer.upload_mesh(&scene::build_beam())?,
            curtain_mesh: renderer.upload_mesh(&scene::build_wake_curtain())?,
            sky_mesh: renderer.upload_mesh(&scene::build_sky())?,
            mountain_mesh: renderer.upload_mesh(&scene::build_mountains())?,
            backdrop_mesh: renderer.upload_mesh(&scene::build_backdrop())?,
            ground_mesh: renderer.upload_mesh(&scene::build_ground())?,
            snow_mesh: renderer.upload_mesh(&scene::build_snowflake())?,
            spark_mesh: renderer.upload_mesh(&scene::build_spark())?,
            window,
            canvas,
            hud,
            renderer,
            audio: SynthAudio::new(),
            buildings: Vec::new(),
            gift_meshes,
            cam_x: sim.yeti.pos.x + 4.0,
            sim,
            best,
            new_best: false,
            timestep: FixedTimestep::new(1.0 / 120.0),
            last_tap_ms: -1000.0,
            last_time_ms: None,
            over_at_ms: 0.0,
            time: 0.0,
            cam_shake: 0.0,
            yeti_angle: 0.0,
            hook_flash: 0.0,
            cam_lift: 0.0,
            cam_zoom: 0.0,
            fov_kick: 0.0,
            wobble: 0.0,
            wobble_v: 0.0,
            streak_timer: 0.0,
            snow,
            sparks: Vec::with_capacity(220),
            debris: Vec::new(),
            popups: Vec::new(),
            fx_rng: Rng::new(2026_777),
            last_hud_pins: String::new(),
            last_hud_status: String::new(),
            last_popups_html: String::new(),
        })
    }

    fn restart(&mut self) {
        self.sim = HeistSim::new(seed_from_clock(&self.window));
        for b in self.buildings.drain(..) {
            self.renderer.delete_mesh(b.body);
            self.renderer.delete_mesh(b.windows);
            self.renderer.delete_mesh(b.lights);
        }
        self.cam_x = self.sim.yeti.pos.x + 4.0;
        self.cam_shake = 0.0;
        self.yeti_angle = 0.0;
        self.cam_lift = 0.0;
        self.cam_zoom = 0.0;
        self.fov_kick = 0.0;
        self.wobble = 0.0;
        self.wobble_v = 0.0;
        self.new_best = false;
        self.sparks.clear();
        self.debris.clear();
        self.popups.clear();
        self.timestep.reset();
        if let Some(el) = &self.hud.results {
            el.set_inner_html("");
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
            Phase::Ready | Phase::Playing => self.sim.tap(),
            Phase::Over => {
                // Brief guard so a frantic last tap doesn't skip the results.
                if now_ms - self.over_at_ms > 900.0 {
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
            " " | "Enter" | "ArrowUp" | "ArrowDown" => {
                ev.prevent_default();
                self.handle_primary_tap(now_ms);
            }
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

    fn spawn_debris(&mut self, origin: Vec2, kinds: &[GiftKind], carry: Vec2) {
        for kind in kinds {
            if self.debris.len() >= 40 {
                self.debris.remove(0);
            }
            let vel = Vec3::new(
                carry.x * 0.5 + self.fx_rng.range_f32(-3.5, 3.5),
                self.fx_rng.range_f32(3.0, 8.0),
                self.fx_rng.range_f32(0.5, 3.0),
            );
            self.debris.push(Debris {
                pos: Vec3::new(origin.x, origin.y + 0.3, 0.2),
                vel,
                radius: kind.radius(),
                style: (self.fx_rng.next_u64() % GIFT_STYLES as u64) as usize,
                spin: self.fx_rng.range_f32(-9.0, 9.0),
                ttl: 3.0,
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
                HeistEvent::Hooked { anchor, stretch } => {
                    self.audio.play_meter_lock(1);
                    if stretch > 1.2 {
                        self.audio.play_bumper_boing((stretch / 6.0).clamp(0.25, 1.0));
                    }
                    self.hook_flash = 1.0;
                    self.wobble_v += 2.5 + stretch * 0.8;
                    self.spawn_sparks(
                        Vec3::new(anchor.x, anchor.y, 0.0),
                        8 + (stretch * 2.0) as usize,
                        &[[1.0, 0.9, 0.5], [1.0, 1.0, 0.9]],
                        2.6,
                        0.4,
                        5.0,
                    );
                }
                HeistEvent::Released { flow, speed } => {
                    self.audio.play_boost_whoosh();
                    if flow > 0 {
                        self.audio.play_ramp_launch();
                        self.wobble_v += 4.0;
                        self.fov_kick = (self.fov_kick + 0.6).min(1.0);
                        let p = Vec3::new(self.sim.yeti.pos.x, self.sim.yeti.pos.y, 0.0);
                        self.spawn_sparks(
                            p,
                            10 + (flow as usize * 3).min(18),
                            &[[0.6, 0.95, 1.0], [1.0, 1.0, 1.0], [1.0, 0.9, 0.5]],
                            5.0,
                            0.5,
                            3.0,
                        );
                        let label = match flow {
                            1 => "Fling!".to_string(),
                            2 => "Double fling!".to_string(),
                            n => format!("Fling ×{n}!"),
                        };
                        self.push_popup(
                            p + Vec3::Y * 1.6,
                            format!("{label}<small>{speed:.0} m/s</small>"),
                            if flow >= 3 { "score-pop tone-big" } else { "score-pop" },
                            0.9,
                        );
                    }
                }
                HeistEvent::Whiff => self.audio.play_meter_lock(0),
                HeistEvent::Hopped => self.audio.play_ramp_launch(),
                HeistEvent::Collected { pos, kind, .. } => {
                    let p = Vec3::new(pos.x, pos.y, 0.0);
                    let n = self.sim.carried.len() as u32;
                    self.audio
                        .play_chimney_chime(n.saturating_sub(1).min(7), kind == GiftKind::Big);
                    let count = match kind {
                        GiftKind::Small => 8,
                        GiftKind::Medium => 14,
                        GiftKind::Big => 26,
                    };
                    self.spawn_sparks(p, count, &CONFETTI, 4.0, 2.0, 9.0);
                    let class = if kind == GiftKind::Big {
                        "score-pop tone-big"
                    } else {
                        "score-pop"
                    };
                    let label = match kind {
                        GiftKind::Small => "",
                        GiftKind::Medium => "<small>Nice one</small>",
                        GiftKind::Big => "<small>Whopper!</small>",
                    };
                    self.push_popup(
                        p + Vec3::Y * 0.6,
                        format!("+{}{label}", kind.value()),
                        class,
                        1.1,
                    );
                }
                HeistEvent::Banked {
                    pos,
                    count,
                    points,
                    multiplier,
                    bonus,
                    homes,
                } => {
                    let p = Vec3::new(pos.x, pos.y, 0.0);
                    self.audio.play_fanfare(if count >= 6 {
                        FanfareKind::Strike
                    } else {
                        FanfareKind::Spare
                    });
                    self.audio.play_catapult_launch();
                    self.spawn_sparks(p, 36 + (count as usize * 4).min(40), &CONFETTI, 8.0, 5.5, 9.0);
                    self.spawn_sparks(
                        p + Vec3::Y * 2.0,
                        16,
                        &[[0.35, 1.0, 0.6], [1.0, 1.0, 0.9]],
                        4.0,
                        7.0,
                        4.0,
                    );
                    let detail = if count == 0 {
                        "Town settles down • sled launch!".to_string()
                    } else {
                        let haul = if multiplier > 1.01 {
                            format!(" ×{multiplier:.1}")
                        } else {
                            String::new()
                        };
                        format!("{count} stashed{haul} = {points} • homecoming +{bonus}")
                    };
                    self.push_popup(
                        p + Vec3::Y * 1.6,
                        format!("+{}<small>Home #{homes}! {detail}</small>", points + bonus),
                        "score-pop tone-big",
                        2.4,
                    );
                    self.wobble_v += 5.0;
                    self.fov_kick = 1.0;
                    self.cam_shake = (self.cam_shake + 0.1).min(0.2);
                }
                HeistEvent::Bumped {
                    pos,
                    impact,
                    spilled,
                } => {
                    let p = Vec3::new(pos.x, pos.y, 0.0);
                    self.audio.play_wood_thump((impact / 14.0).clamp(0.3, 1.0));
                    self.spawn_sparks(p, 12, &SNOW_PUFF, 3.2, 1.4, 9.0);
                    self.cam_shake = (self.cam_shake + 0.14).min(0.24);
                    self.wobble_v -= 4.0 + impact * 0.35;
                    if !spilled.is_empty() {
                        self.audio.play_elf_panic(-0.9);
                        let carry = self.sim.yeti.vel;
                        self.spawn_debris(pos, &spilled, carry);
                        self.push_popup(
                            p + Vec3::Y * 1.2,
                            format!("Oof! −{} dropped", spilled.len()),
                            "score-pop tone-miss",
                            1.3,
                        );
                    }
                }
                HeistEvent::SackDrag { pos } => {
                    self.audio.play_snow_plop();
                    self.spawn_sparks(Vec3::new(pos.x, pos.y, 0.0), 6, &SNOW_PUFF, 2.4, 1.0, 9.0);
                }
                HeistEvent::Ended { reason, lost } => {
                    self.over_at_ms = now_ms;
                    let score = self.sim.banked_points;
                    self.new_best = score > 0 && self.best.map(|b| score > b).unwrap_or(true);
                    if self.new_best {
                        self.best = Some(score);
                        save_best(&self.window, score);
                    }
                    self.audio.play_fanfare(if self.new_best {
                        FanfareKind::Strike
                    } else {
                        FanfareKind::Gutter
                    });
                    let spilled = std::mem::take(&mut self.sim.carried);
                    let at = self.sim.sack.pos;
                    self.spawn_debris(at, &spilled, self.sim.yeti.vel);
                    let p = Vec3::new(self.sim.yeti.pos.x, self.sim.yeti.pos.y, 0.0);
                    self.spawn_sparks(p, 24, &SNOW_PUFF, 5.0, 2.5, 9.0);
                    self.cam_shake = 0.24;
                    self.show_results(reason, lost);
                }
            }
        }
    }

    fn show_results(&self, reason: EndReason, lost: u32) {
        let Some(el) = &self.hud.results else { return };
        let verdict = match reason {
            EndReason::Splat => "Face-first into the street!",
            EndReason::Caught => "The whole town woke up — caught fuzzy-handed!",
        };
        let lost_line = if lost > 0 {
            let plural = if lost == 1 { "" } else { "s" };
            format!("<div>{lost} present{plural} in the sack got away…</div>")
        } else {
            String::new()
        };
        let best_line = if self.new_best {
            "<div class=\"result-new\">New best heist!</div>".to_string()
        } else {
            match self.best {
                Some(b) => format!("<div>Best: {b}</div>"),
                None => String::new(),
            }
        };
        el.set_inner_html(&format!(
            "<div class=\"result-card\"><div>{verdict}</div>\
             <div class=\"result-score\">Stashed {} presents • Score {}</div>\
             {lost_line}{best_line}\
             <div>{:.0} m of rooftops • {} sled{} reached • biggest haul {}</div>\
             <div>Top speed {:.0} m/s • best fling streak {}</div></div>",
            self.sim.banked_count,
            self.sim.banked_points,
            self.sim.distance.max(0.0),
            self.sim.homes,
            if self.sim.homes == 1 { "" } else { "s" },
            self.sim.best_haul,
            self.sim.top_speed,
            self.sim.best_flow,
        ));
    }

    /// Upload meshes for newly generated buildings and free the ones left behind.
    fn sync_buildings(&mut self) {
        let world = &self.sim.world;
        let renderer = &self.renderer;
        let mut i = 0;
        while i < self.buildings.len() {
            if world.buildings.iter().any(|b| b.id == self.buildings[i].id) {
                i += 1;
            } else {
                let old = self.buildings.swap_remove(i);
                renderer.delete_mesh(old.body);
                renderer.delete_mesh(old.windows);
                renderer.delete_mesh(old.lights);
            }
        }
        for b in &world.buildings {
            if self.buildings.iter().any(|m| m.id == b.id) {
                continue;
            }
            let built = (|| -> Result<BuildingMeshes, String> {
                Ok(BuildingMeshes {
                    id: b.id,
                    body: renderer.upload_mesh(&scene::build_building(b))?,
                    windows: renderer.upload_mesh(&scene::build_building_windows(b))?,
                    lights: renderer.upload_mesh(&scene::build_building_lights(b))?,
                })
            })();
            match built {
                Ok(m) => self.buildings.push(m),
                Err(e) => web_sys::console::error_1(&e.into()),
            }
        }
    }

    fn frame(&mut self, now_ms: f64) {
        let raw_dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);
        self.time += raw_dt;

        let sim = &mut self.sim;
        self.timestep.advance(raw_dt, |dt| sim.step(dt));
        self.handle_events(now_ms);
        self.sync_buildings();

        // Lean along the rope while swinging, into the wind while flying.
        let target_angle = match self.sim.rope {
            Some(r) => {
                let up = r.anchor - self.sim.yeti.pos;
                up.y.atan2(up.x) - FRAC_PI_2
            }
            None if self.sim.phase == Phase::Playing => {
                (-self.sim.yeti.vel.x * 0.035).clamp(-0.7, 0.7)
            }
            None => 0.0,
        };
        let k = (1.0 - (-12.0 * raw_dt).exp()).clamp(0.0, 1.0);
        self.yeti_angle += (target_angle - self.yeti_angle) * k;
        self.hook_flash = (self.hook_flash - raw_dt * 3.0).max(0.0);
        self.fov_kick = (self.fov_kick - raw_dt * 2.2).max(0.0);

        // Squash and stretch: the yeti elongates with the bungee and with raw speed, and
        // wobbles on a spring when hooked, flung, launched or bumped.
        let speed = self.sim.yeti.vel.length();
        let playing = self.sim.phase == Phase::Playing;
        let wobble_target = if playing {
            (self.sim.rope_stretch() * 0.075 + (speed - 8.0).max(0.0) * 0.012).min(0.42)
        } else {
            0.0
        };
        let mut left = raw_dt;
        while left > 1e-5 {
            let h = left.min(1.0 / 120.0);
            self.wobble_v += ((wobble_target - self.wobble) * 190.0 - self.wobble_v * 8.0) * h;
            self.wobble = (self.wobble + self.wobble_v * h).clamp(-0.42, 0.6);
            left -= h;
        }

        // Wind streaks peel off a fast-moving yeti.
        self.streak_timer -= raw_dt;
        if playing && speed > 15.0 && self.streak_timer <= 0.0 {
            self.streak_timer = (0.5 / speed).max(0.012);
            let back = -self.sim.yeti.vel / speed;
            let side = Vec2::new(-back.y, back.x) * self.fx_rng.range_f32(-0.7, 0.7);
            let at = self.sim.yeti.pos + back * 0.6 + side;
            let z = self.fx_rng.range_f32(-0.5, 0.5);
            self.spawn_sparks(
                Vec3::new(at.x, at.y, z),
                1,
                &[[0.75, 0.9, 1.0]],
                0.8,
                0.0,
                0.6,
            );
        }

        for flake in &mut self.snow {
            flake.pos.y -= flake.fall_speed * raw_dt;
            flake.pos.x += (self.time * 0.8 + flake.drift_phase).sin() * 0.4 * raw_dt;
            if flake.pos.y < 0.05 {
                flake.pos.y = 21.0;
            }
            let rel = flake.pos.x - self.cam_x;
            if rel > 28.0 {
                flake.pos.x -= 56.0;
            } else if rel < -28.0 {
                flake.pos.x += 56.0;
            }
        }
        for p in &mut self.sparks {
            p.ttl -= raw_dt;
            p.vel.y -= p.gravity * raw_dt;
            p.pos += p.vel * raw_dt;
        }
        self.sparks.retain(|p| p.ttl > 0.0 && p.pos.y > -0.2);
        for d in &mut self.debris {
            d.ttl -= raw_dt;
            d.vel.y -= 20.0 * raw_dt;
            d.pos += d.vel * raw_dt;
            if d.pos.y < d.radius {
                d.pos.y = d.radius;
                d.vel = Vec3::new(d.vel.x * 0.5, -d.vel.y * 0.3, d.vel.z * 0.5);
                d.spin *= 0.6;
            }
        }
        self.debris.retain(|d| d.ttl > 0.0);
        for p in &mut self.popups {
            p.ttl -= raw_dt;
        }
        self.popups.retain(|p| p.ttl > 0.0);
        self.cam_shake = (self.cam_shake - raw_dt * 0.9).max(0.0);

        self.sync_hud(now_ms);
        let view_proj = self.render(raw_dt);
        self.sync_popups(view_proj);
    }

    fn sync_hud(&mut self, now_ms: f64) {
        let sim = &self.sim;
        let best_str = self
            .best
            .map(|b| b.to_string())
            .unwrap_or_else(|| "—".to_string());
        let pins_text = format!(
            "Score: {} (Best: {best_str}) • Stashed: {} • {:.0} m",
            sim.banked_points,
            sim.banked_count,
            sim.distance.max(0.0),
        );
        if pins_text != self.last_hud_pins {
            if let Some(el) = &self.hud.pins {
                el.set_text_content(Some(&pins_text));
            }
            self.last_hud_pins = pins_text;
        }

        let status_text = match sim.phase {
            Phase::Ready => "Tap or Space to lasso the first star lantern!".to_string(),
            Phase::Playing => {
                let n = sim.carried.len();
                let weight = sim.weight();
                let load = match weight {
                    0 => "empty",
                    1..=5 => "light",
                    6..=12 => "hefty",
                    13..=20 => "heavy",
                    _ => "bursting!",
                };
                let sack = if n == 0 {
                    "Sack: empty".to_string()
                } else {
                    format!("Sack: {n} ({load}) worth {}", sim.haul_value())
                };
                let yeti_x = sim.yeti.pos.x;
                let sled = sim
                    .world
                    .sleds
                    .iter()
                    .filter(|s| !s.visited)
                    .map(|s| s.pos.x - yeti_x)
                    .filter(|d| *d > -2.0)
                    .fold(f32::MAX, f32::min);
                let sled_str = if sled < 14.0 {
                    "Sled: dive through the beam!".to_string()
                } else if sled < 900.0 {
                    format!("Sled in {:.0} m", (sled / 5.0).round() * 5.0)
                } else {
                    String::new()
                };
                let lead = yeti_x - sim.wake_x;
                let hint = if lead < 9.0 {
                    "The town is waking — MOVE!"
                } else if sim.rope.is_some() {
                    "Tap to let go"
                } else if sim.target_anchor().is_some() {
                    "Tap to hook"
                } else if sim.yeti.vel.length() < 2.5 {
                    "Tap to hop"
                } else {
                    "No lantern in reach…"
                };
                let flow = if sim.flow >= 2 {
                    format!(" • Fling ×{}", sim.flow)
                } else {
                    String::new()
                };
                let sled_part = if sled_str.is_empty() {
                    String::new()
                } else {
                    format!(" • {sled_str}")
                };
                format!(
                    "Score {} • {sack}{flow}{sled_part} • {hint}",
                    sim.banked_points
                )
            }
            Phase::Over => {
                if now_ms - self.over_at_ms > 900.0 {
                    "Tap, Space, or R for another heist!".to_string()
                } else {
                    "Busted!".to_string()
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

    fn draw_rope(&self, a: Vec2, b: Vec2, z: f32, thickness: f32, tint: [f32; 3], emissive: f32) {
        let d = b - a;
        let len = d.length();
        if len < 0.01 {
            return;
        }
        let m = Mat4::from_translation(Vec3::new(a.x, a.y, z))
            * Mat4::from_rotation_z(d.y.atan2(d.x))
            * Mat4::from_scale(Vec3::new(len, thickness, thickness));
        self.renderer.draw_mesh(&self.rope_mesh, m, tint, 0.1, emissive);
    }

    fn render(&mut self, raw_dt: f32) -> Mat4 {
        let dpr = self.window.device_pixel_ratio().clamp(1.0, 2.0);
        let css_w = self.canvas.client_width().max(1) as f64;
        let css_h = self.canvas.client_height().max(1) as f64;
        let target_w = (css_w * dpr).round() as u32;
        let target_h = (css_h * dpr).round() as u32;
        if self.canvas.width() != target_w || self.canvas.height() != target_h {
            self.canvas.set_width(target_w);
            self.canvas.set_height(target_h);
        }

        let t = self.time;
        let white = [1.0, 1.0, 1.0];
        let yeti = self.sim.yeti.pos;
        let sack = self.sim.sack.pos;

        // Pull the camera back on narrow (portrait) screens, and look ahead of the yeti by a
        // share of whatever width is visible.
        let aspect = (target_w as f32) / (target_h.max(1) as f32);
        // It also rises with a high-flying yeti and pulls back at speed, so momentum reads.
        let vel = self.sim.yeti.vel;
        let slow_k = (1.0 - (-2.4 * raw_dt).exp()).clamp(0.0, 1.0);
        let zoom_target = if self.sim.phase == Phase::Playing {
            ((vel.length() - 9.0) / 16.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.cam_zoom += (zoom_target - self.cam_zoom) * slow_k;
        let lift_target = ((yeti.y - 10.5) * 0.65).clamp(0.0, 9.0);
        self.cam_lift += (lift_target - self.cam_lift) * (slow_k * 1.6).min(1.0);
        let lift = self.cam_lift;

        let fov = (50.0 + 5.0 * self.fov_kick).to_radians();
        let dist = 24.0 * (1.55 / aspect).clamp(1.0, 1.9) * (1.0 + 0.2 * self.cam_zoom);
        let half_w = dist * (fov * 0.5).tan() * aspect;
        let lead = (vel.x * 0.16).clamp(0.0, 3.5);
        let desired = yeti.x + (half_w * 0.42).min(7.0) + lead;
        let k = (1.0 - (-4.5 * raw_dt).exp()).clamp(0.0, 1.0);
        self.cam_x += (desired - self.cam_x) * k;
        let shake = if self.cam_shake > 0.002 {
            Vec3::new(
                (t * 58.0).sin() * self.cam_shake,
                (t * 49.0).cos() * self.cam_shake * 0.8,
                0.0,
            )
        } else {
            Vec3::ZERO
        };
        let cam_x = self.cam_x;
        let cam_pos = Vec3::new(cam_x, 10.4 + lift, dist) + shake;
        let cam_target = Vec3::new(cam_x, 8.4 + lift, 0.0) + shake * 0.4;
        let proj = glam::camera::rh::proj::opengl::perspective(fov, aspect, 0.1, 190.0);
        let view = glam::camera::rh::view::look_at_mat4(cam_pos, cam_target, Vec3::Y);
        let view_proj = proj * view;

        let target = self.sim.target_anchor();
        let wake_x = self.sim.wake_x;

        // Lights: the lantern in play, the nearest sled beacon, the waking town.
        let mut point_pos = [Vec3::new(0.0, -50.0, 0.0); 4];
        let mut point_col = [[0.0_f32; 3]; 4];
        let lantern = self.sim.rope.map(|r| r.anchor).or(target.map(|a| a.pos));
        if let Some(l) = lantern {
            point_pos[0] = Vec3::new(l.x, l.y - 0.6, 1.5);
            point_col[0] = [1.1, 0.85, 0.42];
        }
        if let Some(s) = self
            .sim
            .world
            .sleds
            .iter()
            .min_by(|a, b| (a.pos.x - yeti.x).abs().total_cmp(&(b.pos.x - yeti.x).abs()))
        {
            point_pos[1] = Vec3::new(s.pos.x, s.pos.y + 2.4, 1.2);
            point_col[1] = [0.25, 1.0, 0.55];
        }
        point_pos[2] = Vec3::new(wake_x - 2.0, 7.0, 4.0);
        point_col[2] = [1.2, 0.8, 0.4];
        point_pos[3] = Vec3::new(yeti.x, yeti.y + 0.5, 2.2);
        point_col[3] = [0.35, 0.45, 0.7];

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

        // Backdrop: street, sky at infinity, parallax peaks, pine belt.
        self.renderer.draw_mesh(
            &self.ground_mesh,
            Mat4::from_translation(Vec3::new(cam_x, 0.0, 0.0)),
            white,
            0.2,
            0.0,
        );
        let twinkle = 0.9 + 0.1 * (t * 2.2).sin();
        self.renderer.draw_mesh(
            &self.sky_mesh,
            Mat4::from_translation(Vec3::new(cam_x, lift * 0.8, 0.0)),
            [twinkle, twinkle, twinkle],
            0.0,
            1.0,
        );
        let parallax = 0.85;
        let base = (cam_x * (1.0 - parallax) / scene::MOUNTAIN_PERIOD).floor();
        for n in -2..=1 {
            let x = cam_x * parallax + (base + n as f32) * scene::MOUNTAIN_PERIOD;
            self.renderer.draw_mesh(
                &self.mountain_mesh,
                Mat4::from_translation(Vec3::new(x, 0.0, 0.0)),
                white,
                0.0,
                0.05,
            );
        }
        let base = (cam_x / scene::TREE_PERIOD).floor();
        for n in -2..=1 {
            let x = (base + n as f32) * scene::TREE_PERIOD;
            self.renderer.draw_mesh(
                &self.backdrop_mesh,
                Mat4::from_translation(Vec3::new(x, 0.0, 0.0)),
                [0.55, 0.6, 0.78],
                0.1,
                0.0,
            );
        }

        // Buildings: windows blaze once the wake has rolled over them.
        let visible = |x: f32| (x - cam_x).abs() < half_w + 16.0;
        for b in &self.sim.world.buildings {
            if !visible(b.x0) && !visible(b.x1) {
                continue;
            }
            let Some(m) = self.buildings.iter().find(|m| m.id == b.id) else {
                continue;
            };
            self.renderer.draw_mesh(&m.body, Mat4::IDENTITY, white, 0.2, 0.0);
            if b.x0 < wake_x {
                let since = ((wake_x - b.x0) / 6.0).clamp(0.0, 1.0);
                let flash = 1.0 + 0.8 * (1.0 - since);
                self.renderer
                    .draw_mesh(&m.windows, Mat4::IDENTITY, [flash, flash, flash], 0.1, 0.96);
            } else {
                self.renderer
                    .draw_mesh(&m.windows, Mat4::IDENTITY, [0.16, 0.20, 0.34], 0.5, 0.15);
            }
            let tw = 0.85 + 0.15 * (t * 4.0 + b.id as f32).sin();
            self.renderer
                .draw_mesh(&m.lights, Mat4::IDENTITY, [tw, tw, tw], 0.1, 0.9);
        }

        // Lamp posts + star lanterns
        let hooked_id = self.sim.rope.map(|r| r.anchor_id);
        for a in &self.sim.world.anchors {
            if !visible(a.pos.x) {
                continue;
            }
            let at = Vec3::new(a.pos.x, a.pos.y, 0.0);
            self.renderer
                .draw_mesh(&self.lamp_mesh, Mat4::from_translation(at), white, 0.3, 0.05);
            let is_target = target.map(|x| x.id) == Some(a.id);
            let is_hooked = hooked_id == Some(a.id);
            let pulse = if is_hooked {
                1.5 + self.hook_flash
            } else if is_target {
                1.25 + 0.2 * (t * 9.0).sin()
            } else {
                0.95 + 0.08 * (t * 2.0 + a.id as f32).sin()
            };
            let m = Mat4::from_translation(at)
                * Mat4::from_rotation_z((t * 0.6 + a.id as f32).sin() * 0.25)
                * Mat4::from_scale(Vec3::splat(pulse));
            self.renderer.draw_mesh(&self.star_mesh, m, white, 0.2, 0.9);
        }

        // Presents (with balloons for the floaters)
        for g in &self.sim.world.gifts {
            if !visible(g.pos.x) {
                continue;
            }
            let bob = if g.balloon {
                (t * 1.6 + g.id as f32).sin() * 0.12
            } else {
                0.0
            };
            let at = Vec3::new(g.pos.x, g.pos.y + bob, 0.0);
            let r = g.kind.radius();
            let yaw = if g.balloon { t * 0.8 + g.id as f32 } else { g.id as f32 * 0.9 };
            let m = Mat4::from_translation(at)
                * Mat4::from_rotation_y(yaw)
                * Mat4::from_scale(Vec3::splat(r));
            let mesh = &self.gift_meshes[g.style as usize % self.gift_meshes.len()];
            let glow = 0.24 + 0.1 * (t * 3.0 + g.id as f32).sin();
            self.renderer.draw_mesh(mesh, m, white, 0.45, glow);
            if g.balloon {
                self.renderer.draw_mesh(
                    &self.balloon_mesh,
                    Mat4::from_translation(at + Vec3::Y * r * 0.8),
                    white,
                    0.6,
                    0.15,
                );
            }
        }

        // Getaway sleds
        for s in &self.sim.world.sleds {
            if !visible(s.pos.x) {
                continue;
            }
            let m = Mat4::from_translation(Vec3::new(s.pos.x, s.pos.y, 0.0));
            self.renderer.draw_mesh(&self.sled_mesh, m, white, 0.3, 0.05);
            let pulse = if s.visited { 0.3 } else { 0.9 + 0.3 * (t * 5.0).sin() };
            self.renderer
                .draw_mesh(&self.sled_glow_mesh, m, [pulse, pulse, pulse], 0.0, 1.0);
        }

        // Ropes, yeti & sack
        let weight = self.sim.weight() as f32;
        let up = Vec2::new(-self.yeti_angle.sin(), self.yeti_angle.cos());
        let tall = 1.0 + self.wobble;
        let wide = 1.0 / tall.max(0.4).sqrt();
        let paw = yeti + up * (0.95 * YETI_SCALE * tall);
        if let Some(r) = self.sim.rope {
            // The bungee thins and reddens as it stretches, and sags when it goes slack.
            let strain = (self.sim.rope_stretch() / 4.0).clamp(0.0, 1.0);
            let tint = [0.92, 0.84 - 0.5 * strain, 0.62 - 0.5 * strain];
            let thick = 1.15 - 0.6 * strain;
            let glow = 0.25 + 0.5 * strain;
            let span = paw.distance(r.anchor);
            let slack = r.len - span;
            if slack > 0.15 {
                let sag = (r.len * r.len - span * span).max(0.0).sqrt() * 0.3;
                let mid = (paw + r.anchor) * 0.5 - Vec2::Y * sag;
                self.draw_rope(paw, mid, 0.36, thick, tint, glow);
                self.draw_rope(mid, r.anchor, 0.36, thick, tint, glow);
            } else {
                self.draw_rope(paw, r.anchor, 0.36, thick, tint, glow);
            }
        }
        let strap_from = yeti - up * 0.1 - Vec2::new(up.y, -up.x) * 0.36;
        self.draw_rope(strap_from, sack, -0.3, 0.8, [0.42, 0.29, 0.15], 0.0);

        let squash = if self.sim.phase == Phase::Over { 0.8 } else { 1.0 };
        let yeti_m = Mat4::from_translation(Vec3::new(yeti.x, yeti.y, 0.0))
            * Mat4::from_rotation_z(self.yeti_angle)
            * Mat4::from_scale(Vec3::new(
                YETI_SCALE * wide,
                YETI_SCALE * squash * tall,
                YETI_SCALE * wide,
            ));
        self.renderer.draw_mesh(&self.yeti_mesh, yeti_m, white, 0.25, 0.3);

        let to_yeti = yeti - sack;
        let sack_r = sack_visual_radius(weight);
        let sack_m = Mat4::from_translation(Vec3::new(sack.x, sack.y, -0.3))
            * Mat4::from_rotation_z(to_yeti.y.atan2(to_yeti.x) - FRAC_PI_2)
            * Mat4::from_scale(Vec3::new(sack_r, sack_r * 0.94, sack_r));
        self.renderer.draw_mesh(&self.sack_mesh, sack_m, white, 0.1, 0.05);

        // Spilled presents
        for d in &self.debris {
            let fade = (d.ttl / 0.5).clamp(0.0, 1.0);
            let m = Mat4::from_translation(d.pos)
                * Mat4::from_rotation_z(d.spin * (3.0 - d.ttl))
                * Mat4::from_scale(Vec3::splat(d.radius * fade));
            self.renderer
                .draw_mesh(&self.gift_meshes[d.style], m, white, 0.4, 0.15);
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
        for flake in &self.snow {
            self.renderer.draw_mesh(
                &self.snow_mesh,
                Mat4::from_translation(flake.pos),
                [0.96, 0.98, 1.0],
                0.0,
                0.8,
            );
        }

        // Translucents: sled beacons and the curtain of waking lamplight
        for s in &self.sim.world.sleds {
            if !visible(s.pos.x) {
                continue;
            }
            if s.visited {
                continue;
            }
            let alpha = if self.sim.carried.is_empty() {
                0.12 + 0.03 * (t * 3.0).sin()
            } else {
                0.2 + 0.07 * (t * 6.0).sin()
            };
            self.renderer.draw_translucent(
                &self.beam_mesh,
                Mat4::from_translation(Vec3::new(s.pos.x, s.pos.y, 0.0)),
                white,
                0.9,
                alpha,
            );
        }
        if self.sim.phase != Phase::Ready {
            let lead = yeti.x - wake_x;
            let urgency = (1.0 - lead / 14.0).clamp(0.0, 1.0);
            let alpha = 0.07 + 0.10 * urgency * (0.7 + 0.3 * (t * 10.0).sin());
            self.renderer.draw_translucent(
                &self.curtain_mesh,
                Mat4::from_translation(Vec3::new(wake_x, 0.0, 0.0)),
                white,
                0.9,
                alpha,
            );
        }

        // Reticle on the lantern a tap would hook, plus a faint aiming line.
        if let Some(a) = target {
            if self.sim.phase != Phase::Over {
                let m = Mat4::from_translation(Vec3::new(a.pos.x, a.pos.y, 0.4))
                    * Mat4::from_rotation_z(t * 2.4)
                    * Mat4::from_scale(Vec3::splat(1.0 + 0.1 * (t * 9.0).sin()));
                self.renderer
                    .draw_overlay(&self.reticle_mesh, m, [0.45, 1.0, 0.7], 0.95);
            }
        }

        view_proj
    }
}

fn seed_from_clock(window: &Window) -> u64 {
    let ms = window.performance().map(|p| p.now()).unwrap_or(0.0);
    let wall = js_sys::Date::now();
    ((wall as u64) ^ ((ms * 1000.0) as u64).rotate_left(17)) | 1
}

fn load_best(window: &Window) -> Option<u32> {
    let storage = window.local_storage().ok()??;
    storage.get_item(BEST_KEY).ok()??.parse::<u32>().ok()
}

fn save_best(window: &Window, score: u32) {
    if let Ok(Some(storage)) = window.local_storage() {
        let _ = storage.set_item(BEST_KEY, &score.to_string());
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
