//! Pages outside the app: where the pages agents open go (Configuration ›
//! Devices › Browser, "Open pages") and which browser opens a page outside
//! the app (the card's ↗, and agents' pages when they go to the browser).
//! Both are saved in the app's `settings.json`; the choices themselves are
//! `gentle_core::web_browsers`.

use gentle_core::web_browsers::{self, AgentPages, BROWSER_KEY, PAGES_KEY, WebBrowser};
use gpui_kit::{App, Global};

use crate::platform::browsers;

#[derive(Clone, Copy, Default)]
struct External {
    pages: AgentPages,
    /// `None`: the system's default browser.
    browser: Option<&'static WebBrowser>,
}

impl Global for External {}

#[cfg(target_os = "linux")]
const DISABLE_DMABUF_KEY: &str = "browserDisableDmabuf";

#[cfg(target_os = "linux")]
fn read_disable_dmabuf(path: &std::path::Path) -> bool {
    crate::shared::themes::read_key(path, DISABLE_DMABUF_KEY)
        .is_some_and(|value| value.as_bool() == Some(true))
}

#[cfg(target_os = "linux")]
pub(crate) fn disable_dmabuf() -> bool {
    crate::shared::themes::store_path().is_some_and(|path| read_disable_dmabuf(&path))
}

#[cfg(target_os = "linux")]
pub(crate) fn set_disable_dmabuf(enabled: bool) {
    save(
        DISABLE_DMABUF_KEY,
        enabled.into(),
        "browser DMA-BUF compatibility",
    );
}

fn read(key: &str) -> Option<serde_json::Value> {
    let path = crate::shared::themes::store_path()?;
    crate::shared::themes::read_key(&path, key)
}

fn save(key: &str, value: serde_json::Value, what: &str) {
    if let Some(path) = crate::shared::themes::store_path()
        && let Err(err) = crate::shared::themes::write_key(&path, key, value)
    {
        eprintln!("gentle-shell-gpui: could not save {what}: {err}");
    }
}

/// Read the saved choices.
pub fn init(cx: &mut App) {
    cx.set_global(External {
        pages: AgentPages::from_setting(read(PAGES_KEY).as_ref()),
        browser: read(BROWSER_KEY).and_then(|value| web_browsers::choice(&value)),
    });
}

fn current(cx: &App) -> External {
    cx.try_global::<External>().copied().unwrap_or_default()
}

pub fn agent_pages(cx: &App) -> AgentPages {
    current(cx).pages
}

#[cfg(test)]
pub(crate) fn set_test_agent_pages(pages: AgentPages, cx: &mut App) {
    cx.set_global(External {
        pages,
        ..current(cx)
    });
}

pub fn set_agent_pages(pages: AgentPages, cx: &mut App) {
    cx.set_global(External {
        pages,
        ..current(cx)
    });
    save(PAGES_KEY, pages.to_json(), "where agents' pages open");
}

/// The chosen browser; `None` is the system's default.
pub fn browser(cx: &App) -> Option<&'static WebBrowser> {
    current(cx).browser
}

pub fn set_browser(browser: Option<&'static WebBrowser>, cx: &mut App) {
    cx.set_global(External {
        browser,
        ..current(cx)
    });
    save(
        BROWSER_KEY,
        web_browsers::choice_json(browser),
        "the browser",
    );
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn dmabuf_compatibility_is_opt_in_and_persists_both_values() {
        let dir = crate::TestDir::new();
        let path = dir.0.join("settings.json");
        assert!(!read_disable_dmabuf(&path));

        crate::shared::themes::write_key(&path, PAGES_KEY, AgentPages::Browser.to_json()).unwrap();
        for enabled in [true, false] {
            crate::shared::themes::write_key(&path, DISABLE_DMABUF_KEY, enabled.into()).unwrap();
            assert_eq!(read_disable_dmabuf(&path), enabled);
            let pages = crate::shared::themes::read_key(&path, PAGES_KEY);
            assert_eq!(
                AgentPages::from_setting(pages.as_ref()),
                AgentPages::Browser
            );
        }
    }
}

/// Open `url` outside the app, in the chosen browser while agents' pages go
/// there ([`web_browsers::opener`]). The system's default opens it
/// otherwise, when the chosen one is gone, or when it fails to start.
pub fn open(url: &str, cx: &mut App) {
    let chosen = current(cx);
    let Some(browser) = web_browsers::opener(chosen.pages, chosen.browser) else {
        cx.open_url(url);
        return;
    };
    let url = url.to_string();
    let opened = cx.background_executor().spawn(async move {
        let opened = browsers::locate(browser).is_some_and(|installed| {
            browsers::open(&installed, &url)
                .inspect_err(|err| {
                    eprintln!("gentle-shell-gpui: could not open {}: {err}", browser.name)
                })
                .is_ok()
        });
        (opened, url)
    });
    cx.spawn(async move |cx| {
        let (opened, url) = opened.await;
        if !opened {
            cx.update(|cx| cx.open_url(&url));
        }
    })
    .detach();
}
