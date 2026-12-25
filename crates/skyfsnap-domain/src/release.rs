//! Published versions of the app and where to get them.

use std::fmt;

/// Address that GitHub redirects to the newest release, `<RELEASES_URL>/tag/v1.2.3`.
pub const LATEST_RELEASE_PATH: &str = "/SKYF-Solutions/SkyfSnap/releases/latest";
pub const RELEASES_URL: &str = "https://github.com/SKYF-Solutions/SkyfSnap/releases";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u16, u16, u16);

impl Version {
    /// The running app.
    pub fn current() -> Self {
        Self::parse(crate::APP_VERSION).unwrap_or(Self(0, 0, 0))
    }

    /// Accepts exactly `1.2.3` or `v1.2.3`.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
        let mut next = || {
            let part = parts.next()?;
            let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            digits.then(|| part.parse().ok()).flatten()
        };
        let version = Self(next()?, next()?, next()?);
        parts.next().is_none().then_some(version)
    }

    /// Reads the version out of the address GitHub redirects to. Anything but a release of this
    /// app is refused.
    pub fn from_release_url(url: &str) -> Option<Self> {
        Self::parse(url.strip_prefix(RELEASES_URL)?.strip_prefix("/tag/")?)
    }

    pub fn page(self) -> String {
        format!("{RELEASES_URL}/tag/v{self}")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_as_numbers() {
        let v = |s| Version::parse(s).expect(s);
        assert!(v("0.1.10") > v("0.1.9"));
        assert!(v("v1.0.0") > v("0.99.99"));
        assert_eq!(v("v0.1.3"), v("0.1.3"));
        assert!(Version::current() > Version(0, 0, 0));
        for bad in [
            "",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "1.2.+3",
            "1.2.3-beta",
            "1.2.99999",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_trusts_release_pages_of_this_app() {
        let url = "https://github.com/SKYF-Solutions/SkyfSnap/releases/tag/v0.2.0";
        let version = Version::from_release_url(url).expect("release");
        assert_eq!(version.page(), url);
        for bad in [
            "https://github.com/SKYF-Solutions/SkyfSnap/releases",
            "https://github.com/other/app/releases/tag/v9.0.0",
            "https://example.com/SKYF-Solutions/SkyfSnap/releases/tag/v9.0.0",
            "https://github.com/SKYF-Solutions/SkyfSnap/releases/tag/v9.0.0/../x",
        ] {
            assert_eq!(Version::from_release_url(bad), None, "{bad}");
        }
    }
}
