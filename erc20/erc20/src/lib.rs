#![no_std]

//! # Token Contract
//!
//! Minimal fungible token with `root` (mint, supply) and `holder` (balance, transfer).

extern crate alloc;

pub mod erc20_errors;
pub mod erc20_contract;

pub use erc20_contract::erc20::Erc20Client;
pub use erc20_errors::TokenError;