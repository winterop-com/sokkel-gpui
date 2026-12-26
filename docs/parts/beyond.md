# Beyond the contract

What sokkel-ui's packages hold that sokkel-design has no part for.

| What | State |
|:--|:--|
| dhis2 | Built (`sokkel-gpui-dhis2`: the languages `dhis2-expression` and `dhis2-rule` with the names a server knows, and the health checks as data). As in sokkel-ui, the crate colors an expression only: the words offered, the findings and what a word means come from the app, through the editor's `complete`, `marks` and `describe`; nothing formats an expression. What judges an answer by its check is in `sokkel-gpui-tracking`, whose `Check` the app makes from this data, as add-ons do not know each other. |
| fhir | Built (`sokkel-gpui-fhir`: the languages `fhirpath` and `cql`). As in sokkel-ui, the crate colors only; words offered and findings come from the app, and nothing formats a program. |
| tracking | Built (`sokkel-gpui-tracking`), read and simulated as sokkel-ui does, its simulations giving the same feeds for the same seed. A position is (latitude, longitude), as the map takes it. Readers leave the affiliation to the app, which sets it on the tracks; `AisDecoder::classify` does it as they come. `SourceEngine` is an entity the app polls. One entity serves every window, so there is no snapshot to hand from one to another. `FeedRequest`, behind the `http` feature, asks with the client the app gives gpui, under this crate's name or the app's and with nothing of the person, and reads how many requests the server says are left, when the answer expires and when it was last changed; `SourceEngine::set_checks` changes what a source is asked while it runs; `Feed`s name each public feed's address, owner, license and shortest interval. Not there: a live AIS stream, which is a socket of the app's own that feeds `AisDecoder` its lines. |

## Parts

Built from sokkel-ui's own code because an app needed them. `make coverage` does not count them: one that gets a
spec moves to its family's page. Their stories stand in `runs/`, `notes/`, `records/`, `status/`, `mail/`,
`casework/`, `calendar/`, `chat/`, and for the last ones `base/`, `forms/`, `frame/`, `values/` and `data/`, under `examples/storybook/src/stories/`.

| Part | sokkel-ui | What differs |
|:--|:--|:--|
| `LogView` | `LogView` | |
| `Timeline` | `Timeline` | |
| `InlineEdit`, `InlineValue` | `InlineEdit` | |
| `SavedViews` | `SavedViews` | |
| `SignIn`, `FlowLines` | `SignIn` | sokkel-design has no spec for it. `identifier(SignInIdentifier::Email)` is the web's `identifier="email"`: what is no address is not sent, and as no browser says so here, the field does, in sign-up's words. It looks nothing up and keeps nothing itself: `on_server` tells the app an address once typing pauses and `probe` takes the answer, `SignInValues::kept_user` is the username to keep and `SignInState::recall` puts it back, `on_brand_width` tells the width dragged. |
| `StreetRoute` | `StreetRoute` | Given to `SignIn::art`, as `FlowLines` is. A seed is the same city as on the web. The web's other two, `LevelBars` and `Contours`, are not built. |
| `AccountMenu` | `AccountMenu` | |
| `RelativeTime` | `RelativeTime` | English only: sokkel-design has no message for "3 min. ago" (`freshness.*` is worded otherwise). It counts from `now(cx)`, which `set_now` holds still in a test. |
| `ThemePicker` | `ThemePicker` | `.settings(cx)` gives the rows of a settings section. |
| `Empty` | `Empty` | |
| `MetaLine` | `MetaLine` | In two sizes and two inks: a header's facts, `sm()` and `strong()`. |
| `Columns` | `Columns` | `Columns::new` goes by the window and `Columns::fitting` by its own box, whose width it knows a frame later. They are as tall as each other, or with `align_start()` as what each holds. `fields()` is the web's row of fields with `inRow`: the labels share a row and the descriptions theirs, known a frame later, as gpui has no subgrid. |
| `ControlField` | `Field` | For a control without a field of its own, such as `Segmented`. |
| `Sparkline` | `Sparkline` | In `sokkel-gpui-charts`; the stat panel draws its own with it. |
| `DueText` | `DueText` | Always in the muted ink where it is not toned. |
| `QuickAdd` | `QuickAdd` | The app holds the text in an `InputState`, and says `adding` and `refused` itself where the web awaits a promise. |
| `NotFound` | `NotFound` | |
| `TextLink`, `LinkedText` | `TextLink` | `LinkedText` is a sentence with links among its words, which in the web are elements in the text; its `external` ones have the mark too. No dotted `data` variant: gpui draws no dotted underline. |
| `Inspector`, `InspectorSection` | `Inspector`, `InspectorSection` | `full()` stands it under its list on a phone. |
| `DetailSheet`, `SourceSheet` | `DetailSheet`, `SourceSheet` | Drawn while open, as a `Dialog` is. The chips and the actions of the head are both `item`s of one line. |
| `FormBar` | `FormBar` | A page has one, which the shell draws under what scrolls. |
| `SaveBar` | `SaveBar` | A `FormBar`, so a page has one of the two; `in_panel` is the panel inset. |
| `FoldingRail` | `FoldingRail` | |
| `ExampleList` | `ExampleList` | No tabs. |
| `ApiPlayground` | `ApiPlayground` | The app holds the builder in an `ApiPlaygroundState`. |
| `ActivityList`, `ActivityButton`, `ActivityMenu` | the same | Its items are `ActivityItem`s of plain words, acted on by a button (`action`) or a link (`link`). `read_all_label` names its button for all of them otherwise. `ActivityMenu` takes the list itself. |
| `appearance_commands` | `appearanceCommands` | The look's commands for the palette. |
| `Search` | `Search` | `ask` answers with a task, which a later question drops. |
| `SearchResults` | `SearchResults` | The app holds the words in an `InputState` and says how the answer stands with `answer`. `count_facets` and `filter_groups` do the narrowing for both. |
| `SplitPane` | `SplitPane` | On a phone the panes share the height they are given: they do not grow with the page. A pane not shown is not drawn. What is drawn in a pane reads which one stands alone with `split_alone`, the web's `useSplitPane`. |
| `EditPreview` | `EditPreview` | `.edit_label` for an editor that is no text |
| `DocumentTabs` | `DocumentTabs` | |
| `PaneHeader` | `PaneHeader` | |
| `WindowedPane`, `WindowedPaneButton` | `WindowedPane`, `WindowedPaneButton` | The content is made for the place it is drawn in, so two editors over one `SharedDocument` stand in the pane and in its window. `fullscreen` gives its window the whole screen, and `close_label` and `away_words` say what opening it is for. No button that sticks and no inset frame. |
| `BarList` | `BarList` | Its bars are `BarItem`s. |
| `MiniMonth` | `MiniMonth` | |
| `WeekGrid`, `WorkingHours` | `WeekGrid` | Its events are moments and its days those of `.zone(..)`, the app's without one; a change comes back as a `CalendarChange` with the event's id. The second zone is given as a `Zone`, its hours those at noon of the first day. |
| `MonthGrid` | `MonthGrid` | As `WeekGrid`. |
| `DayAgenda` | `DayAgenda` | It draws a day as `Agenda` does, without its head. |
| `DayStrip` | `DayStrip` | |
| `EventDetails`, `EventPerson` | `EventDetails` | |
| `ToolbarTitle` | `ToolbarTitle` | `level(1)` is the web's `as="h1"`. `Toolbar::title` stands one in the items' room, as the web's `itemsLead` can. |
| `ConsequenceList` | `ConsequenceList` | |
| `TableOfContents` | `TableOfContents` | The app says which heading is `active`, and scrolls in `on_jump`. `MarkdownView::on_active_heading` tells it which one is read as the page scrolls, as the web's `useActiveHeading` does. |
| `Item` | `Item` | Two sizes. |
| `TagChips` | `TagChips` | |
| `marked_words` | `Highlight` | Marks each word of a query; `marked_text` marks the query as one. |
| `wiki_links_in`, `tags_in`, `mentions_of` | `wikiLinksIn`, `tagsIn`, `mentionsOf` | Positions are bytes, as elsewhere in Rust. |
| `Split` | `Split` | |
| `ListRow`, `ListRows` | `ListRow`, `ListRows` | |
| `CheckList`, `CheckItem`, `CheckVerdict`, `check_tree`, `worst_verdict` | `CheckList`, `Check`, `CheckStatus`, `checkTree`, `worstStatus` | Named so as not to be taken for `sokkel-gpui-tracking`'s `Check` and `CheckStatus`. |
| `PersonRow` | `PersonRow` | |
| `ChipBar` | `ChipBar` | Its arrows page at once, where the web scrolls smoothly. |
| `UptimeBar`, `format_uptime`, `overall_uptime` | `UptimeBar`, `formatUptime`, `overallUptime` | |
| `DateTimeField` | `DateTimeField` | Its value is the wall clock's words, `2026-11-18T09:00`, with `:30` after them once it takes `seconds`; the list of times is without them; `instant` takes and gives a moment in a zone. |
| `KpiRow` | `KpiRow` | In `sokkel-gpui-charts`. `scroll_on_phone` has it scroll sideways on a phone, the web's `phone="scroll"`. |
| `MessageRow` | `MessageRow` | `DragData::ids` carries a whole selection. |
| `StarButton` | `StarButton` | |
| `SelectionBar` | `SelectionBar` | |
| `AttachmentList` | `AttachmentList` | A sound's player comes from the app, as `sokkel-gpui-media`'s stands above the core. |
| `FilePreview` | `FilePreview` | No PDF: gpui has no viewer for one. |
| `ImageLightbox` | `ImageLightbox` | |
| `AddressInput` | `AddressInput` | |
| `InlineField` | `InlineField` | The app gives the control's focus handle, which a press on the label goes to. |
| `FileField` | `FileField` | Small, unless told to be a `zone`, which takes a `description` and its types as they are said (`kinds`); with room for one file, one brought takes the place of the one held. It takes no photo: gpui reaches no camera, and a desktop has no picker that does. The app holds the files: `on_add` tells of those within the limits. |
| `FileList`, `order_files` | `FileList`, `sortFiles` | A list only, without the grid of icons. A row of more than a file is a type of the app's that is `Filed`. |
| `ImageAnnotations` | `ImageAnnotations` | |
| `LoadingBar` | `LoadingBar` | |
| `Waveform` | the primitive `waveform` | In `sokkel-gpui-media`. It is a picture only, without a bar's press, and `active` does nothing on the web either. |
| `DownloadButton` | `DownloadButton` | |
| `Callout` | `Callout` | |
| `ChannelList` | `ChannelList` | `Shell::channels` stands it beside the rail, and with it in the drawer of a phone. |
| `ChannelHeader` | `ChannelHeader` | |
| `Conversation`, `ConversationStart`, `ThreadView` | `Conversation`, `ConversationStart`, `ThreadView` | A `ThreadView` scrolls with the side panel it stands in. |
| `ChatMessage`, `ChatDay`, `ChatNewDivider`, `ChatTyping` | `ChatMessage`, `ChatDay`, `ChatNewDivider`, `ChatTyping` | The text is a `MarkdownView`. A file is a picture, a card, or a player the app draws (`ChatFile::audio`, `ChatFile::video`). One with a `drag` goes to a place in the window that takes it, by the pointer or by its grip's keys; one with a `path` on this computer goes to another program, on macOS and on Linux under Wayland: gpui sends no file out under X11 or on Windows. The web gives an address for the other program to fetch. |
| `ProfileRow` | `ProfileRow` | |
| `PromptDialog` | `PromptDialog` | Drawn while open. The app says `busy` and `failed` itself where the web awaits a promise. |
| `Tabs` | the primitive `tabs` | Its line look only, laid across. The app draws what the shown tab holds. |
| `CommentThread`, `ThreadComment`, `CommentComposer` | `CommentThread`, `CommentComposer` | The app gives the comments as a tree and hears each change by the comment's id. |
| `ShowMore` | `ShowMore` | Its text is plain words. |
| `AssistantReply`, `ReplyStage`, `ReplyLayout` | `AssistantReply` | The stage is the app's, `thinking` says what it waits for. Its text is a `MarkdownView`, its reasoning folds shut once the answer begins. The library has no voice: `speak` takes the app's own button, such as `SpeakButton` of `sokkel-gpui-media`, and a reading already made is a player among the children, where the web fetches and plays it itself. |
| `ToolCalls`, `ToolCall`, `ToolStatus` | `ToolCalls` | A payload is drawn up to 32 KB or 400 lines, an ellipsis after it. |
| `ConfirmCard`, `ConfirmState`, `ConfirmLook` | `ConfirmCard` | The app hears Approve or Deny and says what became of it (`state`). |
| `AnswerColumn`, `AnswerStage` | `AnswerColumn` | |
| `UsageLine` | `UsageLine` | |
| `ConversationHistory`, `ConversationEntry` | `ConversationHistory` | |
| `Bubble`, `BubbleTone` | The primitive `bubble` | No tail and no reactions of its own. |
| `Sheet` | The primitive `sheet` | From the left or the right, as wide as the primitive's `sm`. |
| `ProgressBar` | The primitive `progress` | |
| `LazyColumn` | None | Rows of any height by their keys, inside a scrolled box: those in view are drawn, and the heights of the rest are kept. For a conversation whose last answer streams. What a row held itself, such as a fold opened, is forgotten once it is out of view. |
| `DiffView` | `DiffView` | Its lines are copied without their signs, and without the lines a fold hides. Past four million pairs of lines the changed middle is shown as one block taken out and one put in, and a line is cut at 2,000 characters. `diff_lines`, `fold_diff` and `diff_counts` give the lines without a part. |
| `AppBar` | `AppBar` | It takes a `TopBar` as it is, for a page without a shell, and its children lie over the bar, as a `LoadingBar` along its edge. In a window without a title bar it drags the window and leaves room for the system's buttons. |
| `SplitButton` | `SplitButton` | The ways are the `MenuItem`s of a `Menu`; the web's choices (`value`) are `MenuItem::radio`s, which have no line of detail. A shut one says its reason on both halves. A toolbar's split item is one. |
| `SchemeToggle` | `SchemeToggle` | It turns the look every part reads; `on_change` is for keeping it. |
| `StatusServer` | `StatusServer` | Its states are the server menu's, `ServerState`. |
| `TypedConfirmDialog` | `TypedConfirmDialog` | Drawn while open, as a `Dialog` is. The app says `busy` itself where the web awaits a promise, and the dialog holds meanwhile, as any busy `Dialog` does. |
| `SecretReveal` | `SecretReveal` | |
| `AnsiText`, `parse_ansi`, `strip_ansi`, `AnsiStyle` | `AnsiText`, `parseAnsi`, `stripAnsi` | In a line it is an element of its own, so it stands beside other words and does not wrap as one of them. |
| `CodeField`, `normalize_code`, `code_problem` | `CodeField`, `normalizeCode`, `codeProblem` | |
| `CronField`, `Cron` | `CronField`, `parseCron`, `nextRuns`, `describeCron` | The zone is a `Zone`, `zone(cx)` without one; its name is said, or `zone_label`. `runs(None)` counts them here, `runs_pending` is the web's `runs="pending"`. |
| `StepIndicator`, `Step` | `StepIndicator` | `vertical()` is the web's `orientation`. |
| `WizardDialog` | `WizardDialog` | Its children are the step shown, drawn by the app from `on_current_change`. `after` is a step that comes when it has finished, with actions of its own. |
| `PeopleFilter`, `FilterPerson` | `PeopleFilter` | One not chosen is washed in the page's ground, where the web fades it: gpui fades each layer by itself, and the letters would show under a picture. |
| `DropZone`, `DroppedFiles` | `DropZone` | The limits are the file field's `FileLimits`; what is refused comes with its reason beside what is taken. Nothing is blurred under it. |
| `UploadTray`, `Upload`, `UploadState` | `UploadTray` | The app places it, in a corner of its page. |
