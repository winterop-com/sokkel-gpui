//! A project opened: the media bin, the preview with its transport and the inspector over the
//! timeline, in panes that dock. Every change is a step of undo and is saved a moment later.

mod bin;
pub mod export_dialog;
mod inspector;
mod preview;

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{AnyElement, App, Context, SharedString, Task, Window, div, prelude::*, px};
use sokkel_gpui::{
    ControlSize, Crumb, DragData, Icon, IconButton, PageHeader, Shortcut, Toast, ToastKind, ToolbarItem, TopBar, col,
    icons, listen, now, word,
};
use sokkel_gpui_dock::{
    DockBottomSpan, DockLayout, DockLayoutInput, DockLayoutValue, DockPaneInput, DockPanel, DockSide, dock_layout,
};
use sokkel_gpui_media::{
    CLIP_ZOOM_MAX, CLIP_ZOOM_MIN, ClipChange, ClipDelete, ClipDrop, ClipSplit, ClipTimeline, ClipTrackChange,
    TimelineClip, TimelineTrack, clip_zoom_step,
};

use crate::app::{Asking, Cut, Hand};
use crate::export::NOTHING;
use crate::history::History;
use crate::media::{Source, source_of};
use crate::model::{Clip, ClipIds, Edit, FPS, TrackKind, placed_length};
use crate::playback::Playback;
use crate::sound;
use export_dialog::Export;
use inspector::Fields;
use preview::Preview;

/// How long the edit waits after the last change before it is saved.
const SAVE_AFTER: Duration = Duration::from_millis(600);

/// What a new title says.
const TITLE: &str = "A new title";

/// The kind a card of the bin is dragged as; its id is the source's.
const MEDIA: &str = "media";

/// The project that is open.
pub struct Editor {
    /// The project's id.
    pub id: String,
    pub history: History,
    /// The edit as it was last saved, and the wait before the next time.
    saved: Arc<Edit>,
    saving: Option<Task<()>>,
    pub selected: Vec<SharedString>,
    pub playback: Playback,
    /// The moment the playhead's clock counts from.
    began: Instant,
    /// How wide a second is drawn; none fits the edit to the timeline, which `fit` follows.
    zoom: Option<f32>,
    fit: f32,
    /// What is heard as it plays, unless the mute button is pressed.
    pub sound: sound::Preview,
    muted: bool,
    preview: Preview,
    fields: Fields,
    pub export: Option<Export>,
}

impl Editor {
    pub fn edit(&self) -> &Arc<Edit> {
        self.history.edit()
    }

    /// The playhead's clock, in milliseconds.
    fn clock(&self, cx: &App) -> f64 {
        let now = cx.background_executor().now();
        now.duration_since(self.began).as_secs_f64() * 1000.0
    }

    /// Whether the playhead stands inside one of the chosen clips, or of any while none is.
    fn cuts(&self) -> bool {
        let at = self.playback.playhead;
        let mut clips = self.edit().clips.iter();
        clips.any(|clip| (self.selected.is_empty() || self.selected.contains(&clip.id)) && clip.holds(at))
    }

    fn pixels(&self) -> f32 {
        self.zoom.unwrap_or(self.fit)
    }
}

/// Where a source goes that is not dropped.
#[derive(Clone, Copy)]
enum Place {
    Playhead,
    /// After the last clip on its track.
    End,
}

impl Cut {
    /// Opens the project the address names, and saves and closes the one it left.
    pub fn follow_address(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.open_project().map(|project| project.id.clone());
        if self.editor.as_ref().map(|editor| &editor.id) != open.as_ref() {
            self.save_edit(cx);
            self.editor = None;
            let project = self.open_project().cloned();
            self.editor = project.map(|project| Editor {
                playback: Playback::new(project.edit.length(), self.prefs.looping),
                id: project.id,
                history: History::new(project.edit.clone()),
                saved: project.edit,
                saving: None,
                selected: Vec::new(),
                began: cx.background_executor().now(),
                zoom: None,
                fit: 40.0,
                sound: sound::Preview::new(cx),
                muted: false,
                preview: Preview::default(),
                fields: Fields::new(window, cx),
                export: None,
            });
        }
        if let Some(editor) = &mut self.editor {
            let (clock, edit) = (editor.clock(cx), editor.edit().clone());
            editor.playback.follow(edit.length(), self.prefs.looping, clock);
            editor
                .sound
                .follow(&mut editor.playback, &edit, editor.muted, clock, cx);
            if editor.playback.playing() {
                window.request_animation_frame();
            }
        }
    }

    /// Makes the edit after this one; changes under one `key` made in quick turn are one step.
    fn change(
        &mut self,
        key: Option<String>,
        cx: &mut Context<Self>,
        next: impl FnOnce(&Edit, &mut ClipIds) -> Option<Edit>,
    ) {
        self.ids.now = now(cx);
        if let Some(editor) = &mut self.editor {
            let next = next(editor.history.edit(), &mut self.ids);
            editor.history.apply(next, key, self.ids.now);
        }
        self.changed(cx);
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = &mut self.editor {
            editor.history.undo();
        }
        self.changed(cx);
    }

    fn redo(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = &mut self.editor {
            editor.history.redo();
        }
        self.changed(cx);
    }

    /// Lets go of clips that are gone, and saves the edit once it rests.
    fn changed(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else { return };
        let edit = editor.history.edit();
        editor.selected.retain(|id| edit.clip(id).is_some());
        editor.saving = (!Arc::ptr_eq(edit, &editor.saved)).then(|| {
            cx.spawn(async move |app, cx| {
                cx.background_executor().timer(SAVE_AFTER).await;
                app.update(cx, |app, cx| app.save_edit(cx)).ok();
            })
        });
        cx.notify();
    }

    /// Saves the open edit where it differs from what was saved.
    pub fn save_edit(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else { return };
        let edit = editor.history.edit().clone();
        if Arc::ptr_eq(&edit, &editor.saved) {
            return;
        }
        editor.saved = edit.clone();
        let now = now(cx);
        let saved = self.projects.update(&editor.id, |project| {
            (project.edit, project.updated) = (edit, now);
        });
        self.frame.follow(saved, cx);
        cx.notify();
    }

    pub fn select(&mut self, ids: Vec<SharedString>) {
        if let Some(editor) = &mut self.editor {
            editor.selected = ids;
        }
    }

    /// Adds a clip that `place` makes, and chooses it; says why not where there is no track for it.
    fn add(
        &mut self,
        kind: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        place: impl FnOnce(&Edit, &mut ClipIds) -> Option<(Edit, SharedString)>,
    ) {
        self.ids.now = now(cx);
        let Some(editor) = &self.editor else { return };
        match place(editor.edit(), &mut self.ids) {
            Some((next, id)) => {
                self.change(None, cx, |_, _| Some(next));
                self.select(vec![id]);
            }
            None => {
                Toast::new(format!("No unlocked {kind} track to place it on"))
                    .kind(ToastKind::Warning)
                    .show(window, cx);
            }
        }
    }

    fn add_source(&mut self, source: &Source, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        let playhead = self.playhead();
        let kind = if source.kind == TrackKind::Video {
            "picture"
        } else {
            "sound"
        };
        self.add(kind, window, cx, |edit, ids| {
            let at = match place {
                Place::Playhead => playhead,
                Place::End => edit.track_end(&edit.first_track(source.kind)?.id),
            };
            edit.add_source(source, at, ids)
        });
    }

    fn add_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (playhead, length) = (self.playhead(), self.prefs.title_length);
        self.add("title", window, cx, |edit, ids| {
            edit.add_title(playhead, TITLE, length, ids)
        });
    }

    fn drop_source(&mut self, drop: &ClipDrop, cx: &mut Context<Self>) {
        self.ids.now = now(cx);
        let Some(editor) = &self.editor else { return };
        let source = source_of(&drop.data.id);
        let placed = source.and_then(|source| editor.edit().drop_source(source, &drop.track, drop.at, &mut self.ids));
        if let Some((next, id)) = placed {
            self.change(None, cx, |_, _| Some(next));
            self.select(vec![id]);
        }
    }

    fn playhead(&self) -> f64 {
        self.editor.as_ref().map_or(0.0, |editor| editor.playback.playhead)
    }

    /// Cuts the chosen clips at the playhead, or every one under it while none is.
    fn split(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = &self.editor else { return };
        let (at, only) = (editor.playback.playhead, editor.selected.clone());
        self.change(None, cx, |edit, ids| edit.split_all(at, &only, ids));
    }

    fn remove(&mut self, ripple: bool, cx: &mut Context<Self>) {
        let chosen = self.editor.as_mut().map(|editor| std::mem::take(&mut editor.selected));
        if let Some(chosen) = chosen.filter(|chosen| !chosen.is_empty()) {
            self.change(None, cx, |edit, _| Some(edit.delete(&chosen, ripple)));
        }
    }

    /// Changes one field of a clip.
    fn patch(&mut self, id: &str, field: &str, cx: &mut Context<Self>, change: impl FnOnce(&mut Clip)) {
        self.change(Some(format!("{id}:{field}")), cx, |edit, _| {
            Some(edit.patch(id, change))
        });
    }

    /// Moves the playhead or plays, at the clock's time.
    fn play(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&mut Playback, f64)) {
        if let Some(editor) = &mut self.editor {
            let clock = editor.clock(cx);
            act(&mut editor.playback, clock);
        }
        cx.notify();
    }

    fn zoom_by(&mut self, steps: i32) {
        if let Some(editor) = &mut self.editor {
            editor.zoom = Some(clip_zoom_step(editor.pixels(), steps));
        }
    }

    fn zoom_to_fit(&mut self) {
        if let Some(editor) = &mut self.editor {
            editor.zoom = None;
        }
    }
}

/// A key of the editor's: what it does, and as whose the list of keys has it.
type Key = (
    &'static str,
    &'static str,
    &'static str,
    fn(&mut Cut, &mut Window, &mut Context<Cut>),
);

const PLAYBACK: &str = "Playback";
const EDITING: &str = "Editing";
const TIMELINE: &str = "Timeline";

const KEYS: [Key; 20] = [
    ("space", "Play or pause", PLAYBACK, |app, _, cx| {
        app.play(cx, Playback::toggle)
    }),
    ("l", "Play forward, faster on each press", PLAYBACK, |app, _, cx| {
        app.play(cx, Playback::forward);
    }),
    ("k", "Pause", PLAYBACK, |app, _, cx| {
        app.play(cx, |playback, _| playback.pause())
    }),
    ("j", "Play backward, faster on each press", PLAYBACK, |app, _, cx| {
        app.play(cx, Playback::backward);
    }),
    ("left", "A frame back", PLAYBACK, |app, _, cx| step(app, -1.0, cx)),
    ("right", "A frame on", PLAYBACK, |app, _, cx| step(app, 1.0, cx)),
    ("shift-left", "A second back", PLAYBACK, |app, _, cx| {
        step(app, -FPS, cx)
    }),
    ("shift-right", "A second on", PLAYBACK, |app, _, cx| step(app, FPS, cx)),
    ("home", "To the start", PLAYBACK, |app, _, cx| to_start(app, cx)),
    ("end", "To the end", PLAYBACK, |app, _, cx| to_end(app, cx)),
    ("mod-z", "Undo", EDITING, |app, _, cx| app.undo(cx)),
    ("mod-shift-z", "Redo", EDITING, |app, _, cx| app.redo(cx)),
    ("s", "Split at the playhead", EDITING, |app, _, cx| app.split(cx)),
    ("delete", "Delete", EDITING, |app, _, cx| {
        app.remove(app.prefs.ripple_by_default, cx)
    }),
    ("shift-delete", "Ripple delete", EDITING, |app, _, cx| {
        app.remove(true, cx)
    }),
    ("t", "Add a title at the playhead", EDITING, |app, window, cx| {
        app.add_title(window, cx)
    }),
    ("=", "Zoom in", TIMELINE, |app, _, _| app.zoom_by(1)),
    ("-", "Zoom out", TIMELINE, |app, _, _| app.zoom_by(-1)),
    ("0", "Fit the edit", TIMELINE, |app, _, _| app.zoom_to_fit()),
    ("escape", "Choose no clip", EDITING, |app, _, _| app.select(Vec::new())),
];

fn step(app: &mut Cut, frames: f64, cx: &mut Context<Cut>) {
    app.play(cx, |playback, _| playback.step(frames));
}

fn to_start(app: &mut Cut, cx: &mut Context<Cut>) {
    app.play(cx, |playback, clock| playback.seek(0.0, clock));
}

fn to_end(app: &mut Cut, cx: &mut Context<Cut>) {
    let end = app.editor.as_ref().map_or(0.0, |editor| editor.edit().length());
    app.play(cx, |playback, clock| playback.seek(end, clock));
}

fn keys(hand: &Hand) -> Vec<Shortcut> {
    let bound = KEYS.map(|(keys, label, group, act)| {
        let key = Shortcut::new(keys, hand.act(act)).label(label).group(group);
        // a step goes on while its key is held
        if keys.ends_with("left") || keys.ends_with("right") {
            key.repeats()
        } else {
            key
        }
    });
    // a Mac's delete key
    let back = hand.act(|app, _, cx| app.remove(app.prefs.ripple_by_default, cx));
    bound.into_iter().chain([Shortcut::new("backspace", back)]).collect()
}

/// A button in a pane's head.
fn tool(id: &'static str, icon: Icon, label: impl Into<SharedString>) -> IconButton {
    IconButton::new(id, icon, label).size(ControlSize::Xs)
}

fn timeline_tools(editor: &Editor, hand: &Hand, cx: &App) -> Vec<IconButton> {
    let none = editor.selected.is_empty();
    let pixels = editor.pixels();
    let press = |act: fn(&mut Cut, &mut Context<Cut>)| hand.press(move |app, _, cx| act(app, cx));
    vec![
        tool("split", icons::SCISSORS, "Split at the playhead")
            .disabled(!editor.cuts())
            .on_click(press(Cut::split)),
        tool("delete", icons::TRASH_2, "Delete")
            .disabled(none)
            .on_click(press(|app, cx| app.remove(app.prefs.ripple_by_default, cx))),
        tool("ripple", icons::LIST_X, "Ripple delete")
            .disabled(none)
            .on_click(press(|app, cx| app.remove(true, cx))),
        tool("zoom-out", icons::ZOOM_OUT, word(cx, "clipTimeline.zoomOut"))
            .disabled(pixels <= CLIP_ZOOM_MIN)
            .on_click(press(|app, _| app.zoom_by(-1))),
        tool("zoom-in", icons::ZOOM_IN, word(cx, "clipTimeline.zoomIn"))
            .disabled(pixels >= CLIP_ZOOM_MAX)
            .on_click(press(|app, _| app.zoom_by(1))),
        tool("zoom-fit", icons::MAXIMIZE_2, word(cx, "clipTimeline.zoomFit"))
            .disabled(editor.zoom.is_none())
            .on_click(press(|app, _| app.zoom_to_fit())),
    ]
}

/// A clip as the timeline draws it, a sound with its levels once they are made.
fn timeline_clip(clip: &Clip, app: &mut Cut, cx: &mut Context<Cut>) -> TimelineClip {
    let drawn = TimelineClip::new(
        clip.id.clone(),
        clip.track.clone(),
        clip.start,
        clip.duration,
        clip.title(),
    )
    .in_point(clip.in_point);
    let Some(source) = clip.source() else { return drawn };
    let drawn = drawn.source_duration(source.duration).color(source.color);
    let levels = match source.kind {
        TrackKind::Audio => app.stills.levels(source, cx),
        _ => None,
    };
    match levels {
        Some(levels) => drawn.waveform(levels),
        None => drawn,
    }
}

fn timeline(app: &mut Cut, edit: &Edit, hand: &Hand, cx: &mut Context<Cut>) -> Option<ClipTimeline> {
    let clips: Vec<TimelineClip> = edit.clips.iter().map(|clip| timeline_clip(clip, app, cx)).collect();
    let editor = app.editor.as_ref()?;
    let tracks = edit.tracks.iter().map(|track| {
        TimelineTrack::new(track.id.clone(), track.name.clone(), track.kind.on_timeline())
            .muted(track.muted)
            .locked(track.locked)
            .hidden(track.hidden)
    });
    let dragged = |data: &DragData| source_of(&data.id).filter(|_| data.kind == MEDIA);
    let timeline = ClipTimeline::new("clips", tracks.collect::<Vec<_>>(), clips)
        .duration((edit.length() + 5.0).max(30.0))
        .playhead(editor.playback.playhead)
        .selected(editor.selected.clone())
        .zoom(editor.zoom)
        .fps(FPS)
        .snap(app.prefs.snap)
        .accepts(move |data, track| dragged(data).is_some_and(|source| source.kind.on_timeline() == track.kind))
        .drop_duration(move |data| dragged(data).map(placed_length))
        .on_playhead_change(hand.hear(|app, to: &f64, _, cx| app.play(cx, |playback, clock| playback.seek(*to, clock))))
        .on_select(hand.hear(|app, ids: &[SharedString], _, _| app.select(ids.to_vec())))
        .on_clips_change(hand.hear(|app, changes: &[ClipChange], _, cx| {
            app.change(None, cx, |edit, _| edit.apply(changes));
        }))
        .on_split(hand.hear(|app, split: &ClipSplit, _, cx| {
            // several clips cut in one press are one step
            app.change(Some(format!("split:{}", split.at)), cx, |edit, ids| {
                edit.split(&split.id, split.at, ids).map(|(edit, _)| edit)
            });
        }))
        .on_delete(hand.hear(|app, gone: &ClipDelete, _, cx| {
            let ripple = gone.close_gap || app.prefs.ripple_by_default;
            app.change(None, cx, |edit, _| Some(edit.delete(&gone.ids, ripple)));
            app.select(Vec::new());
        }))
        .on_track_change(hand.hear(|app, turned: &ClipTrackChange, _, cx| {
            app.change(None, cx, |edit, _| Some(edit.turn_track(&turned.track, turned.change)));
        }))
        .on_drop(hand.hear(|app, drop: &ClipDrop, _, cx| app.drop_source(drop, cx)))
        .on_zoom_change(hand.hear(|app, to: &f32, _, _| {
            if let Some(editor) = &mut app.editor {
                editor.zoom = Some(*to);
            }
        }))
        .on_fit_change(hand.hear(|app, to: &f32, _, _| {
            if let Some(editor) = &mut app.editor {
                editor.fit = *to;
            }
        }));
    Some(timeline)
}

fn header(app: &Cut, editor: &Editor, hand: &Hand) -> Option<PageHeader> {
    let project = app.projects.get(&editor.id)?;
    let (rename, copy, delete) = (project.id.clone(), project.id.clone(), project.id.clone());
    let why = |can: bool, words: &'static str| (!can).then(|| SharedString::from(words));
    let undo = hand.act(|app, _, cx| app.undo(cx));
    let redo = hand.act(|app, _, cx| app.redo(cx));
    let items = [
        ToolbarItem::new("undo", "Undo", undo)
            .icon(icons::UNDO_2)
            .reason(why(editor.history.can_undo(), "Nothing to undo.")),
        ToolbarItem::new("redo", "Redo", redo)
            .icon(icons::REDO_2)
            .reason(why(editor.history.can_redo(), "Nothing to redo.")),
        ToolbarItem::new(
            "rename",
            "Rename",
            hand.act(move |app, window, cx| app.ask(Asking::Rename(rename.clone()), window, cx)),
        )
        .icon(icons::PENCIL_LINE),
        ToolbarItem::new(
            "duplicate",
            "Duplicate",
            hand.act(move |app, window, cx| app.duplicate(&copy, window, cx)),
        )
        .icon(icons::COPY),
        ToolbarItem::new(
            "delete-project",
            "Delete",
            hand.act(move |app, window, cx| app.ask(Asking::Delete(delete.clone()), window, cx)),
        )
        .icon(icons::TRASH_2)
        .destructive(),
    ];
    let export = ToolbarItem::new("export", "Export", hand.act(Cut::ask_export))
        .icon(icons::DOWNLOAD)
        .reason(why(!editor.edit().clips.is_empty(), NOTHING));
    Some(
        PageHeader::new("header", project.name.clone())
            .items(items)
            .primary(export),
    )
}

/// The bar over the editor, which has no rail beside it. Its first button folds the media.
pub fn top(app: &Cut, trail: Vec<Crumb>, hand: &Hand) -> TopBar {
    let layout = dock_layout(Some(&app.layout), &["media", "inspector", "timeline"]);
    let settings = hand.go("settings");
    TopBar::new("top")
        .sidebar(
            layout.is_open(DockSide::Left),
            hand.hear(move |app, open: &bool, _, _| app.layout = layout.with_open(DockSide::Left, *open).into()),
        )
        .trail(trail)
        .action(
            IconButton::new("settings", icons::SETTINGS_2, "Settings")
                .size(ControlSize::Sm)
                .on_click(move |_, window, cx| settings(window, cx)),
        )
}

/// The panes as the editor first has them: the media on the left, the inspector on the right and
/// the timeline across the foot, under both.
pub fn layout() -> DockLayoutInput {
    DockLayoutInput {
        left: Some(DockPaneInput::with(["media"]).size(320.0)),
        right: Some(DockPaneInput::with(["inspector"]).size(320.0)),
        bottom: Some(DockPaneInput::with(["timeline"]).size(360.0)),
        ..DockLayoutInput::default()
    }
}

pub fn draw(app: &mut Cut, hand: &Hand, window: &mut Window, cx: &mut Context<Cut>) -> Vec<AnyElement> {
    let Some(editor) = &app.editor else { return Vec::new() };
    listen("editor", keys(hand), window, cx);
    let edit = editor.edit().clone();
    let header = header(app, editor, hand);
    let tools = timeline_tools(editor, hand, cx);
    let clips = timeline(app, &edit, hand, cx);
    let bin = bin::draw(app, hand, window, cx);
    let inspector = inspector::draw(app, &edit, hand, window, cx);
    let inspector_tools = inspector::tools(app, hand);
    let preview = preview::draw(app, &edit, hand, window, cx);

    let title = tool("title", icons::TYPE, "Add a title at the playhead");
    let title = title.on_click(hand.press(|app, window, cx| app.add_title(window, cx)));
    let mut timeline = DockPanel::new("timeline", "Timeline")
        .icon(icons::CHART_GANTT)
        .content(col().size_full().p(px(8.0)).children(clips));
    for tool in tools {
        timeline = timeline.action(tool);
    }
    let mut chosen = DockPanel::new("inspector", "Inspector")
        .icon(icons::SLIDERS_HORIZONTAL)
        .content(inspector);
    for tool in inspector_tools {
        chosen = chosen.action(tool);
    }
    let panels = [
        DockPanel::new("media", "Media")
            .icon(icons::CLAPPERBOARD)
            .content(bin)
            .action(title),
        chosen,
        timeline,
    ];
    let dock = DockLayout::new("cut-editor", panels)
        .value(app.layout.clone())
        .on_change(hand.hear(|app, layout: &DockLayoutValue, _, _| app.layout = layout.into()))
        .toggle_outside([DockSide::Left])
        .bottom_span(DockBottomSpan::Full)
        .children(preview);
    let header = header.map(IntoElement::into_any_element);
    let dock = div().flex().flex_1().min_h_0().child(dock).into_any_element();
    header.into_iter().chain([dock]).collect()
}
