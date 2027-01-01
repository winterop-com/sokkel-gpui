//! The parts for text and conversation: Markdown, code, composers, emoji and calls.

mod answer_column;
mod assistant_reply;
mod bubble;
mod call_bar;
mod call_stage;
mod call_tile;
mod channel_header;
mod channel_list;
mod chat_message;
pub(crate) mod code;
mod code_block;
mod code_editor;
mod comment_thread;
mod composer;
mod composer_files;
mod confirm_card;
mod conversation;
mod conversation_history;
mod diff_view;
mod edit_preview;
mod emoji_picker;
mod formula;
mod markdown;
mod message_composer;
mod page_text;
mod questionnaire;
mod reaction_bar;
mod reasoning;
pub(crate) mod rich_text;
mod tool_calls;
mod trace;
mod usage_line;
mod writing;

pub use answer_column::{AnswerColumn, AnswerStage};
pub use assistant_reply::{AssistantReply, ReplyLayout, ReplyStage};
pub use bubble::{Bubble, BubbleTone};
pub use call_bar::{CallBar, CallBarMenu, CallDevices};
pub use call_stage::CallStage;
pub use call_tile::CallTile;
pub use channel_header::{ChannelHeader, ChatPerson};
pub use channel_list::{ChannelEntry, ChannelList, ChannelPlace, ChannelSection};
pub use chat_message::{ChatDay, ChatEdit, ChatFile, ChatMessage, ChatNewDivider, ChatThread, ChatTyping};
pub use code::{
    CodeLanguage, CodeTag, CodeToken, CustomLanguage, MarkTone, SchemaFormat, SchemaIssue, SchemaIssueKind,
    SourceLanguage, YamlVersion, regex, set_schema_formats,
};
pub use code_block::{CodeBlock, CodeText, CopyButton};
pub use code_editor::{
    ActiveLine, CodeCompletion, CodeEditor, CodeEditorEvent, CodeEditorState, CodeMark, CodeProblem, CodeSize,
    CodeVariant, CompletionKind, MarkPlace, SharedDocument, SharedDocumentChange, json_schema_2020_12,
};
pub use comment_thread::{CommentComposer, CommentThread, ThreadComment};
pub use composer::{Composer, ComposerContext, ComposerLayout, Dictation, DictationAsk, DictationProblem};
pub use composer_files::ComposerAttachment;
pub use confirm_card::{ConfirmCard, ConfirmLook, ConfirmState};
pub use conversation::{Conversation, ConversationStart, ThreadView};
pub use conversation_history::{ConversationEntry, ConversationHistory};
pub use diff_view::{DiffKind, DiffLine, DiffRow, DiffView, diff_counts, diff_lines, fold_diff};
pub use edit_preview::{EditPreview, EditPreviewView};
pub use emoji_picker::{EmojiMemory, EmojiPicker, EmojiPickerPopover, PickedEmoji};
pub use markdown::{
    MarkdownFrontmatter, MarkdownHeading, MarkdownInlineCode, MarkdownNote, MarkdownScale, MarkdownUrlUse,
    MarkdownView, frontmatter_properties, heading_id, markdown_embeds, markdown_headings, markdown_section,
    split_frontmatter,
};
pub use message_composer::{
    FenceLanguage, MessageComposer, MessageComposerAction, MessageComposerMode, MessageDraft, MessageSchedule,
    fence_languages,
};
pub use questionnaire::{Question, QuestionAnswer, QuestionChoice, QuestionKeys, Questionnaire, QuestionnaireState};
pub use reaction_bar::{QUICK_REACTIONS, ReactionBar, ReactionChips, ReactionPopover};
pub use tool_calls::{ToolCall, ToolCalls, ToolStatus};
pub use usage_line::UsageLine;
pub(crate) use writing::touch_typing;
pub use writing::{ComposerMentions, ComposerState};

use gpui::{App, FocusHandle, KeyDownEvent, Window};

/// Left and Right through a row of controls, stopping at its first and its last.
fn walk(controls: Vec<FocusHandle>) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static {
    move |event, window, cx| {
        let Some(at) = controls.iter().position(|control| control.is_focused(window)) else {
            return;
        };
        let to = match event.keystroke.key.as_str() {
            "left" => at.saturating_sub(1),
            "right" => (at + 1).min(controls.len() - 1),
            _ => return,
        };
        cx.stop_propagation();
        window.focus(&controls[to], cx);
    }
}
