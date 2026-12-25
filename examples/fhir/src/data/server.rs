//! The simulated FHIR server, as the web's `data/server.ts` keeps it: the resources it holds and
//! every version of each, and the searches the person kept. It reads, creates, updates and deletes
//! as a FHIR server's REST interface does: checking a resource before it keeps it, refusing an
//! update made against an older version, giving each change a new version, and refusing to delete
//! what other resources point at.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tidevann_shared::backend::{Collection, Row};

use super::model::{Issue, Part, Refused, Resource, Severity, key_of, last_updated, type_of, version_of};
use super::seed::seed;
use super::validate::validate;
use crate::js::{iso_instant, number_to_string};
use crate::json::{parse_json, stringify};

pub const SERVER_NAME: &str = "harbor";
pub const SERVER_BASE: &str = "https://fhir.example.org/r4";
pub const SERVER_ADDRESS: &str = "fhir.example.org/r4";
pub const SERVER_VERSION: &str = "FHIR 4.0.1";

/// The person using the workbench, who every change is saved as.
pub const ME: &str = "ada";

/// A resource as the server holds it, under its key `Type/id`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stored {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub resource: Resource,
}

/// What a version did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Change {
    Create,
    Update,
    Delete,
}

impl Change {
    pub fn key(self) -> &'static str {
        match self {
            Change::Create => "create",
            Change::Update => "update",
            Change::Delete => "delete",
        }
    }
}

/// One version of a resource, under `Type/id/_history/n`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Version {
    pub id: String,
    pub key: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(rename = "versionId")]
    pub version_id: i64,
    pub at: String,
    pub by: String,
    pub change: Change,
    /// The resource as that version left it; none for a delete.
    pub resource: Option<Resource>,
}

/// A search the person kept, run again from Saved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSearch {
    pub id: String,
    pub label: String,
    pub query: String,
}

/// The searches a person kept, in the order they put them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSearches {
    pub id: String,
    pub searches: Vec<SavedSearch>,
}

impl Row for Stored {
    fn id(&self) -> &str {
        &self.id
    }
}

impl Row for Version {
    fn id(&self) -> &str {
        &self.id
    }
}

impl Row for SavedSearches {
    fn id(&self) -> &str {
        &self.id
    }
}

/// The resources the server starts with.
pub fn resources_seed() -> Vec<Stored> {
    seed()
        .into_iter()
        .map(|one| Stored {
            id: key_of(&one.resource),
            kind: type_of(&one.resource),
            resource: one.resource,
        })
        .collect()
}

/// Every version the server starts with: each resource's earlier ones, then itself.
pub fn history_seed() -> Vec<Version> {
    seed()
        .into_iter()
        .flat_map(|one| {
            let key = key_of(&one.resource);
            let kind = type_of(&one.resource);
            let last = last_updated(&one.resource).unwrap_or_default();
            let mut versions = one.earlier;
            versions.push((last, one.resource));
            versions
                .into_iter()
                .enumerate()
                .map(move |(index, (at, resource))| Version {
                    id: format!("{key}/_history/{}", index + 1),
                    key: key.clone(),
                    kind: kind.clone(),
                    version_id: index as i64 + 1,
                    at,
                    by: if index == 0 { "grace" } else { "linus" }.to_owned(),
                    change: if index == 0 { Change::Create } else { Change::Update },
                    resource: Some(resource),
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The searches the person starts with.
pub fn saved_seed() -> Vec<SavedSearches> {
    let one = |id: &str, label: &str, query: &str| SavedSearch {
        id: id.to_owned(),
        label: label.to_owned(),
        query: query.to_owned(),
    };
    vec![SavedSearches {
        id: ME.to_owned(),
        searches: vec![
            one(
                "saved-1",
                "High systolic pressure",
                "Observation?code=http://loinc.org|8480-6&value-quantity=ge150&_sort=-date",
            ),
            one(
                "saved-2",
                "Active hypertension",
                "Condition?code=38341003&clinical-status=active",
            ),
            one("saved-3", "Draft libraries", "Library?status=draft"),
        ],
    }]
}

/// Every resource that points at `key`, by its key.
pub fn pointing_at(all: &[Stored], key: &str) -> Vec<String> {
    let needle = format!("\"reference\":\"{key}\"");
    all.iter()
        .filter(|row| row.id != key && stringify(&row.resource).contains(&needle))
        .map(|row| row.id.clone())
        .collect()
}

/// The text an editor holds, read as JSON, or a refusal saying where it does not read.
pub fn parse(text: &str) -> Result<Value, Refused> {
    parse_json(text).map_err(|why| {
        Refused::new(
            400,
            vec![Issue::error("structure", None, format!("The text is not JSON: {why}"))],
        )
    })
}

/// The id prefix the server makes ids of a type with.
fn prefix_of(kind: &str) -> String {
    match kind {
        "Patient" => "pat",
        "Practitioner" => "prac",
        "Organization" => "org",
        "Encounter" => "enc",
        "Observation" => "obs",
        "Condition" => "cond",
        "Library" => "lib",
        _ => return kind.to_lowercase(),
    }
    .to_owned()
}

/// Makes an id for a new resource of a type that no resource has.
fn fresh_id(all: &[Stored], kind: &str) -> String {
    let prefix = prefix_of(kind);
    let mut n = all.iter().filter(|row| row.kind == kind).count() + 1;
    while all.iter().any(|row| row.id == format!("{kind}/{prefix}-{n:03}")) {
        n += 1;
    }
    format!("{prefix}-{n:03}")
}

/// A resource without its `meta`, as `JSON.stringify({ ...resource, meta: undefined })` writes it.
fn without_meta(resource: &Value) -> String {
    let mut copy = resource.clone();
    if let Some(fields) = copy.as_object_mut() {
        fields.shift_remove("meta");
    }
    stringify(&copy)
}

/// `{ ...resource, meta: { ...resource.meta, versionId, lastUpdated } }`.
fn with_meta(resource: &Value, version_id: i64, at: &str) -> Value {
    let mut copy = resource.clone();
    if let Some(fields) = copy.as_object_mut() {
        let mut meta = match fields.get("meta") {
            Some(Value::Object(old)) => old.clone(),
            _ => Map::new(),
        };
        meta.insert("versionId".to_owned(), json!(version_id.to_string()));
        meta.insert("lastUpdated".to_owned(), json!(at));
        fields.insert("meta".to_owned(), Value::Object(meta));
    }
    copy
}

/// A change the server made: the resource as it keeps it, and the warnings it carried.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Kept {
    pub resource: Resource,
    pub warnings: Vec<Issue>,
}

fn refused(status: u16, code: &'static str, message: String) -> Refused {
    Refused::new(status, vec![Issue::error(code, None, message)])
}

/// The issues of a resource that checks, or its refusal.
fn checked(resource: &Value, kind: &str, id: &str, all: &[Stored]) -> Result<Vec<Issue>, Refused> {
    let issues = validate(resource, kind, Some(id), &|target| {
        all.iter().any(|row| row.id == target)
    });
    if issues.iter().any(|issue| issue.severity == Severity::Error) {
        return Err(Refused::new(422, issues));
    }
    Ok(issues)
}

/// What the server holds.
#[derive(Clone, Debug)]
pub struct Backend {
    pub resources: Collection<Stored>,
    pub history: Collection<Version>,
    pub saved: Collection<SavedSearches>,
    /// Counts the changes to the resources, for what is worked out from them.
    pub revision: usize,
}

impl Default for Backend {
    fn default() -> Self {
        Self {
            resources: Collection::new("resources", resources_seed()),
            history: Collection::new("history", history_seed()),
            saved: Collection::new("saved-searches", saved_seed()),
            revision: 0,
        }
    }
}

impl Backend {
    /// Updates `Type/id` with a resource, as `PUT [base]/Type/id` with `If-Match` the version it
    /// was read at: refused with the issues found when it does not check, and with a conflict when
    /// someone saved a newer version since.
    pub fn update(&mut self, kind: &str, id: &str, resource: &Value, read_at: f64, now: i64) -> Result<Kept, Refused> {
        let key = format!("{kind}/{id}");
        let Some(current) = self.resources.get(&key).cloned() else {
            return Err(refused(404, "not-found", format!("The server holds no {key}.")));
        };
        let warnings = checked(resource, kind, id, self.resources.rows())?;
        let version = version_of(&current.resource);
        if version != read_at {
            return Err(refused(
                412,
                "conflict",
                format!(
                    "{key} was saved as version {} since this was read at version {}. Reload it to see the change.",
                    number_to_string(version),
                    number_to_string(read_at)
                ),
            ));
        }
        if without_meta(resource) == without_meta(&current.resource) {
            return Ok(Kept {
                resource: current.resource,
                warnings: vec![Issue::new(
                    Severity::Information,
                    "informational",
                    None,
                    "Nothing changed, so no new version was made.",
                )],
            });
        }
        let resource = self.keep(kind, resource, version as i64 + 1, Change::Update, now);
        Ok(Kept { resource, warnings })
    }

    /// Creates a resource, as `POST [base]/Type`: under the id it names when that is free, else
    /// under one the server makes.
    pub fn create(&mut self, kind: &str, resource: &Value, now: i64) -> Result<Kept, Refused> {
        let mut fields = resource.as_object().cloned().unwrap_or_default();
        let named = fields.get("id").and_then(Value::as_str).filter(|id| !id.is_empty());
        if let Some(named) = named
            && self.resources.get(&format!("{kind}/{named}")).is_some()
        {
            return Err(Refused::new(
                409,
                vec![Issue::error(
                    "duplicate",
                    Some(vec![Part::from("id")]),
                    format!("{kind}/{named} is taken; leave id empty for the server to make one."),
                )],
            ));
        }
        let id = named.map_or_else(|| fresh_id(self.resources.rows(), kind), str::to_owned);
        fields.insert("id".to_owned(), json!(id));
        fields.shift_remove("meta");
        let resource = Value::Object(fields);
        let warnings = checked(&resource, kind, &id, self.resources.rows())?;
        // an id used before goes on from its last version
        let key = format!("{kind}/{id}");
        let past = self.history.rows().iter().filter(|version| version.key == key);
        let version = past.map(|version| version.version_id).max().unwrap_or(0) + 1;
        let resource = self.keep(kind, &resource, version, Change::Create, now);
        Ok(Kept { resource, warnings })
    }

    /// Deletes `Type/id`, as `DELETE [base]/Type/id`, refused while other resources point at it.
    pub fn remove(&mut self, key: &str, now: i64) -> Result<(), Refused> {
        let Some(current) = self.resources.get(key).cloned() else {
            return Err(refused(404, "not-found", format!("The server holds no {key}.")));
        };
        let pointers = pointing_at(self.resources.rows(), key);
        if !pointers.is_empty() {
            return Err(refused(
                409,
                "conflict",
                format!(
                    "{} resource{} point at {key}, such as {}. Delete or change them first.",
                    pointers.len(),
                    if pointers.len() == 1 { "" } else { "s" },
                    pointers.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
                ),
            ));
        }
        self.resources.remove(key).ok();
        self.revision += 1;
        let version_id = version_of(&current.resource) as i64 + 1;
        self.record(key, &current.kind, version_id, iso_instant(now), Change::Delete, None);
        Ok(())
    }

    /// The searches the person kept, in their order.
    pub fn searches(&self) -> &[SavedSearch] {
        self.saved.get(ME).map_or(&[], |row| &row.searches)
    }

    pub fn keep_searches(&mut self, searches: Vec<SavedSearch>) {
        let id = ME.to_owned();
        self.saved.upsert(SavedSearches { id, searches }).ok();
    }

    /// Writes a resource as a version of its own, and that version to the history.
    fn keep(&mut self, kind: &str, resource: &Value, version_id: i64, change: Change, now: i64) -> Resource {
        let at = iso_instant(now);
        let kept = with_meta(resource, version_id, &at);
        let key = key_of(&kept);
        let row = Stored {
            id: key.clone(),
            kind: kind.to_owned(),
            resource: kept.clone(),
        };
        self.resources.upsert(row).ok();
        self.revision += 1;
        self.record(&key, kind, version_id, at, change, Some(kept.clone()));
        kept
    }

    fn record(
        &mut self,
        key: &str,
        kind: &str,
        version_id: i64,
        at: String,
        change: Change,
        resource: Option<Resource>,
    ) {
        let version = Version {
            id: format!("{key}/_history/{version_id}"),
            key: key.to_owned(),
            kind: kind.to_owned(),
            version_id,
            at,
            by: ME.to_owned(),
            change,
            resource,
        };
        self.history.insert([version]).ok();
    }
}
