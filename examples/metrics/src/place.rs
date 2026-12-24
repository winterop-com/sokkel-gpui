//! The part of an address after its `?`: a dashboard's range, refresh and variables, which a link
//! keeps, and the panel in view.

use sokkel_gpui::Zone;

use crate::query::{Preset, Range, bounds};
use crate::source::{ALL, Variables};

/// What a dashboard is looking at, `None` where the person's preferences say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub range: Option<Range>,
    /// Seconds between refreshes; 0 is off.
    pub refresh: Option<u32>,
    pub vars: Variables,
}

/// What an address says after its path.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    /// `None` where it says nothing of it, as in a link to a panel: the view stays.
    pub view: Option<View>,
    /// The panel open in its window.
    pub viewing: Option<String>,
    /// The panel to scroll to.
    pub focus: Option<String>,
}

/// An address as its path and what follows; a range's ends are read on `zone`'s clock.
pub fn read(address: &str, zone: &Zone) -> (String, Option<Query>) {
    let Some((path, asked)) = address.split_once('?') else {
        return (address.to_owned(), None);
    };
    let mut query = Query::default();
    let mut view = View::default();
    let mut says = false;
    let (mut from, mut to) = (0.0, 0.0);
    for (key, value) in asked.split('&').filter_map(|pair| pair.split_once('=')) {
        match key {
            "view" => query.viewing = Some(value.into()),
            "focus" => query.focus = Some(value.into()),
            "range" => view.range = Some(Range::Last(Preset::of_id(value).unwrap_or_default())),
            "from" => from = value.parse().unwrap_or(0.0) / 1000.0,
            "to" => to = value.parse().unwrap_or(0.0) / 1000.0,
            "refresh" => view.refresh = value.parse().ok(),
            "service" => view.vars.service = value.into(),
            "host" => view.vars.host = value.into(),
            "project" => view.vars.project = value.into(),
            _ => continue,
        }
        says |= !matches!(key, "view" | "focus");
    }
    if from > 0.0 && to > from {
        view.range = Some(Range::between(from, to, zone));
    }
    query.view = says.then_some(view);
    (path.to_owned(), Some(query))
}

/// The link to a dashboard as it is viewed. Locked, it holds the times the range covers at `at`
/// and refreshes no more.
pub fn link(board: &str, range: &Range, refresh: u32, vars: &Variables, locked_at: Option<f64>) -> String {
    let between = |from: f64, to: f64| format!("from={}&to={}", (from * 1000.0) as i64, (to * 1000.0) as i64);
    let covers = match (locked_at, range) {
        (Some(at), range) => {
            let (from, to) = bounds(range, at);
            between(from, to)
        }
        (None, Range::Last(preset)) => format!("range={}", preset.id()),
        (None, Range::Between { from, to }) => between(*from, *to),
    };
    let refresh = if locked_at.is_some() { 0 } else { refresh };
    let vars = [
        ("service", &vars.service),
        ("host", &vars.host),
        ("project", &vars.project),
    ];
    let vars = vars.into_iter().filter(|(_, value)| *value != ALL);
    let vars: String = vars.map(|(key, value)| format!("&{key}={value}")).collect();
    format!("https://metrics.tidevann.example.org/#/d/{board}?{covers}&refresh={refresh}{vars}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: f64 = 1_794_992_400.0;

    /// What a link opens.
    fn opened(link: &str) -> Option<Query> {
        let (_, address) = link.split_once("#/")?;
        read(address, &Zone::utc()).1
    }

    #[test]
    fn a_link_opens_what_it_was_made_of() {
        let vars = Variables {
            service: "api".into(),
            ..Variables::default()
        };
        let made = link("services", &Range::Last(Preset::Hour), 10, &vars, None);
        assert_eq!(
            made,
            "https://metrics.tidevann.example.org/#/d/services?range=1h&refresh=10&service=api"
        );
        let view = View {
            range: Some(Range::Last(Preset::Hour)),
            refresh: Some(10),
            vars: vars.clone(),
        };
        assert_eq!(opened(&made).and_then(|query| query.view), Some(view));

        let locked = link("services", &Range::Last(Preset::Hour), 10, &vars, Some(AT));
        let view = opened(&locked).and_then(|query| query.view).expect("a view");
        let from = AT - 3600.0;
        assert_eq!(
            (view.range, view.refresh),
            (Some(Range::Between { from, to: AT }), Some(0))
        );
    }

    #[test]
    fn an_address_without_a_query_says_nothing_of_the_view() {
        let zone = Zone::utc();
        assert_eq!(read("d/jobs", &zone), ("d/jobs".into(), None));
        let (path, query) = read("d/jobs?range=never&view=jobs-7", &zone);
        let query = query.expect("a query");
        assert_eq!(path, "d/jobs");
        assert_eq!(
            query.view.and_then(|view| view.range),
            Some(Range::Last(Preset::QuarterHour))
        );
        assert_eq!(query.viewing.as_deref(), Some("jobs-7"));
        let to_panel = read("d/jobs?focus=jobs-1", &zone).1.expect("a query");
        assert_eq!((to_panel.view, to_panel.focus.as_deref()), (None, Some("jobs-1")));
    }
}
