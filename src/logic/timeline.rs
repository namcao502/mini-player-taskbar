//! Playback timeline math. Times are 100ns ticks like WinRT `TimeSpan`.

const TICKS_PER_MS: i64 = 10_000;
const END_SLACK: i64 = 15_000_000;
const MAX_STAMP_AGE_MS: i64 = 12 * 3_600_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeline {
    pub start: i64,
    pub end: i64,
    pub position: i64,
    pub updated_unix_ms: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackStatus {
    Closed,
    Opened,
    Changing,
    Stopped,
    Playing,
    Paused,
}

/// A finished item (stopped/closed or run to its end); a track paused mid-way is not ended.
pub fn has_ended(status: PlaybackStatus, timeline: &Timeline) -> bool {
    if matches!(status, PlaybackStatus::Stopped | PlaybackStatus::Closed) {
        return true;
    }
    if timeline.end <= timeline.start {
        return false;
    }
    timeline.position >= timeline.end - END_SLACK
}

/// Interpolated position. The app's own timestamp wins when plausible; otherwise the
/// monotonic time since the snapshot changed (`anchor_elapsed_ms`) is used.
pub fn current_position(
    timeline: &Timeline,
    is_playing: bool,
    now_unix_ms: i64,
    anchor_elapsed_ms: i64,
) -> i64 {
    let mut pos = timeline.position;
    if is_playing {
        let elapsed_ms = match timeline.updated_unix_ms {
            Some(updated) if updated > now_unix_ms - MAX_STAMP_AGE_MS && updated <= now_unix_ms => {
                now_unix_ms - updated
            }
            _ => anchor_elapsed_ms,
        };
        if elapsed_ms > 0 {
            pos += elapsed_ms * TICKS_PER_MS;
        }
    }
    if pos < timeline.start {
        pos = timeline.start;
    }
    if timeline.end > timeline.start && pos > timeline.end {
        pos = timeline.end;
    }
    pos
}

/// Played fraction; `None` when the duration is unknown.
pub fn progress_fraction(timeline: &Timeline, position: i64) -> Option<f64> {
    let duration = timeline.end - timeline.start;
    if duration <= 0 {
        return None;
    }
    Some((position - timeline.start) as f64 / duration as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEC: i64 = 10_000_000;

    fn tl(start: i64, end: i64, position: i64, updated: Option<i64>) -> Timeline {
        Timeline { start, end, position, updated_unix_ms: updated }
    }

    #[test]
    fn has_ended_true_when_stopped_or_closed() {
        let t = tl(0, 100 * SEC, 0, None);
        assert!(has_ended(PlaybackStatus::Stopped, &t));
        assert!(has_ended(PlaybackStatus::Closed, &t));
    }

    #[test]
    fn has_ended_false_when_duration_unknown() {
        assert!(!has_ended(PlaybackStatus::Paused, &tl(0, 0, 50 * SEC, None)));
    }

    #[test]
    fn has_ended_true_within_last_1_5s() {
        let t = tl(0, 100 * SEC, 99 * SEC, None);
        assert!(has_ended(PlaybackStatus::Paused, &t));
    }

    #[test]
    fn has_ended_false_mid_track() {
        let t = tl(0, 100 * SEC, 50 * SEC, None);
        assert!(!has_ended(PlaybackStatus::Paused, &t));
    }

    #[test]
    fn current_position_uses_app_timestamp_when_recent() {
        let t = tl(0, 100 * SEC, 10 * SEC, Some(1_000_000 - 2_000));
        assert_eq!(current_position(&t, true, 1_000_000, 99_999), 12 * SEC);
    }

    #[test]
    fn current_position_falls_back_to_anchor_when_timestamp_stale() {
        let now = 1_000_000_000;
        let stale = now - 13 * 3_600_000;
        let t = tl(0, 100 * SEC, 10 * SEC, Some(stale));
        assert_eq!(current_position(&t, true, now, 3_000), 13 * SEC);
        let no_stamp = tl(0, 100 * SEC, 10 * SEC, None);
        assert_eq!(current_position(&no_stamp, true, now, 3_000), 13 * SEC);
    }

    #[test]
    fn current_position_frozen_when_paused() {
        let t = tl(0, 100 * SEC, 10 * SEC, Some(1_000_000 - 2_000));
        assert_eq!(current_position(&t, false, 1_000_000, 5_000), 10 * SEC);
    }

    #[test]
    fn current_position_clamped_to_end() {
        let t = tl(0, 100 * SEC, 99 * SEC, None);
        assert_eq!(current_position(&t, true, 1_000_000, 50_000), 100 * SEC);
        let below = tl(5 * SEC, 100 * SEC, SEC, None);
        assert_eq!(current_position(&below, false, 0, 0), 5 * SEC);
    }

    #[test]
    fn progress_fraction_none_without_duration() {
        assert_eq!(progress_fraction(&tl(0, 0, 0, None), 0), None);
    }

    #[test]
    fn progress_fraction_half_mid_track() {
        let t = tl(10 * SEC, 30 * SEC, 0, None);
        assert_eq!(progress_fraction(&t, 20 * SEC), Some(0.5));
    }
}
