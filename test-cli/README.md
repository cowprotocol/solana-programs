# CoW Protocol Solana CLI (`cow-test-cli`)

The `cow` CLI for developing and testing against the deployed CoW Protocol Solana programs: initializing the program, placing and settling orders, and managing solvers, buffers, and authorities.
It can also propose its transactions to a Squads multisig instead of sending them.

```sh
cargo run -p cow-test-cli -- --help
```

## Releasing the CLI

- To support a new program release, update the pin to the newly published client version.
- Bump the version in `test-cli/Cargo.toml` and merge the changes on `main`.
- Publish it: `cargo publish -p cow-test-cli`.
- Create a [new GitHub release](https://github.com/cowprotocol/solana-programs/releases/new); in doing so, create a new tag like `cow-test-cli-v0.42.1337`; title "CLI release, v0.42.1337". The tag also publishes the CLI Docker image.
