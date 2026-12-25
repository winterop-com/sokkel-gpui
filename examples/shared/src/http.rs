//! The HTTP client an app with a live source gives gpui: it asks over TLS, at the address it is
//! given and no other, and says only the headers it is given.

use std::io::Read as _;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result, ensure};
use futures_channel::oneshot;
use gpui::http_client::http::HeaderValue;
use gpui::http_client::{AsyncBody, HttpClient, Method, Request, Response, Url};
use ureq::Agent;

/// The largest answer read.
const MOST: u64 = 16 * 1024 * 1024;
/// When a thread gives up, whether or not whoever asked still waits.
const PATIENCE: Duration = Duration::from_secs(30);

struct Client(Agent);

pub fn client() -> Arc<dyn HttpClient> {
    Arc::new(Client(agent(true)))
}

fn agent(tls: bool) -> Agent {
    Agent::config_builder()
        .https_only(tls)
        // one that sends the reader on elsewhere is answered with, and not followed
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .timeout_global(Some(PATIENCE))
        .build()
        .new_agent()
}

impl HttpClient for Client {
    fn user_agent(&self) -> Option<&HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(&self, request: Request<AsyncBody>) -> Pin<Box<dyn Future<Output = Result<Response<AsyncBody>>> + Send>> {
        let agent = self.0.clone();
        let (tell, told) = oneshot::channel();
        std::thread::spawn(move || tell.send(answer(&agent, request)));
        Box::pin(async move { told.await.context("the request was dropped")? })
    }
}

/// Asks, and waits for the whole answer.
fn answer(agent: &Agent, request: Request<AsyncBody>) -> Result<Response<AsyncBody>> {
    let reads = [Method::GET, Method::HEAD].contains(request.method());
    ensure!(reads, "This client only reads.");
    let (head, body) = agent.run(request.map(|_| ()))?.into_parts();
    let mut bytes = Vec::new();
    body.into_reader().take(MOST + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MOST, "The answer is too large.");
    Ok(Response::from_parts(head, AsyncBody::from(bytes)))
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;
    use std::net::TcpListener;

    use super::*;

    /// Answers one call on this machine with `head`, and tells what it was asked.
    fn once(head: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = format!("http://{}/aircraft", listener.local_addr().expect("an address"));
        let asked = std::thread::spawn(move || {
            let (mut call, _) = listener.accept().expect("a call");
            let mut asked = [0; 2048];
            let read = call.read(&mut asked).unwrap_or(0);
            let answer = format!("HTTP/1.1 {head}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}");
            call.write_all(answer.as_bytes()).expect("an answer");
            String::from_utf8_lossy(&asked[..read]).to_lowercase()
        });
        (address, asked)
    }

    fn ask(address: &str, tls: bool) -> Result<Response<AsyncBody>> {
        let request = Request::builder().uri(address).header("User-Agent", "flight-watch");
        answer(&agent(tls), request.body(AsyncBody::empty())?)
    }

    #[test]
    fn an_answer_comes_with_its_status_and_headers() {
        let (address, asked) = once("429 Too Many Requests\r\nX-RateLimit-Remaining: 0");
        let answer = ask(&address, false).expect("an answer");
        assert_eq!(answer.status().as_u16(), 429);
        assert_eq!(answer.headers()["x-ratelimit-remaining"], "0");
        let asked = asked.join().expect("what was asked");
        assert!(asked.starts_with("get /aircraft http/1.1"));
        assert_eq!(asked.matches("user-agent").count(), 1);
        assert!(asked.contains("user-agent: flight-watch"));
    }

    #[test]
    fn it_goes_nowhere_else() {
        let (address, asked) = once("302 Found\r\nLocation: http://127.0.0.1:9/elsewhere");
        assert_eq!(ask(&address, false).expect("an answer").status().as_u16(), 302);
        asked.join().expect("one call alone");
        assert!(ask(&address, true).is_err(), "and nowhere without TLS");
    }
}
