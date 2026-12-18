mod app;
mod config;
mod icons;
mod logger;
mod sync;
mod theme;

use app::AppView;
use config::AppConfig;
use gpui_kit::component::*;
use gpui_kit::*;
use icons::AppAssets;

fn main() {
    logger::init();
    logger::install_panic_hook();
    logger::info(&format!(
        "RSyncor {} starting (config: {}, log dir: {})",
        env!("CARGO_PKG_VERSION"),
        AppConfig::config_path().display(),
        logger::log_dir().display()
    ));

    let app = gpui_kit::application().with_assets(AppAssets::new());

    app.run(move |cx| {
        gpui_kit::init(cx);
        theme::apply(cx);

        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: Point::default(),
                    size: gpui_kit::Size {
                        width: Pixels::from(1200.),
                        height: Pixels::from(800.),
                    },
                })),
                window_min_size: Some(gpui_kit::Size {
                    width: Pixels::from(800.),
                    height: Pixels::from(500.),
                }),
                ..Default::default()
            },
            |window, cx| {
                let view = cx.new(|_| AppView::new());
                cx.new(|cx| Root::new(view, window, cx))
            },
        )
        .detach_and_log_err(cx);
    });
    logger::info("RSyncor exiting");
}
