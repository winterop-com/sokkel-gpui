# Scene

`crates/scene` (`sokkel-gpui-scene`): a 3D viewport of the objects of an app, and the controls over it.

- scene-canvas: built (`SceneCanvas`, `SceneObject`, `SceneShape`, `SceneTransform`, `SceneHandle`).
  - A finger does not turn the camera, because gpui reports no finger on a desktop. The mouse, the wheel, the pinch of a
    trackpad and the keys turn it.
  - The handles are those of three.js. An axis has its arrow, or its box, at both ends, and its line to one of them.
    The middle handle moves an object across the view or scales all of it. A plane handle moves or scales the object
    along two axes. The handle under the pointer highlights itself and the axes that it uses.
  - If a person drags an object by its middle, the scale depends on how far the pointer moved up and to the right.
    In three.js, the scale is divided by the distance of the press from the middle, so it jumps when that distance is
    almost zero.
  - The words for a computer without a GPU have no picture of their own. They are in the place where `failed` has its
    words.
  - If the GPU has no memory for a picture, the canvas shows the same words. It tries again when its size changes.
- viewport-overlay: built (`ViewportOverlay`, `ViewportPlacement`).
- axis-gizmo: built (`AxisGizmo`).
- transform-tools: built (`TransformTools`, `SceneTool`).
- transform-space: built (`TransformSpace`).

## How the scene is drawn

gpui does not give an app its GPU device or a texture of that device. On macOS it has `Window::paint_surface`, but that
accepts only a video buffer in 420 YpCbCr. This format has color at half the size, so the thin colored lines of the grid
would smear. It also gives nothing for Linux or Windows.

For this reason, the crate opens its own device with wgpu when it draws the first canvas. The wgpu version is the one
that gpui has in the lock file. The crate draws the scene off screen with four samples a pixel, reads the picture back
and paints it as a `RenderImage`. It draws again only when the camera, the objects, the size or the theme changes. It then
drops the previous picture from gpui's atlas. The handles are gpui paths over the picture, so a hover does not draw a
new picture.

We measured these times on an Apple M4, in a release build, headless. The canvas was 1200 x 800 at two pixels a point
(2400 x 1600):

- to draw the scene and read it back: 2.4 ms (0.9 ms at 1200 x 800 pixels)
- a full frame with a new picture, including gpui's upload of it: 6.3 ms
- a frame that keeps the picture: 0.2 ms

`cargo test -p sokkel-gpui-scene --release -- --ignored --nocapture` measures the first time again.
`cargo test -p sokkel-gpui-scene --release --test turn_time` measures the other two. The time to show the frame on a
screen is not included.
