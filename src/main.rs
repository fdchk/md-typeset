mod app;
mod dialogs;
mod editor;
mod preview;
mod settings;
mod sheet;
mod sidebar;
mod themes;
mod utils;

use gtk4::glib;
use gtk4::prelude::*;
use std::ops::ControlFlow;
use std::sync::OnceLock;

const APP_ID: &str = "com.md-typeset.app";

static DEBUG: OnceLock<bool> = OnceLock::new();

fn main() {
    let app = gtk4::Application::builder()
        .application_id(APP_ID)
        .build();

    app.add_main_option(
        "debug",
        glib::Char::from(b'd'),
        glib::OptionFlags::NONE,
        glib::OptionArg::None,
        "Enable debug output for crosslinks and other diagnostics",
        None,
    );

    app.connect_handle_local_options(|_app, options| {
        let debug = options
            .lookup::<bool>("debug")
            .ok()
            .flatten()
            .unwrap_or(false);
        DEBUG.set(debug).ok();
        ControlFlow::Continue(())
    });

    app.connect_activate(move |app| {
        let debug = *DEBUG.get().unwrap_or(&false);
        app::build_ui(app, debug);
    });

    app.run();
}
