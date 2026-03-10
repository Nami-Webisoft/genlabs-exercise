use genie::contract;

/// Swap contract — a thin, per-user entry point into the Grand Exchange.
///
/// Each user installs their own `order` component. When they call `exchange()`,
/// their tokens are transferred into a dedicated GE escrow holder and a pending
/// intent is registered. If a matching counterparty exists the trade settles
/// immediately; otherwise the intent waits. The user can call `refund()` to
/// reclaim their escrowed tokens at any time (subject to GE expiry policy).
#[contract]
pub mod swap {
    pub mod root {
        use genie::{GvmComponentId, Result, deploy, installation_request};
        use crate::swap_models::SwapMetadata;

        pub struct SwapRoot {
            pub grand_exchange: GvmComponentId,
        }

        impl SwapRoot {
            /// Deploys the swap contract bound to a specific Grand Exchange root.
            #[deploy]
            pub async fn deploy(grand_exchange: GvmComponentId) -> Result<Self> {
                Ok(Self { grand_exchange })
            }

            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _role: SwapComponents,
            ) -> Result<SwapMetadata> {
                Ok(SwapMetadata {
                    grand_exchange: self.grand_exchange,
                })
            }
        }
    }

    pub mod order {
        use borsh::{BorshDeserialize, BorshSerialize};
        use genie::{GvmComponentId, GvmContract, Result, install, owner, view};
        use crate::swap_models::{OrderId, SwapMetadata};
        use erc20::Erc20Client;
        use grand_exchange::GrandExchangeClient;

        #[derive(BorshSerialize, BorshDeserialize)]
        pub struct Order {
            grand_exchange: GvmComponentId,
        }

        impl Order {
            #[install]
            pub async fn install(metadata: SwapMetadata) -> Result<Self> {
                Ok(Self {
                    grand_exchange: metadata.grand_exchange,
                })
            }

            /// Transfers `amount_give` tokens from `holder_give` into a dedicated escrow holder,
            /// then registers a pending intent with the Grand Exchange.
            ///
            /// `holder_receive`: the holder where received tokens should be delivered on settlement.
            ///
            /// Returns the `OrderId` assigned by the GE. If a matching counterparty
            /// already exists, the trade settles atomically inside `register_intent_or_trade`.
            #[owner]
            pub async fn exchange(
                &mut self,
                token_give: GvmContract,
                token_receive: GvmContract,
                holder_give: GvmComponentId,
                holder_receive: GvmComponentId,
                amount_give: u64,
                amount_want: u64,
            ) -> Result<OrderId> {
                // Step 1: install a dedicated escrow holder for this order's tokens.
                let escrow_holder = Erc20Client::installer()
                    .holder
                    .install(token_give.clone())
                    .await?;
                let escrow_holder = escrow_holder.installed_component;

                // Step 2: spend the caller's allowance to move tokens into the escrow holder.
                Erc20Client::new(holder_give)
                    .holder
                    .remote
                    .transfer_from(escrow_holder, amount_give)
                    .await?;

                // Step 3: approve the GE to call transfer_from on the escrow holder so it can
                // settle or refund without needing owner access.
                Erc20Client::new(escrow_holder)
                    .holder
                    .local
                    .approve(self.grand_exchange, amount_give)?;

                // Step 4: register intent with the GE, passing the pre-funded escrow holder.
                let ge = GrandExchangeClient::new(self.grand_exchange);
                let order_id = ge
                    .root
                    .remote
                    .register_intent_or_trade(
                        token_give,
                        token_receive,
                        escrow_holder,
                        holder_give,
                        holder_receive,
                        amount_give,
                        amount_want,
                    )
                    .await?;

                Ok(order_id)
            }

            /// Requests a refund for a pending order from the Grand Exchange.
            /// The GE validates expiry and returns the escrowed tokens to the caller.
            #[owner]
            pub async fn refund(&mut self, order_id: OrderId) -> Result<()> {
                let ge = GrandExchangeClient::new(self.grand_exchange);
                ge.root.remote.refund(order_id).await?;
                Ok(())
            }

            #[view]
            pub fn get_grand_exchange(&self) -> Result<GvmComponentId> {
                Ok(self.grand_exchange)
            }
        }
    }
}