//! An item in the menu bar of macOS: an image, a short text, and what a press on it does.

use gpui::{App, Bounds, DisplayId, MenuItem, Pixels, SharedString, Size};

use super::Panel;

/// An image for a [`MenuBarItem`].
#[derive(Clone, Debug, PartialEq)]
pub struct MenuBarImage {
    bytes: Vec<u8>,
    size: Size<Pixels>,
    template: bool,
}

impl MenuBarImage {
    /// An SVG, a PNG or another image that macOS reads, drawn at `size`. The menu bar has space for
    /// a height of 22. An SVG is sharp on every screen.
    ///
    /// macOS draws it in the color of the menu bar and uses only its opacity. Call [`Self::colored`]
    /// for an image that keeps its own colors.
    pub fn new(bytes: impl Into<Vec<u8>>, size: Size<Pixels>) -> Self {
        Self {
            bytes: bytes.into(),
            size,
            template: true,
        }
    }

    /// Keeps the colors of the image. Use [`MenuBarItem::is_dark`] to select colors that are
    /// readable on the menu bar.
    pub fn colored(mut self) -> Self {
        self.template = false;
        self
    }
}

/// A rectangle on one of the screens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenPlace {
    /// Measured from the top left corner of the screen.
    pub bounds: Bounds<Pixels>,
    /// The screen, or the main one if it is not known.
    pub screen: Option<DisplayId>,
}

/// A press on a [`MenuBarItem`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuBarPress {
    /// Where the item is, for [`PanelPlace::Below`](super::PanelPlace::Below).
    pub place: ScreenPlace,
}

/// An item in the menu bar of macOS. The app keeps it, and the item goes away when the app drops it.
///
/// On other systems it does nothing, and [`MenuBarItem::place`] is `None`.
///
/// An app that has only this item and a [`Panel`](super::Panel) must stay open without a window.
/// Call `cx.set_quit_mode(QuitMode::Explicit)` after [`start`](super::start). To leave the app out of
/// the Dock, call `cx.set_activation_policy(ActivationPolicy::Accessory)`.
pub struct MenuBarItem {
    #[cfg(target_os = "macos")]
    item: mac::Item,
}

#[cfg_attr(not(target_os = "macos"), allow(unused_variables))]
impl MenuBarItem {
    /// Adds an item to the menu bar. `name` is its first label ([`MenuBarItem::set_label`]).
    pub fn new(name: impl Into<SharedString>, cx: &mut App) -> Self {
        Self {
            #[cfg(target_os = "macos")]
            item: mac::Item::new(&name.into(), cx),
        }
    }

    /// Called when the button goes down on the item. Without it, a press opens the menu.
    pub fn on_press(self, press: impl Fn(&MenuBarPress, &mut App) + 'static) -> Self {
        #[cfg(target_os = "macos")]
        self.item.on_press(std::rc::Rc::new(press));
        self
    }

    /// Replaces the image. The app can do this frequently, for example one time each second.
    pub fn set_image(&self, image: &MenuBarImage) {
        #[cfg(target_os = "macos")]
        self.item.set_image(image);
    }

    /// The text after the image, or none. Its digits all have the same width, so that the item does
    /// not move when a figure changes.
    pub fn set_text(&self, text: Option<&str>) {
        #[cfg(target_os = "macos")]
        self.item.set_text(text.unwrap_or_default());
    }

    /// What a screen reader says for the item, in place of its text. It also shows when the pointer
    /// stays on the item. An item that shows readings gives them here in words, such as
    /// "Queues: 11 wait".
    pub fn set_label(&self, label: &str) {
        #[cfg(target_os = "macos")]
        self.item.set_label(label);
    }

    /// Draws the item as selected while `panel` is open, as macOS does for a menu. Call it one time.
    pub fn mark_while_open(&self, panel: &Panel) {
        #[cfg(target_os = "macos")]
        panel.on_open_change(self.item.marks());
    }

    /// The menu that a press with the right button opens, or a press with Control. An item gives its
    /// action to the app, as an item of the app's own menus does. An empty list takes the menu away.
    pub fn set_menu(&self, items: impl IntoIterator<Item = MenuItem>) {
        #[cfg(target_os = "macos")]
        self.item.set_menu(items.into_iter().collect());
    }

    /// Where the item is now. It is `None` if the menu bar does not show it.
    pub fn place(&self) -> Option<ScreenPlace> {
        #[cfg(target_os = "macos")]
        return self.item.place();
        #[cfg(not(target_os = "macos"))]
        None
    }

    /// Whether the menu bar is dark. This follows the picture behind the menu bar, and can thus be
    /// different from the appearance of the windows.
    pub fn is_dark(&self) -> bool {
        #[cfg(target_os = "macos")]
        return self.item.is_dark();
        #[cfg(not(target_os = "macos"))]
        false
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::{Cell, OnceCell, RefCell};
    use std::rc::Rc;

    use gpui::{Action, App, AsyncApp, Bounds, DisplayId, MenuItem, Pixels, point, px, size};
    use objc2::rc::{Retained, Weak};
    use objc2::runtime::AnyObject;
    use objc2::{AnyThread as _, DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_app_kit::{
        NSAppearanceCustomization as _, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication,
        NSCellImagePosition, NSControlStateValueOn, NSEventMask, NSEventModifierFlags, NSEventType, NSFont,
        NSFontWeightRegular, NSImage, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength,
    };
    use objc2_foundation::{NSArray, NSData, NSNumber, NSObject, NSRect, NSSize, NSString, ns_string};

    use super::{MenuBarImage, MenuBarPress, ScreenPlace};

    type Press = Rc<dyn Fn(&MenuBarPress, &mut App)>;

    struct Heard {
        app: AsyncApp,
        item: OnceCell<Retained<NSStatusItem>>,
        press: RefCell<Option<Press>>,
        menu: RefCell<Option<Retained<NSMenu>>>,
        actions: RefCell<Vec<Box<dyn Action>>>,
        marked: Cell<bool>,
    }

    define_class!(
        // SAFETY: NSObject has no rules for its subclasses, and the class has no Drop.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "SokkelMenuBarTarget"]
        #[ivars = Heard]
        struct Target;

        impl Target {
            #[unsafe(method(pressed:))]
            fn pressed(&self, _: Option<&AnyObject>) {
                let heard = self.ivars();
                let main = self.mtm();
                self.mark_later();
                let event = NSApplication::sharedApplication(main).currentEvent();
                let other = event.is_some_and(|event| {
                    event.r#type() == NSEventType::RightMouseDown
                        || event.modifierFlags().contains(NSEventModifierFlags::Control)
                });
                let press = heard.press.borrow().clone();
                let Some(item) = heard.item.get() else { return };
                if let Some(press) = press.filter(|_| !other) {
                    let Some(place) = place_of(item, main) else { return };
                    // gpui can be at work when AppKit calls, so the app hears of it after that
                    heard.app.spawn(async move |cx| cx.update(|cx| press(&MenuBarPress { place }, cx))).detach();
                    return;
                }
                let menu = heard.menu.borrow().clone();
                if let (Some(menu), Some(button)) = (menu, item.button(main)) {
                    // with a menu, the item opens it at each press and calls nothing
                    item.setMenu(Some(&menu));
                    // SAFETY: a sender is not necessary.
                    unsafe { button.performClick(None) };
                    item.setMenu(None);
                }
            }

            #[unsafe(method(mark:))]
            fn mark(&self, _: Option<&AnyObject>) {
                self.draw_mark();
            }

            #[unsafe(method(selected:))]
            fn selected(&self, row: &NSMenuItem) {
                let heard = self.ivars();
                let action = usize::try_from(row.tag())
                    .ok()
                    .and_then(|at| heard.actions.borrow().get(at).map(|action| action.boxed_clone()));
                if let Some(action) = action {
                    heard.app.spawn(async move |cx| cx.update(|cx| cx.dispatch_action(action.as_ref()))).detach();
                }
            }
        }
    );

    impl Target {
        fn draw_mark(&self) {
            let heard = self.ivars();
            if let Some(button) = heard.item.get().and_then(|item| item.button(self.mtm())) {
                button.highlight(heard.marked.get());
            }
        }

        /// AppKit takes the mark away when the button goes up. A delayed call waits for that, because
        /// AppKit follows the button in a run loop mode of its own.
        fn mark_later(&self) {
            // SAFETY: the target has the method, which takes one object or none.
            unsafe {
                let _: () =
                    msg_send![self, performSelector: sel!(mark:), withObject: None::<&AnyObject>, afterDelay: 0.0f64];
            }
        }
    }

    pub(super) struct Item {
        item: Retained<NSStatusItem>,
        /// AppKit does not keep the target of a button.
        target: Retained<Target>,
        main: MainThreadMarker,
    }

    impl Item {
        pub(super) fn new(name: &str, cx: &mut App) -> Self {
            let main = MainThreadMarker::new().expect("gpui has its app on the main thread");
            let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
            let target = Target::alloc(main).set_ivars(Heard {
                app: cx.to_async(),
                item: OnceCell::from(item.clone()),
                press: RefCell::default(),
                menu: RefCell::default(),
                actions: RefCell::default(),
                marked: Cell::default(),
            });
            // SAFETY: the init function of NSObject has no arguments and returns the object.
            let target: Retained<Target> = unsafe { msg_send![super(target), init] };
            if let Some(button) = item.button(main) {
                // SAFETY: the target has the action, which takes the sender, and lives as long as the item.
                unsafe {
                    button.setTarget(Some(&target));
                    button.setAction(Some(sel!(pressed:)));
                }
                button.sendActionOn(NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown);
                button.setImagePosition(NSCellImagePosition::ImageLeft);
                // SAFETY: the weight is a constant of AppKit.
                let weight = unsafe { NSFontWeightRegular };
                let digits = NSFont::monospacedDigitSystemFontOfSize_weight(NSFont::systemFontSize(), weight);
                button.setFont(Some(&digits));
            }
            let item = Self { item, target, main };
            item.set_label(name);
            item
        }

        pub(super) fn set_label(&self, label: &str) {
            if let Some(button) = self.item.button(self.main) {
                let label = NSString::from_str(label);
                button.setToolTip(Some(&label));
                // SAFETY: the value is a string, as the label must be.
                let _: () = unsafe { msg_send![&button, setAccessibilityLabel: &*label] };
            }
        }

        /// The panel keeps this, and the item can keep the panel, so it holds the item weakly.
        pub(super) fn marks(&self) -> impl Fn(bool, &mut App) + 'static {
            let target = Weak::from_retained(&self.target);
            move |open, _| {
                if let Some(target) = target.load() {
                    target.ivars().marked.set(open);
                    target.draw_mark();
                    target.mark_later();
                }
            }
        }

        pub(super) fn on_press(&self, press: Press) {
            *self.target.ivars().press.borrow_mut() = Some(press);
        }

        pub(super) fn set_image(&self, image: &MenuBarImage) {
            let Some(button) = self.item.button(self.main) else {
                return;
            };
            let drawn = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&image.bytes));
            if let Some(drawn) = &drawn {
                drawn.setSize(NSSize::new(image.size.width.into(), image.size.height.into()));
                drawn.setTemplate(image.template);
            }
            button.setImage(drawn.as_deref());
        }

        pub(super) fn set_text(&self, text: &str) {
            if let Some(button) = self.item.button(self.main) {
                button.setTitle(&NSString::from_str(text));
            }
        }

        pub(super) fn set_menu(&self, items: Vec<MenuItem>) {
            let heard = self.target.ivars();
            let mut actions = Vec::new();
            let menu = (!items.is_empty()).then(|| self.menu(items, &mut actions));
            *heard.actions.borrow_mut() = actions;
            *heard.menu.borrow_mut() = menu;
        }

        fn menu(&self, items: Vec<MenuItem>, actions: &mut Vec<Box<dyn Action>>) -> Retained<NSMenu> {
            let menu = NSMenu::new(self.main);
            menu.setAutoenablesItems(false);
            for item in items {
                let row = match item {
                    MenuItem::Separator => NSMenuItem::separatorItem(self.main),
                    MenuItem::Submenu(under) => {
                        let row = NSMenuItem::new(self.main);
                        row.setTitle(&NSString::from_str(&under.name));
                        row.setEnabled(!under.disabled);
                        row.setSubmenu(Some(&self.menu(under.items, actions)));
                        row
                    }
                    MenuItem::Action {
                        name,
                        action,
                        checked,
                        disabled,
                        ..
                    } => {
                        let row = NSMenuItem::new(self.main);
                        row.setTitle(&NSString::from_str(&name));
                        // SAFETY: the target has the action, which takes the row, and lives as long as the item.
                        unsafe {
                            row.setTarget(Some(&self.target));
                            row.setAction(Some(sel!(selected:)));
                        }
                        row.setTag(actions.len() as isize);
                        row.setEnabled(!disabled);
                        if checked {
                            row.setState(NSControlStateValueOn);
                        }
                        actions.push(action);
                        row
                    }
                    // the menus that macOS fills are those of the app
                    MenuItem::SystemMenu(_) => continue,
                };
                menu.addItem(&row);
            }
            menu
        }

        pub(super) fn place(&self) -> Option<ScreenPlace> {
            place_of(&self.item, self.main)
        }

        pub(super) fn is_dark(&self) -> bool {
            let Some(button) = self.item.button(self.main) else {
                return false;
            };
            // SAFETY: the names are constants of AppKit.
            let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
            let best = button
                .effectiveAppearance()
                .bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[light, dark]));
            best.is_some_and(|name| *name == *dark)
        }
    }

    impl Drop for Item {
        fn drop(&mut self) {
            NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
        }
    }

    fn place_of(item: &NSStatusItem, main: MainThreadMarker) -> Option<ScreenPlace> {
        let button = item.button(main)?;
        let window = button.window()?;
        let screen = window.screen()?;
        let bounds = window.convertRectToScreen(button.convertRect_toView(button.bounds(), None));
        let number = screen.deviceDescription().objectForKey(ns_string!("NSScreenNumber"));
        let number = number.and_then(|number| number.downcast::<NSNumber>().ok());
        Some(ScreenPlace {
            bounds: from_the_top(bounds, screen.frame()),
            screen: number.map(|number| DisplayId::new(u64::from(number.unsignedIntValue()))),
        })
    }

    /// AppKit measures up from the bottom left corner of the main screen, and gpui down from the top
    /// left corner of each one.
    fn from_the_top(rect: NSRect, screen: NSRect) -> Bounds<Pixels> {
        let left = rect.origin.x - screen.origin.x;
        let top = screen.origin.y + screen.size.height - rect.origin.y - rect.size.height;
        Bounds {
            origin: point(px(left as f32), px(top as f32)),
            size: size(px(rect.size.width as f32), px(rect.size.height as f32)),
        }
    }

    #[cfg(test)]
    mod tests {
        use objc2_foundation::NSPoint;

        use super::*;

        #[test]
        fn a_place_is_measured_from_the_top_of_its_own_screen() {
            let rect = |x, y, w, h| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
            let at = |x, y| Bounds {
                origin: point(px(x), px(y)),
                size: size(px(30.0), px(24.0)),
            };
            let main = rect(0.0, 0.0, 1440.0, 900.0);
            assert_eq!(from_the_top(rect(1000.0, 876.0, 30.0, 24.0), main), at(1000.0, 0.0));
            // a screen to the left of the main one, and higher
            let left = rect(-1920.0, 200.0, 1920.0, 1080.0);
            assert_eq!(from_the_top(rect(-500.0, 1256.0, 30.0, 24.0), left), at(1420.0, 0.0));
        }
    }
}
