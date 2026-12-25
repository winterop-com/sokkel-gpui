//! Flight watch in a window: `make app NAME=flights`.

fn main() {
    tidevann_shared::open::<flights::Flights>();
}
