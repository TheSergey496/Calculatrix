use crate::components::virtual_keyboard::overlay::{self, Bounds};
use crate::screens::CalculatorScreen;
use crate::settings::AppSettings;
use crate::state::keyboard::OverlayPurpose;
use crate::state::{KeyboardState, SessionState};
use crate::themes::ThemeState;
use dioxus::prelude::*;

#[component]
pub fn App() -> Element {
    let settings = AppSettings::default();

    let mut session = SessionState::new(&settings);
    let mut keyboard = KeyboardState::new();
    let theme = ThemeState {
        mode: use_signal(|| settings.theme),
    };

    provide_context(settings);
    provide_context(session);
    provide_context(keyboard);
    provide_context(theme);

    let theme_class = (theme.mode)().slug();
    let size_class = settings.keyboard_size.slug();
    rsx! {
        document::Stylesheet { href: asset!("/assets/styles/main.css") }
        div {
            class: "app-root {theme_class} {size_class}",
            onmounted: move |event| {
                let data = event.data();
                keyboard.set_root(data.clone());
                spawn(async move {
                    if let Ok(rect) = data.get_client_rect().await {
                        keyboard.viewport.set(Bounds {
                            x: rect.origin.x,
                            y: rect.origin.y,
                            w: rect.size.width,
                            h: rect.size.height,
                        });
                    }
                });
            },
            // The drag's move/up/leave/cancel live on the full-viewport root, not on the small
            // keyboard surface. A gesture is still *started* only by the surface's pointerdown,
            // but once started it keeps receiving events even when the finger crosses the
            // keyboard boundary (the root fills the viewport). This is what lets vertical drags
            // follow the finger through the whole transition without a pointer-capture API.
            onpointermove: move |event| {
                let point = event.client_coordinates();
                let pid = event.pointer_id();
                if let Some(mut active) = (keyboard.overlay)() {
                    if active.pointer_id == pid {
                        active.selected = overlay::hit_test(active.layout, point.x, point.y);
                        keyboard.overlay.set(Some(active));
                    }
                    return;
                }
                keyboard.pointer_move(pid, point.x, point.y);
            },
            onpointerup: move |event| {
                let point = event.client_coordinates();
                let pid = event.pointer_id();
                if let Some(active) = (keyboard.overlay)() {
                    if active.pointer_id == pid {
                        if let Some(index) = active.selected {
                            let option = active.spec.options[index];
                            match active.purpose {
                                OverlayPurpose::InsertTemplate => {
                                    session.insert_template(option.template);
                                }
                                OverlayPurpose::IndexLetter => {
                                    if let Some(letter) = option.template.chars().next() {
                                        session.set_index_letter(letter);
                                    }
                                }
                            }
                        }
                        keyboard.finish_overlay();
                    }
                    return;
                }
                keyboard.pointer_up(pid, point.x, point.y);
            },
            onpointerleave: move |event| {
                keyboard.pointer_leave(event.pointer_id());
            },
            onpointercancel: move |_| {
                keyboard.pointer_cancel();
            },
            CalculatorScreen {}
        }
    }
}
