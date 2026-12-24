use gpui::{AnyView, App, Context, Entity, Focusable as _, Render, SharedString, Window, prelude::*};
use sokkel_gpui::files::BroughtFile;
use sokkel_gpui::{
    Address, AddressInput, Contact, Fielded, FileField, FileLimits, HeldFile, InlineField, InputState, TextField,
    TextareaState, col,
};
use sokkel_gpui_testkit::Stage;

use crate::{Story, page};

struct Letter {
    to: Vec<Address>,
    cc: Vec<Address>,
    subject: Entity<InputState>,
    body: Entity<TextareaState>,
    files: Vec<HeldFile>,
    framed: bool,
}

fn contacts() -> Vec<Contact> {
    [
        ("Grace", "grace@example.org"),
        ("Linus", "linus@example.org"),
        ("Margaret", "margaret@example.org"),
        ("Tidevann scheduler", "scheduler@tidevann.example.org"),
    ]
    .map(|(name, address)| Contact::new(name, address))
    .into()
}

impl Render for Letter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let to = AddressInput::new("to", "To")
            .value(self.to.clone())
            .contacts(contacts())
            .on_change(cx.listener(|this, to: &[Address], _, cx| {
                this.to = to.into();
                cx.notify();
            }));
        let cc = AddressInput::new("cc", "Cc")
            .value(self.cc.clone())
            .contacts(contacts())
            .on_change(cx.listener(|this, cc: &[Address], _, cx| {
                this.cc = cc.into();
                cx.notify();
            }));
        if self.framed {
            let help = to.help("Everyone here gets the digest.");
            return page().child(help).child(cc.disabled(true));
        }
        let files = FileField::new("files", "Attach")
            .files(self.files.clone())
            .limits(FileLimits {
                accept: vec![".csv".into(), ".yaml".into()],
                ..FileLimits::default()
            })
            .on_add(cx.listener(|this, files: &Vec<BroughtFile>, _, cx| {
                let held = files
                    .iter()
                    .map(|file| HeldFile::new(file.name.clone(), file.name.clone(), file.size));
                this.files.extend(held);
                cx.notify();
            }))
            .on_remove(cx.listener(|this, id: &SharedString, _, cx| {
                this.files.retain(|file| file.id() != id);
                cx.notify();
            }));
        let subject = InlineField::new("subject", "Subject", TextField::new(&self.subject, "Subject").bare())
            .focus(self.subject.focus_handle(cx));
        page().child(
            col()
                .w_full()
                .child(to.bare())
                .child(cc.bare())
                .child(subject)
                .child(TextField::area(&self.body, "Message").bare().rows(5))
                .child(files),
        )
    }
}

fn letter(framed: bool, wrong: bool, window: &mut Window, cx: &mut App) -> AnyView {
    let subject = cx.new(|cx| InputState::new(window, cx).default_value("Notes for the juniper review"));
    let words = "Margaret,\n\nA few things I would like to raise on Thursday:\n\n- the worker hours at night";
    let body = cx.new(|cx| TextareaState::new(window, cx).default_value(words));
    let mut to = vec![
        Address::named("margaret@example.org", "Margaret"),
        Address::new("harbor-team@example.org"),
    ];
    if wrong {
        to.push(Address::new("grace at example"));
    }
    cx.new(|_| Letter {
        to,
        cc: Vec::new(),
        subject,
        body,
        files: vec![
            HeldFile::new("plan", "cutover-plan.csv", 312),
            HeldFile::new("rules", "validate-rules-for-import-orders-in-juniper.yaml", 1_204),
        ],
        framed,
    })
    .into()
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("AddressInput", "", (480.0, 330.0), |window, cx| {
            letter(true, false, window, cx)
        })
        .act("offers", |stage| {
            stage.activate();
            stage.click("To");
            stage.type_text("g");
            stage.keys("down");
        }),
        Story::new("AddressInput", "wrong", (480.0, 290.0), |window, cx| {
            letter(true, true, window, cx)
        }),
        Story::new("InlineField", "", (560.0, 380.0), |window, cx| {
            letter(false, false, window, cx)
        })
        .act("focus", |stage| {
            stage.activate();
            stage.click("Subject");
        }),
        Story::new("FileField", "", (560.0, 440.0), |window, cx| {
            letter(false, false, window, cx)
        })
        .light_only()
        .act("over", |stage| hold(stage, "orders-2026-11.csv"))
        .act("refused", |stage| {
            hold(stage, "harbor-visit.mov");
            stage.drop_files();
        }),
    ]
}

fn hold(stage: &mut Stage, name: &str) {
    let at = stage.find("Attach").center();
    stage.hold_files(&[&format!("/no/such/{name}")], at);
}
