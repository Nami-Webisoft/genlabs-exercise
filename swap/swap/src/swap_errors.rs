use alloc::string::ToString;
use genie::error_type;

/// Possible errors for Swap operations.
#[error_type]
pub enum SwapError {
    #[error("Unauthorised caller")]
    UnauthorizedCaller,
    #[error("Internal Error: Overflow")]
    OverflowError,
    #[error("Not enough funds: available {available}, required {required}")]
    InsufficientBalance { available: u64, required: u64 },
    #[error("Token transfer to escrow failed")]
    EscrowTransferFailed,
    #[error("Failed to register intent with grand exchange")]
    RegisterIntentFailed,
}