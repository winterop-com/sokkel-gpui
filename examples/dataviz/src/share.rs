//! A chart shared as a link that carries its whole dataset, as the web's `share.ts` packs it: the
//! chart's name, its view and its data as JSON, deflated, in base64url after a `z` (or plain
//! after a `j`). A link comes from anybody, so what it holds is bounded and checked as it is read.

use std::rc::Rc;

use miniz_oxide::{deflate::compress_to_vec, inflate::decompress_to_vec_with_limit};
use serde::{Deserialize, Serialize};

use crate::model::{Column, DataRow, Dataset, DatasetSource, ViewSpec};
use crate::parse::fits;

/// Where the app's links point: the web's address, which this app reads the end of.
const LINK: &str = "https://dataviz.tidevann.example.org/#/shared/";

/// The longest link read, in bytes; the largest dataset the app imports makes a shorter one.
const MOST_LINK: usize = 8_000_000;

/// The most a link's data unpacks to, in bytes: a few letters may stand for gigabytes.
const MOST_UNPACKED: usize = 16_000_000;

const CUT: &str = "The link is cut short or changed: its chart cannot be read.";
const NOT_ONE: &str = "This is not a link to a shared chart.";
const TOO_LONG: &str = "The link carries more data than a chart is read from here.";

/// What a shared link carries: the chart's name, its view, and its whole dataset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SharedChart {
    v: u8,
    #[serde(rename = "n")]
    pub name: String,
    #[serde(rename = "s")]
    pub spec: ViewSpec,
    #[serde(rename = "d")]
    pub data: SharedData,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SharedData {
    #[serde(rename = "n")]
    pub name: String,
    #[serde(rename = "t")]
    pub description: String,
    #[serde(rename = "c")]
    pub columns: Vec<Column>,
    #[serde(rename = "r")]
    pub rows: Vec<Vec<String>>,
}

impl SharedChart {
    pub fn new(name: &str, spec: &ViewSpec, dataset: &Dataset) -> Self {
        Self {
            v: 1,
            name: name.to_owned(),
            spec: spec.clone(),
            data: SharedData {
                name: dataset.name.clone(),
                description: dataset.description.clone(),
                columns: dataset.columns.clone(),
                rows: dataset.rows.iter().map(|row| row.cells.clone()).collect(),
            },
        }
    }

    /// The dataset it carries, as one of its own under `id`.
    pub fn dataset(self, id: &str, updated_at: i64) -> Dataset {
        let columns = self.data.columns;
        let row = |(index, mut cells): (usize, Vec<String>)| {
            cells.resize(columns.len(), String::new());
            DataRow {
                id: format!("{id}-r{}", index + 1),
                cells,
            }
        };
        let rows = self.data.rows.into_iter().enumerate().map(row).collect();
        Dataset {
            id: id.to_owned(),
            name: self.data.name,
            description: self.data.description,
            source: DatasetSource::Link,
            rows: Rc::new(rows),
            columns,
            updated_at,
        }
    }
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Bytes in base64url, without padding.
fn to_base64_url(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for chunk in bytes.chunks(3) {
        let byte = |at: usize| u32::from(chunk.get(at).copied().unwrap_or(0));
        let word = byte(0) << 16 | byte(1) << 8 | byte(2);
        for at in 0..=chunk.len() {
            out.push(ALPHABET[(word >> (18 - 6 * at) & 63) as usize].into());
        }
    }
    out
}

/// Base64url read back as the web's `atob` reads it: spaces left out, the padding a mail program may
/// keep taken off, and anything else outside the alphabet refused.
fn from_base64_url(text: &str) -> Option<Vec<u8>> {
    let text = text
        .trim_end_matches('=')
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace());
    let mut out = Vec::new();
    let (mut held, mut bits) = (0u32, 0);
    for byte in text {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        };
        held = held << 6 | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    // a lone letter at the end is no byte
    (bits != 6).then_some(out)
}

/// A chart and its data as the end of a link.
pub fn pack(chart: &SharedChart) -> Result<String, String> {
    let json = serde_json::to_vec(chart).map_err(|error| error.to_string())?;
    if json.len() > MOST_UNPACKED {
        return Err("The dataset is too large to be carried by a link.".to_owned());
    }
    Ok(format!("z{}", to_base64_url(&compress_to_vec(&json, 6))))
}

/// The link a packed chart is opened by.
pub fn link_to(packed: &str) -> String {
    format!("{LINK}{packed}")
}

/// The packed chart at the end of a link, or the text itself where it is no link.
pub fn packed_in(link: &str) -> &str {
    let link = link.trim();
    link.rsplit_once("#/shared/").map_or(link, |(_, packed)| packed)
}

/// Why what a person pasted opens no chart, as far as its first letters tell.
pub fn refused(link: &str) -> Option<&'static str> {
    match packed_in(link) {
        "" => Some("Paste a link first."),
        packed if packed.len() > MOST_LINK => Some(TOO_LONG),
        packed if packed.starts_with(['z', 'j']) => None,
        _ => Some(NOT_ONE),
    }
}

/// Reads a chart packed into a link back, or says why it cannot.
pub fn unpack(packed: &str) -> Result<SharedChart, String> {
    if packed.len() > MOST_LINK {
        return Err(TOO_LONG.to_owned());
    }
    let mut rest = packed.chars();
    let kind = rest.next();
    let mut bytes = from_base64_url(rest.as_str()).ok_or(CUT)?;
    let deflated = match kind {
        Some('z') => true,
        Some('j') => false,
        _ => return Err(NOT_ONE.to_owned()),
    };
    if deflated {
        bytes = decompress_to_vec_with_limit(&bytes, MOST_UNPACKED).map_err(|failure| {
            use miniz_oxide::inflate::TINFLStatus;
            match failure.status {
                TINFLStatus::HasMoreOutput => TOO_LONG,
                _ => CUT,
            }
        })?;
    }
    let read: serde_json::Value = serde_json::from_str(&String::from_utf8_lossy(&bytes)).map_err(|_| CUT)?;
    let chart: SharedChart = serde_json::from_value(read)
        .ok()
        .filter(|chart: &SharedChart| chart.v == 1)
        .ok_or("The link was made by a version that cannot be read here.")?;
    fits(chart.data.columns.len(), chart.data.rows.len())?;
    Ok(chart)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_may_not_hold_more_than_is_read() {
        let long = format!("z{}", "A".repeat(MOST_LINK));
        assert_eq!(unpack(&long), Err(TOO_LONG.to_owned()));
        assert_eq!(refused(&long), Some(TOO_LONG));
        // a small one that unpacks to more than there is room for
        let bomb = format!(
            "z{}",
            to_base64_url(&compress_to_vec(&vec![b' '; MOST_UNPACKED + 1], 6))
        );
        assert!(bomb.len() < 50_000);
        assert_eq!(unpack(&bomb), Err(TOO_LONG.to_owned()));
    }

    #[test]
    fn a_link_is_told_from_other_text() {
        assert_eq!(refused("  "), Some("Paste a link first."));
        assert_eq!(refused("https://dataviz.tidevann.example.org/#/boards"), Some(NOT_ONE));
        assert_eq!(refused(&link_to("zAAAA")), None);
        assert_eq!(packed_in(" https://example.org/#/shared/zAAAA\n"), "zAAAA");
    }
}
