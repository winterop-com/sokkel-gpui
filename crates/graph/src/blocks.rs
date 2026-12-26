//! The kinds of step for a pipeline, as in a palette or a picker.

use gpui::SharedString;
use sokkel_gpui::{ChipTone, DragData, Icon};

/// A kind of step for a pipeline, as in a palette or a picker.
#[derive(Clone, Debug)]
pub struct PipelineBlock {
    /// The key of the block, in the code font. A step from this block has this kind.
    pub kind: SharedString,
    /// A title for people. Without it, the title is the kind.
    pub name: Option<SharedString>,
    pub description: Option<SharedString>,
    /// The id of the group of the block in the list.
    pub group: SharedString,
    pub icon: Option<Icon>,
    /// A short word at the end of the row, such as the type of the block, in the tone of a chip.
    pub badge: Option<BlockBadge>,
    /// Other words by which a search finds the block.
    pub keywords: Vec<SharedString>,
}

impl PipelineBlock {
    pub fn new(kind: impl Into<SharedString>, group: impl Into<SharedString>) -> Self {
        Self {
            kind: kind.into(),
            name: None,
            description: None,
            group: group.into(),
            icon: None,
            badge: None,
            keywords: Vec::new(),
        }
    }

    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn badge(mut self, badge: BlockBadge) -> Self {
        self.badge = Some(badge);
        self
    }

    pub fn keywords(mut self, words: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.keywords.extend(words.into_iter().map(Into::into));
        self
    }

    /// The name of the block, or its kind when it has no name.
    pub fn title(&self) -> &SharedString {
        self.named().unwrap_or(&self.kind)
    }

    pub(crate) fn drag(&self) -> DragData {
        DragData::new(BLOCK_DRAG, self.kind.clone(), self.title().clone()).icon(self.icon)
    }

    pub(crate) fn named(&self) -> Option<&SharedString> {
        self.name.as_ref().filter(|name| !name.is_empty())
    }

    /// The badge. It is `None` when there is no badge or the badge is empty.
    pub fn shown_badge(&self) -> Option<&BlockBadge> {
        self.badge.as_ref().filter(|badge| !badge.label.is_empty())
    }
}

/// The badge of a block: its words in the tone of a chip, and its text on hover.
#[derive(Clone, Debug)]
pub struct BlockBadge {
    pub label: SharedString,
    pub tone: ChipTone,
    pub title: Option<SharedString>,
}

impl BlockBadge {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            tone: ChipTone::Neutral,
            title: None,
        }
    }

    pub fn tone(mut self, tone: ChipTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }
}

/// A heading for a group of blocks. The groups are in the given order.
#[derive(Clone, Debug)]
pub struct BlockGroup {
    pub id: SharedString,
    pub label: SharedString,
}

impl BlockGroup {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

/// The kind of the [`DragData`] of a block from a palette, which has the block's own kind as its
/// id. When the user drops one on a canvas whose editing accepts dropped items, the canvas reports
/// [`crate::GraphEvent::DropItem`].
pub const BLOCK_DRAG: &str = "block";

/// Whether a block matches the typed text. Every word must be in its kind, name, description, badge
/// or keywords.
pub fn block_matches(block: &PipelineBlock, query: &str) -> bool {
    let lowered = query.trim().to_lowercase();
    let words: Vec<&str> = lowered.split_whitespace().collect();
    if words.is_empty() {
        return true;
    }
    let mut text = vec![
        block.kind.as_ref(),
        block.name.as_deref().unwrap_or_default(),
        block.description.as_deref().unwrap_or_default(),
        block.shown_badge().map_or("", |badge| badge.label.as_ref()),
    ];
    text.extend(block.keywords.iter().map(AsRef::<str>::as_ref));
    let text = text.join(" ").to_lowercase();
    words.iter().all(|word| text.contains(word))
}

/// The blocks that match a query, in their groups in the order of `groups`. Each block is its index
/// in `blocks`. A group without a match is not included. Blocks of a group that is not in `groups`
/// are last, below the id of the group.
pub fn group_blocks(blocks: &[PipelineBlock], groups: &[BlockGroup], query: &str) -> Vec<(BlockGroup, Vec<usize>)> {
    let mut groups = groups.to_vec();
    for block in blocks {
        if !groups.iter().any(|group| group.id == block.group) {
            groups.push(BlockGroup::new(block.group.clone(), block.group.clone()));
        }
    }
    groups
        .into_iter()
        .map(|group| {
            let inside = blocks
                .iter()
                .enumerate()
                .filter(|(_, block)| block.group == group.id && block_matches(block, query))
                .map(|(k, _)| k)
                .collect::<Vec<_>>();
            (group, inside)
        })
        .filter(|(_, inside)| !inside.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_typed_must_be_found() {
        let block = PipelineBlock::new("transform", "shape").description("Reshapes records with a script.");
        assert!(block_matches(&block, ""));
        assert!(block_matches(&block, "TRANS script"));
        assert!(!block_matches(&block, "trans upload"));
    }

    #[test]
    fn groups_keep_their_order_and_leave_out_the_empty() {
        let blocks = [
            PipelineBlock::new("upload", "write"),
            PipelineBlock::new("fetch", "read"),
            PipelineBlock::new("notify", "write"),
        ];
        let groups = [
            BlockGroup::new("read", "Read"),
            BlockGroup::new("shape", "Shape"),
            BlockGroup::new("write", "Write"),
        ];
        let listed = group_blocks(&blocks, &groups, "");
        let ids: Vec<(&str, Vec<usize>)> = listed.iter().map(|(g, b)| (g.id.as_ref(), b.clone())).collect();
        assert_eq!(ids, vec![("read", vec![1]), ("write", vec![0, 2])]);
        let listed = group_blocks(&blocks, &groups[..1], "");
        let last = listed
            .last()
            .map(|(group, inside)| (group.label.as_ref(), inside.clone()));
        assert_eq!(last, Some(("write", vec![0, 2])), "a group nobody listed is not lost");
    }
}
