# CoW Protocol on Solana

[CoW Protocol](https://cow.fi) is an open-source trading protocol that settles user intents in batch auctions. It supports direct matching between users (Coincidence of Wants) as well as on-chain liquidity sources.

This repository hosts the Solana implementation. The protocol is also live on Ethereum and other EVM chains; the Solidity contracts are at [cowprotocol/contracts](https://github.com/cowprotocol/contracts).

## Programs

- [Settlement](./settlement): the program that settles user intents. Its README covers the audit, the design documents, deployment, and releases.
- [Solver authority](./solver-authority): the program that holds the settlement program's solver authority role and lets delegated accounts add and remove solvers.

## Development

Install the Solana toolchain (Rust, Solana CLI, and friends) by following the [Solana quick setup](https://solana.com/docs/intro/installation).

A Node.JS runtime is also necessary for generating client libraries from the IDL.

Common dev tasks are exposed via [`just`](https://just.systems/) recipes (see `Justfile`).
Most package managers provide this package, see [list of available Just packages](https://just.systems/man/en/packages.html).
Run `just` to see what's available. Recipes specific to one program are grouped in its module, e.g., `just settlement::deploy` (or equivalently, `just settlement deploy`).

## Repository layout

The repository is a Cargo workspace. Each on-chain program has its own directory following the program / client / interface split, alongside shared tooling:

- [`dev/`](./dev): dev tools, for example, `just` recipes shared by all programs.
- [`settlement/`](./settlement): the settlement program.
  - [`settlement/client/`](./settlement/client): off-chain client helpers that re-export the builders from `interface` and add small convenience wrappers.
  - [`settlement/idl/`](./settlement/idl): the IDL of the settlement program, the tests that check it against the Rust source, and its generated associated client libraries.
    - [`settlement/idl/client/js/`](./settlement/idl/client/js/): A Typescript client generated from the IDL
  - [`settlement/interface/`](./settlement/interface): shared types and the `Instruction` builders. Depends only on the lightweight crates so it can be consumed from both on-chain and off-chain code.
  - [`settlement/program/`](./settlement/program): the on-chain settlement program.
- [`solver-authority/`](./solver-authority): the solver authority program.
  - [`solver-authority/client/`](./solver-authority/client): off-chain client helpers built on top of `interface`.
  - [`solver-authority/interface/`](./solver-authority/interface): shared types and the `Instruction` builders.
  - [`solver-authority/program/`](./solver-authority/program): the on-chain solver authority program.
- [`test-cli/`](./test-cli): the `cow` CLI for interacting with the deployed programs. It depends on the published releases of the program crates, so it keeps working with the deployed programs while the code here moves ahead.
- [`testing/`](./testing): crates shared by the workspace's tests.
  - [`testing/cpi-caller/`](./testing/cpi-caller): a program for testing cross-program invocations.
  - [`testing/fixtures/`](./testing/fixtures): plain test values with no SVM dependency.
  - [`testing/svm/`](./testing/svm): LiteSVM helpers for the programs' integration tests.

### How to build

Build an on-chain program, e.g., settlement (produces `target/deploy/cow_settlement.so`):

```sh
just settlement::build
```

Build everything except IDL client libraries (workspace crates plus the on-chain programs):

```sh
just build
```

The IDL client libraries can be generated with:

```sh
just generate
```

### How to test

```sh
just test
```

The IDL client libraries can be tested with:

```sh
just test-idl-generated
```

### Benchmarks

`just bench` runs the test suite and regenerates each program's `<program>/bench-report.json`:

```sh
just bench
```

## Releases

Each program and its crates are released on their own, and every crate has its own version. See the program's README for its release process, e.g., [settlement](./settlement/README.md#releases), and the [CLI's README](./test-cli/README.md#releasing-the-cli) for releasing the CLI.

## License

[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](./COPYING.MIT) [![License: Apache v2.0](https://img.shields.io/badge/License-Apache_2.0-green.svg)](./COPYING.APACHE) [![License: LGPL v3](https://img.shields.io/badge/License-LGPLv3-blue.svg)](./COPYING.LESSER)

The core settlement program rust crate is licensed under the terms of the GNU Lesser General Public License v3.0.

All other crates are dual licensed under the terms of the MIT or Apache 2.0 license.

Copyright (c) 2026 CoW Foundation
