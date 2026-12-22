# Recipes shared by every on-chain program. A program's justfile sets these
# variables before importing this file:
#
# - `library_name`: the program's cargo library name (the on-chain artifact is
#   `<library_name>.so`).
# - `manifest`: the program crate's `Cargo.toml`, relative to the repository
#   root.
# - `interface`: the interface crate's directory, relative to the repository
#   root.
# - `release_envs`: the space-separated deployments (prod/barn) a release ships
#   a verified build for.
#
# Recipes run from the program's directory, so the scripts below move to the
# repository root, where the workspace and its `target/` live.

# Directory for locally-installed cargo packages.
cargo_root := justfile_directory() / ".cargo-root"
# The solana-verify binary that `install-solana-verify` produces.
solana_verify := cargo_root / "bin" / "solana-verify"
# The public repository URL.
repo_url := "https://github.com/cowprotocol/solana-programs"

# Install the pinned solana-verify on the current machine.
[private]
install-solana-verify:
    cargo install solana-verify --version "$(cat {{justfile_directory()}}/.solana-verify-version.txt)" --root {{cargo_root}}

# Confirm that the env is one of those the root justfile defines.
[private]
require-env env:
    @{{just_executable()}} --justfile "{{justfile()}}" require-env {{env}}

# Build the on-chain program (.so) for Solana prod.
build:
    cargo build-sbf --manifest-path {{justfile_directory() / manifest}}

# Build the program for `env` (prod/barn) with reproducible builds.
build-verified env: (require-env env) install-solana-verify
    #!/usr/bin/env bash
    set -euo pipefail
    cd "{{justfile_directory()}}"
    feature_arg=$({{just_executable()}} feature-args {{env}})
    {{solana_verify}} build --library-name {{library_name}} -- ${feature_arg:+"$feature_arg"}

# Write the verified build for each of `release_envs` into the interface crate, when cutting a release.
release-binaries: install-solana-verify
    #!/usr/bin/env bash
    set -euo pipefail
    cd "{{justfile_directory()}}"
    mkdir -p "{{interface}}/program-binary"
    for env in {{release_envs}}; do
        {{just_executable()}} --justfile "{{justfile()}}" require-env "$env"
        feature_arg=$({{just_executable()}} feature-args "$env")
        {{solana_verify}} build --library-name {{library_name}} -- ${feature_arg:+"$feature_arg"}
        cp "target/deploy/{{library_name}}.so" "{{interface}}/program-binary/{{library_name}}-$env.so"
    done

# Fail unless the interface crate's binaries are the verified builds of the program checked out at `source` (default: this checkout).
check-release-binaries source=justfile_directory(): install-solana-verify
    #!/usr/bin/env bash
    set -euo pipefail
    root="{{justfile_directory()}}"
    # A relative `source` is relative to where `just` was invoked.
    source_dir="{{join(invocation_directory(), source)}}"
    cd "$source_dir"
    for env in {{release_envs}}; do
        {{just_executable()}} --justfile "{{justfile()}}" require-env "$env"
        feature_arg=$({{just_executable()}} --justfile "{{justfile()}}" feature-args "$env")
        {{solana_verify}} build --library-name {{library_name}} -- ${feature_arg:+"$feature_arg"}
        committed="$root/{{interface}}/program-binary/{{library_name}}-$env.so"
        built_hash=$({{solana_verify}} get-executable-hash "target/deploy/{{library_name}}.so" | tail -n1)
        committed_hash=$({{solana_verify}} get-executable-hash "$committed" | tail -n1)
        if [ "$built_hash" != "$committed_hash" ]; then
            echo "$committed ($committed_hash) isn't the verified $env build of $source_dir ($built_hash): run \`just {{module_path()}}::release-binaries\` there" >&2
            exit 1
        fi
        echo "$env: $committed_hash"
    done

# Register the on-chain verification for an already-deployed program.
verify env programid keypair commit_hash="": (require-env env) install-solana-verify
    #!/usr/bin/env bash
    set -euo pipefail
    cd "{{justfile_directory()}}"
    feature_arg=$({{just_executable()}} feature-args {{env}})
    commit_arg=""
    if [ -n "{{commit_hash}}" ]; then
        commit_arg="--commit-hash={{commit_hash}}"
    fi
    # Step 1: write the otter-verify PDA, signed by the upgrade authority.
    {{solana_verify}} verify-from-repo \
        --keypair "{{keypair}}" \
        --program-id "{{programid}}" \
        --library-name {{library_name}} \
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
    cd "{{justfile_directory()}}"
    feature_arg=$({{just_executable()}} feature-args {{env}})
    commit=$(git rev-parse --verify "${commit_ref:-HEAD}^{commit}")
    # The build below uses the working tree, so it must match the exported commit.
    if ! git diff --quiet HEAD; then
        echo "refusing to export: there are uncommitted changes" >&2
        exit 1
    fi

    # 1. Build with verified build and confirm the hash matches
    {{solana_verify}} build --library-name {{library_name}} -- ${feature_arg:+"$feature_arg"}
    built=$({{solana_verify}} get-executable-hash ./target/deploy/{{library_name}}.so | tail -n1)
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
        --library-name {{library_name}} \
        --commit-hash "$commit" \
        {{repo_url}} \
        -- ${feature_arg:+"$feature_arg"}

    # 3. Submit the verification job to the API
    # This needs to be executed after the multisig has executed the transaction, so we just print the command to execute instead
    echo
    echo "once the multisig has executed the transaction, queue the remote worker with:"
    echo "  {{solana_verify}} remote submit-job --program-id {{programid}} --uploader {{authority}}"
