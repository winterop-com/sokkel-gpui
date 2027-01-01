//! A dock layout as plain data, and the changes that a user makes to it, after sokkel-ui's
//! `DockLayout.shared.ts` (`dockLayout`, `dockLayoutReduce`, `dockPlace`).

use serde::{Deserialize, Serialize};

/// The side of the workspace for a pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DockSide {
    Left,
    Right,
    Bottom,
}

/// The sides of a dock layout, in the order of its pane menu.
pub const DOCK_SIDES: [DockSide; 3] = [DockSide::Left, DockSide::Right, DockSide::Bottom];

/// The default size of a pane in pixels. A pane goes back to this size on a reset.
pub fn dock_pane_size(side: DockSide) -> f32 {
    match side {
        DockSide::Left => 280.0,
        DockSide::Right => 300.0,
        DockSide::Bottom => 200.0,
    }
}

/// The minimum size of a pane during a drag, in pixels. It is the width of a side pane, or the
/// height of the bottom pane.
pub fn dock_pane_min(side: DockSide) -> f32 {
    match side {
        DockSide::Left | DockSide::Right => 160.0,
        DockSide::Bottom => 80.0,
    }
}

/// One pane of a layout: its panels in order, the current panel, its size and whether it is folded.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DockPane {
    /// The ids of the panels, in the order of their tabs.
    pub panels: Vec<String>,
    /// The current panel. It is `None` while the pane is empty.
    pub active: Option<String>,
    /// The width of a side pane, or the height of the bottom pane, in pixels.
    pub size: f32,
    /// Whether the pane is folded to a strip at its edge.
    pub folded: bool,
}

/// A layout as plain data that an app can store. It has the three panes, the maximized pane, and
/// the closed panels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DockLayoutValue {
    pub left: DockPane,
    pub right: DockPane,
    pub bottom: DockPane,
    /// The pane that has the full workspace.
    pub maximized: Option<DockSide>,
    /// The closed panels. The add button opens them again.
    pub closed: Vec<String>,
}

impl DockLayoutValue {
    pub fn pane(&self, side: DockSide) -> &DockPane {
        match side {
            DockSide::Left => &self.left,
            DockSide::Right => &self.right,
            DockSide::Bottom => &self.bottom,
        }
    }

    pub fn pane_mut(&mut self, side: DockSide) -> &mut DockPane {
        match side {
            DockSide::Left => &mut self.left,
            DockSide::Right => &mut self.right,
            DockSide::Bottom => &mut self.bottom,
        }
    }

    /// The place of a panel: the side of its pane, and its index there. It is `None` while the
    /// panel is closed.
    pub fn place(&self, panel: &str) -> Option<(DockSide, usize)> {
        DOCK_SIDES.into_iter().find_map(|side| {
            self.pane(side)
                .panels
                .iter()
                .position(|id| id == panel)
                .map(|at| (side, at))
        })
    }

    /// The layout after one change by the user, as `dockLayoutReduce`. When the action changes
    /// nothing, the result is the same layout.
    #[must_use]
    pub fn reduce(&self, action: &DockAction) -> DockLayoutValue {
        dock_layout_reduce(self, action)
    }

    /// Whether the pane at a side shows its panels, for a button that the app draws in another
    /// place. While another pane is maximized, the side counts as closed. The result is `None` for a
    /// side without panels, which has no button.
    pub fn is_open(&self, side: DockSide) -> Option<bool> {
        let pane = self.pane(side);
        let shown = self.maximized.is_none_or(|maximized| maximized == side);
        (!pane.panels.is_empty()).then_some(!pane.folded && shown)
    }

    /// The layout with the pane at a side open or folded. To open it, a maximized pane on another
    /// side is restored.
    #[must_use]
    pub fn with_open(&self, side: DockSide, open: bool) -> DockLayoutValue {
        let covered = open && self.maximized.is_some_and(|maximized| maximized != side);
        let room = if covered {
            self.reduce(&DockAction::Maximize { side: None })
        } else {
            self.clone()
        };
        room.reduce(&DockAction::Fold { side, folded: !open })
    }
}

/// One pane from an app. A field that is left out has its default.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DockPaneInput {
    pub panels: Vec<String>,
    pub active: Option<String>,
    pub size: Option<f32>,
    pub folded: bool,
}

impl DockPaneInput {
    /// A pane with these panels, which shows the first.
    pub fn with(panels: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            panels: panels.into_iter().map(Into::into).collect(),
            ..Default::default()
        }
    }

    pub fn active(mut self, panel: impl Into<String>) -> Self {
        self.active = Some(panel.into());
        self
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }

    pub fn folded(mut self, folded: bool) -> Self {
        self.folded = folded;
        self
    }
}

/// A layout from an app. A pane or a field that is left out has its default.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DockLayoutInput {
    pub left: Option<DockPaneInput>,
    pub right: Option<DockPaneInput>,
    pub bottom: Option<DockPaneInput>,
    pub maximized: Option<DockSide>,
    pub closed: Vec<String>,
}

impl DockLayoutInput {
    fn pane(&self, side: DockSide) -> Option<&DockPaneInput> {
        match side {
            DockSide::Left => self.left.as_ref(),
            DockSide::Right => self.right.as_ref(),
            DockSide::Bottom => self.bottom.as_ref(),
        }
    }
}

impl From<&DockLayoutValue> for DockLayoutInput {
    fn from(value: &DockLayoutValue) -> Self {
        let pane = |pane: &DockPane| DockPaneInput {
            panels: pane.panels.clone(),
            active: pane.active.clone(),
            size: Some(pane.size),
            folded: pane.folded,
        };
        Self {
            left: Some(pane(&value.left)),
            right: Some(pane(&value.right)),
            bottom: Some(pane(&value.bottom)),
            maximized: value.maximized,
            closed: value.closed.clone(),
        }
    }
}

impl From<DockLayoutValue> for DockLayoutInput {
    fn from(value: DockLayoutValue) -> Self {
        Self::from(&value)
    }
}

/// One change by the user to a layout, for [`dock_layout_reduce`].
#[derive(Clone, Debug, PartialEq)]
pub enum DockAction {
    /// Shows a panel in its pane, and opens the pane if it is folded.
    Show { panel: String },
    /// Moves a panel, from a pane or from the closed panels, into a pane. The place counts the
    /// panels that the pane shows now, and the default is the end. The pane opens and shows the
    /// panel. A move out of a maximized pane restores that pane.
    Move {
        panel: String,
        to: DockSide,
        at: Option<usize>,
    },
    /// Opens a closed panel again in a pane, as `Move` does.
    Reopen {
        panel: String,
        to: DockSide,
        at: Option<usize>,
    },
    /// Folds a pane to its strip, or opens it with `folded: false`. If the maximized pane is
    /// folded, it is also restored.
    Fold { side: DockSide, folded: bool },
    /// Opens a folded pane, and shows a panel if one is given.
    Open { side: DockSide, panel: Option<String> },
    /// Gives a pane the full workspace. With `None`, it restores the panes. An empty pane is never
    /// maximized.
    Maximize { side: Option<DockSide> },
    /// Closes a panel. It stays among the closed panels, so that `Reopen` can open it again.
    Close { panel: String },
    /// Sets the size of a pane in pixels. The minimum size of the pane is the limit.
    Resize { side: DockSide, size: f32 },
}

/// Makes a full layout for the panels of the app, as `dockLayout`. Every pane has its panels, the
/// current one, a size, and whether it is folded. The function removes unknown panels, and puts
/// each panel in only one place. A panel without a place goes to the end of the left pane.
pub fn dock_layout(given: Option<&DockLayoutInput>, ids: &[&str]) -> DockLayoutValue {
    let mut placed: Vec<String> = Vec::new();
    let mut keep = |list: &[String]| -> Vec<String> {
        let mut kept = Vec::new();
        for id in list {
            if ids.contains(&id.as_str()) && !placed.contains(id) {
                placed.push(id.clone());
                kept.push(id.clone());
            }
        }
        kept
    };
    let empty: Vec<String> = Vec::new();
    let mut panes: Vec<Vec<String>> = DOCK_SIDES
        .into_iter()
        .map(|side| keep(given.and_then(|g| g.pane(side)).map_or(&empty, |p| &p.panels)))
        .collect();
    let closed = keep(given.map_or(&empty, |g| &g.closed));
    let rest: Vec<String> = ids
        .iter()
        .filter(|id| !placed.iter().any(|p| p == *id))
        .map(|id| (*id).to_owned())
        .collect();
    panes[0].extend(rest);
    let pane = |index: usize, side: DockSide| {
        let own = given.and_then(|g| g.pane(side));
        let panels = panes[index].clone();
        let active = own
            .and_then(|p| p.active.clone())
            .filter(|a| panels.contains(a))
            .or_else(|| panels.first().cloned());
        let size = own
            .and_then(|p| p.size)
            .filter(|s| s.is_finite())
            .map_or(dock_pane_size(side), |s| s.round().max(dock_pane_min(side)));
        DockPane {
            panels,
            active,
            size,
            folded: own.is_some_and(|p| p.folded),
        }
    };
    let left = pane(0, DockSide::Left);
    let right = pane(1, DockSide::Right);
    let bottom = pane(2, DockSide::Bottom);
    let mut value = DockLayoutValue {
        left,
        right,
        bottom,
        maximized: None,
        closed,
    };
    value.maximized = given
        .and_then(|g| g.maximized)
        .filter(|side| !value.pane(*side).panels.is_empty());
    value
}

/// A pane with one panel taken out, the panel before it shown in its place when it was the shown one.
fn without(pane: &DockPane, panel: &str) -> DockPane {
    let Some(at) = pane.panels.iter().position(|id| id == panel) else {
        return pane.clone();
    };
    let panels: Vec<String> = pane.panels.iter().filter(|id| *id != panel).cloned().collect();
    let active = if pane.active.as_deref() == Some(panel) {
        panels.get(at.saturating_sub(1)).cloned()
    } else {
        pane.active.clone()
    };
    DockPane {
        panels,
        active,
        ..pane.clone()
    }
}

/// The layout with a panel taken out of its pane or the closed ones; maximizing ends when the
/// maximized pane is left empty.
fn take(layout: &DockLayoutValue, panel: &str) -> DockLayoutValue {
    let mut next = layout.clone();
    next.closed.retain(|id| id != panel);
    for side in DOCK_SIDES {
        *next.pane_mut(side) = without(layout.pane(side), panel);
    }
    if let Some(side) = next.maximized
        && next.pane(side).panels.is_empty()
    {
        next.maximized = None;
    }
    next
}

/// The layout after one change by the user, as `dockLayoutReduce`. It is a pure function, and the
/// app can also call it. When the action changes nothing, the result is the same layout.
pub fn dock_layout_reduce(layout: &DockLayoutValue, action: &DockAction) -> DockLayoutValue {
    match action {
        DockAction::Show { panel } => {
            let Some((side, _)) = layout.place(panel) else {
                return layout.clone();
            };
            let mut next = layout.clone();
            let pane = next.pane_mut(side);
            pane.active = Some(panel.clone());
            pane.folded = false;
            next
        }
        DockAction::Move { panel, to, at } | DockAction::Reopen { panel, to, at } => {
            let from = layout.place(panel);
            if from.is_none() && !layout.closed.contains(panel) {
                return layout.clone();
            }
            let mut at = at.unwrap_or(layout.pane(*to).panels.len());
            if let Some((side, from_at)) = from
                && side == *to
            {
                if at == from_at || at == from_at + 1 {
                    return dock_layout_reduce(layout, &DockAction::Show { panel: panel.clone() });
                }
                if from_at < at {
                    at -= 1;
                }
            }
            let mut next = take(layout, panel);
            let pane = next.pane_mut(*to);
            let at = at.min(pane.panels.len());
            pane.panels.insert(at, panel.clone());
            pane.active = Some(panel.clone());
            pane.folded = false;
            if next.maximized.is_some_and(|side| side != *to) {
                next.maximized = None;
            }
            next
        }
        DockAction::Fold { side, folded } => {
            let mut next = layout.clone();
            next.pane_mut(*side).folded = *folded;
            if *folded && layout.maximized == Some(*side) {
                next.maximized = None;
            }
            next
        }
        DockAction::Open { side, panel } => {
            let mut next = layout.clone();
            let pane = next.pane_mut(*side);
            if let Some(panel) = panel.as_ref().filter(|p| pane.panels.contains(p)) {
                pane.active = Some(panel.clone());
            }
            pane.folded = false;
            next
        }
        DockAction::Maximize { side } => {
            if side.is_some_and(|side| layout.pane(side).panels.is_empty()) {
                return layout.clone();
            }
            let mut next = layout.clone();
            next.maximized = *side;
            next
        }
        DockAction::Close { panel } => {
            if layout.place(panel).is_none() {
                return layout.clone();
            }
            let mut next = take(layout, panel);
            next.closed.push(panel.clone());
            next
        }
        DockAction::Resize { side, size } => {
            let mut next = layout.clone();
            next.pane_mut(*side).size = size.round().max(dock_pane_min(*side));
            next
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDS: [&str; 4] = ["hierarchy", "tweaks", "scene", "console"];

    fn simple() -> DockLayoutValue {
        dock_layout(
            Some(&DockLayoutInput {
                left: Some(DockPaneInput::with(["hierarchy", "tweaks"])),
                right: Some(DockPaneInput::with(["scene"])),
                bottom: Some(DockPaneInput::with(["console"])),
                ..Default::default()
            }),
            &IDS,
        )
    }

    #[test]
    fn a_layout_is_made_whole() {
        let value = dock_layout(None, &IDS);
        assert_eq!(value.left.panels, IDS);
        assert_eq!(value.left.active.as_deref(), Some("hierarchy"));
        assert_eq!(value.right.size, 300.0);
        assert_eq!(value.bottom.size, 200.0);
        let given = DockLayoutInput {
            right: Some(DockPaneInput::with(["scene", "scene", "gone"]).size(10.0)),
            maximized: Some(DockSide::Bottom),
            ..Default::default()
        };
        let value = dock_layout(Some(&given), &IDS);
        assert_eq!(value.right.panels, ["scene"]);
        assert_eq!(value.right.size, 160.0);
        assert_eq!(value.left.panels, ["hierarchy", "tweaks", "console"]);
        // an empty pane is never maximized
        assert_eq!(value.maximized, None);
    }

    #[test]
    fn a_layout_is_saved_in_the_webs_shape() {
        let value = simple().reduce(&DockAction::Maximize {
            side: Some(DockSide::Bottom),
        });
        let saved = serde_json::to_value(&value).unwrap();
        assert_eq!(saved["maximized"], "bottom");
        assert_eq!(saved["left"]["panels"][1], "tweaks");
        let read: DockLayoutInput = serde_json::from_value(saved).unwrap();
        assert_eq!(dock_layout(Some(&read), &IDS), value);
        let part: DockLayoutInput = serde_json::from_str(r#"{"right": {"panels": ["scene"]}}"#).unwrap();
        assert_eq!(dock_layout(Some(&part), &IDS).right.active.as_deref(), Some("scene"));
    }

    #[test]
    fn panels_move_close_and_come_back() {
        let value = simple();
        let moved = value.reduce(&DockAction::Move {
            panel: "console".into(),
            to: DockSide::Left,
            at: Some(1),
        });
        assert_eq!(moved.left.panels, ["hierarchy", "console", "tweaks"]);
        assert_eq!(moved.left.active.as_deref(), Some("console"));
        assert!(moved.bottom.panels.is_empty());
        assert_eq!(moved.bottom.active, None);
        let closed = value.reduce(&DockAction::Close { panel: "tweaks".into() });
        assert_eq!(closed.left.panels, ["hierarchy"]);
        assert_eq!(closed.closed, ["tweaks"]);
        let back = closed.reduce(&DockAction::Reopen {
            panel: "tweaks".into(),
            to: DockSide::Right,
            at: None,
        });
        assert_eq!(back.right.panels, ["scene", "tweaks"]);
        assert!(back.closed.is_empty());
        // a move to where it already is only shows it
        let same = value.reduce(&DockAction::Move {
            panel: "tweaks".into(),
            to: DockSide::Left,
            at: Some(2),
        });
        assert_eq!(same.left.panels, ["hierarchy", "tweaks"]);
        assert_eq!(same.left.active.as_deref(), Some("tweaks"));
    }

    #[test]
    fn folding_and_maximizing() {
        let value = simple().reduce(&DockAction::Maximize {
            side: Some(DockSide::Bottom),
        });
        assert_eq!(value.maximized, Some(DockSide::Bottom));
        let folded = value.reduce(&DockAction::Fold {
            side: DockSide::Bottom,
            folded: true,
        });
        assert!(folded.bottom.folded);
        assert_eq!(folded.maximized, None);
        let open = folded.reduce(&DockAction::Open {
            side: DockSide::Bottom,
            panel: None,
        });
        assert!(!open.bottom.folded);
        let moved = value.reduce(&DockAction::Move {
            panel: "console".into(),
            to: DockSide::Right,
            at: None,
        });
        assert_eq!(moved.maximized, None);
        let sized = simple().reduce(&DockAction::Resize {
            side: DockSide::Left,
            size: 12.4,
        });
        assert_eq!(sized.left.size, 160.0);
    }

    #[test]
    fn a_button_of_the_app_folds_a_side() {
        let value = simple();
        assert_eq!(value.is_open(DockSide::Left), Some(true));
        let folded = value.with_open(DockSide::Left, false);
        assert_eq!(folded.is_open(DockSide::Left), Some(false));
        assert_eq!(folded.with_open(DockSide::Left, true), value);
        // another pane with all the room covers it, and gives the room back
        let covered = value.reduce(&DockAction::Maximize {
            side: Some(DockSide::Bottom),
        });
        assert_eq!(covered.is_open(DockSide::Left), Some(false));
        assert_eq!(covered.is_open(DockSide::Bottom), Some(true));
        assert_eq!(covered.with_open(DockSide::Left, true), value);
        assert_eq!(dock_layout(None, &[]).is_open(DockSide::Left), None);
    }
}
