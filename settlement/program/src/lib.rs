//! On-chain CoW Protocol settlement program.

pub mod pda;
mod processor;

use pda::ID;
use pinocchio::entrypoint;
use processor::process_instruction;

entrypoint!(process_instruction);
