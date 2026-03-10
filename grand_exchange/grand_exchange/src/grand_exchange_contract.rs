use genie::contract;

/// Grand Exchange contract.
///
/// Acts as both order book and escrow. When a user registers an intent via
/// their swap component, the GE:
///   1. Receives a pre-funded escrow holder and the user's destination holder.
///   2. Checks for a matching pending intent — if found, settles immediately;
///      otherwise stores the intent.
///
/// On match, tokens are transferred from each escrow holder to each counterparty's
/// destination holder. If settlement fails, both parties are refunded.
/// Users can call `refund(order_id)` via their swap component to reclaim pending tokens.
#[contract]
pub mod grand_exchange {
    pub mod root {
        use alloc::vec::Vec;
        use borsh::{BorshDeserialize, BorshSerialize};
        use crate::grand_exchange_errors::GrandExchangeError;
        use crate::grand_exchange_contract::PendingIntent;
        use genie::{GvmContract, GvmComponentId, Result, deploy, ensure, public};
        use erc20::Erc20Client;

        #[derive(BorshSerialize, BorshDeserialize)]
        pub struct GrandExchangeRoot {
            next_order_id: u64,
            pending: Vec<PendingIntent>,
        }

        impl GrandExchangeRoot {
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self {
                    next_order_id: 1,
                    pending: Vec::new(),
                })
            }

            /// Called by a swap `order` component after it has funded a dedicated escrow holder.
            ///
            /// `escrow_holder`: pre-funded holder holding `amount_give` of `token_give`.
            /// `holder_receive`: the caller's holder that should receive `token_receive` on settlement.
            /// `holder_give`:    the caller's original holder, used as refund destination.
            ///
            /// Either matches and settles immediately, or stores the intent.
            /// `context().from` must be a component (the caller's swap order component).
            #[public]
            pub async fn register_intent_or_trade(
                &mut self,
                token_give: GvmContract,
                token_receive: GvmContract,
                escrow_holder: GvmComponentId,
                holder_give: GvmComponentId,
                holder_receive: GvmComponentId,
                amount_give: u64,
                amount_want: u64,
            ) -> Result<u64> {
                let swap_component = match Self::context().from {
                    genie::CallerIdentity::Component(id) => id,
                    _ => return Err(GrandExchangeError::UnauthorizedCaller.into()),
                };

                let order_id = self.next_order_id;
                self.next_order_id = self.next_order_id
                    .checked_add(1)
                    .ok_or(GrandExchangeError::Overflow)?;

                // Look for a matching intent: opposite direction, symmetric amounts.
                let match_idx = self.pending.iter().position(|i| {
                    i.token_give == token_receive
                        && i.token_receive == token_give
                        && i.amount_give == amount_want
                        && i.amount_want == amount_give
                });

                if let Some(idx) = match_idx {
                    let matched = self.pending.remove(idx);

                    // Send new user's escrowed tokens to matched user's destination holder.
                    let send_a = Erc20Client::new(escrow_holder)
                        .holder
                        .remote
                        .transfer_from(matched.holder_receive, amount_give)
                        .await;

                    // Send matched user's escrowed tokens to new user's destination holder.
                    let send_b = Erc20Client::new(matched.escrow_holder)
                        .holder
                        .remote
                        .transfer_from(holder_receive, matched.amount_give)
                        .await;

                    // If either leg fails, refund both parties to their original holders.
                    if send_a.is_err() || send_b.is_err() {
                        Erc20Client::new(escrow_holder)
                            .holder
                            .remote
                            .transfer_from(holder_give, amount_give)
                            .await
                            .map_err(|_| GrandExchangeError::RefundFailed)?;

                        Erc20Client::new(matched.escrow_holder)
                            .holder
                            .remote
                            .transfer_from(matched.holder_give, matched.amount_give)
                            .await
                            .map_err(|_| GrandExchangeError::RefundFailed)?;

                        return Err(GrandExchangeError::SettlementFailed.into());
                    }
                } else {
                    self.pending.push(PendingIntent {
                        order_id,
                        swap_component,
                        escrow_holder,
                        holder_give,
                        holder_receive,
                        token_give,
                        token_receive,
                        amount_give,
                        amount_want,
                    });
                }

                Ok(order_id)
            }

            /// Refunds escrowed tokens for a pending order back to the user's original holder.
            /// Only the original swap component may request a refund.
            #[public]
            pub async fn refund(&mut self, order_id: u64) -> Result<()> {
                let caller = match Self::context().from {
                    genie::CallerIdentity::Component(id) => id,
                    _ => return Err(GrandExchangeError::UnauthorizedCaller.into()),
                };

                let idx = self.pending.iter().position(|i| i.order_id == order_id)
                    .ok_or(GrandExchangeError::OrderNotFound)?;

                ensure!(
                    self.pending[idx].swap_component == caller,
                    GrandExchangeError::UnauthorizedCaller
                );

                let intent = self.pending.remove(idx);

                Erc20Client::new(intent.escrow_holder)
                    .holder
                    .remote
                    .transfer_from(intent.holder_give, intent.amount_give)
                    .await
                    .map_err(|_| GrandExchangeError::RefundFailed)?;

                Ok(())
            }
        }
    }
}

use borsh::{BorshDeserialize, BorshSerialize};
use genie::{GvmComponentId, GvmContract};

#[derive(Clone, BorshSerialize, BorshDeserialize)]
pub struct PendingIntent {
    pub order_id: u64,
    pub swap_component: GvmComponentId,
    pub escrow_holder: GvmComponentId,
    pub holder_give: GvmComponentId,
    pub holder_receive: GvmComponentId,
    pub token_give: GvmContract,
    pub token_receive: GvmContract,
    pub amount_give: u64,
    pub amount_want: u64,
}