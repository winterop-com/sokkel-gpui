.DEFAULT_GOAL := help
.PHONY: help check fmt lint test snap press coverage storybook app runs apps tokens tokens-check clean

export CARGO_BUILD_JOBS ?= 4

# the example apps: every folder there with a program, but the storybook
APPS := $(filter-out storybook,$(patsubst examples/%/src/main.rs,%,$(wildcard examples/*/src/main.rs)))

help: ## Show this menu
	@awk 'BEGIN {FS = ":.*## "} /^##@ / {printf "\n%s\n", substr($$0, 5)} /^[a-z-]+:.*## / {printf "  make %-14s %s\n", $$1, $$2}' $(MAKEFILE_LIST)
	@printf '\nExample apps, for NAME:\n  %s\n' "$(APPS)"

##@ See it

storybook: ## Open every part in its states
	cargo run -p storybook

app: ## Open an example app: make app NAME=tasks
	cargo run -p $(or $(NAME),$(error Say which: make app NAME=tasks. There are $(APPS)))

runs: ## Open the jobs console, as make app NAME=runs does
	@$(MAKE) app NAME=runs

apps: ## Build the examples as Mac apps in dist/apps; NAME=tasks builds one
	scripts/bundle.sh $(NAME)

##@ Check it

check: fmt lint test snap ## The four below: run it before a merge

fmt: ## Is the code formatted (cargo fmt --all does it)
	cargo fmt --all --check

lint: ## Clippy, with warnings denied
	cargo clippy --workspace --all-targets -- -D warnings
	cargo clippy -p sokkel-gpui-maps -p sokkel-gpui-tracking --features http -- -D warnings

# every example that is pressed and typed in by a test
PRESSED := $(patsubst examples/%/tests/window.rs,%,$(wildcard examples/*/tests/window.rs))
# every example held against what the web's own code gave
COMPARED := $(patsubst examples/%/tests/web.rs,%,$(wildcard examples/*/tests/web.rs))

test: ## Unit tests, and what the parts do in a window
	python3 scripts/coverage_test.py
	cargo test --workspace --lib
	cargo test -p sokkel-gpui -p sokkel-gpui-charts -p sokkel-gpui-dock -p sokkel-gpui-media $(addprefix -p ,$(PRESSED)) --test window
	cargo test $(addprefix -p ,$(COMPARED)) --test web
	cargo test -p sokkel-gpui-maps --features http --lib --test window
	cargo test -p sokkel-gpui-tracking --features http --lib

# every example that has pictures; each is a package named as its folder
PICTURED := $(patsubst examples/%/tests/snapshots.rs,%,$(wildcard examples/*/tests/snapshots.rs))

snap: ## Compare the pictures; ONLY=button some, NAME=tasks one example, UPDATE=1 saves
	ONLY="$(ONLY)" $(if $(UPDATE),UPDATE_SNAPSHOTS=1) cargo test --no-fail-fast $(addprefix -p ,$(or $(NAME),$(PICTURED))) --test snapshots

press: ## Press every control of every story and look for a panic or a lost focus; ONLY=rail some, SHARD=1/4 a part
	cargo test -p storybook --test press

coverage: ## Count which of sokkel-design's parts are built
	@python3 scripts/coverage.py

##@ Housekeeping

tokens: ## Copy the tokens and English words of sokkel-design's main, and record its commit
	bun scripts/design.ts

tokens-check: ## Are the copies those of the recorded commit of sokkel-design
	bun scripts/design.ts --check

clean: ## Remove what was built
	cargo clean
