/// Prefer the current session while it plays, else the first playing one; with nothing
/// playing keep the current so a paused track stays visible.
pub fn pick_best<T: Clone + PartialEq>(
    current: Option<&T>,
    sessions: &[T],
    is_playing: impl Fn(&T) -> bool,
) -> Option<T> {
    if let Some(cur) = current {
        if is_playing(cur) {
            return Some(cur.clone());
        }
    }
    if let Some(found) = sessions.iter().find(|s| is_playing(s)) {
        return Some(found.clone());
    }
    current.cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_best_prefers_playing_current() {
        let sessions = [1, 2];
        assert_eq!(pick_best(Some(&1), &sessions, |s| *s == 1 || *s == 2), Some(1));
    }

    #[test]
    fn pick_best_takes_first_playing_other() {
        let sessions = [1, 2, 3];
        assert_eq!(pick_best(Some(&1), &sessions, |s| *s >= 2), Some(2));
    }

    #[test]
    fn pick_best_keeps_paused_current() {
        let sessions = [1, 2];
        assert_eq!(pick_best(Some(&1), &sessions, |_| false), Some(1));
        assert_eq!(pick_best::<i32>(None, &[], |_| false), None);
    }
}
