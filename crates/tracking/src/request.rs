//! A request through the client that the app has given to gpui.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, ensure};
use futures_lite::AsyncReadExt as _;
use gpui::http_client::{AsyncBody, HttpClient, Method, Request};
use gpui::{App, SharedString, Task};

use crate::{Check, CheckResponse};

/// The largest body that is read.
const MOST: u64 = 8 * 1024 * 1024;

/// Sends a request to a public feed or a server, through the client that the app has given to gpui.
/// The answer is in the form that a [`Check`] evaluates.
///
/// The request contains no data about the person or their machine. Its name is that of this crate,
/// unless the app gives its own with [`FeedRequest::user_agent`]. It has only the headers that the
/// app gives.
#[derive(Clone, Debug)]
pub struct FeedRequest {
    address: SharedString,
    head: bool,
    headers: Vec<(SharedString, SharedString)>,
    patience: Duration,
}

impl FeedRequest {
    /// The error of an answer that took longer than the patience of the request.
    pub const LATE: &str = "No answer came in time.";

    pub fn new(address: impl Into<SharedString>) -> Self {
        let name = concat!("sokkel-gpui-tracking/", env!("CARGO_PKG_VERSION"));
        Self {
            address: address.into(),
            head: false,
            headers: vec![("User-Agent".into(), name.into())],
            patience: Duration::from_secs(15),
        }
    }

    /// The request of a server's check, below the server's base address. The app must add the
    /// credentials, with [`FeedRequest::header`].
    pub fn check(check: &Check, base: &str) -> Self {
        let mut request = Self::new(check.address(base));
        request.head = check.head;
        request.headers.extend(check.headers.iter().cloned());
        request.patience = check.patience.unwrap_or(request.patience);
        request
    }

    /// Sets the name that the app gives to itself. Many services require one. Use the name of the
    /// app, and not of a person.
    pub fn user_agent(mut self, name: impl Into<SharedString>) -> Self {
        self.headers[0].1 = name.into();
        self
    }

    pub fn header(mut self, name: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Sets the maximum time for the answer. The default is 15 seconds.
    pub fn patience(mut self, patience: Duration) -> Self {
        self.patience = patience;
        self
    }

    /// Sends the request. The answer has the time `at`. When a request fails, the answer contains
    /// the reason.
    pub fn send(self, at: i64, cx: &App) -> Task<CheckResponse> {
        let client = cx.http_client();
        let late = cx.background_executor().timer(self.patience);
        cx.background_executor()
            .spawn(async move { self.answered(client, late, at).await })
    }

    async fn answered(self, client: Arc<dyn HttpClient>, late: impl Future<Output = ()>, at: i64) -> CheckResponse {
        let from = Instant::now();
        let asked = self.asked(client);
        let late = async {
            late.await;
            Err(anyhow!(Self::LATE))
        };
        let answer = futures_lite::future::or(asked, late).await;
        let latency = Some(from.elapsed());
        match answer {
            Ok(answer) => CheckResponse { at, latency, ..answer },
            Err(error) => CheckResponse {
                at,
                latency,
                error: Some(unaddressed(&error)),
                ..CheckResponse::default()
            },
        }
    }

    async fn asked(&self, client: Arc<dyn HttpClient>) -> Result<CheckResponse> {
        let method = if self.head { Method::HEAD } else { Method::GET };
        let mut request = Request::builder().method(method).uri(self.address.as_ref());
        for (name, value) in &self.headers {
            request = request.header(name.as_ref(), value.as_ref());
        }
        let mut response = client.send(request.body(AsyncBody::empty())?).await?;
        let mut bytes = Vec::new();
        response.body_mut().take(MOST + 1).read_to_end(&mut bytes).await?;
        ensure!(bytes.len() as u64 <= MOST, "The answer is too large.");
        let body = String::from_utf8_lossy(&bytes).into_owned();
        let header = |name| response.headers().get(name)?.to_str().ok();
        // one service may keep several limits, the nearest first
        let left = header("X-RateLimit-Remaining").and_then(|left| left.split(',').next()?.trim().parse().ok());
        Ok(CheckResponse {
            status: Some(response.status().as_u16()),
            json: serde_json::from_str(&body).ok(),
            body: Some(body),
            remaining: left,
            expires: header("Expires").and_then(moment),
            modified: header("Last-Modified").map(|at| at.to_owned().into()),
            ..CheckResponse::default()
        })
    }
}

/// A moment as a header writes one: `Wed, 18 Nov 2026 09:02:00 GMT`.
fn moment(text: &str) -> Option<i64> {
    let at = jiff::fmt::rfc2822::DateTimeParser::new().parse_timestamp(text);
    Some(at.ok()?.as_millisecond())
}

/// A client's error without the address in it, which may hold a key and is on its way to a view or a log.
fn unaddressed(error: &anyhow::Error) -> SharedString {
    let text = format!("{error:#}");
    let words = text
        .split(' ')
        .map(|word| if word.contains("://") { "(address)" } else { word });
    words.collect::<Vec<_>>().join(" ").into()
}

#[cfg(test)]
mod tests {
    use std::pin::Pin;
    use std::sync::Mutex;

    use gpui::http_client::{Response, Url, http::HeaderValue};

    use super::*;

    /// Answers by path, without a network, and keeps what it was asked.
    #[derive(Default)]
    struct Recorded(Mutex<Vec<String>>);

    impl HttpClient for Recorded {
        fn user_agent(&self) -> Option<&HeaderValue> {
            None
        }

        fn proxy(&self) -> Option<&Url> {
            None
        }

        fn send(
            &self,
            request: Request<AsyncBody>,
        ) -> Pin<Box<dyn Future<Output = Result<Response<AsyncBody>>> + Send>> {
            let headers = request.headers().iter();
            let headers = headers.map(|(name, value)| format!("{name}={}", value.to_str().expect("text")));
            let said = [request.method().to_string()].into_iter().chain(headers);
            self.0.lock().expect("a log").push(said.collect::<Vec<_>>().join(" "));
            let path = request.uri().path().to_owned();
            Box::pin(async move {
                match path.as_str() {
                    "/refused" => Err(anyhow!("no route for url (https://feed.example/refused?key=abc)")),
                    "/silent" => futures_lite::future::pending().await,
                    "/down" => Ok(Response::builder().status(503).body("busy".to_owned().into())?),
                    "/limited" => Ok(Response::builder()
                        .header("x-ratelimit-remaining", "412, 9000")
                        .body("{}".to_owned().into())?),
                    "/held" => Ok(Response::builder()
                        .header("expires", "Wed, 18 Nov 2026 09:02:00 GMT")
                        .header("last-modified", "Wed, 18 Nov 2026 08:40:11 GMT")
                        .body("{}".to_owned().into())?),
                    _ => Ok(Response::builder().body(r#"{"now": 1}"#.to_owned().into())?),
                }
            })
        }
    }

    fn ask(request: FeedRequest) -> (CheckResponse, Vec<String>) {
        let client = Arc::new(Recorded::default());
        let late = async {
            smol::Timer::after(Duration::from_millis(50)).await;
        };
        let answer = smol::block_on(request.answered(client.clone(), late, 7));
        let asked = client.0.lock().expect("a log").clone();
        (answer, asked)
    }

    #[test]
    fn an_answer_is_what_a_check_judges() {
        let (answer, asked) = ask(FeedRequest::new("https://feed.example/flights"));
        assert_eq!((answer.at, answer.status), (7, Some(200)));
        assert_eq!(answer.json, Some(serde_json::json!({ "now": 1 })));
        assert!(answer.latency.is_some());
        let name = concat!("sokkel-gpui-tracking/", env!("CARGO_PKG_VERSION"));
        assert_eq!(asked, [format!("GET user-agent={name}")], "and it says nothing else");
        assert_eq!(answer.remaining, None);
        let (answer, _) = ask(FeedRequest::new("https://feed.example/limited"));
        assert_eq!(answer.remaining, Some(412));
        let (answer, _) = ask(FeedRequest::new("https://feed.example/held"));
        assert_eq!(
            (answer.expires, answer.modified.as_deref()),
            (Some(1_794_992_520_000), Some("Wed, 18 Nov 2026 08:40:11 GMT"))
        );
        let (answer, _) = ask(FeedRequest::new("https://feed.example/down"));
        assert_eq!((answer.status, answer.body.as_deref()), (Some(503), Some("busy")));
    }

    #[test]
    fn a_failure_says_why_without_the_address() {
        let (answer, _) = ask(FeedRequest::new("https://feed.example/refused?key=abc"));
        assert_eq!(
            (answer.status, answer.error.as_deref()),
            (None, Some("no route for url (address)"))
        );
        let (answer, _) = ask(FeedRequest::new("https://feed.example/silent"));
        assert_eq!(answer.error.as_deref(), Some(FeedRequest::LATE));
        let (answer, _) = ask(FeedRequest::new("not an address at all"));
        assert!(answer.error.is_some());
    }

    #[test]
    fn a_check_is_asked_with_its_headers() {
        let check = Check::new("ready", "Ready", "/ready")
            .head()
            .header("Accept", "application/json");
        let (_, asked) = ask(FeedRequest::check(&check, "https://api.example").user_agent("tidevann-status"));
        assert_eq!(asked, ["HEAD user-agent=tidevann-status accept=application/json"]);
    }
}
