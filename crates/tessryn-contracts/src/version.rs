use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A contract schema version, written `"MAJOR.MINOR"` in JSON.
///
/// Schemas are versioned separately from the SDK and the wire protocol (PRD §19).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SchemaVersion {
    /// Incremented for breaking changes once the schema is stable (1.0 and later).
    pub major: u16,
    /// Incremented for each change. Before 1.0 every minor change may break readers.
    pub minor: u16,
}

impl SchemaVersion {
    /// The version this crate writes and reads.
    pub const CURRENT: SchemaVersion = SchemaVersion::new(0, 1);

    /// Creates a version.
    pub const fn new(major: u16, minor: u16) -> Self {
        Self { major, minor }
    }

    /// Whether a reader at `self` can read a document written at `doc`.
    ///
    /// Before 1.0 any minor change may be breaking, so only the exact version is read.
    /// From 1.0, a reader reads its own major version at its own minor version or older.
    pub fn can_read(self, doc: SchemaVersion) -> bool {
        if self.major == 0 {
            doc == self
        } else {
            doc.major == self.major && doc.minor <= self.minor
        }
    }
}

impl fmt::Display for SchemaVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

/// A string that isn't a valid `"MAJOR.MINOR"` schema version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidSchemaVersion(pub String);

impl fmt::Display for InvalidSchemaVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} is not a schema version; expected MAJOR.MINOR, such as \"0.1\"",
            self.0
        )
    }
}

impl std::error::Error for InvalidSchemaVersion {}

/// Parses one version component: ASCII digits, no sign and no leading zero.
fn component(s: &str) -> Option<u16> {
    let digits = !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let leading_zero = s.len() > 1 && s.starts_with('0');
    if digits && !leading_zero {
        s.parse().ok()
    } else {
        None
    }
}

impl FromStr for SchemaVersion {
    type Err = InvalidSchemaVersion;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut parts = s.split('.');
        match (
            parts.next().and_then(component),
            parts.next().and_then(component),
            parts.next(),
        ) {
            (Some(major), Some(minor), None) => Ok(Self::new(major, minor)),
            _ => Err(InvalidSchemaVersion(s.to_owned())),
        }
    }
}

impl Serialize for SchemaVersion {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for SchemaVersion {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_prints_major_minor() {
        let v: SchemaVersion = "0.1".parse().unwrap();
        assert_eq!(v, SchemaVersion::new(0, 1));
        assert_eq!(v.to_string(), "0.1");
        assert_eq!(
            "12.30".parse::<SchemaVersion>().unwrap(),
            SchemaVersion::new(12, 30)
        );
    }

    #[test]
    fn rejects_malformed_versions() {
        for bad in [
            "", "1", "0.1.0", "v0.1", "0.", ".1", "+0.1", "0.-1", "01.1", "0.01", "0.1 ", "70000.0",
        ] {
            assert!(
                bad.parse::<SchemaVersion>().is_err(),
                "{bad:?} should be rejected"
            );
        }
    }

    #[test]
    fn pre_one_readers_accept_only_their_exact_version() {
        let reader = SchemaVersion::new(0, 1);
        assert!(reader.can_read(SchemaVersion::new(0, 1)));
        assert!(!reader.can_read(SchemaVersion::new(0, 0)));
        assert!(!reader.can_read(SchemaVersion::new(0, 2)));
        assert!(!reader.can_read(SchemaVersion::new(1, 0)));
    }

    #[test]
    fn stable_readers_accept_older_minors_of_their_major() {
        let reader = SchemaVersion::new(1, 3);
        assert!(reader.can_read(SchemaVersion::new(1, 0)));
        assert!(reader.can_read(SchemaVersion::new(1, 3)));
        assert!(!reader.can_read(SchemaVersion::new(1, 4)));
        assert!(!reader.can_read(SchemaVersion::new(2, 0)));
        assert!(!reader.can_read(SchemaVersion::new(0, 9)));
    }
}
