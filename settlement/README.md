# CoW Protocol Settlement

The on-chain CoW Protocol settlement program and the crates to interact with it.

## Program

The on-chain CoW Protocol settlement program.

## Interface (`cow-settlement-interface`)

Shared types and instruction builders for the CoW Protocol settlement program.

Used by on-chain programs (to parse instruction bytes) and by off-chain code (to build them). Contains only the protocol's wire format, that is, what bytes go on the chain.

With the `program-binary` feature, it also exposes the compiled program of its release (`program_binary::PROD` and `program_binary::BARN`, the verified builds for each official deployment).

## Client (`cow-settlement-client`)

Off-chain helpers for building and submitting settlement instructions.

Workflows on top of the interface. It defines ways for off-chain tools to interact with the program.

## Audit

The settlement program was audited by [Neodyme](https://neodyme.io). The report is in [`audits/`](./audits).

## Design

The design of the program is documented in [DESIGN.md](./DESIGN.md).
It contains a high-level technical description of what the program does and points out meaningful differences from the [Ethereum implementation](https://github.com/cowprotocol/contracts).

The security design is documented in [SECURITY_DESIGN.md](./SECURITY_DESIGN.md).
It lays out the security properties the program aims to guarantee, the trust scope, the privileged roles, and what is explicitly not guaranteed.

## How to build a verified (reproducible) build

Requires [Docker](https://docs.docker.com/engine/install/).

The program bakes in the address it will be deployed at, chosen at build time, so pass the target deployment as `$ENV` (either `prod` for production or `barn` for staging):

```sh
just settlement::build-verified "$ENV"
```

To build another checkout of the repository instead, for example a release, pass its path as a second argument.
The binary is written to that checkout's `target/deploy/`.

Verified builds are only available for the committed `prod` and `barn` addresses, since one can't pass build flags to a verified build process.

## How to deploy

Requires [Docker](https://docs.docker.com/engine/install/) (for the verified build step).

You will need a **deployer keypair** — a Solana wallet funded with enough SOL to cover program storage rent and transaction fees. This wallet becomes the **upgrade authority** for the deployed program.

> Do not fund the program address itself. Only the deployer wallet needs SOL.

There are two environments, each pinned to its own fixed address: barn (staging, used for testing) and prod (production, the actual contract).
Deploy either with `just settlement::deploy "$ENV" …`, where `$ENV` is `barn` or `prod`.

The recipe refuses to run unless the keypair/address you pass resolves to that environment's committed address.
It covers both a first-time deploy and an upgrade, and finishes by running the `initialize` script (a no-op if the program is already initialized).

For a one-off build at an arbitrary address use [`just settlement::deploy-at`](#one-off-example).

In the case of a first deployment, the deployer must be `B6acm3swJK9pJ7fe4i4GQgP7x5A3RndvsdV2bKhcA1i5`, otherwise initialization fails.

### Initial deployment

The program only works at the specified hardcoded addresses (either `PROD_ID` or `BARN_ID` from the interface), which its pinned state PDA is derived from. `initialize` rejects a deployment anywhere else.

`initialize` also only accepts the hardcoded `INITIALIZER` (`cow_settlement_interface::instruction::initialize::INITIALIZER`) as its payer, so the deployer keypair must be that key.

Pass the program keypair file as the first argument. Solana derives the program address from it and registers the deployer as the upgrade authority:

```sh
just settlement::deploy "$ENV" "$PROGRAM_KEYFILE" "$DEPLOYER_KEYFILE"
```

### Upgrading an existing program

> [!IMPORTANT]
> Before upgrading, if the storage format has been changed for any existing PDAs, ensure that the MINOR (aka v0.x.0) version in `settlement/interface/Cargo.toml` is bumped. This will relocate all program storage, preventing unintended collisions with incompatible data.

Pass the program's public key (address) as the first argument. The deployer wallet must already be the upgrade authority:

```sh
just settlement::deploy "$ENV" "$PROGRAM_ID" "$DEPLOYER_KEYFILE"
```

### Verifying the deployment on-chain

Since we use verified builds, we can have our program marked as verified on various block explorers. This is only possible on mainnet, not on testnets.

To do so, run this once the program is deployed and the matching source is pushed to the public repository:

```sh
just settlement::verify "$ENV" "$PROGRAM_ID" "$DEPLOYER_KEYFILE" <optional-commit-hash>
```

- `$ENV`: the environment it was built for (`prod` or `barn`).
- `$PROGRAM_ID`: the program address.
- `$DEPLOYER_KEYFILE`: the upgrade authority keypair.
- `<optional-commit-hash>`: the commit that will be verified; the latest commit on the default branch of the public repository otherwise.

If the upgrade authority is a multisig (e.g. Squads), print the transaction it has to execute instead:

```sh
just settlement::verify-multisig "$ENV" "$PROGRAM_ID" "$MULTISIG_VAULT"
```

Run the multisig command with the deployed commit checked out.

Import the printed base58 transaction into the multisig; once it has executed, run the `submit-job` command printed at the end. That last step needs no signature.

### Making the program immutable

This permanently removes the upgrade authority: the program can never be upgraded or closed again.
Do it only after the deployment is verified and the IDL is published, since both are written by the upgrade authority.

If the upgrade authority is a multisig, print the transaction it has to execute:

```sh
just finalize-multisig "$PROGRAM_ID" "$MULTISIG_VAULT"
```

Import the printed base64 transaction message into the multisig.
Once executed, `solana program show "$PROGRAM_ID"` reports `Authority: none`.

### Publishing the cargo packages

Authenticate your cargo cli with `cargo login`. Ensure you have permission to publish `cow-settlement-interface` and `cow-settlement-client`.

Then, publish the packages whose version was bumped, e.g., both of them in one go:

```sh
cargo publish -p cow-settlement-interface -p cow-settlement-client
```

### One-off example

```sh
solana config set --url devnet
just settlement::deploy-at "$PROGRAM_KEYFILE" "$DEPLOYER_KEYFILE"
```

`$PROGRAM_KEYFILE` may be an address in the case of an upgrade.

## Releases

There are two possible release flows:
- Program breaking change: the logic of the program changes meaningfully or there's some change on the layout of _any_ PDA.
- Patch update: it's mostly a hotfix for the program that doesn't meaningfully change the program state. The old client/interface should still work with the new program code.

You can use the settle CLI for a smoke test of the programs after a release. See `cargo run -p cow-test-cli -- sell --help` and `cargo run -p cow-test-cli -- settle --help`.

A release is named after the version of the program crate (`settlement/program/Cargo.toml`), which is also the version the IDL carries.

### Breaking change

Prerequisite: the CLI is built from the current settlement code, that is, the root `Cargo.toml` pins `cow-settlement-client` to `{ path = "settlement/client" }`. Both the deploy recipe and the solver onboarding run the CLI, and the published client doesn't know the new deployment.

- Create a new branch based off the `main` branch, pull the latest changes. Make sure there are no local changes (`git status --porcelain` is empty).
- Follow the instruction to [bump the versions in the project](#bump-the-versions-in-the-project), bumping the interface *by at least a minor version*. `$VERSION` below is the new interface version.
- Generate new accounts (`for env in prod barn; do solana-keygen new --no-bip39-passphrase -o "../deploy-v$VERSION-$env.json"; done`). These will be the addresses of the new deployment.
- Store the newly generated accounts in 1password (under "Settlement account by version").
- Update the production address in `solana_pubkey::declare_id!` and `BARN_ID` in `settlement/interface/src/lib.rs` to the newly generated addresses (search and replace).
- Update the state PDA bytes in the IDL (use the test to see the bytes to change).
- Write the release's program binaries into the interface: `just settlement::release-binaries`.
- Commit the code changes resulting from the steps above (excluding the key of the generated account).
- Switch your network to devnet (`solana config set --url devnet`).
- Deploy on `ENV=barn`.
  - [Deploy the programs](#how-to-deploy): `PROGRAM_KEYFILE="../deploy-v$VERSION-$ENV.json"`. The deployer keypair is in 1password (under "Solana Deployer"). The program keypair file is the key that was generated before.
  - Switch your network to mainnet (`solana config set --url mainnet-beta`).
  - Authorize all [currently existing solvers](https://app.notion.com/p/cownation/Solvers-for-Solana-Dev-Contracts-3ca8da5f04ca80968642e85640178cbd) using the solver CLI (`cargo run -p cow-test-cli -- solver add --keypair "$DEPLOYER_KEYFILE" --program-id "$ENV" <solver-address>`).
- Deploy on `ENV=prod` as before once confirming that barn is healthy.
- Make sure the packages build as they'll be published: `cargo publish --dry-run -p cow-settlement-interface -p cow-settlement-client`.
- Create a PR with the changes and wait for approval.
- (Only for `ENV=prod`!) [Publish the IDL](#publishing-the-idl).
- Once the PR is merged to `main`, check out that commit and [verify the deployment on-chain](#verifying-the-deployment-on-chain) for both barn and prod.
- Check that the interface ships the verified builds of this commit, in case the program changed after writing them: `just settlement::check-release-binaries`.
- [Publish the cargo packages](#publishing-the-cargo-packages).
- Create a [new GitHub release](https://github.com/cowprotocol/solana-programs/releases/new); in doing so, create a new tag like `settlement-v0.42.0`; title "Settlement release, v0.42.0".
- In a new PR, pin `cow-settlement-client` to the newly published version and [release the CLI](../test-cli/README.md#releasing-the-cli).

### Patch update

- Create a new branch based off the `main` branch. Make sure there are no local changes (`git status --porcelain` is empty).
- Follow the instruction to [bump the versions in the project](#bump-the-versions-in-the-project), bumping the crates that changed by a patch version.
- Write the release's program binaries into the interface: `just settlement::release-binaries`.
- Commit the code changes resulting from the changes above.
- Make sure the packages build as they'll be published: `cargo publish --dry-run -p cow-settlement-interface -p cow-settlement-client`.
- Create a PR with the changes and wait for approval, then merge on `main`; check out main and pull the changes.
- [Upgrade](#how-to-deploy) `ENV=barn`.
- [Verify the deployment on-chain](#verifying-the-deployment-on-chain).
- Repeat the previous two steps with `ENV=prod`.
- Only for `prod`, [publish the IDL](#publishing-the-idl), if changed.
- Check that the interface ships the verified builds of this commit, in case the program changed after writing them: `just settlement::check-release-binaries`.
- [Publish the cargo packages](#publishing-the-cargo-packages).
- Create a [new GitHub release](https://github.com/cowprotocol/solana-programs/releases/new); in doing so, create a new tag like `settlement-v0.42.1337`; title "Settlement release, v0.42.1337".

### Bump the versions in the project

Each crate has its own version in its `Cargo.toml`. Bump only the crates that changed, following semver for their own API:

- `settlement/interface`: its MAJOR.MINOR version is part of every PDA's seeds. Bump the minor version if and only if the storage layout changes: this relocates all program storage, so it requires a new deployment. Any other change is a patch bump.
- `settlement/program`: the IDL carries this version, so also update `metadata.version` in `settlement/idl/cow_settlement.json` and the version of `settlement/idl/Cargo.toml` (the IDL tests compare the two).
- `settlement/client`: if it needs a newer interface, also update the `version` of its interface dependencies.
- `settlement/idl/client/js/package.json`: the version of the JS client package.

Then run `just build` to update `Cargo.lock`.

### Publishing the IDL

Use the following command to publish the IDL.
Block explorers will then use the IDL to show decoded transactions to the user.

```sh
PROGRAM_ID="the IDL will be registered for the program at the address specified in this string"
npx @solana-program/program-metadata@v0.9.3 write idl "$PROGRAM_ID" ./settlement/idl/cow_settlement.json --keypair "$DEPLOYER_KEYFILE"
```

The IDL is only available for the `prod` environment.
