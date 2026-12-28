//! The browser half of the UI kit: the page shell, change-cached DOM nodes, event wiring, local
//! storage and the animation-frame loop.

use std::cell::RefCell;
use std::fmt::Display;
use std::rc::Rc;
use std::str::FromStr;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::convert::FromWasmAbi;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Document, Element, Event, EventTarget, HtmlCanvasElement, HtmlElement, PointerEvent, Window};

use super::Projector;
use glam::{Mat4, Vec2};

/// Tags whose focus means Space / Enter belongs to that control, not to the game.
const CONTROL_TAGS: [&str; 5] = ["BUTTON", "A", "INPUT", "SELECT", "TEXTAREA"];

/// The canvas's size this frame: CSS pixels, backing-store pixels, and the ratio between them.
#[derive(Clone, Copy, Debug)]
pub struct Viewport {
    pub css: Vec2,
    pub width: u32,
    pub height: u32,
    pub dpr: f32,
}

impl Viewport {
    pub fn aspect(&self) -> f32 {
        self.width as f32 / self.height.max(1) as f32
    }

    pub fn projector(&self, view_proj: Mat4) -> Projector {
        Projector {
            view_proj,
            size: self.css,
        }
    }
}

/// The shared toy page (`site/toy.html`): window, document and the game canvas.
#[derive(Clone)]
pub struct Page {
    pub window: Window,
    pub document: Document,
    pub canvas: HtmlCanvasElement,
}

impl Page {
    pub fn get() -> Result<Self, String> {
        let window = web_sys::window().ok_or_else(|| "no global window".to_string())?;
        let document = window.document().ok_or_else(|| "window has no document".to_string())?;
        let canvas = document
            .get_element_by_id("game-canvas")
            .ok_or_else(|| "missing #game-canvas element".to_string())?
            .dyn_into::<HtmlCanvasElement>()
            .map_err(|_| "#game-canvas is not an HTMLCanvasElement".to_string())?;
        Ok(Self {
            window,
            document,
            canvas,
        })
    }

    pub fn el(&self, id: &str) -> Option<HtmlElement> {
        self.document.get_element_by_id(id)?.dyn_into().ok()
    }

    /// A change-cached handle on `#id` (inert when the element is missing).
    pub fn node(&self, id: &str) -> Node {
        Node::new(self.document.get_element_by_id(id))
    }

    /// A change-cached handle on the first element matching a CSS selector.
    pub fn query(&self, selector: &str) -> Node {
        Node::new(self.document.query_selector(selector).ok().flatten())
    }

    /// Append `<div id class>html</div>` to the body, unless `#id` already exists.
    pub fn add(&self, id: &str, class: &str, html: &str) -> Node {
        self.add_tag("div", id, class, html)
    }

    /// [`Page::add`] with a tag of your choosing (`button` gets `type="button"`).
    pub fn add_tag(&self, tag: &str, id: &str, class: &str, html: &str) -> Node {
        match self.document.body() {
            Some(body) => self.add_in(&body, tag, id, class, html),
            None => Node::new(None),
        }
    }

    /// [`Page::add_tag`] under `parent` rather than the body. An empty `id` always creates.
    pub fn add_in(&self, parent: &Element, tag: &str, id: &str, class: &str, html: &str) -> Node {
        if !id.is_empty()
            && let Some(existing) = self.document.get_element_by_id(id)
        {
            return Node::new(Some(existing));
        }
        let Ok(el) = self.document.create_element(tag) else {
            return Node::new(None);
        };
        if !id.is_empty() {
            el.set_id(id);
        }
        if !class.is_empty() {
            el.set_class_name(class);
        }
        if tag == "button" {
            let _ = el.set_attribute("type", "button");
        }
        if !html.is_empty() {
            el.set_inner_html(html);
        }
        let _ = parent.append_child(&el);
        Node::new(Some(el))
    }

    /// Replace the body's classes (`"toy-page toy-minimal-hud toy-x"`).
    pub fn set_body_class(&self, class: &str) {
        if let Some(body) = self.document.body() {
            body.set_class_name(class);
        }
    }

    /// Add classes to the body, keeping the ones it has.
    pub fn add_body_class(&self, class: &str) {
        if let Some(body) = self.document.body() {
            body.set_class_name(&format!("{} {class}", body.class_name()));
        }
    }

    pub fn now_ms(&self) -> f64 {
        self.window.performance().map(|p| p.now()).unwrap_or(0.0)
    }

    pub fn url(&self) -> String {
        self.document.url().unwrap_or_default()
    }

    /// The value of `?key=` in the page URL (`""` for a bare `?key`).
    pub fn url_param(&self, key: &str) -> Option<String> {
        super::url_param(&self.url(), key)
    }

    /// A fresh 4-digit seed (1000–9999, easy to read out and retype) from the clocks.
    pub fn seed_from_clock(&self) -> u64 {
        let wall = js_sys::Date::now() as u64;
        ((wall ^ ((self.now_ms() * 1000.0) as u64).rotate_left(17)) % 9000) + 1000
    }

    /// Whether this looks like a touch-first device.
    pub fn is_touch(&self) -> bool {
        let get = |obj: &JsValue, key: &str| js_sys::Reflect::get(obj, &key.into()).unwrap_or(JsValue::UNDEFINED);
        get(&get(self.window.as_ref(), "navigator"), "maxTouchPoints")
            .as_f64()
            .unwrap_or(0.0)
            > 0.0
    }

    /// Whether keyboard focus is on a button, link or form field.
    pub fn focus_on_control(&self) -> bool {
        self.document
            .active_element()
            .is_some_and(|el| CONTROL_TAGS.contains(&el.tag_name().as_str()))
    }

    /// The canvas's CSS size.
    pub fn css_size(&self) -> Vec2 {
        Vec2::new(
            self.canvas.client_width().max(1) as f32,
            self.canvas.client_height().max(1) as f32,
        )
    }

    /// Match the canvas's backing store to its CSS size (device pixel ratio capped at 2).
    pub fn fit_canvas(&self) -> Viewport {
        let dpr = self.window.device_pixel_ratio().clamp(1.0, 2.0);
        let css_w = self.canvas.client_width().max(1) as f64;
        let css_h = self.canvas.client_height().max(1) as f64;
        let width = (css_w * dpr).round() as u32;
        let height = (css_h * dpr).round() as u32;
        if self.canvas.width() != width || self.canvas.height() != height {
            self.canvas.set_width(width);
            self.canvas.set_height(height);
        }
        Viewport {
            css: Vec2::new(css_w as f32, css_h as f32),
            width,
            height,
            dpr: dpr as f32,
        }
    }

    pub fn store(&self) -> Store {
        Store(self.window.local_storage().ok().flatten())
    }
}

/// `localStorage`, or nothing at all where the browser withholds it.
#[derive(Clone)]
pub struct Store(Option<web_sys::Storage>);

impl Store {
    pub fn get_str(&self, key: &str) -> Option<String> {
        self.0.as_ref()?.get_item(key).ok().flatten()
    }

    pub fn get<T: FromStr>(&self, key: &str) -> Option<T> {
        self.get_str(key)?.parse().ok()
    }

    pub fn set(&self, key: &str, value: impl Display) {
        if let Some(storage) = &self.0 {
            let _ = storage.set_item(key, &value.to_string());
        }
    }
}

/// A DOM element that is only touched when what you set differs from what it already shows.
///
/// A node whose element is missing accepts every call and does nothing, so toys need no
/// `if let Some(el)` around optional parts of the shell.
#[derive(Default)]
pub struct Node {
    el: Option<Element>,
    /// Text or markup last written; `None` until the first write (which always goes through).
    content: Option<String>,
    class: String,
    style: String,
    hidden: bool,
    attrs: Vec<(&'static str, String)>,
}

impl Node {
    pub fn new(el: Option<Element>) -> Self {
        let read = |name: &str| el.as_ref().and_then(|e| e.get_attribute(name)).unwrap_or_default();
        Self {
            class: read("class"),
            style: read("style"),
            hidden: el.as_ref().is_some_and(|e| e.has_attribute("hidden")),
            content: None,
            attrs: Vec::new(),
            el,
        }
    }

    pub fn exists(&self) -> bool {
        self.el.is_some()
    }

    pub fn el(&self) -> Option<&Element> {
        self.el.as_ref()
    }

    pub fn html_el(&self) -> Option<HtmlElement> {
        self.el.clone()?.dyn_into().ok()
    }

    /// A handle on the first descendant matching `selector`.
    pub fn find(&self, selector: &str) -> Node {
        Node::new(
            self.el
                .as_ref()
                .and_then(|el| el.query_selector(selector).ok().flatten()),
        )
    }

    fn content(&mut self, s: &str) -> bool {
        if self.content.as_deref() == Some(s) {
            return false;
        }
        let cache = self.content.get_or_insert_default();
        cache.clear();
        cache.push_str(s);
        true
    }

    /// Set the text content. Returns whether it changed.
    pub fn text(&mut self, s: &str) -> bool {
        let changed = self.content(s);
        if changed && let Some(el) = &self.el {
            el.set_text_content(Some(s));
        }
        changed
    }

    /// Set the inner markup. Returns whether it changed.
    pub fn html(&mut self, s: &str) -> bool {
        let changed = self.content(s);
        if changed && let Some(el) = &self.el {
            el.set_inner_html(s);
        }
        changed
    }

    /// Replace the whole class list.
    pub fn class(&mut self, s: &str) {
        if self.class != s {
            self.class.clear();
            self.class.push_str(s);
            // Attribute, not `className`: that property is read-only on SVG elements.
            if let Some(el) = &self.el {
                let _ = el.set_attribute("class", s);
            }
        }
    }

    /// Add or remove one class, leaving the others alone.
    pub fn toggle(&mut self, name: &str, on: bool) {
        let has = self.class.split_whitespace().any(|c| c == name);
        if has == on {
            return;
        }
        let next = if on {
            format!("{} {name}", self.class).trim().to_string()
        } else {
            self.class
                .split_whitespace()
                .filter(|c| *c != name)
                .collect::<Vec<_>>()
                .join(" ")
        };
        self.class(&next);
    }

    /// Replace the inline style.
    pub fn style(&mut self, s: &str) {
        if self.style != s {
            self.style.clear();
            self.style.push_str(s);
            if let Some(el) = &self.el {
                let _ = el.set_attribute("style", s);
            }
        }
    }

    /// Show or hide with the `hidden` attribute.
    pub fn show(&mut self, visible: bool) {
        if self.hidden == visible {
            self.hidden = !visible;
            if let Some(el) = &self.el {
                let _ = if visible {
                    el.remove_attribute("hidden")
                } else {
                    el.set_attribute("hidden", "")
                };
            }
        }
    }

    /// Set any other attribute.
    pub fn attr(&mut self, name: &'static str, value: &str) {
        match self.attrs.iter_mut().find(|(n, _)| *n == name) {
            Some((_, v)) if v == value => return,
            Some((_, v)) => {
                v.clear();
                v.push_str(value);
            }
            None => self.attrs.push((name, value.to_string())),
        }
        if let Some(el) = &self.el {
            let _ = el.set_attribute(name, value);
        }
    }

    pub fn blur(&self) {
        if let Some(el) = self.html_el() {
            let _ = el.blur();
        }
    }
}

/// Listen for `name` on `target` for the life of the page.
pub fn on<E: FromWasmAbi + 'static>(
    target: &EventTarget,
    name: &str,
    f: impl FnMut(E) + 'static,
) -> Result<(), String> {
    let cb = Closure::<dyn FnMut(E)>::new(f);
    target
        .add_event_listener_with_callback(name, cb.as_ref().unchecked_ref())
        .map_err(|e| format!("{name} bind failed: {e:?}"))?;
    cb.forget();
    Ok(())
}

/// The nearest element at or above the event's target that carries `attr`, with that attribute's
/// value: the basis of delegated `data-act="…"` controls.
pub fn action_target(ev: &Event, attr: &str) -> Option<(Element, String)> {
    let target: Element = ev.target()?.dyn_into().ok()?;
    let hit = target.closest(&format!("[{attr}]")).ok()??;
    let value = hit.get_attribute(attr)?;
    Some((hit, value))
}

/// Whether a pointer event is the primary button of the primary pointer.
pub fn is_primary_press(ev: &PointerEvent) -> bool {
    ev.is_primary() && ev.button() == 0
}

/// A pointer event's position in CSS pixels.
pub fn client_pos(ev: &PointerEvent) -> Vec2 {
    Vec2::new(ev.client_x() as f32, ev.client_y() as f32)
}

/// A toy's state wired to its page: event handlers borrow the state mutably, one at a time.
pub struct App<S> {
    pub page: Page,
    state: Rc<RefCell<S>>,
}

impl<S> Clone for App<S> {
    fn clone(&self) -> Self {
        Self {
            page: self.page.clone(),
            state: Rc::clone(&self.state),
        }
    }
}

impl<S: 'static> App<S> {
    pub fn new(page: &Page, state: S) -> Self {
        Self {
            page: page.clone(),
            state: Rc::new(RefCell::new(state)),
        }
    }

    /// Build the state from the page and wrap it.
    pub fn build(make: impl FnOnce(&Page) -> Result<S, String>) -> Result<Self, String> {
        let page = Page::get()?;
        let state = make(&page)?;
        Ok(Self::new(&page, state))
    }

    pub fn state(&self) -> Rc<RefCell<S>> {
        Rc::clone(&self.state)
    }

    /// Run `f` with the state borrowed mutably.
    pub fn with<R>(&self, f: impl FnOnce(&mut S) -> R) -> R {
        f(&mut self.state.borrow_mut())
    }

    /// Listen for `name` on any event target.
    pub fn on<E: FromWasmAbi + 'static>(
        &self,
        target: &EventTarget,
        name: &str,
        mut f: impl FnMut(&mut S, E) + 'static,
    ) -> Result<(), String> {
        let state = self.state();
        on(target, name, move |ev: E| f(&mut state.borrow_mut(), ev))
    }

    /// Listen on the game canvas.
    pub fn on_canvas<E: FromWasmAbi + 'static>(
        &self,
        name: &str,
        f: impl FnMut(&mut S, E) + 'static,
    ) -> Result<(), String> {
        self.on(&self.page.canvas, name, f)
    }

    /// Listen on the window (keys, blur, pointer moves that leave the canvas).
    pub fn on_window<E: FromWasmAbi + 'static>(
        &self,
        name: &str,
        f: impl FnMut(&mut S, E) + 'static,
    ) -> Result<(), String> {
        self.on(&self.page.window, name, f)
    }

    /// Run `f` when `#id` is clicked, dropping focus first so Space / Enter go back to the game.
    /// A missing element is not an error: toys share one shell and use different parts of it.
    pub fn on_click(&self, id: &str, mut f: impl FnMut(&mut S) + 'static) -> Result<(), String> {
        let Some(el) = self.page.el(id) else {
            return Ok(());
        };
        let target = el.clone();
        self.on(&target, "click", move |s, _ev: Event| {
            let _ = el.blur();
            f(s);
        })
    }

    /// Delegated controls: one listener on the body for `event`, calling `f` with the value of
    /// `attr` on the nearest marked ancestor of whatever was hit. `f` also gets the element and
    /// the event, for controls that need to filter or read more from either.
    pub fn on_action(
        &self,
        event: &str,
        attr: &'static str,
        mut f: impl FnMut(&mut S, &str, &Element, &Event) + 'static,
    ) -> Result<(), String> {
        let Some(body) = self.page.document.body() else {
            return Ok(());
        };
        self.on(&body, event, move |s, ev: Event| {
            if let Some((hit, value)) = action_target(&ev, attr) {
                f(s, &value, &hit, &ev);
            }
        })
    }

    /// Stop the browser's context menu from opening over the canvas.
    pub fn no_context_menu(&self) -> Result<(), String> {
        on(&self.page.canvas, "contextmenu", |ev: Event| ev.prevent_default())
    }

    /// Call `frame` with the timestamp (ms) on every animation frame, forever.
    pub fn run(&self, mut frame: impl FnMut(&mut S, f64) + 'static) -> Result<(), String> {
        let state = self.state();
        let window = self.page.window.clone();
        let cell: Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>> = Rc::new(RefCell::new(None));
        let again = Rc::clone(&cell);
        *cell.borrow_mut() = Some(Closure::new(move |t_ms: f64| {
            frame(&mut state.borrow_mut(), t_ms);
            if let Some(cb) = again.borrow().as_ref() {
                let _ = window.request_animation_frame(cb.as_ref().unchecked_ref());
            }
        }));
        if let Some(cb) = cell.borrow().as_ref() {
            self.page
                .window
                .request_animation_frame(cb.as_ref().unchecked_ref())
                .map_err(|e| format!("requestAnimationFrame failed: {e:?}"))?;
        }
        Ok(())
    }
}
