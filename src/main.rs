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

        // Center the initial window on the primary display's visible area
        // (origin 0,0 would pin it to the top-left corner).
        let width = 1200.;
        let height = 800.;
        let origin = cx
            .primary_display()
            .map(|display| {
                let visible = display.visible_bounds();
                let x = (visible.origin.x.as_f32()
                    + (visible.size.width.as_f32() - width).max(0.) / 2.)
                    .max(visible.origin.x.as_f32());
                let y = (visible.origin.y.as_f32()
                    + (visible.size.height.as_f32() - height).max(0.) / 2.)
                    .max(visible.origin.y.as_f32());
                Point {
                    x: Pixels::from(x),
                    y: Pixels::from(y),
                }
            })
            .unwrap_or_default();

        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin,
                    size: gpui_kit::Size {
                        width: Pixels::from(width),
                        height: Pixels::from(height),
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
