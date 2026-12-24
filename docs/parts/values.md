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
- secret-field: built; how long ago the secret was set is part of the sentence, without a tooltip of the exact moment.
- one-time-code-field: built; the caret stays after the last character, so one place cannot be typed over.
- vector-field: built.
- color-field: built, with the bare `ColorPicker`. Its placeholder, `#rrggbb`, has no message in sokkel-design.
- swatch-picker: built; a picture rounds its own corners, as gpui clips to rectangles only.
- computed-field: built.
- tags-field: built.

An input of gpui-base that is disabled stays in the tab order and offers no way out of it, so a shut field draws its
text alone (`input_or_text`).
