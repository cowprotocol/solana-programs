# Solver authority program high-level specs

The solver authority program holds the [solver authority](../settlement/DESIGN.md#authorities) role of the settlement program. It lets several accounts (_delegates_) add or remove solvers, each within the permissions granted to it by a single _authority_.

It uses a dedicated state account to:

- Store the authority.
- Sign for the solver authority role when calling the settlement program.

Its state is stored in a PDA generated using seed `["solver authority"]`.

## Program initialization

The state PDA is created once, after deployment, by the `Initialize` instruction, which sets the authority.
A hardcoded `INITIALIZER` is the only address allowed to call `Initialize`.

## Authority

The authority is the account that can add and remove delegates.

It can't add or remove solvers itself; to do so, it must add itself as a delegate.

### Updating the authority

The authority can transfer its role to another account with the `TransferAuthority` instruction, which sets the new authority in a single step.

## Delegates

A delegate is an account that can add solvers, remove solvers, or both.

Each delegate has its own PDA, generated using seed `["solver authority", delegate, "delegate"]`, that stores its permissions.

The authority adds a delegate with the `AddDelegate` instruction, which creates the delegate's PDA, and removes it with the `RemoveDelegate` instruction, which closes it and pays its rent to a recipient of the authority's choosing.
A delegate's permissions are changed by removing it and adding it again.

Removing a delegate doesn't affect the solvers it previously added or removed.

## Managing solvers

A delegate adds a solver with the `AddSolver` instruction and removes one with the `RemoveSolver` instruction, if it has the corresponding permission.
Each calls the instruction of the same name on the settlement program, signed by the state PDA.

Like in the settlement program, the caller pays for the space a new solver takes in the settlement state, and chooses where the rent freed by removing a solver goes.

## Interactions with the settlement program

The settlement program that the solver authority program calls is fixed at build time:

- The default build uses the prod settlement program.
- The `barn` feature uses the barn settlement program.
- A dedicated build option uses an arbitrary settlement program, for testing.

The solver authority program never transfers the solver authority role itself: once it holds the role, only the settlement manager can move it.

## How to enable

1. Deploy the program and call `Initialize`.
2. In the settlement program, call `TransferAuthority` for the solver authority role, with the solver authority program's state PDA as the new authority.

## How to disable

The settlement manager calls `TransferAuthority` for the solver authority role with a different account as the new authority.
Solvers approved by the solver authority contract will remain valid solvers.
