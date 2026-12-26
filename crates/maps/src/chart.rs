//! Reads the content of a vector tile from its bytes: Mapbox Vector Tiles in the OpenMapTiles
//! schema. It keeps only the data that a street map draws. The bytes come from outside, so every
//! count and length in them has a limit.

use std::io::Read as _;
use std::sync::Arc;

use anyhow::{Context as _, Result, bail, ensure};
use gpui::SharedString;

/// The most a tile may unpack to, and the most points, features and names of places and
/// of streets read from it.
const UNPACKED: u64 = 48 * 1024 * 1024;
const POINTS: usize = 3_000_000;
const FEATURES: usize = 400_000;
const NAMES: usize = 4_000;
const STREETS: usize = 20_000;
/// The most tags a feature is read for, and letters a name.
const TAGS: usize = 1_024;
const LETTERS: usize = 80;

/// The class of a road, with the smallest roads first. Larger roads are drawn on top of smaller
/// roads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RoadClass {
    /// A path for pedestrians.
    Path,
    /// A minor street, a service road or a track.
    Street,
    /// A road for traffic through a town or between towns.
    Main,
    Motorway,
}

/// What a street map draws, in the order it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Kind {
    Park,
    Wood,
    Water,
    Stream,
    Tunnel(RoadClass),
    Road(RoadClass),
    Region,
    Country,
}

impl Kind {
    pub fn is_area(self) -> bool {
        matches!(self, Self::Park | Self::Wood | Self::Water)
    }
}

/// How large a place is, the largest first, as their names keep clear of each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PlaceSize {
    Country,
    State,
    Capital,
    City,
    Town,
    Village,
    Part,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlaceName {
    pub size: PlaceSize,
    /// 1 for the most known of its size.
    pub rank: u32,
    pub text: SharedString,
    /// In the tile, 0 to 1 from its top left.
    pub at: [f32; 2],
}

/// A stretch of a street with its name, inside the tile.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StreetName {
    pub class: RoadClass,
    pub text: SharedString,
    /// In the tile, 0 to 1 from its top left.
    pub line: Vec<[f32; 2]>,
    /// How far along the line each of its points is.
    pub along: Vec<f32>,
}

impl StreetName {
    /// The stretches of a line that lie in the tile: its neighbor names the rest.
    pub fn stretches(class: RoadClass, text: &SharedString, line: &[[f32; 2]]) -> Vec<Self> {
        let mut stretches: Vec<Self> = Vec::new();
        for pair in line.windows(2) {
            let Some([from, upto]) = inside(pair[0], pair[1]) else {
                continue;
            };
            let long = (upto[0] - from[0]).hypot(upto[1] - from[1]);
            if long <= 0.0 {
                continue;
            }
            match stretches.last_mut().filter(|one| one.line.last() == Some(&from)) {
                Some(one) => {
                    one.line.push(upto);
                    one.along.push(one.long() + long);
                }
                None => stretches.push(Self {
                    class,
                    text: text.clone(),
                    line: vec![from, upto],
                    along: vec![0.0, long],
                }),
            }
        }
        stretches
    }

    pub fn long(&self) -> f32 {
        self.along.last().copied().unwrap_or_default()
    }

    /// The point so far along it.
    pub fn at(&self, far: f32) -> [f32; 2] {
        let next = self
            .along
            .partition_point(|along| *along < far)
            .clamp(1, self.line.len() - 1);
        let (from, upto) = (self.along[next - 1], self.along[next]);
        let share = ((far - from) / (upto - from)).clamp(0.0, 1.0);
        let ([ax, ay], [bx, by]) = (self.line[next - 1], self.line[next]);
        [ax + (bx - ax) * share, ay + (by - ay) * share]
    }
}

/// The part of a step that lies in the tile.
fn inside(from: [f32; 2], upto: [f32; 2]) -> Option<[[f32; 2]; 2]> {
    let (mut enters, mut leaves) = (0.0f32, 1.0f32);
    for side in 0..2 {
        let step = upto[side] - from[side];
        if step == 0.0 {
            if !(0.0..=1.0).contains(&from[side]) {
                return None;
            }
            continue;
        }
        let (a, b) = (-from[side] / step, (1.0 - from[side]) / step);
        enters = enters.max(a.min(b));
        leaves = leaves.min(a.max(b));
    }
    let at = |share: f32| [0, 1].map(|side| from[side] + (upto[side] - from[side]) * share);
    // an end that is inside stays the very point it was, so the next step joins it
    let start = if enters == 0.0 { from } else { at(enters) };
    let end = if leaves == 1.0 { upto } else { at(leaves) };
    (enters < leaves).then_some([start, end])
}

/// The rings of an area, or the lines of a road, in the tile from 0 to 1 and a little past it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Feature {
    pub kind: Kind,
    /// Left, top, right, bottom.
    pub extent: [f32; 4],
    pub lines: Vec<Vec<[f32; 2]>>,
}

impl Feature {
    pub fn new(kind: Kind, lines: Vec<Vec<[f32; 2]>>) -> Self {
        let extent = lines.iter().flatten().fold(
            [f32::MAX, f32::MAX, f32::MIN, f32::MIN],
            |[left, top, right, bottom], [x, y]| [left.min(*x), top.min(*y), right.max(*x), bottom.max(*y)],
        );
        Self { kind, extent, lines }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Chart {
    /// Sorted by kind.
    pub features: Vec<Feature>,
    pub names: Vec<PlaceName>,
    pub streets: Vec<Arc<StreetName>>,
}

impl Chart {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let unpacked = unpacked(bytes)?;
        let bytes = unpacked.as_deref().unwrap_or(bytes);
        let mut chart = Self::default();
        let mut room = Room {
            points: POINTS,
            features: FEATURES,
        };
        let mut fields = Fields(bytes);
        while let Some((field, value)) = fields.next()? {
            if let (3, Value::Bytes(layer)) = (field, value) {
                chart.layer(layer, &mut room)?;
            }
        }
        chart.features.sort_by_key(|one| one.kind);
        Ok(chart)
    }

    /// About how much memory it takes.
    pub fn weight(&self) -> usize {
        let lines = self.features.iter().flat_map(|one| &one.lines);
        let points: usize = lines.map(|line| line.len() * 8 + 24).sum();
        let named: usize = self.streets.iter().map(|one| one.line.len() * 12 + 128).sum();
        points + named + self.features.len() * size_of::<Feature>() + self.names.len() * 64
    }

    fn layer(&mut self, bytes: &[u8], room: &mut Room) -> Result<()> {
        let (mut name, mut size) = ("", 4096);
        let (mut keys, mut values, mut features) = (Vec::new(), Vec::new(), Vec::new());
        let mut fields = Fields(bytes);
        while let Some((field, value)) = fields.next()? {
            match (field, value) {
                (1, Value::Bytes(text)) => name = std::str::from_utf8(text)?,
                (2, Value::Bytes(feature)) => {
                    ensure!(room.features > 0, "the tile has too many features");
                    room.features -= 1;
                    features.push(feature);
                }
                (3, Value::Bytes(key)) => keys.push(key),
                (4, Value::Bytes(value)) => values.push(value),
                (5, Value::Number(extent)) => size = extent,
                _ => {}
            }
        }
        if ![
            "park",
            "landcover",
            "water",
            "waterway",
            "transportation",
            "transportation_name",
            "boundary",
            "place",
        ]
        .contains(&name)
        {
            return Ok(());
        }
        ensure!((1..=1 << 20).contains(&size), "the tile's extent is {size}");
        for feature in features {
            self.feature(name, size as f32, feature, &keys, &values, room)?;
        }
        Ok(())
    }

    fn feature(
        &mut self,
        layer: &str,
        size: f32,
        bytes: &[u8],
        keys: &[&[u8]],
        values: &[&[u8]],
        room: &mut Room,
    ) -> Result<()> {
        let (mut tags, mut shape, mut geometry) = (&[][..], 0, &[][..]);
        let mut fields = Fields(bytes);
        while let Some((field, value)) = fields.next()? {
            match (field, value) {
                (2, Value::Bytes(packed)) => tags = packed,
                (3, Value::Number(kind)) => shape = kind,
                (4, Value::Bytes(packed)) => geometry = packed,
                _ => {}
            }
        }
        let tags = Tags::read(tags, keys, values)?;
        if layer == "place" {
            if shape == 1 && self.names.len() < NAMES {
                self.names.extend(tags.place(geometry, size)?);
            }
            return Ok(());
        }
        if layer == "transportation_name" {
            let (Some(class), Some(name)) = (tags.road(), tags.said_name()) else {
                return Ok(());
            };
            if shape == 2 {
                for line in lines(geometry, size, room)? {
                    let left = STREETS.saturating_sub(self.streets.len());
                    let stretches = StreetName::stretches(class, &name, &line).into_iter().take(left);
                    self.streets.extend(stretches.map(Arc::new));
                }
            }
            return Ok(());
        }
        let Some(kind) = tags
            .kind(layer)
            .filter(|kind| shape == if kind.is_area() { 3 } else { 2 })
        else {
            return Ok(());
        };
        let lines = lines(geometry, size, room)?;
        let least = if kind.is_area() { 3 } else { 2 };
        let lines: Vec<_> = lines.into_iter().filter(|line| line.len() >= least).collect();
        if lines.is_empty() {
            return Ok(());
        }
        self.features.push(Feature::new(kind, lines));
        Ok(())
    }
}

/// How much more is read from a tile.
struct Room {
    points: usize,
    features: usize,
}

/// Its bytes unpacked where they are gzip: some services send them so, whatever was asked for.
fn unpacked(bytes: &[u8]) -> Result<Option<Vec<u8>>> {
    if !bytes.starts_with(&[0x1f, 0x8b]) {
        return Ok(None);
    }
    let mut out = Vec::new();
    let mut from = flate2::read::MultiGzDecoder::new(bytes).take(UNPACKED + 1);
    from.read_to_end(&mut out).context("the tile does not unpack")?;
    ensure!(out.len() as u64 <= UNPACKED, "the tile unpacks to too much");
    Ok(Some(out))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
    Double(f64),
    Float(f32),
}

/// The fields of a protobuf message, one after another.
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn next(&mut self) -> Result<Option<(u64, Value<'a>)>> {
        if self.0.is_empty() {
            return Ok(None);
        }
        let head = number(&mut self.0)?;
        let value = match head & 7 {
            0 => Value::Number(number(&mut self.0)?),
            1 => Value::Double(f64::from_le_bytes(self.take(8)?.try_into()?)),
            2 => {
                let long = usize::try_from(number(&mut self.0)?)?;
                Value::Bytes(self.take(long)?)
            }
            5 => Value::Float(f32::from_le_bytes(self.take(4)?.try_into()?)),
            other => bail!("the tile has a field of the kind {other}"),
        };
        Ok(Some((head >> 3, value)))
    }

    fn take(&mut self, long: usize) -> Result<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(long).context("the tile is cut off")?;
        self.0 = rest;
        Ok(taken)
    }
}

/// A number of up to ten bytes, seven bits in each.
fn number(from: &mut &[u8]) -> Result<u64> {
    let mut read = 0;
    for nth in 0..10 {
        let (byte, rest) = from.split_first().context("the tile is cut off")?;
        *from = rest;
        read |= u64::from(byte & 127) << (nth * 7);
        if byte & 128 == 0 {
            return Ok(read);
        }
    }
    bail!("the tile has a number without an end")
}

/// What is said of a feature that decides how it is drawn.
#[derive(Default)]
struct Tags<'a> {
    class: &'a str,
    subclass: &'a str,
    brunnel: &'a str,
    name: &'a str,
    english: &'a str,
    latin: &'a str,
    nonlatin: bool,
    level: u64,
    capital: u64,
    rank: Option<u64>,
    maritime: bool,
    disputed: bool,
}

impl<'a> Tags<'a> {
    fn read(mut packed: &[u8], keys: &[&'a [u8]], values: &[&'a [u8]]) -> Result<Self> {
        let mut tags = Self::default();
        for _ in 0..TAGS {
            if packed.is_empty() {
                break;
            }
            let (key, value) = (number(&mut packed)?, number(&mut packed)?);
            let nth = |at: u64, of: &[&'a [u8]]| usize::try_from(at).ok().and_then(|at| of.get(at).copied());
            let (Some(key), Some(value)) = (nth(key, keys), nth(value, values)) else {
                bail!("a feature has a tag that is not there");
            };
            let text = || said(value).map(|(text, _)| text);
            let count = || said(value).map(|(_, count)| count);
            match key {
                b"class" => tags.class = text()?,
                b"subclass" => tags.subclass = text()?,
                b"brunnel" => tags.brunnel = text()?,
                b"name" => tags.name = text()?,
                b"name_en" => tags.english = text()?,
                b"name:latin" => tags.latin = text()?,
                b"name:nonlatin" => tags.nonlatin = !text()?.is_empty(),
                b"admin_level" => tags.level = count()?,
                b"capital" => tags.capital = count()?,
                b"rank" => tags.rank = Some(count()?),
                b"maritime" => tags.maritime = count()? == 1,
                b"disputed" => tags.disputed = count()? == 1,
                _ => {}
            }
        }
        Ok(tags)
    }

    fn kind(&self, layer: &str) -> Option<Kind> {
        let under = self.brunnel == "tunnel";
        Some(match layer {
            "park" => Kind::Park,
            "landcover" if self.class == "wood" => Kind::Wood,
            "landcover" if self.subclass == "park" => Kind::Park,
            "water" if !under => Kind::Water,
            "waterway" if !under => Kind::Stream,
            "transportation" => {
                let road = self.road()?;
                if under { Kind::Tunnel(road) } else { Kind::Road(road) }
            }
            "boundary" if self.maritime || self.disputed => return None,
            "boundary" if self.level == 2 => Kind::Country,
            "boundary" if (3..=6).contains(&self.level) => Kind::Region,
            _ => return None,
        })
    }

    fn road(&self) -> Option<RoadClass> {
        Some(match self.class {
            "motorway" => RoadClass::Motorway,
            "trunk" | "primary" | "secondary" | "tertiary" => RoadClass::Main,
            "minor" | "service" | "track" => RoadClass::Street,
            "path" => RoadClass::Path,
            _ => return None,
        })
    }

    /// Its name, in Latin letters where it has one in others.
    fn said_name(&self) -> Option<SharedString> {
        let latin = if self.nonlatin { self.latin } else { "" };
        let mut names = [latin, self.english, self.name].into_iter().map(str::trim);
        names.find_map(written)
    }

    fn place(&self, geometry: &[u8], size: f32) -> Result<Option<PlaceName>> {
        let place = match self.class {
            "country" => PlaceSize::Country,
            "state" | "province" => PlaceSize::State,
            "city" if self.capital == 2 => PlaceSize::Capital,
            "city" => PlaceSize::City,
            "town" => PlaceSize::Town,
            "village" => PlaceSize::Village,
            "hamlet" | "isolated_dwelling" | "borough" | "suburb" | "quarter" | "neighbourhood" | "island" => {
                PlaceSize::Part
            }
            _ => return Ok(None),
        };
        let Some(text) = self.said_name() else {
            return Ok(None);
        };
        let mut from = geometry;
        number(&mut from)?;
        let at = Pen::default().moved(&mut from, size)?;
        Ok(Some(PlaceName {
            size: place,
            rank: self.rank.unwrap_or(99).min(99) as u32,
            text,
            at,
        }))
    }
}

/// A name as it may be written: one line, not too long, or none when nothing is left of it.
pub(crate) fn written(name: &str) -> Option<SharedString> {
    let text: String = name
        .trim()
        .chars()
        .filter(|one| !one.is_control())
        .take(LETTERS)
        .collect();
    (!text.is_empty()).then(|| text.into())
}

/// A tag's value as text and as a count, whichever it is.
fn said(value: &[u8]) -> Result<(&str, u64)> {
    Ok(match Fields(value).next()? {
        Some((1, Value::Bytes(text))) => (std::str::from_utf8(text)?, 0),
        Some((2, Value::Float(count))) => ("", count as u64),
        Some((3, Value::Double(count))) => ("", count as u64),
        Some((6, Value::Number(count))) => ("", unzigzag(count).max(0) as u64),
        Some((4 | 5 | 7, Value::Number(count))) => ("", count),
        _ => ("", 0),
    })
}

fn unzigzag(number: u64) -> i64 {
    (number >> 1) as i64 ^ -((number & 1) as i64)
}

/// Where a geometry's commands have come to.
#[derive(Default)]
struct Pen(i64, i64);

impl Pen {
    /// The step a command's next two numbers say.
    fn moved(&mut self, from: &mut &[u8], size: f32) -> Result<[f32; 2]> {
        // held to far more than a tile is wide, so a sum of all there may be stays in range
        let step = |from: &mut &[u8]| Ok::<_, anyhow::Error>(unzigzag(number(from)?).clamp(-(1 << 24), 1 << 24));
        self.0 += step(from)?;
        self.1 += step(from)?;
        Ok([self.0 as f32 / size, self.1 as f32 / size])
    }
}

/// The lines or the rings a geometry draws.
fn lines(mut from: &[u8], size: f32, room: &mut Room) -> Result<Vec<Vec<[f32; 2]>>> {
    let mut lines: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut pen = Pen::default();
    while !from.is_empty() {
        let command = number(&mut from)?;
        let points = command >> 3;
        match command & 7 {
            1 | 2 => {
                ensure!(points <= room.points as u64, "the tile has too many points");
                room.points -= points as usize;
                for _ in 0..points {
                    let at = pen.moved(&mut from, size)?;
                    if command & 7 == 1 {
                        lines.push(vec![at]);
                    } else {
                        lines.last_mut().context("a line goes on before it begins")?.push(at);
                    }
                }
            }
            7 => {}
            other => bail!("the tile has the command {other}"),
        }
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use sokkel_gpui_testkit::{VectorFeature, vector_tile};

    use super::*;

    fn tile() -> Vec<u8> {
        let road = |class| VectorFeature::line([(-0.01, 0.5), (0.5, 0.25), (1.01, 0.5)]).text("class", class);
        let square = [(0.25, 0.25), (0.75, 0.25), (0.75, 0.75)];
        vector_tile([
            (
                "transportation",
                vec![
                    road("motorway").text("brunnel", "tunnel"),
                    road("tertiary"),
                    road("rail"),
                ],
            ),
            ("water", vec![VectorFeature::area(square).text("class", "lake")]),
            (
                "boundary",
                vec![
                    road("").count("admin_level", 2),
                    road("").count("admin_level", 2).count("maritime", 1),
                    road("").count("admin_level", 9),
                ],
            ),
            (
                "place",
                vec![
                    VectorFeature::point((0.5, 0.25))
                        .text("class", "town")
                        .text("name", "Juniper")
                        .count("rank", 7),
                    VectorFeature::point((0.5, 0.5)).text("class", "town"),
                ],
            ),
            (
                "transportation_name",
                vec![
                    road("minor").text("name", "Quay Street"),
                    road("path").text("name", " "),
                ],
            ),
            ("poi", vec![VectorFeature::point((0.5, 0.5)).text("name", "Kiosk")]),
        ])
    }

    #[test]
    fn a_tile_is_read_for_what_is_drawn() {
        let chart = Chart::read(&tile()).unwrap();
        let kinds: Vec<_> = chart.features.iter().map(|one| one.kind).collect();
        assert_eq!(
            kinds,
            [
                Kind::Water,
                Kind::Tunnel(RoadClass::Motorway),
                Kind::Road(RoadClass::Main),
                Kind::Country
            ]
        );
        assert_eq!(chart.features[0].lines, [[[0.25, 0.25], [0.75, 0.25], [0.75, 0.75]]]);
        assert_eq!(chart.features[0].extent, [0.25, 0.25, 0.75, 0.75]);
        let juniper = PlaceName {
            size: PlaceSize::Town,
            rank: 7,
            text: "Juniper".into(),
            at: [0.5, 0.25],
        };
        assert_eq!(chart.names, [juniper]);
    }

    #[test]
    fn a_packed_tile_is_the_same() {
        let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        packed.write_all(&tile()).unwrap();
        assert_eq!(
            Chart::read(&packed.finish().unwrap()).unwrap(),
            Chart::read(&tile()).unwrap()
        );
        assert_eq!(Chart::read(&[]).unwrap(), Chart::default());
    }

    #[test]
    fn a_tile_that_unpacks_to_too_much_is_none() {
        let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        packed.write_all(&vec![0; UNPACKED as usize + 1]).unwrap();
        let error = Chart::read(&packed.finish().unwrap()).unwrap_err();
        assert_eq!(error.to_string(), "the tile unpacks to too much");
    }

    #[test]
    fn a_name_is_written_in_letters_read_here() {
        let place = || {
            VectorFeature::point((0.5, 0.5))
                .text("class", "city")
                .text("name", "Навн")
        };
        let both = place().text("name:latin", "Navn").text("name:nonlatin", "Навн");
        let names = vec![place(), place().text("name_en", "Name"), both];
        let chart = Chart::read(&vector_tile([("place", names)])).unwrap();
        let read: Vec<_> = chart.names.iter().map(|name| name.text.as_str()).collect();
        assert_eq!(read, ["Навн", "Name", "Navn"]);
    }

    #[test]
    fn a_street_is_named_where_it_lies_in_the_tile() {
        let line = [(-0.5, 0.5), (0.5, 0.5), (0.5, 1.5), (0.75, 1.5), (0.75, 0.5)];
        let street = |class| {
            VectorFeature::line(line)
                .text("class", class)
                .text("name", "Quay Street")
        };
        let unnamed = VectorFeature::line(line).text("class", "minor");
        let named = vec![street("minor"), street("ferry"), unnamed];
        let chart = Chart::read(&vector_tile([("transportation_name", named)])).unwrap();
        assert!(chart.features.is_empty());
        let lines: Vec<_> = chart.streets.iter().map(|one| one.line.clone()).collect();
        assert_eq!(
            lines,
            [vec![[0.0, 0.5], [0.5, 0.5], [0.5, 1.0]], vec![[0.75, 1.0], [0.75, 0.5]]]
        );
        let first = &chart.streets[0];
        assert_eq!((first.class, first.text.as_str()), (RoadClass::Street, "Quay Street"));
        assert_eq!(
            (first.long(), first.at(0.25), first.at(0.75)),
            (1.0, [0.25, 0.5], [0.5, 0.75])
        );
    }

    #[test]
    fn a_broken_tile_is_an_error_and_no_more() {
        let whole = tile();
        for end in 1..whole.len() {
            Chart::read(&whole[..end]).ok();
        }
        // every byte in turn is another
        for nth in 0..whole.len() {
            for other in [0, 127, 255] {
                let mut bytes = whole.clone();
                bytes[nth] = other;
                Chart::read(&bytes).ok();
            }
        }
        assert!(Chart::read(b"<html>not a tile</html>").is_err());
        // a line that says it has more points than there may be
        let mut room = Room { points: 9, features: 0 };
        let error = lines(&[9, 0, 0, 0xd2, 0x01], 4096.0, &mut room).unwrap_err();
        assert_eq!(error.to_string(), "the tile has too many points");
    }
}
