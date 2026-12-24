.PHONY: check fmt lint test snap coverage storybook app runs apps tokens tokens-check clean

export CARGO_BUILD_JOBS ?= 4

check: fmt lint test snap

fmt:
	cargo fmt --all --check

lint:
	cargo clippy --workspace --all-targets -- -D warnings
	cargo clippy -p sokkel-gpui-maps -p sokkel-gpui-tracking --features http -- -D warnings

# every example that is pressed and typed in by a test
PRESSED := $(patsubst examples/%/tests/window.rs,%,$(wildcard examples/*/tests/window.rs))

test:
	cargo test --workspace --lib
	cargo test -p sokkel-gpui -p sokkel-gpui-charts -p sokkel-gpui-dock -p sokkel-gpui-media $(addprefix -p ,$(PRESSED)) --test window
	cargo test -p sokkel-gpui-maps --features http --lib --test window
	cargo test -p sokkel-gpui-tracking --features http --lib

# every example that has pictures; each is a package named as its folder
PICTURED := $(patsubst examples/%/tests/snapshots.rs,%,$(wildcard examples/*/tests/snapshots.rs))

# make snap ONLY=button UPDATE=1; NAME=tasks takes (and builds) one example's alone
snap:
	ONLY="$(ONLY)" $(if $(UPDATE),UPDATE_SNAPSHOTS=1) cargo test --no-fail-fast $(addprefix -p ,$(or $(NAME),$(PICTURED))) --test snapshots

# which of sokkel-design's parts are built, from docs/parts
coverage:
	@python3 scripts/coverage.py

storybook:
	cargo run -p storybook

# an example app in a window: make app NAME=tasks
app:
	cargo run -p $(or $(NAME),$(error Say which: make app NAME=tasks))

runs:
	@$(MAKE) app NAME=runs

# every example as an app to open from the Finder, in dist/apps; NAME=tasks makes one
apps:
	scripts/bundle.sh $(NAME)

# the resolved tokens and the English words, from sokkel-design's main on GitHub
tokens:
	bun scripts/design.ts

tokens-check:
	bun scripts/design.ts --check

clean:
	cargo clean
