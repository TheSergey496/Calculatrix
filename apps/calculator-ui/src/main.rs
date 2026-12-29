#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// Dioxus generates component functions that take their props struct by value; that is the
// framework's contract, not a style choice, so this pedantic lint is disabled crate-wide.
#![allow(clippy::needless_pass_by_value)]

mod app;
mod components;
mod math_layout;
mod platform;
mod screens;
mod settings;
mod state;
mod themes;

#[cfg(test)]
mod math_layout_tests;
#[cfg(test)]
mod math_layout_wrap_tests;

fn main() {
    dioxus::launch(app::App);
}
