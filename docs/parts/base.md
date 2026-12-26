# base

The parts that the other parts use, in `crates/core/src/widgets/`.

- button: built, with `IconButton`. `Button::href` makes it a link, which opens as with `open_link`.
  - `open_link` gives the address to the opener of the app (`set_link_opener`).
  - Without an opener, the system opens only an `http`, `https`, `mailto` or `tel` address. A press on another address
    does nothing.
  - An app that has pages of its own, or that opens files or other schemes, sets an opener. The opener decides which
    addresses it opens.
- text-field: built.
  - A text area grows with its text. `on_submit` sends the text on Enter, or on Cmd or Ctrl and Enter (`SubmitKey`).
  - A hint or a note that has no space beside the label goes below it, and wraps there.
  - `note` and `note_ui` say who set the value, after the hint.
  - The web's `inRow` is `Columns::fields()`. With it, fields side by side share the row of their labels and the row of
    their descriptions.
- select: built. `Select::search` makes it searchable.
  - A press opens the list on top of its trigger, with the selected row level with the value, if there is space.
  - The list opens under the trigger if the keyboard or the app opens it, or with `Select::under`. A list of more than
    200 rows also opens under the trigger.
- dropdown-menu: built (`Menu`), with submenus, check rows and `context_menu`.
- dialog: built, with `ConfirmDialog`, which can have content between its question and its answers. On a phone, a dialog
  is a sheet.
  - `ConfirmDialog::leaving` is the question before a person leaves a page with unsaved changes. The app asks it, because
    there is no router to block.
- tooltip: built (`Tooltip`). `gap` is the web's `sideOffset`.
  - A finger shows the tooltip when it rests on the trigger, and with `tap` also by a tap. Only gpui's iOS and web
    platforms can tell a finger from a pointer.
