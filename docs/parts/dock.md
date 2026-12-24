# Dock

`crates/dock` (`sokkel-gpui-dock`): panels docked on the three sides of an app's documents.

- dock-layout: built (`DockLayout`, `DockPanel`; the layout as data in `DockLayoutValue`, changed by `dock_layout_reduce`).
  A tab is dragged onto another tab, a pane, a folded strip or an empty side; Space or Enter on the shown tab picks it up,
  the arrows carry it, Space or Enter lets it go and Escape puts it back. A pane folds, is resized by its edge (a double
  click puts its size back), and a double click on a tab maximizes it. On a phone the side panes open over the documents.
  - `DockLayoutValue` serializes in the web's shape. gpui has no store of its own, so the part does not remember a layout
    by its id: the app saves what `on_change` hands it and gives it back to `default_value` or `value`.
  - A finger does not pick a tab up by holding it; the pane's menu moves a panel there.
  - gpui has no live region: where a carried panel stands is on an element of role `Status` that draws nothing.
