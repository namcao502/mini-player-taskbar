use std::fmt;

const TAG_MARKER: &str = "/tag/";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReleaseVersion(pub u32, pub u32, pub u32);

impl fmt::Display for ReleaseVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Reads the version out of a `/releases/tag/vX.Y.Z` redirect location.
pub fn parse_release_version(location: &str) -> Option<ReleaseVersion> {
    let at = location.rfind(TAG_MARKER)?;
    let tag = location[at + TAG_MARKER.len()..].trim_start_matches(['v', 'V']);
    let parts = tag
        .split('.')
        .map(|p| p.parse::<u32>().ok())
        .collect::<Option<Vec<u32>>>()?;
    match parts.as_slice() {
        [major, minor] => Some(ReleaseVersion(*major, *minor, 0)),
        [major, minor, patch] => Some(ReleaseVersion(*major, *minor, *patch)),
        _ => None,
    }
}

pub fn is_newer_release(latest: &ReleaseVersion, current: &ReleaseVersion) -> bool {
    latest > current
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_release_version_reads_tag() {
        let url = "https://github.com/o/r/releases/tag/v1.2.3";
        assert_eq!(parse_release_version(url), Some(ReleaseVersion(1, 2, 3)));
        assert_eq!(parse_release_version("x/tag/V2.0"), Some(ReleaseVersion(2, 0, 0)));
        assert_eq!(parse_release_version("x/tag/vabc"), None);
        assert_eq!(parse_release_version("x/tag/v1"), None);
    }

    #[test]
    fn parse_release_version_none_without_tag() {
        assert_eq!(parse_release_version("https://github.com/o/r/releases"), None);
        assert_eq!(parse_release_version(""), None);
    }

    #[test]
    fn is_newer_release_compares() {
        let a = ReleaseVersion(1, 2, 3);
        assert!(is_newer_release(&ReleaseVersion(1, 10, 0), &a));
        assert!(!is_newer_release(&a, &a));
        assert!(!is_newer_release(&ReleaseVersion(1, 2, 2), &a));
        assert_eq!(a.to_string(), "1.2.3");
    }
}
