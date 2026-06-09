use gtk4::{self, gio, prelude::*, Image, Label};
use gtk4::Box as GtkBox;
use pulldown_cmark::{html, Parser, Options};
use serde::{Deserialize, Serialize};
use serde_json;
use sourceview5;
use std::path::PathBuf;

pub const EMBEDDED_CSS: &str = include_str!("../themes/github-markdown/style.css");

fn render_md_body(markdown: &str) -> String {
    let parser = Parser::new_ext(markdown, Options::all());
    let mut body = String::new();
    html::push_html(&mut body, parser);
    body
}

pub fn build_html(markdown: &str, css: &str) -> String {
    let body = render_md_body(markdown);
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<style>{css}</style>
<script>
function updateContent(bodyHtml, cssText) {{
    if (cssText !== null) {{
        var s = document.querySelector('style');
        if (s) s.textContent = cssText;
    }}
    document.body.innerHTML = bodyHtml;
}}
</script>
</head>
<body>{body}</body>
</html>"#
    )
}

pub fn build_incremental_js(markdown: &str, css: Option<&str>) -> String {
    let body = render_md_body(markdown);
    let body_json = serde_json::to_string(&body).unwrap_or_else(|_| "\"\"".to_string());
    match css {
        Some(css_text) => {
            let css_json = serde_json::to_string(css_text).unwrap_or_else(|_| "\"\"".to_string());
            format!("updateContent({}, {});", body_json, css_json)
        }
        None => {
            format!("updateContent({}, null);", body_json)
        }
    }
}

#[derive(Default, Serialize, Deserialize, Clone, Debug)]
pub struct ThemeMeta {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub author: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ThemeManifest {
    pub themes: Vec<ThemeMeta>,
}

pub fn find_themes_dirs() -> Vec<PathBuf> {
    let mut result = Vec::new();
    for dir in [
        std::env::current_dir().ok().map(|p| p.join("themes")),
        std::env::current_exe().ok()
            .and_then(|p| p.parent().map(|p| p.join("themes"))),
    ].into_iter().flatten() {
        if dir.exists() {
            result.push(dir);
        }
    }
    result
}

fn stem_to_display_name(stem: &str) -> String {
    stem.split(&['-', '_'])
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().to_string() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn scan_and_refresh_theme_manifest() -> Vec<ThemeMeta> {
    let mut themes: Vec<ThemeMeta> = Vec::new();
    for dir in find_themes_dirs() {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if path.join("style.css").exists() {
                        if let Some(stem) = path.file_name().and_then(|s| s.to_str()) {
                            if !themes.iter().any(|t| t.id == stem) {
                                themes.push(ThemeMeta {
                                    id: stem.to_string(),
                                    name: stem_to_display_name(stem),
                                    description: None,
                                    author: None,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
    for dir in find_themes_dirs() {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("css")
                    && !themes.iter().any(|t| {
                        path.file_stem().and_then(|s| s.to_str()) == Some(&t.id)
                    })
                {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        themes.push(ThemeMeta {
                            id: stem.to_string(),
                            name: stem_to_display_name(stem),
                            description: None,
                            author: None,
                        });
                    }
                }
            }
        }
    }
    themes.sort_by(|a, b| a.name.cmp(&b.name));
    if themes.is_empty() {
        themes.push(ThemeMeta {
            id: "github-markdown".to_string(),
            name: "GitHub Markdown".to_string(),
            description: None,
            author: None,
        });
    }
    let manifest = ThemeManifest { themes: themes.clone() };
    if let Some(dir) = find_themes_dirs().into_iter().next() {
        if let Ok(content) = toml::to_string_pretty(&manifest) {
            let _ = std::fs::write(dir.join("themes.toml"), content);
        }
    }
    themes
}

pub fn load_or_refresh_themes() -> Vec<ThemeMeta> {
    for dir in find_themes_dirs() {
        let path = dir.join("themes.toml");
        if let Ok(content) = std::fs::read_to_string(&path) {
            if let Ok(manifest) = toml::from_str::<ThemeManifest>(&content) {
                return manifest.themes;
            }
        }
    }
    scan_and_refresh_theme_manifest()
}

pub fn load_theme_css(meta: &ThemeMeta) -> String {
    for dir in find_themes_dirs() {
        let dir_path = dir.join(&meta.id).join("style.css");
        if let Ok(content) = std::fs::read_to_string(&dir_path) {
            return content;
        }
        let flat_path = dir.join(format!("{}.css", meta.id));
        if let Ok(content) = std::fs::read_to_string(&flat_path) {
            return content;
        }
    }
    if meta.id == "github-markdown" {
        return EMBEDDED_CSS.to_string();
    }
    EMBEDDED_CSS.to_string()
}

pub fn get_base_uri(file_path: &Option<PathBuf>) -> Option<String> {
    file_path.as_ref()
        .and_then(|p| p.parent())
        .map(|parent| {
            let mut uri = gio::File::for_path(parent).uri().to_string();
            if !uri.ends_with('/') {
                uri.push('/');
            }
            uri
        })
}

pub fn populate_list_store(dir: &gio::File) -> gio::ListStore {
    let store = gio::ListStore::new::<gio::File>();
    if let Some(path) = dir.path() {
        if let Ok(entries) = std::fs::read_dir(&path) {
            let mut entries: Vec<_> = entries.filter_map(|e| e.ok()).collect();
            entries.sort_by_key(|e| {
                let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                (!is_dir, e.file_name())
            });
            for entry in entries {
                let file = gio::File::for_path(entry.path());
                store.append(&file);
            }
        }
    }
    store
}

pub fn update_cursor_label(label: &Label, buffer: &sourceview5::Buffer) {
    let sl = label.clone();
    buffer.connect_cursor_position_notify(move |buf| {
        let offset = buf.cursor_position();
        let iter = buf.iter_at_offset(offset);
        let line = iter.line() + 1;
        let col = iter.line_offset() + 1;
        sl.set_text(&format!("Ln {}, Col {}", line, col));
    });
}

pub fn set_label_dirty(label: &Label, name: &str, is_dirty: bool) {
    if is_dirty {
        label.set_text(&format!("* {name}"));
    } else {
        label.set_text(name);
    }
}

pub fn build_font_css(family: &str, size_pt: i32) -> String {
    format!("textview {{ font-family: '{}'; font-size: {}pt; }}", family, size_pt.max(1))
}

pub fn make_pane_header(icon_name: &str, title: &str) -> GtkBox {
    let h = GtkBox::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(6)
        .margin_start(8)
        .margin_end(8)
        .margin_top(4)
        .margin_bottom(4)
        .build();
    let icon = Image::from_icon_name(icon_name);
    let label = Label::new(Some(title));
    label.set_xalign(0.0);
    label.add_css_class("heading");
    label.set_hexpand(true);
    h.append(&icon);
    h.append(&label);
    h
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
pub enum ThemeMode {
    Light,
    System,
    Dark,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct AppConfig {
    pub theme_mode: ThemeMode,
    pub sync_scroll: bool,
    pub font_family: String,
    pub font_size: i32,
    pub theme: String,
    pub md_wrap: bool,
    pub css_wrap: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme_mode: ThemeMode::Light,
            sync_scroll: false,
            font_family: "monospace".to_string(),
            font_size: 12,
            theme: "github-markdown".to_string(),
            md_wrap: true,
            css_wrap: true,
        }
    }
}

fn config_dir() -> PathBuf {
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
            PathBuf::from(home).join(".config")
        });
    base.join("md-typeset")
}

pub fn load_config() -> AppConfig {
    let path = config_dir().join("config.toml");
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|content| toml::from_str(&content).ok())
        .unwrap_or_default()
}

pub fn save_config(config: &AppConfig) {
    let dir = config_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("Failed to create config dir: {e}");
        return;
    }
    match toml::to_string_pretty(config) {
        Ok(content) => {
            if let Err(e) = std::fs::write(dir.join("config.toml"), content) {
                eprintln!("Failed to save config: {e}");
            }
        }
        Err(e) => eprintln!("Failed to serialize config: {e}"),
    }
}
