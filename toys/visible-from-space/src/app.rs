use std::cell::RefCell;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

use engine::audio::SynthAudio;
use engine::gl::{GpuMesh, LightingEnv, Renderer};
use engine::sim::Rng;
use glam::{Mat4, Quat, Vec3, Vec4};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Document, HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Window};

use crate::flavour;
use crate::scene::{self, BULB_GROUPS};
use crate::sim::{
    AwayReport, BOSSES, BUFF_MULT, BuyAmount, Event, FAME_MULT, FLAG_SECS, GEN_COUNT, GENS, OFFLINE_CAP_SECS, Offer,
    RECRUIT_MULT, RIVAL_CROWD, Reward, SPACE_TIER, Sim, TAP_MULT, TIER_GLOW, TOURS_MULT, UpgradeKind, VisitorKind,
    WHISTLE_SECS, fmt_duration, fmt_num, fmt_power, grid_capacity, grid_name, kit_name, rival_glow, upgrades,
};

const SAVE_KEY: &str = "visible-from-space.save";
const SAVED_AT_KEY: &str = "visible-from-space.saved-at";
/// Width of the shop panel (with its margin) on wide screens, and the share of the screen the
/// shop sheet takes on narrow ones. Keep in step with the `.vfs-panel` rules in `site/style.css`.
const PANEL_PX: f32 = 356.0;
const SHEET_FRAC: f32 = 0.44;
const WIDE_PX: f32 = 820.0;
const WHITE: [f32; 3] = [1.0, 1.0, 1.0];
const GEN_ICONS: [&str; GEN_COUNT] = ["💡", "🦌", "⛄", "🎅", "🎵", "🚨", "🎄", "🔦", "🛸", "🛰️"];
const BOSS_ICONS: [&str; GEN_COUNT] = ["👩", "🧑‍🏫", "📋", "🍺", "🎤", "💼", "🚐", "🎖️", "💸", "🚀"];

/// A DOM node with a cache of what was last written to it, so the HUD only touches the page
/// when something actually changed.
struct Dom {
    el: Option<HtmlElement>,
    text: String,
    class: String,
    style: String,
    hidden: Option<bool>,
}

impl Dom {
    fn get(document: &Document, id: &str) -> Self {
        Self {
            el: document
                .get_element_by_id(id)
                .and_then(|e| e.dyn_into::<HtmlElement>().ok()),
            text: String::new(),
            class: String::new(),
            style: String::new(),
            hidden: None,
        }
    }

    fn text(&mut self, s: &str) {
        if self.text != s {
            self.text.clear();
            self.text.push_str(s);
            if let Some(el) = &self.el {
                el.set_text_content(Some(s));
            }
        }
    }

    fn html(&mut self, s: &str) {
        if self.text != s {
            self.text.clear();
            self.text.push_str(s);
            if let Some(el) = &self.el {
                el.set_inner_html(s);
            }
        }
    }

    fn class(&mut self, s: &str) {
        if self.class != s {
            self.class.clear();
            self.class.push_str(s);
            if let Some(el) = &self.el {
                el.set_class_name(s);
            }
        }
    }

    fn style(&mut self, s: &str) {
        if self.style != s {
            self.style.clear();
            self.style.push_str(s);
            if let Some(el) = &self.el {
                let _ = el.set_attribute("style", s);
            }
        }
    }

    fn show(&mut self, visible: bool) {
        if self.hidden != Some(!visible) {
            self.hidden = Some(!visible);
            if let Some(el) = &self.el {
                el.set_hidden(!visible);
            }
        }
    }
}

struct GenRow {
    root: Dom,
    rate: Dom,
    cost: Dom,
    count: Dom,
}

/// Whoever hires a crew for you: a smaller row tucked under the crew's own.
struct BossRow {
    root: Dom,
    name: Dom,
    sub: Dom,
    cost: Dom,
}

/// The next piece of kit for a crew: the same button, relabelled as the crew grows.
struct KitRow {
    root: Dom,
    name: Dom,
    sub: Dom,
    cost: Dom,
}

struct Hud {
    sub: Dom,
    buy_btn: Dom,
    reset_btn: Dom,
    mute_btn: Dom,
    crowd: Dom,
    crowd_label: Dom,
    tin: Dom,
    rate: Dom,
    seen: Dom,
    news: Dom,
    load: Dom,
    load_bar: Dom,
    grid_btn: Dom,
    grid_name: Dom,
    grid_sub: Dom,
    grid_cost: Dom,
    ups_head: Dom,
    ups_more: Dom,
    ups: Vec<Dom>,
    kits: Vec<KitRow>,
    gens: Vec<GenRow>,
    bosses: Vec<BossRow>,
    rival: Dom,
    rival_bar: Dom,
    rival_sub: Dom,
    stats: Dom,
    card: Dom,
    pops: Dom,
    lab_rival: Dom,
    lab_visitor: Dom,
}

struct DisplayGpu {
    bulbs: Vec<GpuMesh>,
    halo: GpuMesh,
    glow: GpuMesh,
    solid: GpuMesh,
    tree_height: f32,
}

struct Spark {
    pos: Vec3,
    vel: Vec3,
    color: [f32; 3],
    ttl: f32,
    max_ttl: f32,
}

struct Popup {
    x: f32,
    y: f32,
    text: String,
    class: &'static str,
    ttl: f32,
    max_ttl: f32,
}

/// How the camera frames the street around the shop panel.
struct Framing {
    aspect: f32,
    fov: f32,
    dist: f32,
    /// World X the camera centres on, and half the width of street it must show.
    cx: f32,
    half_w: f32,
    /// Where the centre of the uncovered part of the screen is, in clip space.
    shift_x: f32,
    shift_y: f32,
}

fn framing(css_w: f32, css_h: f32) -> Framing {
    let wide = css_w >= WIDE_PX;
    let (free_x, free_y) = if wide {
        ((css_w - PANEL_PX) / css_w, 1.0)
    } else {
        (1.0, 1.0 - SHEET_FRAC)
    };
    let aspect = css_w / css_h.max(1.0);
    // With room to spare, show the rival's house as well; otherwise just our own.
    let (cx, half_w, fov) = if aspect * free_x / free_y >= 1.25 {
        (-5.4, 15.4, 50.0_f32)
    } else {
        (0.0, 6.8, 62.0_f32)
    };
    let fov = fov.to_radians();
    let tan = (fov * 0.5).tan();
    let dist = (half_w / (tan * aspect * free_x))
        .max(10.5 / (tan * free_y))
        .clamp(12.0, 80.0);
    Framing {
        aspect,
        fov,
        dist,
        cx,
        half_w,
        shift_x: free_x - 1.0,
        shift_y: 1.0 - free_y,
    }
}

struct AppState {
    window: Window,
    canvas: HtmlCanvasElement,
    hud: Hud,
    renderer: Renderer,
    audio: SynthAudio,

    sim: Sim,
    buy_amount: BuyAmount,
    /// False in `?gift=` sessions, so a test run cannot overwrite a real save.
    saving: bool,

    world: GpuMesh,
    /// Which rung of the ladder the lights on the neighbour's house were built for.
    rival_shown: u32,
    windows: GpuMesh,
    stars: GpuMesh,
    moon: GpuMesh,
    rival_bulbs: GpuMesh,
    rival_halo: GpuMesh,
    display: DisplayGpu,
    display_shown: [u32; GEN_COUNT],
    display_timer: f32,
    drones: GpuMesh,
    crowd: GpuMesh,
    crowd_sig: usize,
    snowman: GpuMesh,
    beam: GpuMesh,
    cone: GpuMesh,
    mirror: GpuMesh,
    car: GpuMesh,
    van: GpuMesh,
    heli: GpuMesh,
    snow: [GpuMesh; 2],
    spark: GpuMesh,

    last_wall_ms: f64,
    t: f32,
    save_timer: f32,
    panel_timer: f32,
    news: String,
    news_left: f32,
    flick_pulse: f32,
    shake: f32,
    flash: f32,
    /// Seconds for which the neighbour's house stays dark after being outshone.
    rival_dark: f32,
    card_open: bool,
    wipe_armed: f32,
    sparks: Vec<Spark>,
    popups: Vec<Popup>,
    fx_rng: Rng,
    view_proj: Mat4,
    frame: Framing,
}

const HUD_HTML: &str = r#"
<div class="vfs-big"><span id="vfs-crowd">0</span><small id="vfs-crowd-label">onlookers</small></div>
<div id="vfs-tin" class="vfs-tin"></div>
<div id="vfs-rate" class="vfs-rate"></div>
<div id="vfs-seen" class="vfs-seen"></div>
<div id="vfs-news" class="vfs-news"></div>
"#;

fn panel_html() -> String {
    let mut h = String::new();
    h.push_str(
        r#"<section class="vfs-sec"><div class="vfs-line"><b>⚡ Power</b><span id="vfs-load"></span></div>
<div class="vfs-bar"><i id="vfs-loadbar"></i></div>
<button id="vfs-buy-grid" class="vfs-row" type="button"><i class="vfs-ico">🔌</i><span class="vfs-main"><b id="vfs-grid-name"></b><small id="vfs-grid-sub"></small></span><span class="vfs-side"><em id="vfs-grid-cost"></em><kbd>P</kbd></span></button></section>"#,
    );
    let mut crews = String::new();
    std::mem::swap(&mut h, &mut crews);
    h.push_str(r#"<section class="vfs-sec"><div id="vfs-ups-head" class="vfs-line"><b>🔧 Kit and publicity</b><span id="vfs-ups-more"></span></div>"#);
    for (i, def) in GENS.iter().enumerate() {
        h.push_str(&format!(
            r#"<button id="vfs-kit-{i}" class="vfs-row vfs-up" type="button" hidden><i class="vfs-ico">{}</i><span class="vfs-main"><b id="vfs-kit-name-{i}"></b><small><u>{} work twice as fast.</u> <span id="vfs-kit-sub-{i}"></span></small></span><span class="vfs-side"><em id="vfs-kit-cost-{i}"></em></span></button>"#,
            GEN_ICONS[i],
            capitalise(def.makers),
        ));
    }
    for (i, def) in upgrades().iter().enumerate() {
        let effect = match def.kind {
            UpgradeKind::Tap => match WHISTLE_SECS[(i + 1).min(WHISTLE_SECS.len() - 1)] {
                w if w > 0.0 => format!(
                    "At each tap, every crew hangs {:.0}% of a second's work on the spot",
                    w * 100.0
                ),
                _ => format!("Each tap hangs a whole string: {TAP_MULT} bulbs"),
            },
            UpgradeKind::Fame { .. } => format!("Crowd ×{FAME_MULT}"),
            UpgradeKind::AutoPower => "Power is upgraded for you whenever lights hang dark".to_string(),
            UpgradeKind::Recruit => format!("Every organiser hires ×{RECRUIT_MULT} as fast"),
            UpgradeKind::Steward => {
                format!("Coaches and news vans are flagged down for you, {FLAG_SECS:.0}s after they turn in")
            }
            UpgradeKind::Tours => format!("Coaches and news vans come ×{TOURS_MULT} as often"),
        };
        h.push_str(&format!(
            r#"<button id="vfs-up-{i}" class="vfs-row vfs-up" type="button" hidden><i class="vfs-ico">{}</i><span class="vfs-main"><b>{}</b><small><u>{effect}.</u> {}</small></span><span class="vfs-side"><em>🪙 {}</em></span></button>"#,
            match def.kind {
                UpgradeKind::Tap => "👆",
                UpgradeKind::Fame { .. } => "📰",
                UpgradeKind::AutoPower => "🚐",
                UpgradeKind::Recruit => "👵",
                UpgradeKind::Steward => "🦺",
                UpgradeKind::Tours => "🚌",
            },
            def.name,
            def.blurb,
            fmt_num(def.cost),
        ));
    }
    h.push_str("</section>");
    // The crews sit straight under the power, where they never move; what is on offer comes
    // and goes below them.
    std::mem::swap(&mut h, &mut crews);
    let offers = crews;
    h.push_str(
        r#"<section class="vfs-sec"><div class="vfs-line"><b>👷 Crews</b><span>they keep going for ever</span></div>"#,
    );
    for (i, def) in GENS.iter().enumerate() {
        h.push_str(&format!(
            r#"<button id="vfs-gen-{i}" class="vfs-row" type="button" title="{} {} glow each."><i class="vfs-ico">{}</i><span class="vfs-main"><b>{}</b><small id="vfs-gen-rate-{i}"></small></span><span class="vfs-side"><em id="vfs-gen-cost-{i}"></em><strong id="vfs-gen-n-{i}">0</strong></span><kbd>{}</kbd></button>"#,
            def.blurb,
            fmt_num(def.glow),
            GEN_ICONS[i],
            def.name,
            (i + 1) % 10,
        ));
        h.push_str(&format!(
            r#"<button id="vfs-boss-{i}" class="vfs-row vfs-boss" type="button" title="{}" hidden><i class="vfs-ico">{}</i><span class="vfs-main"><b id="vfs-boss-name-{i}"></b><small id="vfs-boss-sub-{i}"></small></span><span class="vfs-side"><em id="vfs-boss-cost-{i}"></em></span></button>"#,
            BOSSES[i].blurb.replace('"', "&quot;"),
            BOSS_ICONS[i],
        ));
    }
    h.push_str("</section>");
    h.push_str(&offers);
    h.push_str(
        r#"<section class="vfs-sec"><div class="vfs-line"><b>🏆 To outshine</b><span id="vfs-rival"></span></div>
<div class="vfs-bar vfs-bar-rival"><i id="vfs-rivalbar"></i></div>
<p id="vfs-rival-sub" class="vfs-stats"></p>
<p id="vfs-stats" class="vfs-stats"></p></section>"#,
    );
    h
}

fn capitalise(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Add the toy's own HUD to the shared page shell.
fn build_dom(document: &Document) {
    let Some(body) = document.body() else {
        return;
    };
    body.set_class_name("toy-page toy-minimal-hud toy-vfs");
    let add = |id: &str, class: &str, html: &str| {
        if document.get_element_by_id(id).is_some() {
            return;
        }
        if let Ok(el) = document.create_element("div") {
            el.set_id(id);
            el.set_class_name(class);
            el.set_inner_html(html);
            let _ = body.append_child(&el);
        }
    };
    add("vfs-top", "vfs-top", HUD_HTML);
    add("vfs-pops", "vfs-pops", "");
    add("vfs-lab-rival", "vfs-label", "");
    add("vfs-lab-visitor", "vfs-label vfs-label-tap", "");
    add("vfs-panel", "vfs-panel", &panel_html());
    add("vfs-card", "vfs-card", "");
}

fn upload_display(renderer: &Renderer, shown: &[u32; GEN_COUNT]) -> Result<DisplayGpu, String> {
    let d = scene::build_display(shown);
    let mut bulbs = Vec::with_capacity(BULB_GROUPS);
    for mesh in &d.bulbs {
        bulbs.push(renderer.upload_mesh(mesh)?);
    }
    Ok(DisplayGpu {
        bulbs,
        halo: renderer.upload_mesh(&d.halo)?,
        glow: renderer.upload_mesh(&d.glow)?,
        solid: renderer.upload_mesh(&d.solid)?,
        tree_height: d.tree_height,
    })
}

/// How many onlookers a display of this visibility draws.
fn crowd_for(tier: usize) -> usize {
    [2, 5, 9, 14, 20, 30, 40][tier.min(6)]
}

/// How fast lights of a kind go up: "one every 6.0s", "3.2 a second", "965M a second".
fn fmt_pace(per_sec: f64) -> String {
    if per_sec >= 1.0 {
        format!("{} a second", fmt_num(per_sec))
    } else if per_sec > 0.1 {
        format!("one every {:.1}s", 1.0 / per_sec)
    } else {
        format!("one every {}", fmt_duration((1.0 / per_sec).round()))
    }
}

/// "1.4×", "12×", "5.98Qi×": how many times brighter a rival is.
fn fmt_times(x: f64) -> String {
    if x < 9.95 {
        format!("{x:.1}×")
    } else {
        format!("{}×", fmt_num(x.round()))
    }
}

fn mul(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// A model matrix that stretches a unit +Y beam from `from` along `dir`.
fn beam_model(from: Vec3, dir: Vec3, length: f32, radius: f32) -> Mat4 {
    Mat4::from_scale_rotation_translation(
        Vec3::new(radius, length, radius),
        Quat::from_rotation_arc(Vec3::Y, dir.normalize_or(Vec3::Y)),
        from,
    )
}

impl AppState {
    fn new(window: Window, canvas: HtmlCanvasElement) -> Result<Self, String> {
        let document = window.document().ok_or_else(|| "window has no document".to_string())?;
        build_dom(&document);
        let dom = |id: &str| Dom::get(&document, id);

        let now = js_sys::Date::now();
        let seed = (now as u64) | 1;
        let url = document.url().unwrap_or_default();
        let gift = url
            .split_once("gift=")
            .and_then(|(_, rest)| rest.split('&').next()?.parse::<f64>().ok())
            .filter(|g| g.is_finite() && *g > 0.0);

        let storage = window.local_storage().ok().flatten();
        let saved_text = storage.as_ref().and_then(|s| s.get_item(SAVE_KEY).ok().flatten());
        let rewired = saved_text.as_ref().is_some_and(|t| t.starts_with("VFS1"));
        let saved = saved_text.and_then(|text| Sim::load(&text, seed));
        let fresh = saved.is_none();
        let mut sim = saved.unwrap_or_else(|| Sim::new(seed));
        let away = storage
            .as_ref()
            .and_then(|s| s.get_item(SAVED_AT_KEY).ok().flatten())
            .and_then(|t| t.parse::<f64>().ok())
            .map(|at| ((now - at) / 1000.0).max(0.0))
            .unwrap_or(0.0);
        let report = (!fresh && away >= 60.0).then(|| sim.credit_offline(away));
        if let Some(g) = gift {
            sim.coins += g;
            sim.lifetime_coins += g;
        }

        let hud = Hud {
            sub: dom("hud-pins"),
            buy_btn: dom("btn-alley"),
            reset_btn: dom("btn-reset"),
            mute_btn: dom("btn-mute"),
            crowd: dom("vfs-crowd"),
            crowd_label: dom("vfs-crowd-label"),
            tin: dom("vfs-tin"),
            rate: dom("vfs-rate"),
            seen: dom("vfs-seen"),
            news: dom("vfs-news"),
            load: dom("vfs-load"),
            load_bar: dom("vfs-loadbar"),
            grid_btn: dom("vfs-buy-grid"),
            grid_name: dom("vfs-grid-name"),
            grid_sub: dom("vfs-grid-sub"),
            grid_cost: dom("vfs-grid-cost"),
            ups_head: dom("vfs-ups-head"),
            ups_more: dom("vfs-ups-more"),
            ups: (0..upgrades().len()).map(|i| dom(&format!("vfs-up-{i}"))).collect(),
            kits: (0..GEN_COUNT)
                .map(|i| KitRow {
                    root: dom(&format!("vfs-kit-{i}")),
                    name: dom(&format!("vfs-kit-name-{i}")),
                    sub: dom(&format!("vfs-kit-sub-{i}")),
                    cost: dom(&format!("vfs-kit-cost-{i}")),
                })
                .collect(),
            gens: (0..GEN_COUNT)
                .map(|i| GenRow {
                    root: dom(&format!("vfs-gen-{i}")),
                    rate: dom(&format!("vfs-gen-rate-{i}")),
                    cost: dom(&format!("vfs-gen-cost-{i}")),
                    count: dom(&format!("vfs-gen-n-{i}")),
                })
                .collect(),
            bosses: (0..GEN_COUNT)
                .map(|i| BossRow {
                    root: dom(&format!("vfs-boss-{i}")),
                    name: dom(&format!("vfs-boss-name-{i}")),
                    sub: dom(&format!("vfs-boss-sub-{i}")),
                    cost: dom(&format!("vfs-boss-cost-{i}")),
                })
                .collect(),
            rival: dom("vfs-rival"),
            rival_bar: dom("vfs-rivalbar"),
            rival_sub: dom("vfs-rival-sub"),
            stats: dom("vfs-stats"),
            card: dom("vfs-card"),
            pops: dom("vfs-pops"),
            lab_rival: dom("vfs-lab-rival"),
            lab_visitor: dom("vfs-lab-visitor"),
        };

        let renderer = Renderer::from_canvas(&canvas)?;
        let up = |mesh: &engine::mesh::MeshData| renderer.upload_mesh(mesh);
        let (stars, moon) = scene::build_sky();
        let rival_shown = sim.rivals_beaten.min(flavour::NEIGHBOUR_RIVALS - 1);
        let (rival_bulbs, rival_halo) = scene::build_rival_lights(rival_shown);
        let crowd_sig = crowd_for(sim.tier());
        let shown = sim.shown();

        let mut state = Self {
            world: up(&scene::build_world())?,
            rival_shown,
            windows: up(&scene::build_windows())?,
            stars: up(&stars)?,
            moon: up(&moon)?,
            rival_bulbs: up(&rival_bulbs)?,
            rival_halo: up(&rival_halo)?,
            display: upload_display(&renderer, &shown)?,
            display_shown: shown,
            display_timer: 0.0,
            drones: up(&scene::build_drones(shown[8]))?,
            crowd: up(&scene::build_crowd(crowd_sig))?,
            crowd_sig,
            snowman: up(&scene::build_snowman())?,
            beam: up(&scene::build_beam(1.0, WHITE))?,
            cone: up(&scene::build_beam(6.0, WHITE))?,
            mirror: up(&scene::build_mirror())?,
            car: up(&scene::build_car(false, [0.25, 0.5, 0.8]))?,
            van: up(&scene::build_car(true, [0.92, 0.93, 0.96]))?,
            heli: up(&scene::build_heli())?,
            snow: [up(&scene::build_snow(2026_1))?, up(&scene::build_snow(2026_2))?],
            spark: up(&scene::build_spark())?,
            window,
            canvas,
            hud,
            renderer,
            audio: SynthAudio::new(),
            sim,
            buy_amount: BuyAmount::One,
            saving: gift.is_none(),
            last_wall_ms: now,
            t: 0.0,
            save_timer: 0.0,
            panel_timer: 1.0,
            news: String::new(),
            news_left: 0.0,
            flick_pulse: 0.0,
            shake: 0.0,
            flash: 0.0,
            rival_dark: 0.0,
            card_open: false,
            wipe_armed: 0.0,
            sparks: Vec::new(),
            popups: Vec::new(),
            fx_rng: Rng::new(seed ^ 0x5EED),
            view_proj: Mat4::IDENTITY,
            frame: framing(1280.0, 720.0),
        };
        state.hud.reset_btn.text("Wipe save");
        state.hud.buy_btn.text("Buy ×1");
        if let Some(el) = &state.hud.buy_btn.el {
            let _ = el.set_attribute("title", "How many each press hires or buys (B)");
        }
        state.sim.take_events();
        state.hud.card.show(false);
        if fresh {
            state.open_card(&format!(
                "<h3>Visible From Space</h3><p>{} next door has put up a bigger display than yours. This cannot stand.</p>\
                 <p><b>Tap the house</b> to hang a bulb. <b>Hire crews</b> and they hang lights for ever; \
                 before long you can hire someone to do the hiring. \
                 The glow draws a <b>crowd</b>; the crowd fills the <b>tin</b>; the tin pays for everything.</p>\
                 <p>Lights need <b>power</b>: any more than the supply can run hang dark until you upgrade it.</p>\
                 <p class=\"vfs-dim\">Your crews keep working while you are away.</p><small>tap to begin</small>",
                flavour::rival_name(0)
            ));
        } else if rewired {
            state.open_card(
                "<h3>The house has been rewired</h3><p>Glow is no longer something you bank: it is simply how bright \
                 the house is. Your old lights have become the <b>crews</b> that hang them, and they have made a \
                 start. The crowd's <b>tin</b> pays for everything now.</p><p>Nobody moves street any more. Gary \
                 is still next door.</p><small>tap to carry on</small>",
            );
        } else if let Some(report) = report.filter(|r| r.glow_hung > 0.0 || r.coins > 0.0) {
            let capped = if away > OFFLINE_CAP_SECS {
                format!(" (the crews clocked off after {})", fmt_duration(OFFLINE_CAP_SECS))
            } else {
                String::new()
            };
            let card = format!(
                "<h3>The crews kept at it</h3><p>You were away for {}{capped}.</p>{}<small>tap to carry on</small>",
                fmt_duration(away),
                state.away_lines(&report)
            );
            state.open_card(&card);
        }
        Ok(state)
    }

    // ---- Cards, news and saving ------------------------------------------------------------------

    fn open_card(&mut self, html: &str) {
        self.hud.card.html(html);
        self.hud.card.show(true);
        self.card_open = true;
    }

    fn close_card(&mut self) {
        self.hud.card.show(false);
        self.card_open = false;
    }

    fn announce(&mut self, text: impl Into<String>) {
        self.news = text.into();
        self.news_left = 6.0;
    }

    fn save(&self) {
        if !self.saving {
            return;
        }
        if let Ok(Some(storage)) = self.window.local_storage() {
            let _ = storage.set_item(SAVE_KEY, &self.sim.save());
            let _ = storage.set_item(SAVED_AT_KEY, &js_sys::Date::now().to_string());
        }
    }

    fn wipe(&mut self) {
        if self.wipe_armed <= 0.0 {
            self.wipe_armed = 3.0;
            self.hud.reset_btn.text("Really wipe?");
            return;
        }
        self.wipe_armed = 0.0;
        self.hud.reset_btn.text("Wipe save");
        self.sim = Sim::new(js_sys::Date::now() as u64 | 1);
        self.rival_dark = 0.0;
        self.sparks.clear();
        self.popups.clear();
        self.save();
        self.announce("Save wiped. A box of lights, a ladder, and a grudge.");
    }

    /// What the crews, the tin and the neighbours did while nobody was looking.
    fn away_lines(&self, r: &AwayReport) -> String {
        let mut html = format!(
            "<p>They hung <b>{} glow</b> of new lights, and the tin took <b>🪙 {}</b>.</p>",
            fmt_num(r.glow_hung),
            fmt_num(r.coins)
        );
        if r.recruits >= 1.0 {
            html.push_str(&format!(
                "<p>Your organisers signed up <b>{}</b> more crew.</p>",
                fmt_num(r.recruits.floor())
            ));
        }
        if r.rivals > 0 {
            html.push_str(&format!(
                "<p>You outshone <b>{}</b> while you were out.</p>",
                flavour::rival_name(self.sim.rivals_beaten - 1)
            ));
        }
        if r.grid_levels > 0 {
            html.push_str(&format!(
                "<p>The electricity board came round {} time{}.</p>",
                r.grid_levels,
                if r.grid_levels == 1 { "" } else { "s" }
            ));
        }
        let dark = self.sim.glow_hung() - self.sim.glow();
        if dark > 0.0 {
            html.push_str(&format!(
                "<p><b>{} glow is hanging dark</b>: the supply is full. Upgrade the power to switch it on.</p>",
                fmt_num(dark)
            ));
        }
        html
    }

    fn toggle_mute(&mut self) {
        let muted = self.audio.toggle_mute();
        self.hud.mute_btn.text(if muted { "SFX: OFF" } else { "SFX: ON" });
    }

    fn cycle_amount(&mut self) {
        self.buy_amount = self.buy_amount.next();
        self.hud.buy_btn.text(&format!("Buy {}", self.buy_amount.label()));
        self.panel_timer = 1.0;
    }

    // ---- Buying ----------------------------------------------------------------------------------

    fn deny(&mut self) {
        self.audio.play_note(3, 150.0, 110.0, 0.0, 0.08, 0.04);
    }

    fn buy_gen(&mut self, index: usize) {
        self.audio.unlock();
        if self.sim.buy_gen(index, self.buy_amount) == 0 {
            self.deny();
            self.power_first_notice();
        }
        self.panel_timer = 1.0;
    }

    fn buy_boss(&mut self, index: usize) {
        self.audio.unlock();
        if !self.sim.buy_boss(index) {
            self.deny();
            self.power_first_notice();
        }
        self.panel_timer = 1.0;
    }

    fn buy_grid(&mut self) {
        self.audio.unlock();
        if self.sim.buy_grid() == 0 {
            self.deny();
        }
        self.panel_timer = 1.0;
    }

    fn buy_offer(&mut self, offer: Offer) {
        self.audio.unlock();
        if !self.sim.buy_offer(offer) {
            self.deny();
            if matches!(offer, Offer::Kit(_)) {
                self.power_first_notice();
            }
        }
        self.panel_timer = 1.0;
    }

    fn power_first_notice(&mut self) {
        if self.sim.power_first() {
            self.announce("Power first: the tin is being kept for the electricity board until every light is lit.");
        }
    }

    fn buy_cheapest_offer(&mut self) {
        match self.sim.offers().first() {
            Some(&offer) => self.buy_offer(offer),
            None => self.deny(),
        }
    }

    // ---- Tapping the street --------------------------------------------------------------------------

    fn project(&self, p: Vec3) -> Option<(f32, f32)> {
        let clip = self.view_proj * Vec4::new(p.x, p.y, p.z, 1.0);
        if clip.w <= 0.1 {
            return None;
        }
        let vw = self.canvas.client_width().max(1) as f32;
        let vh = self.canvas.client_height().max(1) as f32;
        Some((
            (clip.x / clip.w * 0.5 + 0.5) * vw,
            (1.0 - (clip.y / clip.w * 0.5 + 0.5)) * vh,
        ))
    }

    /// Where the passing visitor is: it crosses whatever stretch of road the camera shows.
    fn visitor_pos(&self) -> Option<Vec3> {
        let v = self.sim.visitor?;
        let reach = self.frame.half_w + 4.0;
        let x = self.frame.cx + reach - 2.0 * reach * v.progress() as f32;
        Some(Vec3::new(x, 0.0, scene::ROAD_Z - 1.2))
    }

    fn tap(&mut self, x: f32, y: f32) {
        self.audio.unlock();
        if self.card_open {
            self.close_card();
            return;
        }
        if let Some((vx, vy)) = self.visitor_pos().and_then(|p| self.project(p + Vec3::Y)) {
            let reach = 0.11 * (self.canvas.client_width().max(self.canvas.client_height()) as f32);
            if (vx - x).hypot(vy - y) < reach.max(64.0) {
                self.collect_visitor(x, y);
                return;
            }
        }
        let glow = self.sim.tap();
        self.flick_pulse = 1.0;
        self.audio
            .play_note(3, 1500.0 + self.fx_rng.range_f32(-80.0, 80.0), 700.0, 0.0, 0.035, 0.035);
        if !self.sim.in_the_dark() {
            self.popup(x, y, format!("+{} 💡", fmt_num(glow)), "vfs-pop");
        } else if self.popups.is_empty() {
            self.popup(x, y, "hung dark: needs power".to_string(), "vfs-pop");
        }
    }

    fn collect_visitor(&mut self, x: f32, y: f32) {
        let pos = self.visitor_pos().unwrap_or(Vec3::ZERO);
        if let Some(reward) = self.sim.collect_visitor() {
            self.visitor_reward(reward, x, y, pos, false);
        }
    }

    /// The fanfare for a visitor stopped, by you or (`flagged`) by your niece at the kerb.
    fn visitor_reward(&mut self, reward: Reward, x: f32, y: f32, pos: Vec3, flagged: bool) {
        match reward {
            Reward::Coins(c) => {
                self.popup(x, y, format!("HONK! +🪙 {}", fmt_num(c)), "vfs-pop vfs-pop-big");
                self.announce(if flagged {
                    "Your niece flags down a coach. The party empties its pockets into the tin."
                } else {
                    "A coach party empties its pockets into the tin."
                });
                for (i, f) in [392.0_f32, 523.0, 659.0].into_iter().enumerate() {
                    self.audio.play_note(1, f, f, i as f64 * 0.07, 0.16, 0.09);
                }
            }
            Reward::Buff => {
                self.popup(x, y, format!("LIVE AT SIX! crowd ×{BUFF_MULT}"), "vfs-pop vfs-pop-big");
                self.announce(format!(
                    "{} The crowd is ×{BUFF_MULT} while the cameras roll.",
                    if flagged {
                        "Your niece waves in the news van."
                    } else {
                        "You are on the evening news."
                    }
                ));
                for (i, f) in [523.0_f32, 659.0, 784.0, 1047.0].into_iter().enumerate() {
                    self.audio.play_note(0, f, f, i as f64 * 0.09, 0.25, 0.09);
                }
            }
        }
        self.burst(pos + Vec3::Y * 1.2, 16, 4.0, [1.0, 0.85, 0.3]);
    }

    fn popup(&mut self, x: f32, y: f32, text: String, class: &'static str) {
        if self.popups.len() >= 14 {
            self.popups.remove(0);
        }
        let ttl = if class.contains("big") { 1.6 } else { 0.8 };
        self.popups.push(Popup {
            x,
            y,
            text,
            class,
            ttl,
            max_ttl: ttl,
        });
    }

    fn burst(&mut self, origin: Vec3, count: usize, speed: f32, color: [f32; 3]) {
        for _ in 0..count {
            if self.sparks.len() >= 160 {
                self.sparks.remove(0);
            }
            let a = self.fx_rng.range_f32(0.0, TAU);
            let up = self.fx_rng.range_f32(0.2, 1.0);
            let s = self.fx_rng.range_f32(0.4, 1.0) * speed;
            let ttl = self.fx_rng.range_f32(0.5, 1.3);
            self.sparks.push(Spark {
                pos: origin,
                vel: Vec3::new(a.cos() * s, up * s * 1.3, a.sin() * s),
                color,
                ttl,
                max_ttl: ttl,
            });
        }
    }

    fn on_key(&mut self, ev: &KeyboardEvent) {
        if ev.repeat() || ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        let key = ev.key();
        // A card is up: nothing is bought behind it.
        if self.card_open && !matches!(key.as_str(), " " | "Enter" | "m" | "M") {
            return;
        }
        match key.as_str() {
            " " | "Enter" => {
                ev.prevent_default();
                let (x, y) = self.project(Vec3::new(0.0, 4.5, 3.0)).unwrap_or((200.0, 200.0));
                self.tap(x, y);
            }
            "b" | "B" => self.cycle_amount(),
            "p" | "P" => self.buy_grid(),
            "u" | "U" => self.buy_cheapest_offer(),
            "m" | "M" => self.toggle_mute(),
            k if k.len() == 1 && k.as_bytes()[0].is_ascii_digit() => {
                let digit = (k.as_bytes()[0] - b'0') as usize;
                self.buy_gen((digit + 9) % 10);
            }
            _ => {}
        }
    }

    // ---- The frame ---------------------------------------------------------------------------------

    fn handle_events(&mut self) {
        for event in self.sim.take_events() {
            match event {
                Event::Hired { index, count } => {
                    let f = 440.0 * 2f32.powf(index as f32 / 6.0);
                    self.audio.play_note(1, f, f * 1.5, 0.0, 0.1, 0.08);
                    let origin = match index {
                        6 => scene::MEGA_TREE + Vec3::Y * 9.0,
                        8 => scene::DRONES_CENTRE,
                        _ => Vec3::new(self.fx_rng.range_f32(-4.0, 4.0), 3.0, 4.0),
                    };
                    self.burst(origin, 6, 2.5, [1.0, 0.9, 0.5]);
                    let def = &GENS[index];
                    let load = count as f64 * self.sim.vanload(index);
                    self.announce(format!(
                        "{} on site, with {} {} in the van.",
                        capitalise(if count == 1 { def.maker } else { def.makers }),
                        fmt_num(load.floor()),
                        def.name
                    ));
                }
                Event::Kitted { index, level } => {
                    self.audio.play_note(0, 660.0, 660.0, 0.0, 0.12, 0.09);
                    self.audio.play_note(0, 990.0, 990.0, 0.1, 0.2, 0.09);
                    self.announce(format!(
                        "{}: the {} now work twice as fast.",
                        kit_name(index, level - 1).0,
                        GENS[index].makers
                    ));
                }
                Event::Organised { index } => {
                    self.audio.play_note(0, 523.0, 523.0, 0.0, 0.1, 0.08);
                    self.audio.play_note(0, 784.0, 784.0, 0.09, 0.18, 0.08);
                    let n = self.sim.bosses[index];
                    let boss = &BOSSES[index];
                    self.announce(format!(
                        "{} on the payroll, hiring {} so that you need not.",
                        if n == 1 {
                            capitalise(boss.name)
                        } else {
                            format!("{n} {}", boss.names)
                        },
                        GENS[index].makers
                    ));
                }
                Event::Flagged(reward) => {
                    // The visitor has already pulled over, about where the niece stands.
                    let pos = Vec3::new(self.frame.cx, 0.0, scene::ROAD_Z - 1.2);
                    if let Some((x, y)) = self.project(pos + Vec3::Y * 2.0) {
                        self.visitor_reward(reward, x, y, pos, true);
                    }
                }
                Event::Upgraded(index) => {
                    self.audio.play_note(0, 660.0, 660.0, 0.0, 0.12, 0.09);
                    self.audio.play_note(0, 990.0, 990.0, 0.1, 0.2, 0.09);
                    self.announce(format!("{}. {}", upgrades()[index].name, upgrades()[index].blurb));
                }
                Event::GridUpgraded { level, auto } => {
                    self.audio.play_note(2, 80.0, 160.0, 0.0, 0.3, 0.09);
                    self.audio.play_noise(2400.0, 3.0, 0.05, 0.2, 0.08);
                    self.announce(format!(
                        "{}: {} ({}).",
                        if auto {
                            "The electricity board sent the van"
                        } else {
                            "Power upgraded"
                        },
                        grid_name(level),
                        fmt_power(grid_capacity(level))
                    ));
                    self.burst(scene::POLE + Vec3::Y * scene::POLE_TOP, 10, 3.0, [0.6, 0.85, 1.0]);
                    // Everything that was hanging dark comes on at once.
                    self.flick_pulse = 1.0;
                    self.flash = 0.5;
                    self.shake = 0.12;
                    if let Some((x, y)) = self.project(Vec3::new(0.0, 6.0, 3.0)).filter(|_| !self.card_open) {
                        let text = if self.sim.in_the_dark() {
                            format!("⚡ {:.0}% LIT", (self.sim.lit_fraction() * 100.0).floor())
                        } else {
                            "⚡ EVERYTHING LIT".to_string()
                        };
                        self.popup(x, y, text, "vfs-pop vfs-pop-big");
                    }
                }
                Event::TierUp(tier) => {
                    for (i, f) in [523.0_f32, 659.0, 784.0, 1047.0, 1319.0].into_iter().enumerate() {
                        self.audio.play_note(1, f, f, i as f64 * 0.08, 0.22, 0.08);
                    }
                    self.announce(if tier == SPACE_TIER {
                        "★ YOUR HOUSE IS NOW VISIBLE FROM SPACE ★".to_string()
                    } else {
                        format!("Your house is now visible from {}!", flavour::VISIBLE_FROM[tier])
                    });
                }
                Event::RivalBeaten(index) => {
                    self.announce(format!(
                        "Outshone: {}. {} Crowd ×{RIVAL_CROWD}.",
                        flavour::rival_name(index),
                        flavour::rival_defeat(index)
                    ));
                    self.audio.play_note(2, 300.0, 90.0, 0.0, 0.5, 0.07);
                    for (i, f) in [392.0_f32, 523.0, 784.0].into_iter().enumerate() {
                        self.audio.play_note(1, f, f, 0.5 + i as f64 * 0.1, 0.3, 0.09);
                    }
                    if index < flavour::NEIGHBOUR_RIVALS {
                        self.rival_dark = 5.0;
                    }
                    let vw = self.canvas.client_width() as f32 - if self.frame.shift_x < 0.0 { PANEL_PX } else { 0.0 };
                    let vh = self.canvas.client_height() as f32 * (1.0 - self.frame.shift_y);
                    self.popup(
                        vw * 0.5,
                        vh * 0.55,
                        format!("OUTSHONE: {}", flavour::rival_name(index)),
                        "vfs-pop vfs-pop-big",
                    );
                    self.burst(Vec3::new(0.0, 7.5, 2.0), 40, 7.0, [1.0, 0.85, 0.3]);
                }
                Event::DarkStart => {
                    self.audio.play_note(2, 140.0, 60.0, 0.0, 0.45, 0.09);
                    self.announce(flavour::DARK_HEADLINES[0]);
                }
                Event::DarkEnd | Event::BuffEnded => {}
                Event::VisitorArrived(kind) => {
                    let (a, b) = if kind == VisitorKind::NewsVan {
                        (587.0, 440.0)
                    } else {
                        (392.0, 311.0)
                    };
                    self.audio.play_note(3, a, a, 0.0, 0.12, 0.04);
                    self.audio.play_note(3, b, b, 0.16, 0.18, 0.04);
                }
            }
        }
    }

    fn sync_meshes(&mut self, dt: f32) -> Result<(), String> {
        // The neighbour's house is relit, brighter, once he is back from the shops.
        let rival = self.sim.rivals_beaten.min(flavour::NEIGHBOUR_RIVALS - 1);
        if rival != self.rival_shown && self.rival_dark < 0.5 {
            self.rival_shown = rival;
            let (bulbs, halo) = scene::build_rival_lights(rival);
            let bulbs = self.renderer.upload_mesh(&bulbs)?;
            self.renderer
                .delete_mesh(std::mem::replace(&mut self.rival_bulbs, bulbs));
            let halo = self.renderer.upload_mesh(&halo)?;
            self.renderer.delete_mesh(std::mem::replace(&mut self.rival_halo, halo));
        }
        // The crews never stop, so the display is rebuilt as it grows, but not every frame.
        self.display_timer += dt;
        let shown = self.sim.shown();
        if shown != self.display_shown && self.display_timer >= 0.25 {
            self.display_timer = 0.0;
            if shown[8] != self.display_shown[8] {
                let drones = self.renderer.upload_mesh(&scene::build_drones(shown[8]))?;
                self.renderer.delete_mesh(std::mem::replace(&mut self.drones, drones));
            }
            self.display_shown = shown;
            let display = upload_display(&self.renderer, &shown)?;
            let old = std::mem::replace(&mut self.display, display);
            for mesh in old.bulbs {
                self.renderer.delete_mesh(mesh);
            }
            self.renderer.delete_mesh(old.halo);
            self.renderer.delete_mesh(old.glow);
            self.renderer.delete_mesh(old.solid);
        }
        let sig = crowd_for(self.sim.tier());
        if sig != self.crowd_sig {
            self.crowd_sig = sig;
            let crowd = self.renderer.upload_mesh(&scene::build_crowd(sig))?;
            self.renderer.delete_mesh(std::mem::replace(&mut self.crowd, crowd));
        }
        Ok(())
    }

    fn frame(&mut self) {
        let now = js_sys::Date::now();
        let wall_dt = ((now - self.last_wall_ms) / 1000.0).max(0.0);
        self.last_wall_ms = now;
        if wall_dt > 30.0 {
            // The tab was asleep: the crews kept at it, but nobody drove past.
            let report = self.sim.credit_offline(wall_dt);
            self.sim.take_events();
            let card = format!(
                "<h3>The crews kept at it</h3><p>You were away for {}.</p>{}<small>tap to carry on</small>",
                fmt_duration(report.secs),
                self.away_lines(&report)
            );
            self.open_card(&card);
        } else {
            self.sim.advance(wall_dt);
        }
        let dt = (wall_dt as f32).min(0.1);
        self.t += dt;

        self.rival_dark = (self.rival_dark - dt).max(0.0);
        self.handle_events();
        if let Err(e) = self.sync_meshes(dt) {
            web_sys::console::error_1(&e.into());
        }

        self.flick_pulse = (self.flick_pulse - dt * 5.0).max(0.0);
        self.flash = (self.flash - dt * 4.0).max(0.0);
        self.shake *= (1.0 - dt * 3.0).max(0.0);
        self.news_left -= dt;
        if self.wipe_armed > 0.0 {
            self.wipe_armed -= dt;
            if self.wipe_armed <= 0.0 {
                self.hud.reset_btn.text("Wipe save");
            }
        }
        for s in &mut self.sparks {
            s.ttl -= dt;
            s.vel.y -= 9.0 * dt;
            s.pos += s.vel * dt;
        }
        self.sparks.retain(|s| s.ttl > 0.0 && s.pos.y > 0.0);
        for p in &mut self.popups {
            p.ttl -= dt;
        }
        self.popups.retain(|p| p.ttl > 0.0);

        self.save_timer += dt;
        if self.save_timer >= 5.0 {
            self.save_timer = 0.0;
            self.save();
        }

        self.sync_hud(dt);
        self.render();
        self.sync_overlays();
    }

    // ---- HUD ---------------------------------------------------------------------------------------

    fn sync_hud(&mut self, dt: f32) {
        let sim = &self.sim;
        let hud = &mut self.hud;
        let tier = sim.tier();
        let dark = sim.in_the_dark();

        // The crowd comes first: it is what fills the tin. The glow is only how you get one.
        // There are only so many people. Past that, they come round again.
        const EVERYONE: f64 = 8.0e9;
        let crowd = sim.crowd();
        if crowd <= EVERYONE {
            hud.crowd.text(&fmt_num(crowd.floor()));
            hud.crowd_label.text("onlookers");
        } else {
            hud.crowd.text(&format!("{}×", fmt_num(crowd / EVERYONE)));
            hud.crowd_label.text("everyone on Earth");
        }
        let glow = fmt_num(sim.glow().floor());
        let hanging = sim.hang_rate();
        let rate = if dark {
            format!(
                "⚠ {glow} glow · {:.0}% lit: needs power · +{}/s hanging dark",
                (sim.lit_fraction() * 100.0).floor(),
                fmt_num(hanging)
            )
        } else if hanging > 0.0 {
            format!("💡 {glow} glow · +{}/s being hung", fmt_num(hanging))
        } else {
            format!("💡 {glow} glow · no crews yet: hire a nephew")
        };
        hud.rate.text(&rate);
        hud.rate.class(if dark { "vfs-rate is-brown" } else { "vfs-rate" });
        let mut tin = format!(
            "🪙 {} · +{}/s in the tin",
            fmt_num(sim.coins.floor()),
            fmt_num(sim.coin_rate()),
        );
        if sim.buff_left > 0.0 {
            tin.push_str(&format!(" · 📺 ×{BUFF_MULT} for {:.0}s", sim.buff_left.ceil()));
        }
        hud.tin.text(&tin);
        hud.tin.class(if sim.buff_left > 0.0 {
            "vfs-tin is-buff"
        } else {
            "vfs-tin"
        });
        let next = if tier + 1 < TIER_GLOW.len() {
            format!(
                " <small>next: {} at {} glow</small>",
                flavour::VISIBLE_FROM[tier + 1],
                fmt_num(TIER_GLOW[tier + 1])
            )
        } else {
            String::new()
        };
        hud.seen
            .html(&format!("Visible from <b>{}</b>{next}", flavour::VISIBLE_FROM[tier]));
        hud.seen.class(if tier >= SPACE_TIER {
            "vfs-seen is-space"
        } else {
            "vfs-seen"
        });

        if self.news_left > 0.0 {
            hud.news.text(&self.news);
            hud.news.class("vfs-news is-fresh");
        } else {
            let lines = if dark {
                &flavour::DARK_HEADLINES[..]
            } else {
                flavour::headlines(tier)
            };
            hud.news.text(lines[(self.t / 9.0) as usize % lines.len()]);
            hud.news.class("vfs-news");
        }
        let lights: f64 = sim.lights.iter().map(|n| n.floor()).sum();
        hud.sub
            .text(&format!("{} • {} lights hung", flavour::STREET, fmt_num(lights)));

        // The shop only needs refreshing a few times a second.
        self.panel_timer += dt;
        if self.panel_timer < 0.15 {
            return;
        }
        self.panel_timer = 0.0;
        let afford = |cost: f64| if cost <= sim.coins { "" } else { " is-off" };

        let (load, cap) = (sim.load_kw(), sim.capacity_kw());
        hud.load.text(&format!("{} of {}", fmt_power(load), fmt_power(cap)));
        hud.load_bar
            .style(&format!("width:{:.1}%", (load / cap).min(1.0) * 100.0));
        hud.load_bar.class(if load > cap {
            "is-over"
        } else if load > cap * 0.8 {
            "is-near"
        } else {
            ""
        });
        let steps = sim.grid_buy_count();
        let to = sim.grid_level + steps;
        hud.grid_name.text(&grid_name(to));
        let grid_cost = sim.grid_cost_for(steps);
        hud.grid_sub.text(&if dark && grid_cost > sim.coins {
            format!(
                "🪙 {} to go. Hiring waits for this",
                fmt_num((grid_cost - sim.coins).ceil())
            )
        } else if dark {
            let lit_after = (grid_capacity(to) / load).min(1.0) * 100.0;
            if lit_after >= 100.0 {
                format!(
                    "Lights everything ({:.0}% lit now)",
                    (sim.lit_fraction() * 100.0).floor()
                )
            } else {
                format!(
                    "Lights {:.0}% ({:.0}% lit now)",
                    lit_after.floor(),
                    (sim.lit_fraction() * 100.0).floor()
                )
            }
        } else {
            format!("Supply {} → {}", fmt_power(cap), fmt_power(grid_capacity(to)))
        });
        hud.grid_cost.text(&format!("🪙 {}", fmt_num(grid_cost)));
        hud.grid_btn.class(&format!(
            "vfs-row{}{}",
            afford(grid_cost),
            if dark {
                " is-wanted is-urgent"
            } else if load > cap * 0.8 {
                " is-wanted"
            } else {
                ""
            }
        ));

        // Only the three cheapest things on offer are listed, so the crews stay in reach.
        let mut offered = sim.offers();
        let more = offered.len().saturating_sub(3);
        offered.truncate(3);
        let power_first = sim.power_first();
        let place = |offer: Offer| offered.iter().position(|&o| o == offer);
        for (i, row) in hud.ups.iter_mut().enumerate() {
            let at = place(Offer::Named(i));
            let shown = at.is_some();
            row.show(shown);
            if let Some(at) = at {
                row.style(&format!("order:{at}"));
                row.class(&format!("vfs-row vfs-up{}", afford(upgrades()[i].cost)));
            }
        }
        for (i, row) in hud.kits.iter_mut().enumerate() {
            let at = place(Offer::Kit(i));
            row.root.show(at.is_some());
            if let Some(at) = at {
                row.root.style(&format!("order:{at}"));
                let (name, blurb) = kit_name(i, sim.kit[i]);
                let cost = sim.next_kit_cost(i);
                row.name.text(&name);
                row.sub.text(blurb);
                row.cost.text(&format!("🪙 {}", fmt_num(cost)));
                row.root.class(&format!(
                    "vfs-row vfs-up{}",
                    if power_first { " is-off" } else { afford(cost) }
                ));
            }
        }
        hud.ups_head.show(!offered.is_empty());
        hud.ups_more.html(&if more > 0 {
            format!("+{more} more after these")
        } else {
            r#"<span class="vfs-key">U buys the cheapest</span>"#.to_string()
        });

        for (i, row) in hud.gens.iter_mut().enumerate() {
            let unlocked = sim.gen_unlocked(i);
            row.root.show(unlocked);
            if !unlocked {
                continue;
            }
            let def = &GENS[i];
            let count = sim.buy_count(i, self.buy_amount);
            let cost = sim.gen_cost(i, count);
            row.root.class(&format!(
                "vfs-row{}",
                if power_first { " is-off" } else { afford(cost) }
            ));
            row.count.text(&format!("{} up", fmt_num(sim.lights[i].floor())));
            row.cost.text(&if power_first {
                "Power first".to_string()
            } else if count > 1 {
                format!("Hire {count}: 🪙 {}", fmt_num(cost))
            } else {
                format!("Hire: 🪙 {}", fmt_num(cost))
            });
            let crew = sim.crew_size(i).floor();
            // One sentence whether or not anyone is hired yet: who, what they do, how often, and
            // what each one is worth.
            let (who, pace) = if crew == 0.0 {
                (format!("A {}", def.maker), sim.member_rate(i))
            } else {
                let makers = if crew == 1.0 { def.maker } else { def.makers };
                (format!("{} {makers}", fmt_num(crew)), sim.install_rate(i))
            };
            row.rate.text(&format!(
                "{who}{} {} {}, {} glow each",
                if who.contains(',') { "," } else { "" },
                if crew <= 1.0 { def.puts_up } else { def.put_up },
                fmt_pace(pace),
                fmt_num(def.glow)
            ));
        }
        for (i, row) in hud.bosses.iter_mut().enumerate() {
            let unlocked = sim.boss_unlocked(i);
            row.root.show(unlocked);
            if !unlocked {
                continue;
            }
            let (boss, def) = (&BOSSES[i], &GENS[i]);
            let cost = sim.boss_cost(i);
            row.root.class(&format!(
                "vfs-row vfs-boss{}",
                if power_first { " is-off" } else { afford(cost) }
            ));
            row.cost.text(&if power_first {
                "Power first".to_string()
            } else {
                format!("Hire: 🪙 {}", fmt_num(cost))
            });
            match sim.bosses[i] {
                0 => {
                    row.name.text(&capitalise(boss.name));
                    row.sub
                        .text(&format!("Hires {} for you, {}", def.makers, fmt_pace(sim.boss_rate(i))));
                }
                n => {
                    row.name
                        .text(&format!("{n} {}", if n == 1 { boss.name } else { boss.names }));
                    row.sub.text(&format!(
                        "Hiring {}, {} · {} so far",
                        def.makers,
                        fmt_pace(sim.recruit_rate(i)),
                        fmt_num(sim.recruits[i].floor())
                    ));
                }
            }
        }

        let rival = flavour::rival_name(sim.rivals_beaten);
        let target = sim.rival_glow();
        let from = if sim.rivals_beaten == 0 {
            1.0
        } else {
            rival_glow(sim.rivals_beaten - 1)
        };
        hud.rival.text(&format!("{} outshone", sim.rivals_beaten));
        // The rungs are far apart, so the bar measures the climb in doublings.
        let share = ((sim.glow().max(from) / from).ln() / (target / from).ln()).clamp(0.0, 1.0);
        hud.rival_bar.style(&format!("width:{:.1}%", share * 100.0));
        hud.rival_sub.html(&format!(
            "Next: <b>{rival}</b>, at {} glow ({} yours). Outshine them and their audience is yours: crowd ×{RIVAL_CROWD}.",
            fmt_num(target),
            fmt_times(target / sim.glow().max(1e-9)),
        ));
        hud.stats.text(&format!(
            "{} lights hung · 🪙 {} collected in all · {} taps · {} played",
            fmt_num(lights),
            fmt_num(sim.lifetime_coins),
            sim.taps,
            fmt_duration(sim.played)
        ));
    }

    /// Labels and popups that sit over the 3D scene.
    fn sync_overlays(&mut self) {
        let vw = self.canvas.client_width().max(1) as f32;
        let rival_pos = self.project(Vec3::new(scene::RIVAL_X, 7.6, 0.0));
        let visitor_pos = self.visitor_pos().and_then(|p| self.project(p + Vec3::Y * 2.6));
        let sim = &self.sim;
        let hud = &mut self.hud;

        match rival_pos {
            Some((x, y)) if !self.card_open && x > 40.0 && x < vw - 40.0 => {
                hud.lab_rival.show(true);
                hud.lab_rival.style(&format!("left:{x:.0}px;top:{:.0}px", y.max(120.0)));
                hud.lab_rival.html(&if sim.rivals_beaten >= flavour::NEIGHBOUR_RIVALS {
                    "<b>Gary</b> is at your gate, in a folding chair".to_string()
                } else if self.rival_dark > 0.0 {
                    "<b>Gary</b> has gone to the shops".to_string()
                } else {
                    format!(
                        "<b>{}</b> {} glow",
                        flavour::rival_name(sim.rivals_beaten),
                        fmt_num(sim.rival_glow())
                    )
                });
            }
            _ => hud.lab_rival.show(false),
        }

        match (visitor_pos, sim.visitor) {
            (Some((x, y)), Some(v)) if !self.card_open => {
                hud.lab_visitor.show(true);
                hud.lab_visitor.style(&format!("left:{x:.0}px;top:{y:.0}px"));
                hud.lab_visitor.text(if v.kind == VisitorKind::NewsVan {
                    "📺 NEWS VAN — TAP!"
                } else {
                    "👀 TAP!"
                });
            }
            _ => hud.lab_visitor.show(false),
        }

        let mut html = String::new();
        for p in &self.popups {
            let age = p.max_ttl - p.ttl;
            let opacity = (p.ttl / 0.3).clamp(0.0, 1.0);
            html.push_str(&format!(
                r#"<div class="{}" style="left:{:.0}px;top:{:.0}px;opacity:{opacity:.2}">{}</div>"#,
                p.class,
                p.x,
                p.y - 26.0 - age * 70.0,
                p.text
            ));
        }
        hud.pops.html(&html);
    }

    // ---- Rendering ---------------------------------------------------------------------------------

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

        let t = self.t;
        let sim = &self.sim;
        let owned = &self.display_shown;
        self.frame = framing(css_w as f32, css_h as f32);
        let f = &self.frame;

        let shake = Vec3::new((t * 61.0).sin(), (t * 53.0).cos(), 0.0) * self.shake;
        let sway = (t * 0.11).sin() * 0.8;
        let cam_pos = Vec3::new(f.cx + sway, 7.0, f.dist) + shake;
        let cam_target = Vec3::new(f.cx, 4.6, 0.0) + shake * 0.5;
        let proj = glam::camera::rh::proj::opengl::perspective(f.fov, f.aspect, 0.5, 260.0);
        let view = glam::camera::rh::view::look_at_mat4(cam_pos, cam_target, Vec3::Y);
        let view_proj = Mat4::from_translation(Vec3::new(f.shift_x, f.shift_y, 0.0)) * proj * view;
        self.view_proj = view_proj;

        // How lit-up everything is.
        let level = ((1.0 + sim.glow()).log10() as f32 / 15.0).clamp(0.0, 1.0);
        let lit = sim.lit_fraction() as f32;
        let beat = if owned[4] > 0 {
            (t * PI * 2.1).sin().max(0.0).powi(3)
        } else {
            0.0
        };
        let bright = 1.0 + 0.5 * self.flick_pulse;
        let has_lights = owned.iter().any(|&n| n > 0);
        let rival_on = sim.rivals_beaten < flavour::NEIGHBOUR_RIVALS && self.rival_dark <= 0.0;
        // Lights the supply cannot reach hang dark: whole groups of bulbs at a time.
        let lit_groups = ((lit * BULB_GROUPS as f32).round() as usize).clamp(1, BULB_GROUPS);

        let hue = t * 0.5;
        let lawn = [
            0.6 + 0.4 * hue.sin(),
            0.6 + 0.4 * (hue + 2.1).sin(),
            0.6 + 0.4 * (hue + 4.2).sin(),
        ];
        let glow_i = if has_lights { 0.3 + 1.1 * level } else { 0.0 } * bright;
        let mut point_pos = [Vec3::new(0.0, -80.0, 0.0); 4];
        let mut point_col = [[0.0_f32; 3]; 4];
        point_pos[0] = Vec3::new(0.0, 3.0, 6.4);
        point_col[0] = mul([1.0, 0.8, 0.5], 0.25 + glow_i * (0.8 + 0.4 * beat));
        point_pos[1] = Vec3::new(-5.5 + 11.0 * (0.5 + 0.5 * (t * 0.3).sin()), 2.0, 6.5);
        point_col[1] = mul(lawn, glow_i * 0.9);
        point_pos[2] = Vec3::new(scene::RIVAL_X, 3.0, 6.0);
        point_col[2] = mul([0.7, 0.85, 1.0], if rival_on { 1.1 } else { 0.2 });
        if self.flash > 0.0 {
            point_pos[3] = scene::POLE + Vec3::Y * scene::POLE_TOP;
            point_col[3] = mul([1.0, 0.95, 0.8], 14.0 * self.flash);
        } else if let Some(p) = self.visitor_pos() {
            point_pos[3] = p + Vec3::new(-2.6, 0.8, 0.0);
            point_col[3] = [0.9, 0.85, 0.6];
        } else if self.display.tree_height > 0.0 {
            point_pos[3] = scene::MEGA_TREE + Vec3::new(0.0, self.display.tree_height * 0.75, 3.0);
            point_col[3] = mul([1.0, 0.85, 0.4], glow_i * 0.6);
        }

        // Light pollution: the brighter the display, the less night there is left.
        let haze = level * level;
        let sky = mix([0.02, 0.035, 0.10], [0.30, 0.20, 0.26], haze);
        let sky = mix(sky, WHITE, self.flash * 0.7);
        let env = LightingEnv {
            clear_color: sky,
            fog_color: mix([0.04, 0.07, 0.16], [0.30, 0.22, 0.28], haze),
            light_dir: Vec3::new(-0.42, 0.8, 0.45).normalize(),
            key_color: [0.50, 0.58, 0.78],
            sky_color: mix([0.22, 0.30, 0.52], [0.62, 0.50, 0.50], haze),
            ground_color: mix([0.10, 0.13, 0.24], [0.34, 0.26, 0.28], haze),
            point_pos,
            point_col,
        };
        self.renderer
            .begin_frame_env(target_w as i32, target_h as i32, &env, view_proj, cam_pos);
        let r = &self.renderer;

        let id = Mat4::IDENTITY;
        let star_dim = (1.0 - haze * 1.3).clamp(0.0, 1.0);
        if star_dim > 0.02 {
            r.draw_mesh(&self.stars, id, mul(WHITE, star_dim), 0.0, 1.0);
        }
        r.draw_mesh(&self.moon, id, mul(WHITE, 0.6 + 0.4 * star_dim), 0.0, 1.0);
        r.draw_mesh(&self.world, id, WHITE, 0.15, 0.0);
        r.draw_mesh(&self.windows, id, WHITE, 0.0, 0.9);
        r.draw_mesh(&self.crowd, id, WHITE, 0.1, 0.0);

        if rival_on {
            let tw = 0.9 + 0.1 * (t * 1.3).sin();
            r.draw_mesh(&self.rival_bulbs, id, mul(WHITE, tw), 0.0, 1.0);
        } else {
            r.draw_mesh(&self.rival_bulbs, id, [0.16, 0.17, 0.2], 0.0, 0.0);
        }

        // The player's display.
        r.draw_mesh(&self.display.solid, id, WHITE, 0.2, 0.0);
        let steady = bright * (0.9 + 0.25 * beat) * (0.25 + 0.75 * lit);
        r.draw_mesh(
            &self.display.glow,
            id,
            mul(WHITE, 0.18 + steady),
            0.0,
            steady.clamp(0.0, 1.0),
        );
        for (g, mesh) in self.display.bulbs.iter().enumerate() {
            let twinkle = 0.78 + 0.22 * (t * (1.4 + g as f32 * 0.37) + g as f32 * 1.7).sin();
            let pulse = if g % 2 == 0 { beat } else { 1.0 - beat };
            let b = if g < lit_groups {
                bright * twinkle * (1.0 + if owned[4] > 0 { 0.5 * pulse - 0.2 } else { 0.0 })
            } else {
                0.0
            };
            r.draw_mesh(mesh, id, mul(WHITE, 0.14 + b), 0.0, b.clamp(0.0, 1.0));
        }
        for (k, &(pos, height, need)) in scene::SNOWMEN.iter().enumerate() {
            if owned[2] < need {
                continue;
            }
            let k = k as f32;
            let puff = 1.0 + 0.03 * (t * 2.0 + k * 1.9).sin();
            let m = Mat4::from_translation(pos)
                * Mat4::from_rotation_z(0.05 * (t * 1.3 + k).sin())
                * Mat4::from_scale(Vec3::new(height * puff, height / puff, height * puff));
            r.draw_shadow(&self.snowman, m, 0.0);
            r.draw_mesh(
                &self.snowman,
                m,
                mul(WHITE, 0.5 + 0.6 * bright.min(1.5) * lit),
                0.2,
                0.55 * bright.min(1.0) * lit,
            );
        }
        if owned[8] > 0 {
            let m = Mat4::from_translation(scene::DRONES_CENTRE + Vec3::Y * (0.3 * (t * 0.7).sin()))
                * Mat4::from_rotation_y(0.55 * (t * 0.3).sin());
            let b = (0.85 + 0.15 * (t * 3.0).sin()) * (0.15 + 0.85 * lit);
            r.draw_mesh(&self.drones, m, mul(WHITE, 0.1 + b), 0.0, b.clamp(0.0, 1.0));
        }
        let mirror_dir = Vec3::new(0.0, 4.0, 0.0) - scene::MIRROR;
        if owned[9] > 0 {
            let m = Mat4::from_translation(scene::MIRROR) * Mat4::from_scale(Vec3::splat(1.3));
            r.draw_mesh(&self.mirror, m, mul(WHITE, 1.2), 0.0, 1.0);
        }

        // Traffic.
        if let (Some(p), Some(v)) = (self.visitor_pos(), sim.visitor) {
            let mesh = if v.kind == VisitorKind::NewsVan {
                &self.van
            } else {
                &self.car
            };
            let m = Mat4::from_translation(p + Vec3::Y * (0.03 * (t * 20.0).sin()));
            r.draw_shadow(mesh, m, 0.02);
            r.draw_mesh(mesh, m, WHITE, 0.5, 0.25);
        }
        let tier = sim.tier();
        let heli_pos = (tier >= 5).then(|| {
            let a = t * 0.33;
            (
                Vec3::new(a.cos() * 10.0, 13.4 + (t * 0.8).sin() * 0.5, 4.0 + a.sin() * 5.0),
                (a.cos() * 0.45).atan2(a.sin()),
            )
        });
        if let Some((pos, yaw)) = heli_pos {
            let m = Mat4::from_translation(pos) * Mat4::from_rotation_y(yaw);
            r.draw_mesh(&self.heli, m, WHITE, 0.4, 0.2);
        }
        if tier >= SPACE_TIER {
            let x = -70.0 + (t * 3.5) % 140.0;
            let m = Mat4::from_translation(Vec3::new(x, 44.0 + x * 0.1, -68.0)) * Mat4::from_scale(Vec3::splat(0.28));
            r.draw_mesh(&self.spark, m, [1.0, 1.0, 0.9], 0.0, 1.0);
        }

        // Falling snow.
        for (k, mesh) in self.snow.iter().enumerate() {
            let speed = 1.1 + k as f32 * 0.5;
            let y = -((t * speed) % scene::SNOW_HEIGHT);
            let drift = (t * 0.3 + k as f32).sin() * 0.7;
            for lift in [0.0, scene::SNOW_HEIGHT] {
                let m = Mat4::from_translation(Vec3::new(drift, y + lift, 0.0));
                r.draw_mesh(mesh, m, WHITE, 0.0, 0.85);
            }
        }
        for s in &self.sparks {
            let k = (s.ttl / s.max_ttl).clamp(0.0, 1.0);
            let m = Mat4::from_translation(s.pos) * Mat4::from_scale(Vec3::splat(0.05 + 0.1 * k));
            r.draw_mesh(&self.spark, m, s.color, 0.0, 1.0);
        }

        // Everything see-through goes last: halos and beams.
        if rival_on {
            r.draw_translucent(&self.rival_halo, id, WHITE, 1.0, 0.12);
        }
        r.draw_translucent(&self.display.halo, id, WHITE, 1.0, 0.15 * bright.min(1.6) * lit);
        let lasers = [[0.3, 1.0, 0.4], [1.0, 0.25, 0.25], [1.0, 0.3, 1.0]];
        for k in 0..owned[5].min(6) {
            let k = k as f32;
            let dir = Vec3::new(
                (t * 0.7 + k * 1.3).sin() * 0.9,
                0.75 + 0.35 * (t * 0.5 + k * 2.1).sin(),
                -0.55 + 0.25 * (t * 0.9 + k).cos(),
            );
            let m = beam_model(scene::LASER_ORIGIN, dir, 70.0, 0.035);
            r.draw_translucent(&self.beam, m, lasers[k as usize % 3], 1.0, 0.6 * lit);
        }
        for (k, base) in scene::SEARCHLIGHTS.iter().take(owned[7] as usize).enumerate() {
            let k = k as f32;
            let dir = Vec3::new(
                (t * 0.25 + k * 1.7).sin() * 0.5,
                1.0,
                (t * 0.21 + k * 1.1).cos() * 0.35 - 0.25,
            );
            let m = beam_model(*base, dir, 80.0, 0.32);
            r.draw_translucent(&self.cone, m, [0.85, 0.92, 1.0], 1.0, 0.07 * lit);
        }
        if owned[9] > 0 {
            let m = beam_model(scene::MIRROR, mirror_dir, mirror_dir.length(), 1.0);
            let a = (0.07 + 0.02 * (owned[9] as f32).ln_1p()).min(0.2);
            r.draw_translucent(&self.cone, m, [1.0, 0.95, 0.75], 1.0, a);
        }
        if let Some((pos, _)) = heli_pos {
            let to = Vec3::new(0.0, 3.0, 2.0) - pos;
            let m = beam_model(pos, to, to.length(), 0.25);
            r.draw_translucent(&self.cone, m, [1.0, 1.0, 0.9], 1.0, 0.1);
        }
    }
}

pub fn run() -> Result<(), String> {
    let window = web_sys::window().ok_or_else(|| "no global window".to_string())?;
    let document = window.document().ok_or_else(|| "window has no document".to_string())?;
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
                st.borrow_mut().tap(ev.client_x() as f32, ev.client_y() as f32);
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
            st.borrow_mut().on_key(&ev);
        });
        window
            .add_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref())
            .map_err(|e| format!("keydown bind failed: {e:?}"))?;
        cb.forget();
    }
    // Save whenever the page is put away, so time away is counted from the right moment.
    {
        let st = Rc::clone(&state);
        let doc = document.clone();
        let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
            // Only on the way out: on the way back in, the time away has not been credited yet.
            if (ev.type_() == "pagehide" || doc.hidden())
                && let Ok(st) = st.try_borrow()
            {
                st.save();
            }
        });
        for (target, name) in [
            (document.as_ref() as &web_sys::EventTarget, "visibilitychange"),
            (window.as_ref(), "pagehide"),
        ] {
            target
                .add_event_listener_with_callback(name, cb.as_ref().unchecked_ref())
                .map_err(|e| format!("{name} bind failed: {e:?}"))?;
        }
        cb.forget();
    }

    let bind_button = |id: &str, action: Box<dyn Fn(&mut AppState)>| -> Result<(), String> {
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
    bind_button("btn-alley", Box::new(AppState::cycle_amount))?;
    bind_button("btn-reset", Box::new(AppState::wipe))?;
    bind_button("btn-mute", Box::new(AppState::toggle_mute))?;
    bind_button("vfs-buy-grid", Box::new(AppState::buy_grid))?;
    bind_button("vfs-card", Box::new(AppState::close_card))?;
    for i in 0..GEN_COUNT {
        bind_button(&format!("vfs-gen-{i}"), Box::new(move |st| st.buy_gen(i)))?;
        bind_button(&format!("vfs-boss-{i}"), Box::new(move |st| st.buy_boss(i)))?;
    }
    for i in 0..GEN_COUNT {
        bind_button(&format!("vfs-kit-{i}"), Box::new(move |st| st.buy_offer(Offer::Kit(i))))?;
    }
    for i in 0..upgrades().len() {
        bind_button(
            &format!("vfs-up-{i}"),
            Box::new(move |st| st.buy_offer(Offer::Named(i))),
        )?;
    }

    let raf_cell: Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>> = Rc::new(RefCell::new(None));
    let raf_clone = Rc::clone(&raf_cell);
    let win_loop = window.clone();
    let st_loop = Rc::clone(&state);
    *raf_cell.borrow_mut() = Some(Closure::new(move |_t_ms: f64| {
        st_loop.borrow_mut().frame();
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
