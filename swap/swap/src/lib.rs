#![no_std]

//! # Swap Contract

extern crate alloc;

pub mod swap_models;
pub mod swap_errors;
pub mod swap_contract;

pub use swap_contract::swap::SwapClient;
pub use swap_errors::SwapError;