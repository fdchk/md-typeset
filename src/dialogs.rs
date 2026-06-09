use gtk4::{self, gio, glib, prelude::*};

pub fn open_file_dialog<F>(parent: &impl IsA<gtk4::Window>, title: &str, callback: F)
where
    F: FnOnce(Result<gio::File, glib::Error>) + 'static,
{
    let filter = {
        let f = gtk4::FileFilter::new();
        f.set_name(Some("Markdown Files"));
        f.add_mime_type("text/markdown");
        f.add_suffix("md");
        f.add_suffix("mdown");
        f.add_suffix("markdown");
        f
    };
    let dialog = gtk4::FileDialog::builder()
        .title(title)
        .accept_label("Open")
        .default_filter(&filter)
        .build();
    dialog.open(Some(parent), None::<&gio::Cancellable>, callback);
}

pub fn save_file_dialog<F>(parent: &impl IsA<gtk4::Window>, title: &str, callback: F)
where
    F: FnOnce(Result<gio::File, glib::Error>) + 'static,
{
    let filter = {
        let f = gtk4::FileFilter::new();
        f.set_name(Some("All Files"));
        f.add_pattern("*");
        f
    };
    let dialog = gtk4::FileDialog::builder()
        .title(title)
        .accept_label("Save")
        .default_filter(&filter)
        .build();
    dialog.save(Some(parent), None::<&gio::Cancellable>, callback);
}
