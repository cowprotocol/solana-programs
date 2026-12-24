# CoW Protocol Solver Authority

The on-chain CoW Protocol solver authority program and the crates to interact with it.

## Program

The on-chain CoW Protocol solver authority program. It's designed to hold the solver authority role of the [settlement program](../settlement) and lets delegated accounts add and remove solvers.

The design of the program is documented in [DESIGN.md](./DESIGN.md).

## Interface (`cow-solver-authority-interface`)

Shared types and instruction builders for the CoW Protocol solver authority program.

Used by on-chain programs (to parse instruction bytes) and by off-chain code (to build them). Contains only the program's wire format, that is, what bytes go on the chain.

With the `program-binary` feature, it also exposes the compiled program of its release (`program_binary::PROD` and `program_binary::BARN`, the verified builds for each official deployment).

## Client (`cow-solver-authority-client`)

Off-chain helpers for building and submitting solver authority instructions.

Workflows on top of the interface. It defines ways for off-chain tools to interact with the program.

## How to deploy

Requires [Docker](https://docs.docker.com/engine/install/) (for the verified build step).

You will need a **deployer keypair**, a Solana wallet funded with enough SOL to cover program storage rent and transaction fees. This wallet becomes the **upgrade authority** for the deployed program.

There are two environments, each with its own deployment: barn (targets the staging settlement program) and prod (targets the production one). Both live on mainnet, like the settlement programs they target. The program builds in the address of the settlement program it targets, but not its own: the interface records each deployment's address (`ID`/`PROD_ID` and `BARN_ID`), and the recipe refuses to run unless the keypair/address you pass resolves to that environment's committed address.

Deploy either with:

```sh
just solver-authority::deploy "$ENV" "$PROGRAM" "$DEPLOYER_KEYFILE"
```

- `$ENV`: `barn` or `prod`.
- `$PROGRAM`: for a first deployment, the program keypair file; Solana derives the program address from it and registers the deployer as the upgrade authority. For an upgrade, the program address; the deployer must already be the upgrade authority.

The recipe covers both a first-time deploy and an upgrade, and finishes by initializing the program (a no-op if it's already initialized). Initialization only accepts the hardcoded `INITIALIZER` (the same as the settlement program's) as its payer, so on a first deployment the deployer must be `B6acm3swJK9pJ7fe4i4GQgP7x5A3RndvsdV2bKhcA1i5`. The deployer becomes the program's authority. It's the same deployer as for the settlement program, which keeps both roles: program authority and upgrade authority.

Verifying the deployment on-chain works as for the settlement program: see [its README](../settlement/README.md#verifying-the-deployment-on-chain), replacing `settlement` with `solver-authority` in the recipes.

### Publishing the cargo packages

Publishing the cargo packages follows [the settlement program's steps](../settlement/README.md#publishing-the-cargo-packages), but the packages are different: you need permission to publish `cow-solver-authority-interface` and `cow-solver-authority-client`, and you publish those whose version was bumped, e.g., both of them in one go:

```sh
cargo publish -p cow-solver-authority-interface -p cow-solver-authority-client
```

## Releases

A release is named after the version of the program crate (`solver-authority/program/Cargo.toml`).

The program's storage doesn't depend on the program version, so an upgrade keeps the program's state and delegates. There are two release flows:

- [First deployment](#first-deployment): a new program address, for the very first release or when the storage layout changes.
- [Upgrade](#upgrade): any other change to the program, deployed at the same address.

The [`cow` CLI](../test-cli) must be built from the current solver authority code, that is, the root `Cargo.toml` pins `cow-solver-authority-client` to its path. The deploy recipe runs the CLI.

### First deployment

- Create a new branch based off the `main` branch, pull the latest changes. Make sure there are no local changes (`git status --porcelain` is empty).
- [Bump the versions in the project](#bump-the-versions-in-the-project), if needed. `$VERSION` below is the new program version.
- Generate new accounts (`for env in prod barn; do solana-keygen new --no-bip39-passphrase -o "../solver-authority-v$VERSION-$env.json"; done`). These will be the addresses of the new deployment.
- Store the newly generated accounts in 1password (under "Solver authority account by version").
- Set the production address in `solana_pubkey::declare_id!` and `BARN_ID` in `solver-authority/interface/src/lib.rs` to the newly generated addresses.
- Write the release's program binaries into the interface: `just solver-authority::release-binaries`.
- Commit the code changes resulting from the steps above (excluding the keys of the generated accounts).
- Make sure your network is mainnet (`solana config set --url mainnet-beta`).
- Deploy on `ENV=barn`:
  - [Deploy the program](#how-to-deploy) with `PROGRAM="../solver-authority-v$VERSION-$ENV.json"`. The deployer keypair is in 1password (under "Solana Deployer").
  - Add the delegates currently used by other teams, as the program authority: `cargo run -p cow-test-cli -- --keypair "$DEPLOYER_KEYFILE" solver delegate add <delegate> --can-add --can-remove --program "$PROGRAM_ID"` (`$PROGRAM_ID` is the env's solver authority program address; drop the `--can-add`/`--can-remove` permissions a delegate shouldn't have).
- Deploy on `ENV=prod` as before once confirming that barn is healthy.
- Make sure the packages build as they'll be published: `cargo publish --dry-run -p cow-solver-authority-interface -p cow-solver-authority-client`.
- Create a PR with the changes and wait for approval.
- Once the PR is merged to `main`, check out that commit and [verify the deployment on-chain](../settlement/README.md#verifying-the-deployment-on-chain) for both barn and prod.
- [Publish the cargo packages](#publishing-the-cargo-packages).
- Create a [new GitHub release](https://github.com/cowprotocol/solana-programs/releases/new); in doing so, create a new tag like `solver-authority-v0.42.0`; title "Solver authority release, v0.42.0".
- In a new PR, pin `cow-solver-authority-client` in `test-cli/Cargo.toml` to the newly published version and [release the CLI](../test-cli/README.md#releasing-the-cli).
- Hand over the solver authority role, on `ENV=barn` and then on `ENV=prod` once confirming that barn is healthy:
  - Hand the settlement program's solver authority role to the program, as the settlement manager: `cargo run -p cow-test-cli -- --keypair "$MANAGER_KEYFILE" --program-id "$ENV" authority transfer solver-authority <state-pda>`, where `<state-pda>` is what `cargo run -p cow-test-cli -- solver authority show --program "$PROGRAM_ID"` prints. If the manager is a Squads multisig, add `--squads-multisig <multisig>` and have the multisig execute the proposal.
  - Smoke test: `cargo run -p cow-test-cli -- --program-id "$ENV" solver authority show` now finds the program without `--program`.

### Upgrade

- Create a new branch based off the `main` branch. Make sure there are no local changes (`git status --porcelain` is empty).
- [Bump the versions in the project](#bump-the-versions-in-the-project), bumping the crates that changed.
- Write the release's program binaries into the interface: `just solver-authority::release-binaries`.
- Commit the code changes resulting from the changes above.
- Make sure the packages build as they'll be published: `cargo publish --dry-run -p cow-solver-authority-interface -p cow-solver-authority-client`.
- Create a PR with the changes and wait for approval, then merge on `main`; check out main and pull the changes.
- [Upgrade](#how-to-deploy) `ENV=barn`.
- [Verify the deployment on-chain](../settlement/README.md#verifying-the-deployment-on-chain).
- Repeat the previous two steps with `ENV=prod`.
- [Publish the cargo packages](#publishing-the-cargo-packages).
- Create a [new GitHub release](https://github.com/cowprotocol/solana-programs/releases/new); in doing so, create a new tag like `solver-authority-v0.42.1337`; title "Solver authority release, v0.42.1337".

### Bump the versions in the project

Each crate has its own version in its `Cargo.toml`. Bump only the crates that changed, following semver for their own API:

- `solver-authority/interface`
- `solver-authority/program`
- `solver-authority/client`: if it needs a newer interface, also update the `version` of its interface dependencies.

Then run `just build` to update `Cargo.lock`.
