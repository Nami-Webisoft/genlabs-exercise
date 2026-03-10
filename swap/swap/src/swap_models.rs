use borsh::{BorshDeserialize, BorshSerialize};
use genie::GvmComponentId;

/// Unique identifier for a pending order in the Grand Exchange.
pub type OrderId = u64;

/// Passed from swap root to installing order components via `installation_request`.
#[derive(Clone, BorshSerialize, BorshDeserialize)]
pub struct SwapMetadata {
    pub grand_exchange: GvmComponentId,
}