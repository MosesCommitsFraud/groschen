#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Groschen for Windows and macOS.

mod add;
mod ask;
mod assets;
mod coin;
mod compose;
mod connect;
mod desk;
mod dialog;
mod export;
mod fields;
mod home;
mod list;
mod markdown;
mod month_end;
mod lists;
mod original;
mod palette;
mod payouts;
mod people;
mod picture;
mod platform;
mod popup;
mod prefs;
mod preview;
mod rates;
mod record;
mod review;
mod schemes;
mod settings;
mod setup;
mod several;
mod shell;
#[cfg(test)]
mod tests;
mod theme;
mod trips;
mod ui;
mod update;

use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui_kit::*;
use groschen_client::link::proto::{DeviceKind, NewDevice};
use groschen_client::{Client, Config, Observer};
use platform::instance::{self, Claim};
use prefs::Prefs;
use preview::Preview;
use std::sync::Arc;

struct Bell(UnboundedSender<()>);

impl Observer for Bell {
    fn changed(&self) {
        self.0.unbounded_send(()).ok();
    }
}

fn computer_name() -> String {
    // both are missing when a Mac starts the app from the Finder
    ["COMPUTERNAME", "HOSTNAME"].iter().find_map(|v| std::env::var(v).ok()).filter(|n| !n.is_empty()).unwrap_or_else(|| if cfg!(target_os = "macos") { "Mac" } else { "Computer" }.into())
}

/// Where the window was, if that place still exists: screens get unplugged.
fn place(prefs: &Prefs, preview: &Preview, cx: &App) -> WindowBounds {
    if let Some((w, h)) = preview.size {
        return WindowBounds::centered(None, size(px(w), px(h)), cx);
    }
    let normal = prefs
        .window
        .map(|[x, y, w, h]| bounds(point(px(x), px(y)), size(px(w), px(h))))
        .filter(|b| cx.displays().iter().any(|d| d.bounds().contains(&(b.origin + point(b.size.width / 2., px(20.))))));
    match (normal, prefs.maximized) {
        (Some(b), true) => WindowBounds::Maximized(b),
        (Some(b), false) => WindowBounds::Windowed(b),
        (None, _) => WindowBounds::centered(None, size(px(1360.), px(860.)), cx),
    }
}

fn main() {
    // run by the installer to draw its window, beside an app that may be running
    match setup::call() {
        setup::Call::App => {}
        setup::Call::Setup(args) => return setup::run(args),
        setup::Call::Incomplete => std::process::exit(1),
    }
    let preview = Preview::from_env();
    let link = std::env::args().nth(1).filter(|a| a.starts_with("groschen:")).unwrap_or_default();
    // screenshots and trials run beside the real one
    let alone = preview.demo.is_none() && std::env::var_os("GROSCHEN_DIR").is_none();
    let second = match alone.then(|| instance::claim("groschen", &link)) {
        Some(Claim::Handed) => return,
        Some(Claim::First(rx)) => Some(rx),
        None => None,
    };
    let dir = if preview.demo.is_some() { std::env::temp_dir().join(format!("groschen-demo-{}", std::process::id())) } else { prefs::home() };
    let (bell, changed) = unbounded();
    let config = Config {
        dir: dir.join("data"),
        device: NewDevice { name: computer_name(), kind: DeviceKind::Computer },
        secrets: platform::keys::store(&dir, preview.demo.is_some()),
        observer: Arc::new(Bell(bell)),
    };
    let client = match preview.demo {
        Some(admin) => Client::demo(config, admin, preview.view != "fill"),
        None => Client::open(config),
    };
    let (urls, mut opened_urls) = unbounded::<String>();
    let app = gpui_kit::application().with_assets(assets::Assets);
    app.on_open_urls(move |u| {
        for u in u.into_iter().filter(|u| u.starts_with("groschen:")) {
            urls.unbounded_send(u).ok();
        }
    });
    app.run(move |cx| {
        gpui_kit::init(cx);
        theme::load_fonts(cx);
        let mut prefs = Prefs::load(&dir);
        if let Some(t) = preview.theme {
            prefs.theme = t;
        }
        theme::set_letters(prefs.letters.size(), cx);
        theme::install(theme::Tokens::of(prefs.theme, cx.window_appearance()), cx);
        prefs.apply_motion(cx);
        desk::bind_keys(cx);
        crate::compose::bind_keys(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let client = match client {
            Ok(c) => c,
            Err(e) => {
                // without its storage the app can do nothing at all
                eprintln!("{e}");
                return platform::fatal(&e.to_string(), cx);
            }
        };
        let options = WindowOptions {
            window_bounds: Some(place(&prefs, &preview, cx)),
            titlebar: Some(TitlebarOptions { title: Some("Groschen".into()), appears_transparent: true, traffic_light_position: Some(point(px(18.), px(17.))) }),
            window_min_size: Some(size(px(440.), px(420.))),
            app_id: Some("groschen".into()),
            ..Default::default()
        };
        let window = gpui_kit::open_window(options, cx, move |window, cx| {
            let view = cx.new(|cx| desk::Desk::new(client, changed, prefs, window, cx));
            view.update(cx, |d, cx| {
                if preview.demo.is_none() && d.state.standing == groschen_client::Standing::Ready {
                    d.go(d.start_page(), window, cx);
                }
                preview.apply(d, window, cx)
            });
            let closing = view.downgrade();
            window.on_window_should_close(cx, move |window, cx| {
                closing.update(cx, |d, cx| d.close(window, cx)).ok();
                true
            });
            view
        });
        cx.spawn(async move |cx| {
            let Ok((handle, view)) = window.await else { return };
            let show = |link: String, cx: &mut AsyncApp| {
                cx.update(|cx| {
                    cx.activate(true);
                    handle.update(cx, |_, w, cx| {
                        w.activate_window();
                        if !link.is_empty() {
                            view.update(cx, |d, cx| d.take_link(&link, w, cx));
                        }
                    })
                    .ok()
                });
            };
            if !link.is_empty() {
                show(link, cx);
            }
            let mut requests = futures::stream::select(second.map_or_else(|| futures::stream::pending().left_stream(), |s| s.right_stream()), futures::stream::poll_fn(move |c| opened_urls.poll_next_unpin(c)));
            while let Some(r) = requests.next().await {
                show(r, cx);
            }
        })
        .detach();
    });
}
