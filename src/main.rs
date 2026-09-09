mod app;
mod config;
mod icons;
mod sync;

use app::AppView;
use icons::AppAssets;
use gpui_kit::component::*;
use gpui_kit::*;

fn main() {
    let app = gpui_kit::application().with_assets(AppAssets::new());

    app.run(move |cx| {
        gpui_kit::init(cx);

        cx.spawn(async move |cx| {
            cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: Point::default(),
                    size: gpui_kit::Size {
                        width: Pixels::from(1200.),
                        height: Pixels::from(800.),
                    },
                })),
                ..Default::default()
            },
            |window, cx| {
                let view = cx.new(|_| AppView::new());
                cx.new(|cx| Root::new(view, window, cx))
            })
            .expect("Failed to open window");
        })
        .detach();
    });
}