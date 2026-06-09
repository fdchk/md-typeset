use gtk4::{self, prelude::*, Label, ListView, ScrolledWindow, SignalListItemFactory, SingleSelection, StringList};
use sourceview5::prelude::*;
use crate::utils;

pub fn build_css_editor() -> (sourceview5::Buffer, sourceview5::View, ScrolledWindow, Label) {
    let mgr = sourceview5::LanguageManager::new();
    let buffer = match mgr.language("css") {
        Some(lang) => sourceview5::Buffer::with_language(&lang),
        None => {
            eprintln!("warning: GtkSourceView css language not found");
            sourceview5::Buffer::new(None)
        }
    };
    buffer.set_highlight_syntax(true);
    buffer.set_text(&utils::EMBEDDED_CSS);

    let view = sourceview5::View::with_buffer(&buffer);
    view.set_monospace(true);
    view.set_left_margin(8);
    view.set_right_margin(8);
    view.set_top_margin(8);
    view.set_bottom_margin(8);
    view.set_show_line_numbers(true);
    view.set_highlight_current_line(true);

    let scroll = ScrolledWindow::builder()
        .hexpand(true)
        .vexpand(true)
        .build();
    scroll.set_child(Some(&view));

    let status_label = Label::new(Some("Ln 1, Col 1"));
    status_label.set_xalign(0.0);
    status_label.add_css_class("dim-label");

    utils::update_cursor_label(&status_label, &buffer);

    (buffer, view, scroll, status_label)
}

pub fn build_themes_list(theme_metas: &[utils::ThemeMeta]) -> (SingleSelection, ListView, Vec<utils::ThemeMeta>) {
    let names: Vec<&str> = theme_metas.iter().map(|m| m.name.as_str()).collect();
    let string_list = StringList::new(&names);
    let selection = SingleSelection::new(Some(string_list));

    let factory = SignalListItemFactory::new();
    factory.connect_setup(move |_, obj| {
        let list_item = obj.downcast_ref::<gtk4::ListItem>().unwrap();
        let label = Label::new(None);
        label.set_xalign(0.0);
        label.set_margin_start(4);
        label.set_margin_end(4);
        label.set_margin_top(2);
        label.set_margin_bottom(2);
        list_item.set_child(Some(&label));
    });
    factory.connect_bind(move |_, obj| {
        let list_item = obj.downcast_ref::<gtk4::ListItem>().unwrap();
        let item = list_item.item();
        let string_obj = item.as_ref().and_then(|i| i.downcast_ref::<gtk4::StringObject>());
        if let Some(string_obj) = string_obj {
            let child = list_item.child();
            let label = child.as_ref().and_then(|c| c.downcast_ref::<Label>());
            if let Some(label) = label {
                label.set_text(&string_obj.string());
            }
        }
    });

    let list_view = ListView::builder()
        .factory(&factory)
        .single_click_activate(true)
        .build();
    list_view.set_model(Some(&selection));
    list_view.add_css_class("no-hover");

    (selection, list_view, theme_metas.to_vec())
}
