//! The app's state: what the fake server keeps, the world built from it in the background, the view
//! the pages read it through, and the live stream that adds to it.

use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{App, AsyncApp, Context, Entity, Task, WeakEntity, Window};
use serde::{Deserialize, Serialize};
use sokkel_gpui::files::save_file;
use sokkel_gpui::{InputState, Toast, ToastKind, now, set_statuses, zone};
use sokkel_gpui_charts::{DashboardEdit, DashboardItem};
use tidevann_shared::backend::Collection;
use tidevann_shared::{Demo, Frame};

use crate::collections;
use crate::dialogs::Asked;
use crate::metrics::{EVERYONE, Segment};
use crate::model::{
    BoardLayout, ChangeKind, Funnel, Goal, Invoice, InvoiceChange, InvoiceStatus, InvoiceView, ListSetup, Money, Pace,
    Person, Prefs, Report, Team,
};
use crate::pages::customers::Listing;
use crate::pages::funnels::FunnelDraft;
use crate::pages::reports::ReportDraft;
use crate::parts::statuses;
use crate::reads::Reads;
use crate::seed::{Random, hash};
use crate::stream::{LIVE_LIMIT, Stream, StreamEvent, StreamState, wait_of};
use crate::view::{Range, View};
use crate::world::{self, Base, World, build};

pub type Hand = tidevann_shared::Hand<Analytics>;

/// Who is signed in.
pub const ME: Person = Person::Ada;

/// What is kept for the next start; no rows of a kind while they are as the demo started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    prefs: Prefs,
    changes: world::Kept,
    layouts: Option<Vec<BoardLayout>>,
    invoice_views: Option<Vec<InvoiceView>>,
    funnels: Option<Vec<Funnel>>,
    reports: Option<Vec<Report>>,
    goals: Option<Vec<Goal>>,
}

/// How the invoices stand: the view they came from, how they are set up, and what is looked for.
pub struct Invoices {
    pub search: Entity<InputState>,
    pub view: String,
    pub setup: ListSetup,
}

pub struct Analytics {
    pub frame: Frame,
    pub prefs: Prefs,
    /// What happened after the history: the stream's changes and the person's.
    pub changes: world::Kept,
    pub layouts: Collection<BoardLayout>,
    pub invoice_views: Collection<InvoiceView>,
    pub funnels: Collection<Funnel>,
    pub reports: Collection<Report>,
    pub goals: Collection<Goal>,

    base: Option<Arc<Base>>,
    world: Option<Rc<World>>,
    building: Option<Task<()>>,
    reads: Option<Rc<Reads>>,

    /// The view of the pages; the person's opening range and comparison where none was chosen.
    pub range: Option<Range>,
    pub compare: Option<bool>,
    pub segment: Segment,

    pub stream: Stream,
    pub streaming: StreamState,
    sending: Option<Task<()>>,

    /// The feed's changes read one by one since it was last marked read.
    pub feed_read: Vec<String>,
    /// The dashboard being arranged, while one is.
    pub edit: DashboardEdit<DashboardItem>,
    pub invoices: Invoices,
    pub customers: Listing,
    pub funnel: Option<FunnelDraft>,
    pub report: Option<ReportDraft>,
    pub asked: Option<Asked>,
    /// Where the person was going when the report's unsaved changes held them.
    pub leaving: Option<String>,
}

impl Demo for Analytics {
    const NAME: &'static str = "analytics";
    const THEMES: &'static [&'static str] = &["tidevann", "paper", "contrast", "ocean"];
    type Kept = Kept;

    fn init(cx: &mut App) {
        set_statuses(cx, statuses());
    }

    fn start(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (now, zone) = (now(cx), zone(cx));
        let prefs = Prefs {
            feed_seen: now,
            ..Prefs::default()
        };
        let mut app = Self {
            frame: Frame::new("general", window, cx),
            stream: Stream::new(now, prefs.pace),
            prefs,
            changes: world::Kept::default(),
            layouts: Collection::new("layout", collections::layouts()),
            invoice_views: Collection::new("view", collections::invoice_views()),
            funnels: Collection::new("funnel", collections::funnels(now)),
            reports: Collection::new("report", collections::reports(now)),
            goals: Collection::new("goal", collections::goals(now, &zone)),
            base: None,
            world: None,
            building: None,
            reads: None,
            range: None,
            compare: None,
            segment: EVERYONE,
            streaming: StreamState::Live,
            sending: None,
            feed_read: Vec::new(),
            edit: DashboardEdit::default(),
            invoices: Invoices {
                search: Frame::input(window, cx),
                view: "all".to_owned(),
                setup: ListSetup::default(),
            },
            customers: Listing::new(Frame::input(window, cx)),
            funnel: None,
            report: None,
            asked: None,
            leaving: None,
        };
        app.rebuild(cx);
        app
    }

    fn frame(&self) -> &Frame {
        &self.frame
    }

    fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    fn kept(&self) -> Kept {
        Kept {
            prefs: self.prefs.clone(),
            changes: self.changes.clone(),
            layouts: self.layouts.kept(),
            invoice_views: self.invoice_views.kept(),
            funnels: self.funnels.kept(),
            reports: self.reports.kept(),
            goals: self.goals.kept(),
        }
    }

    fn restore(&mut self, kept: Kept, _: &mut Window, cx: &mut Context<Self>) {
        self.prefs = kept.prefs;
        self.changes = kept.changes;
        self.layouts.restore(kept.layouts);
        self.invoice_views.restore(kept.invoice_views);
        self.funnels.restore(kept.funnels);
        self.reports.restore(kept.reports);
        self.goals.restore(kept.goals);
        self.rebuild(cx);
    }

    /// Sends the stream's next event on its moment, while anyone can see it.
    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was = self.streaming;
        self.streaming = match &self.world {
            _ if wait_of(self.prefs.pace).is_none() => StreamState::Off,
            _ if !window.is_visible() => StreamState::Hidden,
            Some(world) if world.live_count >= LIVE_LIMIT => StreamState::Full,
            _ => StreamState::Live,
        };
        if self.streaming != was {
            cx.notify();
        }
        let now = now(cx);
        if self.streaming != StreamState::Live {
            // what was due in the meantime is not made up for
            self.stream.next = self.stream.next.max(now);
            return;
        }
        if self.sending.is_none() && self.stream.next < now + 1000 {
            let wait = Duration::from_millis((self.stream.next - now).max(0) as u64);
            self.sending = Some(cx.spawn_in(window, async move |app, cx| {
                cx.background_executor().timer(wait).await;
                app.update_in(cx, |app, window, cx| {
                    app.sending = None;
                    app.send(window, cx);
                })
                .ok();
            }));
        }
    }

    /// Settings open over the page and leave its address alone. A report with changes that are not
    /// saved is left only once the person says so.
    fn go(&mut self, path: &str) {
        let first = path.split('/').find(|part| !part.is_empty()).unwrap_or_default();
        let unsaved = self.report.as_ref().is_some_and(|draft| draft.unsaved);
        if first != "settings" && unsaved && self.frame.page() == "reports" {
            self.leaving = Some(path.to_owned());
        } else {
            self.leave(path);
        }
    }

    fn reset_section(&mut self, section: &str, _: &mut Context<Self>) {
        let (fresh, prefs) = (Prefs::default(), &mut self.prefs);
        match section {
            "general" => {
                prefs.workspace = fresh.workspace;
                (prefs.currency, prefs.range, prefs.compare) = (fresh.currency, fresh.range, fresh.compare);
            }
            "live" => self.set_pace(fresh.pace),
            "notifications" => (prefs.big_order, prefs.notify_churn) = (fresh.big_order, fresh.notify_churn),
            _ => {}
        }
    }
}

impl Analytics {
    /// Goes to an address whatever is not saved.
    pub fn leave(&mut self, path: &str) {
        let was = self.frame.path.clone();
        self.frame.go(path);
        if self.frame.path == was {
            return;
        }
        (self.edit, self.asked) = (DashboardEdit::default(), None);
        if self.frame.page() != "funnels" {
            self.funnel = None;
        }
        self.report = None;
    }

    /// The world as it stands, read through the view; none before the server has answered.
    pub fn reads(&mut self) -> Option<Rc<Reads>> {
        let world = self.world.as_ref()?;
        let view = View {
            range: self.range.unwrap_or_else(|| Range::preset(&self.prefs.range)),
            compare: self.compare.unwrap_or(self.prefs.compare),
            segment: self.segment,
        };
        let money = Money(self.prefs.currency);
        if !self.reads.as_ref().is_some_and(|reads| reads.stand(world, view, money)) {
            self.reads = Some(Rc::new(Reads::new(world.clone(), view, money)));
        }
        self.reads.clone()
    }

    pub fn world(&self) -> Option<&Rc<World>> {
        self.world.as_ref()
    }

    /// Builds the world again from what the server keeps, away from the window. The history is made
    /// the first time.
    pub fn rebuild(&mut self, cx: &mut Context<Self>) {
        let (at, zone) = (now(cx), zone(cx));
        let (base, changes) = (self.base.clone(), self.changes.clone());
        self.building = Some(cx.spawn(async move |app: WeakEntity<Self>, cx: &mut AsyncApp| {
            let build = async move {
                let base = base.unwrap_or_else(|| Arc::new(Base::new(at, zone)));
                let world = build(&base, &changes, at);
                (base, world)
            };
            let (base, world) = cx.background_executor().spawn(build).await;
            app.update(cx, |app, cx| {
                (app.base, app.world, app.building) = (Some(base), Some(Rc::new(world)), None);
                cx.notify();
            })
            .ok();
        }));
    }

    pub fn toggle_stream(&mut self) {
        let pace = self.prefs.pace;
        if pace == Pace::Off {
            self.set_pace(self.prefs.resume.unwrap_or(Pace::Fast));
        } else {
            self.prefs.resume = Some(pace);
            self.set_pace(Pace::Off);
        }
    }

    /// Sends the event that is due, and says so in the corner where the person asked to be told.
    pub fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // an event is made from the world the one before it left
        let (Some(world), None) = (self.world.clone(), &self.building) else {
            return;
        };
        if self.prefs.pace == Pace::Off {
            return;
        }
        let event = self.stream.tick(&world, &mut self.changes, self.prefs.pace, now(cx));
        if let Some(event) = event {
            self.rebuild(cx);
            if let Some(note) = self.note(&event, cx) {
                note.show(window, cx);
            }
        }
    }

    /// The note a person asked for on an order as big as this one, or on a team that leaves.
    fn note(&self, event: &StreamEvent, cx: &Context<Self>) -> Option<Toast> {
        let (prefs, money) = (&self.prefs, Money(self.prefs.currency));
        let (change, team) = (&event.change, &event.team);
        let plan = change.plan.name();
        let note = if change.kind == ChangeKind::Churn {
            let note = Toast::new(format!("{team} left {plan}")).kind(ToastKind::Warning);
            let note = match event.paid_before {
                Some((plan, seats)) => {
                    let paid = money.whole((plan.price() * seats) as f64);
                    note.description(format!("It paid {paid} a month."))
                }
                None => note,
            };
            prefs.notify_churn.then_some(note)
        } else {
            let billed = money.whole(event.billed as f64);
            let what = match change.kind {
                ChangeKind::Upgrade => format!("Moved to {plan} with {} seats", change.seats),
                _ => "Bought more seats".to_owned(),
            };
            let note = Toast::new(format!("{team}: {billed} billed"))
                .kind(ToastKind::Success)
                .description(what);
            (prefs.big_order > 0 && event.billed >= prefs.big_order).then_some(note)
        };
        let open = Hand::new(cx).go(format!("customers/{}", change.team));
        note.map(|note| note.action("Open", move |_, window, cx| open(window, cx)))
    }

    /// Puts an invoice where the person says it stands.
    pub fn set_invoice(&mut self, invoice: &Invoice, status: InvoiceStatus, cx: &mut Context<Self>) {
        let change = InvoiceChange {
            id: invoice.key.clone(),
            status,
            by: ME,
            at: now(cx),
        };
        self.changes.invoice_changes.retain(|one| one.id != change.id);
        self.changes.invoice_changes.push(change);
        self.rebuild(cx);
    }

    /// Charges a failed or an open invoice again: about one card in five is declined once more.
    pub fn charge_again(&mut self, invoice: &Invoice, cx: &mut Context<Self>) -> InvoiceStatus {
        let through = Random::new(hash(&[now(cx), 5])).draw() < 0.8;
        let status = if through {
            InvoiceStatus::Paid
        } else {
            InvoiceStatus::Failed
        };
        self.set_invoice(invoice, status, cx);
        status
    }

    pub fn team(&self, id: &str) -> Option<&Team> {
        self.world.as_ref()?.team(id)
    }

    /// Saves a file where the person says, and tells them once it is there.
    pub fn save(&self, name: String, bytes: Vec<u8>, what: String, window: &mut Window, cx: &mut Context<Self>) {
        let saved = save_file(&name, bytes, cx);
        cx.spawn_in(window, async move |_, cx| {
            let note = match saved.await {
                Ok(Some(path)) => {
                    let name = path.file_name().unwrap_or(Path::new("").as_os_str()).to_string_lossy();
                    Toast::new("CSV saved").description(format!("{name}, {what}"))
                }
                Ok(None) => return,
                Err(why) => Toast::new("The CSV was not saved")
                    .kind(ToastKind::Error)
                    .description(why.to_string()),
            };
            cx.update(|window, cx| note.show(window, cx)).ok();
        })
        .detach();
    }
}
