//! Columns (sokkel-ui `Columns`): sections side by side, with the same width and the same height.

use gpui::{AnyElement, App, Div, ElementId, Entity, Pixels, Window, div, prelude::*, px};

use crate::{innermost, own_width, tokens, within};

/// Sections side by side from a given width of the window. Below that width, they are one below the other. Columns from
/// [`Columns::fitting`] show as many side by side as there is space for in their container.
#[derive(IntoElement)]
pub struct Columns {
    count: u16,
    from: Pixels,
    fitting: Option<(ElementId, Pixels)>,
    gap: Option<Pixels>,
    fields: bool,
    start: bool,
    children: Vec<AnyElement>,
}

impl Columns {
    pub fn new(count: u16) -> Self {
        Self {
            count,
            from: px(768.0),
            fitting: None,
            gap: None,
            fields: false,
            start: false,
            children: Vec::new(),
        }
    }

    /// Up to `most` columns side by side, and fewer if one would be narrower than `least`. Use it for figures, cards
    /// and short fields, in a panel or on a page.
    pub fn fitting(id: impl Into<ElementId>, most: u16, least: impl Into<Pixels>) -> Self {
        Self {
            fitting: Some((id.into(), least.into())),
            ..Self::new(most)
        }
    }

    /// The width of the window from which the columns are side by side. The default is 768.
    pub fn from(mut self, width: impl Into<Pixels>) -> Self {
        self.from = width.into();
        self
    }

    /// The space between two columns. The default is the gap of a section.
    pub fn gap(mut self, gap: impl Into<Pixels>) -> Self {
        self.gap = Some(gap.into());
        self
    }

    /// Each column is as high as its own content, not as high as the highest one beside it.
    pub fn align_start(mut self) -> Self {
        self.start = true;
        self
    }

    /// Every child is a field. The controls of a row then align when one field has a description or a longer label and
    /// the field beside it has none.
    pub fn fields(mut self) -> Self {
        self.fields = true;
        self
    }
}

impl ParentElement for Columns {
    fn extend(&mut self, children: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(children);
    }
}

/// How many columns at least `least` wide stand in `room`, one and `most` at the outside.
fn count(room: Pixels, least: Pixels, gap: Pixels, most: u16) -> u16 {
    (((room + gap) / (least + gap)).floor().max(1.0) as u16).min(most)
}

impl RenderOnce for Columns {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let gap = self.gap.unwrap_or(t.density("section-gap"));
        let view = window.viewport_size().width;
        let (columns, ruler) = match self.fitting {
            Some((id, least)) => {
                let (room, ruler) = own_width(id, window, cx);
                let columns = count(room.unwrap_or(view), least, gap, self.count);
                (columns, Some(ruler))
            }
            None => (if view >= self.from { self.count } else { 1 }, None),
        };
        let children: Vec<AnyElement> = match self.fields {
            true => {
                let heads = window.use_keyed_state("heads", cx, |_, _| Vec::new());
                let slots = self.children.into_iter().enumerate().map(|(at, child)| {
                    let slot = FieldSlot {
                        heads: heads.clone(),
                        at,
                        columns: columns.into(),
                    };
                    within(Some(slot), child).into_any_element()
                });
                slots.collect()
            }
            false => self.children,
        };
        div()
            .relative()
            .grid()
            .grid_cols(columns)
            .w_full()
            .min_w_0()
            .gap(gap)
            .when(self.start, |columns| columns.items_start())
            .children(children)
            .children(ruler)
    }
}

/// How tall a field's label and its description were when last drawn.
type Head = [Pixels; 2];

/// Where a field stands among those lined up with it.
#[derive(Clone)]
struct FieldSlot {
    heads: Entity<Vec<Head>>,
    at: usize,
    columns: usize,
}

impl FieldSlot {
    /// The tallest label and the tallest description of its row.
    fn tallest(&self, cx: &App) -> Head {
        let row = self.at / self.columns * self.columns;
        let heads = self.heads.read(cx).iter().skip(row).take(self.columns);
        heads.fold(Head::default(), |most, head| {
            [most[0].max(head[0]), most[1].max(head[1])]
        })
    }

    fn tell(self, part: usize, height: Pixels, window: &mut Window, cx: &mut App) {
        let was = self.heads.read(cx).get(self.at).copied().unwrap_or_default()[part];
        if (was - height).abs() <= px(0.5) {
            return;
        }
        window.defer(cx, move |_, cx| {
            self.heads.update(cx, |heads, cx| {
                heads.resize(heads.len().max(self.at + 1), Head::default());
                heads[self.at][part] = height;
                cx.notify();
            })
        });
    }

    /// `words` as tall as the tallest beside it, and measured; a row none of them has takes no room.
    fn row(&self, part: usize, words: Option<Div>, level: Pixels) -> Option<AnyElement> {
        let slot = self.clone();
        let ruler = gpui::canvas(
            move |bounds, window, cx| slot.tell(part, bounds.size.height, window, cx),
            |_, _, _, _| {},
        );
        let ruler = ruler.absolute().inset_0();
        match words {
            Some(words) => Some(div().min_h(level).child(div().relative().child(words).child(ruler))),
            None if level > px(0.0) => Some(div().h(level).child(div().relative().h(px(0.0)).child(ruler))),
            None => None,
        }
        .map(IntoElement::into_any_element)
    }
}

/// A field's label and its description, each as tall as the tallest beside it, and the control,
/// where it stands in lined up [`Columns`]; as they are elsewhere.
pub(crate) fn lined_up(
    label: Option<Div>,
    description: Option<Div>,
    control: Div,
    cx: &App,
) -> (Vec<AnyElement>, AnyElement) {
    let Some(slot) = innermost::<Option<FieldSlot>>(cx).flatten() else {
        let words = [label, description].into_iter().flatten();
        return (
            words.map(IntoElement::into_any_element).collect(),
            control.into_any_element(),
        );
    };
    let [first, second] = slot.tallest(cx);
    let head = [slot.row(0, label, first), slot.row(1, description, second)];
    // a field inside the control is none of the row's
    let control = within(None::<FieldSlot>, control);
    (head.into_iter().flatten().collect(), control.into_any_element())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_is_never_narrower_than_it_may_be() {
        let of = |room: f32| count(px(room), px(160.0), px(12.0), 3);
        assert_eq!(of(504.0), 3);
        assert_eq!(of(503.0), 2);
        assert_eq!(of(331.0), 1);
        assert_eq!(of(40.0), 1);
        assert_eq!(of(4000.0), 3);
    }
}
