# Settlement program recipes, e.g., `just settlement::deploy`.
mod settlement
# Solver authority program recipes, e.g., `just solver-authority::build`.
mod solver-authority

# The program modules above, for recipes that run in every program.
programs := "settlement solver-authority"
# The subset of `programs` that ship a generated JS client, for the `*-js-client` recipes.
js_client_programs := "settlement"

[private]
default:
    @{{ just_executable() }} --list --list-submodules

# Run `recipe` in every program module, e.g., `just for-all-programs build`.
[private]
for-all-programs recipe: (for-each-module recipe programs)

# Run `recipe` in every program module with a JS client, e.g., `just for-all-js-clients test-js-client`.
[private]
for-all-js-clients recipe: (for-each-module recipe js_client_programs)

# Run `recipe` in each of the space-separated `modules`.
[private]
for-each-module recipe modules:
    #!/usr/bin/env bash
    set -euo pipefail
    for module in {{ modules }}; do
        {{ just_executable() }} "$module::{{ recipe }}"
    done

# Check `name`'s interface binaries against the release checked out at `source`, if `name` is one of `programs`.
check-release-binaries name source:
    #!/usr/bin/env bash
    set -euo pipefail
    # A relative `source` is relative to where `just` was invoked.
    source_dir="{{ join(invocation_directory(), source) }}"
    case " {{ programs }} " in
        *" {{ name }} "*) {{ just_executable() }} "{{ name }}::check-release-binaries" "$source_dir" ;;
        *) echo "{{ name }} isn't a program, nothing to check" ;;
    esac

# Build the on-chain programs (.so) for Solana prod.
build-programs: (for-all-programs "build")

# Build supplementary test programs (.so).
build-test-programs:
    cargo build-sbf --manifest-path testing/cpi-caller/Cargo.toml
    cargo build-sbf --manifest-path testing/settlement-impostor/Cargo.toml

# Build everything: host-side workspace crates plus the on-chain programs.
build: build-programs
    cargo build

# Runs all the generated code jobs.
generate: (for-all-js-clients "generate-js-client") generate-squads-client

# Builds the test CLI's Squads client from the vendored Squads IDL.
[working-directory: 'test-cli/squads-idl']
@generate-squads-client:
    corepack pnpm install --frozen-lockfile
    node generate.mjs
    cargo fmt -p cow-test-cli

# Run the test suite (builds the programs first so the .so files exist).
test: build-programs build-test-programs
    cargo test

# Run tests from the generated clients from the IDL.
test-idl-generated: (for-all-js-clients "test-js-client")

# Run the tests and assemble each program's bench measurement into a single `<program>/bench-report.json`.
bench: build-programs build-test-programs
    #!/usr/bin/env bash
    set -euo pipefail
    rm -rf target/bench-report
    TEST_BENCHMARK=true cargo test


    shopt -s nullglob
    programs=(target/bench-report/*/)
    if [[ ${#programs[@]} -eq 0 ]]; then
        echo "no compute-unit measurements recorded" >&2
        exit 1
    fi
    for dir in "${programs[@]}"; do
        program=$(basename "$dir")
        # Read all files and zip into a easily readable unified file
        jq --slurp --sort-keys '{
            "compute_units": (map({(.label): .compute_units}) | add),
            "accounts": (map({(.label): .accounts}) | add),
            "transaction_bytes": (map({(.label): .transaction_bytes}) | add)
        }' "$dir"*.jsonl \
            > "$program/bench-report.json"
    done

# Format the source code.
fmt:
    cargo fmt

# Check that the source code is formatted.
fmt-check:
    cargo fmt -- --check

# Lint the source code with clippy.
lint:
    cargo clippy --workspace --all-targets --all-features -- --deny=warnings

# Generate the crate documentation. Extra arguments are forwarded to `cargo doc` (e.g., `just doc --open`).
doc *args:
    cargo doc --workspace --no-deps --all-features {{ args }}

# Generate extended documentation for devs. Fails on warnings, so we catch documentation issues early. Extra arguments are forwarded to `cargo doc` (e.g., `just doc-dev --open`).
doc-dev *args:
    cargo doc --workspace --no-deps --all-features --document-private-items --config 'build.rustdocflags=["--deny=warnings"]' {{ args }}

# Confirm that the env is the right one.
[private]
[arg("env", pattern="prod|barn")]
require-env env:

# Emit the cargo feature flag for `env`: nothing for prod, `--features=barn` for barn.
[private]
feature-args env: (require-env env)
    #!/usr/bin/env bash
    set -euo pipefail
    case "{{env}}" in
        prod) ;;
        barn) echo --features=barn ;;
    esac

# Print the transaction for the upgrade-authority multisig (`authority` is its vault address) to make the program immutable.
finalize-multisig programid authority:
    #!/usr/bin/env bash
    set -euo pipefail
    # `--sign-only` requires a blockhash. A placeholder keeps the output reproducible; the multisig only takes the instruction from it.
    solana program set-upgrade-authority "{{programid}}" \
        --keypair "{{authority}}" \
        --final \
        --blockhash 11111111111111111111111111111111 \
        --sign-only \
        --dump-transaction-message \
        --output json \
        | jq -r .message

all: build bench (for-all-js-clients "test-js-client") lint fmt-check (for-all-js-clients "fmt-check-js-client") doc-dev
