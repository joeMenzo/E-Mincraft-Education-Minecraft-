.PHONY: dev test test-fast test-full test-release test-bugs test-real-llm demo fmt clippy check-wasm client-build client-serve fixtures

dev:
	EMC_LLM_PROVIDER=mock cargo run -p emc-server

# Fast PR test suite (<10 min, deterministic, key-free MockLlm)
test: test-fast

test-fast:
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets -- -D warnings
	cargo test --workspace

# Nightly full suite: fast + load + 30-min soak + real headless WebDriver E2E + 2D fallback
test-full: test-fast
	cargo test -p emc-server --test qa_perf_load -- --nocapture
	cargo test -p emc-engine --test soak_test -- --nocapture
	cargo test -p emc-client --test e2e_fantoccini --test qa_e2e_browser -- --ignored --nocapture

# Release gate (§17 & DESIGN.md §16): runs full suite + ALL BUG-gated strict tests (must have 0 open S0/S1 bugs)
test-release:
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets -- -D warnings
	cargo clippy --target wasm32-unknown-unknown -p emc-core -p emc-engine -p emc-mesher-worker -p emc-export-worker -p emc-client -- -D warnings
	cargo test --workspace -- --include-ignored --skip m1_fr202_real_llm
	EMC_LLM_PROVIDER=mock cargo run -p emc-server --bin emc-demo

# Run only BUG-linked failing verification tests to audit open defects in docs/BUGS.md
test-bugs:
	cargo test --workspace -- --ignored --skip e2e_ --skip test_e2e_ --skip design_s04_e2e --skip m1_fr202_real_llm

# Opt-in real-LLM content quality suite (Suite 12, requires EMC_LLM_API_KEY + EMC_LLM_PROVIDER)
test-real-llm:
	cargo test -p emc-pipeline --test qa_content_quality m1_fr202_real_llm -- --ignored --nocapture

demo:
	EMC_LLM_PROVIDER=mock cargo run -p emc-server --bin emc-demo

client-build:
	cd crates/client-app && trunk build --release

client-serve:
	cd crates/client-app && trunk serve

fixtures:
	cargo run -p emc-pdf --bin gen-fixtures

fmt:
	cargo fmt --all

clippy:
	cargo clippy --workspace --all-targets -- -D warnings
	cargo clippy --target wasm32-unknown-unknown -p emc-core -p emc-engine -p emc-mesher-worker -p emc-export-worker -p emc-client -- -D warnings

check-wasm:
	cargo check --target wasm32-unknown-unknown -p emc-core -p emc-engine -p emc-mesher-worker -p emc-export-worker -p emc-client
