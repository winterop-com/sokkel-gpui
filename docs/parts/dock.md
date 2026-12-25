# Dock

`crates/dock` (`sokkel-gpui-dock`): panels docked on the three sides of an app's documents.

- dock-layout: built (`DockLayout`, `DockPanel`; the layout as data in `DockLayoutValue`, changed by `dock_layout_reduce`). `DockLayout::remember` is the web's `id`: the layout is kept under a name in the library's memory, which the app writes to a file of its own through `set_memory`.
  A tab is dragged onto another tab, a pane, a folded strip or an empty side; Space or Enter on the shown tab picks it up,
  the arrows carry it, Space or Enter lets it go and Escape puts it back. A pane folds, is resized by its edge (a double
  click puts its size back), and a double click on a tab maximizes it. On a phone the side panes open over the documents.
  - `DockPanel::fill` is for content that scrolls by itself, a log or a chat: it is as tall as the pane, no taller.
  - `DockLayoutValue` serializes in the web's shape, for an app that keeps the layout itself.
  - A finger does not pick a tab up by holding it: gpui's macOS, Linux and Windows windows tell of no finger, only its
    iOS and web ones do. The pane's menu moves a panel there.
