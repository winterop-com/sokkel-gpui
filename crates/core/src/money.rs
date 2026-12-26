//! Sums of money as whole minor units of a currency (cents, øre, yen), after sokkel-ui's `lib/money`. A sum is
//! written in a locale, with the minus sign (U+2212). It has the decimals of the currency, and the symbol or the
//! code. The module also reads a sum that a user types.
//!
//! The web writes a sum with `Intl.NumberFormat`, but Rust has no `Intl`. Thus [`MoneyFormat`] contains the data from
//! CLDR for some locales. They are en-US (the default, as on the web), en-GB, nb-NO (also `nb`, `no` and `nn`),
//! sv-SE, da-DK, de-DE, fr-FR and ja-JP. For another tag, it uses en-US.
//!
//! For a currency that it knows by its ISO 4217 code, it has the exponent, the symbols and the English name. For
//! another code, it writes the code, with two decimals unless `exponent` gives another number.

/// The minus sign (U+2212) of a sum, in place of a hyphen.
pub const MINUS: char = '\u{2212}';
const NBSP: char = '\u{a0}';
const NNBSP: char = '\u{202f}';

/// How a sum shows its currency, as `MoneyDisplay` on the web.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MoneyDisplay {
    /// The symbol, as in the locale: `$` and `NOK` in en-US, `kr` in nb-NO.
    #[default]
    Symbol,
    /// A narrow symbol: `kr` for NOK, `$` for CAD.
    NarrowSymbol,
    /// The code: `NOK`.
    Code,
    /// The name after the number: `1,249.50 Norwegian kroner`. Only English locales use the name.
    /// Other locales use the code.
    Name,
    /// No currency, only the number.
    None,
}

/// When a sum has a sign, as `MoneySign` on the web.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MoneySign {
    /// Only a minus.
    #[default]
    Auto,
    /// Also a plus before a positive sum and before zero: `+$4.00`, for a change.
    Always,
    /// A plus before a positive sum, and no sign before zero.
    ExceptZero,
}

/// One currency as ISO 4217 and CLDR's English know it.
struct Currency {
    code: &'static str,
    exponent: u32,
    symbol: &'static str,
    narrow: &'static str,
    one: &'static str,
    other: &'static str,
}

const fn currency(
    code: &'static str,
    exponent: u32,
    symbol: &'static str,
    narrow: &'static str,
    one: &'static str,
    other: &'static str,
) -> Currency {
    Currency {
        code,
        exponent,
        symbol,
        narrow,
        one,
        other,
    }
}

/// The currencies known by code, with en-US's symbols.
const CURRENCIES: &[Currency] = &[
    currency("USD", 2, "$", "$", "US dollar", "US dollars"),
    currency("EUR", 2, "€", "€", "euro", "euros"),
    currency("GBP", 2, "£", "£", "British pound", "British pounds"),
    currency("NOK", 2, "NOK", "kr", "Norwegian krone", "Norwegian kroner"),
    currency("SEK", 2, "SEK", "kr", "Swedish krona", "Swedish kronor"),
    currency("DKK", 2, "DKK", "kr", "Danish krone", "Danish kroner"),
    currency("ISK", 0, "ISK", "kr", "Icelandic króna", "Icelandic krónur"),
    currency("CHF", 2, "CHF", "CHF", "Swiss franc", "Swiss francs"),
    currency("JPY", 0, "¥", "¥", "Japanese yen", "Japanese yen"),
    currency("CNY", 2, "CN¥", "¥", "Chinese yuan", "Chinese yuan"),
    currency("INR", 2, "₹", "₹", "Indian rupee", "Indian rupees"),
    currency("KRW", 0, "₩", "₩", "South Korean won", "South Korean won"),
    currency("CAD", 2, "CA$", "$", "Canadian dollar", "Canadian dollars"),
    currency("AUD", 2, "A$", "$", "Australian dollar", "Australian dollars"),
    currency("KWD", 3, "KWD", "KWD", "Kuwaiti dinar", "Kuwaiti dinars"),
    currency("BHD", 3, "BHD", "BHD", "Bahraini dinar", "Bahraini dinars"),
];

fn known(code: &str) -> Option<&'static Currency> {
    CURRENCIES.iter().find(|c| c.code.eq_ignore_ascii_case(code))
}

/// The number of digits after the decimal mark of a currency, from ISO 4217: 2 for NOK and USD, 0
/// for JPY, 3 for KWD. It is 2 for an unknown code, as in `Intl`.
pub fn currency_exponent(code: &str) -> u32 {
    known(code).map_or(2, |c| c.exponent)
}

/// What a sum needs of a locale: its marks, where a currency's mark stands, and the symbols it
/// writes its own way.
struct Locale {
    decimal: char,
    group: char,
    /// The currency's mark after the number, a no-break space before it (`72,50 kr`); before it
    /// otherwise, spaced only after a letter (`$72.50`, `NOK 72.50`).
    after: bool,
    /// The symbols it writes its own way, by code: `(code, symbol, narrow)`, a narrow of `""`
    /// keeping the currency's own.
    symbols: &'static [(&'static str, &'static str, &'static str)],
    /// Whether it names a currency in English.
    english: bool,
}

const EN_US: Locale = Locale {
    decimal: '.',
    group: ',',
    after: false,
    symbols: &[],
    english: true,
};

/// The locale a tag names, by its language (and en-GB by its region); en-US for any other.
fn locale_of(tag: &str) -> Locale {
    let lower = tag.to_ascii_lowercase().replace('_', "-");
    let language = lower.split('-').next().unwrap_or("");
    match language {
        "en" if lower.ends_with("-gb") => Locale {
            symbols: &[("USD", "US$", ""), ("JPY", "JP¥", "")],
            ..EN_US
        },
        "nb" | "no" | "nn" => Locale {
            decimal: ',',
            group: NBSP,
            after: true,
            symbols: &[
                ("USD", "USD", ""),
                ("NOK", "kr", ""),
                ("JPY", "JPY", ""),
                ("CAD", "CAD", ""),
                ("AUD", "AUD", ""),
                ("CNY", "CNY", ""),
                ("INR", "INR", ""),
                ("KRW", "KRW", ""),
            ],
            english: false,
        },
        "sv" => Locale {
            decimal: ',',
            group: NBSP,
            after: true,
            symbols: &[
                ("USD", "US$", ""),
                ("GBP", "GBP", ""),
                ("NOK", "Nkr", ""),
                ("SEK", "kr", ""),
                ("DKK", "Dkr", ""),
                ("ISK", "Ikr", ""),
                ("JPY", "JPY", ""),
                ("AUD", "AUD", ""),
                ("CNY", "CNY", ""),
                ("INR", "INR", ""),
                ("KRW", "KRW", ""),
            ],
            english: false,
        },
        "da" => Locale {
            decimal: ',',
            group: '.',
            after: true,
            symbols: &[
                ("USD", "US$", ""),
                ("NOK", "NOK", "kr."),
                ("SEK", "SEK", "kr."),
                ("DKK", "kr.", "kr."),
                ("ISK", "ISK", "kr."),
                ("JPY", "JP¥", ""),
                ("AUD", "AU$", ""),
            ],
            english: false,
        },
        "de" => Locale {
            decimal: ',',
            group: '.',
            after: true,
            symbols: &[("AUD", "AU$", "")],
            english: false,
        },
        "fr" => Locale {
            decimal: ',',
            group: NNBSP,
            after: true,
            symbols: &[
                ("USD", "$US", ""),
                ("GBP", "£GB", ""),
                ("JPY", "JPY", ""),
                ("CAD", "$CA", ""),
                ("AUD", "$AU", ""),
                ("CNY", "CNY", ""),
            ],
            english: false,
        },
        "ja" => Locale {
            symbols: &[("JPY", "¥", "\u{ffe5}"), ("CNY", "元", "\u{ffe5}")],
            english: false,
            ..EN_US
        },
        _ => EN_US,
    }
}

/// The format to write and read sums in one currency. It has the `currency`, `locale`, `exponent`,
/// `display`, `sign` and `trim` of the money parts.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MoneyFormat {
    currency: String,
    locale: String,
    exponent: Option<u32>,
    display: MoneyDisplay,
    sign: MoneySign,
    trim: bool,
}

impl MoneyFormat {
    /// A format for sums in `currency`, an ISO 4217 code. The default is en-US with the symbol of
    /// the currency.
    pub fn new(currency: impl Into<String>) -> Self {
        Self {
            currency: currency.into().to_ascii_uppercase(),
            locale: "en-US".into(),
            exponent: None,
            display: MoneyDisplay::Symbol,
            sign: MoneySign::Auto,
            trim: false,
        }
    }

    /// Sets the locale of the sums, a BCP 47 tag.
    pub fn locale(mut self, locale: impl Into<String>) -> Self {
        self.locale = locale.into();
        self
    }

    /// Sets the number of digits after the decimal mark, which also sets the number of minor units
    /// in one unit. The default is that of the currency.
    pub fn exponent(mut self, exponent: Option<u32>) -> Self {
        self.exponent = exponent;
        self
    }

    pub fn display(mut self, display: MoneyDisplay) -> Self {
        self.display = display;
        self
    }

    pub fn sign(mut self, sign: MoneySign) -> Self {
        self.sign = sign;
        self
    }

    /// Removes the decimals of a sum without a fraction: `50 kr` and not `50,00 kr`. A sum with a
    /// fraction keeps its decimals.
    pub fn trim(mut self, trim: bool) -> Self {
        self.trim = trim;
        self
    }

    /// The code of the currency.
    pub fn currency(&self) -> &str {
        &self.currency
    }

    /// The number of digits after the decimal mark: the given exponent, or that of the currency.
    pub fn places(&self) -> u32 {
        self.exponent.unwrap_or_else(|| currency_exponent(&self.currency))
    }

    /// One full unit in minor units: 100 for NOK, 1 for JPY.
    pub fn unit(&self) -> i64 {
        10_i64.pow(self.places())
    }

    /// The currency's mark as the locale writes it beside a sum of `one` unit or another, and
    /// whether it stands before the number; none with display none.
    fn mark_for(&self, one: bool) -> Option<(String, bool)> {
        let locale = locale_of(&self.locale);
        let code = self.currency.as_str();
        let currency = known(code);
        let own = locale.symbols.iter().find(|(c, ..)| *c == code);
        let text = match self.display {
            MoneyDisplay::None => return None,
            MoneyDisplay::Symbol => own.map_or_else(
                || currency.map_or(code, |c| c.symbol).to_owned(),
                |(_, symbol, _)| (*symbol).to_owned(),
            ),
            MoneyDisplay::NarrowSymbol => match own {
                Some((_, _, narrow)) if !narrow.is_empty() => (*narrow).to_owned(),
                _ => currency.map_or(code, |c| c.narrow).to_owned(),
            },
            MoneyDisplay::Code => code.to_owned(),
            MoneyDisplay::Name => match currency {
                Some(c) if locale.english => (if one { c.one } else { c.other }).to_owned(),
                _ => code.to_owned(),
            },
        };
        let before = !locale.after && self.display != MoneyDisplay::Name;
        Some((text, before))
    }

    /// The symbol or code of the currency in the locale, and whether it comes before the number
    /// (`$` before in en-US, `kr` after in nb-NO). It is the same as `currencyMark` on the web. It
    /// is `None` when the format does not show the currency.
    pub fn mark(&self) -> Option<(String, bool)> {
        self.mark_for(false)
    }

    /// The digits of a sum of `minor` units, unsigned, in the locale's marks with the currency's
    /// decimals (none with `trim` on a whole sum).
    fn digits(&self, minor: i64, trim: bool) -> String {
        let locale = locale_of(&self.locale);
        let places = self.places();
        let scale = 10_u128.pow(places);
        let abs = u128::from(minor.unsigned_abs());
        let (whole, fraction) = (abs / scale, abs % scale);
        let plain = whole.to_string();
        let mut out = String::new();
        for (index, digit) in plain.chars().enumerate() {
            if index > 0 && (plain.len() - index).is_multiple_of(3) {
                out.push(locale.group);
            }
            out.push(digit);
        }
        if places > 0 && !(trim && fraction == 0) {
            out.push(locale.decimal);
            out.push_str(&format!("{fraction:0width$}", width = places as usize));
        }
        out
    }

    /// Writes a sum of `minor` units, as `formatMoney` on the web. It has the sign, the number and
    /// the currency, in the order of the locale. 7250 NOK is `NOK 72.50` in en-US and `72,50 kr` in
    /// nb-NO. -1500 USD is `−$15.00`.
    pub fn write(&self, minor: i64) -> String {
        let sign = match (minor.signum(), self.sign) {
            (-1, _) => Some(MINUS),
            (1, MoneySign::Always | MoneySign::ExceptZero) | (0, MoneySign::Always) => Some('+'),
            _ => None,
        };
        let number = self.digits(minor, self.trim);
        // the singular name for a sum of exactly one unit written without decimals, as CLDR's
        // English plural rule has it
        let decimal = locale_of(&self.locale).decimal;
        let one = minor.unsigned_abs() == self.unit().unsigned_abs() && !number.contains(decimal);
        let mut out = String::new();
        out.extend(sign);
        match self.mark_for(one) {
            Some((mark, true)) => {
                let spaced = mark.chars().last().is_some_and(char::is_alphabetic);
                out.push_str(&mark);
                if spaced {
                    out.push(NBSP);
                }
                out.push_str(&number);
            }
            Some((mark, false)) => {
                out.push_str(&number);
                out.push(if self.display == MoneyDisplay::Name { ' ' } else { NBSP });
                out.push_str(&mark);
            }
            None => out.push_str(&number),
        }
        out
    }

    /// Writes only the number of a sum, as in a money field and as `moneyNumber` on the web. It has
    /// the marks and groups of the locale, all decimals of the currency, and the minus sign before
    /// a negative sum. It has no symbol or code (`1,250.50` in en-US, `1 250,50` in nb-NO).
    pub fn number(&self, minor: i64) -> String {
        let number = self.digits(minor, false);
        if minor < 0 { format!("{MINUS}{number}") } else { number }
    }

    /// Reads a number with the marks of the locale, in full units. The number is not rounded, so it
    /// can have more decimals than the currency.
    ///
    /// It can have groups of three digits between the group marks of the locale (or spaces, when
    /// the locale uses a space). It can start with a minus, a hyphen or a plus. The result is
    /// `None` when the text is not a number.
    pub fn read(&self, typed: &str) -> Option<f64> {
        let locale = locale_of(&self.locale);
        let text = typed.trim();
        let (negative, rest) = match text.chars().next()? {
            '-' | MINUS => (true, &text[text.chars().next()?.len_utf8()..]),
            '+' => (false, &text[1..]),
            _ => (false, text),
        };
        let rest = rest.trim_start();
        let (whole, fraction) = match rest.split_once(locale.decimal) {
            Some((whole, fraction)) => (whole, Some(fraction)),
            None => (rest, None),
        };
        let spaced = locale.group.is_whitespace();
        let is_group = |c: char| c == locale.group || (spaced && c.is_whitespace());
        let digits: String = if whole.chars().any(is_group) {
            let groups: Vec<&str> = whole.split(is_group).collect();
            let fits = !groups[0].is_empty()
                && groups[0].len() <= 3
                && groups[1..].iter().all(|g| g.len() == 3)
                && groups.iter().all(|g| g.chars().all(|c| c.is_ascii_digit()));
            if !fits {
                return None;
            }
            groups.concat()
        } else {
            whole.to_owned()
        };
        let fraction = fraction.unwrap_or("");
        let readable = |part: &str| part.chars().all(|c| c.is_ascii_digit());
        if (digits.is_empty() && fraction.is_empty()) || !readable(&digits) || !readable(fraction) {
            return None;
        }
        let plain = format!(
            "{}{}.{}",
            if negative { "-" } else { "" },
            if digits.is_empty() { "0" } else { &digits },
            if fraction.is_empty() { "0" } else { fraction }
        );
        plain.parse::<f64>().ok().filter(|v| v.is_finite())
    }
}

/// Whether `value` has a maximum of `places` digits after its point, as `withinPlaces` on the web.
pub fn within_places(value: f64, places: u32) -> bool {
    let written = format!("{}", value.abs());
    written
        .split_once('.')
        .is_none_or(|(_, fraction)| fraction.len() <= places as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sum(minor: i64, currency: &str, locale: &str) -> String {
        MoneyFormat::new(currency).locale(locale).write(minor)
    }

    #[test]
    fn sums_are_written_as_intl_writes_them() {
        assert_eq!(sum(7250, "USD", "en-US"), "$72.50");
        assert_eq!(sum(-1500, "USD", "en-US"), "\u{2212}$15.00");
        assert_eq!(sum(7250, "NOK", "en-US"), "NOK\u{a0}72.50");
        assert_eq!(sum(7250, "NOK", "nb-NO"), "72,50\u{a0}kr");
        assert_eq!(sum(-123_450, "NOK", "nb-NO"), "\u{2212}1\u{a0}234,50\u{a0}kr");
        assert_eq!(sum(1250, "JPY", "en-US"), "¥1,250");
        assert_eq!(sum(1_234_500, "KWD", "en-US"), "KWD\u{a0}1,234.500");
        assert_eq!(sum(123_450, "EUR", "de-DE"), "1.234,50\u{a0}€");
        assert_eq!(sum(123_450, "EUR", "fr-FR"), "1\u{202f}234,50\u{a0}€");
        assert_eq!(sum(123_450, "USD", "en-GB"), "US$1,234.50");
        assert_eq!(sum(123_450, "DKK", "da-DK"), "1.234,50\u{a0}kr.");
        assert_eq!(sum(123_450, "NOK", "sv-SE"), "1\u{a0}234,50\u{a0}Nkr");
        assert_eq!(sum(100, "XTS", "en-US"), "XTS\u{a0}1.00");
        assert_eq!(sum(-123_450, "CNY", "ja-JP"), "\u{2212}元\u{a0}1,234.50");
        assert_eq!(sum(124_950, "JPY", "ja-JP"), "¥124,950");
    }

    #[test]
    fn a_sum_names_its_currency_and_signs_as_asked() {
        let usd = MoneyFormat::new("USD");
        assert_eq!(usd.clone().sign(MoneySign::Always).write(400), "+$4.00");
        assert_eq!(usd.clone().sign(MoneySign::Always).write(0), "+$0.00");
        assert_eq!(usd.clone().sign(MoneySign::ExceptZero).write(0), "$0.00");
        assert_eq!(usd.clone().display(MoneyDisplay::Code).write(100), "USD\u{a0}1.00");
        let nok = MoneyFormat::new("NOK");
        assert_eq!(
            nok.clone().display(MoneyDisplay::NarrowSymbol).write(100),
            "kr\u{a0}1.00"
        );
        assert_eq!(
            nok.clone().display(MoneyDisplay::Name).write(124_950),
            "1,249.50 Norwegian kroner"
        );
        assert_eq!(
            MoneyFormat::new("ISK").display(MoneyDisplay::Name).write(1),
            "1 Icelandic króna"
        );
        assert_eq!(nok.clone().display(MoneyDisplay::None).write(-5000), "\u{2212}50.00");
        assert_eq!(nok.clone().locale("nb-NO").trim(true).write(5000), "50\u{a0}kr");
        assert_eq!(nok.clone().locale("nb-NO").trim(true).write(5050), "50,50\u{a0}kr");
        assert_eq!(usd.clone().trim(true).write(10_000), "$100");
    }

    #[test]
    fn a_field_reads_and_writes_the_number_alone() {
        let nok = MoneyFormat::new("NOK").locale("nb-NO");
        assert_eq!(nok.number(125_050), "1\u{a0}250,50");
        assert_eq!(nok.number(-125_050), "\u{2212}1\u{a0}250,50");
        assert_eq!(nok.read("1 250,50"), Some(1250.5));
        assert_eq!(nok.read("1\u{a0}250,5"), Some(1250.5));
        assert_eq!(nok.read("\u{2212}12,505"), Some(-12.505));
        assert_eq!(nok.read("12 34,5"), None);
        assert_eq!(nok.read("tolv"), None);
        let usd = MoneyFormat::new("USD");
        assert_eq!(usd.number(125_050), "1,250.50");
        assert_eq!(usd.read("1,250.5"), Some(1250.5));
        assert_eq!(usd.read("-15"), Some(-15.0));
        assert_eq!(usd.read(".5"), Some(0.5));
        assert_eq!(usd.read("1,25"), None);
        assert_eq!(usd.read(""), None);
        assert_eq!(usd.mark(), Some(("$".into(), true)));
        assert_eq!(nok.mark(), Some(("kr".into(), false)));
        assert!(within_places(72.5, 2));
        assert!(!within_places(72.505, 2));
        assert!(within_places(1250.0, 0));
    }
}
