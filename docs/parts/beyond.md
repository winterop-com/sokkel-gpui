# Beyond the contract

These items are in the packages of sokkel-ui, but sokkel-design has no part for them.

| What | State |
|:--|:--|
| dhis2 | Built (`sokkel-gpui-dhis2`: the languages `dhis2-expression` and `dhis2-rule` with the names that a server knows, and the health checks as data). See [dhis2](#dhis2). |
| fhir | Built (`sokkel-gpui-fhir`: the languages `fhirpath` and `cql`). As in sokkel-ui, the crate only adds color. The offered words and the findings come from the app. Nothing formats a program. |
| tracking | Built (`sokkel-gpui-tracking`). It reads and simulates as sokkel-ui does, and the same seed gives the same feeds. See [tracking](#tracking). |

### dhis2

As in sokkel-ui, the crate only adds color to an expression. The offered words, the findings and the meaning of a word
come from the app, through `complete`, `marks` and `describe` of the editor. Nothing formats an expression.

The code that judges an answer by its check is in `sokkel-gpui-tracking`. The app makes the `Check` of that crate from this
data, because add-ons do not know each other.

### tracking

- A position is (latitude, longitude), as the map takes it.
- Readers do not set the affiliation. The app sets it on the tracks. `AisDecoder::classify` sets it when the tracks arrive.
- `SourceEngine` is an entity that the app polls. One entity serves every window, so no window gives a snapshot to another.
  `SourceEngine::set_checks` changes the checks of a source while it runs.
- `FeedRequest`, behind the `http` feature, sends a request with the client that the app gives gpui.
  - The request has the name of this crate or of the app, and no data about the person.
  - `FeedRequest` reads how many requests remain by the server's count, when the answer expires, and when it last changed.
- `Feed`s give the address, the owner, the license and the shortest interval of each public feed.
- There is no live AIS stream. That is a socket of the app, which gives its lines to `AisDecoder`.
- `AisDecoder` forgets a vessel that it did not hear for a day. `AisDecoder::forget_after` sets another time, and `None`
  keeps each vessel. A message that says nothing about a vessel adds no vessel.

## Parts

We built these parts from sokkel-ui's own code because an app needed them. `make coverage` does not count them. When a
part gets a spec, move it to the page of its family. Their stories are under `examples/storybook/src/stories/`, in
`runs/`, `notes/`, `records/`, `status/`, `mail/`, `casework/`, `calendar/` and `chat/`. The stories of the last parts are
in `base/`, `forms/`, `frame/`, `values/`, `data/` and `charts/`.

| Part | sokkel-ui | What differs |
|:--|:--|:--|
| `LogView` | `LogView` | |
| `Timeline` | `Timeline` | |
| `InlineEdit`, `InlineValue` | `InlineEdit` | A number is written and read with the decimal mark of the app's locale, without groups. |
| `SavedViews` | `SavedViews` | |
| `SignIn`, `FlowLines` | `SignIn` | sokkel-design has no spec for it. See [Sign-in](#sign-in). |
| `StreetRoute` | `StreetRoute` | An app gives it to `SignIn::art`, as with `FlowLines`. The same seed gives the same city as on the web. |
| `LevelBars` | `LevelBars` | An app gives it to `SignIn::art`. The same seed gives the same row as on the web. |
| `Contours` | `Contours` | An app gives it to `SignIn::art`. The same seed gives the same map as on the web. |
| `SignUp`, `SignUpField` | `SignUp` | sokkel-design has no spec for it. See [Sign-up and setup](#sign-up-and-setup). |
| `Setup` | `Setup` | sokkel-design has no spec for it. See [Sign-up and setup](#sign-up-and-setup). |
| `AccountMenu` | `AccountMenu` | |
| `RelativeTime` | `RelativeTime` | It writes the words of the locale of the app, as `Intl.RelativeTimeFormat` does, for English, Norwegian Bokmål, Norwegian Nynorsk and Filipino. Another language gets English. `relative_time_in` gives the same words to an app. It counts from `now(cx)`, which `set_now` holds constant in a test. |
| `ThemePicker` | `ThemePicker` | `.settings(cx)` gives the rows of a settings section. |
| `Empty` | `Empty` | |
| `MetaLine` | `MetaLine` | It shows the facts of a header, in two sizes and two inks: `sm()` sets the size of the page's text, and `strong()` sets the ink of the page's own words. |
| `Columns` | `Columns` | `Columns::new` uses the width of the window. `Columns::fitting` uses the width of its own box, which it knows one frame later. All columns have the same height, or with `align_start()` the height of their content. `fields()` is the web's row of fields with `inRow`: the labels share a row, and the descriptions share a row. It knows these rows one frame later, because gpui has no subgrid. |
| `ControlField` | `Field` | For a control without a field of its own, such as `Segmented`. |
| `Sparkline` | `Sparkline` | In `sokkel-gpui-charts`. The stat panel uses it to draw its own sparkline. |
| `DueText` | `DueText` | Always in the muted ink where it has no tone. |
| `QuickAdd` | `QuickAdd` | The app holds the text in an `InputState`. The app also sets `adding` and `refused`, where the web awaits a promise. |
| `NotFound` | `NotFound` | |
| `TextLink`, `LinkedText` | `TextLink` | `LinkedText` is a sentence with links among its words. On the web, these are elements in the text. Its `external` links also have the mark. There is no dotted `data` variant, because gpui draws no dotted underline. |
| `Inspector`, `InspectorSection` | `Inspector`, `InspectorSection` | `full()` puts it under its list on a phone. |
| `DetailSheet`, `SourceSheet` | `DetailSheet`, `SourceSheet` | Drawn while open, as with a `Dialog`. The chips and the actions of the head are both `item`s of one line. |
| `FormBar` | `FormBar` | A page has one. The shell draws it under the content that scrolls. |
| `SaveBar` | `SaveBar` | It is a `FormBar`, so a page has only one of the two. `in_panel` is the panel inset. |
| `FoldingRail` | `FoldingRail` | |
| `ExampleList` | `ExampleList` | No tabs. |
| `ApiPlayground` | `ApiPlayground` | The app holds the builder in an `ApiPlaygroundState`. |
| `ActivityList`, `ActivityButton`, `ActivityMenu` | the same | Its items are `ActivityItem`s of plain words, with a button (`action`) or a link (`link`). `read_all_label` changes the name of the button for all items. `ActivityMenu` takes the list itself. |
| `appearance_commands` | `appearanceCommands` | The appearance commands for the palette. |
| `Search` | `Search` | `ask` answers with a task. A later query drops that task. |
| `SearchResults` | `SearchResults` | The app holds the words in an `InputState` and gives the state of the answer with `answer`. `count_facets` and `filter_groups` filter the results for both. |
| `SplitPane` | `SplitPane` | On a phone the panes share the height that they get, and do not grow with the page. A pane that does not show is not drawn. Content in a pane calls `split_alone`, the web's `useSplitPane`, to read which pane shows alone. |
| `EditPreview` | `EditPreview` | `.edit_label` is for an editor that is not a text editor. |
| `DocumentTabs` | `DocumentTabs` | |
| `PaneHeader` | `PaneHeader` | |
| `WindowedPane`, `WindowedPaneButton` | `WindowedPane`, `WindowedPaneButton` | The content is made for the place where it is drawn. Thus, two editors over one `SharedDocument` are in the pane and in its window. `fullscreen` gives its window the full screen. `close_label` and `away_words` say why a person opens it. There is no sticky button and no inset frame. |
| `BarList` | `BarList` | Its bars are `BarItem`s. |
| `MiniMonth` | `MiniMonth` | |
| `WeekGrid`, `WorkingHours` | `WeekGrid` | Its events are moments. Its days are those of `.zone(..)`, or of the app's zone if there is none. A change comes back as a `CalendarChange` with the id of the event. The second zone is a `Zone`, and its hours are those at noon of the first day. |
| `MonthGrid` | `MonthGrid` | The same as for `WeekGrid`. |
| `DayAgenda` | `DayAgenda` | It draws a day as `Agenda` does, without the head. |
| `DayStrip` | `DayStrip` | |
| `EventDetails`, `EventPerson` | `EventDetails` | |
| `ToolbarTitle` | `ToolbarTitle` | `level(1)` is the web's `as="h1"`. `Toolbar::title` puts one in the space of the items, as the web's `itemsLead` can. |
| `ConsequenceList` | `ConsequenceList` | |
| `TableOfContents` | `TableOfContents` | The app sets which heading is `active`, and scrolls in `on_jump`. While the page scrolls, `MarkdownView::on_active_heading` gives the app the current heading, as the web's `useActiveHeading` does. |
| `Item` | `Item` | Two sizes. |
| `TagChips` | `TagChips` | |
| `marked_words` | `Highlight` | It marks each word of a query. `marked_text` marks the query as one unit. |
| `wiki_links_in`, `tags_in`, `mentions_of` | `wikiLinksIn`, `tagsIn`, `mentionsOf` | Positions are bytes, as elsewhere in Rust. |
| `Split` | `Split` | |
| `ListRow`, `ListRows` | `ListRow`, `ListRows` | |
| `CheckList`, `CheckItem`, `CheckVerdict`, `check_tree`, `worst_verdict` | `CheckList`, `Check`, `CheckStatus`, `checkTree`, `worstStatus` | The names are different from `Check` and `CheckStatus` of `sokkel-gpui-tracking`, to prevent confusion. |
| `PersonRow` | `PersonRow` | |
| `ChipBar` | `ChipBar` | Its arrows change the page immediately. The web scrolls smoothly. |
| `UptimeBar`, `format_uptime`, `overall_uptime` | `UptimeBar`, `formatUptime`, `overallUptime` | |
| `DateTimeField` | `DateTimeField` | Its value is the text of the wall clock, `2026-11-18T09:00`, with `:30` after it if it takes `seconds`. The list of times has no seconds. `instant` takes and gives a moment in a zone. |
| `KpiRow` | `KpiRow` | In `sokkel-gpui-charts`. `scroll_on_phone` makes it scroll sideways on a phone, as the web's `phone="scroll"`. |
| `MessageRow` | `MessageRow` | `DragData::ids` carries a full selection. |
| `StarButton` | `StarButton` | |
| `SelectionBar` | `SelectionBar` | |
| `AttachmentList` | `AttachmentList` | The player for a sound comes from the app, because the player of `sokkel-gpui-media` is not in the core. |
| `FilePreview` | `FilePreview` | A PDF has no preview, because gpui has no viewer for it. With `path` or `on_open`, a button opens it in another program. |
| `ImageLightbox` | `ImageLightbox` | |
| `AddressInput` | `AddressInput` | |
| `InlineField` | `InlineField` | The app gives the focus handle of the control. A press on the label moves the focus to it. |
| `FileField` | `FileField` | See [File field](#file-field). |
| `FileList`, `order_files` | `FileList`, `sortFiles` | If a row contains more than a file, its type is a type of the app that is `Filed`. |
| `FileGrid`, `FileTile` | `FileGrid`, `FileTile` | See [File grid](#file-grid). |
| `PermissionMatrix`, `Grants`, `count_changes` | `PermissionMatrix`, `Grants`, `countChanges` | It is a `Table` with groups, so the table is one stop for Tab. Tab goes from it to the checkboxes. `GrantChange` has the role, the permission and the new value. |
| `CapabilityPicker` | `CapabilityPicker` | It draws only the rows in view. If a press turns off the last filter or leaves a chip that a person cannot press again, the search gets the focus. Enter on a chip turns the chip on or off. On the web, it also picks the highlighted item. There are no Ctrl+N and Ctrl+P. |
| `HoverCard` | the primitive `hover-card` | See [Hover card](#hover-card). |
| `ImageAnnotations` | `ImageAnnotations` | |
| `LoadingBar` | `LoadingBar` | |
| `PageProgress` | `PageProgress` | It is at the top of the box that contains it, such as an `AppBar`. There is no `fixed`, because the page of a window does not scroll as a document does. |
| `LoadingOverlay` | `LoadingOverlay` | The covered content also gets no Tab stop and no keys, where the web stops only the pointer. See [Loading overlay](#loading-overlay). |
| `ListSkeleton` | `ListSkeleton` | `cards()` is the web's `variant="cards"`. The number of columns comes from the width of the window. |
| `Waveform` | the primitive `waveform` | In `sokkel-gpui-media`. It is only a picture, and a person cannot press a bar. `active` has no effect, as on the web. |
| `DownloadButton` | `DownloadButton` | |
| `Callout` | `Callout` | |
| `ChannelList` | `ChannelList` | `Shell::channels` puts it beside the rail. On a phone, it is in the drawer with the rail. |
| `ChannelHeader` | `ChannelHeader` | |
| `Conversation`, `ConversationStart`, `ThreadView` | `Conversation`, `ConversationStart`, `ThreadView` | A `ThreadView` scrolls with its side panel. |
| `ChatMessage`, `ChatDay`, `ChatNewDivider`, `ChatTyping` | `ChatMessage`, `ChatDay`, `ChatNewDivider`, `ChatTyping` | See [Chat messages](#chat-messages). |
| `ProfileRow` | `ProfileRow` | |
| `PromptDialog` | `PromptDialog` | Drawn while open. The app sets `busy` and `failed` itself, where the web awaits a promise. `destructive` gives Submit the destructive look, which the web's dialog does not have. |
| `Tabs` | the primitive `tabs` | Only its line look, in a horizontal row. The app draws the content of the visible tab. |
| `CommentThread`, `ThreadComment`, `CommentComposer` | `CommentThread`, `CommentComposer` | The app gives the comments as a tree, and gets each change by the id of the comment. |
| `ShowMore` | `ShowMore` | Its text is plain words. |
| `AssistantReply`, `ReplyStage`, `ReplyLayout` | `AssistantReply` | See [Assistant reply](#assistant-reply). |
| `ToolCalls`, `ToolCall`, `ToolStatus` | `ToolCalls` | It draws a payload up to 32 KB or 400 lines, with an ellipsis after it. |
| `ConfirmCard`, `ConfirmState`, `ConfirmLook` | `ConfirmCard` | The app gets Approve or Deny, and sets the result (`state`). |
| `AnswerColumn`, `AnswerStage` | `AnswerColumn` | |
| `UsageLine` | `UsageLine` | |
| `ConversationHistory`, `ConversationEntry` | `ConversationHistory` | |
| `Bubble`, `BubbleTone` | The primitive `bubble` | It has no tail and no reactions of its own. |
| `Sheet` | The primitive `sheet` | It comes from the left or the right, and is as wide as the primitive's `sm`. |
| `ProgressBar` | The primitive `progress` | |
| `Skeleton` | The primitive `skeleton` | `Skeleton::circle` gives a circle. Its strength changes at most 15 times a second. |
| `Accordion`, `AccordionItem` | The primitive `accordion` | Enter and Space open a section, and the arrows do nothing, as on the web. A section opens at once, without the web's motion. A disabled section is dim, which the web's is not. |
| `Pagination` | The primitive `pagination` | It decides itself which numbers show, where an app of the web writes each number. See [Pagination](#pagination). |
| `LazyColumn` | None | Rows of any height by their keys, inside a scroll box. It draws the rows in view and keeps the heights of the others. Use it for a conversation whose last answer streams. When a row goes out of view, the state inside it is lost, such as an open fold. |
| `SchemaView` | `SchemaView` | See [Schema view](#schema-view). |
| `IOCard`, `IOSide` | `IOCard`, `IOSide` | Its title and its description are plain words. The switch of a side has only the name of the side, because the words of the web have no id. On a phone, a side is as high as its switch needs. |
| `ScoreTable`, `ScoreColumn`, `ScoreRow` | `ScoreTable` | In `sokkel-gpui-charts`. It is a `Table`. A row has its values in the order of the columns, not by a key. A missing value is an en dash, as in each native table. A screen reader also hears the name of the step of a value, and its trend. |
| `Questionnaire`, `QuestionnaireState`, `Question` | The primitive `questionnaire` | See [Questionnaire](#questionnaire). |
| `DiffView` | `DiffView` | See [Diff view](#diff-view). |
| `AppBar` | `AppBar` | It takes a `TopBar` without changes, for a page without a shell. Its children are over the bar, such as a `LoadingBar` along its edge. In a window without a title bar, it moves the window and makes space for the buttons of the system. |
| `SplitButton` | `SplitButton` | The options are the `MenuItem`s of a `Menu`. The web's choices (`value`) are `MenuItem::radio`s, which have no line of detail. A disabled button gives its reason on both halves. The split item of a toolbar is a `SplitButton`. |
| `SchemeToggle` | `SchemeToggle` | It changes the color scheme that every part reads. Use `on_change` to save it. |
| `StatusServer` | `StatusServer` | Its states are those of the server menu, `ServerState`. |
| `TypedConfirmDialog` | `TypedConfirmDialog` | Drawn while open, as with a `Dialog`. The app sets `busy` itself, where the web awaits a promise. During that time the dialog stays open, as any busy `Dialog` does. |
| `SecretReveal` | `SecretReveal` | `warning` is the web's `words.warning`. |
| `AnsiText`, `parse_ansi`, `strip_ansi`, `AnsiStyle` | `AnsiText`, `parseAnsi`, `stripAnsi` | In a line, it is an element of its own. It is beside other words, and does not wrap as one of them. |
| `CodeField`, `normalize_code`, `code_problem` | `CodeField`, `normalizeCode`, `codeProblem` | |
| `CronField`, `Cron` | `CronField`, `parseCron`, `nextRuns`, `describeCron` | The zone is a `Zone`, or `zone(cx)` if there is none. The field shows the name of the zone, or `zone_label`. `runs(None)` calculates the runs here, and `runs_pending` is the web's `runs="pending"`. |
| `StepIndicator`, `Step` | `StepIndicator` | `vertical()` is the web's `orientation`. |
| `WizardDialog` | `WizardDialog` | Its children are the current step, which the app draws from `on_current_change`. `after` is a step that shows after the wizard has finished, with actions of its own. |
| `WizardView` | `WizardView` | See [Wizard view](#wizard-view). |
| `PeopleFilter`, `FilterPerson` | `PeopleFilter` | A person who is not selected gets a layer of the page's background color. The web fades the person. gpui fades each layer by itself, so the letters would show under a picture. |
| `DropZone`, `DroppedFiles` | `DropZone` | The limits are the `FileLimits` of the file field. The refused files, with their reasons, come together with the accepted files. The content under the zone is not blurred. |
| `UploadTray`, `Upload`, `UploadState` | `UploadTray` | The app sets its place, in a corner of its page. |

## Details of some parts

### Sign-in

- `identifier(SignInIdentifier::Email)` is the web's `identifier="email"`. The form does not send text that is not an
  address. No browser reports the error here, so the field reports it, in the words of sign-up.
- The part looks up nothing and saves nothing itself. `on_server` gives the app an address when the person stops typing
  for a moment, and `probe` takes the answer.
- `SignInValues::kept_user` is the username to save, and `SignInState::recall` restores it.
- `on_brand_width` gives the width that a person sets by a drag.

### Loading overlay

- If a covered control has the focus, the overlay takes the focus. After the wait, the control gets it back.
- If that control is gone after the wait, the next Tab goes to the first control of the content.
- If the person moves the focus during the wait, it stays where the person put it.
- Tab goes past the covered content. A dialog that the content opened is above the overlay, and keeps its keys.
- gpui does not cut round corners. Give the corner of the content with `radius`, and the bar starts and ends beside it.

### Pagination

- The first page, the last page, the current page and `around` pages on each side of it show. The default is 1.
- A gap is always two or more pages. If only one page is between two numbers, its number shows.
- A phone has space for five numbers. If there are more, the pages beside the current one do not show.
- On the last page, Next is disabled. If it had the focus, the number of the current page gets it. With `no_numbers()`,
  the other step gets it.

### Sign-up and setup

- `SignUpState` holds what the user types. The app makes it one time and keeps it. `set_values` sets the values, as the
  web's `defaultValues` does.
- `issues` are the reasons of a server, by field. The first one gets the focus. The app removes them, for example in
  `on_change`.
- If a press leaves a wrong field, its issue shows after the press ends. The new line then does not move the button or
  the link away from the pointer.
- The link to the sign-in screen is `on_sign_in`. There is no address for a link, as the web's `signInHref` has.
- The frame is the one of `SignIn`. It has the same differences from the web: it does not rise when it opens, the mark
  always has its tile, and the brand pane is always dark.
- The web's `autoComplete` and `type` of a field have no meaning here, because no browser fills in the fields.

### Wizard view

- `finish` is a `DialogConfirm`, as in `WizardDialog`. It has the label, the action, the busy state and the busy label of
  the web's `WizardFinish`.
- `steps_on_top()` is the web's `layout="top"`. In a window narrower than 1024, the steps are always on top.
- `note` is the web's `footer`, and `count` is the issue count.
- If a press removes its own control, the focus goes to the completed step before it, or to Next. The web gives the
  focus to the nearest control on the screen.

### File field

- The field is small, unless it is a `zone`. A `zone` takes a `description` and the names of its file types (`kinds`).
- If the field has space for one file only, a new file replaces the current file.
- The field takes no photo. gpui has no access to a camera, and a desktop has no picker that takes a photo.
- The app holds the files. `on_add` gives the app the files that are within the limits.
- A size has the decimal mark of the app's locale, as in each part that shows one: `3,1 MB` in nb-NO. The web always
  writes a point. An app writes its own sizes with `numbers::file_size`.

### File grid

- The grid is one stop for Tab, as `FileList` is. The arrows, Home, End, Page Up and Page Down move over the tiles. On
  the web, each tile is a stop.
- Enter opens the current file. Space selects it, or opens it if the grid has no selection. A press with Shift, or with
  Cmd (Ctrl on other systems), selects as in `FileList`. On the web, Space opens.
- Tab goes from the tiles to the grip of the current one, if the grid has a `drag_kind`. A drag has one file.
- The app gives the pictures with `thumbnail`, not in the `FileEntry`. The grid asks for the picture of a tile only when
  it draws the tile. gpui loads a picture up to 128 MB from the disk and up to 32 MB from a server. If a picture does not
  load, the icon of the kind shows.
- The grid scrolls in a container with a set height. If the page scrolls instead, the keys scroll the page.
- A `FileTile` alone is a stop for Tab. Enter and Space open it, and its checkbox and its grip are stops too.

### Hover card

- It is a `Popover` that opens by itself: 600 ms after the pointer comes, and immediately on the keyboard focus. The web
  waits on the focus too.
- The trigger is one element, and the content is a function that runs only while the card is open.
- Escape closes only the card, not a dialog around it. The card stays closed until the pointer or the focus comes back.
- Tab does not go into the card, and a finger does not open it, as on the web.

### Chat messages

- The text is a `MarkdownView`.
- A file is a picture, a card, or a player that the app draws (`ChatFile::audio`, `ChatFile::video`).
- A person can move a file with a `drag` to a place in the window that accepts it. The pointer or the keys of the grip
  move it.
- A file with a `path` on this computer can go to another program, on macOS and on Linux under Wayland. Under X11 or on
  Windows, gpui sends no file out. The web gives an address, and the other program fetches the file.

### Assistant reply

- The app controls the stage. `thinking` says what the stage waits for.
- The text is a `MarkdownView`. The reasoning folds when the answer starts.
- The library has no voice. `speak` takes the app's own button, such as `SpeakButton` of `sokkel-gpui-media`. If a
  reading already exists, it is an `AudioPlayer` among the children. The web fetches and plays the reading itself.

### Schema view

- A type that contains itself is closed at the start, and a person opens it one level at a time. A schema opens to a
  maximum of 32 levels. After 500 lines, no more fields open without a press. The web has no such limits.
- Of an object with more than 200 fields, the first 200 show, and a button shows 200 more. A list of values stops after
  100, and a value or a pattern after 300 characters, with an ellipsis.
- The words of a type, such as `array of Order`, are the same as in the code editor. They are always English, as on the
  web.
- A screen reader hears each field as one item with its level. On a phone, a finger can press beside the chevron.

### Questionnaire

- The app makes a `QuestionnaireState` from its `Question`s and keeps it. The part draws the full questionnaire, where an
  app of the web puts it together from its pieces.
- Skip shows only for a question that is not `required`. The progress shows if there is more than one question.
- `on_submit` gives an answer for each question. The part stays as it is, so the app removes it or shows the result.
- `refuse` shows why the app does not accept an answer. The person cannot continue before the answer changes.
- Skip also empties the text field. On the web, the text stays there, but it is not an answer.
- A `disabled` question shows its answer and never stops the person. On the web, the questionnaire goes past it.
- The progress is `Step 2 of 3`, and a missing answer is `Choose a value` or `Enter a value`. sokkel-design has no words
  for these in a questionnaire. `missing` sets other words for a question.

### Diff view

- A copy of its lines has no signs, and does not have the lines that a fold hides.
- If the changed middle has more than four million pairs of lines, the view shows one removed block and one added block.
- The view cuts a line at 2,000 characters.
- `diff_lines`, `fold_diff` and `diff_counts` give the lines without a part.
