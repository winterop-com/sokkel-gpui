# Scene

`crates/scene` (`sokkel-gpui-scene`): a 3D viewport of an app's objects, and what stands over it.

- scene-canvas: built (`SceneCanvas`, `SceneObject`, `SceneShape`, `SceneTransform`, `SceneHandle`).
  - A finger does not turn the camera, as gpui tells of none on a desktop; the mouse, the wheel, a trackpad's pinch and
    the keys do.
  - The handles are three.js's: an axis has its arrow, or its box, at both ends, and its line to one of them; the middle
    moves an object across the view or scales it whole, and a plane moves it, or scales it, along two axes. The handle
    under the pointer lights the axes it works along with it.
  - Dragged by its middle, an object scales with how far the pointer has gone up and to the right, where three.js divides
    by how far from the middle the press was, which jumps where that is next to nothing.
  - The words for a computer without a GPU have no picture of their own; they stand where `failed` has its words.
- viewport-overlay: built (`ViewportOverlay`, `ViewportPlacement`).
- axis-gizmo: built (`AxisGizmo`).
- transform-tools: built (`TransformTools`, `SceneTool`).
- transform-space: built (`TransformSpace`).

## How the scene is drawn

gpui lends an app neither its GPU device nor a texture of it. On macOS it has `Window::paint_surface`, but that takes
only a video buffer in 420 YpCbCr: color at half the size, so the grid's thin colored lines would smear, and nothing for
Linux or Windows.

So the crate opens a device of its own with wgpu, the version gpui itself has in the lock file, at the first canvas drawn.
It draws the scene off screen with four samples a pixel, reads the picture back and paints it as a `RenderImage`. It
draws again only when the camera, the objects, the size or the theme has changed; the picture before is dropped from
gpui's atlas. The handles are gpui paths over the picture, so a hover draws no new one.

Measured on an Apple M4, release build, headless, a canvas of 1200 x 800 at two pixels a point (2400 x 1600):

- drawing the scene and reading it back: 2.4 ms (0.9 ms at 1200 x 800 pixels);
- a whole frame with a new picture, gpui's upload of it included: 6.3 ms;
- a frame that keeps the picture: 0.2 ms.

`cargo test -p sokkel-gpui-scene --release -- --ignored --nocapture` measures the first again, and
`cargo test -p sokkel-gpui-scene --release --test turn_time` the other two. Showing the frame on a screen is not in them.
