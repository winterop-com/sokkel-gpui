//! Tiles over HTTP, with the HTTP client that the app gave to gpui.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, ensure};
use futures_lite::AsyncReadExt as _;
use futures_util::lock::Mutex as Turn;
use gpui::http_client::{AsyncBody, HttpClient, Request, Response, StatusCode};
use gpui::{App, SharedString, Task, prelude::*};
use image::RgbaImage;

use crate::{Credit, TileError, TileId, TileSource, VectorSource};

/// No tile is larger: an answer past it is cut, and then is no picture.
const MOST: u64 = 16 * 1024 * 1024;
/// How long a tile may take, from the call to its last byte.
const PATIENCE: Duration = Duration::from_secs(20);
/// How many calls a map has open at once; public services ask for few.
const AT_ONCE: usize = 6;
/// How long a service that is busy is left alone when it does not say.
const PAUSE: Duration = Duration::from_secs(60);
/// The most pixels along a side of a tile's picture, unless the app says another.
const MOST_SIDE: u32 = 2048;
/// How long where a service keeps its tiles is taken to hold.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// Tiles from an address that contains `{z}`, `{x}` and `{y}`: pictures for [`Basemap::tiles`], or
/// vector tiles for [`Basemap::streets`].
///
/// An address without `{z}` is the address of a TileJSON document, which contains the address of
/// the tiles. It is read one time each day. Many services ask you to read their terms first, and
/// ask that an app identifies itself. Set the name with [`HttpTiles::user_agent`].
///
/// A map requests six tiles at a time and waits 20 seconds for each. It does not request a tile
/// again after a 404. After a 429, it makes no requests to the service for the time in its
/// `Retry-After`.
///
/// [`Basemap::tiles`]: crate::Basemap::tiles
/// [`Basemap::streets`]: crate::Basemap::streets
pub struct HttpTiles {
    address: SharedString,
    credits: Vec<Credit>,
    max_zoom: Option<u8>,
    max_side: u32,
    user_agent: SharedString,
}

impl HttpTiles {
    /// Tiles from `address`. `credit` is the owner that the service wants the map to name, and the
    /// map always shows it.
    pub fn new(address: impl Into<SharedString>, credit: Credit) -> Self {
        Self {
            address: address.into(),
            credits: vec![credit],
            max_zoom: None,
            max_side: MOST_SIDE,
            user_agent: concat!("sokkel-gpui-maps/", env!("CARGO_PKG_VERSION")).into(),
        }
    }

    pub fn credit(mut self, credit: Credit) -> Self {
        self.credits.push(credit);
        self
    }

    /// The maximum number of pixels along a side of a tile's picture. The default is 2048. A larger
    /// picture is refused before it is decoded, because a small file can contain a picture that
    /// fills the memory.
    pub fn max_side(mut self, pixels: u32) -> Self {
        self.max_side = pixels;
        self
    }

    /// The maximum zoom of the tiles. The default is 19 for pictures and 14 for vector tiles.
    pub fn max_zoom(mut self, zoom: u8) -> Self {
        self.max_zoom = Some(zoom);
        self
    }

    pub fn user_agent(mut self, name: impl Into<SharedString>) -> Self {
        self.user_agent = name.into();
        self
    }

    /// The bytes of a tile, unless it takes too long.
    fn asked(&self, id: TileId, cx: &App) -> impl Future<Output = Result<Vec<u8>>> + Send + use<> {
        let client = cx.http_client();
        let (address, agent) = (self.address.clone(), self.user_agent.clone());
        let late = cx.background_executor().timer(PATIENCE);
        async move { fetched(client, &address, id, &agent, late).await }
    }
}

impl TileSource for HttpTiles {
    fn tile(&self, id: TileId, cx: &mut App) -> Task<Result<RgbaImage>> {
        let (asked, most) = (self.asked(id, cx), self.max_side);
        cx.background_spawn(async move { picture(&asked.await?, most) })
    }

    fn credits(&self) -> Vec<Credit> {
        self.credits.clone()
    }

    fn max_zoom(&self) -> u8 {
        self.max_zoom.unwrap_or(19)
    }

    fn at_once(&self) -> usize {
        AT_ONCE
    }

    fn key(&self) -> SharedString {
        self.address.clone()
    }
}

impl VectorSource for HttpTiles {
    fn vector_tile(&self, id: TileId, cx: &mut App) -> Task<Result<Vec<u8>>> {
        cx.background_spawn(self.asked(id, cx))
    }

    fn credits(&self) -> Vec<Credit> {
        self.credits.clone()
    }

    fn max_zoom(&self) -> u8 {
        self.max_zoom.unwrap_or(14)
    }

    fn at_once(&self) -> usize {
        AT_ONCE
    }

    fn key(&self) -> SharedString {
        self.address.clone()
    }
}

fn picture(bytes: &[u8], most: u32) -> Result<RgbaImage> {
    // the size stands at the start of the file, so it is read before the pixels are
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format();
    let (wide, high) = reader
        .ok()
        .and_then(|reader| reader.into_dimensions().ok())
        .context("the tile is no picture")?;
    anyhow::ensure!(
        wide <= most && high <= most,
        "the tile is {wide} by {high} pixels, and the most is {most}"
    );
    let image = image::load_from_memory(bytes).context("the tile is no picture")?;
    Ok(image.into_rgba8())
}

fn placed(address: &str, id: TileId) -> String {
    address
        .replace("{z}", &id.z.to_string())
        .replace("{x}", &id.x.to_string())
        .replace("{y}", &id.y.to_string())
}

/// The bytes of a tile, unless `late` is over first.
async fn fetched(
    client: Arc<dyn HttpClient>,
    address: &str,
    id: TileId,
    agent: &str,
    late: impl Future<Output = ()>,
) -> Result<Vec<u8>> {
    let asked = async {
        if address.contains("{z}") {
            return answered(&client, &placed(address, id), agent).await;
        }
        let told = described(&client, address, agent).await?;
        answered(&client, &placed(&told, id), agent).await
    };
    let late = async {
        late.await;
        Err(anyhow!("the tile did not come in time"))
    };
    futures_lite::future::or(asked, late).await
}

async fn answered(client: &Arc<dyn HttpClient>, address: &str, agent: &str) -> Result<Vec<u8>> {
    let request = Request::builder()
        .uri(address)
        .header("User-Agent", agent)
        .body(AsyncBody::empty())?;
    let mut response = client.send(request).await.map_err(unaddressed)?;
    checked(&response)?;
    let mut bytes = Vec::new();
    response.body_mut().take(MOST).read_to_end(&mut bytes).await?;
    Ok(bytes)
}

type Told = Arc<Turn<Option<(Instant, String)>>>;

/// Where the TileJSON document at `address` says the tiles are. A map makes its source anew each
/// frame, so what was read is kept here; those who ask at the same time wait for one call.
async fn described(client: &Arc<dyn HttpClient>, address: &str, agent: &str) -> Result<String> {
    static TOLD: LazyLock<Mutex<HashMap<String, Told>>> = LazyLock::new(Mutex::default);
    let told = {
        let mut all = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
        all.entry(address.to_string()).or_default().clone()
    };
    let mut told = told.lock().await;
    if let Some((_, tiles)) = told.as_ref().filter(|(at, _)| at.elapsed() < DAY) {
        return Ok(tiles.clone());
    }
    let answer = answered(client, address, agent).await;
    // without its description there may still be tiles, so it is asked for again
    let answer = answer.map_err(|error| match error.downcast_ref::<TileError>() {
        Some(TileError::Missing) => anyhow!("the tiles' description is not there"),
        _ => error,
    })?;
    let said: serde_json::Value = serde_json::from_slice(&answer).context("the tiles' description is no JSON")?;
    let tiles = said["tiles"][0]
        .as_str()
        .context("the tiles' description names no tiles")?;
    let safe = tiles.starts_with("https://") || (tiles.starts_with("http://") && address.starts_with("http://"));
    ensure!(safe && tiles.contains("{z}"), "the tiles' description names no address");
    *told = Some((Instant::now(), tiles.to_string()));
    Ok(tiles.to_string())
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
        assert_eq!(
            placed("https://tiles.example/{z}/{y}/{x}.png", TileId { z: 3, x: 5, y: 2 }),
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
                        Some("/tiles.json") => {
                            let tiles = format!(r#"{{"tiles":["http://{address}/{{z}}-{{x}}-{{y}}"]}}"#);
                            answer("200 OK", tiles.as_bytes());
                        }
                        Some("/3-5-2") => answer("200 OK", b"a tile"),
                        Some("/elsewhere.json") => answer("200 OK", br#"{"tiles":["file:///{z}"]}"#),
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
            let late = async move {
                smol::Timer::after(Duration::from_millis(patience)).await;
            };
            // it names its depth, so it is a tile's own address
            let address = format!("http://{server}{path}?{{z}}");
            let id = TileId { z: 3, x: 5, y: 2 };
            smol::block_on(fetched(Arc::new(Plain), &address, id, "test", late))
                .and_then(|bytes| picture(&bytes, MOST_SIDE))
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
    #[test]
    fn a_description_says_where_the_tiles_are() {
        let server = server();
        let ask = |path: &str| {
            let (address, id) = (format!("http://{server}{path}"), TileId { z: 3, x: 5, y: 2 });
            smol::block_on(fetched(Arc::new(Plain), &address, id, "test", std::future::pending()))
        };
        assert_eq!(ask("/tiles.json").expect("a tile"), b"a tile");
        for (path, said) in [
            ("/elsewhere.json", "the tiles' description names no address"),
            ("/words", "the tiles' description is no JSON"),
            ("/nowhere", "the tiles' description is not there"),
        ] {
            assert_eq!(ask(path).unwrap_err().to_string(), said);
        }
    }

    /// A gray picture of one color, which packs small.
    fn gray(side: u32) -> Vec<u8> {
        let mut png = std::io::Cursor::new(Vec::new());
        image::GrayImage::new(side, side)
            .write_to(&mut png, image::ImageFormat::Png)
            .expect("a png");
        png.into_inner()
    }

    #[test]
    fn a_tile_larger_than_the_most_is_refused_before_it_is_decoded() {
        let why = picture(&gray(2049), MOST_SIDE).unwrap_err();
        assert_eq!(why.to_string(), "the tile is 2049 by 2049 pixels, and the most is 2048");
        assert_eq!(
            picture(&gray(2048), MOST_SIDE).expect("a tile").dimensions(),
            (2048, 2048)
        );
        // the app sets another size
        let small = HttpTiles::new("https://tiles.example/{z}/{x}/{y}.png", Credit::new("Tidevann")).max_side(256);
        assert!(picture(&gray(257), small.max_side).is_err());
        assert_eq!(
            picture(&gray(256), small.max_side).expect("a tile").dimensions(),
            (256, 256)
        );
    }
}
