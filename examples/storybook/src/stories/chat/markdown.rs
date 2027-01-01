use std::rc::Rc;

use gpui::{AnyView, App, Context, Modifiers, ScrollHandle, SharedString, Window, div, point, prelude::*, px};
use sokkel_gpui::mentions::MentionPerson;
use sokkel_gpui::{
    Button, CodeBlock, CodeLanguage, CodeText, ContentsEntry, MarkdownFrontmatter, MarkdownInlineCode, MarkdownScale,
    MarkdownView, TableOfContents, TextRole, col, icons, markdown_headings, row, scroll_state,
};

use crate::{Story, page, shelf, still};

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

const FORMULAS: &str = r"The share that fails is $p = \frac{n_\text{failed}}{n}$, so a run of $k$ steps is done with \
$(1 - p)^k$, about **one in three** of the nights that $\color{red}{p}$ is over a tenth.

$$
\bar{t} = \frac{1}{n} \sum_{i=1}^{n} t_i \qquad \sigma = \sqrt{\frac{1}{n - 1} \sum_{i=1}^{n} (t_i - \bar{t})^2}
$$

$$
\begin{pmatrix} a & b \\ c & d \end{pmatrix}^{-1} = \frac{1}{ad - bc} \begin{pmatrix} d & -b \\ -c & a \end{pmatrix}
$$

| Step | Time |
|:--|--:|
| Fetch | $\mathcal{O}(n \log n)$ |
| Merge | $\int_0^T \lambda(t)\,dt \le \hat{\beta}$ |

Where $\alpha \in \mathbb{R}$; one that is not a formula, $\frac{1$, is its source, and a price of $5 or $10 is words.

$$
\left\lceil \frac{a_1 + a_2 + a_3 + a_4 + a_5 + a_6 + a_7 + a_8 + a_9 + a_{10} + a_{11} + a_{12} + a_{13}}{2} \right\rceil
$$";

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

const SCRIPT: &str = "from decimal import Decimal\n\nLIMIT = 1_000\n\n@dataclass(frozen=True)\nclass Order(Row):\n    \
    amount: float = 0.0\n\n    def total(self, *rows: int, key=None) -> Decimal:\n        \"\"\"The rows that count.\"\"\"\n        \
    if not rows and key is not None:\n            raise ValueError(f\"no {key!r} in {len(rows):>3} rows\\n\")\n        \
    return sum(row.amount for row in rows)  # all of them";

const MARKUP: &str = "<!DOCTYPE html>\n<!-- the day's runs -->\n<main class=\"wide\" hidden data-count=3>\n  <h1>Runs \
    &amp; jobs</h1>\n  <tide-chart href='/runs?state=failed'></tide-chart>\n  <script>const runs = 3</script>\n</main>";

const TIDES: &str = "//! The tides of the harbor.\nuse std::time::Duration;\n\n/// How long a lock waits.\n#[derive(Debug, Clone)]\n\
    pub struct Lock<'a> {\n    name: &'a str,\n    wait: Duration,\n}\n\nimpl Lock<'_> {\n    pub fn open(&self, level: f64) -> bool \
    {\n        let high = level > 2.5;\n        println!(\"{} is {high}\", self.name);\n        high && MAX_LEVEL > 3\n    }\n}";

const RUNS: &str = "export async function runs(state: RunState = 'failed') {\n    // the newest come first\n    const \
    answer = await fetch(`/runs?state=${state}`)\n    return answer.ok ? ((await answer.json()) as Run[]) : null\n}";

const SETTINGS: &str =
    "# the night's jobs\n[nightly-export]\nhour = 2\nretry = true\nstations = [\"harbor\", \"juniper\"]";

const CHANGE: &str = "diff --git a/jobs.toml b/jobs.toml\n--- a/jobs.toml\n+++ b/jobs.toml\n@@ -2,3 +2,3 @@ [nightly-export]\n\x20hour = 2\n\
    -retry = false\n+retry = true";

/// Languages that are only colored: by their name, and one by the name of its file.
fn source_languages(_: &mut Window, cx: &mut App) -> AnyView {
    let named = |name| CodeLanguage::named(name).unwrap_or_default();
    still(cx, move |_, _| {
        col()
            .w(px(528.0))
            .gap(px(16.0))
            .child(CodeBlock::new("rust", TIDES).language(named("rust")).title("lock.rs"))
            .child(
                CodeBlock::new("typescript", RUNS)
                    .language(named("ts"))
                    .title("runs.ts"),
            )
            .child(
                CodeBlock::new("toml", SETTINGS)
                    .language(CodeLanguage::for_file("jobs.toml", SETTINGS).unwrap_or_default())
                    .title("jobs.toml"),
            )
            .child(
                CodeBlock::new("diff", CHANGE)
                    .language(named("diff"))
                    .title("The change"),
            )
    })
}

fn languages(_: &mut Window, cx: &mut App) -> AnyView {
    still(cx, |_, _| {
        col()
            .w(px(528.0))
            .gap(px(16.0))
            .child(
                CodeBlock::new("python", SCRIPT)
                    .language(CodeLanguage::Python)
                    .title("orders.py"),
            )
            .child(
                CodeBlock::new("html", MARKUP)
                    .language(CodeLanguage::Html)
                    .title("runs.html"),
            )
    })
}

const WATCH: &str = "# Night watch\n\nThe harbor keeps one person awake from ten to six.\n\n## Before the watch\n\n\
    Read the day's note and look at the tide.\n\nWind over 14 m/s is called in at once.\n\n## Rounds\n\nWalk the quay \
    every second hour, from the crane to the gate.\n\nNote the lamps that are out.\n\nA round takes forty \
    minutes.\n\n### The outer breakwater\n\nOnly in calm weather, and never alone.\n\n## After it\n\nWrite the \
    note, and hand the keys over in person.\n\nSleep.\n\nCome back at ten.";

/// A page beside its contents, which mark the heading that is read.
struct Watch {
    scroll: ScrollHandle,
    active: Option<SharedString>,
}

impl Render for Watch {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entries = markdown_headings(WATCH).into_iter();
        let entries = entries.map(|heading| ContentsEntry::new(heading.id, heading.text, heading.level));
        let text = MarkdownView::new("watch", WATCH)
            .scrolls(&self.scroll)
            .on_active_heading(
                3,
                cx.listener(|this, active: &SharedString, _, cx| {
                    this.active = Some(active.clone());
                    cx.notify();
                }),
            );
        page_of(
            TableOfContents::new("contents", entries).active(self.active.clone()),
            div()
                .id("page")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .child(text),
        )
    }
}

fn page_of(contents: impl IntoElement, text: impl IntoElement) -> gpui::Div {
    page().child(
        row()
            .items_start()
            .gap(px(32.0))
            .child(div().flex_1().min_w_0().h(px(260.0)).child(text))
            .child(div().w(px(200.0)).child(contents)),
    )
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
        Story::new("Markdown", "Formulas", (496.0, 456.0), |_, cx| {
            still(cx, |_, _| {
                div().w(px(448.0)).child(MarkdownView::new("formulas", FORMULAS))
            })
        })
        .act("selected", |s| {
            s.drag(point(px(200.0), px(30.0)), point(px(300.0), px(80.0)))
        })
        .act("block", |s| {
            s.drag(point(px(200.0), px(30.0)), point(px(300.0), px(170.0)))
        }),
        Story::new("Markdown", "Rest", (496.0, 660.0), rest),
        Story::new("Code", "Blocks", (496.0, 470.0), code).act("copy", |s| s.hover("Copy")),
        Story::new("Code", "Languages", (576.0, 620.0), languages),
        Story::new("Code", "Source languages", (576.0, 1008.0), source_languages),
        Story::new("Markdown", "Contents", (640.0, 310.0), |_, cx| {
            cx.new(|_| Watch {
                scroll: ScrollHandle::new(),
                active: None,
            })
            .into()
        })
        .act("scrolled", |s| {
            s.scroll(
                point(px(100.0), px(100.0)),
                point(px(0.0), px(-190.0)),
                Modifiers::default(),
            )
        })
        .light_only(),
    ]
}
