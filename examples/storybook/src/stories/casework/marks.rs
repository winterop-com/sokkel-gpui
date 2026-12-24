//! A picture with boxes over it, chosen and drawn.

use std::sync::Arc;
use std::time::Duration;

use gpui::{Context, Image, ImageFormat, ImageSource, Render, SharedString, Window, div, point, prelude::*, px};
use sokkel_gpui::{ImageAnnotations, ImageBox, ImageLightbox, ImageRect};

use crate::{Story, page, still};

/// A quay seen from above, with two vessels along it.
const QUAY: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 960 600">
<rect width="960" height="600" fill="#28495c"/><rect width="960" height="220" fill="#8d8a80"/>
<g fill="#b9b4a4"><rect x="80" y="40" width="180" height="90"/><rect x="330" y="60" width="240" height="70"/></g>
<rect x="150" y="236" width="300" height="60" rx="30" fill="#d8d3c4"/>
<rect x="560" y="244" width="200" height="46" rx="23" fill="#b4543f"/></svg>"##;

struct Marked {
    boxes: Vec<ImageBox>,
    active: Option<SharedString>,
}

impl Marked {
    fn new() -> Self {
        let marked = |id: &'static str, [x, y, w, h]: [f32; 4]| ImageBox::new(id, ImageRect::new(x, y, w, h));
        Self {
            boxes: vec![
                marked("1", [0.14, 0.37, 0.35, 0.14])
                    .label(Some("Vessel".into()))
                    .confidence(Some(0.94)),
                marked("2", [0.57, 0.38, 0.24, 0.13]).label(Some("Vessel".into())),
            ],
            active: Some("1".into()),
        }
    }
}

fn quay() -> ImageSource {
    Arc::new(Image::from_bytes(ImageFormat::Svg, QUAY.into())).into()
}

impl Render for Marked {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let picture = ImageAnnotations::new("quay", quay(), "The quay from above", self.boxes.iter().cloned())
            .numbered()
            .active(self.active.clone())
            .on_active(cx.listener(|this, id: &Option<SharedString>, _, _| this.active = id.clone()))
            .on_draw(cx.listener(|this, rect: &ImageRect, _, _| {
                let id = SharedString::from((this.boxes.len() + 1).to_string());
                this.boxes.push(ImageBox::new(id.clone(), *rect));
                this.active = Some(id);
            }));
        page().child(div().w(px(480.0)).child(picture))
    }
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Image annotations", "Boxes", (528.0, 348.0), |_, cx| {
            cx.new(|_| Marked::new()).into()
        })
        .act("drawn", |stage| {
            stage.drag(point(px(60.0), px(50.0)), point(px(160.0), px(100.0)));
        }),
        Story::new("Image annotations", "In a lightbox", (720.0, 480.0), |_, cx| {
            still(cx, |_, _| {
                let picture = ImageLightbox::new("quay", quay(), "The quay from above")
                    .fill()
                    .boxes(Marked::new().boxes)
                    .numbered();
                page().child(div().w(px(320.0)).child(picture))
            })
        })
        .light_only()
        .act("open", |stage| {
            stage.click("Open the image full screen: The quay from above");
            stage.advance(Duration::from_secs(1));
        }),
    ]
}
