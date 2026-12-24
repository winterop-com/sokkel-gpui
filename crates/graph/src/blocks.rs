//! The kinds of step a pipeline is built from, as a palette or a picker offers them.

use gpui::SharedString;
use sokkel_gpui::{ChipTone, DragData, Icon};

/// A kind of step a pipeline can be built from, as a palette or a picker offers it.
#[derive(Clone, Debug)]
pub struct PipelineBlock {
    /// The block's key, drawn in the code face: the kind a step made from it carries.
    pub kind: SharedString,
    /// A human title; without one, the kind is the title.
    pub name: Option<SharedString>,
    pub description: Option<SharedString>,
    /// The id of the group it is listed under.
    pub group: SharedString,
    pub icon: Option<Icon>,
    /// A short word at the row's end, such as what sort of block it is, in a chip's tone.
    pub badge: Option<BlockBadge>,
    /// Other words a search finds the block by.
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

    /// Its name, or else its kind.
    pub fn title(&self) -> &SharedString {
        self.named().unwrap_or(&self.kind)
    }

    pub(crate) fn drag(&self) -> DragData {
        DragData::new(BLOCK_DRAG, self.kind.clone(), self.title().clone()).icon(self.icon)
    }

    pub(crate) fn named(&self) -> Option<&SharedString> {
        self.name.as_ref().filter(|name| !name.is_empty())
    }

    /// The badge, or `None` for none or an empty one.
    pub fn shown_badge(&self) -> Option<&BlockBadge> {
        self.badge.as_ref().filter(|badge| !badge.label.is_empty())
    }
}

/// A block's badge: its words in a chip's tone, and what pointing at it says.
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

/// A heading blocks are listed under, in the order given.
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

/// The kind of the [`DragData`] a palette's block carries, its own kind as the id. A canvas whose
/// editing takes dropped items tells of [`crate::GraphEvent::DropItem`] when one is let go over it.
pub const BLOCK_DRAG: &str = "block";

/// Whether a block matches what was typed: every word found in its kind, name, description, badge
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

/// The blocks that match a query, under their groups in the groups' order; a group with none is
/// left out. Blocks of a group that is not listed come last, under the group's id. Each block is
/// given by its index in `blocks`.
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
