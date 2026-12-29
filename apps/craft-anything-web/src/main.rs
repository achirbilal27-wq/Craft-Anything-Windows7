//! Craft Anything Web Edition: browser UI and browser-local file triage.
//!
//! Host-bound capabilities are represented through a backend API and are not assumed available.
//! Build with `trunk build --release` from apps/craft-anything-web.
//! URL query flag: `?webgl` forces WebGL2 instead of WebGPU.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

mod triage;
mod viewer;
#[cfg(target_arch = "wasm32")]
mod api;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(target_arch = "wasm32")]
fn main() {
    web::start();
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("craft-anything-web only runs in the browser: build it with `trunk build --release` in apps/craft-anything-web");
}
