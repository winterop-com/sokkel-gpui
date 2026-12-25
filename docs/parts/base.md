# base

The parts the others stand on, in `crates/core/src/widgets/`.

- button: built, with `IconButton`. `Button::href` makes it a link, followed as `open_link` does.
- text-field: built; a text area grows with its text, and `on_submit` sends it by Enter or by Cmd or Ctrl and Enter (`SubmitKey`). `note` and `note_ui` say who set the value, after the hint. The web's `inRow` is `Columns::fields()`, which has fields side by side share the row of their labels and that of their descriptions.
- select: built, and `Select::search` makes it searchable. A press lays the list over its trigger, the chosen row level with the value, where there is room; the keyboard, a list opened by the app and `Select::under` open it under. A list of more than 200 rows opens under too.
- dropdown-menu: built (`Menu`), with submenus, check rows and `context_menu`.
- dialog: built, with `ConfirmDialog`, which holds what stands between its question and its answers, and `ConfirmDialog::leaving`, the question before a page with changes not saved is left (the app asks it: there is no router to block); on a phone it is a sheet.
- tooltip: built (`Tooltip`). A finger shows it by resting on the trigger, and with `tap` by a tap. Only gpui's iOS and web platforms tell a finger from a pointer. `gap` is the web's `sideOffset`.
