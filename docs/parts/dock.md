# Dock

`crates/dock` (`sokkel-gpui-dock`): panels docked on the three sides of the documents of an app.

- dock-layout: built (`DockLayout`, `DockPanel`). The layout is data in `DockLayoutValue`, and `dock_layout_reduce`
  changes it.
  - `DockLayout::remember` is the web's `id`: the library keeps the layout under a name in its memory. The app writes that
    memory to a file of its own through `set_memory`.
  - A person can drag a tab to another tab, a pane, a folded strip or an empty side. With the keyboard, Space or Enter
    on the visible tab picks it up, and the arrow keys carry it. Space or Enter releases it, and Escape puts it back.
  - A pane folds. A person changes its size by its edge, and a double click there restores the size. A double click on a
    tab maximizes it. On a phone the side panes open over the documents.
  - `toggle_outside` takes away the fold button and the open button of a side. The app then folds that side with the sidebar
    button of its top bar:

    ```rust
    let layout = dock_layout(Some(&self.layout), &PANELS);
    TopBar::new("top").sidebar(
        layout.is_open(DockSide::Left),
        cx.listener(move |this, open: &bool, _, cx| {
            this.layout = layout.with_open(DockSide::Left, *open).into();
            cx.notify();
        }),
    )
    ```

    The app holds the layout (`value` and `on_change`). `is_open` gives `None` for a side without panels, and there is then
    no button.
  - `DockPanel::fill` is for content that scrolls by itself, such as a log or a chat. The content is as tall as the pane,
    and not taller.
  - `DockLayoutValue` serializes in the web's shape, for an app that keeps the layout itself.
  - A finger cannot hold a tab to pick it up. gpui's macOS, Linux and Windows windows do not report a finger. Only its
    iOS and web windows do. The menu of the pane moves a panel there.
