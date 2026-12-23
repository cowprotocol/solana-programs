//! Off-chain instruction builders and on-chain input parsers for the solver
//! authority program.
//!
//! Each submodule builds the [`solana_instruction::Instruction`] for a specific
//! instruction, encoding its discriminator (see
//! [`crate::SolverAuthorityInstruction`]) and laying out the required accounts.

use solana_program_error::ProgramError;

pub mod add_delegate;
pub mod add_solver;
pub mod initialize;
pub mod remove_delegate;
pub mod remove_solver;
pub mod transfer_authority;

#[derive(Clone, Copy, Debug, Eq, PartialEq, num_enum::TryFromPrimitive)]
#[repr(u8)]
#[num_enum(error_type(
    name = ProgramError,
    constructor = SolverAuthorityInstruction::unknown_discriminator,
))]
pub enum SolverAuthorityInstruction {
    /// Creates the singleton state PDA, recording the authority. Succeeds only
    /// once, and only when paid for by the hardcoded initializer.
    ///
    /// Same discriminator as the settlement program's `Initialize`.
    Initialize = 3,
    /// Transfers the authority to another account in a single step. Only the
    /// current authority may sign the transfer.
    ///
    /// Same discriminator as the settlement program's `TransferAuthority`.
    TransferAuthority = 7,
    /// Adds a solver to the settlement program through its own `AddSolver`,
    /// signed by the state PDA. Only a delegate allowed to add solvers may
    /// sign it.
    ///
    /// The discriminator is the settlement program's `AddSolver` one, so that
    /// both instructions share the same wire format.
    AddSolver = 8,
    /// Removes a solver from the settlement program through its own
    /// `RemoveSolver`, signed by the state PDA. Only a delegate allowed to
    /// remove solvers may sign it.
    ///
    /// The discriminator is the settlement program's `RemoveSolver` one, so
    /// that both instructions share the same wire format.
    RemoveSolver = 9,
    /// Creates a delegate's PDA, recording its permissions. Only the authority
    /// may sign it.
    ///
    /// Instructions the settlement program doesn't have start at 32, clear of
    /// the settlement program's discriminators with room for it to grow.
    AddDelegate = 32,
    /// Closes a delegate's PDA, sending its rent to a recipient. Only the
    /// authority may sign it.
    RemoveDelegate = 33,
}

impl SolverAuthorityInstruction {
    pub const fn discriminator(self) -> u8 {
        self as u8
    }

    fn unknown_discriminator(_: u8) -> ProgramError {
        ProgramError::InvalidInstructionData
    }
}

/// Recover the discriminator from the first byte of the payload and the
/// remaining bytes to parse.
/// Returns `InvalidInstructionData` for an insufficient length or an
/// unknown discriminator.
pub fn recover_discriminator(
    instruction_data: &[u8],
) -> Result<(SolverAuthorityInstruction, &[u8]), ProgramError> {
    let discriminator = instruction_data
        .first()
        .copied()
        .ok_or(ProgramError::InvalidInstructionData)
        .and_then(SolverAuthorityInstruction::try_from)?;
    Ok((discriminator, &instruction_data[1..]))
}

/// Shared components for parsing an instruction's input (data fields and
/// accounts).
///
/// Implementations declare which [`SolverAuthorityInstruction`] discriminator
/// they belong to and parse the remaining instruction data and accounts.
///
/// Parsing accounts is purely positional: they are picked out by their index in
/// the slice, never by inspecting them. The account type `A` is left generic so
/// the same layout can be parsed from any account representation, on-chain
/// (`solana_account_view::AccountView`) or off-chain.
pub trait InstructionInputParsing<'a, A>: Sized {
    const DISCRIMINATOR: SolverAuthorityInstruction;

    fn parse_body(instruction_data: &'a [u8], accounts: &'a [A]) -> Result<Self, ProgramError>;

    fn parse(instruction_data: &'a [u8], accounts: &'a [A]) -> Result<Self, ProgramError> {
        match recover_discriminator(instruction_data)? {
            (discriminator, remaining_data) if discriminator == Self::DISCRIMINATOR => {
                Self::parse_body(remaining_data, accounts)
            }
            _ => Err(ProgramError::InvalidInstructionData),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use solana_account_view::AccountView;

    #[test]
    fn input_parsing_rejects_different_discriminator() {
        struct TestInputParsing {}
        impl<'a> InstructionInputParsing<'a, AccountView> for TestInputParsing {
            const DISCRIMINATOR: SolverAuthorityInstruction =
                SolverAuthorityInstruction::Initialize;

            fn parse_body(
                _instruction_data: &'a [u8],
                _accounts: &'a [AccountView],
            ) -> Result<Self, ProgramError> {
                Ok(Self {})
            }
        }

        let mut data = [0; 42];
        let different_discriminator = SolverAuthorityInstruction::TransferAuthority;
        assert_ne!(TestInputParsing::DISCRIMINATOR, different_discriminator);
        data[0] = different_discriminator.discriminator();
        assert_eq!(
            TestInputParsing::parse(&data, &[]).err(),
            Some(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn rejects_empty_payload() {
        assert_eq!(
            recover_discriminator(&[]),
            Err(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn rejects_unknown_discriminator() {
        // 42 is outside the set of valid discriminators.
        assert_eq!(
            recover_discriminator(&[42]),
            Err(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn forwards_trailing_bytes() {
        assert!(matches!(
            recover_discriminator(&[
                SolverAuthorityInstruction::Initialize.discriminator(),
                42 // unused
            ]),
            Ok((SolverAuthorityInstruction::Initialize, [42])),
        ));
    }

    #[test]
    fn instruction_try_from_partitions_all_bytes() {
        for i in u8::MIN..=u8::MAX {
            match SolverAuthorityInstruction::try_from(i) {
                Ok(ix) => assert_eq!(ix as u8, i),
                Err(err) => assert_eq!(err, ProgramError::InvalidInstructionData),
            }
        }
    }

    #[test]
    fn instruction_try_from_matches_initialize() {
        assert_eq!(
            SolverAuthorityInstruction::try_from(3),
            Ok(SolverAuthorityInstruction::Initialize)
        );
    }

    #[test]
    fn initialize_discriminator_matches_settlement() {
        assert_eq!(
            SolverAuthorityInstruction::Initialize.discriminator(),
            cow_settlement_interface::SettlementInstruction::Initialize.discriminator(),
        );
    }

    #[test]
    fn transfer_authority_discriminator_matches_settlement() {
        assert_eq!(
            SolverAuthorityInstruction::TransferAuthority.discriminator(),
            cow_settlement_interface::SettlementInstruction::TransferAuthority.discriminator(),
        );
    }
}
