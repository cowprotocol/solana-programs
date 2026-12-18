//! Plain test values shared across the workspace's crates. Kept free of any
//! SVM dependency so the lightweight interface and client crates can use it
//! without pulling in `litesvm` or `solana-sdk`.

pub mod account_meta;
pub mod account_view;
pub mod key;
pub mod pda;
