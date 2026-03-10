use alloc::string::ToString;
use genie::error_type;

/// Possible errors for GrandExchange operations.
#[error_type]
pub enum GrandExchangeError {
    #[error("Unauthorised caller")]
    UnauthorizedCaller,
    #[error("Order not found")]
    OrderNotFound,
    #[error("Settlement failed — both parties have been refunded")]
    SettlementFailed,
    #[error("Refund failed")]
    RefundFailed,
    #[error("Internal Error: Overflow")]
    Overflow,
}