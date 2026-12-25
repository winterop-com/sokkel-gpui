//! The versions the simulated server can run as, and the function and variable names each knows,
//! after the web's `data/versions.ts`. The latest knows every name the dhis2 package lists; each
//! older one lacks a few that came later on this simulated server.

use std::sync::LazyLock;

use sokkel_gpui_dhis2::{DHIS2_VARIABLES, Dhis2Names, dhis2_functions};

/// One of [`VERSIONS`].
pub type Version = &'static str;

pub const VERSIONS: [Version; 4] = ["2.41", "2.42", "2.43", "2.44"];
pub const LATEST: Version = "2.44";

/// The version of that name, the latest for one the server never ran.
pub fn version_named(name: &str) -> Version {
    VERSIONS.into_iter().find(|one| *one == name).unwrap_or(LATEST)
}

/// The version each name came in on this simulated server; a name not listed is in every version.
pub const ADDED: [(&str, Version); 12] = [
    ("removeZeros", "2.42"),
    ("containsItems", "2.42"),
    ("d2:containsItems", "2.42"),
    ("d2:countIfZeroPos", "2.42"),
    ("scheduled_event_count", "2.42"),
    (".stageOffset", "2.43"),
    ("d2:minutesBetween", "2.43"),
    ("org_unit_count", "2.43"),
    ("d2:extractDataMatrixValue", "2.44"),
    ("d2:inUserGroup", "2.44"),
    ("analytics_period_end", "2.44"),
    ("analytics_period_start", "2.44"),
];

/// The version a name came in, when it came after the first.
pub fn added(name: &str) -> Option<Version> {
    ADDED.iter().find(|(one, _)| *one == name).map(|(_, version)| *version)
}

/// The function and variable names a version knows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Names {
    pub functions: Vec<&'static str>,
    pub variables: Vec<&'static str>,
}

impl Names {
    fn of(version: Version) -> Self {
        // the versions' names sort as they came
        let known = |name: &&str| added(name).is_none_or(|came| came <= version);
        Self {
            functions: dhis2_functions().into_iter().filter(known).collect(),
            variables: DHIS2_VARIABLES.iter().copied().filter(known).collect(),
        }
    }

    /// The names as the plugin's languages take them.
    pub fn plugin(&self) -> Dhis2Names {
        Dhis2Names::new(self.functions.iter().copied(), self.variables.iter().copied())
    }
}

pub fn names_of(version: Version) -> &'static Names {
    static NAMES: LazyLock<[Names; 4]> = LazyLock::new(|| VERSIONS.map(Names::of));
    let at = VERSIONS.iter().position(|one| *one == version);
    &NAMES[at.unwrap_or(VERSIONS.len() - 1)]
}
