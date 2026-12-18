use gpui_kit::component::Icon;
use gpui_kit::component::IconNamed;
use gpui_kit::component::icon_named;
use gpui_kit::*;
use rust_embed::RustEmbed;
use std::borrow::Cow;

/// Custom icons embedded at compile time.
#[derive(RustEmbed)]
#[folder = "."]
#[include = "icons/**/*.svg"]
struct CustomIcons;

icon_named!(AppIcon, "icons");

impl From<AppIcon> for AnyElement {
    fn from(val: AppIcon) -> Self {
        Icon::new(val).into_any_element()
    }
}

impl RenderOnce for AppIcon {
    fn render(self, _: &mut Window, _cx: &mut App) -> impl IntoElement {
        Icon::new(self)
    }
}

/// Asset source that serves gpui-kit's built-in icons plus custom project icons.
/// Custom icons take priority over built-in ones with the same path.
pub struct AppAssets {
    kit: gpui_kit::assets::Assets,
}

impl AppAssets {
    pub fn new() -> Self {
        Self {
            kit: gpui_kit::assets::Assets,
        }
    }
}

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        // Try custom icons first, fall back to built-in
        if let Some(f) = CustomIcons::get(path) {
            return Ok(Some(f.data));
        }
        self.kit.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut v = self.kit.list(path)?;
        v.extend(
            CustomIcons::iter()
                .filter(|p| p.starts_with(path))
                .map(SharedString::from),
        );
        Ok(v)
    }
}
