// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
mod app;
mod backend;
mod keyboard;
mod model;

use app::GloSpaceApp;
use eframe::egui;

fn native_options() -> eframe::NativeOptions {
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1_280.0, 780.0])
            .with_min_inner_size([560.0, 510.0]),
        ..Default::default()
    };

    // On Linux/Wayland a hidden surface may never receive a frame callback.
    // A blocking EGL swap can then trap the GUI thread in the driver's event
    // queue, starving winit's compositor ping handling. Retain eframe's existing
    // event-driven redraw scheduling and GloSpace's low-frequency maintenance.
    // Apply on Linux regardless of display environment variables: they can be
    // present for both Wayland and XWayland and do not identify the actual backend.
    // The X11 fallback also remains event-driven, but has no swap-interval cap.
    #[cfg(target_os = "linux")]
    {
        options.glow_options.vsync = false;
    }
    options
}

fn main() -> eframe::Result {
    // As in the other two programs: print HID reports to stderr.
    glospace_core::set_report_logging(std::env::args_os().skip(1).any(|a| a == "--trace-hid"));
    eframe::run_native(
        "GloSpace",
        native_options(),
        Box::new(|context| Ok(Box::new(GloSpaceApp::new(context)))),
    )
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    fn linux_presentation_does_not_wait_for_hidden_surface_vsync() {
        let options = super::native_options();
        assert!(!options.glow_options.vsync);
    }
}
