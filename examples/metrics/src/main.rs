//! Metrics in a window: `make app NAME=metrics`.

fn main() {
    tidevann_shared::open::<metrics::Metrics>();
}
