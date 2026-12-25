//! The units of measure a server's quantities come in, by their UCUM codes: how much of the base
//! units each is, for the ones clinical records use. The web's engine knows all of UCUM.

/// The base units in UCUM's order.
const BASE: [&str; 7] = ["m", "s", "g", "rad", "K", "C", "cd"];

type Dims = [i32; 7];

const NONE: Dims = [0; 7];
const LENGTH: Dims = [1, 0, 0, 0, 0, 0, 0];
const VOLUME: Dims = [3, 0, 0, 0, 0, 0, 0];
const TIME: Dims = [0, 1, 0, 0, 0, 0, 0];
const MASS: Dims = [0, 0, 1, 0, 0, 0, 0];
const HEAT: Dims = [0, 0, 0, 0, 1, 0, 0];
const FORCE: Dims = [1, -2, 1, 0, 0, 0, 0];
const PRESSURE: Dims = [-1, -2, 1, 0, 0, 0, 0];
const ENERGY: Dims = [2, -2, 1, 0, 0, 0, 0];
const POWER: Dims = [2, -3, 1, 0, 0, 0, 0];

const MOLE: f64 = 6.022_136_7e23;

/// A unit's code, how much of its base units it is, those, and whether it takes a prefix.
const UNITS: [(&str, f64, Dims, bool); 48] = [
    ("m", 1.0, LENGTH, true),
    ("s", 1.0, TIME, true),
    ("g", 1.0, MASS, true),
    ("rad", 1.0, [0, 0, 0, 1, 0, 0, 0], true),
    ("K", 1.0, HEAT, true),
    ("C", 1.0, [0, 0, 0, 0, 0, 1, 0], true),
    ("cd", 1.0, [0, 0, 0, 0, 0, 0, 1], true),
    ("10*", 10.0, NONE, false),
    ("10^", 10.0, NONE, false),
    ("%", 0.01, NONE, false),
    ("[ppth]", 1e-3, NONE, false),
    ("[ppm]", 1e-6, NONE, false),
    ("mol", MOLE, NONE, true),
    ("eq", MOLE, NONE, true),
    ("osm", MOLE, NONE, true),
    ("min", 60.0, TIME, false),
    ("h", 3600.0, TIME, false),
    ("d", 86_400.0, TIME, false),
    ("wk", 604_800.0, TIME, false),
    ("mo", 2_629_800.0, TIME, false),
    ("a", 31_557_600.0, TIME, false),
    ("L", 1e-3, VOLUME, true),
    ("l", 1e-3, VOLUME, true),
    ("ar", 100.0, [2, 0, 0, 0, 0, 0, 0], true),
    ("Hz", 1.0, [0, -1, 0, 0, 0, 0, 0], true),
    ("Bq", 1.0, [0, -1, 0, 0, 0, 0, 0], true),
    ("N", 1000.0, FORCE, true),
    ("Pa", 1000.0, PRESSURE, true),
    ("bar", 1e8, PRESSURE, true),
    ("m[Hg]", 133_322_000.0, PRESSURE, true),
    ("m[H2O]", 9_806_650.0, PRESSURE, true),
    ("atm", 101_325_000.0, PRESSURE, false),
    ("J", 1000.0, ENERGY, true),
    ("cal", 4184.0, ENERGY, true),
    ("W", 1000.0, POWER, true),
    ("A", 1.0, [0, -1, 0, 0, 0, 1, 0], true),
    ("V", 1000.0, [2, -2, 1, 0, 0, -1, 0], true),
    ("Gy", 1.0, [2, -2, 0, 0, 0, 0, 0], true),
    ("Sv", 1.0, [2, -2, 0, 0, 0, 0, 0], true),
    ("kat", MOLE, [0, -1, 0, 0, 0, 0, 0], true),
    ("U", 1e-6 * MOLE / 60.0, [0, -1, 0, 0, 0, 0, 0], true),
    ("u", 1.660_540_2e-24, MASS, true),
    ("t", 1e6, MASS, true),
    ("[in_i]", 0.025_400_000_000_000_002, LENGTH, false),
    ("[ft_i]", 0.304_8, LENGTH, false),
    ("[lb_av]", 453.592_37, MASS, false),
    ("[oz_av]", 28.349_523_125, MASS, false),
    ("deg", std::f64::consts::PI / 180.0, [0, 0, 0, 1, 0, 0, 0], false),
];

const PREFIXES: [(&str, f64); 18] = [
    ("da", 10.0),
    ("Y", 1e24),
    ("Z", 1e21),
    ("E", 1e18),
    ("P", 1e15),
    ("T", 1e12),
    ("G", 1e9),
    ("M", 1e6),
    ("k", 1e3),
    ("h", 100.0),
    ("d", 0.1),
    ("c", 0.01),
    ("m", 1e-3),
    ("u", 1e-6),
    ("n", 1e-9),
    ("p", 1e-12),
    ("f", 1e-15),
    ("a", 1e-18),
];

/// A temperature's scale: how much one step is, and what its nothing is in kelvin.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Scale {
    step: f64,
    zero: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Unit {
    pub magnitude: f64,
    dims: Dims,
    scale: Option<Scale>,
}

impl Unit {
    const ONE: Self = Self {
        magnitude: 1.0,
        dims: NONE,
        scale: None,
    };

    /// Read from its UCUM code: `mm[Hg]`, `kg/m2`, `10*9/L`, `{beats}/min`.
    pub fn read(code: &str) -> Option<Self> {
        if code.is_empty() || code.len() > 200 {
            return None;
        }
        let mut rest = code;
        let unit = Self::term(&mut rest, 0)?;
        rest.is_empty().then_some(unit)
    }

    fn term(rest: &mut &str, depth: usize) -> Option<Self> {
        let mut unit = Self::ONE;
        let mut over = rest.starts_with('/');
        if over {
            *rest = &rest[1..];
        }
        loop {
            let next = Self::part(rest, depth)?;
            unit = unit.times(next, if over { -1 } else { 1 })?;
            over = match rest.chars().next() {
                Some('.') => false,
                Some('/') => true,
                _ => return Some(unit),
            };
            *rest = &rest[1..];
        }
    }

    fn part(rest: &mut &str, depth: usize) -> Option<Self> {
        if let Some(inner) = rest.strip_prefix('(') {
            if depth == 8 {
                return None;
            }
            *rest = inner;
            let unit = Self::term(rest, depth + 1)?;
            *rest = rest.strip_prefix(')')?;
            return Some(unit);
        }
        let mut bracket = false;
        let end = rest
            .find(|c| {
                match c {
                    '[' => bracket = true,
                    ']' => bracket = false,
                    '.' | '/' | '(' | ')' | '{' => return !bracket,
                    _ => {}
                }
                false
            })
            .unwrap_or(rest.len());
        let (symbol, after) = rest.split_at(end);
        *rest = after;
        let note = rest.strip_prefix('{').and_then(|note| note.find('}'));
        if let Some(len) = note {
            *rest = &rest[len + 2..];
        }
        if symbol.is_empty() {
            return note.map(|_| Self::ONE);
        }
        if symbol.bytes().all(|byte| byte.is_ascii_digit()) {
            return Some(Self {
                magnitude: symbol.parse().ok()?,
                ..Self::ONE
            });
        }
        let atom = symbol.trim_end_matches(|c: char| c.is_ascii_digit());
        let digits = &symbol[atom.len()..];
        let (atom, sign) = match atom.strip_suffix(['+', '-']).filter(|_| !digits.is_empty()) {
            Some(bare) => (bare, if atom.ends_with('-') { -1 } else { 1 }),
            None => (atom, 1),
        };
        let exponent: i32 = if digits.is_empty() { 1 } else { digits.parse().ok()? };
        let unit = Self::atom(atom)?;
        if exponent == 1 && sign == 1 {
            return Some(unit);
        }
        Self::ONE.times(unit, sign * exponent)
    }

    fn atom(code: &str) -> Option<Self> {
        let find = |code: &str| UNITS.iter().find(|unit| unit.0 == code);
        let scaled = |step: f64, zero: f64| Self {
            magnitude: step,
            dims: HEAT,
            scale: Some(Scale { step, zero }),
        };
        match code {
            "Cel" => return Some(scaled(1.0, 273.15)),
            "[degF]" => return Some(scaled(5.0 / 9.0, 459.67 * 5.0 / 9.0)),
            _ => {}
        }
        let (unit, prefix) = match find(code) {
            Some(unit) => (unit, 1.0),
            None => PREFIXES.iter().find_map(|(prefix, factor)| {
                let unit = find(code.strip_prefix(prefix)?).filter(|unit| unit.3)?;
                Some((unit, *factor))
            })?,
        };
        Some(Self {
            magnitude: unit.1 * prefix,
            dims: unit.2,
            scale: None,
        })
    }

    /// This and `other` to a power. A temperature's scale stands alone.
    fn times(self, other: Self, power: i32) -> Option<Self> {
        if self.magnitude == 1.0 && self.dims == NONE && self.scale.is_none() && power == 1 {
            return Some(other);
        }
        if self.scale.is_some() || other.scale.is_some() || power.abs() > 99 {
            return None;
        }
        let factor = other.magnitude.powi(power.abs());
        let mut dims = self.dims;
        for (at, dim) in dims.iter_mut().enumerate() {
            *dim += other.dims[at].checked_mul(power)?;
        }
        Some(Self {
            magnitude: if power < 0 {
                self.magnitude / factor
            } else {
                self.magnitude * factor
            },
            dims,
            scale: None,
        })
    }

    /// Whether nothing on it is not nothing, as on a thermometer.
    pub fn is_special(&self) -> bool {
        self.scale.is_some()
    }

    pub fn is_like(&self, other: &Self) -> bool {
        self.dims == other.dims
    }

    /// Whether it counts and measures nothing.
    pub fn is_plain(&self) -> bool {
        self.dims == NONE
    }

    /// Its base units as the engine writes them: `m-1.s-2.g1`, or `1`.
    pub fn base(&self) -> String {
        let parts: Vec<String> = BASE
            .iter()
            .zip(self.dims)
            .filter(|(_, exponent)| *exponent != 0)
            .map(|(name, exponent)| format!("{name}{exponent}"))
            .collect();
        if parts.is_empty() {
            "1".to_owned()
        } else {
            parts.join(".")
        }
    }

    /// So much of this in another unit like it.
    pub fn convert(&self, value: f64, to: &Self) -> Option<f64> {
        if !self.is_like(to) {
            return None;
        }
        if self.scale.is_none() && to.scale.is_none() {
            return Some(value * self.magnitude / to.magnitude);
        }
        let of = |unit: &Self| {
            unit.scale.unwrap_or(Scale {
                step: unit.magnitude,
                zero: 0.0,
            })
        };
        let (from, to) = (of(self), of(to));
        Some((value * from.step + from.zero - to.zero) / to.step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_read_as_ucum_reads_them() {
        let pressure = Unit::read("mm[Hg]").unwrap();
        assert_eq!(pressure.base(), "m-1.s-2.g1");
        assert!((pressure.magnitude - 133_322.0).abs() < 1e-6);
        assert_eq!(Unit::read("{beats}/min").unwrap().base(), "s-1");
        assert!((Unit::read("10*9/L").unwrap().magnitude - 1e12).abs() < 1.0);
        assert_eq!(Unit::read("(m1.g1)/(s1)").unwrap().base(), "m1.s-1.g1");
        for bad in ["", "bogus", "(m", "m)", "m..g", "10*99999999999", "Cel2"] {
            assert!(Unit::read(bad).is_none(), "a unit read that is none");
        }
    }

    #[test]
    fn temperatures_have_their_own_nothing() {
        let (f, c) = (Unit::read("[degF]").unwrap(), Unit::read("Cel").unwrap());
        assert!((f.convert(98.6, &c).unwrap() - 37.0).abs() < 1e-9);
        assert!(c.convert(1.0, &Unit::read("kg").unwrap()).is_none());
    }
}
