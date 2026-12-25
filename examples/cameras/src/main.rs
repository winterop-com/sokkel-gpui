//! The camera watch in a window: `make app NAME=cameras`.

fn main() {
    tidevann_shared::open::<cameras::Cameras>();
}
