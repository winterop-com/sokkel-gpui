//! What the pages read: the world through the view, each figure counted once however many panels
//! draw it. Made anew when the world, the view or the currency moves.

use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use sokkel_gpui::Filter;

use crate::metrics::{
    Cohorts, CountryFigure, EVERYONE, Figures, Flows, Kpis, SIGNUP_FUNNEL, Segment, Stage, TopCustomer,
};
use crate::model::{Change, Goal, Invoice, Money, PAID, Plan, Region, Standing, Step, Team};
use crate::pages::customers::Customer;
use crate::progress::Progress;
use crate::view::{Span, View, previous_of, span_of};
use crate::world::{World, standing};

/// The last answer to a question that is asked at every drawing, kept until the question changes.
pub struct Memo<Q, A>(RefCell<Option<(Q, A)>>);

impl<Q, A> Default for Memo<Q, A> {
    fn default() -> Self {
        Self(RefCell::new(None))
    }
}

impl<Q: PartialEq, A: Clone> Memo<Q, A> {
    pub fn read(&self, question: Q, answer: impl FnOnce(&Q) -> A) -> A {
        if let Some((asked, known)) = &*self.0.borrow()
            && *asked == question
        {
            return known.clone();
        }
        let known = answer(&question);
        *self.0.borrow_mut() = Some((question, known.clone()));
        known
    }
}

/// Refunds: how many, and how much.
type Refunds = (i64, i64);
/// A figure for each step of the span, none for one that has not come.
type Series = Vec<Option<i64>>;
type ByRegion = BTreeMap<Region, i64>;

/// What a listing asks of its rows: its filters and the words looked for.
type Asked = (Vec<Filter>, String);

pub struct Reads {
    pub world: Rc<World>,
    pub view: View,
    pub money: Money,
    pub span: Span,
    pub previous: Span,
    everyone: OnceCell<(i64, i64)>,
    kpis: OnceCell<Kpis>,
    kpis_before: OnceCell<Kpis>,
    funnel: OnceCell<Vec<Stage>>,
    funnel_before: OnceCell<Vec<Stage>>,
    countries: OnceCell<Vec<CountryFigure>>,
    top: OnceCell<Rc<Vec<TopCustomer>>>,
    cohorts: OnceCell<Cohorts>,
    refunds: OnceCell<(Refunds, Option<Refunds>)>,
    revenue: OnceCell<(Series, Series, Option<Series>)>,
    plans: OnceCell<[i64; 2]>,
    movements: OnceCell<(i64, Flows)>,
    regions: OnceCell<(ByRegion, Option<ByRegion>)>,
    customers: OnceCell<Rc<Vec<Customer>>>,
    invoices: OnceCell<Rc<Vec<Invoice>>>,
    pub customers_shown: Memo<Asked, Rc<Vec<Customer>>>,
    pub invoices_shown: Memo<Asked, Rc<Vec<Invoice>>>,
    billed_to: Memo<usize, Rc<Vec<Invoice>>>,
    /// The funnel being built, now and in the period before.
    pub draft: Memo<(Vec<Step>, i64), Rc<[Vec<Stage>; 2]>>,
    pub goals: Memo<Vec<Goal>, Rc<Vec<Progress>>>,
}

impl Reads {
    pub fn new(world: Rc<World>, view: View, money: Money) -> Self {
        let span = span_of(view.range, world.now, &world.zone);
        let previous = previous_of(&span, &world.zone);
        Self {
            world,
            view,
            money,
            span,
            previous,
            everyone: OnceCell::new(),
            kpis: OnceCell::new(),
            kpis_before: OnceCell::new(),
            funnel: OnceCell::new(),
            funnel_before: OnceCell::new(),
            countries: OnceCell::new(),
            top: OnceCell::new(),
            cohorts: OnceCell::new(),
            refunds: OnceCell::new(),
            revenue: OnceCell::new(),
            plans: OnceCell::new(),
            movements: OnceCell::new(),
            regions: OnceCell::new(),
            customers: OnceCell::new(),
            invoices: OnceCell::new(),
            customers_shown: Memo::default(),
            invoices_shown: Memo::default(),
            billed_to: Memo::default(),
            draft: Memo::default(),
            goals: Memo::default(),
        }
    }

    /// Whether these are what the pages would read now.
    pub fn stand(&self, world: &Rc<World>, view: View, money: Money) -> bool {
        Rc::ptr_eq(&self.world, world) && self.view == view && self.money == money
    }

    pub fn figures(&self) -> Figures<'_> {
        Figures::new(&self.world)
    }

    /// How many teams pay now and what they pay each month, whatever the segment.
    pub fn everyone(&self) -> (i64, i64) {
        *self.everyone.get_or_init(|| {
            let now = self.figures().levels(EVERYONE, &[self.world.now]);
            (now.paying[0], now.mrr[0])
        })
    }

    pub fn kpis(&self) -> &Kpis {
        self.kpis
            .get_or_init(|| self.figures().kpis(self.view.segment, &self.span))
    }

    /// The key figures of the period before, while the view compares with it.
    pub fn kpis_before(&self) -> Option<&Kpis> {
        self.view.compare.then(|| {
            self.kpis_before
                .get_or_init(|| self.figures().kpis(self.view.segment, &self.previous))
        })
    }

    fn signup_funnel(&self, span: &Span) -> Vec<Stage> {
        self.figures()
            .funnel(self.view.segment, span.from, span.to, &SIGNUP_FUNNEL, 90)
    }

    pub fn funnel(&self) -> &[Stage] {
        self.funnel.get_or_init(|| self.signup_funnel(&self.span))
    }

    pub fn funnel_before(&self) -> Option<&[Stage]> {
        self.view
            .compare
            .then(|| &**self.funnel_before.get_or_init(|| self.signup_funnel(&self.previous)))
    }

    pub fn countries(&self) -> &[CountryFigure] {
        self.countries
            .get_or_init(|| self.figures().countries(self.view.segment, &self.span, &self.previous))
    }

    pub fn top(&self) -> Rc<Vec<TopCustomer>> {
        self.top
            .get_or_init(|| Rc::new(self.figures().top_customers(self.view.segment, &self.span, 8)))
            .clone()
    }

    pub fn cohorts(&self) -> &Cohorts {
        self.cohorts
            .get_or_init(|| self.figures().cohorts(self.view.segment, self.span.last))
    }

    /// What was paid back, in the range and in the period before.
    pub fn refunds(&self) -> (Refunds, Option<Refunds>) {
        *self.refunds.get_or_init(|| {
            let of = |span: &Span| self.figures().refunds(self.view.segment, span.from, span.to);
            (of(&self.span), self.view.compare.then(|| of(&self.previous)))
        })
    }

    /// Revenue at each step of the range: Team's, Business's, and all of it in the period before.
    pub fn revenue(&self) -> (&Series, &Series, Option<&Series>) {
        let (team, business, before) = self.revenue.get_or_init(|| {
            let (figures, segment) = (self.figures(), self.view.segment);
            let (team, business) = figures.revenue_by_plan(segment, &self.span);
            let before = self
                .view
                .compare
                .then(|| figures.revenue_series(segment, &self.previous));
            (team, business, before)
        });
        (team, business, before.as_ref())
    }

    /// What each paid plan brought in over the range.
    pub fn revenue_of_plans(&self) -> &[i64; 2] {
        self.plans.get_or_init(|| {
            PAID.map(|plan| {
                let segment = Segment {
                    plan: Some(plan),
                    ..self.view.segment
                };
                self.figures().revenue(segment, self.span.from, self.span.to)
            })
        })
    }

    /// MRR at the range's start, and what moved it since.
    pub fn movements(&self) -> (i64, Flows) {
        *self.movements.get_or_init(|| {
            let (figures, segment) = (self.figures(), self.view.segment);
            let start = figures.levels(segment, &[self.span.from]).mrr[0];
            (start, figures.flows(segment, self.span.from, self.span.to))
        })
    }

    pub fn regions(&self) -> (&ByRegion, Option<&ByRegion>) {
        let (now, before) = self.regions.get_or_init(|| {
            let of = |span: &Span| self.figures().revenue_by_region(self.view.segment, span.from, span.to);
            (of(&self.span), self.view.compare.then(|| of(&self.previous)))
        });
        (now, before.as_ref())
    }

    /// The segment's teams, each with where it stands and what it paid in the range.
    pub fn customers(&self) -> Rc<Vec<Customer>> {
        let read = || {
            Rc::new(crate::pages::customers::read(
                &self.world,
                self.view.segment,
                &self.span,
            ))
        };
        self.customers.get_or_init(read).clone()
    }

    /// The segment's invoices in the range, the newest first.
    pub fn invoices(&self) -> Rc<Vec<Invoice>> {
        let read = || {
            let (segment, span) = (self.view.segment, &self.span);
            let within = |invoice: &&Invoice| {
                (span.from..span.to).contains(&invoice.at)
                    && segment.region.is_none_or(|region| invoice.region == region)
                    && segment.plan.is_none_or(|plan| invoice.plan == plan)
            };
            Rc::new(self.world.invoices.iter().rev().filter(within).cloned().collect())
        };
        self.invoices.get_or_init(read).clone()
    }

    /// Everything a team was billed, by its place among the teams, the newest first.
    pub fn invoices_of(&self, team: usize) -> Rc<Vec<Invoice>> {
        self.billed_to.read(team, |team| {
            let own = self.world.invoices_of.get(team).into_iter().flatten().rev();
            Rc::new(own.map(|at| self.world.invoices[*at].clone()).collect())
        })
    }

    /// The latest changes of the segment with their teams, the newest first.
    pub fn feed(&self, count: usize) -> Vec<(&Change, Option<&Team>)> {
        let segment = self.view.segment;
        let rows = self.world.latest.iter();
        rows.map(|change| (change, self.world.team(&change.team)))
            .filter(|(change, team)| {
                let there = |region| team.is_some_and(|team| team.region == region);
                segment.region.is_none_or(there) && segment.plan.is_none_or(|plan| change.plan == plan)
            })
            .take(count)
            .collect()
    }

    pub fn standing(&self, team: &Team) -> Standing {
        standing(team, self.world.now, &self.world.zone)
    }

    /// The team an invoice bills.
    pub fn billed(&self, invoice: &Invoice) -> &Team {
        &self.world.teams[invoice.team]
    }

    /// Whether the segment is teams that pay nothing, which leaves a panel of money empty.
    pub fn free(&self) -> bool {
        self.view.segment.plan == Some(Plan::Free)
    }
}
