# Graph

`crates/graph` (`sokkel-gpui-graph`), after sokkel-ui's graph package. The contract has no part for it, so nothing
here is counted by `make coverage`.

| sokkel-ui | Here | What differs |
|:--|:--|:--|
| `RunGraph` | `RunGraph`, `RunStep` | |
| `PipelineGraph` | `PipelineGraph`, `PipelineStep` | Edited through `GraphEditing`, which tells the app each gesture as a `GraphEvent`. |
| `GraphCanvas` | `GraphCanvas`, `GraphNode`, `GraphLink` | The same options through `GraphOptioned`. |
| `GraphViewButtons` | `GraphViewButtons`, `GraphControls`, `GraphControlButton` | The app makes the controls and hands them to the canvas and the buttons. A canvas takes the app's own buttons through `extra_buttons`. What a button says on hover is its name, or the words of `GraphViewHints`, given as `hints` or as a canvas's `view_hints`. |
| `GraphToolbar`, `GraphLayoutMenu` | the same, `GraphToolbarButton` | |
| `GraphOverlay`, `GraphNotice` | the same, `GraphAnchor` | |
| `BlockPicker`, `BlockPalette` | the same, `PipelineBlock`, `BlockGroup` | |
| `useGraphHistory` | `GraphHistory` | The app holds it and gives it the keys. |
| `NetworkGraph` | `NetworkGraph`, `NetworkNode`, `NetworkLink`, `NetworkLayout` | Laid out by stress, or live by forces. |
| `DependencyGraph` | `DependencyGraph`, `LineageNode` | |
| `StateMachine` | `StateMachine`, `MachineState`, `MachineTransition` | |
| `MiniGraph` | `MiniGraph`, `MiniGraphStep` | |

- A graph is laid out here rather than by elk: ranks by the longest path, edges in right-angled steps. The order in a
  rank and the bends can differ from the web's. It is laid out at once, so nothing moves after the first frame. Where
  long edges would pass very many ranks, the longest of them run from box to box.
- A network of more than sixty nodes settles on another thread: it shows its ground for a moment, then its dots.
- An editor's edges are in the tab order, each after the step it leaves: Enter chooses one and Delete removes it. C on
  a step draws a connection from it: the arrows or Tab go to the other end, Enter connects and Escape leaves. No message
  in sokkel-design says so, so the app tells its readers of the key.
- A long graph is cut into rows of a width (`wrap_width`) or of the canvas's (`wrap_to_canvas`), laid out anew only when
  the canvas has grown or shrunk by a step.
- Pointing at a box says all its hints in one tooltip, a line each, where the web gives each word its own.
- On a canvas too low for the column of view buttons they stand in a row, where the web cuts the column off.
- A first fit leaves the corner with the view buttons clear of boxes, where the web draws the buttons over them.
- Laid out by stress, a network's nodes with no link stand in a row under the rest; by forces, where the forces leave
  them. A separate part of more than 1,500 nodes is placed by forces either way.
- Laid out by forces, the dots' names step off each other as the network cools. The web leaves them where the forces do,
  one over another at times.
