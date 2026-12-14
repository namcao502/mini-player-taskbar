//! Click zones, title row layout and scrolling math for the band.

const ROW_JOIN: &str = "  -  ";
const MARQUEE_PX_PER_SEC: u64 = 30;
/// Line height (px) the pixel metrics were designed against.
const REFERENCE_LINE_HEIGHT: f64 = 15.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Previous,
    PlayPause,
    Next,
}

pub fn zone_at(x: i32, width: i32) -> Option<Zone> {
    if width <= 0 {
        return None;
    }
    if x < width / 4 {
        Some(Zone::Previous)
    } else if x > width * 3 / 4 {
        Some(Zone::Next)
    } else {
        Some(Zone::PlayPause)
    }
}

/// Left edge of a zone, from the same fractions as `zone_at`.
pub fn zone_left(zone: Zone, width: i32) -> i32 {
    match zone {
        Zone::Previous => 0,
        Zone::PlayPause => width / 4,
        Zone::Next => width * 3 / 4,
    }
}

/// Up to two rows; when a row band is shorter than one line they collapse onto one.
pub fn split_rows(text: &str, height: i32, line_height: i32) -> Vec<String> {
    let mut rows = text.split('\n').take(2);
    let title = rows.next().unwrap_or("").to_string();
    let Some(artist) = rows.next() else {
        return vec![title];
    };
    if height > 0 && height / 2 < line_height {
        if artist.is_empty() {
            return vec![title];
        }
        return vec![format!("{title}{ROW_JOIN}{artist}")];
    }
    vec![title, artist.to_string()]
}

/// Scales a 96dpi-ish pixel metric by the font's line height, never below 1px.
/// Rounds half away from zero; C# `Math.Round` rounds half to even.
pub fn scale_metric(px: i32, line_height: i32) -> i32 {
    let scaled = (f64::from(px) * (f64::from(line_height) / REFERENCE_LINE_HEIGHT)).round();
    (scaled as i32).max(1)
}

/// Whole-pixel scroll offset at 30 px/s, wrapping at one text period.
pub fn marquee_offset(elapsed_ms: u64, period_px: i32) -> i32 {
    if period_px <= 0 {
        return 0;
    }
    ((elapsed_ms * MARQUEE_PX_PER_SEC / 1000) % period_px as u64) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_at_splits_quarters() {
        assert_eq!(zone_at(0, 400), Some(Zone::Previous));
        assert_eq!(zone_at(99, 400), Some(Zone::Previous));
        assert_eq!(zone_at(100, 400), Some(Zone::PlayPause));
        assert_eq!(zone_at(300, 400), Some(Zone::PlayPause));
        assert_eq!(zone_at(301, 400), Some(Zone::Next));
    }

    #[test]
    fn zone_at_none_when_no_width() {
        assert_eq!(zone_at(5, 0), None);
        assert_eq!(zone_at(5, -1), None);
    }

    #[test]
    fn zone_left_matches_zone_at_boundaries() {
        assert_eq!(zone_left(Zone::Previous, 400), 0);
        assert_eq!(zone_left(Zone::PlayPause, 400), 100);
        assert_eq!(zone_left(Zone::Next, 400), 300);
        assert_eq!(zone_at(zone_left(Zone::PlayPause, 400), 400), Some(Zone::PlayPause));
    }

    #[test]
    fn split_rows_two_rows_when_tall() {
        assert_eq!(split_rows("Song\nBand", 40, 15), vec!["Song", "Band"]);
    }

    #[test]
    fn split_rows_joins_when_short() {
        assert_eq!(split_rows("Song\nBand", 22, 15), vec!["Song  -  Band"]);
    }

    #[test]
    fn split_rows_title_only_when_artist_empty() {
        assert_eq!(split_rows("Song\n", 22, 15), vec!["Song"]);
        assert_eq!(split_rows("Song", 40, 15), vec!["Song"]);
    }

    #[test]
    fn split_rows_caps_at_two() {
        assert_eq!(split_rows("a\nb\nc", 40, 15), vec!["a", "b"]);
    }

    #[test]
    fn scale_metric_scales_and_floors_at_one() {
        assert_eq!(scale_metric(8, 15), 8);
        assert_eq!(scale_metric(8, 30), 16);
        assert_eq!(scale_metric(2, 1), 1);
    }

    #[test]
    fn marquee_offset_wraps_at_period() {
        assert_eq!(marquee_offset(1000, 100), 30);
        assert_eq!(marquee_offset(4000, 100), 20);
        assert_eq!(marquee_offset(1000, 0), 0);
    }
}
