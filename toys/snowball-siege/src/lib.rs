pub mod ammo;
pub mod camera;
pub mod campaign;
pub mod chatter;
pub mod controls;
pub mod forts;
pub mod hints;
pub mod hud;
pub mod prefs;
pub mod scoring;
pub mod sim;

#[cfg(target_arch = "wasm32")]
mod app;
#[cfg(target_arch = "wasm32")]
mod scene;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    app::run().map_err(|e| JsValue::from_str(&e))
}
