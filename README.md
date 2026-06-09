# md-typeset

A GTK4 markdown editor with live WebKit preview, CSS theming, and folder workspace.

> **⚠️ Warning:** This project is **HEAVILY vibecoded**. It works, but the code quality may cause actual engineers to weep. Proceed with caution (and a stiff drink).

## Features

- **Live preview** — WebKit-based HTML preview updates as you type
- **CSS theming** — 9 bundled themes with live CSS editor
- **Folder workspace** — open a folder to browse and edit files; auto-opens `README.md` (or first `.md` file)
- **Sidebar toggle** — show/hide the file tree and theme panels with one click
- **Dark mode** — Light/System/Dark toggles
- **Sync scroll** — bidirectional scroll sync between editor and preview
- **Dirty tracking** — visual indicators for unsaved changes; unsaved untitled documents are protected on close
- **Cross-links** — `.md` links open in-editor, `http(s)` links open in browser
- **Config persistence** — fonts, theme, wrap mode, and sync settings saved to `~/.config/md-typeset/config.toml`
- **Print preview** — WebKit print dialog
- **Debug mode** — `--debug` / `-d` flag enables diagnostic output for cross-link handling

## Requirements

- **Rust** 1.89+
- **GTK4**, **WebKitGTK 6.0**, **libadwaita**, **SourceView 5** system libraries

On Debian/Ubuntu:
```
sudo apt install libgtk-4-dev libwebkitgtk-6.0-dev libsourceview5-dev
```

## Build & Run

```
cd md-typeset
cargo build
./target/debug/md-typeset
```

With debug logging:
```
./target/debug/md-typeset --debug
```

## Keyboard Shortcuts

| Key | Action |
|---|---|
| `Ctrl+N` | New file |
| `Ctrl+O` | Open markdown file |
| `Ctrl+Shift+O` | Open folder |
| `Ctrl+S` | Save |
| `Ctrl+Shift+S` | Save as |
| `Ctrl+P` | Print |
| `Ctrl+,` | Settings |
| `Ctrl+B` | Toggle sidebar panels |
| `Ctrl+Q` | Quit |

## Layout

```
┌──────────┬───────────────┬──────────────┐
│ File Tree│  Markdown     │   Preview    │
├──────────┼───────────────┤              │
│ Themes   │  CSS Editor   │              │
└──────────┴───────────────┴──────────────┘
```

## Included Themes

| Theme | Author | License |
|---|---|---|
| [Air](https://github.com/markdowncss/air) | John Otander | MIT |
| [GitHub Dark](https://github.com/sindresorhus/github-markdown-css) | Sindre Sorhus | MIT |
| [GitHub Markdown](https://github.com/sindresorhus/github-markdown-css) | Sindre Sorhus | MIT |
| [Modest](https://github.com/markdowncss/modest) | John Otander | MIT |
| [Nord](https://github.com/arcticicestudio/nord) | Sven Greb | MIT |
| [pxlrbt Markdown](https://github.com/pxlrbt/markdown-css) | pxlrbt | GPL-3.0 |
| [Retro](https://github.com/markdowncss/retro) | John Otander | MIT |
| [Splendor](https://github.com/markdowncss/splendor) | John Otander | MIT |
| [Swiss](https://github.com/FlorianWolters/jekyll-bootstrap-theme) | Florian Wolters | LGPL-3.0+ |

## License

GNU General Public License v3.0. See [LICENSE](LICENSE).

Themes are licensed under their respective licenses as noted above.
