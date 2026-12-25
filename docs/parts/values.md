# values

- segmented: built. `Segment::dot_alone` is a color alone, its name in a tooltip, as an icon alone is.
- checkbox-field: built, with the bare `Checkbox` and `CheckboxList`, whose `columns` stands short names side by side.
- switch-field: built, with the bare `Switch`.
- number-field: built on `TypedField`, which the other typed fields share.
- slider-field: built, with the bare `Slider`.
- yes-no-field: built.
- choice-list: built.
- rating: built.
- money: built.
- money-field: built.
- money-choice-field: built.
- phone-number: built. The dotted underline is drawn by the part, since gpui has none.
- secret-field: built; the exact moment it was set is the tooltip of the whole sentence, as the time in it is not an element of its own.
- one-time-code-field: built. The arrows, Home and End take the caret from place to place and the character there is typed
  over; Shift with an arrow chooses no run of them. A whole code pasted over a whole one is a new code, where the web puts
  it in at the caret and keeps what stood before.
- vector-field: built.
- color-field: built, with the bare `ColorPicker`. Its placeholder, `#rrggbb`, has no message in sokkel-design.
- swatch-picker: built; a picture rounds its own corners, as gpui clips to rectangles only.
- computed-field: built.
- tags-field: built.

An input of gpui-base that is disabled stays in the tab order and offers no way out of it, so a shut field draws its
text alone (`input_or_text`).
