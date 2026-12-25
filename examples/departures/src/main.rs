//! Departures in a window: `make app NAME=departures`.

fn main() {
    tidevann_shared::open::<departures::Departures>();
}
