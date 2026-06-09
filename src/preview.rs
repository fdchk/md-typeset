use gtk4::ScrolledWindow;
use webkit6::{UserContentManager, UserScript, WebView};

pub fn build_preview() -> (WebView, UserContentManager, ScrolledWindow) {
    let user_content = UserContentManager::new();

    let scroll_js = r#"
(function() {
    var ticking = false;
    var lastFraction = -1;
    document.addEventListener('scroll', function() {
        if (!ticking) {
            window.requestAnimationFrame(function() {
                var maxScroll = document.documentElement.scrollHeight - window.innerHeight;
                var fraction = maxScroll > 0 ? window.scrollY / maxScroll : 0;
                if (Math.abs(fraction - lastFraction) > 0.001) {
                    lastFraction = fraction;
                    window.webkit.messageHandlers.scrollsync.postMessage(parseFloat(fraction.toFixed(4)));
                }
                ticking = false;
            });
            ticking = true;
        }
    });
})();
"#;
    let user_script = UserScript::new(
        scroll_js,
        webkit6::UserContentInjectedFrames::TopFrame,
        webkit6::UserScriptInjectionTime::End,
        &[],
        &[],
    );
    user_content.add_script(&user_script);
    if !user_content.register_script_message_handler("scrollsync", None) {
        eprintln!("Failed to register scrollsync message handler");
    }

    let webview = WebView::builder()
        .user_content_manager(&user_content)
        .vexpand(true)
        .hexpand(true)
        .build();

    let scroll = ScrolledWindow::builder()
        .child(&webview)
        .vexpand(true)
        .hexpand(true)
        .build();

    (webview, user_content, scroll)
}
