use gtk4::{self, gio, glib, pango, prelude::*,
           Application, ApplicationWindow,
           HeaderBar, Label, MenuButton,
           Paned, PopoverMenu,
           SingleSelection, TreeListModel,
           Box as GtkBox,};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use sourceview5::prelude::BufferExt;
use webkit6::prelude::*;
use webkit6::{NavigationPolicyDecision, PolicyDecisionType};

use crate::dialogs;
use crate::{editor, preview, settings, sheet, sidebar, themes, utils};

use settings::SettingsWidgets;

pub struct AppState {
    pub current_file: Option<gio::File>,
    pub current_file_path: Option<PathBuf>,
    pub loaded_css: String,
    pub current_base_theme: String,
    pub dirty_paths: HashSet<PathBuf>,
    pub dirty_content: HashMap<PathBuf, String>,
    pub path_labels: HashMap<PathBuf, Label>,
    pub settings_font_desc: Option<pango::FontDescription>,
    pub sync_scroll_enabled: bool,
    pub is_syncing: bool,
    pub debounce_md: Option<glib::SourceId>,
    pub debounce_css: Option<glib::SourceId>,
    pub debounce_scroll: Option<glib::SourceId>,
    pub suppress_dirty: bool,
    pub theme_metas: Vec<utils::ThemeMeta>,
    pub md_wrap_enabled: bool,
    pub css_wrap_enabled: bool,
    pub debug: bool,
    pub untitled_dirty: bool,
}

impl AppState {
    pub fn new(debug: bool) -> Self {
        Self {
            current_file: None,
            current_file_path: None,
            loaded_css: utils::EMBEDDED_CSS.to_string(),
            current_base_theme: "github-markdown".to_string(),
            dirty_paths: HashSet::new(),
            dirty_content: HashMap::new(),
            path_labels: HashMap::new(),
            settings_font_desc: None,
            sync_scroll_enabled: false,
            is_syncing: false,
            debounce_md: None,
            debounce_css: None,
            debounce_scroll: None,
            suppress_dirty: false,
            theme_metas: Vec::new(),
            md_wrap_enabled: true,
            css_wrap_enabled: true,
            debug,
            untitled_dirty: false,
        }
    }
}

fn load_file_into_editor(
    state: &Rc<RefCell<AppState>>,
    buffer: &sourceview5::Buffer,
    path: PathBuf,
    webview: &webkit6::WebView,
    md_view: &sourceview5::View,
) {
    let prev_path = state.borrow().current_file_path.clone();
    if let Some(ref prev_path) = prev_path {
        if state.borrow().dirty_paths.contains(prev_path) {
            let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
            state.borrow_mut().dirty_content.insert(prev_path.clone(), text.to_string());
        }
    }

    let content = state.borrow().dirty_content.get(&path)
        .cloned()
        .or_else(|| std::fs::read_to_string(&path).map_err(|e| eprintln!("Failed to read {path:?}: {e}")).ok())
        .unwrap_or_default();

    state.borrow_mut().suppress_dirty = true;
    buffer.set_text(&content);
    state.borrow_mut().suppress_dirty = false;
    state.borrow_mut().untitled_dirty = false;
    state.borrow_mut().current_file = Some(gio::File::for_path(&path));
    state.borrow_mut().current_file_path = Some(path);

    let md_text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    let css_text = state.borrow().loaded_css.clone();
    let html = utils::build_html(&md_text, &css_text);
    let base = utils::get_base_uri(&state.borrow().current_file_path);
    if let Some(ref base_uri) = base {
        webview.load_alternate_html(&html, base_uri, Some(base_uri));
    } else {
        webview.load_html(&html, None::<&str>);
    }

    md_view.grab_focus();
}

fn save_config_from_ui(
    state: &Rc<RefCell<AppState>>,
    dark_light: &gtk4::ToggleButton,
    dark_system: &gtk4::ToggleButton,
    sync_switch: &gtk4::Switch,
    md_wrap_switch: &gtk4::Switch,
    css_wrap_switch: &gtk4::Switch,
    font_btn: &gtk4::FontDialogButton,
    font_size_spin: &gtk4::SpinButton,
    themes_selection: &gtk4::SingleSelection,
) {
    let selected = themes_selection.selected();
    let theme = state.borrow().theme_metas.get(selected as usize).map(|m| m.id.clone()).unwrap_or_default();
    let theme_mode = if dark_light.is_active() {
        utils::ThemeMode::Light
    } else if dark_system.is_active() {
        utils::ThemeMode::System
    } else {
        utils::ThemeMode::Dark
    };
    let family = font_btn.font_desc()
        .and_then(|fd| fd.family())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "monospace".to_string());
    let size = font_size_spin.value() as i32;
    utils::save_config(&utils::AppConfig {
        theme_mode,
        sync_scroll: sync_switch.is_active(),
        font_family: family,
        font_size: size,
        theme,
        md_wrap: md_wrap_switch.is_active(),
        css_wrap: css_wrap_switch.is_active(),
    });
}

fn apply_theme_mode(
    mode: utils::ThemeMode,
    md_buffer: &sourceview5::Buffer,
    css_buffer: &sourceview5::Buffer,
    system_dark: bool,
) {
    let (prefer_dark, scheme_name) = match mode {
        utils::ThemeMode::Light => (false, None),
        utils::ThemeMode::System => (system_dark, if system_dark { Some("oblivion") } else { None }),
        utils::ThemeMode::Dark => (true, Some("oblivion")),
    };
    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(prefer_dark);
    }
    let scheme = scheme_name.and_then(|name| {
        sourceview5::StyleSchemeManager::new().scheme(name)
    });
    md_buffer.set_style_scheme(scheme.as_ref());
    css_buffer.set_style_scheme(scheme.as_ref());
}

fn setup_sync_scroll(
    state: &Rc<RefCell<AppState>>,
    md_scroll: &gtk4::ScrolledWindow,
    user_content: &webkit6::UserContentManager,
    webview: &webkit6::WebView,
) {
    let preview_state = state.clone();
    let preview_adj = md_scroll.vadjustment();
    user_content.connect_script_message_received(Some("scrollsync"), move |_, value: &webkit6::javascriptcore::Value| {
        if preview_state.borrow().is_syncing || !preview_state.borrow().sync_scroll_enabled {
            return;
        }
        let fraction = value.to_double();
        let upper = preview_adj.upper() - preview_adj.page_size();
        if upper > 0.0 {
            preview_state.borrow_mut().is_syncing = true;
            preview_adj.set_value(fraction * upper);
            preview_state.borrow_mut().is_syncing = false;
        }
    });

    let editor_state = state.clone();
    let editor_webview = webview.clone();
    md_scroll.vadjustment().connect_value_changed(move |adj| {
        if editor_state.borrow().is_syncing || !editor_state.borrow().sync_scroll_enabled {
            return;
        }
        if let Some(id) = editor_state.borrow_mut().debounce_scroll.take() {
            id.remove();
        }
        let upper = adj.upper() - adj.page_size();
        if upper <= 0.0 { return; }
        let fraction = adj.value() / upper;
        let js = format!(
            "window.scrollTo(0, {} * (document.documentElement.scrollHeight - window.innerHeight))",
            fraction
        );
        let wv = editor_webview.clone();
        let debounce_state = editor_state.clone();
        let sync_state = editor_state.clone();
        let sid = glib::timeout_add_local_once(
            std::time::Duration::from_millis(30),
            move || {
                sync_state.borrow_mut().is_syncing = true;
                let sync_cb = sync_state.clone();
                let debounce_cb = debounce_state.clone();
                wv.evaluate_javascript(
                    &js,
                    None,
                    None,
                    None::<&gio::Cancellable>,
                    move |_| {
                        sync_cb.borrow_mut().is_syncing = false;
                        debounce_cb.borrow_mut().debounce_scroll = None;
                    },
                );
            },
        );
        editor_state.borrow_mut().debounce_scroll = Some(sid);
    });
}

fn setup_theme_handling(
    themes_list_view: &gtk4::ListView,
    state: &Rc<RefCell<AppState>>,
    css_buffer: &sourceview5::Buffer,
    webview: &webkit6::WebView,
    md_buffer: &sourceview5::Buffer,
) {
    let theme_state = state.clone();
    let theme_css = css_buffer.clone();
    let theme_wv = webview.clone();
    let theme_md = md_buffer.clone();
    themes_list_view.connect_activate(move |_lv, position| {
        let meta = {
            let metas = theme_state.borrow();
            metas.theme_metas.get(position as usize).cloned().unwrap_or_default()
        };
        if meta.id.is_empty() { return; }
        let content = utils::load_theme_css(&meta);
        theme_state.borrow_mut().loaded_css = content.clone();
        theme_state.borrow_mut().current_base_theme = meta.id;
        theme_css.set_text(&content);
        let md_text = theme_md.text(&theme_md.start_iter(), &theme_md.end_iter(), false);
        let base = utils::get_base_uri(&theme_state.borrow().current_file_path);
        let html = utils::build_html(&md_text, &content);
        theme_wv.load_html(&html, base.as_deref());
    });
}

fn setup_md_preview_debounce(
    state: &Rc<RefCell<AppState>>,
    md_buffer: &sourceview5::Buffer,
    webview: &webkit6::WebView,
    window: &ApplicationWindow,
) {
    let md_debounce_state = state.clone();
    let md_debounce_wv = webview.clone();
    let md_debounce_win = window.downgrade();
    md_buffer.connect_changed(move |buf| {
        if md_debounce_state.borrow().suppress_dirty {
            return;
        }

        if let Some(id) = md_debounce_state.borrow_mut().debounce_md.take() {
            id.remove();
        }

        let text = buf.text(&buf.start_iter(), &buf.end_iter(), false).to_string();

        let (current_path, is_dirty, path_label) = {
            let s = md_debounce_state.borrow();
            let path = s.current_file_path.clone();
            let dirty = path.as_ref().map(|p| s.dirty_paths.contains(p)).unwrap_or(false);
            let label = path.as_ref().and_then(|p| s.path_labels.get(p)).cloned();
            (path, dirty, label)
        };

        if let Some(ref path) = current_path {
            if !is_dirty {
                md_debounce_state.borrow_mut().dirty_paths.insert(path.clone());
                if let Some(ref label) = path_label {
                    if let Some(bname) = path.file_name().and_then(|s| s.to_str()) {
                        utils::set_label_dirty(label, bname, true);
                    }
                }
            }
            md_debounce_state.borrow_mut().dirty_content.insert(path.clone(), text.clone());
        } else if !text.is_empty() {
            md_debounce_state.borrow_mut().untitled_dirty = true;
        }

        if let Some(w) = md_debounce_win.upgrade() {
            let name = current_path.as_ref()
                .and_then(|p| p.file_name().and_then(|s| s.to_str()))
                .unwrap_or("untitled").to_owned();
            w.set_title(Some(&format!("{}{} — md-typeset",
                if is_dirty { "*" } else { "" }, name)));
        }

        let wv = md_debounce_wv.clone();
        let debounce_state = md_debounce_state.clone();
        let sid = glib::timeout_add_local_once(
            std::time::Duration::from_millis(200),
            move || {
                let js = utils::build_incremental_js(&text, None);
                wv.evaluate_javascript(&js, None, None, None::<&gio::Cancellable>, |_| {});
                debounce_state.borrow_mut().debounce_md = None;
            },
        );
        md_debounce_state.borrow_mut().debounce_md = Some(sid);
    });
}

fn setup_css_preview_debounce(
    state: &Rc<RefCell<AppState>>,
    css_buffer: &sourceview5::Buffer,
    webview: &webkit6::WebView,
    md_buffer: &sourceview5::Buffer,
) {
    let css_debounce_state = state.clone();
    let css_debounce_wv = webview.clone();
    let css_debounce_md = md_buffer.clone();
    css_buffer.connect_changed(move |buf| {
        let css_text =
            buf.text(&buf.start_iter(), &buf.end_iter(), false).to_string();
        let wv = css_debounce_wv.clone();
        let md = css_debounce_md.clone();
        let debounce_state = css_debounce_state.clone();
        if let Some(id) = debounce_state.borrow_mut().debounce_css.take() {
            id.remove();
        }
        let inner = css_debounce_state.clone();
        let sid = glib::timeout_add_local_once(
            std::time::Duration::from_millis(200),
            move || {
                inner.borrow_mut().loaded_css = css_text.clone();
                let md_text = md.text(&md.start_iter(), &md.end_iter(), false);
                let js = utils::build_incremental_js(&md_text, Some(&css_text));
                wv.evaluate_javascript(&js, None, None, None::<&gio::Cancellable>, |_| {});
                debounce_state.borrow_mut().debounce_css = None;
            },
        );
        css_debounce_state.borrow_mut().debounce_css = Some(sid);
    });
}

fn setup_sidebar_activation(
    sidebar_list: &gtk4::ListView,
    state: &Rc<RefCell<AppState>>,
    md_buffer: &sourceview5::Buffer,
    webview: &webkit6::WebView,
    md_view: &sourceview5::View,
) {
    let sidebar_state = state.clone();
    let sidebar_md = md_buffer.clone();
    let sidebar_wv = webview.clone();
    let sidebar_mv = md_view.clone();
    sidebar_list.connect_activate(move |lv, pos| {
        let model = match lv.model() {
            Some(m) => m,
            None => return,
        };
        let item = match model.item(pos) {
            Some(i) => i,
            None => return,
        };
        let row = match item.downcast_ref::<gtk4::TreeListRow>() {
            Some(r) => r,
            None => return,
        };
        let item_owned = row.item();
        let file = match item_owned.as_ref().and_then(|i| i.downcast_ref::<gio::File>()) {
            Some(f) => f,
            None => return,
        };
        let path = match file.path() {
            Some(p) => p,
            None => return,
        };
        let ft = file.query_file_type(gio::FileQueryInfoFlags::NONE, gio::Cancellable::NONE);
        if ft == gio::FileType::Directory {
            row.set_expanded(!row.is_expanded());
            return;
        }
        if path.extension().map(|e| e == "md" || e == "markdown").unwrap_or(false) {
            load_file_into_editor(&sidebar_state, &sidebar_md, path, &sidebar_wv, &sidebar_mv);
        } else {
            let _ = gio::AppInfo::launch_default_for_uri(
                &file.uri(),
                Option::<&gio::AppLaunchContext>::None,
            );
        }
    });
}

fn setup_cross_link_handler(
    state: &Rc<RefCell<AppState>>,
    md_buffer: &sourceview5::Buffer,
    webview: &webkit6::WebView,
    md_view: &sourceview5::View,
) {
    let crosslink_state = state.clone();
    let crosslink_md = md_buffer.clone();
    let crosslink_wv = webview.clone();
    let crosslink_mv = md_view.clone();
    webview.connect_decide_policy(move |_, decision, policy_type| {
        if policy_type != PolicyDecisionType::NavigationAction {
            return false;
        }
        let nav_decision = match decision.downcast_ref::<NavigationPolicyDecision>() {
            Some(nd) => nd,
            None => return false,
        };
        let mut nav_action = match nav_decision.navigation_action() {
            Some(na) => na,
            None => return false,
        };
        let request = match nav_action.request() {
            Some(r) => r,
            None => return false,
        };
        let uri_str = match request.uri() {
            Some(u) => u.to_string(),
            None => return false,
        };
        if crosslink_state.borrow().debug {
            eprintln!("[crosslink] decide_policy: type={policy_type:?}, uri={uri_str}");
        }
        let uri_path = uri_str.split('#').next().unwrap_or(&uri_str);
        let uri_path = uri_path.split('?').next().unwrap_or(uri_path);
        if uri_path.ends_with(".md") || uri_path.ends_with(".markdown") {
            decision.ignore();
            let cur_path = crosslink_state.borrow().current_file_path.clone();
            let target = if let Some(path_str) = uri_str.strip_prefix("file://") {
                PathBuf::from(path_str)
            } else {
                if let Some(cp) = cur_path {
                    cp.parent().unwrap_or(&cp).join(&uri_str)
                } else {
                    return true;
                }
            };
            if crosslink_state.borrow().debug {
                eprintln!("[crosslink] target={target:?}, exists={}", target.exists());
            }
            if target.exists() {
                let buf = crosslink_md.clone();
                let link_state = crosslink_state.clone();
                let wv = crosslink_wv.clone();
                let mv = crosslink_mv.clone();
                glib::idle_add_local_once(move || {
                    load_file_into_editor(&link_state, &buf, target, &wv, &mv);
                });
            }
            return true;
        }
        if uri_str.starts_with("http://") || uri_str.starts_with("https://") {
            decision.ignore();
            let _ = gio::AppInfo::launch_default_for_uri(
                &uri_str,
                Option::<&gio::AppLaunchContext>::None,
            );
            return true;
        }
        false
    });
}

fn setup_close_handling(
    state: &Rc<RefCell<AppState>>,
    sheet: &sheet::SlideDownSheet,
    themes_selection: &gtk4::SingleSelection,
    dark_light_btn: &gtk4::ToggleButton,
    dark_system_btn: &gtk4::ToggleButton,
    sync_switch: &gtk4::Switch,
    md_wrap_switch: &gtk4::Switch,
    css_wrap_switch: &gtk4::Switch,
    font_btn: &gtk4::FontDialogButton,
    font_size_spin: &gtk4::SpinButton,
    window: &ApplicationWindow,
) {
    let sheet = sheet.clone();

    let warning_box = GtkBox::builder()
        .orientation(gtk4::Orientation::Vertical)
        .margin_start(16)
        .margin_end(16)
        .margin_top(12)
        .margin_bottom(12)
        .spacing(8)
        .build();
    warning_box.add_css_class("warning-banner");

    let warning_heading = gtk4::Label::new(Some("Unsaved Changes"));
    warning_heading.add_css_class("heading");
    warning_heading.set_xalign(0.0);
    warning_box.append(&warning_heading);

    let warning_detail = gtk4::Label::new(Some("There are unsaved files. Discard changes and quit?"));
    warning_detail.set_xalign(0.0);
    warning_detail.set_wrap(true);
    warning_box.append(&warning_detail);

    let warning_button_box = GtkBox::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .halign(gtk4::Align::End)
        .spacing(6)
        .build();
    let discard_btn = gtk4::Button::with_label("Discard");
    discard_btn.add_css_class("destructive-action");
    let cancel_btn = gtk4::Button::with_label("Cancel");
    warning_button_box.append(&discard_btn);
    warning_button_box.append(&cancel_btn);
    warning_box.append(&warning_button_box);

    let close_state = state.clone();
    let close_dark_light = dark_light_btn.clone();
    let close_dark_sys = dark_system_btn.clone();
    let close_sync = sync_switch.clone();
    let close_md_wrap = md_wrap_switch.clone();
    let close_css_wrap = css_wrap_switch.clone();
    let close_font_btn = font_btn.clone();
    let close_font_size = font_size_spin.clone();
    let close_theme_sel = themes_selection.clone();
    let close_sheet = sheet.clone();
    let close_warning = warning_box.clone();
    window.connect_close_request(move |_win| {
        let s = close_state.borrow();
        let has_dirty = !s.dirty_paths.is_empty() || s.untitled_dirty;
        drop(s);
        if has_dirty {
            close_sheet.set_content(&close_warning);
            close_sheet.show();
            glib::Propagation::Stop
        } else {
            save_config_from_ui(&close_state, &close_dark_light, &close_dark_sys, &close_sync, &close_md_wrap, &close_css_wrap, &close_font_btn, &close_font_size, &close_theme_sel);
            glib::Propagation::Proceed
        }
    });

    let discard_state = state.clone();
    let discard_sheet = sheet.clone();
    let discard_dark_light = dark_light_btn.clone();
    let discard_dark_sys = dark_system_btn.clone();
    let discard_sync = sync_switch.clone();
    let discard_md_wrap = md_wrap_switch.clone();
    let discard_css_wrap = css_wrap_switch.clone();
    let discard_font_btn = font_btn.clone();
    let discard_font_size = font_size_spin.clone();
    let discard_theme_sel = themes_selection.clone();
    let discard_win = window.downgrade();
    discard_btn.connect_clicked(move |_| {
        discard_sheet.hide();
        save_config_from_ui(&discard_state, &discard_dark_light, &discard_dark_sys, &discard_sync, &discard_md_wrap, &discard_css_wrap, &discard_font_btn, &discard_font_size, &discard_theme_sel);
        discard_state.borrow_mut().dirty_paths.clear();
        discard_state.borrow_mut().untitled_dirty = false;
        if let Some(w) = discard_win.upgrade() {
            w.close();
        }
    });

    let cancel_sheet = sheet.clone();
    cancel_btn.connect_clicked(move |_| {
        cancel_sheet.hide();
    });

    let esc_sheet = sheet.clone();
    let esc_controller = gtk4::EventControllerKey::new();
    esc_controller.connect_key_pressed(move |_, key, _mods, _| {
        if key == gtk4::gdk::Key::Escape && esc_sheet.is_visible() {
            esc_sheet.hide();
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    window.add_controller(esc_controller);
}

fn build_layout(
    file_tree_scroll: &gtk4::ScrolledWindow,
    themes_list_view: &gtk4::ListView,
    css_scroll: &gtk4::ScrolledWindow,
    md_scroll: &gtk4::ScrolledWindow,
    preview_scroll: &gtk4::ScrolledWindow,
    status_label: &gtk4::Label,
    css_status_label: &gtk4::Label,
) -> (sheet::SlideDownSheet, gtk4::Overlay, gtk4::Paned, gtk4::Paned, gtk4::Paned) {
    let themes_vbox = GtkBox::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    themes_vbox.append(&utils::make_pane_header("applications-graphics-symbolic", "Themes"));
    themes_vbox.append(themes_list_view);

    let css_box = GtkBox::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    css_box.append(&utils::make_pane_header("accessories-text-editor-symbolic", "CSS Editor"));
    css_box.append(css_scroll);

    let md_wrapper = GtkBox::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    md_wrapper.append(&utils::make_pane_header("text-x-generic-symbolic", "Markdown"));
    md_wrapper.append(md_scroll);

    let preview_wrapper = GtkBox::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    preview_wrapper.append(&utils::make_pane_header("video-display-symbolic", "Preview"));
    preview_wrapper.append(preview_scroll);

    file_tree_scroll.set_width_request(200);
    md_wrapper.set_width_request(200);
    themes_vbox.set_width_request(200);
    css_box.set_width_request(200);
    preview_wrapper.set_width_request(300);

    let top_paned = Paned::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .position(250)
        .hexpand(true)
        .vexpand(true)
        .build();
    top_paned.set_start_child(Some(file_tree_scroll));
    top_paned.set_end_child(Some(&md_wrapper));
    top_paned.set_shrink_start_child(false);
    top_paned.set_shrink_end_child(false);
    top_paned.set_resize_start_child(false);
    top_paned.set_height_request(150);

    let bottom_paned = Paned::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .position(250)
        .hexpand(true)
        .vexpand(true)
        .build();
    bottom_paned.set_start_child(Some(&themes_vbox));
    bottom_paned.set_end_child(Some(&css_box));
    bottom_paned.set_shrink_start_child(false);
    bottom_paned.set_shrink_end_child(false);
    bottom_paned.set_resize_start_child(false);
    bottom_paned.set_height_request(150);

    let mid_paned = Paned::builder()
        .orientation(gtk4::Orientation::Vertical)
        .position(500)
        .hexpand(true)
        .vexpand(true)
        .build();
    mid_paned.set_start_child(Some(&top_paned));
    mid_paned.set_end_child(Some(&bottom_paned));
    mid_paned.set_shrink_start_child(false);
    mid_paned.set_shrink_end_child(false);

    let btm_p = bottom_paned.clone();
    top_paned.connect_position_notify(move |paned| {
        btm_p.set_position(paned.position());
    });

    let outer_paned = Paned::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .position(750)
        .hexpand(true)
        .vexpand(true)
        .build();
    outer_paned.set_start_child(Some(&mid_paned));
    outer_paned.set_end_child(Some(&preview_wrapper));
    outer_paned.set_shrink_start_child(false);
    outer_paned.set_shrink_end_child(false);
    outer_paned.set_resize_start_child(false);

    let main_vbox = GtkBox::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    main_vbox.append(&outer_paned);

    let status_bar = GtkBox::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .margin_start(6)
        .margin_end(6)
        .margin_top(2)
        .margin_bottom(2)
        .build();
    status_bar.append(status_label);
    let spacer = GtkBox::builder().hexpand(true).build();
    status_bar.append(&spacer);
    css_status_label.set_halign(gtk4::Align::End);
    status_bar.append(css_status_label);
    main_vbox.append(&status_bar);

    let (sheet, overlay) = sheet::SlideDownSheet::new();
    overlay.set_child(Some(&main_vbox));

    let cos_sheet = sheet.clone();
    let cos_gesture = gtk4::GestureClick::new();
    cos_gesture.set_propagation_phase(gtk4::PropagationPhase::Capture);
    cos_gesture.connect_pressed(move |_, _, x, y| {
        if !cos_sheet.is_visible() { return; }
        if !cos_sheet.is_point_inside(x, y) {
            cos_sheet.hide();
        }
    });
    overlay.add_controller(cos_gesture);

    (sheet, overlay, outer_paned, top_paned, bottom_paned)
}

fn setup_headerbar() -> gtk4::HeaderBar {
    let headerbar = HeaderBar::new();

    let hamburger_menu = gio::Menu::new();
    hamburger_menu.append(Some("New File"), Some("win.new-file"));
    hamburger_menu.append(Some("Open Markdown…"), Some("win.open-markdown"));
    hamburger_menu.append(Some("Open Folder…"), Some("win.open-folder"));
    hamburger_menu.append(Some("Save"), Some("win.save"));
    hamburger_menu.append(Some("Save As…"), Some("win.save-as"));
    hamburger_menu.append(Some("Save CSS As…"), Some("win.save-css-as"));
    hamburger_menu.append(Some("Print…"), Some("win.print"));
    hamburger_menu.append(Some("Settings…"), Some("win.settings"));
    hamburger_menu.append(Some("Quit"), Some("win.quit"));

    let hamburger = MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .tooltip_text("Menu")
        .popover(&PopoverMenu::from_model(Some(&hamburger_menu)))
        .build();
    headerbar.pack_start(&hamburger);

    headerbar
}

fn setup_sidebar_toggle(
    headerbar: &gtk4::HeaderBar,
    top_paned: &gtk4::Paned,
    bottom_paned: &gtk4::Paned,
) {
    let toggle = gtk4::ToggleButton::builder()
        .icon_name("pan-end-symbolic")
        .tooltip_text("Toggle sidebar panels")
        .active(true)
        .build();
    let top = top_paned.clone();
    let bottom = bottom_paned.clone();
    toggle.connect_toggled(move |btn| {
        let visible = btn.is_active();
        if let Some(child) = top.start_child() {
            child.set_visible(visible);
        }
        if let Some(child) = bottom.start_child() {
            child.set_visible(visible);
        }
        btn.set_icon_name(if visible { "pan-start-symbolic" } else { "pan-end-symbolic" });
    });

    headerbar.pack_start(&toggle);
}

fn setup_actions(
    state: &Rc<RefCell<AppState>>,
    window: &ApplicationWindow,
    md_buffer: &sourceview5::Buffer,
    webview: &webkit6::WebView,
    md_view: &sourceview5::View,
    sidebar_list: &gtk4::ListView,
    file_placeholder: &gtk4::Label,
    css_buffer: &sourceview5::Buffer,
    sheet: &sheet::SlideDownSheet,
    settings_content: &GtkBox,
    settings_close_btn: &gtk4::Button,
) {
    // ── New File ─────────────────────────────────────────────────────
    let act_new_file = gio::SimpleAction::new("new-file", None);
    let new_file_state = state.clone();
    let new_file_buffer = md_buffer.clone();
    let new_file_window = window.downgrade();
    let new_file_view = md_view.clone();
    act_new_file.connect_activate(move |_, _| {
        new_file_state.borrow_mut().suppress_dirty = true;
        new_file_buffer.set_text("");
        new_file_state.borrow_mut().suppress_dirty = false;
        new_file_state.borrow_mut().current_file = None;
        new_file_state.borrow_mut().current_file_path = None;
        new_file_state.borrow_mut().dirty_paths.clear();
        new_file_state.borrow_mut().untitled_dirty = false;
        new_file_view.grab_focus();
        if let Some(w) = new_file_window.upgrade() {
            w.set_title(Some("untitled — md-typeset"));
        }
    });
    window.add_action(&act_new_file);

    // ── Open Markdown ────────────────────────────────────────────────
    let act_open_md = gio::SimpleAction::new("open-markdown", None);
    let open_md_state = state.clone();
    let open_md_buffer = md_buffer.clone();
    let open_md_webview = webview.clone();
    let open_md_window = window.downgrade();
    let open_md_view = md_view.clone();
    act_open_md.connect_activate(move |_, _| {
        let win = match open_md_window.upgrade() {
            Some(w) => w,
            None => return,
        };
        dialogs::open_file_dialog(&win, "Open Markdown File", {
            let buf = open_md_buffer.clone();
            let om = open_md_state.clone();
            let wv = open_md_webview.clone();
            let w = open_md_window.clone();
            let mv = open_md_view.clone();
            move |result| {
                if let Ok(file) = result {
                    if let Some(path) = file.path() {
                        let file_name = path.file_name()
                            .and_then(|s| s.to_str())
                            .map(|s| s.to_owned())
                            .unwrap_or_else(|| "untitled".to_string());
                        load_file_into_editor(&om, &buf, path, &wv, &mv);
                        if let Some(win) = w.upgrade() {
                            win.set_title(Some(&format!("{} — md-typeset", file_name)));
                        }
                    }
                }
            }
        });
    });
    window.add_action(&act_open_md);

    // ── Open Folder ──────────────────────────────────────────────────
    let act_open_folder = gio::SimpleAction::new("open-folder", None);
    let folder_list_view = sidebar_list.clone();
    let folder_window = window.downgrade();
    let folder_placeholder = file_placeholder.clone();
    let folder_state = state.clone();
    let folder_buffer = md_buffer.clone();
    let folder_webview = webview.clone();
    let folder_md_view = md_view.clone();
    act_open_folder.connect_activate(move |_, _| {
        let win = match folder_window.upgrade() {
            Some(w) => w,
            None => return,
        };
        let dialog = gtk4::FileDialog::builder()
            .title("Open Folder")
            .accept_label("Open")
            .build();
        let lv = folder_list_view.clone();
        let fp = folder_placeholder.clone();
        let folder_state = folder_state.clone();
        let folder_buffer = folder_buffer.clone();
        let folder_webview = folder_webview.clone();
        let folder_md_view = folder_md_view.clone();
        let folder_weak = folder_window.clone();
        dialog.select_folder(Some(&win), None::<&gio::Cancellable>, move |result| {
            if let Ok(folder_file) = result {
                let root_store = gio::ListStore::new::<gio::File>();
                root_store.append(&folder_file);
                let create_func = move |item: &glib::Object| -> Option<gio::ListModel> {
                    let file = item.downcast_ref::<gio::File>()?;
                    let ft = file.query_file_type(
                        gio::FileQueryInfoFlags::NONE,
                        gio::Cancellable::NONE,
                    );
                    if ft == gio::FileType::Directory {
                        let child = utils::populate_list_store(file);
                        Some(child.upcast::<gio::ListModel>())
                    } else {
                        None
                    }
                };
                let tree_model =
                    TreeListModel::new(root_store, false, false, create_func);
                if let Some(root_item) = tree_model.item(0) {
                    if let Some(root_row) = root_item.downcast_ref::<gtk4::TreeListRow>() {
                        root_row.set_expanded(true);
                    }
                }
                let selection = SingleSelection::new(Some(tree_model));
                lv.set_model(Some(&selection));
                fp.set_visible(false);

                if let Some(folder_path) = folder_file.path() {
                    let mut entries: Vec<_> = std::fs::read_dir(&folder_path)
                        .ok()
                        .into_iter()
                        .flatten()
                        .filter_map(|e| e.ok())
                        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
                        .collect();
                    entries.sort_by_key(|e| {
                        let name = e.file_name().to_ascii_lowercase();
                        let is_readme = name == "readme.md";
                        (!is_readme, name)
                    });
                    if let Some(entry) = entries.into_iter().find(|e| {
                        e.path().extension().is_some_and(|ext| ext == "md" || ext == "markdown")
                    }) {
                        let path = entry.path();
                        load_file_into_editor(
                            &folder_state, &folder_buffer, path.clone(),
                            &folder_webview, &folder_md_view,
                        );
                        if let Some(w) = folder_weak.upgrade() {
                            if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                                w.set_title(Some(&format!("{} — md-typeset", name)));
                            }
                        }
                    }
                }
            }
        });
    });
    window.add_action(&act_open_folder);

    // ── Save ─────────────────────────────────────────────────────────
    let act_save = gio::SimpleAction::new("save", None);
    let save_state = state.clone();
    let save_buffer = md_buffer.clone();
    let save_window = window.downgrade();
    act_save.connect_activate(move |_, _| {
        let file = save_state.borrow().current_file.clone();
        if let Some(f) = file {
            if let Some(path) = f.path() {
                let content = save_buffer.text(&save_buffer.start_iter(), &save_buffer.end_iter(), false);
                if let Err(e) = std::fs::write(&path, &*content) {
                    eprintln!("Save error: {e}");
                } else {
                    let removed = save_state.borrow_mut().dirty_paths.remove(&path);
                    save_state.borrow_mut().dirty_content.remove(&path);
                    if removed {
                        if let Some(label) = save_state.borrow().path_labels.get(&path) {
                            if let Some(bname) = path.file_name().and_then(|s| s.to_str()) {
                                utils::set_label_dirty(label, bname, false);
                            }
                        }
                    }
                    if let Some(w) = save_window.upgrade() {
                        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("untitled");
                        w.set_title(Some(&format!("{} — md-typeset", name)));
                    }
                }
            }
        }
    });
    window.add_action(&act_save);

    // ── Save As ──────────────────────────────────────────────────────
    let act_save_as = gio::SimpleAction::new("save-as", None);
    let save_as_state = state.clone();
    let save_as_buffer = md_buffer.clone();
    let save_as_window = window.downgrade();
    act_save_as.connect_activate(move |_, _| {
        let win = match save_as_window.upgrade() {
            Some(w) => w,
            None => return,
        };
        dialogs::save_file_dialog(&win, "Save Markdown As", {
            let buf = save_as_buffer.clone();
            let sa = save_as_state.clone();
            move |result| {
                if let Ok(file) = result {
                    if let Some(path) = file.path() {
                        let content =
                            buf.text(&buf.start_iter(), &buf.end_iter(), false);
                        if let Err(e) = std::fs::write(&path, &*content) {
                            eprintln!("Save As error: {e}");
                        } else {
                            if let Some(old_path) = sa.borrow().current_file_path.as_ref() {
                                sa.borrow_mut().dirty_paths.remove(old_path);
                                sa.borrow_mut().dirty_content.remove(old_path);
                                if let Some(label) = sa.borrow().path_labels.get(old_path) {
                                    if let Some(bname) = old_path.file_name().and_then(|s| s.to_str()) {
                                        utils::set_label_dirty(label, bname, false);
                                    }
                                }
                            }
                            sa.borrow_mut().untitled_dirty = false;
                            sa.borrow_mut().current_file = Some(file);
                            sa.borrow_mut().current_file_path = Some(path);
                        }
                    }
                }
            }
        });
    });
    window.add_action(&act_save_as);

    // ── Save CSS As ──────────────────────────────────────────────────
    let act_save_css_as = gio::SimpleAction::new("save-css-as", None);
    let css_save_buffer = css_buffer.clone();
    let css_save_window = window.downgrade();
    act_save_css_as.connect_activate(move |_, _| {
        let win = match css_save_window.upgrade() {
            Some(w) => w,
            None => return,
        };
        dialogs::save_file_dialog(&win, "Save CSS As", {
            let buf = css_save_buffer.clone();
            move |result| {
                if let Ok(file) = result {
                    if let Some(path) = file.path() {
                        let content =
                            buf.text(&buf.start_iter(), &buf.end_iter(), false);
                        if let Err(e) = std::fs::write(path, content.as_str()) {
                            eprintln!("Save error: {e}");
                        }
                    }
                }
            }
        });
    });
    window.add_action(&act_save_css_as);

    // ── Print ────────────────────────────────────────────────────────
    let act_print = gio::SimpleAction::new("print", None);
    let print_webview = webview.clone();
    let print_window = window.clone();
    act_print.connect_activate(move |_, _| {
        let wo = webkit6::PrintOperation::new(&print_webview);
        wo.run_dialog(Some(&print_window));
    });
    window.add_action(&act_print);

    // ── Settings action (show in sheet) ──────────────────────────────
    let settings_sheet = sheet.clone();
    let settings_content_clone = settings_content.clone();
    let act_settings = gio::SimpleAction::new("settings", None);
    act_settings.connect_activate(move |_, _| {
        settings_sheet.set_content(&settings_content_clone);
        settings_sheet.show();
    });
    window.add_action(&act_settings);

    // ── Settings close button ────────────────────────────────────────
    let settings_sheet_close = sheet.clone();
    let settings_close_btn_clone = settings_close_btn.clone();
    settings_close_btn_clone.connect_clicked(move |_| {
        settings_sheet_close.hide();
    });

    // ── Quit (triggers close-request for dirty-file check + config save) ─
    let act_quit = gio::SimpleAction::new("quit", None);
    let quit_window = window.downgrade();
    act_quit.connect_activate(move |_, _| {
        if let Some(w) = quit_window.upgrade() {
            w.close();
        }
    });
    window.add_action(&act_quit);
}

fn setup_dark_mode(
    dark_light_btn: &gtk4::ToggleButton,
    dark_system_btn: &gtk4::ToggleButton,
    dark_dark_btn: &gtk4::ToggleButton,
    md_buffer: &sourceview5::Buffer,
    css_buffer: &sourceview5::Buffer,
    system_dark: bool,
) {
    let d_md_b = md_buffer.clone();
    let d_css_b = css_buffer.clone();
    let d_sys = system_dark;
    dark_light_btn.connect_toggled(move |btn| {
        if !btn.is_active() { return; }
        apply_theme_mode(utils::ThemeMode::Light, &d_md_b, &d_css_b, d_sys);
    });
    let d_md_b = md_buffer.clone();
    let d_css_b = css_buffer.clone();
    let d_sys = system_dark;
    dark_system_btn.connect_toggled(move |btn| {
        if !btn.is_active() { return; }
        apply_theme_mode(utils::ThemeMode::System, &d_md_b, &d_css_b, d_sys);
    });
    let d_md_b = md_buffer.clone();
    let d_css_b = css_buffer.clone();
    let d_sys = system_dark;
    dark_dark_btn.connect_toggled(move |btn| {
        if !btn.is_active() { return; }
        apply_theme_mode(utils::ThemeMode::Dark, &d_md_b, &d_css_b, d_sys);
    });
}

fn setup_word_wrap(
    state: &Rc<RefCell<AppState>>,
    md_view: &sourceview5::View,
    css_view: &sourceview5::View,
    md_wrap_switch: &gtk4::Switch,
    css_wrap_switch: &gtk4::Switch,
) {
    let md_wrap_state = state.clone();
    let md_wrap_view = md_view.clone();
    md_wrap_switch.connect_state_set(move |_, active| {
        md_wrap_state.borrow_mut().md_wrap_enabled = active;
        md_wrap_view.set_wrap_mode(if active { gtk4::WrapMode::Word } else { gtk4::WrapMode::None });
        glib::Propagation::Proceed
    });

    let css_wrap_state = state.clone();
    let css_wrap_view = css_view.clone();
    css_wrap_switch.connect_state_set(move |_, active| {
        css_wrap_state.borrow_mut().css_wrap_enabled = active;
        css_wrap_view.set_wrap_mode(if active { gtk4::WrapMode::WordChar } else { gtk4::WrapMode::None });
        glib::Propagation::Proceed
    });
}

pub fn build_ui(app: &Application, debug: bool) {
    let state = Rc::new(RefCell::new(AppState::new(debug)));

    let window = ApplicationWindow::builder()
        .application(app)
        .title("md-typeset")
        .default_width(1200)
        .default_height(800)
        .build();
    window.set_icon_name(Some("accessories-text-editor"));

    app.set_accels_for_action("win.new-file", &["<Control>n"]);
    app.set_accels_for_action("win.open-markdown", &["<Control>o"]);
    app.set_accels_for_action("win.open-folder", &["<Control><Shift>o"]);
    app.set_accels_for_action("win.save", &["<Control>s"]);
    app.set_accels_for_action("win.save-as", &["<Control><Shift>s"]);
    app.set_accels_for_action("win.save-css-as", &[]);
    app.set_accels_for_action("win.print", &["<Control>p"]);
    app.set_accels_for_action("win.settings", &["<Control>comma"]);
    app.set_accels_for_action("win.quit", &["<Control>q"]);

    // ── Shared font CSS provider ─────────────────────────────────────
    let font_css_provider = Rc::new(gtk4::CssProvider::new());
    if let Some(display) = gtk4::gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            font_css_provider.as_ref(),
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    // ── Force Adwaita theme (ensures correct dark variant) ────────────
    if let Some(gtk_settings) = gtk4::Settings::default() {
        gtk_settings.set_gtk_theme_name(Some("Adwaita"));
    }

    // ── Disable hover highlight on list views ─────────────────────────
    let app_css = gtk4::CssProvider::new();
    app_css.load_from_string(include_str!("assets/app.css"));
    if let Some(display) = gtk4::gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &app_css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    // ── Capture system dark preference ───────────────────────────────
    let system_dark = gtk4::Settings::default()
        .map(|s| s.is_gtk_application_prefer_dark_theme())
        .unwrap_or(false);

    // ── Module widgets ───────────────────────────────────────────────
    let (md_buffer, md_view, md_scroll, status_label) = editor::build_md_editor();
    let (webview, user_content, preview_scroll) = preview::build_preview();
    let (css_buffer, css_view, css_scroll, css_status_label) = themes::build_css_editor();
    let theme_metas_list = utils::load_or_refresh_themes();
    let (themes_selection, themes_list_view, theme_metas_list) = themes::build_themes_list(&theme_metas_list);
    state.borrow_mut().theme_metas = theme_metas_list.clone();

    let (file_tree_scroll, sidebar_list, file_placeholder) = sidebar::build_file_tree(&state);

    // ── Build layout ─────────────────────────────────────────────────
    let (sheet, overlay, _outer_paned, top_paned, bottom_paned) = build_layout(
        &file_tree_scroll, &themes_list_view, &css_scroll,
        &md_scroll, &preview_scroll, &status_label, &css_status_label,
    );

    // ── HeaderBar + Hamburger menu ───────────────────────────────────
    let headerbar = setup_headerbar();
    setup_sidebar_toggle(&headerbar, &top_paned, &bottom_paned);

    // ── Settings content (shown in slide-down sheet) ─────────────────
    let (settings_widgets, settings_content) = settings::build_settings_content(
        &font_css_provider,
        &state,
    );
    let SettingsWidgets { sync_switch, dark_light_btn, dark_system_btn, dark_dark_btn, font_btn, font_size_spin, refresh_themes_btn, close_btn: settings_close_btn, md_wrap_switch, css_wrap_switch } = settings_widgets;

    // ── Refresh themes button handler ────────────────────────────────
    let refresh_state = state.clone();
    let refresh_selection = themes_selection.clone();
    refresh_themes_btn.connect_clicked(move |_| {
        let new_metas = utils::scan_and_refresh_theme_manifest();
        refresh_state.borrow_mut().theme_metas = new_metas.clone();
        let names: Vec<&str> = new_metas.iter().map(|m| m.name.as_str()).collect();
        let new_list = gtk4::StringList::new(&names);
        refresh_selection.set_model(None::<&gtk4::StringList>);
        refresh_selection.set_model(Some(&new_list));
    });

    window.set_titlebar(Some(&headerbar));
    window.set_child(Some(&overlay));
    window.present();

    // ════════════════════════════════════════════════════════════════════
    // Signal wiring
    // ════════════════════════════════════════════════════════════════════
    setup_sync_scroll(&state, &md_scroll, &user_content, &webview);
    setup_theme_handling(&themes_list_view, &state, &css_buffer, &webview, &md_buffer);
    setup_actions(&state, &window, &md_buffer, &webview, &md_view,
        &sidebar_list, &file_placeholder,
        &css_buffer, &sheet, &settings_content, &settings_close_btn);
    setup_dark_mode(&dark_light_btn, &dark_system_btn, &dark_dark_btn, &md_buffer, &css_buffer, system_dark);
    setup_word_wrap(&state, &md_view, &css_view, &md_wrap_switch, &css_wrap_switch);
    setup_md_preview_debounce(&state, &md_buffer, &webview, &window);
    setup_css_preview_debounce(&state, &css_buffer, &webview, &md_buffer);
    setup_sidebar_activation(&sidebar_list, &state, &md_buffer, &webview, &md_view);
    setup_cross_link_handler(&state, &md_buffer, &webview, &md_view);

    // ════════════════════════════════════════════════════════════════════
    // Initial state & load persistent config
    // ════════════════════════════════════════════════════════════════════
    let default_meta = utils::ThemeMeta {
        id: "github-markdown".to_string(),
        name: "GitHub Markdown".to_string(),
        description: None,
        author: None,
    };
    let initial_css = utils::load_theme_css(&default_meta);
    state.borrow_mut().loaded_css = initial_css.clone();
    css_buffer.set_text(&initial_css);
    let html = utils::build_html("", &initial_css);
    webview.load_html(&html, None);

    let config = utils::load_config();
    {
        let metas = state.borrow();
        if let Some(idx) = metas.theme_metas.iter().position(|t| t.id == config.theme) {
            themes_selection.set_selected(idx as u32);
        }
    }
    md_view.set_wrap_mode(if config.md_wrap { gtk4::WrapMode::Word } else { gtk4::WrapMode::None });
    css_view.set_wrap_mode(if config.css_wrap { gtk4::WrapMode::WordChar } else { gtk4::WrapMode::None });
    md_wrap_switch.set_active(config.md_wrap);
    css_wrap_switch.set_active(config.css_wrap);
    sync_switch.set_active(config.sync_scroll);
    dark_light_btn.set_active(config.theme_mode == utils::ThemeMode::Light);
    dark_system_btn.set_active(config.theme_mode == utils::ThemeMode::System);
    dark_dark_btn.set_active(config.theme_mode == utils::ThemeMode::Dark);
    apply_theme_mode(config.theme_mode, &md_buffer, &css_buffer, system_dark);
    if config.font_size >= 8 && config.font_size <= 48 {
        font_size_spin.set_value(config.font_size as f64);
    }
    {
        let css = format!(
            "textview {{ font-family: '{}'; font-size: {}pt; }}",
            config.font_family, config.font_size.max(1)
        );
        font_css_provider.load_from_string(&css);
        let mut fd = pango::FontDescription::new();
        fd.set_family(&config.font_family);
        fd.set_size((config.font_size * pango::SCALE).max(1));
        state.borrow_mut().settings_font_desc = Some(fd.clone());
        font_btn.set_font_desc(&fd);
    }

    // ════════════════════════════════════════════════════════════════════
    // Close handling
    // ════════════════════════════════════════════════════════════════════
    setup_close_handling(
        &state, &sheet, &themes_selection,
        &dark_light_btn, &dark_system_btn, &sync_switch,
        &md_wrap_switch, &css_wrap_switch, &font_btn, &font_size_spin,
        &window,
    );
}
