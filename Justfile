# Directory for locally-installed cargo packages.
cargo_root := justfile_directory() / ".cargo-root"
# The solana-verify binary that `install-solana-verify` produces.
solana_verify := cargo_root / "bin" / "solana-verify"
# The settlement program's cargo library name (the on-chain artifact is `<settlement_program>.so`).
settlement_program := "cow_settlement"
# The public repository URL.
repo_url := "https://github.com/cowprotocol/solana-programs"

[private]
default:
    @{{ just_executable() }} --list

# Install the pinned solana-verify on the current machine.
[private]
install-solana-verify:
    cargo install solana-verify --version "$(cat .solana-verify-version.txt)" --root {{cargo_root}}

# Build the on-chain settlement program (.so) for Solana prod.
build-program:
    cargo build-sbf --manifest-path settlement/program/Cargo.toml

# Build supplementary test programs (.so)
build-test-programs:
    cargo build-sbf --manifest-path testing/cpi-caller/Cargo.toml

# Build everything: host-side workspace crates plus the on-chain program.
build: build-program
    cargo build

# Runs all the generated code jobs
generate: generate-js-client generate-squads-client

# Builds the JS/TS client from IDL.
[working-directory: 'settlement/idl']
@generate-js-client:
    corepack pnpm install --frozen-lockfile
    node generate.mjs

# Builds the test CLI's Squads client from the vendored Squads IDL.
[working-directory: 'test-cli/squads-idl']
@generate-squads-client:
    corepack pnpm install --frozen-lockfile
    node generate.mjs
    cargo fmt -p cow-test-cli

# Run the test suite (builds the program first so the .so exists).
test: build-program build-test-programs
    cargo test

# Run tests from the generated clients from the IDL
test-idl-generated: test-js-client

# Run the JS client's tests
[working-directory: 'settlement/idl/client/js']
@test-js-client: build-program generate-js-client
    corepack pnpm install --frozen-lockfile
    corepack pnpm exec vitest run

    # Needed because some tests rely on typescript generating errors if a type changes
    corepack pnpm run typecheck

# Each test outputs its consumption during test execution to a series of target/bench-report/settlement/*.jsonl files.
# Assembles into a single `settlement/bench-report.json`
bench: build-program build-test-programs
    #!/usr/bin/env bash
    set -euo pipefail
    rm -rf target/bench-report
    TEST_BENCHMARK=true cargo test


    shopt -s nullglob
    shards=(target/bench-report/settlement/*.jsonl)
    if [[ ${#shards[@]} -eq 0 ]]; then
        echo "no compute-unit measurements recorded" >&2
        exit 1
    fi
    # Read all files and zip into a easily readable unified file
    jq --slurp --sort-keys '{
        "compute_units": (map({(.label): .compute_units}) | add),
        "accounts": (map({(.label): .accounts}) | add),
        "transaction_bytes": (map({(.label): .transaction_bytes}) | add)
    }' "${shards[@]}" \
        > settlement/bench-report.json

# Format the source code.
fmt:
    cargo fmt

# Check that the source code is formatted.
fmt-check:
    cargo fmt -- --check

# Format the JS client with prettier.
[working-directory: 'settlement/idl/client/js']
fmt-js-client:
    corepack pnpm install --frozen-lockfile && corepack pnpm exec prettier --write .

# Check that the JS client is formatted.
[working-directory: 'settlement/idl/client/js']
fmt-check-js-client:
    corepack pnpm install --frozen-lockfile && corepack pnpm exec prettier --check .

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

# Build the settlement program for `env` (prod/barn) with reproducible builds.
build-verified env: (require-env env) install-solana-verify
    #!/usr/bin/env bash
    set -euo pipefail
    feature_arg=$({{just_executable()}} feature-args {{env}})
    {{solana_verify}} build --library-name {{settlement_program}} -- ${feature_arg:+"$feature_arg"}

# Deploy (or upgrade) the committed settlement program for `env` (prod/barn).
deploy env programid keypair: (require-env env) install-solana-verify
    #!/usr/bin/env bash
    set -euo pipefail
    feature_arg=$({{just_executable()}} feature-args {{env}})
    case "{{env}}" in
        prod) expected=$(sed -n 's/.*declare_id!("\([^"]*\)").*/\1/p' settlement/interface/src/lib.rs) ;;
        barn) expected=$(sed -n 's/.*BARN_ID.*from_str_const("\([^"]*\)").*/\1/p' settlement/interface/src/lib.rs) ;;
    esac
    [ -n "$expected" ] || { echo "could not parse the {{env}} address from settlement/interface/src/lib.rs" >&2; exit 1; }
    target=$(solana address --keypair "{{programid}}" 2>/dev/null || echo "{{programid}}")
    if [ "$target" != "$expected" ]; then
        echo "refusing to deploy {{env}}: $target is not the {{env}} address ($expected)" >&2
        exit 1
    fi
    {{solana_verify}} build --library-name {{settlement_program}} -- ${feature_arg:+"$feature_arg"}
    solana program deploy ./target/deploy/{{settlement_program}}.so --program-id {{programid}} --keypair {{keypair}}
    cargo run -p cow-test-cli -- --program-id "$target" --keypair "{{keypair}}" initialize

# Deploy (or upgrade) an ad-hoc program baked for the address of `programid`.
deploy-at programid keypair:
    #!/usr/bin/env bash
    set -euo pipefail
    target=$(solana address --keypair "{{programid}}" 2>/dev/null || echo "{{programid}}")
    SETTLEMENT_PROGRAM_ID="$target" cargo build-sbf --manifest-path settlement/program/Cargo.toml
    solana program deploy ./target/deploy/{{settlement_program}}.so --program-id {{programid}} --keypair {{keypair}}
    cargo run -p cow-test-cli -- --program-id "$target" --keypair "{{keypair}}" initialize

# Register the on-chain verification for an already-deployed program.
verify env programid keypair commit_hash="": (require-env env) install-solana-verify
    #!/usr/bin/env bash
    set -euo pipefail
    feature_arg=$({{just_executable()}} feature-args {{env}})
    commit_arg=""
    if [ -n "{{commit_hash}}" ]; then
        commit_arg="--commit-hash={{commit_hash}}"
    fi
    # Step 1: write the otter-verify PDA, signed by the upgrade authority.
    {{solana_verify}} verify-from-repo \
        --keypair "{{keypair}}" \
        --program-id "{{programid}}" \
        --library-name {{settlement_program}} \
        ${commit_arg:+"$commit_arg"} \
        {{repo_url}} \
        -- ${feature_arg:+"$feature_arg"}
    # Step 2: queue remote worker to rebuild from the PDA.
    {{solana_verify}} remote submit-job \
        --program-id "{{programid}}" \
        --uploader "$(solana address --keypair "{{keypair}}")"

# Print the transaction for the upgrade-authority multisig (`authority` is its vault address) to register the on-chain verification.
verify-multisig env programid authority: (require-env env) install-solana-verify
    #!/usr/bin/env bash
    set -euo pipefail
    feature_arg=$({{just_executable()}} feature-args {{env}})
    commit=$(git rev-parse --verify "${commit_ref:-HEAD}^{commit}")
    # The build below uses the working tree, so it must match the exported commit.
    if ! git diff --quiet HEAD; then
        echo "refusing to export: there are uncommitted changes" >&2
        exit 1
    fi

    # 1. Build with verified build and confirm the hash matches
    {{solana_verify}} build --library-name {{settlement_program}} -- ${feature_arg:+"$feature_arg"}
    built=$({{solana_verify}} get-executable-hash ./target/deploy/{{settlement_program}}.so | tail -n1)
    deployed=$({{solana_verify}} get-program-hash "{{programid}}" | tail -n1)
    if [ "$built" != "$deployed" ]; then
        echo "refusing to export: the build of $commit ($built) does not match the deployed program ($deployed)" >&2
        exit 1
    fi

    # 2. Write the command needed to export the metadata for the solana code to be verified
    # A zero price omits the priority-fee instruction, which has no effect inside a multisig vault transaction.
    {{solana_verify}} export-pda-tx \
        --compute-unit-price 0 \
        --program-id "{{programid}}" \
        --uploader "{{authority}}" \
        --library-name {{settlement_program}} \
        --commit-hash "$commit" \
        {{repo_url}} \
        -- ${feature_arg:+"$feature_arg"}

    # 3. Submit the verification job to the API
    # This needs to be executed after the multisig has executed the transaction, so we just print the command to execute instead
    echo
    echo "once the multisig has executed the transaction, queue the remote worker with:"
    echo "  {{solana_verify}} remote submit-job --program-id {{programid}} --uploader {{authority}}"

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

all: build bench test-js-client lint fmt-check fmt-check-js-client doc-dev
