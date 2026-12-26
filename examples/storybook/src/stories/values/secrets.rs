//! A secret shown the one time it can be.

use gpui::prelude::*;
use sokkel_gpui::SecretReveal;

use crate::{Story, page, still};

/// Made up, as long as real ones are.
const TOKEN: &str = "tv_example_7Qm2xV9kLr4TnB8wYc3HsJ6dPf1ZgA5uEo0RiKtMvNqXbCyW";

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Secret reveal", "A token", (460.0, 300.0), |_, cx| {
            still(cx, |_, _| {
                page()
                    .p_0()
                    .w_full()
                    .child(
                        SecretReveal::new("token", TOKEN)
                            .label("Token for the nightly export")
                            .note("Set it as TIDEVANN_TOKEN on the machine that runs the job."),
                    )
                    .child(
                        SecretReveal::new("code", "HARBOR-4812-NOVEMBER")
                            .warning("This code opens the harbor gate one time. Then it stops."),
                    )
            })
        })
        .act("copied", |stage| stage.click("Copy")),
    ]
}
