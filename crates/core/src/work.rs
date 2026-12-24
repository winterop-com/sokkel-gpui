//! How long a test's own thread has worked: a busy machine makes a test wait, not work.

use std::time::Duration;

use rustix::time::{ClockId, clock_gettime};

pub struct Work(Duration);

impl Work {
    pub fn start() -> Self {
        Self(now())
    }

    /// Fails when the thread worked for `seconds` or longer since the start.
    #[track_caller]
    pub fn under(self, seconds: u64) {
        let worked = now().saturating_sub(self.0);
        assert!(
            worked < Duration::from_secs(seconds),
            "it worked for {worked:?}, {seconds} s at most"
        );
    }
}

fn now() -> Duration {
    let time = clock_gettime(ClockId::ThreadCPUTime);
    Duration::new(
        u64::try_from(time.tv_sec).unwrap_or_default(),
        u32::try_from(time.tv_nsec).unwrap_or_default(),
    )
}

#[test]
fn waiting_is_no_work() {
    let waited = Work::start();
    std::thread::sleep(Duration::from_millis(1_100));
    waited.under(1);
}

#[test]
#[should_panic = "0 s at most"]
fn working_is() {
    let worked = Work::start();
    while now() < worked.0 + Duration::from_millis(5) {}
    worked.under(0);
}
