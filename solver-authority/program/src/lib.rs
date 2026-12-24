//! On-chain CoW Protocol solver authority program.

mod processor;
pub mod settlement;

use pinocchio::entrypoint;
use processor::process_instruction;

entrypoint!(process_instruction);
