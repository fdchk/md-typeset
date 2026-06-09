use gtk4::{self, prelude::*, Overlay, Revealer};

#[derive(Clone)]
pub struct SlideDownSheet {
    revealer: Revealer,
    inner: gtk4::Box,
    darkener: gtk4::Box,
}

impl SlideDownSheet {
    pub fn new() -> (Self, Overlay) {
        let overlay = Overlay::new();

        let darkener = gtk4::Box::builder()
            .hexpand(true)
            .vexpand(true)
            .build();
        darkener.add_css_class("sheet-darkener");
        darkener.set_visible(false);
        overlay.add_overlay(&darkener);

        let inner = gtk4::Box::builder()
            .halign(gtk4::Align::Center)
            .build();
        inner.add_css_class("sheet-content");

        let revealer = Revealer::builder()
            .transition_type(gtk4::RevealerTransitionType::SlideDown)
            .valign(gtk4::Align::Start)
            .halign(gtk4::Align::Center)
            .build();
        revealer.set_child(Some(&inner));

        overlay.add_overlay(&revealer);
        (Self { revealer, inner, darkener }, overlay)
    }

    pub fn show(&self) {
        self.darkener.set_visible(true);
        self.revealer.set_reveal_child(true);
    }

    pub fn hide(&self) {
        self.revealer.set_reveal_child(false);
        self.darkener.set_visible(false);
    }

    pub fn is_visible(&self) -> bool {
        self.revealer.is_child_revealed()
    }

    pub fn set_content(&self, widget: &impl IsA<gtk4::Widget>) {
        while let Some(child) = self.inner.first_child() {
            self.inner.remove(&child);
        }
        self.inner.append(widget);
    }

    pub fn is_point_inside(&self, x: f64, y: f64) -> bool {
        #[allow(deprecated)]
        let alloc = self.revealer.allocation();
        x >= alloc.x() as f64
            && x <= (alloc.x() + alloc.width()) as f64
            && y >= alloc.y() as f64
            && y <= (alloc.y() + alloc.height()) as f64
    }

}
