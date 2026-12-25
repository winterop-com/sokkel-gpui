# base

The parts the others stand on, in `crates/core/src/widgets/`.

- button: built, with `IconButton`. `Button::href` makes it a link, followed as `open_link` does.
- text-field: built; a text area grows with its text. Fields side by side do not share their rows (the web's `inRow`, a CSS subgrid): under a longer description a control stands lower than its neighbor's.
- select: built, and `Select::search` makes it searchable. A press lays the list over its trigger, the chosen row level with the value, where there is room; the keyboard, a list opened by the app and `Select::under` open it under. A list of more than 200 rows opens under too.
- dropdown-menu: built (`Menu`), with submenus, check rows and `context_menu`.
- dialog: built, with `ConfirmDialog`, which holds what stands between its question and its answers, and `ConfirmDialog::leaving`, the question before a page with changes not saved is left (the app asks it: there is no router to block); on a phone it is a sheet.
- tooltip: built (`Tooltip`). A finger shows it by resting on the trigger, and with `tap` by a tap. Only gpui's iOS and web platforms tell a finger from a pointer.
