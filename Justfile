# Cassie: behavioral spec written with anchor-litesvm.
# Host-only tests under programs/cassie/tests/ (a dev-dependency, so the
# on-chain build is untouched). Test recipes build target/deploy/cassie.so first,
# because the suite loads the compiled program from there.

# Show the recipes.
default:
    @just --list

# Build the program to BPF -> target/deploy/cassie.so (anchor build also works).
build:
    cargo build-sbf --manifest-path programs/cassie/Cargo.toml

# Run the full host suite (spec, defect, the existing happy-path, unit tests).
test: build
    cargo test -p cassie

# Run the spec + defect suites that render reports.
spec: build
    cargo test -p cassie \
        --test test_spec_optimistic \
        --test test_spec_escalation \
        --test test_defect_claim_theft

# Run the intended-behavior guards (FAIL until claim_reward binds the signer; that's the fix's done-signal).
guards: build
    cargo test -p cassie -- --ignored

# Regenerate the committed report baselines (index.md is hand-maintained, left untouched).
reports: spec
    cp target/md-reports/cassie*.md programs/cassie/tests/reports/
