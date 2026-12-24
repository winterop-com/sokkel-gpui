//! The demo server's API, as the web's `data/api.ts`: what each address answers, read from the same
//! backend the app uses, and the requests the playground offers.

use std::time::Duration;

use serde_json::{Map, Value, json};
use sokkel_gpui::{ApiAnswer, ApiParamHint, ApiPreset, ApiPresetGroup, ApiRequest};
use tidevann_shared::backend::LATENCY;

use super::backend::{Backend, Failure, Household, Receipt, ReceiptState, SERVER, STATES, Submission, iso_moment};
use super::forms::{AnswerValue, Answers, Choice, Form, form_of, forms, question_count, test_answers, test_place};
use super::geo::{Level, Place, place_of, places};
use super::health::check_metadata;

/// What an address answers with: the status and the body.
type Said = (u16, Value);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Route {
    Metadata,
    Forms,
    Form,
    Draft,
    Places,
    Place,
    Households,
    Responses,
    Response,
    File,
    Forward,
    Health,
}

const ROUTES: [Route; 12] = [
    Route::Metadata,
    Route::Forms,
    Route::Form,
    Route::Draft,
    Route::Places,
    Route::Place,
    Route::Households,
    Route::Responses,
    Route::Response,
    Route::File,
    Route::Forward,
    Route::Health,
];

const COUNT: (&str, &str) = ("count", "How many to answer, 20 unless asked; at most 100.");

impl Route {
    fn method(self) -> &'static str {
        match self {
            Route::File | Route::Forward => "POST",
            _ => "GET",
        }
    }

    /// An address it answers, `{id}` standing for a response's receipt.
    fn path(self) -> &'static str {
        match self {
            Route::Metadata => "/metadata",
            Route::Forms => "/forms",
            Route::Form => "/forms/FRM-SITE",
            Route::Draft => "/forms/FRM-SITE/draft",
            Route::Places => "/places",
            Route::Place => "/places/bong",
            Route::Households => "/households",
            Route::Responses | Route::File => "/responses",
            Route::Response => "/responses/{id}",
            Route::Forward => "/responses/{id}/forward",
            Route::Health => "/health",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Route::Metadata => "What the server is and what it offers; every preset here was built from it.",
            Route::Forms => "Every form, with its kind and how many questions it asks.",
            Route::Form => "One form, read by its id, with its sections and questions.",
            Route::Draft => "Test answers for a form, the same again for the same seed.",
            Route::Places => "The places records are made at: the country, its regions and their sites.",
            Route::Place => "One place, read by its id.",
            Route::Households => "The registered households, newest first.",
            Route::Responses => "Every response the server stored, newest first.",
            Route::Response => "One response, read by its receipt id.",
            Route::File => "Files a response. The body names the form, the place and the answers.",
            Route::Forward => "Sends one received response on to the register, which takes or refuses it.",
            Route::Health => "What the metadata holds that a record cannot carry cleanly.",
        }
    }

    /// The parameters it reads, each with what it does.
    fn params(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Route::Forms => &[("kind", "periodic, event, registration or followup."), COUNT],
            Route::Draft => &[("seed", "A whole number; the same seed draws the same answers.")],
            Route::Places => &[
                ("level", "country, region or site."),
                ("parent", "Only the places under this one."),
                COUNT,
            ],
            Route::Households => &[("identifier", "Only the household with this identifier."), COUNT],
            Route::Responses => &[
                ("state", "received, forwarded, rejected, withdrawn"),
                ("form", "Only the responses to one form."),
                COUNT,
            ],
            _ => &[],
        }
    }

    /// Whether the address is this route's, with the id in it.
    fn takes(self, path: &str) -> Option<&str> {
        let word = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "_-".contains(c));
        let hex = |text: &str| !text.is_empty() && text.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'));
        match self {
            Route::Form => path.strip_prefix("/forms/").filter(|id| word(id)),
            Route::Draft => path
                .strip_prefix("/forms/")?
                .strip_suffix("/draft")
                .filter(|id| word(id)),
            Route::Place => path.strip_prefix("/places/").filter(|id| !id.is_empty()),
            Route::Response => path.strip_prefix("/responses/").filter(|id| hex(id)),
            Route::Forward => path
                .strip_prefix("/responses/")?
                .strip_suffix("/forward")
                .filter(|id| hex(id)),
            _ => (self.path() == path).then_some(""),
        }
    }
}

/// The parameters of a request: those written into its address, then its own.
struct Query(Vec<(String, String)>);

impl Query {
    fn of(request: &ApiRequest, inline: &str) -> Self {
        let inline = inline.split('&').filter(|pair| !pair.is_empty()).map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decoded(&name.replace('+', " ")), decoded(&value.replace('+', " ")))
        });
        let own = request.params.iter().filter(|param| !param.name.trim().is_empty());
        let own = own.map(|param| (param.name.trim().to_owned(), param.value.to_string()));
        Self(inline.chain(own).collect())
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(one, _)| one == name)
            .map(|(_, value)| value.as_str())
    }

    /// Whether `value` is the one asked for, or none was.
    fn fits(&self, name: &str, value: &str) -> bool {
        self.get(name).is_none_or(|asked| asked == value)
    }

    /// The first of the items, as many as were asked for.
    fn page(&self, items: Vec<Value>) -> Said {
        let asked = self.get("count").and_then(|count| count.trim().parse::<f64>().ok());
        let count = asked.filter(|count| *count != 0.0).unwrap_or(20.0).clamp(1.0, 100.0) as usize;
        let shown: Vec<&Value> = items.iter().take(count).collect();
        (
            200,
            json!({ "total": items.len(), "count": shown.len(), "items": shown }),
        )
    }
}

/// A part of an address read back from its `%20`s; as it is where they are not text.
fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = (bytes[at] == b'%').then(|| text.get(at + 1..at + 3)).flatten();
        match hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

/// A number as JSON writes one: whole without a point.
fn number(value: f64) -> Value {
    if value.fract() == 0.0 {
        json!(value as i64)
    } else {
        json!(value)
    }
}

fn answers_json(answers: &Answers) -> Value {
    let entries = answers.0.iter().map(|(id, value)| {
        let value = match value {
            AnswerValue::Number(value) => number(*value),
            AnswerValue::Text(text) => json!(text),
            AnswerValue::Bool(on) => json!(on),
            AnswerValue::List(texts) => json!(texts),
        };
        (id.clone(), value)
    });
    Value::Object(entries.collect())
}

fn receipt_json(receipt: &Receipt) -> Value {
    json!({
        "id": receipt.receipt,
        "form": receipt.form_id,
        "state": receipt.state.key(),
        "receivedAt": iso_moment(receipt.received_at),
        "place": receipt.place,
        "period": receipt.period,
        "visitDate": receipt.visit_date,
        "household": receipt.household_id,
        "by": receipt.by,
        "answers": answers_json(&receipt.answers),
        "refusal": receipt.refusal,
    })
}

/// A response exactly as the server stores it, for its raw record.
pub fn receipt_source(receipt: &Receipt) -> Value {
    let history = receipt.history.iter().map(|entry| {
        let mut said = json!({ "at": iso_moment(entry.at), "state": entry.state.key(), "by": entry.by });
        if let Some(note) = &entry.note {
            said["note"] = json!(note);
        }
        said
    });
    json!({
        "id": receipt.id,
        "receipt": receipt.receipt,
        "formId": receipt.form_id,
        "receivedAt": iso_moment(receipt.received_at),
        "state": receipt.state.key(),
        "place": receipt.place,
        "period": receipt.period,
        "visitDate": receipt.visit_date,
        "householdId": receipt.household_id,
        "answers": answers_json(&receipt.answers),
        "by": receipt.by,
        "seed": receipt.seed,
        "refusal": receipt.refusal,
        "history": history.collect::<Value>(),
    })
}

pub fn household_json(household: &Household) -> Value {
    json!({
        "id": household.id,
        "identifier": household.identifier,
        "region": household.region,
        "site": household.site,
        "born": household.born,
        "size": household.size,
        "source": household.source,
        "treats": household.treats,
        "registeredAt": iso_moment(household.registered_at),
        "status": household.status.key(),
    })
}

fn level_key(level: Level) -> &'static str {
    match level {
        Level::Country => "country",
        Level::Region => "region",
        Level::Site => "site",
    }
}

fn place_json(place: &Place) -> Value {
    json!({
        "id": place.id,
        "name": place.name,
        "level": level_key(place.level),
        "parent": place.parent,
        "position": place.position,
    })
}

fn choices_json(choices: &[Choice]) -> Value {
    let all = choices.iter();
    all.map(|one| json!({ "value": one.value, "label": one.label }))
        .collect()
}

/// A form, without the keys it says nothing under.
fn form_json(form: &Form) -> Value {
    fn put<T: Into<Value>>(object: &mut Map<String, Value>, key: &str, value: Option<T>) {
        if let Some(value) = value {
            object.insert(key.into(), value.into());
        }
    }
    let sections = form.sections.iter().map(|section| {
        let questions = section.questions.iter().map(|question| {
            let mut said = Map::new();
            put(&mut said, "id", Some(question.id));
            put(&mut said, "label", Some(question.label));
            put(&mut said, "type", Some(question.kind.key()));
            put(&mut said, "required", question.required.then_some(true));
            put(&mut said, "description", question.description);
            put(&mut said, "help", question.help);
            put(&mut said, "unit", question.unit);
            put(&mut said, "min", question.min.map(number));
            put(&mut said, "max", question.max.map(number));
            let options = (!question.options.is_empty()).then(|| choices_json(question.options));
            put(&mut said, "options", options);
            let formula = question.formula.as_ref();
            let formula = formula.map(|rule| json!({ "why": rule.why, "expression": rule.expression }));
            put(&mut said, "formula", formula);
            put(&mut said, "yesOnly", question.yes_only.then_some(true));
            put(&mut said, "repeats", question.repeats.then_some(true));
            Value::Object(said)
        });
        let mut said = Map::new();
        put(&mut said, "id", Some(section.id));
        put(&mut said, "title", Some(section.title));
        put(&mut said, "description", section.description);
        put(&mut said, "questions", Some(questions.collect::<Value>()));
        Value::Object(said)
    });
    let grid = form.grid.as_ref().map(|grid| {
        let rows = grid.rows.iter();
        let rows = rows.map(|row| json!({ "id": row.id, "part": row.part, "label": row.label }));
        let mut said = Map::new();
        put(&mut said, "by", Some(grid.by));
        put(&mut said, "categories", Some(choices_json(grid.categories)));
        let within = grid.within;
        let within = within.map(|(by, categories)| json!({ "by": by, "categories": choices_json(categories) }));
        put(&mut said, "within", within);
        put(&mut said, "rows", Some(rows.collect::<Value>()));
        Value::Object(said)
    });
    let levels =
        (!form.levels.is_empty()).then(|| form.levels.iter().map(|level| level_key(*level)).collect::<Value>());
    let mut said = Map::new();
    put(&mut said, "id", Some(form.id));
    put(&mut said, "title", Some(form.title));
    put(&mut said, "kind", Some(form.kind.key()));
    put(&mut said, "description", Some(form.description));
    put(&mut said, "period", form.period.map(|period| period.key()));
    put(&mut said, "levels", levels);
    put(&mut said, "sections", Some(sections.collect::<Value>()));
    put(&mut said, "grid", grid);
    put(&mut said, "program", form.program);
    put(&mut said, "repeats", form.repeats.then_some(true));
    Value::Object(said)
}

fn wrong(status: u16, why: impl Into<String>) -> Said {
    (status, json!({ "error": why.into() }))
}

/// A submission as the body of a request names it.
fn submission(body: &Map<String, Value>) -> Submission {
    let text = |key: &str| body.get(key).and_then(Value::as_str).map(str::to_owned);
    let mut answers = Answers::default();
    for (id, value) in body.get("answers").and_then(Value::as_object).into_iter().flatten() {
        let texts = |all: &Vec<Value>| {
            all.iter()
                .map(|one| one.as_str().unwrap_or_default().to_owned())
                .collect()
        };
        let value = match value {
            Value::Null => None,
            Value::Bool(on) => Some(AnswerValue::Bool(*on)),
            Value::Number(value) => value.as_f64().map(AnswerValue::Number),
            Value::String(text) => Some(AnswerValue::Text(text.clone())),
            Value::Array(all) => Some(AnswerValue::List(texts(all))),
            Value::Object(_) => Some(AnswerValue::Text(value.to_string())),
        };
        answers.set(id, value);
    }
    Submission {
        form_id: text("form").unwrap_or_default(),
        place: text("place"),
        period: text("period"),
        visit_date: text("visitDate"),
        household_id: text("household"),
        answers,
        seed: None,
    }
}

fn say(
    route: Route,
    id: &str,
    query: &Query,
    body: Option<&Value>,
    backend: &mut Backend,
    now: i64,
) -> Result<Said, Failure> {
    let found = |backend: &Backend| backend.receipt_of(id).cloned();
    let missing = || wrong(404, format!("No response has the receipt {id}."));
    Ok(match route {
        Route::Metadata => (
            200,
            json!({
                "name": SERVER.name,
                "version": SERVER.version,
                "base": SERVER.base,
                "kinds": ["forms", "places", "households", "responses"],
                "operations": ["draft", "forward", "health"],
            }),
        ),
        Route::Forms => {
            let asked = forms().iter().filter(|form| query.fits("kind", form.kind.key()));
            let said = asked.map(|form| {
                json!({
                    "id": form.id,
                    "title": form.title,
                    "kind": form.kind.key(),
                    "questions": question_count(form),
                })
            });
            query.page(said.collect())
        }
        Route::Form | Route::Draft => {
            let Some(form) = form_of(id) else {
                return Ok(wrong(404, format!("No form is called {id}.")));
            };
            if route == Route::Form {
                return Ok((200, form_json(form)));
            }
            let asked = query.get("seed").unwrap_or("1").trim();
            let Ok(seed) = asked.parse::<i64>() else {
                return Ok(wrong(400, format!("seed must be a whole number; {asked} is not.")));
            };
            let drawn = seed as u32;
            (
                200,
                json!({
                    "form": form.id,
                    "seed": seed,
                    "place": test_place(drawn),
                    "answers": answers_json(&test_answers(form, drawn)),
                }),
            )
        }
        Route::Places => {
            let asked = places().iter().filter(|place| {
                query.fits("level", level_key(place.level))
                    && query.fits("parent", place.parent.as_deref().unwrap_or_default())
            });
            query.page(asked.map(place_json).collect())
        }
        Route::Place => match place_of(&decoded(id)) {
            Some(place) => (200, place_json(place)),
            None => wrong(404, format!("No place has the id {id}.")),
        },
        Route::Households => {
            let asked = query.get("identifier");
            let mut all: Vec<&Household> = backend.households.rows().iter().collect();
            all.retain(|one| asked.is_none_or(|asked| one.identifier.eq_ignore_ascii_case(asked)));
            all.sort_by_key(|one| std::cmp::Reverse(one.registered_at));
            query.page(all.into_iter().map(household_json).collect())
        }
        Route::Responses => {
            if query
                .get("state")
                .is_some_and(|state| ReceiptState::from_key(state).is_none())
            {
                let states = STATES.map(ReceiptState::key).join(", ");
                return Ok(wrong(400, format!("state is one of {states}.")));
            }
            let asked = backend
                .receipts
                .rows()
                .iter()
                .filter(|receipt| query.fits("state", receipt.state.key()) && query.fits("form", &receipt.form_id));
            query.page(asked.map(receipt_json).collect())
        }
        Route::Response => found(backend).map_or_else(missing, |receipt| (200, receipt_json(&receipt))),
        Route::File => {
            let Some(body) = body.and_then(Value::as_object) else {
                return Ok(wrong(400, "The body is a JSON object naming form, place and answers."));
            };
            match backend.submit(submission(body), now) {
                Ok(receipt) => (201, backend.receipt_of(&receipt).map(receipt_json).unwrap_or_default()),
                Err(Failure::Refused(issues)) => {
                    let issues = issues.iter();
                    let issues: Value = issues
                        .map(|issue| json!({ "question": issue.question, "text": issue.text }))
                        .collect();
                    (422, json!({ "error": "The response was refused.", "issues": issues }))
                }
                Err(other) => return Err(other),
            }
        }
        Route::Forward => {
            let Some(receipt) = found(backend) else {
                return Ok(missing());
            };
            if !matches!(receipt.state, ReceiptState::Received | ReceiptState::Rejected) {
                let why = format!("A {} response is not sent again.", receipt.state.key());
                return Ok(wrong(422, why));
            }
            backend.forward(id, now)?;
            found(backend).map_or_else(missing, |receipt| (200, receipt_json(&receipt)))
        }
        Route::Health => {
            let findings = check_metadata(backend.households.rows());
            let said = findings.iter().map(|finding| {
                json!({
                    "severity": finding.severity.key(),
                    "kind": finding.kind,
                    "object": finding.object,
                    "objectId": finding.object_id,
                    "field": finding.field,
                    "problem": finding.problem,
                    "cost": finding.cost,
                    "href": finding.href,
                    "id": finding.id,
                })
            });
            (
                200,
                json!({ "total": findings.len(), "findings": said.collect::<Value>() }),
            )
        }
    })
}

fn status_words(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        422 => "Unprocessable Content",
        _ => "",
    }
}

/// Answers a request as the demo server does; refused only while the server is down.
pub fn answer(request: &ApiRequest, backend: &mut Backend, now: i64) -> Result<ApiAnswer, Failure> {
    if backend.down {
        return Err(Failure::Unreachable);
    }
    let (path, inline) = request.path.split_once('?').unwrap_or((&request.path, ""));
    let query = Query::of(request, inline);
    let sent = request
        .body
        .as_ref()
        .filter(|body| request.method != "GET" && !body.trim().is_empty());
    let (status, body) = match sent.map(|body| serde_json::from_str::<Value>(body)).transpose() {
        Err(why) => wrong(400, format!("The body is not JSON: {why}")),
        Ok(body) => {
            let takes = |route: &Route| route.takes(path).is_some();
            let route = ROUTES
                .iter()
                .find(|route| request.method == route.method() && takes(route));
            match route {
                Some(route) => {
                    let id = route.takes(path).unwrap_or_default();
                    say(*route, id, &query, body.as_ref(), backend, now)?
                }
                None if ROUTES.iter().any(&takes) => wrong(405, format!("{path} does not take {}.", request.method)),
                None => wrong(404, format!("Nothing answers {path}.")),
            }
        }
    };
    Ok(ApiAnswer {
        status,
        words: status_words(status).into(),
        took: Duration::from_millis(LATENCY),
        body: serde_json::to_string_pretty(&body).unwrap_or_default().into(),
    })
}

/// The parameters an address reads.
pub fn hints_for(path: &str) -> Vec<ApiParamHint> {
    let route = ROUTES
        .into_iter()
        .find(|route| route.method() == "GET" && route.takes(path).is_some());
    let params = route.map_or(&[][..], Route::params);
    let hints = params.iter();
    hints
        .map(|(name, does)| ApiParamHint::new(*name).description(*does))
        .collect()
}

/// The server's own requests: its reads, and the operations it declares. `sample` is the receipt
/// they name, and `day` today, `2026-11-18`.
pub fn presets(sample: Option<&str>, day: &str) -> [ApiPresetGroup; 2] {
    let preset = |route: Route| {
        let path = route.path().replace("{id}", sample.unwrap_or("{id}"));
        let request = ApiRequest::new(route.method(), path);
        let request = match route {
            Route::Draft => request.param("seed", "9104"),
            Route::File => request.body(sample_body(day)),
            _ => request,
        };
        let does = match route {
            Route::File => "Files a water sample from Alder Crossing.",
            Route::Forward => "Sends the newest received response on to the register.",
            _ => route.description(),
        };
        ApiPreset::new(format!("{} {}", route.method(), route.path()), request).description(does)
    };
    let reads = ROUTES.into_iter().filter(|route| route.method() == "GET");
    [
        ApiPresetGroup::new("Reads", reads.map(preset)).note("A list answers twenty to a page, newest first."),
        ApiPresetGroup::new("Operations", [Route::File, Route::Forward].map(preset))
            .note("They change what the server holds."),
    ]
}

fn sample_body(day: &str) -> String {
    let body = json!({
        "form": "FRM-SAMPLE",
        "place": "bong/alder-crossing",
        "visitDate": day,
        "answers": { "bottle": ["B-2041", "B-2042"], "taken": "09:40", "preserved": true },
    });
    serde_json::to_string_pretty(&body).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use sokkel_gpui::Zone;

    use super::*;

    const NOW: i64 = 1_794_992_400_000;

    fn ask(backend: &mut Backend, request: ApiRequest) -> (u16, Value) {
        let said = answer(&request, backend, NOW).expect("the server answers");
        (said.status, serde_json::from_str(&said.body).expect("JSON"))
    }

    #[test]
    fn a_list_answers_a_page() {
        let mut backend = Backend::seeded(NOW, &Zone::utc());
        let (status, body) = ask(&mut backend, ApiRequest::get("/places").param("level", "region"));
        assert_eq!((status, &body["total"], &body["count"]), (200, &json!(15), &json!(15)));
        let (_, body) = ask(&mut backend, ApiRequest::get("/responses?state=received&count=2"));
        assert_eq!((&body["total"], &body["count"]), (&json!(3), &json!(2)));
        let (status, _) = ask(&mut backend, ApiRequest::get("/responses").param("state", "lost"));
        assert_eq!(status, 400);
    }

    #[test]
    fn an_address_is_told_from_a_method() {
        let mut backend = Backend::seeded(NOW, &Zone::utc());
        assert_eq!(ask(&mut backend, ApiRequest::new("POST", "/forms")).0, 405);
        assert_eq!(ask(&mut backend, ApiRequest::get("/nothing")).0, 404);
        assert_eq!(ask(&mut backend, ApiRequest::get("/places/bong%2Famber-creek")).0, 200);
        assert_eq!(ask(&mut backend, ApiRequest::get("/forms/FRM-MONTH")).0, 200);
        backend.down = true;
        assert!(answer(&ApiRequest::get("/forms"), &mut backend, NOW).is_err());
    }

    #[test]
    fn a_response_is_filed_and_sent_on() {
        let mut backend = Backend::seeded(NOW, &Zone::utc());
        let (status, body) = ask(
            &mut backend,
            ApiRequest::new("POST", "/responses").body(sample_body("2026-11-18")),
        );
        assert_eq!((status, body["state"].as_str()), (201, Some("received")));
        let path = format!("/responses/{}/forward", body["id"].as_str().expect("a receipt"));
        let (status, body) = ask(&mut backend, ApiRequest::new("POST", path.clone()));
        assert_eq!((status, body["state"].as_str()), (200, Some("forwarded")));
        assert_eq!(ask(&mut backend, ApiRequest::new("POST", path)).0, 422);
        let (status, body) = ask(
            &mut backend,
            ApiRequest::new("POST", "/responses").body("{\"form\":\"FRM-SAMPLE\"}"),
        );
        assert_eq!(status, 422);
        assert_eq!(body["issues"][0]["question"], "place");
        assert_eq!(
            ask(&mut backend, ApiRequest::new("POST", "/responses").body("{")).0,
            400
        );
    }
}
