//! The layers of a map in a panel beside it, as `MapLayerList` of sokkel-ui, and its basemaps as
//! tiles, as `BasemapGallery`.

use std::rc::Rc;

use gpui::{AnyElement, App, Div, ElementId, Role, SharedString, Stateful, Window, div, prelude::*, px, relative};
use sokkel_gpui::numbers::percent;
use sokkel_gpui::{
    ControlSize, IconButton, Outline, Slider, SwatchOption, SwatchPicker, TextExt, TextRole, Tokens, Weight, col,
    icons, ring, row, tokens, word,
};

use crate::Basemap;
use crate::control::Heard;

/// One layer in the panel.
pub struct MapLayerItem {
    id: SharedString,
    name: SharedString,
    description: Option<SharedString>,
    visible: bool,
    opacity: f32,
    legend: Option<AnyElement>,
}

impl MapLayerItem {
    /// A layer that shows, with full opacity.
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            description: None,
            visible: true,
            opacity: 1.0,
            legend: None,
        }
    }

    /// A line below the name, such as the period or the source.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// The opacity of the layer, from 0 to 1.
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    /// The key of the layer while it shows, usually a [`MapLegend`](crate::MapLegend) without a
    /// frame.
    pub fn legend(mut self, legend: impl IntoElement) -> Self {
        self.legend = Some(legend.into_any_element());
        self
    }
}

/// Whether a layer shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerShown {
    pub id: SharedString,
    pub visible: bool,
}

/// The opacity of a layer, from 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerOpacity {
    pub id: SharedString,
    pub opacity: f32,
}

/// The basemap in the last card of the panel.
pub struct BasemapItem {
    basemaps: Vec<Basemap>,
    value: SharedString,
    visible: bool,
    opacity: f32,
    change: Option<Heard<SharedString>>,
    show: Option<Heard<bool>>,
    fade: Option<Heard<f32>>,
}

impl BasemapItem {
    /// The basemaps to choose from, and the id of the current one.
    pub fn new(basemaps: impl IntoIterator<Item = Basemap>, value: impl Into<SharedString>) -> Self {
        Self {
            basemaps: basemaps.into_iter().collect(),
            value: value.into(),
            visible: true,
            opacity: 1.0,
            change: None,
            show: None,
            fade: None,
        }
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    /// Called with the id of the chosen basemap.
    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    pub fn on_visible_change(mut self, change: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.show = Some(Rc::new(change));
        self
    }

    pub fn on_opacity_change(mut self, change: impl Fn(&f32, &mut Window, &mut App) + 'static) -> Self {
        self.fade = Some(Rc::new(change));
        self
    }
}

/// The layers of the map as cards, with the top layer first. Each card has the name of the layer, a
/// button that shows or hides it, its legend and its opacity. The card of the basemap is last.
#[derive(IntoElement)]
pub struct MapLayerList {
    id: ElementId,
    layers: Vec<MapLayerItem>,
    basemap: Option<BasemapItem>,
    show: Option<Heard<LayerShown>>,
    fade: Option<Heard<LayerOpacity>>,
}

impl MapLayerList {
    pub fn new(id: impl Into<ElementId>, layers: impl IntoIterator<Item = MapLayerItem>) -> Self {
        Self {
            id: id.into(),
            layers: layers.into_iter().collect(),
            basemap: None,
            show: None,
            fade: None,
        }
    }

    pub fn basemap(mut self, basemap: BasemapItem) -> Self {
        self.basemap = Some(basemap);
        self
    }

    pub fn on_visible_change(mut self, change: impl Fn(&LayerShown, &mut Window, &mut App) + 'static) -> Self {
        self.show = Some(Rc::new(change));
        self
    }

    pub fn on_opacity_change(mut self, change: impl Fn(&LayerOpacity, &mut Window, &mut App) + 'static) -> Self {
        self.fade = Some(Rc::new(change));
        self
    }
}

/// What a card's button and slider do.
struct Card {
    name: SharedString,
    description: Option<SharedString>,
    visible: bool,
    opacity: f32,
    show: Heard<bool>,
    fade: Heard<f32>,
}

impl Card {
    /// The card, `inside` between its head and its opacity.
    fn render(self, id: SharedString, inside: Option<AnyElement>, t: &Tokens, cx: &App) -> Stateful<Div> {
        let muted = t.color("muted-foreground");
        let radius = t.radius("surface");
        let (visible, opacity) = (self.visible, self.opacity.clamp(0.0, 1.0));
        let (icon, says) = if visible {
            (icons::EYE, word(cx, "mapLayerList.hide"))
        } else {
            (icons::EYE_OFF, word(cx, "mapLayerList.show"))
        };
        let (show, fade) = (self.show, self.fade);
        let toggle = IconButton::new("visible", icon, format!("{says}: {}", self.name))
            .size(ControlSize::Xs)
            .ink(muted)
            .tooltip(says)
            .on_click(move |_, window, cx| show(&!visible, window, cx));
        let label = word(cx, "mapLayerList.opacity");
        let written = percent(f64::from(opacity), cx);
        div()
            .id(id)
            .role(Role::Region)
            .aria_label(self.name.clone())
            .relative()
            .rounded(radius)
            .bg(t.color("card"))
            .text_color(t.color("card-foreground"))
            .px(px(12.0))
            .py(px(10.0))
            .child(ring(
                Outline {
                    color: t.color_at("foreground", 0.1),
                    width: px(1.0),
                    offset: px(0.0),
                },
                radius,
                px(0.0),
            ))
            .child(
                row()
                    .items_start()
                    .gap(px(8.0))
                    .child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .line_height(relative(1.375))
                            .child(
                                div()
                                    .text_role(t, TextRole::Sm)
                                    .line_height(relative(1.375))
                                    .weight(t, Weight::Medium)
                                    .child(self.name.clone()),
                            )
                            .children(self.description.map(|words| {
                                div()
                                    .text_role(t, TextRole::Xs)
                                    .line_height(relative(1.375))
                                    .text_color(muted)
                                    .child(words)
                            })),
                    )
                    .child(div().flex_none().mt(px(-2.0)).mr(px(-4.0)).child(toggle)),
            )
            .children(inside)
            .child(
                row()
                    .mt(px(10.0))
                    .pt(px(10.0))
                    .gap(px(12.0))
                    .border_t_1()
                    .border_color(t.color("border"))
                    .text_role(t, TextRole::Xs)
                    .text_color(muted)
                    .child(div().flex_none().child(label.clone()))
                    .child(
                        div().flex_1().min_w_0().child(
                            Slider::new("opacity", format!("{label}: {}", self.name))
                                .step(5.0)
                                .value(f64::from(opacity * 100.0).round())
                                .written(written.clone())
                                .disabled(!visible)
                                .on_change(move |to, window, cx| fade(&(*to as f32 / 100.0), window, cx)),
                        ),
                    )
                    .child(div().flex_none().w(px(36.0)).text_right().tabular().child(written)),
            )
    }
}

impl RenderOnce for MapLayerList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let (show, fade) = (self.show, self.fade);
        let layers: Vec<_> = self
            .layers
            .into_iter()
            .map(|layer| {
                let (id, show) = (layer.id.clone(), show.clone());
                let show = move |visible: &bool, window: &mut Window, cx: &mut App| {
                    if let Some(show) = &show {
                        let (id, visible) = (id.clone(), *visible);
                        show(&LayerShown { id, visible }, window, cx);
                    }
                };
                let (id, fade) = (layer.id.clone(), fade.clone());
                let fade = move |opacity: &f32, window: &mut Window, cx: &mut App| {
                    if let Some(fade) = &fade {
                        let (id, opacity) = (id.clone(), *opacity);
                        fade(&LayerOpacity { id, opacity }, window, cx);
                    }
                };
                let legend = layer.legend.filter(|_| layer.visible).map(|legend| {
                    div()
                        .mt(px(10.0))
                        .rounded(t.length("radius-md"))
                        .bg(t.color_at("muted", 0.5))
                        .px(px(10.0))
                        .py(px(8.0))
                        .child(legend)
                        .into_any_element()
                });
                let card = Card {
                    name: layer.name,
                    description: layer.description,
                    visible: layer.visible,
                    opacity: layer.opacity,
                    show: Rc::new(show),
                    fade: Rc::new(fade),
                };
                let hidden = !card.visible;
                card.render(layer.id, legend, &t, cx)
                    .when(hidden, |card| card.opacity(0.75))
            })
            .collect();
        let basemap = self.basemap.map(|one| {
            let name = word(cx, "mapLayerList.basemap");
            let mut gallery = BasemapGallery::new("gallery", one.basemaps)
                .label(name.clone())
                .value(one.value);
            gallery.change = one.change;
            let card = Card {
                name,
                description: None,
                visible: one.visible,
                opacity: one.opacity,
                show: one.show.unwrap_or_else(|| Rc::new(|_, _, _| {})),
                fade: one.fade.unwrap_or_else(|| Rc::new(|_, _, _| {})),
            };
            let gallery = div().mx(px(-4.0)).mt(px(8.0)).child(gallery);
            card.render("basemap".into(), Some(gallery.into_any_element()), &t, cx)
        });
        // a layer may have the basemap's own id
        let layers = col().id("layers").gap(px(8.0)).children(layers);
        col().id(self.id).w_full().gap(px(8.0)).child(layers).children(basemap)
    }
}

/// All basemaps as tiles with their names, three in a row, for a choice in a panel and not behind
/// the button of the map. The arrow keys go from one to the next and choose it.
#[derive(IntoElement)]
pub struct BasemapGallery {
    id: ElementId,
    label: Option<SharedString>,
    basemaps: Vec<Basemap>,
    value: SharedString,
    change: Option<Heard<SharedString>>,
}

impl BasemapGallery {
    pub fn new(id: impl Into<ElementId>, basemaps: impl IntoIterator<Item = Basemap>) -> Self {
        Self {
            id: id.into(),
            label: None,
            basemaps: basemaps.into_iter().collect(),
            value: SharedString::default(),
            change: None,
        }
    }

    /// The name of the choice. The default is "Basemap".
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The id of the current basemap.
    pub fn value(mut self, id: impl Into<SharedString>) -> Self {
        self.value = id.into();
        self
    }

    pub fn on_change(mut self, change: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for BasemapGallery {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let tiles = self.basemaps.into_iter();
        let tiles = tiles.map(|one| SwatchOption::new(one.id.clone(), one.name.clone(), one.look(&t)));
        let picker = SwatchPicker::new(self.id, self.label.unwrap_or_else(|| word(cx, "basemap.label")), tiles)
            .size(ControlSize::Sm)
            .columns(3)
            .value(self.value);
        match self.change {
            Some(change) => picker.on_change(move |id, window, cx| change(id, window, cx)),
            None => picker,
        }
    }
}
