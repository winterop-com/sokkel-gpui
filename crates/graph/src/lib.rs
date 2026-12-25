//! sokkel-ui's node graphs for gpui: a pipeline's steps, a run of them, and the canvas any graph
//! stands on, laid out in ranks and fitted, panned and zoomed.
//!
//! ```no_run
//! use sokkel_gpui_graph::{GraphFrame, GraphNodeWords, GraphOptioned, PipelineGraph, PipelineStep};
//!
//! let steps = [
//!     PipelineStep::new("fetch").kind("http"),
//!     PipelineStep::new("upload").name("Upload to storage").needs(["fetch"]),
//! ];
//! let graph = PipelineGraph::new("steps", steps)
//!     .frame(GraphFrame::Fitted)
//!     .label("nightly-export steps")
//!     .on_select(|step, _, _| println!("{step:?}"));
//! ```

mod blocks;
mod canvas;
mod controls;
mod cycles;
mod edge;
mod editing;
mod force;
mod ground;
mod handles;
mod history;
mod layout;
mod lineage;
mod machine;
mod mini;
mod network;
mod node;
mod overlay;
mod picker;
mod pipeline;
mod run;
mod stress;
mod toolbar;
mod view;
mod view_buttons;

pub use blocks::{BLOCK_DRAG, BlockBadge, BlockGroup, PipelineBlock, block_matches, group_blocks};
pub use canvas::{GraphCanvas, GraphFrame, GraphOptioned, GraphOptions};
pub use controls::GraphControls;
pub use cycles::{StepNeeds, cycle_path, would_cycle};
pub use edge::{EdgeMotion, EdgeTone, GraphLink, GraphRouting};
pub use editing::{GraphEdgeRef, GraphEditing, GraphEvent, GraphPointer};
pub use history::{GraphHistory, HistoryKey, history_key};
pub use layout::{GraphDirection, GraphSpacing, PlacedGraph, layout};
pub use lineage::{DependencyGraph, LineageNode};
pub use machine::{MachineState, MachineTransition, StateMachine};
pub use mini::{MiniAlign, MiniGraph, MiniGraphStep, MiniScale};
pub use network::{NetworkGraph, NetworkLayout, NetworkLink, NetworkNode};
pub use node::{BadgeTone, GraphBadge, GraphChip, GraphCount, GraphNode, GraphNodeWords, format_duration};
pub use overlay::{GraphAnchor, GraphNotice, GraphOverlay};
pub use picker::{BlockPalette, BlockPicker};
pub use pipeline::{PipelineGraph, PipelineStep, step_links};
pub use run::{RunGraph, RunStep, run_link};
pub use toolbar::{GraphLayoutChoice, GraphLayoutMenu, GraphToolbar, GraphToolbarButton};
pub use view::GraphView;
pub use view_buttons::{GraphControlButton, GraphViewButtons, GraphViewHints};
