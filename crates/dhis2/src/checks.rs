//! Health checks for a DHIS2 server as data, after `checks.ts` of sokkel-ui-dhis2: the paths of the
//! requests, and the necessary answers. The app sends the requests.
//!
//! The checks answer three questions:
//!
//! - Does the base URL answer, with or without a redirect to its sign-in page?
//! - Which version runs? The answer comes from `/api/system/info` for a signed-in user, or from
//!   `/api/loginConfig` (DHIS2 2.41 and later) for all others.
//! - Can the app sign in with its credentials? The answer comes from `/api/me`.
//!
//! Every API request has the mark of a script (`X-Requested-With`). Thus a server refuses a request
//! with 401, and not with its sign-in page. If a server does not allow the origin of a script, the
//! script gets an empty 200. For this reason, each check after the first also requires a value in
//! the body.

use std::ops::RangeInclusive;
use std::time::Duration;

use gpui::{App, SharedString};
use serde_json::{Value, json};
use sokkel_gpui::word;

/// The id of DHIS2 as a kind of server to monitor.
pub const DHIS2_KIND: &str = "dhis2";

/// The time after which an answer gives a degraded server.
pub const DEGRADED_AFTER: Duration = Duration::from_secs(2);
/// The time after which an answer counts as no answer.
pub const DOWN_AFTER: Duration = Duration::from_secs(15);

const API_HEADERS: &[(&str, &str)] = &[("Accept", "application/json"), ("X-Requested-With", "XMLHttpRequest")];

/// A version as a server writes it: `2.43.2.1`, `2.42-SNAPSHOT`.
const VERSION: &str = r"^\d+\.\d+";

/// A value that must be in the JSON body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dhis2Expectation {
    /// The path to the value, with dots between the keys.
    pub path: &'static str,
    /// A regular expression. The value, written as text, must match it. Without it, the value must
    /// only be present.
    pub matches: Option<&'static str>,
}

/// One request to a DHIS2 server, and the necessary answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dhis2Check {
    /// The id of the check. It is unique among the checks of a server.
    pub id: &'static str,
    /// The text for the check in a list.
    pub label: SharedString,
    /// The path of the request, below the server's base URL. An empty path is the base URL itself.
    pub path: &'static str,
    pub headers: &'static [(&'static str, &'static str)],
    /// Whether the request includes the credentials that the app has for the server.
    pub credentials: bool,
    /// The statuses that pass.
    pub status: RangeInclusive<u16>,
    pub json: &'static [Dhis2Expectation],
    /// The values to show beside the result. Each has a name and the path to it in the JSON body.
    pub capture: &'static [(&'static str, &'static str)],
}

/// The checks of one DHIS2 server. With credentials, they read the system info (captured:
/// `version`, `revision`, `buildTime`, `serverDate`, `systemName`) and the signed-in user
/// (`username`, `name`). Without credentials, the public sign-in settings give the `version` and
/// the `title` of the server.
pub fn dhis2_checks(credentials: bool, cx: &App) -> Vec<Dhis2Check> {
    checks(credentials, |id| word(cx, id))
}

fn checks(credentials: bool, words: impl Fn(&str) -> SharedString) -> Vec<Dhis2Check> {
    let mut checks = vec![Dhis2Check {
        id: "dhis2-reachable",
        label: words("dhis2Check.reachable"),
        path: "",
        headers: &[],
        credentials: false,
        status: 200..=399,
        json: &[],
        capture: &[],
    }];
    if credentials {
        checks.push(Dhis2Check {
            id: "dhis2-system-info",
            label: words("dhis2Check.systemInfo"),
            path: "/api/system/info",
            headers: API_HEADERS,
            credentials: true,
            status: 200..=200,
            json: &[Dhis2Expectation {
                path: "version",
                matches: Some(VERSION),
            }],
            capture: &[
                ("version", "version"),
                ("revision", "revision"),
                ("buildTime", "buildTime"),
                ("serverDate", "serverDate"),
                ("systemName", "systemName"),
            ],
        });
        checks.push(Dhis2Check {
            id: "dhis2-me",
            label: words("dhis2Check.me"),
            path: "/api/me?fields=id,username,displayName",
            headers: API_HEADERS,
            credentials: true,
            status: 200..=200,
            json: &[Dhis2Expectation {
                path: "username",
                matches: None,
            }],
            capture: &[("username", "username"), ("name", "displayName")],
        });
    } else {
        checks.push(Dhis2Check {
            id: "dhis2-login-config",
            label: words("dhis2Check.loginConfig"),
            path: "/api/loginConfig",
            headers: API_HEADERS,
            credentials: false,
            status: 200..=200,
            json: &[Dhis2Expectation {
                path: "apiVersion",
                matches: Some(VERSION),
            }],
            capture: &[("version", "apiVersion"), ("title", "applicationTitle")],
        });
    }
    checks
}

/// A DHIS2 server to monitor. An app stores it, and a list of servers to add offers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dhis2Target {
    pub id: SharedString,
    pub label: SharedString,
    /// The base URL of the server.
    pub url: SharedString,
}

/// The public demo server. Its address redirects to the current stable release, on another host. A
/// client removes credentials on such a redirect. Follow the redirect one time, and check the
/// address at its end. The target has no credentials, so the app must ask for them.
pub fn dhis2_demo(cx: &App) -> Dhis2Target {
    Dhis2Target {
        id: "dhis2-demo".into(),
        label: word(cx, "dhis2Check.demo"),
        url: "https://play.dhis2.org/demo".into(),
    }
}

/// The answer of a good DHIS2 server to the check with that id: its status and its body. Use it for
/// an example or a test without a server.
pub fn sample_answer(check: &str) -> Option<(u16, Value)> {
    let body = match check {
        "dhis2-reachable" => json!("<!doctype html><html><head><title>DHIS2</title></head><body></body></html>"),
        "dhis2-login-config" => {
            json!({ "apiVersion": "2.42.2", "applicationTitle": "DHIS2 Demo", "selfRegistrationEnabled": false })
        }
        "dhis2-system-info" => json!({
            "version": "2.42.2",
            "revision": "7a1c2e9",
            "buildTime": "2026-10-28T09:14:00.000",
            "serverDate": "2026-11-20T17:00:00.000",
            "systemName": "DHIS2 Demo",
        }),
        "dhis2-me" => json!({ "id": "xE7jOejl9FI", "username": "ada", "displayName": "Ada" }),
        _ => return None,
    };
    Some((200, body))
}

#[cfg(test)]
mod tests {
    use sokkel_gpui::regex::Regex;

    use super::*;

    fn of(credentials: bool) -> Vec<Dhis2Check> {
        checks(credentials, |id| id.to_owned().into())
    }

    #[test]
    fn the_system_info_and_the_user_are_asked_for_only_with_credentials() {
        let asked = |credentials| -> Vec<_> { of(credentials).iter().map(|one| (one.path, one.credentials)).collect() };
        assert_eq!(asked(false), [("", false), ("/api/loginConfig", false)]);
        assert_eq!(
            asked(true),
            [
                ("", false),
                ("/api/system/info", true),
                ("/api/me?fields=id,username,displayName", true)
            ]
        );
    }

    #[test]
    fn each_api_request_is_marked_as_a_script_and_expects_a_value() {
        for check in [of(false), of(true)].concat() {
            let api = !check.path.is_empty();
            assert_eq!(!check.headers.is_empty(), api, "{}", check.id);
            assert_eq!(!check.json.is_empty(), api, "{}", check.id);
        }
    }

    #[test]
    fn a_well_server_passes_every_check_and_gives_what_is_captured() {
        for check in [of(false), of(true)].concat() {
            let (status, body) = sample_answer(check.id).unwrap();
            assert!(check.status.contains(&status), "{}", check.id);
            for one in check.json {
                let value = body[one.path].as_str().unwrap();
                if let Some(pattern) = one.matches {
                    let pattern = Regex::new(pattern, false).unwrap();
                    assert_eq!(pattern.is_match(value), Some(true), "{}", check.id);
                }
            }
            assert!(
                check.capture.iter().all(|(_, path)| !body[*path].is_null()),
                "{}",
                check.id
            );
        }
    }
}
