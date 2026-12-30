use std::cell::RefCell;
use std::f32::consts::TAU;
use std::fmt::Write;
use std::rc::Rc;

use engine::audio::{FanfareKind, SynthAudio};
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::Rng;
use engine::ui::{App, Node, Page, PopupLook, Popups, Projector, Store, Viewport, clamp_span, client_pos, stars};
use glam::{Mat4, Quat, Vec2, Vec3};
use web_sys::{KeyboardEvent, PointerEvent, WheelEvent};

use crate::levels::LEVELS;
use crate::machine::{
    self, BOARD_H, BOARD_W, CargoKind, Event, Kind, Level, Machine, Outcome, Part, Role, SNAP, STEP_DT,
};
use crate::scene::{self, DEPTH, TRAY_H, TRAY_Y, TrayLayout};

const WHITE: [f32; 3] = [1.0, 1.0, 1.0];
const GOLD: [f32; 3] = [1.0, 0.82, 0.25];
const RED: [f32; 3] = [1.0, 0.32, 0.30];
const LOCKED: [f32; 3] = [0.62, 0.72, 0.92];
const CONFETTI: [[f32; 3]; 5] = [
    [1.0, 0.24, 0.30],
    [1.0, 0.82, 0.22],
    [0.20, 0.92, 0.54],
    [0.42, 0.86, 1.0],
    [1.0, 0.98, 0.92],
];
const SHARDS: [[f32; 3]; 3] = [[0.55, 0.85, 1.0], [0.95, 0.98, 1.0], [0.25, 0.55, 0.95]];
const DUST: [[f32; 3]; 2] = [[0.86, 0.80, 0.70], [0.70, 0.62, 0.52]];
const FOV_Y: f32 = 0.6;
/// How far a dragged part will slide to find a free spot.
const NUDGE_RADIUS: f32 = 0.75;
/// On touch screens a part carried from the tray rides this far above the finger.
const TOUCH_LIFT: f32 = 0.9;
/// A lighter lift when a small placed part is dragged by touch, so it is not under the finger.
const TOUCH_RELIFT: f32 = 0.6;
/// The row of turn / flip / bin buttons under the tray.
const ACTION_Y: f32 = TRAY_Y - TRAY_H * 0.5 - 0.62;
const ACTION_XS: [f32; 4] = [2.05, 3.35, 4.65, 5.95];
const BUTTON_RADIUS: f32 = 0.5;
const HOLD_DELAY: f32 = 0.4;
const HOLD_REPEAT: f32 = 0.13;
/// Failed runs on a level before the peek is offered.
const PEEK_AFTER: u32 = 3;

struct Spark {
    pos: Vec3,
    vel: Vec3,
    color: [f32; 3],
    scale: f32,
    ttl: f32,
    max_ttl: f32,
    spin: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Build,
    Running,
    /// The run ended without a delivery; the wreckage stays on screen until the next tap.
    Done {
        outcome: Outcome,
    },
    Won {
        at_ms: f64,
        stars: u8,
    },
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    TurnLeft,
    TurnRight,
    Flip,
    Remove,
}

struct Drag {
    idx: usize,
    /// Part centre minus pointer, in world units.
    offset: Vec2,
    start_client: Vec2,
    moved: bool,
    from_tray: bool,
    over_tray: bool,
    pointer_id: i32,
    touch: bool,
}

struct Hud {
    pins: Node,
    status: Node,
    popups: Node,
    level_btn: Node,
    results: Node,
    mute_btn: Node,
}

struct View {
    cam: Projector,
    inv: Mat4,
}

struct Meshes {
    /// Indexed by `Kind::index()`, then by flip.
    parts: Vec<[GpuMesh; 2]>,
    seesaw_plank: GpuMesh,
    fan_blades: GpuMesh,
    fan_stream: GpuMesh,
    jack_head: GpuMesh,
    cargo: [GpuMesh; 3],
    bell: GpuMesh,
    frame: GpuMesh,
    button: GpuMesh,
    spark: GpuMesh,
}

struct AppState {
    page: Page,
    store: Store,
    hud: Hud,
    renderer: Renderer,
    audio: SynthAudio,
    meshes: Meshes,
    level_mesh: GpuMesh,
    trail_mesh: Option<GpuMesh>,

    level_idx: usize,
    level: &'static Level,
    tray: TrayLayout,
    placed: Vec<Part>,
    /// The layout as it stands, unstepped: what build mode draws and checks overlaps with.
    preview: Machine,
    conflicts: Vec<bool>,
    run: Option<Machine>,
    selected: Option<usize>,
    drag: Option<Drag>,
    /// A turn button being held down: which pointer, which way, and when it next repeats.
    held: Option<(i32, Action, f32)>,
    phase: Phase,
    best_stars: Vec<u8>,
    attempts: u32,
    fails: u32,
    peek: bool,
    demo: bool,
    narrow: bool,

    view: View,
    cam_pos: Vec3,
    time: f32,
    step_debt: f32,
    last_time_ms: Option<f64>,
    last_tap_ms: f64,
    last_thud: f32,
    button_press: f32,
    trail: Vec<Vec2>,
    trail_clock: f32,
    sparks: Vec<Spark>,
    popups: Popups,
    fx_rng: Rng,
}

fn cargo_index(kind: CargoKind) -> usize {
    match kind {
        CargoKind::Present => 0,
        CargoKind::Parcel => 1,
        CargoKind::Bauble => 2,
    }
}

fn pose(pos: Vec2, angle: f32) -> Mat4 {
    Mat4::from_translation(Vec3::new(pos.x, pos.y, 0.0)) * Mat4::from_rotation_z(angle)
}

fn ui_stars(earned: u8) -> String {
    stars(earned as usize, 3)
}

fn tinted(base: [f32; 3], k: f32) -> [f32; 3] {
    [base[0] * k, base[1] * k, base[2] * k]
}

impl AppState {
    fn new(page: &Page) -> Result<Self, String> {
        let mut hud = Hud {
            pins: page.node("hud-pins"),
            status: page.node("hud-status"),
            popups: page.node("hud-bubbles"),
            level_btn: page.node("btn-alley"),
            results: page.node("hud-scoreboard"),
            mute_btn: page.node("btn-mute"),
        };
        let mut reset = page.node("btn-reset");
        reset.text("Clear");
        reset.attr("title", "Put every part back in the tray (C)");
        hud.results.attr("aria-label", "Level results");
        hud.status.style("pointer-events: auto;");
        let _ = page
            .canvas
            .set_attribute("style", "cursor: pointer; touch-action: none;");
        // The shared shell has one level button; add a back arrow and a hint button beside it.
        if let Some(next) = hud.level_btn.el() {
            for (id, text, title, place) in [
                ("btn-prev", "\u{25c2}", "Previous level (P)", "beforebegin"),
                ("btn-hint", "?", "Hint: show one way to do it (H)", "afterend"),
            ] {
                let mut btn = page.add_in(next, "button", id, "pill-btn", text);
                btn.attr("title", title);
                if let Some(el) = btn.el() {
                    let _ = next.insert_adjacent_element(place, el);
                }
            }
        }
        let narrow = page
            .window
            .inner_width()
            .ok()
            .and_then(|w| w.as_f64())
            .is_some_and(|w| w < 560.0);
        if narrow {
            page.query(".toy-topbar-left a.pill-btn").text("\u{2190}");
            hud.mute_btn.text("\u{266a}");
        }

        let renderer = Renderer::from_canvas(&page.canvas)?;
        let up = |data| renderer.upload_mesh(&data);
        let mut parts = Vec::new();
        for kind in Kind::ALL {
            parts.push([up(scene::build_part(kind, false))?, up(scene::build_part(kind, true))?]);
        }
        let meshes = Meshes {
            parts,
            seesaw_plank: up(scene::build_seesaw_plank())?,
            fan_blades: up(scene::build_fan_blades())?,
            fan_stream: up(scene::build_fan_stream())?,
            jack_head: up(scene::build_jack_head())?,
            cargo: [
                up(scene::build_cargo(CargoKind::Present))?,
                up(scene::build_cargo(CargoKind::Parcel))?,
                up(scene::build_cargo(CargoKind::Bauble))?,
            ],
            bell: up(scene::build_bell())?,
            frame: up(scene::build_frame(0.05))?,
            button: up(scene::build_button())?,
            spark: up(scene::build_spark())?,
        };

        let store = page.store();
        let stored = |key: &str| store.get::<usize>(key).unwrap_or(0);
        let from_url = page
            .url_param("level")
            .and_then(|s| s.parse::<usize>().ok())
            .map(|n| n.clamp(1, LEVELS.len()) - 1);
        let level_idx = from_url.unwrap_or_else(|| stored("gift-chute.v2.level").min(LEVELS.len() - 1));
        let url = page.url();
        let demo = url.contains("?demo") || url.contains("&demo");

        let level = &LEVELS[level_idx];
        let tray = TrayLayout::new(level.tray.len());
        let level_mesh = up(scene::build_level(level, &tray))?;
        let best_stars = LEVELS.iter().map(|l| stored(&l.storage_key()).min(3) as u8).collect();
        let placed = if demo { level.solution.to_vec() } else { Vec::new() };
        let preview = Machine::new(level, &placed);

        let mut state = Self {
            conflicts: preview.conflicts(),
            preview,
            page: page.clone(),
            store,
            hud,
            renderer,
            audio: SynthAudio::new(),
            meshes,
            level_mesh,
            trail_mesh: None,
            level_idx,
            level,
            tray,
            placed,
            run: None,
            selected: None,
            drag: None,
            held: None,
            phase: Phase::Build,
            best_stars,
            attempts: 0,
            fails: 0,
            peek: false,
            demo,
            narrow,
            view: View {
                cam: Projector::new(Mat4::IDENTITY, 1.0, 1.0),
                inv: Mat4::IDENTITY,
            },
            cam_pos: Vec3::ZERO,
            time: 0.0,
            step_debt: 0.0,
            last_time_ms: None,
            last_tap_ms: -1000.0,
            last_thud: 0.0,
            button_press: 0.0,
            trail: Vec::new(),
            trail_clock: 0.0,
            sparks: Vec::with_capacity(200),
            popups: Popups::new(6),
            fx_rng: Rng::new(2026_1224),
        };
        state.sync_level_button();
        Ok(state)
    }

    // ----- Level flow -----

    fn select_level(&mut self, idx: usize) {
        self.level_idx = idx % LEVELS.len();
        self.level = &LEVELS[self.level_idx];
        self.tray = TrayLayout::new(self.level.tray.len());
        match self.renderer.upload_mesh(&scene::build_level(self.level, &self.tray)) {
            Ok(mesh) => {
                let old = std::mem::replace(&mut self.level_mesh, mesh);
                self.renderer.delete_mesh(old);
            }
            Err(e) => web_sys::console::error_1(&e.into()),
        }
        self.store.set("gift-chute.v2.level", self.level_idx);
        self.placed.clear();
        self.attempts = 0;
        self.fails = 0;
        self.peek = false;
        self.demo = false;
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
        self.placed.clear();
        self.back_to_build(false);
        self.audio.play_snow_plop();
    }

    fn sync_level_button(&mut self) {
        let text = format!("{}/{} \u{25b8}", self.level_idx + 1, LEVELS.len());
        self.hud.level_btn.text(&text);
        self.hud.level_btn.attr("title", "Next level (N)");
    }

    fn toggle_mute(&mut self) {
        let muted = self.audio.toggle_mute();
        self.hud.mute_btn.text(match (self.narrow, muted) {
            (true, true) => "\u{266a}\u{2715}",
            (true, false) => "\u{266a}",
            (false, true) => "SFX: OFF",
            (false, false) => "SFX: ON",
        });
    }

    /// Re-derive the build-mode machine after the layout changed.
    fn rebuild(&mut self) {
        self.preview = Machine::new(self.level, &self.placed);
        self.conflicts = self.preview.conflicts();
        if self.selected.is_some_and(|i| i >= self.placed.len()) {
            self.selected = None;
        }
    }

    /// Return to building. `keep_trail` leaves the last run's breadcrumbs on the board.
    fn back_to_build(&mut self, keep_trail: bool) {
        self.phase = Phase::Build;
        self.run = None;
        self.held = None;
        // A part still in hand over the tray goes back where it came from.
        if let Some(drag) = self.drag.take()
            && drag.from_tray
            && (!drag.moved || drag.over_tray)
            && drag.idx < self.placed.len()
        {
            self.placed.remove(drag.idx);
        }
        self.selected = None;
        self.audio.set_roll_rumble(0.0, false);
        self.hud.results.html("");
        if !keep_trail {
            self.trail.clear();
            self.upload_trail();
        }
        self.rebuild();
    }

    fn upload_trail(&mut self) {
        if let Some(mesh) = self.trail_mesh.take() {
            self.renderer.delete_mesh(mesh);
        }
        if !self.trail.is_empty() {
            self.trail_mesh = self.renderer.upload_mesh(&scene::build_trail(&self.trail)).ok();
        }
    }

    fn player_conflict(&self) -> bool {
        self.conflicts.iter().skip(self.preview.fixed_count).any(|c| *c)
    }

    fn start_run(&mut self) {
        if self.drag.is_some() {
            return;
        }
        if self.phase == Phase::Build && self.player_conflict() {
            self.popups.push(
                Vec3::new(BOARD_W * 0.5, BOARD_H * 0.5, DEPTH),
                "Red parts overlap",
                "score-pop tone-miss",
                1.8,
            );
            self.audio.play_stone_clack(0.4, true);
            return;
        }
        self.back_to_build(false);
        self.popups.clear();
        self.run = Some(Machine::new(self.level, &self.placed));
        self.phase = Phase::Running;
        self.step_debt = 0.0;
        self.trail_clock = 0.0;
        self.attempts += 1;
        self.button_press = 1.0;
        self.audio.play_meter_lock(2);
    }

    fn stop_run(&mut self) {
        if self.phase == Phase::Running {
            self.back_to_build(true);
            self.audio.play_meter_lock(0);
        }
    }

    fn primary(&mut self, now_ms: f64) {
        if self.drag.is_some() {
            return;
        }
        match self.phase {
            Phase::Build => self.start_run(),
            Phase::Running => self.stop_run(),
            Phase::Done { .. } => {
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

    // ----- Building -----

    fn stock_of(&self, kind: Kind) -> usize {
        let total = self
            .level
            .tray
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or(0, |(_, n)| *n as usize);
        total.saturating_sub(self.placed.iter().filter(|p| p.kind == kind).count())
    }

    /// The player's part under a world point, or `Err(())` if only a bolted-down one is.
    fn part_at(&self, p: Vec2) -> Option<Result<usize, ()>> {
        let fixed = self.preview.fixed_count;
        let mut best: Option<(f32, usize)> = None;
        for (i, part) in self.preview.parts.iter().enumerate() {
            let half = scene::part_half_extents(part.kind) + Vec2::splat(0.2);
            let (s, c) = part.angle().sin_cos();
            let d = p - part.pos;
            let local = Vec2::new(c * d.x + s * d.y, -s * d.x + c * d.y);
            if local.x.abs() <= half.x && local.y.abs() <= half.y {
                let score = (local / half).length() + if i < fixed { 0.5 } else { 0.0 };
                if best.is_none_or(|(b, _)| score < b) {
                    best = Some((score, i));
                }
            }
        }
        best.map(|(_, i)| if i < fixed { Err(()) } else { Ok(i - fixed) })
    }

    /// Put `part` at slot `idx`, sliding it to the nearest free spot if there is one close by.
    fn place_at(&mut self, idx: usize, part: Part) {
        let mut others = self.placed.clone();
        others.remove(idx);
        let fitted = machine::nearest_free(self.level, &others, part, NUDGE_RADIUS).unwrap_or(part.snapped());
        if self.placed[idx] != fitted {
            self.placed[idx] = fitted;
            self.rebuild();
        }
    }

    /// The buttons that apply to the selected part. They sit in a fixed row under the tray so
    /// they never move under a finger or cover the board.
    fn action_buttons(&self) -> Vec<(Action, Vec2)> {
        let Some(part) = self.selected.and_then(|i| self.placed.get(i)) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if part.kind.rotatable() {
            out.push((Action::TurnLeft, Vec2::new(ACTION_XS[0], ACTION_Y)));
            out.push((Action::TurnRight, Vec2::new(ACTION_XS[1], ACTION_Y)));
        }
        if part.kind.flippable() {
            out.push((Action::Flip, Vec2::new(ACTION_XS[2], ACTION_Y)));
        }
        out.push((Action::Remove, Vec2::new(ACTION_XS[3], ACTION_Y)));
        out
    }

    fn act(&mut self, action: Action) {
        let Some(idx) = self.selected else { return };
        let Some(mut part) = self.placed.get(idx).copied() else {
            return;
        };
        match action {
            Action::TurnLeft | Action::TurnRight => {
                if !part.kind.rotatable() {
                    return;
                }
                part.rot += if action == Action::TurnLeft { 1 } else { -1 };
                self.place_at(idx, part);
                self.audio.play_meter_lock(1);
            }
            Action::Flip => {
                if !part.kind.flippable() {
                    return;
                }
                part.flip = !part.flip;
                self.place_at(idx, part);
                self.audio.play_meter_lock(1);
            }
            Action::Remove => {
                self.drag = None;
                self.placed.remove(idx);
                self.selected = None;
                self.rebuild();
                self.audio.play_meter_lock(0);
            }
        }
    }

    fn nudge(&mut self, dx: f32, dy: f32) {
        let Some(idx) = self.selected else { return };
        let mut part = self.placed[idx];
        part.pos += Vec2::new(dx, dy) * SNAP;
        self.placed[idx] = part.snapped();
        self.rebuild();
    }

    // ----- Input -----

    fn world_at(&self, client: Vec2) -> Vec2 {
        let rect = self.page.canvas.get_bounding_client_rect();
        let size = self.view.cam.size;
        let nx = (client.x - rect.left() as f32) / size.x * 2.0 - 1.0;
        let ny = 1.0 - (client.y - rect.top() as f32) / size.y * 2.0;
        let near = self.view.inv.project_point3(Vec3::new(nx, ny, -1.0));
        let far = self.view.inv.project_point3(Vec3::new(nx, ny, 1.0));
        let plane_z = DEPTH * 0.5;
        let k = (plane_z - near.z) / (far.z - near.z);
        (near + (far - near) * k).truncate()
    }

    fn on_pointer_down(&mut self, ev: &PointerEvent) {
        let now_ms = self.page.now_ms();
        if ev.button() != 0 || now_ms - self.last_tap_ms < 60.0 || self.drag.is_some() {
            return;
        }
        self.last_tap_ms = now_ms;
        self.audio.unlock();
        self.demo = false;
        let client = client_pos(ev);
        let world = self.world_at(client);
        let on_go = self.tray.slot_at(world) == Some(self.tray.slots - 1);
        match self.phase {
            Phase::Running => return self.stop_run(),
            Phase::Won { at_ms, .. } => {
                // NEXT moves on; a tap anywhere else goes back to tinker with the winning build.
                if on_go {
                    self.primary(now_ms);
                } else if now_ms - at_ms > 700.0 {
                    self.back_to_build(true);
                }
                return;
            }
            Phase::Done { .. } => {
                self.back_to_build(true);
                if !on_go {
                    return;
                }
            }
            Phase::Build => {}
        }

        if let Some((action, _)) = self
            .action_buttons()
            .into_iter()
            .find(|(_, c)| (*c - world).length() < BUTTON_RADIUS + 0.08)
        {
            if action != Action::Remove {
                self.held = Some((ev.pointer_id(), action, self.time + HOLD_DELAY));
                // Keep the release coming here even if the mouse drifts onto the banner below,
                // or the part would go on turning with nothing held.
                let _ = self.page.canvas.set_pointer_capture(ev.pointer_id());
            }
            return self.act(action);
        }
        if let Some(slot) = self.tray.slot_at(world) {
            if slot == self.tray.slots - 1 {
                return self.start_run();
            }
            let kind = self.level.tray[slot].0;
            if self.stock_of(kind) == 0 {
                let c = self.tray.center(slot);
                self.popups.push(
                    Vec3::new(c.x, c.y + 0.5, DEPTH),
                    "None left",
                    "score-pop tone-miss",
                    1.0,
                );
                self.audio.play_stone_clack(0.3, true);
                return;
            }
            // A new part rides out of the tray with the pointer.
            let touch = ev.pointer_type() != "mouse";
            let offset = if touch { Vec2::new(0.0, TOUCH_LIFT) } else { Vec2::ZERO };
            self.placed.push(Part::new(kind, world.x, world.y));
            let idx = self.placed.len() - 1;
            self.selected = Some(idx);
            self.drag = Some(Drag {
                idx,
                offset,
                start_client: client,
                moved: false,
                from_tray: true,
                over_tray: true,
                pointer_id: ev.pointer_id(),
                touch,
            });
            self.rebuild();
            self.audio.play_meter_lock(1);
            let _ = self.page.canvas.set_pointer_capture(ev.pointer_id());
            return;
        }
        match self.part_at(world) {
            Some(Ok(idx)) => {
                self.selected = Some(idx);
                let offset = self.placed[idx].pos - world;
                let touch = ev.pointer_type() != "mouse";
                self.drag = Some(Drag {
                    idx,
                    offset,
                    start_client: client,
                    moved: false,
                    from_tray: false,
                    over_tray: false,
                    pointer_id: ev.pointer_id(),
                    touch,
                });
                self.audio.play_meter_lock(1);
                let _ = self.page.canvas.set_pointer_capture(ev.pointer_id());
            }
            Some(Err(())) => {
                self.selected = None;
                self.popups.push(
                    world.extend(DEPTH),
                    "That one is bolted down",
                    "score-pop tone-miss",
                    1.0,
                );
                self.audio.play_stone_clack(0.3, true);
            }
            None => self.selected = None,
        }
    }

    fn on_pointer_move(&mut self, ev: &PointerEvent) {
        let client = client_pos(ev);
        let world = self.world_at(client);
        let Some(drag) = &mut self.drag else { return };
        if drag.pointer_id != ev.pointer_id() || (!drag.moved && (client - drag.start_client).length() < 6.0) {
            return;
        }
        let Some(mut part) = self.placed.get(drag.idx).copied() else {
            self.drag = None;
            return;
        };
        if !drag.moved && drag.touch && !drag.from_tray && scene::part_half_extents(part.kind).max_element() < 0.5 {
            drag.offset.y += TOUCH_RELIFT;
        }
        drag.moved = true;
        let (idx, target) = (drag.idx, world + drag.offset);
        drag.over_tray = target.y < -0.2;
        part.pos = target;
        self.place_at(idx, part);
    }

    fn on_pointer_up(&mut self, ev: &PointerEvent) {
        if self.held.is_some_and(|h| h.0 == ev.pointer_id()) {
            self.held = None;
        }
        if self.drag.as_ref().is_none_or(|d| d.pointer_id != ev.pointer_id()) {
            return;
        }
        let Some(drag) = self.drag.take() else { return };
        if self.phase != Phase::Build || drag.idx >= self.placed.len() {
            return;
        }
        if drag.from_tray && !drag.moved {
            // A plain tap on the tray: drop the part on a free spot, fanned out across the board.
            let mut part = self.placed[drag.idx];
            let n = drag.idx as f32;
            part.pos = Vec2::new(1.5 + (n * 2.25) % 5.5, BOARD_H * 0.62 - (n * 0.75) % 2.0);
            let mut others = self.placed.clone();
            others.remove(drag.idx);
            self.placed[drag.idx] = machine::nearest_free(self.level, &others, part, 3.0).unwrap_or(part.snapped());
            self.rebuild();
            self.audio.play_wood_thump(0.35);
        } else if drag.over_tray {
            // Dragged back down to the tray: put it away.
            self.placed.remove(drag.idx);
            self.selected = None;
            self.rebuild();
            self.audio.play_meter_lock(0);
        } else if drag.moved {
            self.audio.play_wood_thump(0.35);
            let p = self.placed[drag.idx].pos;
            self.spawn_sparks(Vec3::new(p.x, p.y, DEPTH), 5, &DUST, 1.4, 0.4);
        }
    }

    fn on_pointer_cancel(&mut self, ev: &PointerEvent) {
        if self.held.is_some_and(|h| h.0 == ev.pointer_id()) {
            self.held = None;
        }
        if self.drag.as_ref().is_none_or(|d| d.pointer_id != ev.pointer_id()) {
            return;
        }
        if let Some(drag) = self.drag.take()
            && drag.from_tray
            && drag.idx < self.placed.len()
        {
            self.placed.remove(drag.idx);
            self.selected = None;
            self.rebuild();
        }
    }

    fn on_wheel(&mut self, ev: &WheelEvent) {
        if self.phase == Phase::Build && self.selected.is_some() {
            self.act(if ev.delta_y() < 0.0 {
                Action::TurnLeft
            } else {
                Action::TurnRight
            });
        }
    }

    fn on_key_down(&mut self, ev: &KeyboardEvent) {
        let now_ms = self.page.now_ms();
        if ev.ctrl_key() || ev.meta_key() || ev.alt_key() || self.drag.is_some() {
            return;
        }
        self.demo = false;
        let building = self.phase == Phase::Build;
        let key = ev.key();
        if ev.repeat()
            && !matches!(
                key.as_str(),
                "q" | "e" | "Q" | "E" | "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown"
            )
        {
            return;
        }
        match key.as_str() {
            " " | "Enter" => {
                ev.prevent_default();
                self.audio.unlock();
                self.primary(now_ms);
            }
            "n" | "N" | "]" => self.next_level(),
            "p" | "P" | "[" => self.prev_level(),
            "c" | "C" => self.clear_board(),
            "m" | "M" => self.toggle_mute(),
            "h" | "H" => self.toggle_peek(),
            "Escape" => {
                if building {
                    self.selected = None;
                } else {
                    self.back_to_build(true);
                }
            }
            "q" | "Q" | "r" | "R" if building => self.act(Action::TurnLeft),
            "e" | "E" if building => self.act(Action::TurnRight),
            "x" | "X" if building => self.act(Action::Flip),
            "Delete" | "Backspace" if building => {
                ev.prevent_default();
                self.act(Action::Remove);
            }
            "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown" if building && self.selected.is_some() => {
                ev.prevent_default();
                match key.as_str() {
                    "ArrowLeft" => self.nudge(-1.0, 0.0),
                    "ArrowRight" => self.nudge(1.0, 0.0),
                    "ArrowUp" => self.nudge(0.0, 1.0),
                    _ => self.nudge(0.0, -1.0),
                }
            }
            _ => {}
        }
    }

    /// The status banner doubles as the peek button once the player has struggled a bit.
    fn status_tapped(&mut self) {
        if self.peek || self.fails >= PEEK_AFTER {
            self.toggle_peek();
        }
    }

    /// Show or hide ghosts of one way to solve the level.
    fn toggle_peek(&mut self) {
        if self.phase == Phase::Running || matches!(self.phase, Phase::Won { .. }) {
            return;
        }
        if matches!(self.phase, Phase::Done { .. }) {
            self.back_to_build(true);
        }
        self.peek = !self.peek && !self.level.solution.is_empty();
        self.audio.play_meter_lock(1);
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
                pos: origin + Vec3::Z * 0.2,
                vel: Vec3::new(ang.cos() * spd, ang.sin() * spd + up, self.fx_rng.range_f32(0.0, 0.6)),
                color: palette[i % palette.len()],
                scale: self.fx_rng.range_f32(0.6, 1.3),
                ttl: life,
                max_ttl: life,
                spin: self.fx_rng.range_f32(0.0, TAU),
            });
        }
    }

    fn fire_event(&mut self, ev: Event, rung: usize) {
        match ev {
            Event::Thud { pos, speed, soft } => {
                if self.time - self.last_thud < 0.06 {
                    return;
                }
                self.last_thud = self.time;
                if soft {
                    self.audio.play_snow_plop();
                } else {
                    self.audio.play_wood_thump((speed / 9.0).clamp(0.15, 1.0));
                }
                if speed > 4.0 {
                    self.spawn_sparks(pos.extend(DEPTH), 5, &DUST, 1.8, 0.5);
                }
            }
            Event::Bounce { pos, speed } => {
                self.audio.play_bumper_boing((speed / 10.0).clamp(0.3, 1.0));
                self.spawn_sparks(pos.extend(DEPTH), 4, &[[0.45, 1.0, 0.55], WHITE], 2.0, 0.6);
            }
            Event::Jack { pos, .. } => {
                self.audio.play_catapult_launch();
                self.spawn_sparks(pos.extend(DEPTH), 8, &CONFETTI, 3.0, 0.8);
            }
            Event::Bell { index } => {
                self.audio.play_chimney_chime(rung.saturating_sub(1) as u32, true);
                let b = self.level.bells[index];
                self.spawn_sparks(Vec3::new(b.0, b.1, DEPTH), 12, &[GOLD, WHITE], 2.6, 0.8);
            }
            Event::Shatter { pos } => {
                self.audio.play_block_crack(1.0, true);
                self.spawn_sparks(pos.extend(DEPTH), 26, &SHARDS, 4.0, 1.6);
                self.popups
                    .push(pos.extend(DEPTH) + Vec3::Y * 0.5, "SMASH!", "score-pop tone-big", 1.6);
            }
            Event::Sacked { .. } => {
                self.audio.play_gift_drop();
                let s = self.level.sack;
                self.spawn_sparks(Vec3::new(s.0, s.1 + 0.9, DEPTH), 10, &CONFETTI, 2.4, 1.4);
            }
        }
    }

    fn finish_run(&mut self, outcome: Outcome, now_ms: f64) {
        self.audio.set_roll_rumble(0.0, false);
        let Some(run) = &self.run else { return };
        if outcome == Outcome::Won {
            let stars = machine::stars(self.level, run);
            let best = &mut self.best_stars[self.level_idx];
            let new_best = stars > *best;
            if new_best {
                *best = stars;
                self.store.set(&self.level.storage_key(), stars);
            }
            self.audio.play_fanfare(if stars == 3 {
                FanfareKind::Strike
            } else {
                FanfareKind::Spare
            });
            let s = self.level.sack;
            self.spawn_sparks(Vec3::new(s.0, s.1 + 1.0, DEPTH), 50, &CONFETTI, 5.0, 2.4);
            self.show_results(stars, new_best);
            self.phase = Phase::Won { at_ms: now_ms, stars };
        } else {
            self.fails += 1;
            if outcome != Outcome::Broken {
                self.audio.play_elf_panic(0.4);
                let s = self.level.sack;
                let (got, all) = (run.in_sack.iter().filter(|b| **b).count(), run.in_sack.len());
                let word = if got == 0 {
                    "Still empty!".to_string()
                } else {
                    format!("{got} of {all}!")
                };
                self.popups
                    .push(Vec3::new(s.0, s.1 + 1.4, DEPTH), word, "score-pop tone-big", 1.8);
            }
            self.phase = Phase::Done { outcome };
        }
    }

    fn show_results(&mut self, stars: u8, new_best: bool) {
        let Some(run) = &self.run else { return };
        let star_str = ui_stars(stars);
        let used = self.placed.len();
        let bells = run.bells.len();
        let bell_line = if bells == 0 {
            String::new()
        } else if run.bells_rung() == bells {
            "<div>Every bell rung \u{2713}</div>".to_string()
        } else {
            format!(
                "<div>Bells {}/{bells} \u{2014} ring them all for a star</div>",
                run.bells_rung()
            )
        };
        let par = self.level.par as usize;
        let par_line = if used <= par {
            format!(
                "<div>{used} part{} \u{2014} on par \u{2713}</div>",
                if used == 1 { "" } else { "s" }
            )
        } else {
            format!("<div>{used} parts \u{2014} par is {par}</div>")
        };
        let best_line = if new_best {
            "<div class=\"result-new\">New best!</div>"
        } else {
            ""
        };
        let last = self.level_idx + 1 == LEVELS.len();
        self.hud.results.html(&format!(
            "<div class=\"result-card\"><div class=\"result-stars\">{star_str}</div>\
             <div class=\"result-score\">{} delivered!</div>{bell_line}{par_line}{best_line}\
             <div>{}</div></div>",
            self.level.name,
            if last {
                "NEXT starts again from the top \u{2022} tap elsewhere to keep tinkering"
            } else {
                "NEXT for the next level \u{2022} tap elsewhere to keep tinkering"
            },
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

        if self.demo && self.phase == Phase::Build && self.attempts == 0 && self.time > 0.8 {
            self.start_run();
        }

        if self.phase == Phase::Running {
            self.step_debt += dt;
            let mut steps = 0;
            let mut finished = None;
            while self.step_debt >= STEP_DT && steps < 16 && finished.is_none() {
                self.step_debt -= STEP_DT;
                steps += 1;
                let Some(run) = &mut self.run else { break };
                run.step();
                let events = run.events.clone();
                let rung = run.bells_rung();
                finished = run.outcome;
                for ev in events {
                    self.fire_event(ev, rung);
                }
            }
            if steps == 16 {
                self.step_debt = 0.0;
            }
            // Breadcrumbs behind each gift, and a rumble for whatever is rolling.
            self.trail_clock += dt;
            let mut grew = false;
            if let Some(run) = &self.run {
                if self.trail_clock > 0.06 && self.trail.len() < 900 {
                    self.trail_clock = 0.0;
                    let before = self.trail.len();
                    for id in &run.cargo_bodies {
                        let b = &run.world.bodies[*id];
                        if b.alive && b.vel.length() > 0.3 {
                            self.trail.push(b.pos);
                        }
                    }
                    grew = self.trail.len() > before;
                }
                let fastest = run
                    .cargo_bodies
                    .iter()
                    .map(|id| run.world.bodies[*id].vel.length())
                    .fold(0.0, f32::max);
                self.audio.set_roll_rumble((fastest / 8.0).min(1.0), fastest > 0.5);
            }
            if grew {
                self.upload_trail();
            }
            if let Some(outcome) = finished {
                self.finish_run(outcome, now_ms);
            }
        }
        if let Some((id, action, due)) = self.held
            && self.phase == Phase::Build
            && self.time >= due
        {
            self.held = Some((id, action, self.time + HOLD_REPEAT));
            self.act(action);
        }
        if let Phase::Won { .. } = self.phase
            && self.fx_rng.next_f32() < dt * 3.0
        {
            let p = Vec3::new(
                self.fx_rng.range_f32(0.5, BOARD_W - 0.5),
                self.fx_rng.range_f32(0.4, 1.0) * BOARD_H,
                DEPTH,
            );
            self.spawn_sparks(p, 14, &CONFETTI, 3.6, 1.2);
        }

        self.button_press = (self.button_press - dt * 4.0).max(0.0);
        for p in &mut self.sparks {
            p.ttl -= dt;
            p.vel.y -= 7.0 * dt;
            p.pos += p.vel * dt;
        }
        self.sparks.retain(|p| p.ttl > 0.0);
        self.popups.tick(dt);

        self.sync_hud();
        self.render();
        self.sync_labels();
    }

    fn sync_hud(&mut self) {
        let level = self.level;
        let best = self.best_stars[self.level_idx];
        let stars = ui_stars(best);
        let pins = format!(
            "{} \u{2022} {stars} \u{2022} Parts {} (par {})",
            level.name,
            self.placed.len(),
            level.par
        );
        self.hud.pins.text(&pins);

        let stuck = self.fails >= PEEK_AFTER;
        let status = match self.phase {
            Phase::Build => {
                if self.peek {
                    "The green ghosts show one way to do it. There are others!".to_string()
                } else if self.drag.as_ref().is_some_and(|d| d.over_tray && d.moved) {
                    "Let go to put it back in the tray".to_string()
                } else if let Some(part) = self.selected.and_then(|i| self.placed.get(i)) {
                    part.kind.blurb().to_string()
                } else if stuck && !level.solution.is_empty() {
                    format!("{} Stuck? Tap ? up top for a peek.", level.hint)
                } else {
                    level.hint.to_string()
                }
            }
            Phase::Running => "Tap anywhere to stop and rebuild".to_string(),
            Phase::Done { outcome } => {
                let got = self
                    .run
                    .as_ref()
                    .map_or(0, |r| r.in_sack.iter().filter(|b| **b).count());
                let what = match outcome {
                    Outcome::Broken => "The bauble hit something hard too fast and smashed!",
                    Outcome::TimedOut => "Still going, but no delivery.",
                    _ if got > 0 => "Everything has stopped with a gift still out.",
                    _ => "Everything has stopped, and the sack is still empty.",
                };
                if stuck {
                    format!("{what} Tap to rebuild, or tap ? up top for a peek.")
                } else {
                    format!("{what} Tap to rebuild \u{2014} the dots show where it went.")
                }
            }
            Phase::Won { stars, .. } => {
                if stars == 3 {
                    "Perfect delivery! NEXT for the next level.".to_string()
                } else {
                    "Delivered! NEXT moves on, or tap the board to tinker for three stars.".to_string()
                }
            }
        };
        self.hud.status.text(&status);
    }

    /// Tray counts, button captions and floating popups, as HTML laid over the canvas.
    fn sync_labels(&mut self) {
        let cam = self.view.cam;
        let mut html = String::new();
        let px_per_unit = cam
            .screen(Vec3::ZERO)
            .zip(cam.screen(Vec3::X))
            .map_or(40.0, |(a, b)| (b.x - a.x).abs());
        let font = (px_per_unit * 0.3).clamp(11.0, 22.0);
        let label = |html: &mut String, at: Vec3, text: &str, size: f32, color: &str| {
            if let Some(p) = cam.screen(at) {
                let _ = write!(
                    html,
                    r#"<div class="score-pop" style="left:{:.1}px;top:{:.1}px;font-size:{size:.1}px;color:{color};transform:translate(-50%,-50%);">{text}</div>"#,
                    p.x, p.y
                );
            }
        };

        for (slot, (kind, _)) in self.level.tray.iter().enumerate() {
            let c = self.tray.center(slot);
            let stock = self.stock_of(*kind);
            let color = if stock == 0 { "#7f8ea8" } else { "#fff6d8" };
            label(
                &mut html,
                Vec3::new(c.x, c.y - TRAY_H * 0.5 + 0.22, 0.2),
                &format!("&times;{stock}"),
                font,
                color,
            );
        }
        let go = self.tray.center(self.tray.slots - 1);
        let caption = match self.phase {
            Phase::Running => "STOP",
            Phase::Won { .. } => "NEXT",
            _ => "GO",
        };
        label(&mut html, Vec3::new(go.x, go.y, 0.3), caption, font * 1.15, "#fff");

        let best = self.best_stars[self.level_idx];
        let stars = ui_stars(best);
        label(
            &mut html,
            Vec3::new(BOARD_W * 0.5, BOARD_H + 0.02, DEPTH),
            &format!(
                "{} {stars} &bull; {} part{} (par {})",
                self.level.name,
                self.placed.len(),
                if self.placed.len() == 1 { "" } else { "s" },
                self.level.par
            ),
            font * 0.85,
            "#ffe9a8",
        );
        if self.phase == Phase::Build {
            for (action, c) in self.action_buttons() {
                let glyph = match action {
                    Action::TurnLeft => "\u{21ba}",
                    Action::TurnRight => "\u{21bb}",
                    Action::Flip => "\u{21c4}",
                    Action::Remove => "\u{2715}",
                };
                label(&mut html, Vec3::new(c.x, c.y, 0.3), glyph, font * 1.5, "#fff");
            }
        }

        // These popups only drift and fade: no pop-in scale, and anchored by the stylesheet.
        for p in self.popups.placed(&cam, PopupLook::rise(0.5), Vec3::ZERO) {
            let x = clamp_span(p.x, 90.0, cam.size.x - 90.0);
            let y = clamp_span(p.y, 70.0, cam.size.y - 60.0);
            let _ = write!(
                html,
                r#"<div class="{}" style="left:{x:.1}px;top:{y:.1}px;opacity:{:.2};">{}</div>"#,
                p.popup.class, p.opacity, p.popup.html
            );
        }
        self.hud.popups.html(&html);
    }

    /// Fit the board and tray between the top bar and the status banner.
    fn update_view(&mut self, vp: &Viewport) {
        let (css_w, css_h) = (vp.css.x, vp.css.y);
        let top_px = 62.0_f32.min(css_h * 0.14);
        let bottom_px = 78.0_f32.min(css_h * 0.16);
        let world_w = BOARD_W + 0.9;
        let world_top = BOARD_H + 0.3;
        let world_bottom = ACTION_Y - BUTTON_RADIUS - 0.12;
        let world_h = world_top - world_bottom;
        let avail_w = (css_w - 12.0).max(50.0);
        let avail_h = (css_h - top_px - bottom_px).max(50.0);
        let scale = (avail_w / world_w).min(avail_h / world_h);
        let half_tan = (FOV_Y * 0.5).tan();
        let dist = css_h / (scale * 2.0 * half_tan);
        let offset_px = top_px + avail_h * 0.5 - css_h * 0.5;
        let center = Vec2::new(BOARD_W * 0.5, (world_top + world_bottom) * 0.5 + offset_px / scale);
        let plane_z = DEPTH * 0.5;
        let cam_pos = Vec3::new(center.x, center.y, plane_z + dist);
        let proj = glam::camera::rh::proj::opengl::perspective(FOV_Y, vp.aspect(), 0.5, dist + 40.0);
        let view = glam::camera::rh::view::look_at_mat4(cam_pos, Vec3::new(center.x, center.y, plane_z), Vec3::Y);
        let view_proj = proj * view;
        self.view = View {
            cam: vp.projector(view_proj),
            inv: view_proj.inverse(),
        };
        self.cam_pos = cam_pos;
    }

    fn draw_machine(&self, m: &Machine, building: bool) {
        let r = &self.renderer;
        let t = self.time;
        for actor in &m.actors {
            let body = &m.world.bodies[actor.body];
            if !body.alive {
                continue;
            }
            let model = pose(body.pos, body.rot.angle());
            let player_idx = actor.part.and_then(|p| p.checked_sub(m.fixed_count));
            let locked = actor.part.is_some() && player_idx.is_none();
            let clash = building
                && actor
                    .part
                    .is_some_and(|p| self.conflicts.get(p).copied().unwrap_or(false));
            let away = building
                && self
                    .drag
                    .as_ref()
                    .is_some_and(|d| d.moved && d.over_tray && Some(d.idx) == player_idx);
            let tint = if away {
                [0.45, 0.48, 0.55]
            } else if clash && !locked {
                tinted(RED, 0.9 + 0.1 * (t * 9.0).sin())
            } else if locked {
                LOCKED
            } else {
                WHITE
            };
            let glow = if clash && !locked { 0.35 } else { 0.0 };
            match actor.role {
                Role::Frame | Role::Wall(_) | Role::Sack => {}
                Role::SeesawPlank => r.draw_mesh(&self.meshes.seesaw_plank, model, tint, 0.3, glow),
                Role::Cargo(i) => {
                    let mesh = &self.meshes.cargo[cargo_index(m.cargo_kinds[i])];
                    r.draw_mesh(mesh, model, WHITE, 0.9, 0.08);
                }
                Role::Part(kind) => {
                    let part = actor.part.map(|p| m.parts[p]);
                    let flip = part.is_some_and(|p| p.flip) as usize;
                    r.draw_mesh(&self.meshes.parts[kind.index()][flip], model, tint, 0.35, glow);
                    if locked && !kind.is_loose() {
                        // A steel bolt marks the level's own fixtures.
                        let bolt = model
                            * Mat4::from_translation(Vec3::Z * (DEPTH * 0.72))
                            * Mat4::from_scale(Vec3::new(0.4, 0.4, 0.3));
                        r.draw_mesh(
                            &self.meshes.parts[Kind::Peg.index()][0],
                            bolt,
                            [0.55, 0.60, 0.68],
                            0.8,
                            0.0,
                        );
                    }
                    match kind {
                        Kind::Fan => {
                            let spin = if building { t * 2.0 } else { t * 26.0 };
                            let blades = model
                                * Mat4::from_translation(Vec3::new(0.2, 0.0, DEPTH * 0.5))
                                * Mat4::from_rotation_x(spin);
                            r.draw_mesh(&self.meshes.fan_blades, blades, WHITE, 0.5, 0.0);
                        }
                        Kind::JackBox => {
                            let age = actor.part.map_or(10.0, |p| m.jack_age[p]);
                            if age < 0.45 {
                                let k = (age / 0.08).min(1.0) * (1.0 - ((age - 0.3) / 0.15).clamp(0.0, 1.0));
                                let head = model
                                    * Mat4::from_translation(Vec3::new(0.0, 0.3, 0.0))
                                    * Mat4::from_scale(Vec3::new(1.0, k.max(0.05), 1.0));
                                r.draw_mesh(&self.meshes.jack_head, head, WHITE, 0.4, 0.1);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        // Fan streams, drawn last so they blend over everything.
        for actor in &m.actors {
            if actor.role == Role::Part(Kind::Fan) {
                let body = &m.world.bodies[actor.body];
                let alpha = if building { 0.10 } else { 0.10 + 0.05 * (t * 17.0).sin() };
                r.draw_translucent(
                    &self.meshes.fan_stream,
                    pose(body.pos, body.rot.angle()),
                    [0.7, 0.9, 1.0],
                    0.9,
                    alpha,
                );
            }
        }
    }

    fn render(&mut self) {
        let vp = self.page.fit_canvas();
        self.update_view(&vp);

        let t = self.time;
        let building = self.phase == Phase::Build;
        let machine = self.run.as_ref().unwrap_or(&self.preview);
        let sack = Vec3::new(self.level.sack.0, self.level.sack.1 + 0.6, 1.6);
        let lead = machine
            .cargo_bodies
            .first()
            .map(|id| machine.world.bodies[*id].pos)
            .unwrap_or(Vec2::ZERO);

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
        env.point_pos[0] = sack;
        env.point_col[0] = [0.75, 0.50, 0.22];
        env.point_pos[1] = Vec3::new(lead.x, lead.y + 0.2, 1.4);
        env.point_col[1] = [0.5, 0.42, 0.3];
        env.point_pos[2] = Vec3::new(BOARD_W * 0.5, TRAY_Y + 0.4, 2.2);
        env.point_col[2] = [0.42, 0.40, 0.48];
        self.renderer.begin_frame_env(
            vp.width as i32,
            vp.height as i32,
            &env,
            self.view.cam.view_proj,
            self.cam_pos,
        );
        let r = &self.renderer;
        r.draw_mesh(&self.level_mesh, Mat4::IDENTITY, WHITE, 0.15, 0.0);

        // Bells still waiting to be rung.
        for (i, bell) in machine.bells.iter().enumerate() {
            if machine.rung[i] {
                continue;
            }
            let c = Vec3::new(bell.x, bell.y + 0.04 * (t * 2.4 + i as f32).sin(), DEPTH * 0.5);
            let m = Mat4::from_translation(c) * Mat4::from_rotation_z(0.22 * (t * 3.1 + i as f32 * 1.7).sin());
            r.draw_mesh(&self.meshes.bell, m, WHITE, 0.8, 0.35);
        }

        self.draw_machine(machine, building);

        // Tray: one of each part the level offers, then the GO button.
        for (slot, (kind, _)) in self.level.tray.iter().enumerate() {
            let c = self.tray.center(slot);
            let s = self.tray.icon_scale(*kind);
            let lift = if *kind == Kind::Seesaw { 0.25 * s } else { 0.0 };
            let m = Mat4::from_translation(Vec3::new(c.x, c.y + 0.12 + lift, 0.0)) * Mat4::from_scale(Vec3::splat(s));
            let tint = if self.stock_of(*kind) == 0 {
                [0.34, 0.36, 0.42]
            } else {
                WHITE
            };
            r.draw_mesh(&self.meshes.parts[kind.index()][0], m, tint, 0.3, 0.0);
            if *kind == Kind::Seesaw {
                r.draw_mesh(&self.meshes.seesaw_plank, m, tint, 0.3, 0.0);
            }
        }
        let go = self.tray.center(self.tray.slots - 1);
        let go_tint = match self.phase {
            Phase::Running => [0.95, 0.25, 0.25],
            _ if building && self.player_conflict() => [0.42, 0.46, 0.50],
            _ => [0.20, 0.82, 0.38],
        };
        let size = (self.tray.slot_w - 0.2).min(TRAY_H - 0.2);
        let press = 1.0 - 0.6 * self.button_press;
        let idle = if building { 1.0 + 0.03 * (t * 3.0).sin() } else { 1.0 };
        let gm = Mat4::from_translation(Vec3::new(go.x, go.y, -0.02))
            * Mat4::from_scale(Vec3::new(size * idle, size * idle, press));
        r.draw_mesh(&self.meshes.button, gm, go_tint, 0.6, 0.25);

        // Breadcrumbs from this run, or the last one.
        if let Some(trail) = &self.trail_mesh {
            r.draw_translucent(
                trail,
                Mat4::IDENTITY,
                [1.0, 0.72, 0.35],
                1.0,
                if building { 0.8 } else { 0.5 },
            );
        }
        if building {
            // Ghosts of one known solution.
            if self.peek {
                for part in self.level.solution {
                    let m = pose(part.pos, part.angle());
                    let pulse = 0.28 + 0.12 * (t * 4.0).sin();
                    r.draw_translucent(
                        &self.meshes.parts[part.kind.index()][part.flip as usize],
                        m,
                        [0.6, 1.0, 0.8],
                        0.6,
                        pulse,
                    );
                    if part.kind == Kind::Seesaw {
                        let tilt = if part.flip {
                            machine::SEESAW_TILT
                        } else {
                            -machine::SEESAW_TILT
                        };
                        r.draw_translucent(
                            &self.meshes.seesaw_plank,
                            pose(part.pos, tilt),
                            [0.6, 1.0, 0.8],
                            0.6,
                            pulse,
                        );
                    }
                }
            }
            // Selection frame and its buttons.
            if let Some(part) = self.selected.and_then(|i| self.placed.get(i)) {
                let half = scene::part_half_extents(part.kind) + Vec2::splat(0.14);
                let pulse = 0.85 + 0.15 * (t * 5.0).sin();
                let m = pose(part.pos, part.angle())
                    * Mat4::from_translation(Vec3::Z * (DEPTH + 0.04))
                    * Mat4::from_scale(Vec3::new(half.x * 2.0, half.y * 2.0, 1.0));
                r.draw_mesh(&self.meshes.frame, m, tinted(GOLD, pulse), 0.0, 0.9);
                for (action, c) in self.action_buttons() {
                    let color = if action == Action::Remove {
                        [0.80, 0.22, 0.24]
                    } else {
                        [0.18, 0.42, 0.74]
                    };
                    let down = self.held.is_some_and(|h| h.1 == action);
                    let bm = Mat4::from_translation(Vec3::new(c.x, c.y, -0.02))
                        * Mat4::from_scale(Vec3::new(
                            BUTTON_RADIUS * 1.9,
                            BUTTON_RADIUS * 1.9,
                            if down { 0.4 } else { 1.0 },
                        ));
                    r.draw_mesh(&self.meshes.button, bm, color, 0.5, 0.25);
                }
            }
        }

        for p in &self.sparks {
            let frac = (p.ttl / p.max_ttl).clamp(0.0, 1.0);
            let s = p.scale * (0.3 + 0.7 * frac);
            let rot = Quat::from_euler(glam::EulerRot::YXZ, t * 7.0 + p.spin, t * 5.0 + p.spin, 0.0);
            let m = Mat4::from_scale_rotation_translation(Vec3::splat(s), rot, p.pos);
            r.draw_mesh(&self.meshes.spark, m, p.color, 0.1, 0.8);
        }
    }
}

thread_local! {
    static STATE: RefCell<Option<Rc<RefCell<AppState>>>> = const { RefCell::new(None) };
}

/// For automated play-testing: where a board position is on the page, in CSS pixels.
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn debug_client_pos(x: f32, y: f32) -> Vec<f32> {
    STATE.with(|s| {
        let s = s.borrow();
        let Some(state) = s.as_ref().and_then(|st| st.try_borrow().ok()) else {
            return Vec::new();
        };
        let rect = state.page.canvas.get_bounding_client_rect();
        state
            .view
            .cam
            .screen(Vec3::new(x, y, DEPTH * 0.5))
            .map_or(Vec::new(), |p| vec![p.x + rect.left() as f32, p.y + rect.top() as f32])
    })
}

/// For automated play-testing: a one-line summary of what is going on.
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn debug_state() -> String {
    STATE.with(|s| {
        let s = s.borrow();
        let Some(state) = s.as_ref().and_then(|st| st.try_borrow().ok()) else {
            return String::new();
        };
        let phase = match state.phase {
            Phase::Build => "build".to_string(),
            Phase::Running => "running".to_string(),
            Phase::Done { outcome } => format!("done:{outcome:?}"),
            Phase::Won { stars, .. } => format!("won:{stars}"),
        };
        let parts: Vec<String> = state
            .placed
            .iter()
            .map(|p| {
                format!(
                    "{} {} {} {}{}",
                    p.kind.name(),
                    p.pos.x,
                    p.pos.y,
                    p.rot,
                    if p.flip { " f" } else { "" }
                )
            })
            .collect();
        let tray: Vec<String> = state
            .level
            .tray
            .iter()
            .enumerate()
            .map(|(i, (k, _))| {
                let c = state.tray.center(i);
                format!("{}x{}@{},{}", k.name(), state.stock_of(*k), c.x, c.y)
            })
            .collect();
        let go = state.tray.center(state.tray.slots - 1);
        format!(
            "level={} phase={phase} selected={:?} conflict={} parts=[{}] tray=[{}] go={},{} time={:.2}",
            state.level_idx + 1,
            state.selected,
            state.player_conflict(),
            parts.join("; "),
            tray.join(" "),
            go.x,
            go.y,
            state.run.as_ref().map_or(0.0, |r| r.time)
        )
    })
}

pub fn run() -> Result<(), String> {
    let app = App::build(AppState::new)?;
    STATE.with(|s| *s.borrow_mut() = Some(app.state()));

    let pointer: [(&str, fn(&mut AppState, &PointerEvent)); 5] = [
        ("pointerdown", AppState::on_pointer_down),
        ("pointermove", AppState::on_pointer_move),
        ("pointerup", AppState::on_pointer_up),
        ("pointercancel", AppState::on_pointer_cancel),
        // If the browser takes the pointer away mid-drag, treat it as a cancel rather than
        // leaving a part stuck to a finger that is no longer there.
        ("lostpointercapture", AppState::on_pointer_cancel),
    ];
    for (name, f) in pointer {
        app.on_canvas(name, move |s, ev: PointerEvent| {
            ev.prevent_default();
            f(s, &ev);
        })?;
    }
    // A wheel listener on the canvas (not the window or body) is not passive by default, so it
    // can stop the page scrolling.
    app.on_canvas("wheel", |s, ev: WheelEvent| {
        ev.prevent_default();
        s.on_wheel(&ev);
    })?;
    app.no_context_menu()?;
    app.on_window("keydown", |s, ev: KeyboardEvent| s.on_key_down(&ev))?;

    app.on_click("btn-prev", AppState::prev_level)?;
    app.on_click("btn-hint", AppState::toggle_peek)?;
    app.on_click("btn-alley", AppState::next_level)?;
    app.on_click("btn-reset", AppState::clear_board)?;
    app.on_click("btn-mute", AppState::toggle_mute)?;
    app.on_click("hud-status", AppState::status_tapped)?;

    app.run(AppState::frame)
}
