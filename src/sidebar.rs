use gtk4::{self, gio, prelude::*, Image, Label, ListView, ScrolledWindow, SignalListItemFactory,
           TreeExpander, TreeListRow};
use std::cell::RefCell;
use std::rc::Rc;
use crate::app::AppState;
use crate::utils;
use gtk4::Box as GtkBox;

pub fn build_file_tree(
    state: &Rc<RefCell<AppState>>,
) -> (ScrolledWindow, ListView, Label) {
    let factory = SignalListItemFactory::new();

    factory.connect_setup(move |_, obj| {
        let list_item = obj.downcast_ref::<gtk4::ListItem>().unwrap();
        let expander = TreeExpander::new();
        let hbox = GtkBox::builder()
            .orientation(gtk4::Orientation::Horizontal)
            .spacing(4)
            .margin_start(2)
            .margin_end(2)
            .build();
        let icon = Image::new();
        let label = Label::new(None);
        label.set_xalign(0.0);
        label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        hbox.append(&icon);
        hbox.append(&label);
        expander.set_child(Some(&hbox));
        list_item.set_child(Some(&expander));
    });

    let sidebar_state = state.clone();
    factory.connect_bind(move |_, obj| {
        let list_item = obj.downcast_ref::<gtk4::ListItem>().unwrap();
        let item = list_item.item();
        let row = item.as_ref().and_then(|i| i.downcast_ref::<TreeListRow>());
        if let Some(row) = row {
            let child = list_item.child();
            let expander = child.as_ref().and_then(|c| c.downcast_ref::<TreeExpander>());
            if let Some(expander) = expander {
                expander.set_list_row(Some(row));
                let row_item = row.item();
                let file = row_item.as_ref().and_then(|i| i.downcast_ref::<gio::File>());
                if let Some(file) = file {
                    let bname = file.basename();
                    let name = bname.map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                    let exp_child = expander.child();
                    let hbox = exp_child.as_ref().and_then(|c| c.downcast_ref::<GtkBox>());
                    if let Some(hbox) = hbox {
                        let last = hbox.last_child();
                        if let Some(label) = last.as_ref().and_then(|c| c.downcast_ref::<Label>()) {
                            let is_dirty = file.path()
                                .map(|p| sidebar_state.borrow().dirty_paths.contains(&p))
                                .unwrap_or(false);
                            utils::set_label_dirty(&label, &name, is_dirty);
                            if let Some(path) = file.path() {
                                sidebar_state.borrow_mut().path_labels.insert(path, label.clone());
                            }
                        }
                        let first = hbox.first_child();
                        if let Some(icon) = first.as_ref().and_then(|c| c.downcast_ref::<Image>()) {
                            let ft = file.query_file_type(
                                gio::FileQueryInfoFlags::NONE,
                                gio::Cancellable::NONE,
                            );
                            let icon_name = if ft == gio::FileType::Directory {
                                Some("folder-symbolic")
                            } else if name.ends_with(".md") || name.ends_with(".markdown") {
                                Some("text-x-generic-symbolic")
                            } else {
                                None
                            };
                            icon.set_icon_name(icon_name);
                        }
                    }
                }
            }
        }
    });

    let unbind_state = state.clone();
    factory.connect_unbind(move |_, obj| {
        let list_item = obj.downcast_ref::<gtk4::ListItem>().unwrap();
        let item = list_item.item();
        let row = item.as_ref().and_then(|i| i.downcast_ref::<TreeListRow>());
        if let Some(row) = row {
            let row_item = row.item();
            let file = row_item.as_ref().and_then(|i| i.downcast_ref::<gio::File>());
            if let Some(file) = file {
                if let Some(path) = file.path() {
                    unbind_state.borrow_mut().path_labels.remove(&path);
                }
            }
        }
    });

    let list_view = ListView::builder()
        .factory(&factory)
        .single_click_activate(true)
        .build();
    list_view.set_vexpand(true);
    list_view.add_css_class("no-hover");

    let file_header = GtkBox::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(6)
        .margin_start(8)
        .margin_end(8)
        .margin_top(4)
        .margin_bottom(4)
        .build();
    let file_icon = Image::from_icon_name("folder-symbolic");
    let file_title = Label::new(Some("Files"));
    file_title.set_xalign(0.0);
    file_title.add_css_class("heading");
    file_title.set_hexpand(true);
    file_header.append(&file_icon);
    file_header.append(&file_title);

    let placeholder = Label::new(Some("Open a folder (Ctrl+Shift+O)"));
    placeholder.set_margin_start(12);
    placeholder.set_margin_top(12);
    placeholder.add_css_class("dim-label");

    let vbox = GtkBox::builder()
        .orientation(gtk4::Orientation::Vertical)
        .build();
    vbox.append(&file_header);
    vbox.append(&placeholder);
    vbox.append(&list_view);

    let scroll = ScrolledWindow::builder()
        .child(&vbox)
        .build();

    (scroll, list_view, placeholder)
}
