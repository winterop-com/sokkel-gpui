# Beyond the contract

What sokkel-ui's packages hold that sokkel-design has no part for.

| What | State |
|:--|:--|
| dhis2 | Built (`sokkel-gpui-dhis2`: the languages `dhis2-expression` and `dhis2-rule` with the names a server knows, and the health checks as data). As in sokkel-ui, the crate colors an expression only: the words offered, the findings and what a word means come from the app, through the editor's `complete`, `marks` and `describe`; nothing formats an expression. What judges an answer by its check is in sokkel-ui's `tracking` package, which has no crate here. |
| fhir | Built (`sokkel-gpui-fhir`: the languages `fhirpath` and `cql`). As in sokkel-ui, the crate colors only; words offered and findings come from the app, and nothing formats a program. |

## Parts

Built from sokkel-ui's own code because an app needed them. `make coverage` does not count them: one that gets a
spec moves to its family's page. Their stories stand in `examples/storybook/src/stories/runs/`.

| Part | sokkel-ui | What differs |
|:--|:--|:--|
| `LogView` | `LogView` | |
| `Timeline` | `Timeline` | |
| `InlineEdit`, `InlineValue` | `InlineEdit` | |
| `SavedViews` | `SavedViews` | |
| `SignIn`, `FlowLines` | `SignIn` | It looks nothing up and keeps nothing itself: `on_server` tells the app an address once typing pauses and `probe` takes the answer, `SignInValues::kept_user` is the username to keep and `SignInState::recall` puts it back, `on_brand_width` tells the width dragged. |
| `AccountMenu` | `AccountMenu` | |
| `RelativeTime` | `RelativeTime` | English only: sokkel-design has no message for "3 min. ago" (`freshness.*` is worded otherwise). It counts from `now(cx)`, which `set_now` holds still in a test. |
| `ThemePicker` | `ThemePicker` | `.settings(cx)` gives the rows of a settings section. |
| `Empty` | `Empty` | |
| `MetaLine` | `MetaLine` | One size and ink, those of a header's facts. |
| `Columns` | `Columns` | |
| `ControlField` | `Field` | For a control without a field of its own, such as `Segmented`. |
| `Sparkline` | `Sparkline` | In `sokkel-gpui-charts`; the stat panel draws its own with it. |
| `DueText` | `DueText` | Always in the muted ink where it is not toned. |
| `QuickAdd` | `QuickAdd` | The app holds the text in an `InputState`, and says `adding` and `refused` itself where the web awaits a promise. |
| `NotFound` | `NotFound` | |
| `appearance_commands` | `appearanceCommands` | The look's commands for the palette. |
