//! What Tidevann's analytics are made of, as the web's `model.ts`: its plans and prices, the world
//! it sells in, its team, and the shapes the backend keeps.

use serde::{Deserialize, Serialize};
use sokkel_gpui::money::MINUS;
use sokkel_gpui::numbers::compact_number;
use sokkel_gpui::{Filter, Icon, MoneyFormat, TableLayout, icons};
use sokkel_gpui_charts::{DashboardItem, PanelSpan};
use tidevann_shared::backend::Row;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Person {
    Ada,
    Grace,
    Linus,
    Margaret,
}

pub const PEOPLE: [Person; 4] = [Person::Ada, Person::Grace, Person::Linus, Person::Margaret];

impl Person {
    pub fn name(self) -> &'static str {
        match self {
            Person::Ada => "ada",
            Person::Grace => "grace",
            Person::Linus => "linus",
            Person::Margaret => "margaret",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Plan {
    Free,
    Team,
    Business,
}

pub const PLANS: [Plan; 3] = [Plan::Free, Plan::Team, Plan::Business];
pub const PAID: [Plan; 2] = [Plan::Team, Plan::Business];

impl Plan {
    pub fn name(self) -> &'static str {
        match self {
            Plan::Free => "Free",
            Plan::Team => "Team",
            Plan::Business => "Business",
        }
    }

    /// As the address writes it.
    pub fn id(self) -> &'static str {
        match self {
            Plan::Free => "free",
            Plan::Team => "team",
            Plan::Business => "business",
        }
    }

    /// Dollars a seat costs each month.
    pub fn price(self) -> i64 {
        match self {
            Plan::Free => 0,
            Plan::Team => 12,
            Plan::Business => 30,
        }
    }

    /// The chart color token the plan is drawn in.
    pub fn color(self) -> &'static str {
        match self {
            Plan::Free => "chart-3",
            Plan::Team => "chart-2",
            Plan::Business => "chart-4",
        }
    }
}

/// The color token the period before is drawn in, beside the period itself.
pub const BEFORE_COLOR: &str = "muted-foreground";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Region {
    Europe,
    NorthAmerica,
    SouthAmerica,
    AsiaPacific,
    MiddleEastAfrica,
}

pub const REGIONS: [Region; 5] = [
    Region::Europe,
    Region::NorthAmerica,
    Region::SouthAmerica,
    Region::AsiaPacific,
    Region::MiddleEastAfrica,
];

impl Region {
    pub fn name(self) -> &'static str {
        match self {
            Region::Europe => "Europe",
            Region::NorthAmerica => "North America",
            Region::SouthAmerica => "South America",
            Region::AsiaPacific => "Asia Pacific",
            Region::MiddleEastAfrica => "Middle East and Africa",
        }
    }

    /// As the address writes it.
    pub fn id(self) -> &'static str {
        match self {
            Region::Europe => "europe",
            Region::NorthAmerica => "north-america",
            Region::SouthAmerica => "south-america",
            Region::AsiaPacific => "asia-pacific",
            Region::MiddleEastAfrica => "middle-east-africa",
        }
    }

    /// Who looks after the paying teams of the region.
    pub fn owner(self) -> Person {
        match self {
            Region::Europe => Person::Ada,
            Region::NorthAmerica => Person::Grace,
            Region::SouthAmerica => Person::Margaret,
            Region::AsiaPacific => Person::Linus,
            Region::MiddleEastAfrica => Person::Margaret,
        }
    }

    /// Its place in `REGIONS`.
    pub fn index(self) -> usize {
        REGIONS.iter().position(|r| *r == self).unwrap_or(0)
    }
}

pub struct Country {
    pub name: &'static str,
    /// Its ISO 3166-1 code, by which the map knows it.
    pub code: &'static str,
    pub region: Region,
    /// Where its point stands on the map: latitude, longitude.
    pub at: (f64, f64),
    /// Its share of its region's sign-ups.
    pub weight: f64,
}

const fn country(name: &'static str, code: &'static str, region: Region, lon: f64, lat: f64, weight: f64) -> Country {
    Country {
        name,
        code,
        region,
        at: (lat, lon),
        weight,
    }
}

use Region::{AsiaPacific as Ap, Europe as Eu, MiddleEastAfrica as Mea, NorthAmerica as Na, SouthAmerica as Sa};

pub const COUNTRIES: [Country; 30] = [
    country("United Kingdom", "GBR", Eu, -2.0, 53.5, 16.0),
    country("Germany", "DEU", Eu, 10.4, 51.2, 18.0),
    country("France", "FRA", Eu, 2.5, 46.6, 12.0),
    country("Netherlands", "NLD", Eu, 5.3, 52.1, 8.0),
    country("Norway", "NOR", Eu, 9.0, 61.0, 7.0),
    country("Sweden", "SWE", Eu, 16.0, 62.5, 8.0),
    country("Denmark", "DNK", Eu, 9.5, 56.0, 5.0),
    country("Finland", "FIN", Eu, 26.0, 63.5, 4.0),
    country("Spain", "ESP", Eu, -3.7, 40.2, 8.0),
    country("Italy", "ITA", Eu, 12.5, 42.8, 7.0),
    country("Poland", "POL", Eu, 19.4, 52.0, 5.0),
    country("Ireland", "IRL", Eu, -8.0, 53.2, 2.0),
    country("United States", "USA", Na, -98.5, 39.8, 74.0),
    country("Canada", "CAN", Na, -106.0, 56.0, 16.0),
    country("Mexico", "MEX", Na, -102.5, 23.6, 10.0),
    country("Brazil", "BRA", Sa, -51.9, -10.8, 48.0),
    country("Argentina", "ARG", Sa, -64.0, -34.0, 20.0),
    country("Chile", "CHL", Sa, -71.2, -35.7, 14.0),
    country("Colombia", "COL", Sa, -74.3, 4.6, 18.0),
    country("Japan", "JPN", Ap, 138.3, 36.2, 22.0),
    country("Australia", "AUS", Ap, 134.5, -25.7, 24.0),
    country("India", "IND", Ap, 78.9, 21.0, 22.0),
    country("Singapore", "SGP", Ap, 103.8, 1.35, 10.0),
    country("South Korea", "KOR", Ap, 127.8, 36.5, 12.0),
    country("New Zealand", "NZL", Ap, 172.5, -41.5, 10.0),
    country("South Africa", "ZAF", Mea, 24.0, -29.0, 30.0),
    country("Nigeria", "NGA", Mea, 8.7, 9.1, 18.0),
    country("Kenya", "KEN", Mea, 37.9, 0.2, 16.0),
    country("Egypt", "EGY", Mea, 30.8, 26.8, 14.0),
    country("United Arab Emirates", "ARE", Mea, 54.0, 24.0, 22.0),
];

/// What a change to a team's plan was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChangeKind {
    Signup,
    Upgrade,
    Downgrade,
    Seats,
    Churn,
}

/// One change to a team's plan: its sign-up, a move between plans, seats bought or let go, or its
/// leaving.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub id: String,
    pub team: String,
    pub kind: ChangeKind,
    /// The moment, in milliseconds.
    pub at: i64,
    /// The plan after the change; a team that left keeps the plan it left.
    pub plan: Plan,
    /// Seats after the change; none once the team has left.
    pub seats: i64,
    /// Who made it from the app, or none for the team itself.
    pub by: Option<Person>,
    /// Whether the live stream made it, rather than the history or a person.
    pub live: bool,
}

/// A team as the backend keeps one: who it is and the steps it took.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TeamRecord {
    pub id: String,
    pub name: String,
    pub country: String,
    pub region: Region,
    pub owner: Person,
    /// When it signed up, in milliseconds.
    pub created: i64,
    /// The day it made its first project.
    pub project: Option<i64>,
    /// The day it first invited a teammate.
    pub invited: Option<i64>,
    /// The day a free team stopped using it.
    pub dormant: Option<i64>,
    pub live: bool,
}

/// The moments a team first paid, first bought more seats and first moved to Business.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Firsts {
    pub paid: Option<i64>,
    pub seats: Option<i64>,
    pub business: Option<i64>,
}

/// A team with its changes in order, and when it first took the steps a funnel counts.
#[derive(Clone, Debug, PartialEq)]
pub struct Team {
    pub record: TeamRecord,
    pub changes: Vec<Change>,
    pub firsts: Firsts,
}

impl std::ops::Deref for Team {
    type Target = TeamRecord;
    fn deref(&self) -> &TeamRecord {
        &self.record
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeamStatus {
    Active,
    Dormant,
    Churned,
}

/// What a team is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standing {
    pub plan: Plan,
    pub seats: i64,
    /// Dollars a month.
    pub mrr: i64,
    pub status: TeamStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InvoiceStatus {
    Paid,
    Open,
    Failed,
    Refunded,
}

impl InvoiceStatus {
    pub fn id(self) -> &'static str {
        match self {
            InvoiceStatus::Paid => "paid",
            InvoiceStatus::Open => "open",
            InvoiceStatus::Failed => "failed",
            InvoiceStatus::Refunded => "refunded",
        }
    }
}

/// What an invoice bills: a month of the plan, a move to a plan, or seats added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BillKind {
    Renewal,
    Upgrade,
    Seats,
}

impl BillKind {
    pub fn id(self) -> &'static str {
        match self {
            BillKind::Renewal => "renewal",
            BillKind::Upgrade => "upgrade",
            BillKind::Seats => "seats",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Invoice {
    /// Its number, given in the order the day's invoices were made.
    pub id: String,
    /// What it bills, which never changes as other invoices come and go: a person's change to it
    /// is kept under this.
    pub key: String,
    /// The team's place in the world's teams.
    pub team: usize,
    pub kind: BillKind,
    pub plan: Plan,
    pub seats: i64,
    pub amount: i64,
    pub at: i64,
    pub day: i64,
    pub status: InvoiceStatus,
    pub region: Region,
}

/// A person's change to an invoice, kept under the invoice's `key`: refunded, marked paid, a charge tried again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InvoiceChange {
    pub id: String,
    pub status: InvoiceStatus,
    pub by: Person,
    pub at: i64,
}

/// A person's change to a team itself: who looks after it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TeamEdit {
    pub id: String,
    pub owner: Person,
}

/// The steps a funnel is built from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Step {
    Visited,
    SignedUp,
    Project,
    Invited,
    Upgraded,
    Seats,
    Business,
}

pub const STEPS: [Step; 7] = [
    Step::Visited,
    Step::SignedUp,
    Step::Project,
    Step::Invited,
    Step::Upgraded,
    Step::Seats,
    Step::Business,
];

impl Step {
    pub fn name(self) -> &'static str {
        match self {
            Step::Visited => "Saw the sign-up page",
            Step::SignedUp => "Signed up",
            Step::Project => "Made a project",
            Step::Invited => "Invited a teammate",
            Step::Upgraded => "Moved to a paid plan",
            Step::Seats => "Bought more seats",
            Step::Business => "Moved to Business",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Funnel {
    pub id: String,
    pub name: String,
    pub steps: Vec<Step>,
    /// Days after signing up a team has to take every step.
    pub window: i64,
    pub by: Person,
    pub updated: i64,
}

/// The panels a report is composed from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PanelId {
    Kpis,
    Revenue,
    Funnel,
    Countries,
    Customers,
    Movements,
    Regions,
    Cohorts,
}

impl PanelId {
    pub const ALL: [Self; 8] = [
        Self::Kpis,
        Self::Revenue,
        Self::Funnel,
        Self::Countries,
        Self::Customers,
        Self::Movements,
        Self::Regions,
        Self::Cohorts,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Kpis => "Key figures",
            Self::Revenue => "Revenue over time",
            Self::Funnel => "Sign-up funnel",
            Self::Countries => "Revenue by country",
            Self::Customers => "Top customers",
            Self::Movements => "MRR movements",
            Self::Regions => "Revenue by region",
            Self::Cohorts => "Retention by cohort",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub id: String,
    pub name: String,
    pub panels: Vec<PanelId>,
    pub by: Person,
    pub updated: i64,
}

/// The key figures a dashboard can show as a tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kpi {
    Revenue,
    Mrr,
    Arr,
    Active,
    Paying,
    Arpa,
    Signups,
    Conversion,
    Churn,
    Refunded,
}

/// The six a report's key figures are.
pub const REPORT_KPIS: [Kpi; 6] = [
    Kpi::Revenue,
    Kpi::Mrr,
    Kpi::Active,
    Kpi::Signups,
    Kpi::Conversion,
    Kpi::Churn,
];

impl Kpi {
    pub fn name(self) -> &'static str {
        match self {
            Self::Revenue => "Revenue",
            Self::Mrr => "MRR",
            Self::Arr => "ARR",
            Self::Active => "Active teams",
            Self::Paying => "Paying teams",
            Self::Arpa => "ARPA",
            Self::Signups => "Sign-ups",
            Self::Conversion => "Conversion",
            Self::Churn => "Churn",
            Self::Refunded => "Refunded",
        }
    }
}

/// What a dashboard can be arranged from: each key figure as a tile, and the panels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widget {
    Kpi(Kpi),
    Panel(PanelId),
    Plans,
    Feed,
}

/// A widget as a dashboard's palette offers it: the id a layout keeps it by, its icon and how wide
/// it starts.
pub struct Offer {
    pub id: &'static str,
    pub widget: Widget,
    pub icon: Icon,
    pub span: PanelSpan,
}

const fn tile(id: &'static str, kpi: Kpi, icon: Icon) -> Offer {
    Offer {
        id,
        widget: Widget::Kpi(kpi),
        icon,
        span: PanelSpan::Sixth,
    }
}

const fn panel(id: &'static str, widget: Widget, icon: Icon, span: PanelSpan) -> Offer {
    Offer { id, widget, icon, span }
}

pub static WIDGETS: [Offer; 19] = [
    tile("revenue", Kpi::Revenue, icons::BANKNOTE),
    tile("mrr", Kpi::Mrr, icons::REPEAT),
    tile("arr", Kpi::Arr, icons::CALENDAR_CLOCK),
    tile("active", Kpi::Active, icons::USERS),
    tile("paying", Kpi::Paying, icons::CREDIT_CARD),
    tile("arpa", Kpi::Arpa, icons::USER_ROUND),
    tile("signups", Kpi::Signups, icons::USER_PLUS),
    tile("conversion", Kpi::Conversion, icons::PERCENT),
    tile("churn", Kpi::Churn, icons::USER_MINUS),
    tile("refunded", Kpi::Refunded, icons::UNDO_2),
    panel(
        "revenue-chart",
        Widget::Panel(PanelId::Revenue),
        icons::CHART_AREA,
        PanelSpan::TwoThirds,
    ),
    panel("plans", Widget::Plans, icons::CHART_PIE, PanelSpan::Third),
    panel(
        "funnel",
        Widget::Panel(PanelId::Funnel),
        icons::LIST_FILTER,
        PanelSpan::Third,
    ),
    panel(
        "countries",
        Widget::Panel(PanelId::Countries),
        icons::EARTH,
        PanelSpan::TwoThirds,
    ),
    panel("feed", Widget::Feed, icons::ACTIVITY, PanelSpan::Third),
    panel(
        "customers",
        Widget::Panel(PanelId::Customers),
        icons::TROPHY,
        PanelSpan::Half,
    ),
    panel(
        "movements",
        Widget::Panel(PanelId::Movements),
        icons::CHART_COLUMN,
        PanelSpan::Half,
    ),
    panel(
        "regions",
        Widget::Panel(PanelId::Regions),
        icons::CHART_BAR,
        PanelSpan::Half,
    ),
    panel(
        "cohorts",
        Widget::Panel(PanelId::Cohorts),
        icons::GRID_3X3,
        PanelSpan::Full,
    ),
];

impl Offer {
    pub fn of(id: &str) -> Option<&'static Self> {
        WIDGETS.iter().find(|offer| offer.id == id)
    }

    pub fn label(&self) -> &'static str {
        match self.widget {
            Widget::Kpi(kpi) => kpi.name(),
            Widget::Panel(panel) => panel.name(),
            Widget::Plans => "Revenue by plan",
            Widget::Feed => "Live feed",
        }
    }
}

/// How the invoices are set up: their filters, and their table's sort and columns.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ListSetup {
    pub filters: Vec<Filter>,
    pub layout: TableLayout,
}

/// A saved view of the invoices.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InvoiceView {
    pub id: String,
    pub name: String,
    pub state: ListSetup,
    pub locked: bool,
}

/// How a dashboard is arranged.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoardLayout {
    pub id: String,
    pub panels: Vec<DashboardItem>,
}

macro_rules! rows {
    ($($row:ty),*) => {$(
        impl Row for $row {
            fn id(&self) -> &str {
                &self.id
            }
        }
    )*};
}

rows!(Funnel, Report, Goal, InvoiceView, BoardLayout);

/// The dashboards a person arranges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardId {
    Overview,
    Revenue,
}

impl BoardId {
    pub fn id(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Revenue => "revenue",
        }
    }

    /// The dashboard as it comes, and as Reset puts it back.
    pub fn layout(self) -> Vec<DashboardItem> {
        use PanelSpan::*;
        let layout: &[(&'static str, PanelSpan)] = match self {
            Self::Overview => &[
                ("revenue", Sixth),
                ("mrr", Sixth),
                ("active", Sixth),
                ("signups", Sixth),
                ("conversion", Sixth),
                ("churn", Sixth),
                ("revenue-chart", TwoThirds),
                ("funnel", Third),
                ("countries", TwoThirds),
                ("feed", Third),
                ("customers", Half),
                ("regions", Half),
            ],
            Self::Revenue => &[
                ("mrr", Sixth),
                ("arr", Sixth),
                ("paying", Sixth),
                ("arpa", Sixth),
                ("revenue", Sixth),
                ("refunded", Sixth),
                ("revenue-chart", TwoThirds),
                ("plans", Third),
                ("movements", Half),
                ("regions", Half),
                ("cohorts", Full),
            ],
        };
        layout.iter().map(|(id, span)| DashboardItem::new(*id, *span)).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Metric {
    Mrr,
    Revenue,
    Paying,
    Active,
    Signups,
}

pub const METRICS: [Metric; 5] = [
    Metric::Mrr,
    Metric::Revenue,
    Metric::Paying,
    Metric::Active,
    Metric::Signups,
];

impl Metric {
    pub fn name(self) -> &'static str {
        match self {
            Metric::Mrr => "MRR",
            Metric::Revenue => "Revenue",
            Metric::Paying => "Paying teams",
            Metric::Active => "Active teams",
            Metric::Signups => "Sign-ups",
        }
    }

    /// Whether a goal's figure is a sum since the goal started (revenue) rather than a level now.
    pub fn sums(self) -> bool {
        matches!(self, Metric::Revenue | Metric::Signups)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    pub id: String,
    pub name: String,
    pub metric: Metric,
    pub target: f64,
    /// The day it counts from and the day it is due.
    pub start: i64,
    pub due: i64,
    pub plan: Option<Plan>,
    pub region: Option<Region>,
    pub by: Person,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Currency {
    Usd,
    Eur,
    Nok,
}

impl Currency {
    pub const ALL: [Self; 3] = [Self::Usd, Self::Eur, Self::Nok];

    pub fn code(self) -> &'static str {
        match self {
            Currency::Usd => "USD",
            Currency::Eur => "EUR",
            Currency::Nok => "NOK",
        }
    }

    /// What a dollar is in the currency.
    pub fn rate(self) -> f64 {
        match self {
            Currency::Usd => 1.0,
            Currency::Eur => 0.92,
            Currency::Nok => 10.8,
        }
    }
}

/// Dollars as the person reads them, in their currency at its fixed rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Money(pub Currency);

impl Money {
    fn format(self) -> MoneyFormat {
        MoneyFormat::new(self.0.code()).exponent(Some(0))
    }

    /// `$571,933`.
    pub fn whole(self, dollars: f64) -> String {
        self.format().write((dollars * self.0.rate()).round() as i64)
    }

    /// `$571.9K`.
    pub fn short(self, dollars: f64) -> String {
        let value = dollars * self.0.rate();
        let mark = self.format().write(0).replace('0', "");
        let sign = if value < 0.0 { MINUS.to_string() } else { String::new() };
        format!("{sign}{mark}{}", compact_number(value.abs()))
    }

    /// The currency's sign, before a figure typed in it.
    pub fn sign(self) -> String {
        self.format().mark().map_or_else(String::new, |(mark, _)| mark)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Pace {
    Fast,
    Slow,
    Off,
}

impl Pace {
    pub const ALL: [Self; 3] = [Self::Fast, Self::Slow, Self::Off];

    pub fn label(self) -> &'static str {
        match self {
            Self::Fast => "Every second or two",
            Self::Slow => "Every few seconds",
            Self::Off => "Paused",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// How often the live stream sends an event.
    pub pace: Pace,
    /// The pace the stream resumes at after a pause.
    pub resume: Option<Pace>,
    pub currency: Currency,
    /// The range a dashboard opens on, by its preset's id.
    pub range: String,
    /// Whether a dashboard compares with the period before.
    pub compare: bool,
    /// A note in the corner for each order of at least this many dollars; 0 for none.
    pub big_order: i64,
    /// A note in the corner for each team that leaves.
    pub notify_churn: bool,
    /// The name the workspace goes by in the rail.
    pub workspace: String,
    /// When the live feed was last marked read; what came after is new.
    pub feed_seen: i64,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            pace: Pace::Fast,
            resume: None,
            currency: Currency::Usd,
            range: "30d".into(),
            compare: true,
            big_order: 500,
            notify_churn: false,
            workspace: "Tidevann".into(),
            feed_seen: 0,
        }
    }
}

/// The one of a short list that a control names by its key.
pub fn keyed<T: Copy>(all: &[T], key: fn(T) -> &'static str, wanted: &str) -> Option<T> {
    all.iter().copied().find(|one| key(*one) == wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As `Intl.NumberFormat` writes them on the web.
    #[test]
    fn money_reads_in_the_persons_currency() {
        let (usd, nok) = (Money(Currency::Usd), Money(Currency::Nok));
        assert_eq!(usd.whole(577_236.0), "$577,236");
        assert_eq!(usd.short(577_236.0), "$577.2K");
        assert_eq!(usd.short(0.0), "$0");
        assert_eq!(Money(Currency::Eur).whole(100.0), "\u{20ac}92");
        assert_eq!(nok.whole(100.0), "NOK\u{a0}1,080");
        assert_eq!(nok.short(577_236.0), "NOK\u{a0}6.2M");
        assert_eq!((usd.sign(), nok.sign()), ("$".to_owned(), "NOK".to_owned()));
    }

    #[test]
    fn every_widget_of_a_dashboard_is_one_there_is() {
        for board in [BoardId::Overview, BoardId::Revenue] {
            assert!(board.layout().iter().all(|item| Offer::of(&item.id).is_some()));
        }
    }
}
