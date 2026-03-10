use alloc::string::ToString;
use genie::error_type;

#[error_type]
pub enum TokenError {
    #[error("Insufficient balance: available {available}, required {required}")]
    InsufficientBalance { available: u64, required: u64 },
    #[error("Insufficient allowance: available {available}, required {required}")]
    InsufficientAllowance { available: u64, required: u64 },
    #[error("Internal Error: Overflow")]
    Overflow,
    #[error("Amount must be greater than zero")]
    ZeroAmount,
}