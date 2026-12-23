//! On-chain CoW Protocol solver authority program.

mod processor;

use pinocchio::entrypoint;
use processor::process_instruction;

entrypoint!(process_instruction);
