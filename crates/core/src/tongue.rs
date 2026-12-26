//! The numbers, plurals and days of a locale, from CLDR through ICU4X, as from the `Intl` of a
//! browser for sokkel-ui.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use fixed_decimal::Decimal;
use icu_datetime::DateTimeFormatter;
use icu_datetime::fieldsets::builder::{DateFields, FieldSetBuilder};
use icu_datetime::fieldsets::enums::{CompositeDateTimeFieldSet, DateFieldSet};
use icu_datetime::input::{Date, DateTime, Time};
use icu_datetime::options::{Length, TimePrecision, YearStyle};
use icu_datetime::pattern::{DateTimePattern, FixedCalendarDateTimeNames};
use icu_decimal::DecimalFormatter;
use icu_locale_core::Locale;
use icu_plurals::{PluralCategory, PluralRuleType, PluralRules};
use writeable::TryWriteable as _;

use self::relative::{RELATIVE, Relative, Said};
use crate::Day;

mod relative;

/// The languages with a space before a percent sign.
const SPACED_PERCENT: [&str; 21] = [
    "be", "ca", "cs", "da", "de", "es", "fi", "fr", "gl", "hr", "lt", "mk", "nb", "nn", "no", "ro", "ru", "sk", "sl",
    "sv", "tk",
];

type Dates = DateTimeFormatter<CompositeDateTimeFieldSet>;

pub(crate) struct Tongue {
    locale: Locale,
    numbers: DecimalFormatter,
    cardinal: PluralRules,
    ordinal: PluralRules,
    /// The weekdays by one letter, from Monday.
    narrow: [String; 7],
    dates: RefCell<HashMap<Asked, Option<Rc<Dates>>>>,
}

/// The parts of a day and its clock that are asked for.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Asked {
    weekday: bool,
    date: bool,
    month: bool,
    year: bool,
    long: bool,
    clock: Option<TimePrecision>,
}

/// The locale a BCP 47 tag names, American English when it names none.
pub(crate) fn tongue(tag: &str) -> Rc<Tongue> {
    thread_local! {
        static KNOWN: RefCell<HashMap<String, Rc<Tongue>>> = RefCell::default();
    }
    KNOWN.with_borrow_mut(|known| {
        if let Some(tongue) = known.get(tag) {
            return tongue.clone();
        }
        let read = tag.replace('_', "-").parse().ok().and_then(Tongue::new);
        let american = || Tongue::new("en-US".parse().ok()?);
        let tongue = Rc::new(read.or_else(american).expect("ICU4X carries American English"));
        known.insert(tag.to_owned(), tongue.clone());
        tongue
    })
}

impl Tongue {
    fn new(locale: Locale) -> Option<Self> {
        let rules = |kind: PluralRuleType| PluralRules::try_new((&locale).into(), kind.into()).ok();
        let mut names =
            FixedCalendarDateTimeNames::<icu_calendar::Gregorian, DateFieldSet>::try_new((&locale).into()).ok()?;
        let pattern: DateTimePattern = "ccccc".parse().ok()?;
        let letter = names.include_for_pattern(&pattern).ok()?;
        let narrow = std::array::from_fn(|weekday| {
            // the first of June 2026 was a Monday
            let day = Date::try_new_gregorian(2026, 6, 1 + weekday as u8).expect("a day of June");
            letter
                .format(&day)
                .try_write_to_string()
                .unwrap_or_else(|(_, lossy)| lossy)
                .into_owned()
        });
        Some(Self {
            numbers: DecimalFormatter::try_new((&locale).into(), Default::default()).ok()?,
            cardinal: rules(PluralRuleType::Cardinal)?,
            ordinal: rules(PluralRuleType::Ordinal)?,
            narrow,
            dates: RefCell::default(),
            locale,
        })
    }

    /// A number written with a point and no groups, `-1234.5`, as the locale writes it.
    pub fn number(&self, plain: &str) -> String {
        match plain.parse::<Decimal>() {
            Ok(number) => self.numbers.format(&number).to_string(),
            Err(_) => plain.to_owned(),
        }
    }

    /// A share already written as a number, with its percent sign.
    pub fn percent(&self, number: &str) -> String {
        match self.locale.id.language.as_str() {
            language if SPACED_PERCENT.contains(&language) => format!("{number}\u{a0}%"),
            "tr" => format!("%{number}"),
            _ => format!("{number}%"),
        }
    }

    /// Which form of a message's plural `plain`, a number as [`Tongue::number`] takes it, asks for.
    pub fn plural(&self, plain: &str, ordinal: bool) -> &'static str {
        let rules = if ordinal { &self.ordinal } else { &self.cardinal };
        let number = plain.parse::<Decimal>().unwrap_or_default();
        match rules.category_for(&number) {
            PluralCategory::Zero => "zero",
            PluralCategory::One => "one",
            PluralCategory::Two => "two",
            PluralCategory::Few => "few",
            PluralCategory::Many => "many",
            PluralCategory::Other => "other",
        }
    }

    /// A count of a unit of time from now, behind now below zero: `-3` of unit 3 is `3 days ago`.
    /// The units go from the year, 0, to the minute, 5. A language without words here gets English.
    pub fn relative(&self, count: i64, unit: usize, short: bool) -> String {
        let Some(words) = self.relative_words() else {
            return tongue("en-US").relative(count, unit, short);
        };
        let Said(names, behind, ahead) = &(if short { &words.short } else { &words.long })[unit];
        let name = match count {
            -2 => names[0],
            -1 => names[1],
            1 => names[2],
            2 => names[3],
            _ => "",
        };
        if !name.is_empty() {
            return name.to_owned();
        }
        let size = count.unsigned_abs().to_string();
        let forms = if count < 0 { behind } else { ahead };
        let form = forms[usize::from(self.plural(&size, false) != "one")];
        form.replace("{0}", &self.number(&size))
    }

    /// The word for this moment: `now`.
    pub fn now(&self) -> &'static str {
        self.relative_words().unwrap_or(&RELATIVE[0]).now
    }

    fn relative_words(&self) -> Option<&'static Relative> {
        let language = match self.locale.id.language.as_str() {
            // CLDR has the words of Norwegian under Bokmål
            "no" => "nb",
            language => language,
        };
        RELATIVE.iter().find(|words| words.language == language)
    }

    /// A day with the parts ICU's `skeleton` names: `EEEMMMd` is `Thu, Dec 3` in English.
    pub fn day(&self, day: Day, skeleton: &str) -> String {
        let long = |letter: char| skeleton.matches(letter).count();
        if long('E') == 5 {
            return self.narrow[day.weekday() as usize].clone();
        }
        let asked = Asked {
            weekday: long('E') > 0,
            date: long('d') > 0,
            month: long('M') > 0,
            year: long('y') > 0,
            long: long('E').max(long('M')) == 4,
            clock: None,
        };
        self.write(asked, day, 0)
    }

    /// The time `second`s into a day, after its date with `date`: `Nov 20, 2026, 2:29:59 PM`.
    pub fn moment(&self, day: Day, second: u32, date: bool) -> String {
        let asked = Asked {
            weekday: false,
            date,
            month: date,
            year: date,
            long: false,
            clock: Some(TimePrecision::Second),
        };
        self.write(asked, day, second)
    }

    /// The time `second`s into a day to the minute: `2:29 PM`.
    pub fn minute(&self, second: u32) -> String {
        let asked = Asked {
            weekday: false,
            date: false,
            month: false,
            year: false,
            long: false,
            clock: Some(TimePrecision::Minute),
        };
        self.write(asked, Day(0), second)
    }

    fn write(&self, asked: Asked, day: Day, second: u32) -> String {
        let mut dates = self.dates.borrow_mut();
        let dates = dates.entry(asked).or_insert_with(|| self.formatter(asked).map(Rc::new));
        let (year, month, date) = day.ymd();
        let read = Date::try_new_iso(year, month as u8, date as u8).ok();
        let time = Time::try_new((second / 3600) as u8, (second / 60 % 60) as u8, (second % 60) as u8, 0).ok();
        match (dates, read.zip(time)) {
            // the thin spaces CLDR sets before `PM` are a word's own here, as in every other text
            (Some(dates), Some((date, time))) => {
                let written = dates.format(&DateTime { date, time }).to_string();
                written.replace('\u{202f}', " ")
            }
            _ => day.to_string(),
        }
    }

    fn formatter(&self, asked: Asked) -> Option<Dates> {
        let mut fields = FieldSetBuilder::new();
        fields.date_fields = match (asked.weekday, asked.date, asked.month, asked.year) {
            (true, true, true, true) => Some(DateFields::YMDE),
            (true, true, true, false) => Some(DateFields::MDE),
            (true, true, ..) => Some(DateFields::DE),
            (true, ..) => Some(DateFields::E),
            (false, true, true, true) => Some(DateFields::YMD),
            (false, true, true, false) => Some(DateFields::MD),
            (false, true, ..) => Some(DateFields::D),
            (false, false, true, true) => Some(DateFields::YM),
            (false, false, true, false) => Some(DateFields::M),
            (false, false, false, true) => Some(DateFields::Y),
            _ => None,
        };
        fields.length = Some(if asked.long { Length::Long } else { Length::Medium });
        fields.year_style = asked.year.then_some(YearStyle::Full);
        fields.time_precision = asked.clock;
        let fields = fields.build_composite_datetime().ok()?;
        DateTimeFormatter::try_new((&self.locale).into(), fields).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locale_writes_its_own_numbers() {
        let said = |tag: &str| tongue(tag).number("-1234567.5");
        assert_eq!(said("en-US"), "-1,234,567.5");
        assert_eq!(said("nb-NO"), "\u{2212}1\u{a0}234\u{a0}567,5");
        assert_eq!(said("de-DE"), "-1.234.567,5");
        assert_eq!(said("hi"), "-12,34,567.5");
        // a tag that names nothing is American English
        assert_eq!(said("not a locale"), "-1,234,567.5");
        assert_eq!(tongue("nb-NO").percent("42"), "42\u{a0}%");
        assert_eq!(tongue("pl").percent("42"), "42%");
    }

    #[test]
    fn a_plural_has_the_forms_of_its_language() {
        let said = |tag: &str| ["0", "1", "2", "5", "22", "1.5"].map(|n| tongue(tag).plural(n, false));
        assert_eq!(said("en"), ["other", "one", "other", "other", "other", "other"]);
        assert_eq!(said("pl"), ["many", "one", "few", "many", "few", "other"]);
        assert_eq!(said("ar"), ["zero", "one", "two", "few", "many", "other"]);
        assert_eq!(tongue("en").plural("22", true), "two");
        assert_eq!(tongue("nb").plural("22", true), "other");
    }

    #[test]
    fn a_day_is_written_as_the_locale_does() {
        let day = Day::from_ymd(2026, 12, 3);
        let said = |tag: &str| ["EEEMMMd", "EEEEMMMMdyyyy", "MMMMyyyy", "EEEEE", "d"].map(|s| tongue(tag).day(day, s));
        assert_eq!(
            said("en-US"),
            ["Thu, Dec 3", "Thursday, December 3, 2026", "December 2026", "T", "3"]
        );
        assert_eq!(
            said("nb-NO"),
            ["tor. 3. des.", "torsdag 3. desember 2026", "desember 2026", "T", "3."]
        );
        assert_eq!(said("ar")[3], "خ");
    }
}
