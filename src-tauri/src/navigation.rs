//! The app window never leaves the app: a page from elsewhere would show up in it without an
//! address bar. Links open in the system browser (`tauri-plugin-opener`), so whatever still
//! navigates (an element no click handler knows) is refused here.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Manager, Runtime, Url};

/// Whether the app window may show `url`: the app's own pages, and the dev server's in a
/// development build.
fn allowed(url: &Url, dev: Option<&Url>) -> bool {
    match (url.scheme(), url.host_str()) {
        // macOS and Linux.
        ("tauri", Some("localhost")) => true,
        // Windows, where a custom scheme is served on a reserved host name.
        ("http" | "https", Some("tauri.localhost")) => url.port().is_none(),
        // The empty page a window may start with.
        ("about", _) => url.path() == "blank",
        _ => dev.is_some_and(|dev| dev.origin() == url.origin()),
    }
}

/// The guard, for every window of the app.
pub fn guard<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("navigation")
        .on_navigation(|webview, url| {
            let config = webview.config();
            let dev = config.build.dev_url.as_ref().filter(|_| tauri::is_dev());
            allowed(url, dev)
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allows(url: &str, dev: Option<&str>) -> bool {
        let dev = dev.map(|d| d.parse().unwrap());
        allowed(&url.parse().unwrap(), dev.as_ref())
    }

    #[test]
    fn the_app_stays_on_its_own_pages() {
        for url in [
            "tauri://localhost",
            "tauri://localhost/index.html#/board",
            "http://tauri.localhost/",
            "https://tauri.localhost/index.html",
            "about:blank",
        ] {
            assert!(allows(url, None), "{url}");
        }
    }

    #[test]
    fn every_other_page_is_refused() {
        for url in [
            "https://example.com/",
            "http://localhost:1420/",
            "http://tauri.localhost:8080/",
            "https://tauri.localhost.example.com/",
            "tauri://example.com/",
            "file:///etc/passwd",
            "data:text/html,hi",
            "blob:https://example.com/1",
        ] {
            assert!(!allows(url, None), "{url}");
        }
    }

    #[test]
    fn a_development_build_also_shows_its_dev_server() {
        let dev = Some("http://localhost:1420");
        assert!(allows("http://localhost:1420/board", dev));
        assert!(!allows("http://localhost:1421/", dev));
        assert!(!allows("https://example.com/", dev));
    }
}
