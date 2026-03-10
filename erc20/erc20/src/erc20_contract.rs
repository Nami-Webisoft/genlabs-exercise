use genie::contract;

/// ERC20-like minimal fungible token contract.
///
/// - `root`: deployed once per token type; tracks total supply; mints into holder components.
/// - `holder`: one per user/entity; holds a balance; supports transfer to other holders.
#[contract]
pub mod erc20 {
    pub mod root {
        use borsh::{BorshDeserialize, BorshSerialize};
        use genie::{Result, deploy, installation_request, owner, view};
        use crate::erc20_contract::Erc20Metadata;

        #[derive(BorshSerialize, BorshDeserialize)]
        pub struct Erc20Root {
            total_supply: u64,
        }

        impl Erc20Root {
            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self { total_supply: 0 })
            }

            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _role: Erc20Components,
            ) -> Result<Erc20Metadata> {
                Ok(Erc20Metadata {
                    token_contract: Self::context().to.header().contract().clone(),
                })
            }

            /// Mints `amount` tokens directly into a holder component.
            #[owner]
            pub async fn mint(&mut self, holder: genie::GvmComponentId, amount: u64) -> Result<()> {
                use crate::erc20_errors::TokenError;
                use genie::ensure;

                ensure!(amount > 0, TokenError::ZeroAmount);

                self.total_supply = self.total_supply
                    .checked_add(amount)
                    .ok_or(TokenError::Overflow)?;

                let client = Self::client(holder);
                client.holder.remote.credit(amount).await?;

                Ok(())
            }

            #[view]
            pub fn get_total_supply(&self) -> Result<u64> {
                Ok(self.total_supply)
            }
        }
    }

    pub mod holder {
        use alloc::vec::Vec;
        use borsh::{BorshDeserialize, BorshSerialize};
        use genie::{GvmComponentId, Result, ensure, install, owner, public, view};
        use crate::erc20_contract::Erc20Metadata;
        use crate::erc20_errors::TokenError;

        #[derive(Clone, BorshSerialize, BorshDeserialize)]
        pub struct Allowance {
            pub spender: GvmComponentId,
            pub amount: u64,
        }

        #[derive(BorshSerialize, BorshDeserialize)]
        pub struct TokenHolder {
            balance: u64,
            allowances: Vec<Allowance>,
        }

        impl TokenHolder {
            #[install]
            pub async fn install(_metadata: Erc20Metadata) -> Result<Self> {
                Ok(Self { balance: 0, allowances: Vec::new() })
            }

            /// Authorises `spender` to call `transfer_from` for up to `amount` tokens.
            #[owner]
            pub fn approve(&mut self, spender: GvmComponentId, amount: u64) -> Result<()> {
                if let Some(entry) = self.allowances.iter_mut().find(|a| a.spender == spender) {
                    entry.amount = amount;
                } else {
                    self.allowances.push(Allowance { spender, amount });
                }
                Ok(())
            }

            /// Transfers `amount` tokens to another holder. Only callable by the owner.
            #[owner]
            pub async fn transfer(&mut self, to: GvmComponentId, amount: u64) -> Result<()> {
                Self::do_transfer(self, to, amount).await
            }

            /// Transfers `amount` tokens on behalf of this holder, consuming the caller's allowance.
            #[public]
            pub async fn transfer_from(&mut self, to: GvmComponentId, amount: u64) -> Result<()> {
                let caller = match Self::context().from {
                    genie::CallerIdentity::Component(id) => id,
                    _ => return Err(TokenError::InsufficientAllowance { available: 0, required: amount }.into()),
                };

                let entry = self.allowances.iter_mut()
                    .find(|a| a.spender == caller)
                    .ok_or(TokenError::InsufficientAllowance { available: 0, required: amount })?;

                ensure!(
                    entry.amount >= amount,
                    TokenError::InsufficientAllowance {
                        available: entry.amount,
                        required: amount,
                    }
                );

                entry.amount = entry.amount
                    .checked_sub(amount)
                    .ok_or(TokenError::Overflow)?;

                Self::do_transfer(self, to, amount).await
            }

            /// Returns the remaining allowance for `spender`.
            #[view]
            pub fn get_allowance(&self, spender: GvmComponentId) -> Result<u64> {
                Ok(self.allowances.iter()
                    .find(|a| a.spender == spender)
                    .map_or(0, |a| a.amount))
            }

            /// Credits `amount` tokens to this holder. Called by `transfer`, `transfer_from`, or `mint`.
            #[public]
            pub fn credit(&mut self, amount: u64) -> Result<()> {
                self.balance = self.balance
                    .checked_add(amount)
                    .ok_or(TokenError::Overflow)?;
                Ok(())
            }

            #[view]
            pub fn get_balance(&self) -> Result<u64> {
                Ok(self.balance)
            }

            async fn do_transfer(&mut self, to: GvmComponentId, amount: u64) -> Result<()> {
                ensure!(amount > 0, TokenError::ZeroAmount);
                ensure!(
                    self.balance >= amount,
                    TokenError::InsufficientBalance {
                        available: self.balance,
                        required: amount,
                    }
                );

                self.balance = self.balance
                    .checked_sub(amount)
                    .ok_or(TokenError::Overflow)?;

                let result = Self::client(to).holder.remote.credit(amount).await;

                if let Err(e) = result {
                    self.balance = self.balance
                        .checked_add(amount)
                        .ok_or(TokenError::Overflow)?;
                    return Err(e.into());
                }

                Ok(())
            }
        }
    }
}

use borsh::{BorshDeserialize, BorshSerialize};
use genie::GvmContract;

/// Passed from root to installing holder components.
#[derive(Clone, BorshSerialize, BorshDeserialize)]
pub struct Erc20Metadata {
    pub token_contract: GvmContract,
}