use gtk4::{self, glib, pango, prelude::*, FontDialog, FontDialogButton, SpinButton, Switch, ToggleButton};
use std::cell::RefCell;
use std::rc::Rc;
use crate::app::AppState;
use crate::utils;

pub struct SettingsWidgets {
    pub sync_switch: Switch,
    pub dark_light_btn: ToggleButton,
    pub dark_system_btn: ToggleButton,
    pub dark_dark_btn: ToggleButton,
    pub font_btn: FontDialogButton,
    pub font_size_spin: SpinButton,
    pub refresh_themes_btn: gtk4::Button,
    pub close_btn: gtk4::Button,
    pub md_wrap_switch: Switch,
    pub css_wrap_switch: Switch,
}

pub fn build_settings_content(
    font_css_provider: &Rc<gtk4::CssProvider>,
    state: &Rc<RefCell<AppState>>,
) -> (SettingsWidgets, gtk4::Box) {
    let outer = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .margin_start(12)
        .margin_end(12)
        .margin_top(8)
        .margin_bottom(8)
        .spacing(6)
        .build();

    let header_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(6)
        .build();
    let close_btn = gtk4::Button::from_icon_name("window-close-symbolic");
    close_btn.set_css_classes(&["flat"]);
    let title = gtk4::Label::new(Some("Settings"));
    title.add_css_class("heading");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    header_box.append(&close_btn);
    header_box.append(&title);
    outer.append(&header_box);

    let sep = gtk4::Separator::new(gtk4::Orientation::Horizontal);
    sep.set_margin_bottom(6);
    outer.append(&sep);

    let grid = gtk4::Grid::builder()
        .row_spacing(10)
        .column_spacing(12)
        .build();

    let mut row = 0;

    // ── Font family button (opens system font dialog) ───────────
    let font_label = gtk4::Label::new(Some("Font Family:"));
    font_label.set_xalign(0.0);
    font_label.set_halign(gtk4::Align::Start);
    grid.attach(&font_label, 0, row, 1, 1);
    let font_dialog = FontDialog::new();
    let font_btn = FontDialogButton::builder()
        .dialog(&font_dialog)
        .hexpand(true)
        .build();
    grid.attach(&font_btn, 1, row, 1, 1);
    row += 1;

    // ── Font size spin button ───────────────────────────────────
    let size_label = gtk4::Label::new(Some("Font Size:"));
    size_label.set_xalign(0.0);
    size_label.set_halign(gtk4::Align::Start);
    grid.attach(&size_label, 0, row, 1, 1);
    let font_size_spin = SpinButton::with_range(8.0, 48.0, 1.0);
    font_size_spin.set_value(12.0);
    font_size_spin.set_halign(gtk4::Align::Start);
    grid.attach(&font_size_spin, 1, row, 1, 1);
    row += 1;

    // ── Sync scroll ─────────────────────────────────────────────
    let sync_label = gtk4::Label::new(Some("Sync Scroll:"));
    sync_label.set_xalign(0.0);
    sync_label.set_halign(gtk4::Align::Start);
    grid.attach(&sync_label, 0, row, 1, 1);
    let sync_switch = Switch::new();
    sync_switch.set_halign(gtk4::Align::Start);
    grid.attach(&sync_switch, 1, row, 1, 1);
    row += 1;

    // ── Theme mode buttons ──────────────────────────────────────
    let dark_label = gtk4::Label::new(Some("Theme:"));
    dark_label.set_xalign(0.0);
    dark_label.set_halign(gtk4::Align::Start);
    grid.attach(&dark_label, 0, row, 1, 1);
    let dark_light_btn = ToggleButton::with_label("Light");
    let dark_system_btn = ToggleButton::with_label("System");
    let dark_dark_btn = ToggleButton::with_label("Dark");
    dark_light_btn.set_group(None::<&gtk4::ToggleButton>);
    dark_system_btn.set_group(Some(&dark_light_btn));
    dark_dark_btn.set_group(Some(&dark_light_btn));
    dark_light_btn.set_active(true);
    let dark_linked = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .halign(gtk4::Align::Start)
        .build();
    dark_linked.add_css_class("linked");
    dark_linked.append(&dark_light_btn);
    dark_linked.append(&dark_system_btn);
    dark_linked.append(&dark_dark_btn);
    grid.attach(&dark_linked, 1, row, 1, 1);
    row += 1;

    // ── MD word wrap ────────────────────────────────────────────
    let md_wrap_label = gtk4::Label::new(Some("MD Word Wrap:"));
    md_wrap_label.set_xalign(0.0);
    md_wrap_label.set_halign(gtk4::Align::Start);
    grid.attach(&md_wrap_label, 0, row, 1, 1);
    let md_wrap_switch = Switch::new();
    md_wrap_switch.set_halign(gtk4::Align::Start);
    grid.attach(&md_wrap_switch, 1, row, 1, 1);
    row += 1;

    // ── CSS word wrap ───────────────────────────────────────────
    let css_wrap_label = gtk4::Label::new(Some("CSS Word Wrap:"));
    css_wrap_label.set_xalign(0.0);
    css_wrap_label.set_halign(gtk4::Align::Start);
    grid.attach(&css_wrap_label, 0, row, 1, 1);
    let css_wrap_switch = Switch::new();
    css_wrap_switch.set_halign(gtk4::Align::Start);
    grid.attach(&css_wrap_switch, 1, row, 1, 1);

    outer.append(&grid);

    let sep2 = gtk4::Separator::new(gtk4::Orientation::Horizontal);
    sep2.set_margin_top(4);
    sep2.set_margin_bottom(4);
    outer.append(&sep2);
    let refresh_btn = gtk4::Button::with_label("Refresh Theme List");
    refresh_btn.set_halign(gtk4::Align::Center);
    refresh_btn.set_margin_top(4);
    outer.append(&refresh_btn);

    // ── Font dialog button handler (syncs size from dialog to spin) ──
    let provider_font = font_css_provider.clone();
    let font_state = state.clone();
    let font_spin = font_size_spin.clone();
    font_btn.connect_font_desc_notify(move |btn| {
        let (family, dialog_sz) = match btn.font_desc() {
            Some(fd) => (
                fd.family().map(|s| s.to_string()).unwrap_or_else(|| "monospace".to_string()),
                fd.size() / pango::SCALE,
            ),
            None => ("monospace".to_string(), font_spin.value() as i32),
        };
        let size_pt = if (8..=48).contains(&dialog_sz) {
            font_spin.set_value(dialog_sz as f64);
            dialog_sz
        } else {
            font_spin.value() as i32
        };
        let css = utils::build_font_css(&family, size_pt);
        provider_font.load_from_string(&css);
        let mut fd = font_state.borrow().settings_font_desc.clone().unwrap_or_else(|| {
            let mut d = pango::FontDescription::new();
            d.set_family("monospace");
            d
        });
        fd.set_family(&family);
        fd.set_size(size_pt * pango::SCALE);
        font_state.borrow_mut().settings_font_desc = Some(fd);
    });

    // ── Font size spinner handler ────────────────────────────────────
    let provider_size = font_css_provider.clone();
    let size_state = state.clone();
    font_size_spin.connect_value_changed(move |spin| {
        let size_pt = spin.value() as i32;
        let mut fd = size_state.borrow().settings_font_desc.clone().unwrap_or_else(|| {
            let mut d = pango::FontDescription::new();
            d.set_family("monospace");
            d
        });
        let family = fd.family().unwrap_or_else(|| glib::GString::from("monospace")).to_string();
        fd.set_size(size_pt * pango::SCALE);
        let css = utils::build_font_css(&family, size_pt);
        provider_size.load_from_string(&css);
        size_state.borrow_mut().settings_font_desc = Some(fd);
    });

    // ── Sync scroll switch handler ───────────────────────────────────
    let sync_scroll_state = state.clone();
    sync_switch.connect_state_set(move |_, active| {
        sync_scroll_state.borrow_mut().sync_scroll_enabled = active;
        glib::Propagation::Proceed
    });

    (SettingsWidgets { sync_switch, dark_light_btn, dark_system_btn, dark_dark_btn, font_btn, font_size_spin, refresh_themes_btn: refresh_btn, close_btn, md_wrap_switch, css_wrap_switch }, outer)
}
