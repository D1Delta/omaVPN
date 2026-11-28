use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

use ratatui::style::Color;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeFingerprint {
    pub name: String,
    pub mtime: Option<SystemTime>,
    pub len: u64,
}

#[derive(Debug, Clone)]
pub struct Theme {
    pub name: String,
    pub is_light: bool,
    pub fingerprint: ThemeFingerprint,

    // Base surfaces & borders
    pub bg_base: Color,
    pub surface_card: Color,
    pub surface_card_hover: Color,
    pub surface_selected: Color,
    pub border_subtle: Color,

    // Typography
    pub text_primary: Color,
    pub text_bright: Color,
    pub text_muted: Color,
    pub text_on_accent: Color,

    // Semantic accents
    pub accent: Color,
    pub cyan: Color,
    pub green: Color,
    pub green_bright: Color,
    pub amber: Color,
    pub red: Color,
    pub magenta: Color,

    // Big Center Power Button states
    pub btn_idle_bg: Color,
    pub btn_idle_hover_bg: Color,
    pub btn_idle_outline: Color,

    pub btn_connected_bg: Color,
    pub btn_connected_hover_bg: Color,
    pub btn_connected_outline: Color,
    pub btn_connected_subtext: Color,

    pub btn_busy_bg: Color,
    pub btn_busy_hover_bg: Color,
    pub btn_busy_outline: Color,
}

impl Theme {
    pub fn load() -> Self {
        if let Some((colors_path, name_path)) = locate_omarchy_theme_files() {
            if let Ok(raw) = fs::read_to_string(&colors_path) {
                let meta = fs::metadata(&colors_path).ok();
                let mtime = meta.as_ref().and_then(|m| m.modified().ok());
                let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                let name = name_path
                    .and_then(|p| fs::read_to_string(p).ok())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "omarchy".to_string());

                let fp = ThemeFingerprint { name: name.clone(), mtime, len };
                if let Some(theme) = Self::from_omarchy_toml(&name, &raw, fp) {
                    return theme;
                }
            }
        }

        Self::ansi_fallback()
    }

    pub fn current_fingerprint() -> ThemeFingerprint {
        if let Some((colors_path, name_path)) = locate_omarchy_theme_files() {
            let meta = fs::metadata(&colors_path).ok();
            let mtime = meta.as_ref().and_then(|m| m.modified().ok());
            let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let name = name_path
                .and_then(|p| fs::read_to_string(p).ok())
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            ThemeFingerprint { name, mtime, len }
        } else {
            ThemeFingerprint {
                name: "ansi-default".to_string(),
                mtime: None,
                len: 0,
            }
        }
    }

    pub fn from_omarchy_toml(
        name: &str,
        raw: &str,
        fingerprint: ThemeFingerprint,
    ) -> Option<Self> {
        let map = parse_simple_toml(raw);
        let is_light = map
            .get("mode")
            .map(|m| m.eq_ignore_ascii_case("light"))
            .unwrap_or(false);

        let bg_rgb = get_rgb(&map, "background")?;
        let fg_rgb = get_rgb(&map, "foreground")?;
        let bright_fg_rgb = get_rgb(&map, "bright_foreground").unwrap_or(fg_rgb);
        let light_fg_rgb = get_rgb(&map, "light_foreground")
            .or_else(|| get_rgb(&map, "muted"))
            .unwrap_or_else(|| blend(fg_rgb, bg_rgb, 0.45));
        let muted_rgb = get_rgb(&map, "muted").unwrap_or_else(|| blend(fg_rgb, bg_rgb, 0.55));

        let card_rgb = get_rgb(&map, "lighter_background")
            .unwrap_or_else(|| blend(bg_rgb, fg_rgb, if is_light { 0.06 } else { 0.08 }));
        let selection_rgb = get_rgb(&map, "selection")
            .unwrap_or_else(|| blend(bg_rgb, fg_rgb, if is_light { 0.14 } else { 0.16 }));

        let accent_rgb = get_rgb(&map, "accent")
            .or_else(|| get_rgb(&map, "blue"))
            .or_else(|| get_rgb(&map, "cyan"))
            .unwrap_or(fg_rgb);
        let cyan_rgb = get_rgb(&map, "bright_cyan")
            .or_else(|| get_rgb(&map, "cyan"))
            .unwrap_or(accent_rgb);
        let green_rgb = get_rgb(&map, "green").unwrap_or((95, 135, 95));
        let bright_green_rgb = get_rgb(&map, "bright_green").unwrap_or(green_rgb);
        let yellow_rgb = get_rgb(&map, "bright_yellow")
            .or_else(|| get_rgb(&map, "yellow"))
            .or_else(|| get_rgb(&map, "orange"))
            .unwrap_or((215, 153, 33));
        let red_rgb = get_rgb(&map, "bright_red")
            .or_else(|| get_rgb(&map, "red"))
            .unwrap_or((204, 36, 29));
        let magenta_rgb = get_rgb(&map, "bright_magenta")
            .or_else(|| get_rgb(&map, "magenta"))
            .unwrap_or(accent_rgb);

        // Button surfaces blend the theme's own card/selection surfaces with semantic accents
        let idle_tint = if is_light { 0.14 } else { 0.22 };
        let idle_hover_tint = if is_light { 0.24 } else { 0.34 };
        let conn_tint = if is_light { 0.18 } else { 0.28 };
        let conn_hover_tint = if is_light { 0.28 } else { 0.40 };

        let btn_idle_bg = rgb(blend(card_rgb, accent_rgb, idle_tint));
        let btn_idle_hover_bg = rgb(blend(selection_rgb, accent_rgb, idle_hover_tint));
        let btn_idle_outline = rgb(brighten_towards(
            accent_rgb,
            if is_light { (0, 0, 0) } else { (255, 255, 255) },
            0.18,
        ));

        let btn_connected_bg = rgb(blend(card_rgb, green_rgb, conn_tint));
        let btn_connected_hover_bg = rgb(blend(selection_rgb, bright_green_rgb, conn_hover_tint));
        let btn_connected_outline = rgb(brighten_towards(
            bright_green_rgb,
            if is_light { (0, 0, 0) } else { (255, 255, 255) },
            0.22,
        ));
        let btn_connected_subtext = rgb(blend(bright_fg_rgb, bright_green_rgb, 0.35));

        let btn_busy_bg = rgb(blend(card_rgb, yellow_rgb, 0.24));
        let btn_busy_hover_bg = rgb(blend(selection_rgb, yellow_rgb, 0.35));
        let btn_busy_outline = rgb(yellow_rgb);

        let border_subtle = rgb(blend(bg_rgb, muted_rgb, 0.65));
        let surface_selected = rgb(blend(selection_rgb, accent_rgb, 0.28));

        // Ensure crisp contrast on active tab pill regardless of accent luminance
        let lum = luminance(accent_rgb);
        let text_on_accent = if lum > 145 {
            Color::Rgb(18, 18, 22)
        } else {
            Color::Rgb(248, 250, 252)
        };

        Some(Self {
            name: name.to_string(),
            is_light,
            fingerprint,
            bg_base: rgb(bg_rgb),
            surface_card: rgb(card_rgb),
            surface_card_hover: rgb(selection_rgb),
            surface_selected,
            border_subtle,
            text_primary: rgb(fg_rgb),
            text_bright: rgb(bright_fg_rgb),
            text_muted: rgb(light_fg_rgb),
            text_on_accent,
            accent: rgb(accent_rgb),
            cyan: rgb(cyan_rgb),
            green: rgb(green_rgb),
            green_bright: rgb(bright_green_rgb),
            amber: rgb(yellow_rgb),
            red: rgb(red_rgb),
            magenta: rgb(magenta_rgb),
            btn_idle_bg,
            btn_idle_hover_bg,
            btn_idle_outline,
            btn_connected_bg,
            btn_connected_hover_bg,
            btn_connected_outline,
            btn_connected_subtext,
            btn_busy_bg,
            btn_busy_hover_bg,
            btn_busy_outline,
        })
    }

    pub fn ansi_fallback() -> Self {
        Self {
            name: "terminal (ANSI)".to_string(),
            is_light: false,
            fingerprint: ThemeFingerprint {
                name: "ansi-default".to_string(),
                mtime: None,
                len: 0,
            },
            bg_base: Color::Reset,
            surface_card: Color::DarkGray,
            surface_card_hover: Color::DarkGray,
            surface_selected: Color::Blue,
            border_subtle: Color::DarkGray,
            text_primary: Color::Reset,
            text_bright: Color::White,
            text_muted: Color::Gray,
            text_on_accent: Color::Black,
            accent: Color::Cyan,
            cyan: Color::Cyan,
            green: Color::Green,
            green_bright: Color::LightGreen,
            amber: Color::Yellow,
            red: Color::Red,
            magenta: Color::Magenta,
            btn_idle_bg: Color::DarkGray,
            btn_idle_hover_bg: Color::DarkGray,
            btn_idle_outline: Color::LightCyan,
            btn_connected_bg: Color::Green,
            btn_connected_hover_bg: Color::Green,
            btn_connected_outline: Color::LightGreen,
            btn_connected_subtext: Color::White,
            btn_busy_bg: Color::Yellow,
            btn_busy_hover_bg: Color::Yellow,
            btn_busy_outline: Color::LightYellow,
        }
    }
}

fn locate_omarchy_theme_files() -> Option<(PathBuf, Option<PathBuf>)> {
    let mut roots = Vec::new();

    if let Some(state_home) = env::var_os("XDG_STATE_HOME") {
        roots.push(PathBuf::from(state_home).join("omarchy").join("current"));
    }
    if let Some(home) = env::var_os("HOME") {
        let home = PathBuf::from(home);
        roots.push(home.join(".local").join("state").join("omarchy").join("current"));
        roots.push(home.join(".config").join("omarchy").join("current"));
    }
    if let Some(cfg_home) = env::var_os("XDG_CONFIG_HOME") {
        roots.push(PathBuf::from(cfg_home).join("omarchy").join("current"));
    }

    for current_dir in roots {
        let colors = current_dir.join("theme").join("colors.toml");
        if colors.is_file() {
            let name_file = current_dir.join("theme.name");
            let name_opt = if name_file.is_file() {
                Some(name_file)
            } else {
                None
            };
            return Some((colors, name_opt));
        }
    }
    None
}

fn parse_simple_toml(raw: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let mut val = v.trim();
        // Strip inline comments only outside quotes
        if !val.starts_with('"') && !val.starts_with('\'') {
            if let Some((before, _)) = val.split_once('#') {
                val = before.trim();
            }
        }
        let unquoted = val.trim_matches('"').trim_matches('\'').trim();
        out.insert(key, unquoted.to_string());
    }
    out
}

fn get_rgb(map: &HashMap<String, String>, key: &str) -> Option<(u8, u8, u8)> {
    let val = map.get(key)?;
    parse_hex_rgb(val)
}

fn parse_hex_rgb(s: &str) -> Option<(u8, u8, u8)> {
    let hex = s
        .trim()
        .strip_prefix('#')
        .or_else(|| s.trim().strip_prefix("0x"))
        .unwrap_or(s.trim());
    if hex.len() == 6 {
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        Some((r, g, b))
    } else if hex.len() == 3 {
        let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
        let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
        let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
        Some((r, g, b))
    } else {
        None
    }
}

fn rgb((r, g, b): (u8, u8, u8)) -> Color {
    Color::Rgb(r, g, b)
}

fn blend(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    let r = (a.0 as f32 * (1.0 - t) + b.0 as f32 * t).round() as u8;
    let g = (a.1 as f32 * (1.0 - t) + b.1 as f32 * t).round() as u8;
    let bl = (a.2 as f32 * (1.0 - t) + b.2 as f32 * t).round() as u8;
    (r, g, bl)
}

fn brighten_towards(base: (u8, u8, u8), target: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    blend(base, target, t)
}

fn luminance((r, g, b): (u8, u8, u8)) -> u16 {
    ((299 * r as u32 + 587 * g as u32 + 114 * b as u32) / 1000) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_miasma_dark_and_catppuccin_latte_light_themes() {
        let miasma = r##"
mode = "dark"
accent = "#78824b"
selection = "#383838"
muted = "#666666"
background = "#222222"
lighter_background = "#2c2c2c"
foreground = "#c2c2b0"
light_foreground = "#8a8a7e"
bright_foreground = "#c2c2b0"
red = "#685742"
yellow = "#b36d43"
green = "#5f875f"
cyan = "#c9a554"
"##;
        let fp = ThemeFingerprint {
            name: "miasma".to_string(),
            mtime: None,
            len: miasma.len() as u64,
        };
        let t_dark = Theme::from_omarchy_toml("miasma", miasma, fp).expect("parsed miasma");
        assert!(!t_dark.is_light);
        assert_eq!(t_dark.name, "miasma");
        assert_eq!(t_dark.accent, Color::Rgb(0x78, 0x82, 0x4b));

        let latte = r##"
mode = "light"
accent = "#1e66f5"
selection = "#ccd0da"
muted = "#acb0be"
background = "#eff1f5"
lighter_background = "#dce0e8"
foreground = "#4c4f69"
light_foreground = "#5c5f77"
bright_foreground = "#4c4f69"
red = "#d20f39"
yellow = "#df8e1d"
green = "#40a02b"
cyan = "#179299"
"##;
        let fp2 = ThemeFingerprint {
            name: "catppuccin-latte".to_string(),
            mtime: None,
            len: latte.len() as u64,
        };
        let t_light =
            Theme::from_omarchy_toml("catppuccin-latte", latte, fp2).expect("parsed latte");
        assert!(t_light.is_light);
        assert_eq!(t_light.text_primary, Color::Rgb(0x4c, 0x4f, 0x69));
    }
}
