# CoW Protocol Solver Authority

The on-chain CoW Protocol solver authority program and the crates to interact with it.

## Program

The on-chain CoW Protocol solver authority program. It's designed to hold the solver authority role of the [settlement program](../settlement) and lets delegated accounts add and remove solvers.

The design of the program is documented in [DESIGN.md](./DESIGN.md).

## Interface (`cow-solver-authority-interface`)

Shared types and instruction builders for the CoW Protocol solver authority program.

Used by on-chain programs (to parse instruction bytes) and by off-chain code (to build them). Contains only the program's wire format, that is, what bytes go on the chain.

## Client (`cow-solver-authority-client`)

Off-chain helpers for building and submitting solver authority instructions.

Workflows on top of the interface. It defines ways for off-chain tools to interact with the program.
