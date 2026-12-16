# CoW Protocol Settlement

The on-chain CoW Protocol settlement program and the crates to interact with it.

## Program

The on-chain CoW Protocol settlement program.

## Interface (`cow-settlement-interface`)

Shared types and instruction builders for the CoW Protocol settlement program.

Used by on-chain programs (to parse instruction bytes) and by off-chain code (to build them). Contains only the protocol's wire format, that is, what bytes go on the chain.

## Client (`cow-settlement-client`)

Off-chain helpers for building and submitting settlement instructions.

Workflows on top of the interface. It defines ways for off-chain tools to interact with the program.
