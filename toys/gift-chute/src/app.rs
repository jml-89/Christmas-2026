use std::cell::RefCell;
use std::f32::consts::TAU;
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::Rng;
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::levels::LEVELS;
use crate::puzzle::{Puzzle, Tap};
use crate::scene::{self, BALL_R, DEPTH, LIP, TRAY_SCALE, TRAY_Y, TrayLayout};
use crate::sim::{Cargo, Cell, Event, Motion, Outcome, Piece, Run};

const WHITE: [f32; 3] = [1.0, 1.0, 1.0];
const GOLD: [f32; 3] = [1.0, 0.82, 0.25];
const CONFETTI: [[f32; 3]; 5] = [
    [1.0, 0.24, 0.30],
    [1.0, 0.82, 0.22],
    [0.20, 0.92, 0.54],
    [0.42, 0.86, 1.0],
    [1.0, 0.98, 0.92],
];
const SHARDS: [[f32; 3]; 3] = [[0.55, 0.85, 1.0], [0.95, 0.98, 1.0], [0.25, 0.55, 0.95]];
const DUST: [[f32; 3]; 2] = [[0.86, 0.80, 0.70], [0.70, 0.62, 0.52]];
/// Seconds the gift waits in the hopper after GO.
const RUN_LEAD_IN: f32 = 0.25;
const FOV_Y: f32 = 0.6;

struct Spark {
    pos: Vec3,
    vel: Vec3,
    color: [f32; 3],
    scale: f32,
    ttl: f32,
    max_ttl: f32,
    spin: f32,
}

struct Popup {
    pos: Vec3,
    html: String,
    class: &'static str,
    ttl: f32,
    max_ttl: f32,
}

enum Phase {
    Build,
    Running { t: f32, next_event: usize },
    /// Showing where it went wrong; any tap goes back to building.
    Failed { age: f32 },
    Won { at_ms: f64, stars: u8 },
}

/// A run being (or just) played back, with its segment start times.
struct Playback {
    run: Run,
    starts: Vec<f32>,
    total: f32,
}

impl Playback {
    fn new(run: Run) -> Self {
        let mut starts = Vec::with_capacity(run.segs.len());
        let mut t = 0.0;
        for seg in &run.segs {
            starts.push(t);
            t += seg.dur;
        }
        Self { run, starts, total: t }
    }

    fn seg_index(&self, t: f32) -> usize {
        match self.starts.binary_search_by(|s| s.partial_cmp(&t).unwrap()) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        }
    }

    /// Centre of the gift at time `t`, before corner smoothing.
    fn raw_center(&self, t: f32) -> Vec2 {
        let segs = &self.run.segs;
        if segs.is_empty() || t <= 0.0 {
            return segs.first().map_or(self.run.end, |s| s.from) + Vec2::new(0.0, BALL_R);
        }
        if t >= self.total {
            return self.run.end + Vec2::new(0.0, BALL_R);
        }
        let i = self.seg_index(t);
        let seg = &segs[i];
        let mut u = ((t - self.starts[i]) / seg.dur).clamp(0.0, 1.0);
        match seg.motion {
            // Falls start from rest; spring tosses slow towards the top.
            Motion::Fall if i == 0 || segs[i - 1].motion != Motion::Fall => u = u * u,
            Motion::Launch => u = 1.0 - (1.0 - u) * (1.0 - u),
            _ => {}
        }
        let slope = matches!(seg.motion, Motion::Slide | Motion::Climb);
        seg.at(u) + scene::ride_offset(seg.to - seg.from, slope)
    }

    /// Centre of the gift with the path's sharp corners rounded off.
    fn center(&self, t: f32) -> Vec2 {
        let d = 0.035;
        (self.raw_center(t - d) + self.raw_center(t) * 2.0 + self.raw_center(t + d)) * 0.25
    }

    fn event_time(&self, seg: usize) -> f32 {
        self.starts.get(seg).copied().unwrap_or(self.total)
    }
}

struct HudRefs {
    pins: Option<HtmlElement>,
    status: Option<HtmlElement>,
    popups: Option<HtmlElement>,
    level_btn: Option<HtmlElement>,
    results: Option<HtmlElement>,
    mute_btn: Option<HtmlElement>,
}

struct View {
    view_proj: Mat4,
    inv: Mat4,
    css_w: f32,
    css_h: f32,
}

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    hud: HudRefs,
    renderer: Renderer,
    audio: SynthAudio,

    piece_meshes: Vec<GpuMesh>,
    gift_meshes: [GpuMesh; 2],
    bell_mesh: GpuMesh,
    frame_mesh: GpuMesh,
    frame_thin_mesh: GpuMesh,
    button_mesh: GpuMesh,
    spark_mesh: GpuMesh,
    level_mesh: GpuMesh,
    trail_mesh: Option<GpuMesh>,

    level_idx: usize,
    puzzle: Puzzle,
    tray: TrayLayout,
    selected: Option<Piece>,
    hover: Option<(i32, i32)>,
    /// Cell (or tray) a press started on while carrying a piece, for drag-and-drop.
    drag_from: Option<Option<(i32, i32)>>,
    phase: Phase,
    play: Option<Playback>,
    /// Bells rung so far in the run on screen.
    rung: Vec<bool>,
    best_stars: Vec<u8>,
    attempts: u32,
    demo: bool,

    view: View,
    cam_pos: Vec3,
    time: f32,
    last_time_ms: Option<f64>,
    last_tap_ms: f64,
    button_press: f32,
    spring_kick: Vec<((i32, i32), f32)>,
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
            level_btn: get_el("btn-alley"),
            results: get_el("hud-scoreboard"),
            mute_btn: get_el("btn-mute"),
        };
        if let Some(btn) = get_el("btn-reset") {
            btn.set_text_content(Some("Clear"));
            let _ = btn.set_attribute("title", "Take every piece off the board (C)");
        }
        if let Some(results) = &hud.results {
            let _ = results.set_attribute("aria-label", "Level results");
        }
        let _ = canvas.set_attribute("style", "cursor: pointer;");

        let renderer = Renderer::from_canvas(&canvas)?;
        let mut piece_meshes = Vec::new();
        for piece in Piece::ALL {
            piece_meshes.push(renderer.upload_mesh(&scene::build_piece(piece, false))?);
        }

        let url = document.url().unwrap_or_default();
        let level_idx = url
            .split("level=")
            .nth(1)
            .and_then(|s| s.split('&').next())
            .and_then(|s| s.parse::<usize>().ok())
            .map_or(0, |n| n.clamp(1, LEVELS.len()) - 1);
        let demo = url.contains("?demo") || url.contains("&demo");

        let puzzle = Puzzle::new(&LEVELS[level_idx]);
        let tray = TrayLayout::new(&puzzle.board, puzzle.tray().len());
        let level_mesh =
            renderer.upload_mesh(&scene::build_level(puzzle.level, &puzzle.board, &tray))?;
        let best_stars = LEVELS.iter().map(|l| load_stars(&window, &l.storage_key())).collect();

        let mut state = Self {
            gift_meshes: [
                renderer.upload_mesh(&scene::build_gift(Cargo::Present))?,
                renderer.upload_mesh(&scene::build_gift(Cargo::Bauble))?,
            ],
            bell_mesh: renderer.upload_mesh(&scene::build_bell())?,
            frame_mesh: renderer.upload_mesh(&scene::build_frame(0.07))?,
            frame_thin_mesh: renderer.upload_mesh(&scene::build_frame(0.035))?,
            button_mesh: renderer.upload_mesh(&scene::build_button())?,
            spark_mesh: renderer.upload_mesh(&scene::build_spark())?,
            level_mesh,
            trail_mesh: None,
            piece_meshes,
            window,
            canvas,
            hud,
            renderer,
            audio: SynthAudio::new(),
            level_idx,
            selected: puzzle.tray().first().copied(),
            rung: vec![false; puzzle.board.bells.len()],
            puzzle,
            tray,
            hover: None,
            drag_from: None,
            phase: Phase::Build,
            play: None,
            best_stars,
            attempts: 0,
            demo,
            view: View { view_proj: Mat4::IDENTITY, inv: Mat4::IDENTITY, css_w: 1.0, css_h: 1.0 },
            cam_pos: Vec3::ZERO,
            time: 0.0,
            last_time_ms: None,
            last_tap_ms: -1000.0,
            button_press: 0.0,
            spring_kick: Vec::new(),
            sparks: Vec::with_capacity(200),
            popups: Vec::new(),
            fx_rng: Rng::new(2026_1224),
            last_hud_pins: String::new(),
            last_hud_status: String::new(),
            last_popups_html: String::new(),
        };
        state.sync_level_button();
        if state.demo {
            for (x, y, piece) in state.puzzle.level.solution {
                state.puzzle.tap(*x, *y, Some(*piece));
            }
        }
        Ok(state)
    }

    // ----- Level flow -----

    fn select_level(&mut self, idx: usize) {
        self.level_idx = idx % LEVELS.len();
        self.puzzle = Puzzle::new(&LEVELS[self.level_idx]);
        self.tray = TrayLayout::new(&self.puzzle.board, self.puzzle.tray().len());
        match self.renderer.upload_mesh(&scene::build_level(
            self.puzzle.level,
            &self.puzzle.board,
            &self.tray,
        )) {
            Ok(mesh) => {
                let old = std::mem::replace(&mut self.level_mesh, mesh);
                self.renderer.delete_mesh(old);
            }
            Err(e) => web_sys::console::error_1(&e.into()),
        }
        self.selected = self.puzzle.tray().first().copied();
        self.attempts = 0;
        self.hover = None;
        self.sparks.clear();
        self.popups.clear();
        self.back_to_build(false);
        self.sync_level_button();
    }

    fn next_level(&mut self) {
        self.select_level(self.level_idx + 1);
    }

    fn prev_level(&mut self) {
        self.select_level(self.level_idx + LEVELS.len() - 1);
    }

    fn clear_board(&mut self) {
        self.back_to_build(false);
        self.puzzle.clear();
        self.audio.play_snow_plop();
    }

    fn sync_level_button(&self) {
        if let Some(btn) = &self.hud.level_btn {
            btn.set_text_content(Some(&format!(
                "Level {}/{} \u{25b8}",
                self.level_idx + 1,
                LEVELS.len()
            )));
            let _ = btn.set_attribute("title", "Next level (N). P goes back.");
        }
    }

    fn toggle_mute(&mut self) {
        let muted = self.audio.toggle_mute();
        if let Some(btn) = &self.hud.mute_btn {
            btn.set_text_content(Some(if muted { "SFX: OFF" } else { "SFX: ON" }));
        }
    }

    /// Return to building. `keep_trail` leaves the last attempt's breadcrumbs on the board.
    fn back_to_build(&mut self, keep_trail: bool) {
        self.phase = Phase::Build;
        self.audio.set_roll_rumble(0.0, false);
        self.rung = vec![false; self.puzzle.board.bells.len()];
        self.drag_from = None;
        if let Some(el) = &self.hud.results {
            el.set_inner_html("");
        }
        if !keep_trail {
            self.play = None;
            if let Some(mesh) = self.trail_mesh.take() {
                self.renderer.delete_mesh(mesh);
            }
        }
    }

    fn start_run(&mut self) {
        self.back_to_build(false);
        self.popups.clear();
        self.play = Some(Playback::new(self.puzzle.run()));
        self.phase = Phase::Running { t: -RUN_LEAD_IN, next_event: 0 };
        self.attempts += 1;
        self.button_press = 1.0;
        self.audio.play_gift_drop();
    }

    fn stop_run(&mut self) {
        let t = match self.phase {
            Phase::Running { t, .. } => t,
            _ => return,
        };
        self.leave_trail(t);
        self.back_to_build(true);
        self.audio.play_meter_lock(0);
    }

    /// Lay breadcrumbs along the path flown so far.
    fn leave_trail(&mut self, upto: f32) {
        let Some(play) = &self.play else { return };
        let mut points = Vec::new();
        let mut t = 0.0;
        while t < upto.min(play.total) {
            points.push(play.center(t));
            t += 0.045;
        }
        if let Some(mesh) = self.trail_mesh.take() {
            self.renderer.delete_mesh(mesh);
        }
        self.trail_mesh = self.renderer.upload_mesh(&scene::build_trail(&points)).ok();
    }

    // ----- Input -----

    fn world_at(&self, client: Vec2) -> Vec2 {
        let rect = self.canvas.get_bounding_client_rect();
        let nx = (client.x - rect.left() as f32) / self.view.css_w * 2.0 - 1.0;
        let ny = 1.0 - (client.y - rect.top() as f32) / self.view.css_h * 2.0;
        let near = self.view.inv.project_point3(Vec3::new(nx, ny, -1.0));
        let far = self.view.inv.project_point3(Vec3::new(nx, ny, 1.0));
        let plane_z = DEPTH * 0.5;
        let k = (plane_z - near.z) / (far.z - near.z);
        (near + (far - near) * k).truncate()
    }

    fn cell_at(&self, world: Vec2) -> Option<(i32, i32)> {
        let board = &self.puzzle.board;
        let x = (world.x + board.w as f32 * 0.5).floor() as i32;
        let y = (world.y + LIP).floor() as i32;
        board.in_bounds(x, y).then_some((x, y))
    }

    fn cell_center(&self, x: i32, y: i32) -> Vec3 {
        Vec3::new(
            scene::board_x(&self.puzzle.board, x as f32) + 0.5,
            y as f32 + 0.5 - LIP,
            DEPTH * 0.5,
        )
    }

    fn primary(&mut self, now_ms: f64) {
        match self.phase {
            Phase::Build => self.start_run(),
            Phase::Running { .. } => self.stop_run(),
            Phase::Failed { .. } => {
                self.back_to_build(true);
                self.start_run();
            }
            Phase::Won { at_ms, .. } => {
                if now_ms - at_ms > 700.0 {
                    self.next_level();
                    self.audio.play_meter_lock(1);
                }
            }
        }
    }

    fn select_slot(&mut self, slot: usize) {
        if let Some(piece) = self.puzzle.tray().get(slot).copied() {
            self.selected = Some(piece);
            self.audio.play_meter_lock(1);
        }
    }

    fn try_place(&mut self, x: i32, y: i32) {
        match self.puzzle.tap(x, y, self.selected) {
            Tap::Placed(_) => {
                self.audio.play_wood_thump(0.35);
                let c = self.cell_center(x, y);
                self.spawn_sparks(c, 5, &DUST, 1.4, 0.4);
            }
            Tap::Lifted(piece) => {
                self.selected = Some(piece);
                self.drag_from = Some(Some((x, y)));
                self.audio.play_meter_lock(0);
            }
            Tap::OutOfStock => {
                let c = self.cell_center(x, y);
                let msg = if self.selected.is_some() {
                    "None left \u{2014} tap a piece to pick it back up"
                } else {
                    "Pick a piece from the tray"
                };
                self.push_popup(c, msg.to_string(), "score-pop tone-miss", 1.3);
                self.audio.play_stone_clack(0.3, true);
            }
            Tap::Fixed => {
                let c = self.cell_center(x, y);
                self.push_popup(c, "That one is bolted down".to_string(), "score-pop tone-miss", 1.0);
                self.audio.play_stone_clack(0.3, true);
            }
            Tap::Outside => {}
        }
    }

    fn on_pointer_down(&mut self, ev: &PointerEvent, now_ms: f64) {
        if ev.button() != 0 || now_ms - self.last_tap_ms < 60.0 {
            return;
        }
        self.last_tap_ms = now_ms;
        self.audio.unlock();
        let world = self.world_at(Vec2::new(ev.client_x() as f32, ev.client_y() as f32));
        let slot = self.tray.slot_at(world);
        let go_slot = self.tray.slots - 1;

        match self.phase {
            Phase::Running { .. } => self.stop_run(),
            Phase::Won { .. } => self.primary(now_ms),
            Phase::Failed { .. } | Phase::Build => {
                if matches!(self.phase, Phase::Failed { .. }) {
                    self.back_to_build(true);
                }
                if slot == Some(go_slot) {
                    self.start_run();
                } else if let Some(slot) = slot {
                    self.select_slot(slot);
                    self.drag_from = Some(None);
                    let _ = self.canvas.set_pointer_capture(ev.pointer_id());
                } else if let Some((x, y)) = self.cell_at(world) {
                    self.try_place(x, y);
                    if self.drag_from.is_some() {
                        let _ = self.canvas.set_pointer_capture(ev.pointer_id());
                    }
                }
            }
        }
    }

    fn on_pointer_move(&mut self, ev: &PointerEvent) {
        if ev.pointer_type() != "mouse" && self.drag_from.is_none() {
            return;
        }
        let world = self.world_at(Vec2::new(ev.client_x() as f32, ev.client_y() as f32));
        self.hover = self.cell_at(world);
    }

    fn on_pointer_up(&mut self, ev: &PointerEvent) {
        let Some(from) = self.drag_from.take() else { return };
        if !matches!(self.phase, Phase::Build) {
            return;
        }
        let world = self.world_at(Vec2::new(ev.client_x() as f32, ev.client_y() as f32));
        if ev.pointer_type() != "mouse" {
            self.hover = None;
        }
        // Dropping a carried piece on a different, empty square places it there.
        if let Some((x, y)) = self.cell_at(world) {
            if Some((x, y)) != from && self.puzzle.board.can_place(x, y) {
                self.try_place(x, y);
            }
        }
    }

    fn on_key_down(&mut self, ev: &KeyboardEvent, now_ms: f64) {
        if ev.repeat() || ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        let key = ev.key();
        match key.as_str() {
            " " | "Enter" => {
                ev.prevent_default();
                self.audio.unlock();
                self.primary(now_ms);
            }
            "n" | "N" | "]" => self.next_level(),
            "p" | "P" | "[" => self.prev_level(),
            "c" | "C" | "r" | "R" => self.clear_board(),
            "m" | "M" => self.toggle_mute(),
            "Escape" => self.stop_run(),
            k => {
                if let Some(d) = k.chars().next().and_then(|c| c.to_digit(10)) {
                    if d >= 1 && matches!(self.phase, Phase::Build | Phase::Failed { .. }) {
                        self.select_slot(d as usize - 1);
                    }
                }
            }
        }
    }

    // ----- Effects -----

    fn spawn_sparks(&mut self, origin: Vec3, count: usize, palette: &[[f32; 3]], speed: f32, up: f32) {
        for i in 0..count {
            if self.sparks.len() >= 200 {
                self.sparks.remove(0);
            }
            let ang = self.fx_rng.range_f32(0.0, TAU);
            let spd = self.fx_rng.range_f32(0.35, 1.0) * speed;
            let life = self.fx_rng.range_f32(0.45, 1.0);
            self.sparks.push(Spark {
                pos: origin + Vec3::Z * 0.3,
                vel: Vec3::new(ang.cos() * spd, ang.sin() * spd + up, self.fx_rng.range_f32(0.0, 0.6)),
                color: palette[i % palette.len()],
                scale: self.fx_rng.range_f32(0.6, 1.3),
                ttl: life,
                max_ttl: life,
                spin: self.fx_rng.range_f32(0.0, TAU),
            });
        }
    }

    fn push_popup(&mut self, pos: Vec3, html: String, class: &'static str, ttl: f32) {
        if self.popups.len() >= 6 {
            self.popups.remove(0);
        }
        self.popups.push(Popup { pos, html, class, ttl, max_ttl: ttl });
    }

    fn gift_world(&self, p: Vec2) -> Vec3 {
        Vec3::new(scene::board_x(&self.puzzle.board, p.x), p.y, DEPTH * 0.5)
    }

    fn fire_event(&mut self, ev: Event, at: Vec3) {
        match ev {
            Event::Catch { rows } => {
                self.audio.play_wood_thump(0.25 + 0.1 * rows.min(4) as f32);
                self.audio.play_boost_whoosh();
            }
            Event::Thud { rows } => {
                self.audio.play_wood_thump((0.3 + 0.18 * rows as f32).min(1.0));
                if rows >= 1 {
                    self.spawn_sparks(at - Vec3::Y * BALL_R, 4 + rows.min(4) as usize, &DUST, 1.6, 0.5);
                }
            }
            Event::Boost => {
                self.audio.play_boost_whoosh();
                self.spawn_sparks(at, 6, &[[0.45, 1.0, 0.55], WHITE], 2.2, 0.2);
            }
            Event::Boing => {
                self.audio.play_bumper_boing(0.9);
                let board = &self.puzzle.board;
                let cell = ((at.x + board.w as f32 * 0.5).floor() as i32, (at.y - 0.3).round() as i32);
                self.spring_kick.push((cell, 0.0));
            }
            Event::Bell { index } => {
                if let Some(r) = self.rung.get_mut(index) {
                    *r = true;
                }
                let n = self.rung.iter().filter(|b| **b).count() as u32;
                self.audio.play_chimney_chime(n.saturating_sub(1), true);
                if let Some((x, y)) = self.puzzle.board.bells.get(index).copied() {
                    let c = self.cell_center(x, y);
                    self.spawn_sparks(c, 12, &[GOLD, WHITE], 2.6, 0.8);
                }
            }
            Event::Takeoff => self.audio.play_ramp_launch(),
        }
    }

    fn finish_run(&mut self, now_ms: f64) {
        let Some(play) = &self.play else { return };
        let outcome = play.run.outcome;
        let end = self.gift_world(play.run.end) + Vec3::Y * BALL_R;
        let total = play.total;
        self.audio.set_roll_rumble(0.0, false);
        if outcome.won() {
            let stars = self.puzzle.stars(&play.run);
            let best = &mut self.best_stars[self.level_idx];
            let new_best = stars > *best;
            if new_best {
                *best = stars;
                save_stars(&self.window, &self.puzzle.level.storage_key(), stars);
            }
            self.audio.play_fanfare(if stars == 3 { FanfareKind::Strike } else { FanfareKind::Spare });
            self.spawn_sparks(end, 50, &CONFETTI, 5.0, 2.4);
            self.show_results(stars, new_best);
            self.phase = Phase::Won { at_ms: now_ms, stars };
            return;
        }
        match outcome {
            Outcome::Smashed => {
                self.audio.play_block_crack(1.0, true);
                self.spawn_sparks(end, 26, &SHARDS, 4.0, 1.6);
            }
            Outcome::Blocked => {
                self.audio.play_stone_clack(0.9, false);
                self.spawn_sparks(end, 8, &DUST, 2.4, 0.6);
            }
            Outcome::Lost => self.audio.play_elf_panic(0.4),
            _ => self.audio.play_snow_plop(),
        }
        let word = match outcome {
            Outcome::Smashed => "SMASH!",
            Outcome::Blocked => "BONK!",
            Outcome::Stalled => "Too slow\u{2026}",
            Outcome::Lost => "Dizzy!",
            _ => "Stuck!",
        };
        self.push_popup(end + Vec3::Y * 0.5, word.to_string(), "score-pop tone-big", 1.6);
        self.leave_trail(total);
        self.phase = Phase::Failed { age: 0.0 };
    }

    fn show_results(&self, stars: u8, new_best: bool) {
        let Some(el) = &self.hud.results else { return };
        let Some(play) = &self.play else { return };
        let star_str: String = (0..3).map(|i| if i < stars { '\u{2605}' } else { '\u{2606}' }).collect();
        let level = self.puzzle.level;
        let used = self.puzzle.used();
        let bells = play.run.bells.len();
        let bell_line = if bells == 0 {
            String::new()
        } else if play.run.all_bells() {
            "<div>Every bell rung \u{2713}</div>".to_string()
        } else {
            format!("<div>Bells {}/{bells} \u{2014} ring them all for a star</div>", play.run.bells_collected())
        };
        let par_line = if used <= level.par {
            format!("<div>{used} piece{} \u{2014} on par \u{2713}</div>", if used == 1 { "" } else { "s" })
        } else {
            format!("<div>{used} pieces \u{2014} par is {}</div>", level.par)
        };
        let best_line = if new_best && self.attempts > 0 {
            "<div class=\"result-new\">New best!</div>"
        } else {
            ""
        };
        let last = self.level_idx + 1 == LEVELS.len();
        el.set_inner_html(&format!(
            "<div class=\"result-card\"><div class=\"result-stars\">{star_str}</div>\
             <div class=\"result-score\">{} delivered!</div>{bell_line}{par_line}{best_line}\
             <div>{}</div></div>",
            level.name,
            if last { "Tap to play again from the top" } else { "Tap for the next level" },
        ));
    }

    // ----- Frame -----

    fn frame(&mut self, now_ms: f64) {
        let dt = match self.last_time_ms {
            Some(prev) => ((now_ms - prev) * 0.001).clamp(0.0, 0.1) as f32,
            None => 1.0 / 60.0,
        };
        self.last_time_ms = Some(now_ms);
        self.time += dt;

        if self.demo && matches!(self.phase, Phase::Build) && self.attempts == 0 && self.time > 0.6 {
            self.start_run();
        }

        if let Phase::Running { t, next_event } = self.phase {
            let t = t + dt;
            let mut next = next_event;
            let mut fired = Vec::new();
            let mut done = false;
            let mut rumble = None;
            if let Some(play) = &self.play {
                while let Some((seg, ev)) = play.run.events.get(next).copied() {
                    if play.event_time(seg) > t {
                        break;
                    }
                    fired.push((ev, self.gift_world(play.center(play.event_time(seg)))));
                    next += 1;
                }
                done = t >= play.total;
                if !done && t > 0.0 {
                    let seg = &play.run.segs[play.seg_index(t)];
                    let rolling = matches!(seg.motion, Motion::Roll | Motion::Slide | Motion::Climb);
                    rumble = Some((0.25 + 0.18 * seg.energy as f32, rolling));
                }
            }
            for (ev, at) in fired {
                self.fire_event(ev, at);
            }
            if let Some((speed, on)) = rumble {
                self.audio.set_roll_rumble(speed.min(1.0), on);
            }
            self.phase = Phase::Running { t, next_event: next };
            if done {
                self.finish_run(now_ms);
            }
        }
        if let Phase::Failed { age } = &mut self.phase {
            *age += dt;
        }
        if let Phase::Won { .. } = self.phase {
            if self.fx_rng.next_f32() < dt * 3.0 {
                let board = &self.puzzle.board;
                let p = Vec3::new(
                    self.fx_rng.range_f32(-0.5, 0.5) * board.w as f32,
                    self.fx_rng.range_f32(0.4, 1.0) * board.h as f32,
                    0.4,
                );
                self.spawn_sparks(p, 14, &CONFETTI, 3.6, 1.2);
            }
        }

        self.button_press = (self.button_press - dt * 4.0).max(0.0);
        for kick in &mut self.spring_kick {
            kick.1 += dt;
        }
        self.spring_kick.retain(|k| k.1 < 0.6);
        for p in &mut self.sparks {
            p.ttl -= dt;
            p.vel.y -= 7.0 * dt;
            p.pos += p.vel * dt;
        }
        self.sparks.retain(|p| p.ttl > 0.0);
        for p in &mut self.popups {
            p.ttl -= dt;
        }
        self.popups.retain(|p| p.ttl > 0.0);

        self.sync_hud();
        self.render();
        self.sync_labels();
    }

    fn sync_hud(&mut self) {
        let level = self.puzzle.level;
        let best = self.best_stars[self.level_idx];
        let stars: String = (0..3).map(|i| if i < best { '\u{2605}' } else { '\u{2606}' }).collect();
        let pins = format!(
            "{} \u{2022} {stars} \u{2022} Pieces {} (par {})",
            level.name,
            self.puzzle.used(),
            level.par
        );
        if pins != self.last_hud_pins {
            if let Some(el) = &self.hud.pins {
                el.set_text_content(Some(&pins));
            }
            self.last_hud_pins = pins;
        }

        let status = match &self.phase {
            Phase::Build => match &self.play {
                Some(play) if !play.run.outcome.won() && self.trail_mesh.is_some() => {
                    format!("{} The dots show where it went.", play.run.outcome.message())
                }
                _ => format!("{}: {}", level.name, level.hint),
            },
            Phase::Running { .. } => "Tap anywhere to stop".to_string(),
            Phase::Failed { .. } => self
                .play
                .as_ref()
                .map_or(String::new(), |p| format!("{} Move a piece and try again.", p.run.outcome.message())),
            Phase::Won { stars, .. } => {
                if *stars == 3 {
                    "Perfect delivery! Tap for the next level.".to_string()
                } else {
                    "Delivered! Tap for the next level, or press C to try for three stars.".to_string()
                }
            }
        };
        if status != self.last_hud_status {
            if let Some(el) = &self.hud.status {
                el.set_text_content(Some(&status));
            }
            self.last_hud_status = status;
        }
    }

    fn project(&self, world: Vec3) -> Option<Vec2> {
        let clip = self.view.view_proj * Vec4::new(world.x, world.y, world.z, 1.0);
        if clip.w <= 0.1 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        Some(Vec2::new(
            (ndc.x * 0.5 + 0.5) * self.view.css_w,
            (1.0 - (ndc.y * 0.5 + 0.5)) * self.view.css_h,
        ))
    }

    /// Tray counts, the GO caption, the gift's speed and floating popups, as projected HTML.
    fn sync_labels(&mut self) {
        let Some(layer) = &self.hud.popups else { return };
        let mut html = String::new();
        let px_per_unit = self
            .project(Vec3::ZERO)
            .zip(self.project(Vec3::X))
            .map_or(40.0, |(a, b)| (b.x - a.x).abs());
        let font = (px_per_unit * 0.3).clamp(11.0, 22.0);

        for (slot, piece) in self.puzzle.tray().into_iter().enumerate() {
            let c = self.tray.center(slot);
            let stock = self.puzzle.stock_of(piece);
            let at = Vec3::new(c.x, c.y - scene::TRAY_H * 0.5 + 0.1, 0.2);
            if let Some(p) = self.project(at) {
                let color = if stock == 0 { "#7f8ea8" } else { "#fff6d8" };
                html.push_str(&format!(
                    r#"<div class="score-pop" style="left:{:.1}px;top:{:.1}px;font-size:{font:.1}px;color:{color};">&times;{stock}</div>"#,
                    p.x, p.y
                ));
            }
        }
        let go = self.tray.center(self.tray.slots - 1);
        if let Some(p) = self.project(Vec3::new(go.x, go.y, 0.3)) {
            let caption = match self.phase {
                Phase::Running { .. } => "STOP",
                Phase::Won { .. } => "NEXT",
                _ => "GO",
            };
            html.push_str(&format!(
                r#"<div class="score-pop" style="left:{:.1}px;top:{:.1}px;font-size:{:.1}px;color:#fff;transform:translate(-50%,-50%);">{caption}</div>"#,
                p.x,
                p.y,
                font * 1.15
            ));
        }

        if let (Phase::Running { t, .. }, Some(play)) = (&self.phase, &self.play) {
            if *t > 0.0 && *t < play.total {
                let energy = play.run.segs[play.seg_index(*t)].energy;
                if energy > 0 {
                    let at = self.gift_world(play.center(*t)) + Vec3::Y * (BALL_R + 0.12);
                    if let Some(p) = self.project(at) {
                        html.push_str(&format!(
                            r#"<div class="score-pop tone-miss" style="left:{:.1}px;top:{:.1}px;font-size:{:.1}px;color:#9ff5c4;">{}</div>"#,
                            p.x,
                            p.y,
                            font * 0.8,
                            "\u{25b8}".repeat(energy as usize)
                        ));
                    }
                }
            }
        }

        for p in &self.popups {
            let age = p.max_ttl - p.ttl;
            let Some(px) = self.project(p.pos + Vec3::Y * (age * 0.5)) else { continue };
            let x = px.x.clamp(90.0, (self.view.css_w - 90.0).max(90.0));
            let y = px.y.clamp(70.0, (self.view.css_h - 60.0).max(70.0));
            let opacity = (p.ttl / 0.35).clamp(0.0, 1.0);
            html.push_str(&format!(
                r#"<div class="{}" style="left:{x:.1}px;top:{y:.1}px;opacity:{opacity:.2};">{}</div>"#,
                p.class, p.html
            ));
        }
        if html != self.last_popups_html {
            layer.set_inner_html(&html);
            self.last_popups_html = html;
        }
    }

    /// Fit the board and tray between the top bar and the status banner.
    fn update_view(&mut self, aspect: f32) {
        let board = &self.puzzle.board;
        let css_w = self.canvas.client_width().max(1) as f32;
        let css_h = self.canvas.client_height().max(1) as f32;
        let top_px = 62.0_f32.min(css_h * 0.14);
        let bottom_px = 78.0_f32.min(css_h * 0.16);
        let world_w = board.w as f32 + 1.1;
        let world_top = board.h as f32 + 0.25;
        let world_bottom = TRAY_Y - scene::TRAY_H * 0.5 - 0.1;
        let world_h = world_top - world_bottom;
        let avail_w = (css_w - 12.0).max(50.0);
        let avail_h = (css_h - top_px - bottom_px).max(50.0);
        let scale = (avail_w / world_w).min(avail_h / world_h);
        let half_tan = (FOV_Y * 0.5).tan();
        let dist = css_h / (scale * 2.0 * half_tan);
        let offset_px = top_px + avail_h * 0.5 - css_h * 0.5;
        let center_y = (world_top + world_bottom) * 0.5 + offset_px / scale;
        let plane_z = DEPTH * 0.5;
        let cam_pos = Vec3::new(0.0, center_y, plane_z + dist);
        let proj = glam::camera::rh::proj::opengl::perspective(FOV_Y, aspect, 0.5, dist + 40.0);
        let view = glam::camera::rh::view::look_at_mat4(
            cam_pos,
            Vec3::new(0.0, center_y, plane_z),
            Vec3::Y,
        );
        let view_proj = proj * view;
        self.view = View { view_proj, inv: view_proj.inverse(), css_w, css_h };
        self.cam_pos = cam_pos;
    }

    fn render(&mut self) {
        let dpr = self.window.device_pixel_ratio().clamp(1.0, 2.0);
        let css_w = self.canvas.client_width().max(1) as f64;
        let css_h = self.canvas.client_height().max(1) as f64;
        let target_w = (css_w * dpr).round() as u32;
        let target_h = (css_h * dpr).round() as u32;
        if self.canvas.width() != target_w || self.canvas.height() != target_h {
            self.canvas.set_width(target_w);
            self.canvas.set_height(target_h);
        }
        self.update_view(target_w as f32 / target_h.max(1) as f32);

        let board = &self.puzzle.board;
        let w = board.w as f32;
        let t = self.time;
        let building = matches!(self.phase, Phase::Build | Phase::Failed { .. });

        // Where the gift is right now.
        let (gift_pos, gift_visible) = match (&self.phase, &self.play) {
            (Phase::Running { t, .. }, Some(play)) => (play.center(*t), *t > -0.05),
            (Phase::Failed { .. } | Phase::Won { .. }, Some(play)) => (play.center(play.total), true),
            _ => (Vec2::ZERO, false),
        };
        let gift_world = self.gift_world(gift_pos);

        let goal = self.cell_center(board.goal.0, board.goal.1);
        let hopper = self.cell_center(board.spawn.0, board.spawn.1);
        let mut env = LightingEnv {
            clear_color: [0.05, 0.08, 0.14],
            fog_color: [0.05, 0.08, 0.14],
            light_dir: Vec3::new(-0.35, 0.62, 0.70).normalize(),
            key_color: [1.02, 0.95, 0.86],
            sky_color: [0.52, 0.60, 0.78],
            ground_color: [0.30, 0.26, 0.30],
            point_pos: [Vec3::new(0.0, -80.0, 0.0); 4],
            point_col: [[0.0; 3]; 4],
        };
        env.point_pos[0] = goal + Vec3::new(0.0, 0.5, 1.6);
        env.point_col[0] = [0.75, 0.50, 0.22];
        env.point_pos[1] = hopper + Vec3::new(0.0, -0.2, 1.6);
        env.point_col[1] = [0.30, 0.55, 0.34];
        env.point_pos[2] = Vec3::new(0.0, TRAY_Y + 0.4, 2.2);
        env.point_col[2] = [0.42, 0.40, 0.48];
        if gift_visible {
            env.point_pos[3] = gift_world + Vec3::new(0.0, 0.2, 1.2);
            env.point_col[3] = [0.5, 0.42, 0.3];
        }
        self.renderer.begin_frame_env(
            target_w as i32,
            target_h as i32,
            &env,
            self.view.view_proj,
            self.cam_pos,
        );
        self.renderer.draw_mesh(&self.level_mesh, Mat4::IDENTITY, WHITE, 0.15, 0.0);

        let kick_scale = |cell: (i32, i32)| -> f32 {
            self.spring_kick
                .iter()
                .find(|(c, _)| *c == cell)
                .map_or(1.0, |(_, age)| 1.0 + 0.9 * (-age * 7.0).exp() * (age * 26.0).cos())
        };

        // Player-placed pieces.
        for (x, y, piece) in board.placed() {
            let base = Vec3::new(scene::board_x(board, x as f32), y as f32, 0.0);
            let mut m = Mat4::from_translation(base);
            if piece == Piece::Spring {
                m *= Mat4::from_scale(Vec3::new(1.0, kick_scale((x, y)), 1.0));
            }
            let emissive = if matches!(piece, Piece::Booster(_)) { 0.3 } else { 0.0 };
            self.renderer.draw_mesh(&self.piece_meshes[piece.index()], m, WHITE, 0.35, emissive);
        }

        // Bells.
        for (i, (x, y)) in board.bells.iter().enumerate() {
            if self.rung.get(i).copied().unwrap_or(false) {
                continue;
            }
            let c = self.cell_center(*x, *y);
            let m = Mat4::from_translation(c + Vec3::new(0.0, 0.04 * (t * 2.4 + i as f32).sin(), 0.0))
                * Mat4::from_rotation_z(0.22 * (t * 3.1 + i as f32 * 1.7).sin());
            self.renderer.draw_mesh(&self.bell_mesh, m, WHITE, 0.8, 0.35);
        }

        // Tray: spare pieces, selection frame and the GO button.
        for (slot, piece) in self.puzzle.tray().into_iter().enumerate() {
            let c = self.tray.center(slot);
            let stock = self.puzzle.stock_of(piece);
            let selected = self.selected == Some(piece);
            let bob = if selected && building { 0.04 * (t * 5.0).sin() } else { 0.0 };
            let m = Mat4::from_translation(Vec3::new(
                c.x - TRAY_SCALE * 0.5,
                c.y - TRAY_SCALE * 0.22 + bob,
                0.0,
            )) * Mat4::from_scale(Vec3::splat(TRAY_SCALE));
            let tint = if stock == 0 { [0.34, 0.36, 0.42] } else { WHITE };
            self.renderer.draw_mesh(&self.piece_meshes[piece.index()], m, tint, 0.3, 0.0);
            if selected && building {
                let pulse = 0.85 + 0.15 * (t * 5.0).sin();
                let fm = Mat4::from_translation(Vec3::new(c.x, c.y, 0.0))
                    * Mat4::from_scale(Vec3::new(self.tray.slot_w - 0.1, scene::TRAY_H - 0.08, 1.0));
                self.renderer.draw_mesh(
                    &self.frame_mesh,
                    fm,
                    [GOLD[0] * pulse, GOLD[1] * pulse, GOLD[2] * pulse],
                    0.0,
                    0.9,
                );
            }
        }
        let go = self.tray.center(self.tray.slots - 1);
        let running = matches!(self.phase, Phase::Running { .. });
        let go_tint = if running { [0.95, 0.25, 0.25] } else { [0.20, 0.82, 0.38] };
        let size = (self.tray.slot_w - 0.2).min(scene::TRAY_H - 0.2);
        let press = 1.0 - 0.6 * self.button_press;
        let idle = if building { 1.0 + 0.03 * (t * 3.0).sin() } else { 1.0 };
        let gm = Mat4::from_translation(Vec3::new(go.x, go.y, -0.02))
            * Mat4::from_scale(Vec3::new(size * idle, size * idle, press));
        self.renderer.draw_mesh(&self.button_mesh, gm, go_tint, 0.6, 0.25);

        // Hover: outline the square and ghost the piece that would land there.
        if building {
            if let Some((x, y)) = self.hover {
                let c = self.cell_center(x, y);
                let free = board.get(x, y) == Cell::Empty;
                let can = free && self.selected.is_some_and(|p| self.puzzle.stock_of(p) > 0);
                let tint = if can { [1.0, 0.95, 0.7] } else { [0.6, 0.68, 0.8] };
                self.renderer.draw_mesh(
                    &self.frame_thin_mesh,
                    Mat4::from_translation(Vec3::new(c.x, c.y, 0.0)),
                    tint,
                    0.0,
                    0.9,
                );
                if let (true, Some(piece)) = (can, self.selected) {
                    let m = Mat4::from_translation(Vec3::new(c.x - 0.5, y as f32, 0.0));
                    self.renderer.draw_translucent(
                        &self.piece_meshes[piece.index()],
                        m,
                        WHITE,
                        0.4,
                        0.5,
                    );
                }
            }
        }

        // Breadcrumbs from the last attempt.
        if let (true, Some(trail)) = (building, &self.trail_mesh) {
            let m = Mat4::from_translation(Vec3::new(-w * 0.5, 0.0, 0.0));
            self.renderer.draw_translucent(trail, m, [1.0, 0.72, 0.35], 1.0, 0.75);
        }

        // The gift.
        if gift_visible {
            let smashed = matches!(self.phase, Phase::Failed { .. })
                && self.play.as_ref().is_some_and(|p| p.run.outcome == Outcome::Smashed);
            if !smashed {
                let mesh = &self.gift_meshes[(self.puzzle.level.cargo == Cargo::Bauble) as usize];
                let spin = Quat::from_rotation_z(-gift_pos.x / BALL_R);
                let m = Mat4::from_rotation_translation(spin, gift_world);
                self.renderer.draw_mesh(mesh, m, WHITE, 0.9, 0.08);
            }
        } else if building {
            // Waiting in the hopper, peeking over the rim.
            let mesh = &self.gift_meshes[(self.puzzle.level.cargo == Cargo::Bauble) as usize];
            let m = Mat4::from_translation(hopper + Vec3::new(0.0, 0.42 + 0.03 * (t * 2.0).sin(), 0.0))
                * Mat4::from_rotation_y(t * 0.8);
            self.renderer.draw_mesh(mesh, m, WHITE, 0.9, 0.08);
        }

        for p in &self.sparks {
            let frac = (p.ttl / p.max_ttl).clamp(0.0, 1.0);
            let s = p.scale * (0.3 + 0.7 * frac);
            let rot = Quat::from_euler(glam::EulerRot::YXZ, t * 7.0 + p.spin, t * 5.0 + p.spin, 0.0);
            let m = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, p.pos);
            self.renderer.draw_mesh(&self.spark_mesh, m, p.color, 0.1, 0.8);
        }
    }
}

fn load_stars(window: &Window, key: &str) -> u8 {
    window
        .local_storage()
        .ok()
        .flatten()
        .and_then(|s| s.get_item(key).ok().flatten())
        .and_then(|v| v.parse::<u8>().ok())
        .map_or(0, |v| v.min(3))
}

fn save_stars(window: &Window, key: &str, stars: u8) {
    if let Ok(Some(storage)) = window.local_storage() {
        let _ = storage.set_item(key, &stars.to_string());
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

    let bind_pointer = |name: &str, f: fn(&mut AppState, &PointerEvent, f64)| -> Result<(), String> {
        let st = Rc::clone(&state);
        let now_ms = now_ms.clone();
        let cb = Closure::<dyn FnMut(PointerEvent)>::new(move |ev: PointerEvent| {
            ev.prevent_default();
            f(&mut st.borrow_mut(), &ev, now_ms());
        });
        canvas
            .add_event_listener_with_callback(name, cb.as_ref().unchecked_ref())
            .map_err(|e| format!("{name} bind failed: {e:?}"))?;
        cb.forget();
        Ok(())
    };
    bind_pointer("pointerdown", |s, ev, now| s.on_pointer_down(ev, now))?;
    bind_pointer("pointermove", |s, ev, _| s.on_pointer_move(ev))?;
    bind_pointer("pointerup", |s, ev, _| s.on_pointer_up(ev))?;
    bind_pointer("pointercancel", |s, _, _| s.drag_from = None)?;
    bind_pointer("pointerleave", |s, _, _| s.hover = None)?;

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
    bind_button("btn-alley", AppState::next_level)?;
    bind_button("btn-reset", AppState::clear_board)?;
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
