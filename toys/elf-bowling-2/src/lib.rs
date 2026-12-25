pub mod balls;
pub mod controls;
pub mod perks;
pub mod personality;
pub mod rules;
pub mod scene;
pub mod sim;
pub mod stages;

#[cfg(target_arch = "wasm32")]
mod app;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    app::run().map_err(|e| JsValue::from_str(&e))
}
