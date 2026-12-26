# values

- segmented: built. `Segment::dot_alone` is a color without words, with its name in a tooltip, as for an icon without
  words.
- checkbox-field: built, with the basic `Checkbox` and `CheckboxList`. The `columns` of the list put short names side by
  side.
- switch-field: built, with the basic `Switch`.
- number-field: built on `TypedField`, which the other typed fields share.
  - The default is plain digits with a point in each locale, as in the spec.
  - `localized()` writes and reads the marks of the app's locale: `1 250,5` in nb-NO. It is the web's `format` with
    `localeNumber`.
  - For the marks of another locale, give `format` the pair `numbers::number_to` and `numbers::read_in`.
- slider-field: built, with the basic `Slider`.
- yes-no-field: built.
- choice-list: built.
- rating: built.
- money: built.
- money-field: built.
- money-choice-field: built.
- phone-number: built. The part draws the dotted underline, because gpui has none.
- secret-field: built. The exact moment when the secret was set is in the tooltip of the full sentence. The time in the
  sentence is not an element of its own.
- one-time-code-field: built.
  - The arrow keys, Home and End move the caret from place to place. The next typed character replaces the one there.
    Shift with an arrow key does not select a group of characters.
  - If a person pastes a full code over a full code, it is a new code. The web inserts it at the caret and keeps the
    characters before it.
- vector-field: built.
- color-field: built, with the basic `ColorPicker`. Its placeholder, `#rrggbb`, has no message in sokkel-design.
- swatch-picker: built. A picture rounds its own corners, because gpui clips to rectangles only.
- computed-field: built.
- tags-field: built.

A disabled input of gpui-base stays in the tab order, and the keyboard cannot leave it. For this reason, a disabled field
draws only its text (`input_or_text`).
