use std::f64::consts::TAU;
use std::time::Duration;

use gpui::SharedString;
use serde_json::Value;

use super::MINUTE;
use super::draw::{stirred, whole};
use crate::CheckResponse;

/// How long one spell of a simulated server lasts: it is well, slow or silent for the whole of it.
const SPELL: i64 = 10 * MINUTE;

/// How a simulated server is at a moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerSpell {
    Well,
    Slow,
    Silent,
}

/// A simulated server, for checks with no server at hand: it answers after a latency that drifts
/// and now and then runs slow, and falls silent for a spell now and then. What it answers at a
/// moment follows from the moment, its name and the seed alone.
#[derive(Clone, Debug)]
pub struct SimServer {
    id: SharedString,
    seed: u32,
    latency: f64,
    slow: f64,
    silent: f64,
}

impl SimServer {
    /// A server that answers round 180 ms; its bad spells are drawn from its id and the seed.
    pub fn new(id: impl Into<SharedString>, seed: u32) -> Self {
        Self {
            id: id.into(),
            seed,
            latency: 180.0,
            slow: 0.08,
            silent: 0.02,
        }
    }

    /// The latency it answers round.
    pub fn latency(mut self, latency: Duration) -> Self {
        self.latency = latency.as_secs_f64() * 1000.0;
        self
    }

    /// The shares of ten-minute spells it runs slow in and does not answer in, from 0 to 1.
    pub fn spells(mut self, slow: f64, silent: f64) -> Self {
        (self.slow, self.silent) = (slow, silent);
        self
    }

    pub fn spell(&self, at: i64) -> ServerSpell {
        let draw = self.draw(&format!("spell-{}", at.div_euclid(SPELL)));
        match draw {
            _ if draw < self.silent => ServerSpell::Silent,
            _ if draw < self.silent + self.slow => ServerSpell::Slow,
            _ => ServerSpell::Well,
        }
    }

    fn draw(&self, what: &str) -> f64 {
        stirred(&format!("{}-{what}", self.id), self.seed)
    }

    /// What it answers one request made at a moment: status 200 with the JSON the app names, and no
    /// answer at all in a silent spell. `path` tells one request of a round from another, so two
    /// made together take different times.
    pub fn answer(&self, at: i64, json: impl Into<Option<Value>>, path: &str) -> CheckResponse {
        let spell = self.spell(at);
        if spell == ServerSpell::Silent {
            return CheckResponse {
                at,
                error: Some("The simulated server gave no answer.".into()),
                ..CheckResponse::default()
            };
        }
        // a slow drift over half an hour, and a jitter that differs from one request to the next
        let turn = at as f64 / (30 * MINUTE) as f64 + stirred(&self.id, self.seed);
        let drift = 1.0 + 0.25 * (turn * TAU).sin();
        let jitter = 0.8 + 0.4 * self.draw(&format!("{path}-{}", at.div_euclid(1000)));
        let slowed = match spell {
            ServerSpell::Slow => 6.0 + 6.0 * self.draw(&format!("slow-{}", at.div_euclid(SPELL))),
            _ => 1.0,
        };
        let latency = whole(self.latency * drift * jitter * slowed);
        let json = json.into();
        CheckResponse {
            at,
            status: Some(200),
            body: json.as_ref().map(ToString::to_string),
            json,
            latency: Some(Duration::from_millis(latency as u64)),
            ..CheckResponse::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Check, CheckStatus};

    #[test]
    fn most_spells_are_good_and_a_few_are_not() {
        let server = SimServer::new("api", 1);
        let spells = (0..4000).map(|spell| server.spell(spell * SPELL)).collect::<Vec<_>>();
        let share = |of| spells.iter().filter(|spell| **spell == of).count() as f64 / 4000.0;
        assert!((share(ServerSpell::Slow) - 0.08).abs() < 0.02);
        assert!((share(ServerSpell::Silent) - 0.02).abs() < 0.01);
        assert_eq!(server.spell(SPELL - 1), server.spell(0));
        // what sokkel-ui's server answers
        let answer = |id| SimServer::new(id, 7).answer(1_795_206_345_678, None, "/x").latency;
        assert_eq!(answer("api0"), Some(Duration::from_millis(205)));
        let silent = SimServer::new("api", 1).spells(0.0, 1.0).answer(5, None, "");
        assert_eq!(
            Check::new("a", "A", "").evaluate(&silent).seen.status,
            CheckStatus::Down
        );
    }
}
