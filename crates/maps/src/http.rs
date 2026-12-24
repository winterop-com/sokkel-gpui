//! Tiles over HTTP, by the client the app has given gpui.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow, ensure};
use futures_lite::AsyncReadExt as _;
use gpui::http_client::{AsyncBody, HttpClient, Request, Response, StatusCode};
use gpui::{App, SharedString, Task, prelude::*};
use image::RgbaImage;

use crate::{Credit, TileError, TileId, TileSource};

/// No tile is larger: an answer past it is cut, and then is no picture.
const MOST: u64 = 16 * 1024 * 1024;
/// How long a tile may take, from the call to its last byte.
const PATIENCE: Duration = Duration::from_secs(20);
/// How many calls a map has open at once; public services ask for few.
const AT_ONCE: usize = 6;
/// How long a service that is busy is left alone when it does not say.
const PAUSE: Duration = Duration::from_secs(60);

/// Raster tiles from an address with `{z}`, `{x}` and `{y}` in it. Many services ask that their
/// terms are read first and that an app names itself: give it with [`HttpTiles::user_agent`].
///
/// A map asks for six at a time and waits 20 seconds for each. A 404 is not asked for again, and a
/// service that answers 429 is left alone for as long as its `Retry-After` says.
pub struct HttpTiles {
    address: SharedString,
    credits: Vec<Credit>,
    max_zoom: u8,
    user_agent: SharedString,
}

impl HttpTiles {
    /// `credit` is who the service wants named; the map always writes it.
    pub fn new(address: impl Into<SharedString>, credit: Credit) -> Self {
        Self {
            address: address.into(),
            credits: vec![credit],
            max_zoom: 19,
            user_agent: concat!("sokkel-gpui-maps/", env!("CARGO_PKG_VERSION")).into(),
        }
    }

    pub fn credit(mut self, credit: Credit) -> Self {
        self.credits.push(credit);
        self
    }

    pub fn max_zoom(mut self, zoom: u8) -> Self {
        self.max_zoom = zoom;
        self
    }

    pub fn user_agent(mut self, name: impl Into<SharedString>) -> Self {
        self.user_agent = name.into();
        self
    }

    fn address(&self, id: TileId) -> String {
        self.address
            .replace("{z}", &id.z.to_string())
            .replace("{x}", &id.x.to_string())
            .replace("{y}", &id.y.to_string())
    }
}

impl TileSource for HttpTiles {
    fn tile(&self, id: TileId, cx: &mut App) -> Task<Result<RgbaImage>> {
        let client = cx.http_client();
        let request = Request::builder()
            .uri(self.address(id))
            .header("User-Agent", self.user_agent.as_ref())
            .body(AsyncBody::empty());
        let late = cx.background_executor().timer(PATIENCE);
        cx.background_spawn(async move { fetched(client, request?, late).await })
    }

    fn credits(&self) -> Vec<Credit> {
        self.credits.clone()
    }

    fn max_zoom(&self) -> u8 {
        self.max_zoom
    }

    fn at_once(&self) -> usize {
        AT_ONCE
    }

    fn key(&self) -> SharedString {
        self.address.clone()
    }
}

/// The picture a request answers, unless `late` is over first.
async fn fetched(
    client: Arc<dyn HttpClient>,
    request: Request<AsyncBody>,
    late: impl Future<Output = ()>,
) -> Result<RgbaImage> {
    let asked = async {
        let mut response = client.send(request).await.map_err(unaddressed)?;
        checked(&response)?;
        let mut bytes = Vec::new();
        response.body_mut().take(MOST).read_to_end(&mut bytes).await?;
        let image = image::load_from_memory(&bytes).context("the tile is no picture")?;
        Ok(image.into_rgba8())
    };
    let late = async {
        late.await;
        Err(anyhow!("the tile did not come in time"))
    };
    futures_lite::future::or(asked, late).await
}

/// What an answer without a tile means.
fn checked(response: &Response<AsyncBody>) -> Result<()> {
    let status = response.status();
    let after = response.headers().get("Retry-After");
    let missing = [StatusCode::NOT_FOUND, StatusCode::GONE, StatusCode::NO_CONTENT];
    if missing.contains(&status) {
        return Err(TileError::Missing.into());
    }
    if status == StatusCode::TOO_MANY_REQUESTS || (status == StatusCode::SERVICE_UNAVAILABLE && after.is_some()) {
        let seconds = after.and_then(|after| after.to_str().ok()?.trim().parse().ok());
        return Err(TileError::Busy(seconds.map_or(PAUSE, Duration::from_secs)).into());
    }
    ensure!(status.is_success(), "the tile answered {status}");
    Ok(())
}

/// A client's error without the address in it, which may hold a key and is on its way to a log.
fn unaddressed(error: anyhow::Error) -> anyhow::Error {
    let text = format!("{error:#}");
    let words = text
        .split(' ')
        .map(|word| if word.contains("://") { "(address)" } else { word });
    anyhow!(words.collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::{SocketAddr, TcpListener};
    use std::pin::Pin;

    use futures_lite::AsyncWriteExt as _;
    use gpui::http_client::{Url, http::HeaderValue};

    use super::*;

    #[test]
    fn an_address_names_its_tile() {
        let tiles = HttpTiles::new("https://tiles.example/{z}/{y}/{x}.png", Credit::new("Example"));
        assert_eq!(
            tiles.address(TileId { z: 3, x: 5, y: 2 }),
            "https://tiles.example/3/2/5.png"
        );
    }

    #[test]
    fn a_log_gets_no_address() {
        let error = anyhow!("no route for url (https://tiles.example/3/2/5.png?key=abc)").context("not sent");
        assert_eq!(unaddressed(error).to_string(), "not sent: no route for url (address)");
    }

    /// Answers by path on this machine, each call on a thread of its own.
    fn server() -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = listener.local_addr().expect("an address");
        std::thread::spawn(move || {
            for call in listener.incoming() {
                std::thread::spawn(move || {
                    let mut call = call.expect("a call");
                    let mut asked = [0; 1024];
                    let read = call.read(&mut asked).unwrap_or(0);
                    let asked = String::from_utf8_lossy(&asked[..read]).into_owned();
                    let mut answer = |head: &str, body: &[u8]| {
                        let head = format!("HTTP/1.1 {head}\r\nContent-Length: {}\r\n\r\n", body.len());
                        call.write_all(head.as_bytes()).ok();
                        call.write_all(body).ok();
                    };
                    match asked.split(' ').nth(1) {
                        Some("/tile") => {
                            let mut png = std::io::Cursor::new(Vec::new());
                            let tile = RgbaImage::from_pixel(4, 4, image::Rgba([1, 2, 3, 255]));
                            tile.write_to(&mut png, image::ImageFormat::Png).expect("a png");
                            answer("200 OK", png.get_ref());
                        }
                        Some("/busy") => answer("429 Too Many Requests\r\nRetry-After: 7", b""),
                        Some("/crowded") => answer("429 Too Many Requests", b""),
                        Some("/down") => answer("503 Service Unavailable", b""),
                        Some("/words") => answer("200 OK", b"not a picture"),
                        Some("/silent") => std::thread::sleep(Duration::from_secs(5)),
                        // it says how long it is and stops halfway
                        Some("/cut") => {
                            call.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 900\r\n\r\nabc")
                                .ok();
                            std::thread::sleep(Duration::from_secs(5));
                        }
                        _ => answer("404 Not Found", b""),
                    }
                });
            }
        });
        address
    }

    /// Just enough of a client to ask that server.
    struct Plain;

    impl HttpClient for Plain {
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
            Box::pin(async move {
                let uri = request.uri();
                let place = uri.authority().context("no server")?.to_string();
                let mut call = smol::net::TcpStream::connect(place).await?;
                call.write_all(format!("GET {} HTTP/1.1\r\n\r\n", uri.path()).as_bytes())
                    .await?;
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    call.read_exact(&mut byte).await?;
                    head.push(byte[0]);
                }
                let head = String::from_utf8(head)?;
                let mut lines = head.lines();
                let status = lines
                    .next()
                    .and_then(|line| line.split(' ').nth(1))
                    .context("no status")?;
                let mut response = Response::builder().status(status);
                for (name, value) in lines.filter_map(|line| line.split_once(": ")) {
                    response = response.header(name, value);
                }
                Ok(response.body(AsyncBody::from_reader(call))?)
            })
        }
    }

    #[test]
    fn an_answer_is_a_tile_or_says_why_not() {
        let server = server();
        let ask = |path: &str, patience: u64| {
            let request = Request::builder()
                .uri(format!("http://{server}{path}"))
                .body(AsyncBody::empty())
                .expect("a request");
            let late = async move {
                smol::Timer::after(Duration::from_millis(patience)).await;
            };
            smol::block_on(fetched(Arc::new(Plain), request, late))
        };
        let why = |path| *ask(path, 4000).unwrap_err().downcast_ref::<TileError>().expect(path);
        assert_eq!(ask("/tile", 4000).expect("a tile").dimensions(), (4, 4));
        assert_eq!(why("/nowhere"), TileError::Missing);
        assert_eq!(why("/busy"), TileError::Busy(Duration::from_secs(7)));
        assert_eq!(why("/crowded"), TileError::Busy(PAUSE));
        for (path, patience, said) in [
            ("/down", 4000, "the tile answered 503 Service Unavailable"),
            ("/words", 4000, "the tile is no picture"),
            ("/silent", 100, "the tile did not come in time"),
            ("/cut", 100, "the tile did not come in time"),
        ] {
            let error = ask(path, patience).unwrap_err();
            assert_eq!(error.to_string(), said);
            assert!(error.downcast_ref::<TileError>().is_none());
        }
    }
}
