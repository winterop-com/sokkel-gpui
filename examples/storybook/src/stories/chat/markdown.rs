use std::rc::Rc;

use gpui::{AnyView, App, Window, div, point, prelude::*, px};
use sokkel_gpui::mentions::MentionPerson;
use sokkel_gpui::{
    Button, CodeBlock, CodeLanguage, CodeText, MarkdownFrontmatter, MarkdownInlineCode, MarkdownScale, MarkdownView,
    TextRole, col, icons, scroll_state,
};

use crate::{Story, shelf, still};

const REPLY: &str = "## Hand-over

@ada, the person on call keeps an eye on **Recent failures** and hands over at *09:00*, after `nightly-export` is \
done. ~~Mail it~~ Post it in #on-call, as [the plan](https://example.org/plan) and [[Retry a run#Steps]] say; \
[[Lost note]] is gone.

1. Read the log of the worker
2. Retry what ==failed overnight==
   - only `sync-inventory` and `send-digest`
   - never while **rebuild-index** runs
3. Write down what is left

- [x] Check that the scheduler is up
- [ ] Ask @grace about the disk of the worker

#### After that

Nothing until *Monday*.";

const BLOCKS: &str = "> [!NOTE] Before a rerun
> Read the log first. The export writes to `archive/`.

> [!WARNING]
> Never retry the sync while rebuild-index runs.

> [!TIP]- Retry from a step
> Folded until it is asked for.

| Job | Last run | Took |
|:--|:--|--:|
| `nightly-export` | Failed at upload after the archive refused a file of 2.4 GB | 4 m 12 s |
| sync-inventory | Done | 38 s |

```sh
# from the step that failed
tidevann runs retry nightly-export --from upload
```

> Hold the sync until the export is back.
>
> > Until Monday, at least.

![[Retry a run]]

---

$$
T = n \\cdot 2^{k}
$$";

const RUNBOOK: &str = "---
owner: ada
---
# Nightly runbook

What the person on call does when a nightly job fails, from the first page to the hand-over.

## Before you start

Open the runs list and filter it to the last night. Each failed run names its step and the line of its log.

- Check that the scheduler is up
- Check that the worker has room on its disk

## nightly-export

The export writes every project's records to the archive at 02:00. A failure at fetch is almost always the api \
being restarted: wait five minutes and retry[^retries].

### At upload

The archive refused the file. Look for a size limit in the log first, then for the disk[^disk][^retries].

## Hand-over

Write what is left in the hand-over note, with the run ids, before 09:00.

[^retries]: Set in the job's `retry` block; harbor's jobs keep the default.
[^disk]: The worker's, not the archive's.";

const HTML: &str =
    "Press <kbd>Ctrl</kbd> and <b>Retry</b>, then see <a href=\"https://example.org/runs\">the runs</a>.\
<script>alert(1)</script>

<ul><li><input type=\"checkbox\" checked disabled> Export paused</li><li><input type=\"checkbox\" disabled> Retry \
checked</li></ul>";

fn people() -> Rc<[MentionPerson]> {
    [
        MentionPerson::new("ada", "Ada Berg"),
        MentionPerson::new("grace", "Grace Holm"),
    ]
    .into()
}

fn reply(_: &mut Window, cx: &mut App) -> AnyView {
    still(cx, |_, _| {
        div().w(px(448.0)).child(
            MarkdownView::new("reply", REPLY)
                .mentions(people(), Some("ada".into()))
                .links(|note| note != "Lost note")
                .on_open(|_, _, _| {})
                .on_tag(|_, _, _| {})
                .on_mention(|_, _, _| {}),
        )
    })
}

fn blocks(_: &mut Window, cx: &mut App) -> AnyView {
    still(cx, |_, _| {
        div().w(px(448.0)).child(
            MarkdownView::new("blocks", BLOCKS)
                .links(|_| true)
                .embed(|_| Some("Pick the step that failed, then press **Retry**.".into())),
        )
    })
}

fn document(line: Option<usize>, frontmatter: MarkdownFrontmatter, cx: &mut App) -> AnyView {
    still(cx, move |window, cx| {
        let scroll = scroll_state("page", window, cx);
        div()
            .id("page")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .child(
                MarkdownView::new("runbook", RUNBOOK)
                    .scale(MarkdownScale::Document)
                    .frontmatter(frontmatter)
                    .measure()
                    .line(line)
                    .scrolls(&scroll),
            )
    })
}

fn rest(_: &mut Window, cx: &mut App) -> AnyView {
    still(cx, |window, cx| {
        col()
            .w(px(448.0))
            .gap(px(20.0))
            .child(shelf("HTML as typed, and allowed", window, cx))
            .child(MarkdownView::new("typed", HTML.lines().next().unwrap_or_default().to_owned()))
            .child(MarkdownView::new("allowed", HTML).allow_html())
            .child(shelf("A part, and more on its way", window, cx))
            .child(
                MarkdownView::new(
                    "streaming",
                    "The last night's runs:\n\n<!-- part:runs -->\n\nRetry them from their failed step, then\n\n- read \
                     the log\n- write down what is left in the",
                )
                .part("runs", |_, _| {
                    Button::new("runs", "Open 3 runs").outline().icon(icons::LIST_CHECKS)
                })
                .streaming(true, true),
            )
            .child(shelf("Held to the app's rules, and a search's words", window, cx))
            .child(
                MarkdownView::new(
                    "held",
                    "Run `tidevann runs retry` after [the fix](https://example.org/fix), not [a mail](mailto:ops@example.org). \
                     ![Runs by state](https://example.org/runs.svg)",
                )
                .images(false)
                .link_schemes(&["https"])
                .inline_code(MarkdownInlineCode::Wash)
                .highlight("runs"),
            )
            .child(MarkdownView::new("inline", "**nightly-export** failed at `upload`, *twice*").inline(TextRole::Help, "muted-foreground"))
    })
}

fn code(_: &mut Window, cx: &mut App) -> AnyView {
    still(cx, |window, cx| {
        col()
            .w(px(448.0))
            .gap(px(16.0))
            .child(
                CodeBlock::new(
                    "pipeline",
                    "name: nightly-export\nschedule: \"0 2 * * *\"  # every night\nsteps:\n  - id: fetch\n    retries: 2\n    when: true",
                )
                .language(CodeLanguage::Yaml)
                .title("pipeline.yaml")
                .line_numbers(1),
            )
            .child(
                CodeBlock::new(
                    "query",
                    "select job, count(*) as failed from runs where state = 'failed' group by job order by failed desc limit 10",
                )
                .language(CodeLanguage::Sql),
            )
            .child(
                CodeBlock::new("error", "upload: the archive refused the file\n  size 2.4 GB is over the limit of 2 GB")
                    .small()
                    .critical(),
            )
            .child(shelf("With no frame", window, cx))
            .child(CodeText::new("bare", ".runs[] | select(.state == \"failed\") | {job, took}").language(CodeLanguage::Jq))
            .child(
                CodeText::new("json", "{\"job\": \"send-digest\", \"tries\": 2, \"ok\": null}")
                    .language(CodeLanguage::Json)
                    .role(TextRole::Xs),
            )
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Markdown", "Reply", (496.0, 470.0), reply)
            .act("link", |s| s.hover("the plan"))
            .act("focus", |s| s.keys("tab tab tab"))
            .act("selected", |s| {
                s.drag(point(px(100.0), px(80.0)), point(px(300.0), px(190.0)))
            }),
        Story::new("Markdown", "Blocks", (496.0, 720.0), blocks).act("unfolded", |s| s.click("Retry from a step")),
        Story::new("Markdown", "Document", (700.0, 640.0), |_, cx| {
            document(None, MarkdownFrontmatter::Show, cx)
        }),
        Story::new("Markdown", "At a line", (560.0, 300.0), |_, cx| {
            document(Some(20), MarkdownFrontmatter::Hide, cx)
        })
        .act("footnote", |s| s.click("1"))
        .light_only(),
        Story::new("Markdown", "Rest", (496.0, 660.0), rest),
        Story::new("Code", "Blocks", (496.0, 470.0), code).act("copy", |s| s.hover("Copy")),
    ]
}
