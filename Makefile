.PHONY: check fmt lint test snap coverage storybook runs tokens clean

export CARGO_BUILD_JOBS ?= 4

check: fmt lint test snap

fmt:
	cargo fmt --all --check

lint:
	cargo clippy --workspace --all-targets -- -D warnings
	cargo clippy -p sokkel-gpui-maps --features http -- -D warnings

test:
	cargo test --workspace --lib
	cargo test -p sokkel-gpui -p sokkel-gpui-charts -p sokkel-gpui-dock -p sokkel-gpui-media --test window
	cargo test -p sokkel-gpui-maps --features http --lib --test window

# make snap ONLY=button UPDATE=1
snap:
	ONLY="$(ONLY)" $(if $(UPDATE),UPDATE_SNAPSHOTS=1) cargo test -p storybook --test snapshots
	ONLY="$(ONLY)" $(if $(UPDATE),UPDATE_SNAPSHOTS=1) cargo test -p runs --test snapshots

# which of sokkel-design's parts are built, from docs/parts
coverage:
	@python3 scripts/coverage.py

storybook:
	cargo run -p storybook

# the jobs console, an app of the library's public parts
runs:
	cargo run -p runs

# the resolved tokens and the English words, from a sokkel-design checkout beside this one
tokens:
	cp ../sokkel-design/tokens/tokens.resolved.json crates/core/tokens/
	cp ../sokkel-design/messages/en.json crates/core/tokens/messages-en.json

clean:
	cargo clean
