//! A QuickTime movie: pictures that are each a JPEG, and two channels of plain 16-bit sound beside
//! them. Every player on a Mac opens one, and it is written without a video encoder.

/// Bytes a sample of the sound takes, both channels.
const SAMPLE: usize = 4;

/// The pictures and the sound of a movie, to be written into one file.
pub struct Movie {
    pub size: (u32, u32),
    /// Pictures a second.
    pub fps: u32,
    /// Each a JPEG.
    pub pictures: Vec<Vec<u8>>,
    /// Samples a second.
    pub rate: u32,
    pub sound: (Vec<f32>, Vec<f32>),
}

/// The bytes of the file, the numbers in it largest byte first.
#[derive(Default)]
struct Bytes(Vec<u8>);

impl Bytes {
    fn put(&mut self, bytes: &[u8]) -> &mut Self {
        self.0.extend_from_slice(bytes);
        self
    }

    fn short(&mut self, numbers: &[u16]) -> &mut Self {
        numbers.iter().for_each(|n| self.0.extend(n.to_be_bytes()));
        self
    }

    fn long(&mut self, numbers: &[u32]) -> &mut Self {
        numbers.iter().for_each(|n| self.0.extend(n.to_be_bytes()));
        self
    }

    /// An atom: its size, its name and what `fill` puts in it.
    fn atom(&mut self, name: &[u8; 4], fill: impl FnOnce(&mut Self)) -> &mut Self {
        let start = self.0.len();
        self.long(&[0]).put(name);
        fill(self);
        let size = (self.0.len() - start) as u32;
        self.0[start..start + 4].copy_from_slice(&size.to_be_bytes());
        self
    }

    /// Says what handles a stream or its data.
    fn handler(&mut self, of: &[u8; 4], kind: &[u8; 4]) {
        self.atom(b"hdlr", |b| {
            b.long(&[0]).put(of).put(kind).long(&[0, 0, 0]).put(&[0]);
        });
    }

    /// Not turned, not scaled.
    fn upright(&mut self) -> &mut Self {
        self.long(&[1 << 16, 0, 0, 0, 1 << 16, 0, 0, 0, 1 << 30])
    }
}

/// One of the two streams as the file's index lists it.
struct Stream {
    id: u32,
    /// How many ticks a second its length is told in, and its length.
    scale: u32,
    length: u32,
    /// Pixels; none for sound.
    size: Option<(u32, u32)>,
    /// How it is packed, as an entry of `stsd`.
    packed: Vec<u8>,
    /// The bytes each sample takes, or what each of them does.
    samples: Result<(u32, u32), Vec<u32>>,
    /// Where each run of samples starts in the file, and how many it holds.
    runs: Vec<(u32, u32)>,
}

impl Stream {
    /// `whole` is the movie's own ticks a second.
    fn write(&self, whole: u32, out: &mut Bytes) {
        let shown = (u64::from(self.length) * u64::from(whole) / u64::from(self.scale)) as u32;
        let volume = if self.size.is_some() { 0 } else { 0x100 };
        let (w, h) = self.size.unwrap_or_default();
        out.atom(b"trak", |b| {
            b.atom(b"tkhd", |b| {
                b.long(&[0xf, 0, 0, self.id, 0, shown, 0, 0]);
                b.short(&[0, 0, volume, 0]).upright().long(&[w << 16, h << 16]);
            });
            b.atom(b"mdia", |b| {
                b.atom(b"mdhd", |b| {
                    b.long(&[0, 0, 0, self.scale, self.length]).short(&[0, 0]);
                });
                b.handler(b"mhlr", if self.size.is_some() { b"vide" } else { b"soun" });
                b.atom(b"minf", |b| self.info(b));
            });
        });
    }

    fn info(&self, b: &mut Bytes) {
        match self.size {
            Some(_) => b.atom(b"vmhd", |b| {
                b.long(&[1]).short(&[0; 4]);
            }),
            None => b.atom(b"smhd", |b| {
                b.long(&[0]).short(&[0; 2]);
            }),
        };
        b.handler(b"dhlr", b"url ");
        b.atom(b"dinf", |b| {
            b.atom(b"dref", |b| {
                b.long(&[0, 1]).atom(b"url ", |b| {
                    // the data is in this same file
                    b.long(&[1]);
                });
            });
        });
        b.atom(b"stbl", |b| self.table(b));
    }

    fn table(&self, b: &mut Bytes) {
        let count = match &self.samples {
            Ok((_, count)) => *count,
            Err(each) => each.len() as u32,
        };
        b.atom(b"stsd", |b| {
            b.long(&[0, 1]).put(&self.packed);
        });
        // every sample lasts as long as the others
        b.atom(b"stts", |b| {
            b.long(&[0, 1, count, self.length / count.max(1)]);
        });
        b.atom(b"stsc", |b| {
            let mut runs: Vec<[u32; 3]> = Vec::new();
            for (nth, (_, count)) in (1..).zip(&self.runs) {
                if runs.last().is_none_or(|run| run[1] != *count) {
                    runs.push([nth, *count, 1]);
                }
            }
            b.long(&[0, runs.len() as u32]).long(&runs.concat());
        });
        b.atom(b"stsz", |b| {
            match &self.samples {
                Ok((bytes, count)) => b.long(&[0, *bytes, *count]),
                Err(each) => b.long(&[0, 0, count]).long(each),
            };
        });
        b.atom(b"stco", |b| {
            let starts: Vec<u32> = self.runs.iter().map(|(at, _)| *at).collect();
            b.long(&[0, starts.len() as u32]).long(&starts);
        });
    }
}

/// How a JPEG picture is packed.
fn jpeg((w, h): (u32, u32)) -> Vec<u8> {
    let mut b = Bytes::default();
    b.atom(b"jpeg", |b| {
        b.long(&[0]).short(&[0, 1]);
        b.long(&[0, 0, 512, 512]).short(&[w as u16, h as u16]);
        b.long(&[72 << 16, 72 << 16, 0]).short(&[1]);
        let mut name = [0; 32];
        name[..13].copy_from_slice(b"\x0cPhoto - JPEG");
        b.put(&name).short(&[24, 0xffff]);
    });
    b.0
}

/// How plain sound is packed, the smallest byte of a number first.
fn plain(rate: u32) -> Vec<u8> {
    let mut b = Bytes::default();
    b.atom(b"sowt", |b| {
        b.long(&[0]).short(&[0, 1]);
        b.long(&[0, 0]).short(&[2, 16, 0, 0]).long(&[rate << 16]);
    });
    b.0
}

impl Movie {
    /// The whole file; none for one longer than its index can tell, at four gigabytes.
    pub fn write(&self) -> Option<Vec<u8>> {
        let (left, right) = &self.sound;
        let taken: usize = self.pictures.iter().map(Vec::len).sum();
        u32::try_from(taken + left.len() * SAMPLE + (1 << 20)).ok()?;

        let mut out = Bytes(Vec::with_capacity(taken + left.len() * SAMPLE + (1 << 16)));
        out.atom(b"ftyp", |b| {
            b.put(b"qt  ").long(&[0x2005_0300]).put(b"qt  ");
        });
        let (mut pictures, mut sounds) = (Vec::new(), Vec::new());
        out.atom(b"mdat", |b| {
            // half a second of each in turn, so a player reads them together
            let step = (self.fps / 2).max(1) as usize;
            let along = self.rate as usize * step / self.fps as usize;
            let mut from = 0;
            for run in self.pictures.chunks(step) {
                pictures.push((b.0.len() as u32, run.len() as u32));
                run.iter().for_each(|picture| b.0.extend_from_slice(picture));
                from = self.beside(from, from + along, &mut sounds, b);
            }
            self.beside(from, left.len(), &mut sounds, b);
        });
        let streams = [
            Stream {
                id: 1,
                scale: self.fps,
                length: self.pictures.len() as u32,
                size: Some(self.size),
                packed: jpeg(self.size),
                samples: Err(self.pictures.iter().map(|picture| picture.len() as u32).collect()),
                runs: pictures,
            },
            Stream {
                id: 2,
                scale: self.rate,
                length: left.len().min(right.len()) as u32,
                size: None,
                packed: plain(self.rate),
                samples: Ok((SAMPLE as u32, left.len().min(right.len()) as u32)),
                runs: sounds,
            },
        ];
        let whole = self.rate;
        let length = |one: &Stream| (u64::from(one.length) * u64::from(whole) / u64::from(one.scale)) as u32;
        let longest = streams.iter().map(length).max().unwrap_or_default();
        out.atom(b"moov", |b| {
            b.atom(b"mvhd", |b| {
                b.long(&[0, 0, 0, whole, longest, 1 << 16])
                    .short(&[0x100, 0])
                    .long(&[0, 0]);
                b.upright().long(&[0; 6]).long(&[3]);
            });
            for stream in streams.iter().filter(|stream| stream.length > 0) {
                stream.write(whole, b);
            }
        });
        Some(out.0)
    }

    /// Puts the sound from one sample to another in the file, and gives where it left off.
    fn beside(&self, from: usize, to: usize, runs: &mut Vec<(u32, u32)>, b: &mut Bytes) -> usize {
        let (left, right) = &self.sound;
        let to = to.min(left.len()).min(right.len());
        if from < to {
            runs.push((b.0.len() as u32, (to - from) as u32));
            let whole = |sample: &f32| ((sample * 32767.0).round() as i16).to_le_bytes();
            for (left, right) in left[from..to].iter().zip(&right[from..to]) {
                b.put(&whole(left)).put(&whole(right));
            }
        }
        to.max(from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The atoms in `bytes`, each as its name and what is in it.
    fn atoms(mut bytes: &[u8]) -> Vec<(String, &[u8])> {
        let mut found = Vec::new();
        while !bytes.is_empty() {
            let size = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
            found.push((String::from_utf8_lossy(&bytes[4..8]).into_owned(), &bytes[8..size]));
            bytes = &bytes[size..];
        }
        found
    }

    fn inside<'a>(bytes: &'a [u8], path: &[&str]) -> &'a [u8] {
        path.iter().fold(bytes, |bytes, name| {
            atoms(bytes).into_iter().find(|(one, _)| one == name).unwrap().1
        })
    }

    fn longs(bytes: &[u8]) -> Vec<u32> {
        let (whole, _) = bytes.as_chunks();
        whole.iter().map(|four| u32::from_be_bytes(*four)).collect()
    }

    fn movie(pictures: usize) -> Movie {
        let sound: Vec<f32> = (0..pictures * 1600).map(|n| (n % 100) as f32 / 100.0).collect();
        Movie {
            size: (64, 36),
            fps: 30,
            pictures: (0..pictures).map(|n| vec![n as u8; 10 + n]).collect(),
            rate: 48_000,
            sound: (sound.clone(), sound.iter().map(|level| -level).collect()),
        }
    }

    #[test]
    fn the_index_leads_to_every_picture_and_sample() {
        let movie = movie(40);
        let file = movie.write().unwrap();
        let names: Vec<_> = atoms(&file).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["ftyp", "mdat", "moov"]);
        let tracks: Vec<_> = atoms(inside(&file, &["moov"])).into_iter().skip(1).collect();
        assert_eq!(tracks.len(), 2);
        let table = |track: usize, name: &str| longs(inside(tracks[track].1, &["mdia", "minf", "stbl", name]));

        assert_eq!(table(0, "stts"), [0, 1, 40, 1]);
        // fifteen in a run, and ten in the last
        assert_eq!(table(0, "stsc"), [0, 2, 1, 15, 1, 3, 10, 1]);
        let (sizes, starts) = (table(0, "stsz"), table(0, "stco"));
        let mut nth = 0;
        for (run, start) in starts[2..].iter().enumerate() {
            let mut at = *start as usize;
            for _ in 0..if run < 2 { 15 } else { 10 } {
                let size = sizes[3 + nth] as usize;
                assert_eq!(&file[at..at + size], movie.pictures[nth]);
                (at, nth) = (at + size, nth + 1);
            }
        }
        assert_eq!(nth, 40);

        assert_eq!(table(1, "stts"), [0, 1, 64_000, 1]);
        assert_eq!(table(1, "stsz"), [0, 4, 64_000]);
        assert_eq!(table(1, "stsc"), [0, 2, 1, 24_000, 1, 3, 16_000, 1]);
        let second = table(1, "stco")[3] as usize;
        assert_eq!(file[second..second + 2], [0, 0]);
        assert_eq!(file[second + 4..second + 6], 328i16.to_le_bytes());
        assert_eq!(file[second + 6..second + 8], (-328i16).to_le_bytes());
    }

    #[test]
    fn a_movie_without_sound_lists_none() {
        let silent = Movie {
            sound: Default::default(),
            ..movie(2)
        };
        let file = silent.write().unwrap();
        assert_eq!(atoms(inside(&file, &["moov"])).len(), 2);
    }
}
