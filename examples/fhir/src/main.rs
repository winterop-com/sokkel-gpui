//! The FHIR workbench in a window: `make app NAME=fhir`.

fn main() {
    tidevann_shared::open::<fhir::Fhir>();
}
