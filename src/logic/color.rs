//! Taskbar color sampling helpers. Colors are `0x00BBGGRR` like `COLORREF`.
use std::cmp::Reverse;
use std::collections::HashMap;

const COLOR_MASK: u32 = 0x00FF_FFFF;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// An auto-hidden taskbar sits mostly off-screen and samples as black, so only a fully
/// visible one is trustworthy.
pub fn is_fully_on_screen(tray: &ScreenRect, monitor: &ScreenRect) -> bool {
    tray.left >= monitor.left
        && tray.top >= monitor.top
        && tray.right <= monitor.right
        && tray.bottom <= monitor.bottom
}

/// Most frequent color, high byte dropped. Ties go to the numerically smallest color.
pub fn mode_color(pixels: &[u32]) -> Option<u32> {
    let mut counts: HashMap<u32, usize> = HashMap::new();
    for pixel in pixels {
        *counts.entry(pixel & COLOR_MASK).or_insert(0) += 1;
    }
    counts
        .into_iter()
        .max_by_key(|&(color, count)| (count, Reverse(color)))
        .map(|(color, _)| color)
}

fn channels(color: u32) -> (i32, i32, i32) {
    (
        (color & 0xFF) as i32,
        ((color >> 8) & 0xFF) as i32,
        ((color >> 16) & 0xFF) as i32,
    )
}

pub fn is_light(color: u32) -> bool {
    let (r, g, b) = channels(color);
    (r * 299 + g * 587 + b * 114) / 1000 >= 128
}

/// Nudges a color away from itself: darkens a light one, lightens a dark one.
pub fn shade(color: u32, amount: i32) -> u32 {
    let delta = if is_light(color) { -amount } else { amount };
    let (r, g, b) = channels(color);
    let clamp = |v: i32| (v + delta).clamp(0, 255) as u32;
    clamp(r) | (clamp(g) << 8) | (clamp(b) << 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> ScreenRect {
        ScreenRect { left, top, right, bottom }
    }

    #[test]
    fn is_fully_on_screen_false_when_auto_hidden() {
        let tray = rect(0, 1078, 1920, 1118);
        assert!(!is_fully_on_screen(&tray, &rect(0, 0, 1920, 1080)));
    }

    #[test]
    fn is_fully_on_screen_true_on_second_monitor() {
        let tray = rect(1920, 1040, 3840, 1080);
        assert!(is_fully_on_screen(&tray, &rect(1920, 0, 3840, 1080)));
    }

    #[test]
    fn mode_color_picks_most_common() {
        let pixels = [0xFF10_1010, 0x0020_2020, 0x0010_1010, 0x0010_1010];
        assert_eq!(mode_color(&pixels), Some(0x0010_1010));
    }

    #[test]
    fn mode_color_none_when_empty() {
        assert_eq!(mode_color(&[]), None);
    }

    #[test]
    fn is_light_threshold() {
        assert!(is_light(0x00FF_FFFF));
        assert!(!is_light(0x0010_1010));
        assert!(is_light(0x0080_8080));
        assert!(!is_light(0x007F_7F7F));
    }

    #[test]
    fn shade_moves_away_from_background() {
        assert_eq!(shade(0x0010_1010, 24), 0x0028_2828);
        assert_eq!(shade(0x00EE_EEEE, 24), 0x00D6_D6D6);
        assert_eq!(shade(0x00FF_FFFF, 300), 0);
        assert_eq!(shade(0, 300), 0x00FF_FFFF);
    }
}
