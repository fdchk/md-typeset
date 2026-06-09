use gtk4::{self, prelude::*, Label, ScrolledWindow};
use sourceview5::prelude::*;
use crate::utils;

pub fn build_md_editor() -> (sourceview5::Buffer, sourceview5::View, ScrolledWindow, Label) {
    let mgr = sourceview5::LanguageManager::new();
    let buffer = match mgr.language("markdown") {
        Some(lang) => sourceview5::Buffer::with_language(&lang),
        None => {
            eprintln!("warning: GtkSourceView markdown language not found");
            sourceview5::Buffer::new(None)
        }
    };
    buffer.set_highlight_syntax(true);

    let view = sourceview5::View::with_buffer(&buffer);
    view.set_monospace(true);
    view.set_left_margin(8);
    view.set_right_margin(8);
    view.set_top_margin(8);
    view.set_bottom_margin(8);
    view.set_show_line_numbers(true);
    view.set_highlight_current_line(true);

    let scroll = ScrolledWindow::builder()
        .child(&view)
        .vexpand(true)
        .hexpand(true)
        .build();

    let status_label = Label::new(Some("Ln 1, Col 1"));
    status_label.set_xalign(0.0);
    status_label.add_css_class("dim-label");

    utils::update_cursor_label(&status_label, &buffer);

    (buffer, view, scroll, status_label)
}
