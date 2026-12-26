# Graph

`crates/graph` (`sokkel-gpui-graph`) follows sokkel-ui's graph package. The contract has no part for it, so
`make coverage` counts nothing on this page.

| sokkel-ui | Here | What differs |
|:--|:--|:--|
| `RunGraph` | `RunGraph`, `RunStep` | |
| `PipelineGraph` | `PipelineGraph`, `PipelineStep` | `GraphEditing` controls the edits. It gives the app each gesture as a `GraphEvent`. |
| `GraphCanvas` | `GraphCanvas`, `GraphNode`, `GraphLink` | The same options through `GraphOptioned`. |
| `GraphViewButtons` | `GraphViewButtons`, `GraphControls`, `GraphControlButton` | The app makes the controls and gives them to the canvas and the buttons. A canvas takes the app's own buttons through `extra_buttons`. The hover text of a button is its name, or the words of `GraphViewHints`, given as `hints` or as a canvas's `view_hints`. |
| `GraphToolbar`, `GraphLayoutMenu` | the same, `GraphToolbarButton` | |
| `GraphOverlay`, `GraphNotice` | the same, `GraphAnchor` | |
| `BlockPicker`, `BlockPalette` | the same, `PipelineBlock`, `BlockGroup` | |
| `useGraphHistory` | `GraphHistory` | The app holds it and gives it the keys. |
| `NetworkGraph` | `NetworkGraph`, `NetworkNode`, `NetworkLink`, `NetworkLayout` | The layout is by stress, or live by forces. |
| `DependencyGraph` | `DependencyGraph`, `LineageNode` | |
| `StateMachine` | `StateMachine`, `MachineState`, `MachineTransition` | |
| `MiniGraph` | `MiniGraph`, `MiniGraphStep` | |

- This crate calculates the layout of a graph itself, and does not use elk. The longest path sets the ranks, and edges
  have right-angled steps.
  - The order in a rank and the bends can differ from the web's.
  - The layout is ready immediately, so nothing moves after the first frame.
  - If long edges would go past very many ranks, the longest of them go from box to box.
- A network of more than 60 nodes calculates its layout on another thread. It shows its background for a moment, then
  its dots.
- The edges of an editor are in the tab order, each after the step that it leaves.
  - Enter selects an edge, and Delete removes it.
  - C on a step draws a connection from it. The arrow keys or Tab go to the other end, Enter connects, and Escape
    cancels.
  - No message in sokkel-design tells the reader about this key, so the app must do that.
- `wrap_width` cuts a long graph into rows of a set width, and `wrap_to_canvas` into rows of the canvas width. The
  layout is calculated again only when the canvas changes its size by a step.
- When the pointer is on a box, one tooltip gives all the hints of the box, with one line for each. The web gives each
  word its own tooltip.
- If a canvas is too low for the column of view buttons, the buttons are in a row. The web cuts the column off.
- A first fit keeps boxes away from the corner with the view buttons. The web draws the buttons over the boxes.
- With a layout by stress, nodes with no link are in a row below the others. With a layout by forces, they stay where
  the forces put them. Forces always place a separate part of more than 1,500 nodes.
- With a layout by forces, the names of the dots move away from each other when the network cools. The web leaves the names
  where the forces put them, and sometimes one name covers another.
