use gpui_kit::component::theme::Theme;
use gpui_kit::*;

/// RSyncor design tokens. Raw color values live only in this theme definition;
/// every UI surface reads semantic roles from `cx.theme()`.
struct Palette {
    background: u32,
    foreground: u32,
    muted: u32,
    muted_foreground: u32,
    border: u32,
    input: u32,
    popover: u32,
    popover_foreground: u32,

    primary: u32,
    primary_foreground: u32,
    primary_hover: u32,
    primary_active: u32,
    button_primary: u32,
    button_primary_hover: u32,
    button_primary_active: u32,
    button_primary_foreground: u32,

    secondary: u32,
    secondary_foreground: u32,
    secondary_hover: u32,
    secondary_active: u32,
    button_secondary: u32,
    button_secondary_hover: u32,
    button_secondary_active: u32,
    button_secondary_foreground: u32,

    accent: u32,
    accent_foreground: u32,

    success: u32,
    success_foreground: u32,
    success_hover: u32,
    success_active: u32,
    button_success: u32,
    button_success_hover: u32,
    button_success_active: u32,
    button_success_foreground: u32,

    warning: u32,
    warning_foreground: u32,
    warning_hover: u32,
    warning_active: u32,
    button_warning: u32,
    button_warning_hover: u32,
    button_warning_active: u32,
    button_warning_foreground: u32,

    danger: u32,
    danger_foreground: u32,
    danger_hover: u32,
    danger_active: u32,
    button_danger: u32,
    button_danger_hover: u32,
    button_danger_active: u32,
    button_danger_foreground: u32,

    info: u32,
    info_foreground: u32,
    info_hover: u32,
    info_active: u32,
    button_info: u32,
    button_info_hover: u32,
    button_info_active: u32,
    button_info_foreground: u32,

    ring: u32,
    selection: u32,
    caret: u32,

    sidebar: u32,
    sidebar_foreground: u32,
    sidebar_border: u32,
    sidebar_accent: u32,
    sidebar_accent_foreground: u32,
    sidebar_primary: u32,
    sidebar_primary_foreground: u32,

    scrollbar: u32,
    scrollbar_thumb: u32,
    scrollbar_thumb_hover: u32,

    button: u32,
    button_hover: u32,
    button_active: u32,
    button_foreground: u32,

    list_hover: u32,
    list_active: u32,
    list_active_border: u32,
    drag_border: u32,
    skeleton: u32,
    switch: u32,
    switch_thumb: u32,
}

impl Palette {
    fn light() -> Self {
        Self {
            background: 0xf8fafc,
            foreground: 0x0f172a,
            muted: 0xf1f5f9,
            muted_foreground: 0x64748b,
            border: 0xe2e8f0,
            input: 0xcbd5e1,
            popover: 0xffffff,
            popover_foreground: 0x0f172a,

            primary: 0x2563eb,
            primary_foreground: 0xffffff,
            primary_hover: 0x1d4ed8,
            primary_active: 0x1e40af,
            button_primary: 0x2563eb,
            button_primary_hover: 0x1d4ed8,
            button_primary_active: 0x1e40af,
            button_primary_foreground: 0xffffff,

            secondary: 0x0d9488,
            secondary_foreground: 0x0f172a,
            secondary_hover: 0x0f766e,
            secondary_active: 0x115e59,
            button_secondary: 0xf1f5f9,
            button_secondary_hover: 0xe2e8f0,
            button_secondary_active: 0xcbd5e1,
            button_secondary_foreground: 0x0f172a,

            accent: 0xeff6ff,
            accent_foreground: 0x1d4ed8,

            success: 0x16a34a,
            success_foreground: 0xffffff,
            success_hover: 0x15803d,
            success_active: 0x166534,
            button_success: 0x16a34a,
            button_success_hover: 0x15803d,
            button_success_active: 0x166534,
            button_success_foreground: 0xffffff,

            warning: 0xd97706,
            warning_foreground: 0xffffff,
            warning_hover: 0xb45309,
            warning_active: 0x92400e,
            button_warning: 0xd97706,
            button_warning_hover: 0xb45309,
            button_warning_active: 0x92400e,
            button_warning_foreground: 0xffffff,

            danger: 0xdc2626,
            danger_foreground: 0xffffff,
            danger_hover: 0xb91c1c,
            danger_active: 0x991b1b,
            button_danger: 0xdc2626,
            button_danger_hover: 0xb91c1c,
            button_danger_active: 0x991b1b,
            button_danger_foreground: 0xffffff,

            info: 0x0284c7,
            info_foreground: 0xffffff,
            info_hover: 0x0369a1,
            info_active: 0x075985,
            button_info: 0x0284c7,
            button_info_hover: 0x0369a1,
            button_info_active: 0x075985,
            button_info_foreground: 0xffffff,

            ring: 0x93c5fd,
            selection: 0xbfdbfe,
            caret: 0x2563eb,

            sidebar: 0xffffff,
            sidebar_foreground: 0x334155,
            sidebar_border: 0xe2e8f0,
            sidebar_accent: 0xf1f5f9,
            sidebar_accent_foreground: 0x0f172a,
            sidebar_primary: 0x2563eb,
            sidebar_primary_foreground: 0xffffff,

            scrollbar: 0xf8fafc,
            scrollbar_thumb: 0xcbd5e1,
            scrollbar_thumb_hover: 0x94a3b8,

            button: 0xffffff,
            button_hover: 0xf1f5f9,
            button_active: 0xe2e8f0,
            button_foreground: 0x0f172a,

            list_hover: 0xf1f5f9,
            list_active: 0xeff6ff,
            list_active_border: 0x93c5fd,
            drag_border: 0x2563eb,
            skeleton: 0xe2e8f0,
            switch: 0xcbd5e1,
            switch_thumb: 0xffffff,
        }
    }

    fn dark() -> Self {
        Self {
            background: 0x0b1220,
            foreground: 0xe2e8f0,
            muted: 0x1e293b,
            muted_foreground: 0x94a3b8,
            border: 0x243044,
            input: 0x334155,
            popover: 0x111c2e,
            popover_foreground: 0xe2e8f0,

            primary: 0x60a5fa,
            primary_foreground: 0x0b1220,
            primary_hover: 0x3b82f6,
            primary_active: 0x2563eb,
            button_primary: 0x3b82f6,
            button_primary_hover: 0x2563eb,
            button_primary_active: 0x1d4ed8,
            button_primary_foreground: 0xffffff,

            secondary: 0x2dd4bf,
            secondary_foreground: 0xe2e8f0,
            secondary_hover: 0x5eead4,
            secondary_active: 0x99f6e4,
            button_secondary: 0x1e293b,
            button_secondary_hover: 0x334155,
            button_secondary_active: 0x475569,
            button_secondary_foreground: 0xe2e8f0,

            accent: 0x1e293b,
            accent_foreground: 0x93c5fd,

            success: 0x4ade80,
            success_foreground: 0x052e16,
            success_hover: 0x86efac,
            success_active: 0xbbf7d0,
            button_success: 0x16a34a,
            button_success_hover: 0x15803d,
            button_success_active: 0x166534,
            button_success_foreground: 0xffffff,

            warning: 0xfbbf24,
            warning_foreground: 0x451a03,
            warning_hover: 0xfcd34d,
            warning_active: 0xfde68a,
            button_warning: 0xd97706,
            button_warning_hover: 0xb45309,
            button_warning_active: 0x92400e,
            button_warning_foreground: 0xffffff,

            danger: 0xf87171,
            danger_foreground: 0x450a0a,
            danger_hover: 0xfca5a5,
            danger_active: 0xfecaca,
            button_danger: 0xdc2626,
            button_danger_hover: 0xb91c1c,
            button_danger_active: 0x991b1b,
            button_danger_foreground: 0xffffff,

            info: 0x38bdf8,
            info_foreground: 0x082f49,
            info_hover: 0x7dd3fc,
            info_active: 0xbae6fd,
            button_info: 0x0284c7,
            button_info_hover: 0x0369a1,
            button_info_active: 0x075985,
            button_info_foreground: 0xffffff,

            ring: 0x3b82f6,
            selection: 0x1e3a8a,
            caret: 0x60a5fa,

            sidebar: 0x0d1526,
            sidebar_foreground: 0xcbd5e1,
            sidebar_border: 0x1e293b,
            sidebar_accent: 0x1e293b,
            sidebar_accent_foreground: 0xf1f5f9,
            sidebar_primary: 0x60a5fa,
            sidebar_primary_foreground: 0x0b1220,

            scrollbar: 0x0b1220,
            scrollbar_thumb: 0x334155,
            scrollbar_thumb_hover: 0x475569,

            button: 0x1e293b,
            button_hover: 0x334155,
            button_active: 0x475569,
            button_foreground: 0xe2e8f0,

            list_hover: 0x1e293b,
            list_active: 0x172554,
            list_active_border: 0x3b82f6,
            drag_border: 0x60a5fa,
            skeleton: 0x1e293b,
            switch: 0x334155,
            switch_thumb: 0xffffff,
        }
    }
}

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn apply_palette(theme: &mut Theme, p: &Palette) {
    theme.background = c(p.background);
    theme.foreground = c(p.foreground);
    theme.muted = c(p.muted);
    theme.muted_foreground = c(p.muted_foreground);
    theme.border = c(p.border);
    theme.input = c(p.input);
    theme.popover = c(p.popover);
    theme.popover_foreground = c(p.popover_foreground);

    theme.primary = c(p.primary);
    theme.primary_foreground = c(p.primary_foreground);
    theme.primary_hover = c(p.primary_hover);
    theme.primary_active = c(p.primary_active);
    theme.button_primary = c(p.button_primary);
    theme.button_primary_hover = c(p.button_primary_hover);
    theme.button_primary_active = c(p.button_primary_active);
    theme.button_primary_foreground = c(p.button_primary_foreground);

    theme.secondary = c(p.secondary);
    theme.secondary_foreground = c(p.secondary_foreground);
    theme.secondary_hover = c(p.secondary_hover);
    theme.secondary_active = c(p.secondary_active);
    theme.button_secondary = c(p.button_secondary);
    theme.button_secondary_hover = c(p.button_secondary_hover);
    theme.button_secondary_active = c(p.button_secondary_active);
    theme.button_secondary_foreground = c(p.button_secondary_foreground);

    theme.accent = c(p.accent);
    theme.accent_foreground = c(p.accent_foreground);

    theme.success = c(p.success);
    theme.success_foreground = c(p.success_foreground);
    theme.success_hover = c(p.success_hover);
    theme.success_active = c(p.success_active);
    theme.button_success = c(p.button_success);
    theme.button_success_hover = c(p.button_success_hover);
    theme.button_success_active = c(p.button_success_active);
    theme.button_success_foreground = c(p.button_success_foreground);

    theme.warning = c(p.warning);
    theme.warning_foreground = c(p.warning_foreground);
    theme.warning_hover = c(p.warning_hover);
    theme.warning_active = c(p.warning_active);
    theme.button_warning = c(p.button_warning);
    theme.button_warning_hover = c(p.button_warning_hover);
    theme.button_warning_active = c(p.button_warning_active);
    theme.button_warning_foreground = c(p.button_warning_foreground);

    theme.danger = c(p.danger);
    theme.danger_foreground = c(p.danger_foreground);
    theme.danger_hover = c(p.danger_hover);
    theme.danger_active = c(p.danger_active);
    theme.button_danger = c(p.button_danger);
    theme.button_danger_hover = c(p.button_danger_hover);
    theme.button_danger_active = c(p.button_danger_active);
    theme.button_danger_foreground = c(p.button_danger_foreground);

    theme.info = c(p.info);
    theme.info_foreground = c(p.info_foreground);
    theme.info_hover = c(p.info_hover);
    theme.info_active = c(p.info_active);
    theme.button_info = c(p.button_info);
    theme.button_info_hover = c(p.button_info_hover);
    theme.button_info_active = c(p.button_info_active);
    theme.button_info_foreground = c(p.button_info_foreground);

    theme.ring = c(p.ring);
    theme.selection = c(p.selection);
    theme.caret = c(p.caret);

    theme.sidebar = c(p.sidebar);
    theme.sidebar_foreground = c(p.sidebar_foreground);
    theme.sidebar_border = c(p.sidebar_border);
    theme.sidebar_accent = c(p.sidebar_accent);
    theme.sidebar_accent_foreground = c(p.sidebar_accent_foreground);
    theme.sidebar_primary = c(p.sidebar_primary);
    theme.sidebar_primary_foreground = c(p.sidebar_primary_foreground);

    theme.scrollbar = c(p.scrollbar);
    theme.scrollbar_thumb = c(p.scrollbar_thumb);
    theme.scrollbar_thumb_hover = c(p.scrollbar_thumb_hover);

    theme.button = c(p.button);
    theme.button_hover = c(p.button_hover);
    theme.button_active = c(p.button_active);
    theme.button_foreground = c(p.button_foreground);

    theme.list_hover = c(p.list_hover);
    theme.list_active = c(p.list_active);
    theme.list_active_border = c(p.list_active_border);
    theme.drag_border = c(p.drag_border);
    theme.skeleton = c(p.skeleton);
    theme.switch = c(p.switch);
    theme.switch_thumb = c(p.switch_thumb);
    theme.title_bar = c(p.background);
    theme.title_bar_border = c(p.border);
    theme.status_bar = c(p.background);
    theme.status_bar_border = c(p.border);
    theme.window_border = c(p.border);
    theme.link = c(p.primary);
    theme.link_hover = c(p.primary_hover);
    theme.link_active = c(p.primary_active);

    // Keep editor surfaces aligned with the active palette.
    let mut highlight = (*theme.highlight_theme).clone();
    highlight.style.editor_background = Some(c(p.popover));
    highlight.style.editor_foreground = Some(c(p.foreground));
    highlight.style.editor_line_number = Some(c(p.muted_foreground));
    highlight.style.editor_active_line_number = Some(c(p.foreground));
    highlight.style.editor_active_line = Some(c(p.muted).opacity(0.5));
    highlight.style.editor_gutter_background = Some(c(p.muted));
    highlight.style.editor_invisible = Some(c(p.muted_foreground).opacity(0.4));
    theme.highlight_theme = std::sync::Arc::new(highlight);
}

/// Apply RSyncor's light or dark palette on top of the active base theme.
pub fn apply(cx: &mut App) {
    let dark = Theme::global(cx).is_dark();
    let palette = if dark {
        Palette::dark()
    } else {
        Palette::light()
    };
    Theme::update(cx, move |theme| {
        apply_palette(theme, &palette);
    });
}
