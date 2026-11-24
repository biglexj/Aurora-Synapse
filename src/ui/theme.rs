//! Gestión de temas y tokens semánticos de Synapse (Aurora y Clásico).
//!
//! Implementa la paleta compartida `biglex-app-base.json` v1.0.0 según
//! `Docs/global/design/app-colors.md` y preserva la paleta previa Clásico.

use crate::platform::config::{ThemeFamily, ThemeMode};
use gpui_kit::{App, Hsla, Window, WindowAppearance, rgb};

pub fn hex(valor: u32) -> Hsla {
    Hsla::from(rgb(valor))
}

pub fn hexa(valor: u32, alfa: f32) -> Hsla {
    let mut color = hex(valor);
    color.a = alfa;
    color
}

pub fn parse_hex_color(raw: &str) -> Option<u32> {
    let stripped = raw.trim().trim_start_matches('#');
    if stripped.len() != 6 {
        return None;
    }
    u32::from_str_radix(stripped, 16).ok()
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub background: u32,
    pub surface: u32,
    pub surface_raised: u32,
    pub field: u32,
    pub foreground: u32,
    pub muted: u32,
    pub border_subtle: u32,
    pub control_border: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub accent_foreground: u32,
    pub accent_hover: u32,
    pub accent_pressed: u32,
    pub surface_hover: u32,
    pub surface_raised_hover: u32,
    pub surface_pressed: u32,
    pub selection: u32,
    pub focus_ring: u32,
    pub disabled_surface: u32,
    pub disabled_foreground: u32,
    pub scrim_alpha: f32,
    pub success: u32,
    pub warning: u32,
    pub error: u32,
    pub info: u32,
}

pub const AURORA_DARK: Palette = Palette {
    dark: true,
    background: 0x020908,
    surface: 0x071512,
    surface_raised: 0x0B1D18,
    field: 0x040D0B,
    foreground: 0xFFFFFF,
    muted: 0x93AAA3,
    border_subtle: 0x28453E,
    control_border: 0x5A8377,
    accent: 0x00C9B9,
    on_accent: 0x000000,
    accent_foreground: 0x00C9B9,
    accent_hover: 0x40DFD1,
    accent_pressed: 0x00AB9D,
    surface_hover: 0x10211C,
    surface_raised_hover: 0x142923,
    surface_pressed: 0x091713,
    selection: 0x12352D,
    focus_ring: 0x00C9B9,
    disabled_surface: 0x142723,
    disabled_foreground: 0x93AAA3,
    scrim_alpha: 0.56,
    success: 0x10B981,
    warning: 0xF59E0B,
    error: 0xF43F5E,
    info: 0x00C9B9,
};

pub const AURORA_LIGHT: Palette = Palette {
    dark: false,
    background: 0xFAFFFD,
    surface: 0xF6FBF9,
    surface_raised: 0xEAF6F1,
    field: 0xFFFFFF,
    foreground: 0x000000,
    muted: 0x51665E,
    border_subtle: 0xC3DAD3,
    control_border: 0x69877E,
    accent: 0x00C9B9,
    on_accent: 0x000000,
    accent_foreground: 0x00695F,
    accent_hover: 0x40DFD1,
    accent_pressed: 0x00AB9D,
    surface_hover: 0xFBFEFC,
    surface_raised_hover: 0xF2FAF6,
    surface_pressed: 0xDEEEE7,
    selection: 0xD4EFE8,
    focus_ring: 0x00695F,
    disabled_surface: 0xE2EBE7,
    disabled_foreground: 0x51665E,
    scrim_alpha: 0.32,
    success: 0x059669,
    warning: 0xD97706,
    error: 0xE11D48,
    info: 0x00695F,
};

pub const CLASSIC_DARK: Palette = Palette {
    dark: true,
    background: 0x080C14,
    surface: 0x0F1523,
    surface_raised: 0x161F33,
    field: 0x0C111D,
    foreground: 0xF8FAFC,
    muted: 0x94A3B8,
    border_subtle: 0x243047,
    control_border: 0x475569,
    accent: 0x3B82F6,
    on_accent: 0xFFFFFF,
    accent_foreground: 0x60A5FA,
    accent_hover: 0x60A5FA,
    accent_pressed: 0x2563EB,
    surface_hover: 0x1A243B,
    surface_raised_hover: 0x212D47,
    surface_pressed: 0x131B2E,
    selection: 0x1E3A5F,
    focus_ring: 0x60A5FA,
    disabled_surface: 0x1A2233,
    disabled_foreground: 0x64748B,
    scrim_alpha: 0.56,
    success: 0x10B981,
    warning: 0xF59E0B,
    error: 0xF43F5E,
    info: 0x38BDF8,
};

pub const CLASSIC_LIGHT: Palette = Palette {
    dark: false,
    background: 0xF1F5F9,
    surface: 0xFFFFFF,
    surface_raised: 0xF8FAFC,
    field: 0xFFFFFF,
    foreground: 0x0F172A,
    muted: 0x475569,
    border_subtle: 0xCBD5E1,
    control_border: 0x64748B,
    accent: 0x2563EB,
    on_accent: 0xFFFFFF,
    accent_foreground: 0x1D4ED8,
    accent_hover: 0x3B82F6,
    accent_pressed: 0x1E40AF,
    surface_hover: 0xF8FAFC,
    surface_raised_hover: 0xEFF6FF,
    surface_pressed: 0xE2E8F0,
    selection: 0xDBEAFE,
    focus_ring: 0x2563EB,
    disabled_surface: 0xE2E8F0,
    disabled_foreground: 0x64748B,
    scrim_alpha: 0.32,
    success: 0x059669,
    warning: 0xD97706,
    error: 0xE11D48,
    info: 0x0284C7,
};

pub fn is_system_dark(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

pub fn resolve_palette(
    family: ThemeFamily,
    mode: ThemeMode,
    system_appearance: WindowAppearance,
) -> Palette {
    let dark = match mode {
        ThemeMode::Dark => true,
        ThemeMode::Light => false,
        ThemeMode::System => is_system_dark(system_appearance),
    };
    match (family, dark) {
        (ThemeFamily::Aurora, true) => AURORA_DARK,
        (ThemeFamily::Aurora, false) => AURORA_LIGHT,
        (ThemeFamily::Classic, true) => CLASSIC_DARK,
        (ThemeFamily::Classic, false) => CLASSIC_LIGHT,
    }
}

pub fn apply_gpui_theme(
    family: ThemeFamily,
    mode: ThemeMode,
    system_appearance: WindowAppearance,
    window: Option<&mut Window>,
    cx: &mut App,
) -> Palette {
    let p = resolve_palette(family, mode, system_appearance);
    let kit_mode = if p.dark {
        gpui_kit::component::ThemeMode::Dark
    } else {
        gpui_kit::component::ThemeMode::Light
    };
    gpui_kit::component::Theme::change(kit_mode, window, cx);
    gpui_kit::component::Theme::update(cx, |theme| {
        theme.font_family = "Segoe UI".into();
        theme.background = rgb(p.background).into();
        theme.foreground = rgb(p.foreground).into();
        theme.muted_foreground = rgb(p.muted).into();
        theme.primary = rgb(p.accent).into();
        theme.primary_hover = rgb(p.accent_hover).into();
        theme.primary_active = rgb(p.accent_pressed).into();
        theme.primary_foreground = rgb(p.on_accent).into();
        theme.button_primary = rgb(p.accent).into();
        theme.button_primary_hover = rgb(p.accent_hover).into();
        theme.button_primary_active = rgb(p.accent_pressed).into();
        theme.button_primary_foreground = rgb(p.on_accent).into();
        theme.button_secondary = rgb(p.surface).into();
        theme.button_secondary_hover = rgb(p.surface_hover).into();
        theme.button_secondary_active = rgb(p.surface_pressed).into();
        theme.button_secondary_foreground = rgb(p.foreground).into();
        theme.secondary = rgb(p.surface).into();
        theme.secondary_hover = rgb(p.surface_hover).into();
        theme.secondary_active = rgb(p.surface_pressed).into();
        theme.secondary_foreground = rgb(p.foreground).into();
        theme.border = rgb(p.border_subtle).into();
        theme.input = rgb(p.control_border).into();
        theme.ring = rgb(p.focus_ring).into();
        theme.selection = rgb(p.selection).into();
        theme.popover = rgb(p.surface_raised).into();
        theme.popover_foreground = rgb(p.foreground).into();
    });
    p
}
