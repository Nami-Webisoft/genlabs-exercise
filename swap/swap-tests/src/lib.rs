//! Swap Contract Test Crate
//!
//! Integration tests for the Swap + Grand Exchange + Token contracts.

use client_sdk_macros::generate_contract_client;

mod env_utils;

/// Contract client generated from the swap ABI.
#[generate_contract_client("../swap/artifacts/swap_modules.json")]
mod swap_contract {}

/// Contract client generated from the grand exchange ABI.
#[generate_contract_client("../../grand_exchange/grand_exchange/artifacts/grand_exchange_modules.json")]
mod ge_contract {}

/// Contract client generated from the token ABI.
#[generate_contract_client("../../erc20/erc20/artifacts/erc20_modules.json")]
mod erc20_contract {}

#[cfg(test)]
mod tests {
    use super::{ge_contract, swap_contract, erc20_contract};
    use client_sdk::types::{GvmComponentId, GvmContract};
    use gen_test_tools::{TestContext, test_context};
    use rstest::rstest;

    // -------------------------------------------------------------------------
    // Helpers
    // -------------------------------------------------------------------------

    async fn deploy_ge(ctx: &TestContext) -> (GvmComponentId, client_sdk::types::EntityId) {
        let ge_entity = ctx.new_entity();
        ctx.bootstrap_entities(&[ge_entity])
            .await
            .expect("bootstrap should succeed");
        let ge_client = ctx.sdk_client(ge_entity);
        let push_id = ge_contract::push_contract(ge_entity, &ge_client, tokio::fs::read)
            .await
            .expect("ge push should succeed");
        let deployed = ge_contract::deploy_contract(ge_entity, &ge_client, push_id)
            .await
            .expect("ge deploy should succeed");
        let ge_root_id = *deployed.component().component_id();
        (ge_root_id, ge_entity)
    }

    async fn deploy_token(ctx: &TestContext) -> (GvmComponentId, GvmContract) {
        let entity = ctx.new_entity();
        ctx.bootstrap_entities(&[entity])
            .await
            .expect("bootstrap should succeed");
        let client = ctx.sdk_client(entity);
        let push_id = erc20_contract::push_contract(entity, &client, tokio::fs::read)
            .await
            .expect("token push should succeed");
        let deployed = erc20_contract::deploy_contract(entity, &client, push_id)
            .await
            .expect("token deploy should succeed");
        let root_id = *deployed.component().component_id();
        let gvm = deployed.component().gvm_contract();
        (root_id, gvm)
    }

    async fn deploy_swap(ctx: &TestContext, ge_root_id: GvmComponentId) -> GvmContract {
        let deployer = ctx.new_entity();
        ctx.bootstrap_entities(&[deployer])
            .await
            .expect("bootstrap should succeed");
        let client = ctx.sdk_client(deployer);
        let push_id = swap_contract::push_contract(deployer, &client, tokio::fs::read)
            .await
            .expect("swap push should succeed");
        swap_contract::deploy_contract(deployer, &client, push_id, ge_root_id)
            .await
            .expect("swap deploy should succeed")
            .component()
            .gvm_contract()
    }

    /// Installs a token holder for `user_entity`, mints `amount` into it, and returns the holder ID.
    async fn mint_to_user(
        ctx: &TestContext,
        token_root_id: GvmComponentId,
        token_gvm: GvmContract,
        user_entity: client_sdk::types::EntityId,
        amount: u64,
    ) -> GvmComponentId {
        let user_client = ctx.sdk_client(user_entity);
        let holder_installed =
            erc20_contract::install_holder(user_entity, &user_client, token_gvm)
                .await
                .expect("holder install should succeed");
        let holder_id = *holder_installed.component().component_id();

        let minter = ctx.new_entity();
        ctx.bootstrap_entities(&[minter]).await.expect("minter bootstrap");
        erc20_contract::root::Root::new(token_root_id, ctx.sdk_client(minter))
            .mint(holder_id, amount)
            .await
            .expect("mint should submit")
            .wait_for_outcome()
            .await
            .expect("mint should succeed");

        holder_id
    }

    /// Installs an empty token holder for `user_entity` (no initial balance).
    async fn install_empty_holder(
        ctx: &TestContext,
        token_gvm: GvmContract,
        user_entity: client_sdk::types::EntityId,
    ) -> GvmComponentId {
        let user_client = ctx.sdk_client(user_entity);
        let holder_installed =
            erc20_contract::install_holder(user_entity, &user_client, token_gvm)
                .await
                .expect("empty holder install should succeed");
        *holder_installed.component().component_id()
    }

    /// Approves `spender` to call `transfer_from` on `holder` for up to `amount` tokens.
    async fn approve(
        ctx: &TestContext,
        holder_id: GvmComponentId,
        user_entity: client_sdk::types::EntityId,
        spender: GvmComponentId,
        amount: u64,
    ) {
        erc20_contract::holder::Holder::new(holder_id, ctx.sdk_client(user_entity))
            .approve(spender, amount)
            .await
            .expect("approve should submit")
            .wait_for_outcome()
            .await
            .expect("approve should succeed");
    }

    // -------------------------------------------------------------------------
    // Basic deployment
    // -------------------------------------------------------------------------

    #[rstest]
    #[tokio::test]
    async fn swap_deploy_test(#[future] test_context: TestContext) {
        super::env_utils::assert_gen_cli_available();
        let ctx = test_context.await;

        let (ge_root_id, _ge_entity) = deploy_ge(&ctx).await;
        deploy_swap(&ctx, ge_root_id).await;
    }

    // -------------------------------------------------------------------------
    // Happy path: two users exchange tokens, GE matches and settles
    // -------------------------------------------------------------------------

    #[rstest]
    #[tokio::test]
    async fn exchange_matches_and_settles(#[future] test_context: TestContext) {
        super::env_utils::assert_gen_cli_available();
        let ctx = test_context.await;

        let user_a = ctx.new_entity();
        let user_b = ctx.new_entity();
        ctx.bootstrap_entities(&[user_a, user_b])
            .await
            .expect("bootstrap should succeed");

        let (ge_root_id, _ge_entity) = deploy_ge(&ctx).await;
        let swap_ref = deploy_swap(&ctx, ge_root_id).await;

        let (token_a_root_id, token_a_gvm) = deploy_token(&ctx).await;
        let (token_b_root_id, token_b_gvm) = deploy_token(&ctx).await;

        // User A: has 100 token-A, wants to receive token-B.
        let holder_a_give = mint_to_user(&ctx, token_a_root_id, token_a_gvm.clone(), user_a, 100).await;
        let holder_a_receive = install_empty_holder(&ctx, token_b_gvm.clone(), user_a).await;

        // User B: has 50 token-B, wants to receive token-A.
        let holder_b_give = mint_to_user(&ctx, token_b_root_id, token_b_gvm.clone(), user_b, 50).await;
        let holder_b_receive = install_empty_holder(&ctx, token_a_gvm.clone(), user_b).await;

        // Install order components.
        let installed_a = swap_contract::install_order(user_a, &ctx.sdk_client(user_a), swap_ref.clone())
            .await
            .expect("order A install should succeed");
        let order_a_id = *installed_a.component().component_id();
        let order_a = installed_a.into_component();

        let installed_b = swap_contract::install_order(user_b, &ctx.sdk_client(user_b), swap_ref)
            .await
            .expect("order B install should succeed");
        let order_b_id = *installed_b.component().component_id();
        let order_b = installed_b.into_component();

        // Each user approves their order component to spend their give-holder.
        approve(&ctx, holder_a_give, user_a, order_a_id, 100).await;
        approve(&ctx, holder_b_give, user_b, order_b_id, 50).await;

        // User A: give 100 token-A, want 50 token-B.
        let order_id_a = order_a
            .exchange(token_a_gvm.clone(), token_b_gvm.clone(), holder_a_give, holder_a_receive, 100, 50)
            .await
            .expect("exchange A should submit")
            .wait_for_outcome()
            .await
            .expect("exchange A should succeed")
            .into_result();

        // User B: give 50 token-B, want 100 token-A. Matches user A's intent — settles atomically.
        order_b
            .exchange(token_b_gvm, token_a_gvm, holder_b_give, holder_b_receive, 50, 100)
            .await
            .expect("exchange B should submit")
            .wait_for_outcome()
            .await
            .expect("exchange B should succeed (matched and settled)");

        assert_eq!(order_id_a, 1);
    }

    // -------------------------------------------------------------------------
    // Pending intent: single exchange with no counterparty, order stored in GE
    // -------------------------------------------------------------------------

    #[rstest]
    #[tokio::test]
    async fn exchange_pending_no_match(#[future] test_context: TestContext) {
        super::env_utils::assert_gen_cli_available();
        let ctx = test_context.await;

        let user_a = ctx.new_entity();
        ctx.bootstrap_entities(&[user_a])
            .await
            .expect("bootstrap should succeed");

        let (ge_root_id, _ge_entity) = deploy_ge(&ctx).await;
        let swap_ref = deploy_swap(&ctx, ge_root_id).await;

        let (token_a_root_id, token_a_gvm) = deploy_token(&ctx).await;
        let (_token_b_root_id, token_b_gvm) = deploy_token(&ctx).await;

        let holder_a_give = mint_to_user(&ctx, token_a_root_id, token_a_gvm.clone(), user_a, 100).await;
        let holder_a_receive = install_empty_holder(&ctx, token_b_gvm.clone(), user_a).await;

        let installed = swap_contract::install_order(user_a, &ctx.sdk_client(user_a), swap_ref)
            .await
            .expect("order install should succeed");
        let order_a_id = *installed.component().component_id();
        let order_a = installed.into_component();

        approve(&ctx, holder_a_give, user_a, order_a_id, 100).await;

        // No counterparty — intent is stored as pending in the GE.
        let order_id = order_a
            .exchange(token_a_gvm, token_b_gvm, holder_a_give, holder_a_receive, 100, 50)
            .await
            .expect("exchange should submit")
            .wait_for_outcome()
            .await
            .expect("exchange should succeed")
            .into_result();

        assert_eq!(order_id, 1);
    }

    // -------------------------------------------------------------------------
    // Refund: user reclaims tokens from a pending (unmatched) order
    // -------------------------------------------------------------------------

    #[rstest]
    #[tokio::test]
    async fn refund_pending_order(#[future] test_context: TestContext) {
        super::env_utils::assert_gen_cli_available();
        let ctx = test_context.await;

        let user_a = ctx.new_entity();
        ctx.bootstrap_entities(&[user_a])
            .await
            .expect("bootstrap should succeed");

        let (ge_root_id, _ge_entity) = deploy_ge(&ctx).await;
        let swap_ref = deploy_swap(&ctx, ge_root_id).await;

        let (token_a_root_id, token_a_gvm) = deploy_token(&ctx).await;
        let (_token_b_root_id, token_b_gvm) = deploy_token(&ctx).await;

        let holder_a_give = mint_to_user(&ctx, token_a_root_id, token_a_gvm.clone(), user_a, 100).await;
        let holder_a_receive = install_empty_holder(&ctx, token_b_gvm.clone(), user_a).await;

        let installed = swap_contract::install_order(user_a, &ctx.sdk_client(user_a), swap_ref)
            .await
            .expect("order install should succeed");
        let order_a_id = *installed.component().component_id();
        let order_a = installed.into_component();

        approve(&ctx, holder_a_give, user_a, order_a_id, 100).await;

        let order_id = order_a
            .exchange(token_a_gvm, token_b_gvm, holder_a_give, holder_a_receive, 100, 50)
            .await
            .expect("exchange should submit")
            .wait_for_outcome()
            .await
            .expect("exchange should succeed")
            .into_result();

        // Reclaim escrowed tokens.
        order_a
            .refund(order_id)
            .await
            .expect("refund should submit")
            .wait_for_outcome()
            .await
            .expect("refund should succeed");
    }

    // -------------------------------------------------------------------------
    // Unauthorized refund: user B cannot refund user A's order
    // -------------------------------------------------------------------------

    #[rstest]
    #[tokio::test]
    async fn unauthorized_refund_rejected(#[future] test_context: TestContext) {
        super::env_utils::assert_gen_cli_available();
        let ctx = test_context.await;

        let user_a = ctx.new_entity();
        let user_b = ctx.new_entity();
        ctx.bootstrap_entities(&[user_a, user_b])
            .await
            .expect("bootstrap should succeed");

        let (ge_root_id, _ge_entity) = deploy_ge(&ctx).await;
        let swap_ref = deploy_swap(&ctx, ge_root_id).await;

        let (token_a_root_id, token_a_gvm) = deploy_token(&ctx).await;
        let (_token_b_root_id, token_b_gvm) = deploy_token(&ctx).await;

        let holder_a_give = mint_to_user(&ctx, token_a_root_id, token_a_gvm.clone(), user_a, 100).await;
        let holder_a_receive = install_empty_holder(&ctx, token_b_gvm.clone(), user_a).await;

        // User A registers a pending intent.
        let installed_a = swap_contract::install_order(user_a, &ctx.sdk_client(user_a), swap_ref.clone())
            .await
            .expect("order A install should succeed");
        let order_a_id = *installed_a.component().component_id();
        let order_a = installed_a.into_component();

        approve(&ctx, holder_a_give, user_a, order_a_id, 100).await;

        let order_id = order_a
            .exchange(token_a_gvm, token_b_gvm, holder_a_give, holder_a_receive, 100, 50)
            .await
            .expect("exchange should submit")
            .wait_for_outcome()
            .await
            .expect("exchange should succeed")
            .into_result();

        // User B installs their own order and tries to refund user A's order.
        // The GE rejects because order_b's component ID != the original swap_component.
        let order_b = swap_contract::install_order(user_b, &ctx.sdk_client(user_b), swap_ref)
            .await
            .expect("order B install should succeed")
            .into_component();
        let result = order_b
            .refund(order_id)
            .await
            .expect("refund should submit")
            .wait_for_outcome()
            .await;
        assert!(result.is_err(), "unauthorized refund must fail");
    }

    // -------------------------------------------------------------------------
    // Ownership: non-owner cannot call exchange (ignored: #[owner] not enforced in test validator)
    // -------------------------------------------------------------------------

    #[rstest]
    #[tokio::test]
    #[ignore = "TODO(GVM-458): #[owner] enforcement not yet active in test validator"]
    async fn non_owner_cannot_exchange(#[future] test_context: TestContext) {
        super::env_utils::assert_gen_cli_available();
        let ctx = test_context.await;

        let user_a = ctx.new_entity();
        let attacker = ctx.new_entity();
        ctx.bootstrap_entities(&[user_a, attacker])
            .await
            .expect("bootstrap should succeed");

        let (ge_root_id, _ge_entity) = deploy_ge(&ctx).await;
        let swap_ref = deploy_swap(&ctx, ge_root_id).await;

        let (token_a_root_id, token_a_gvm) = deploy_token(&ctx).await;
        let (_token_b_root_id, token_b_gvm) = deploy_token(&ctx).await;

        let holder_a_give = mint_to_user(&ctx, token_a_root_id, token_a_gvm.clone(), user_a, 100).await;
        let holder_a_receive = install_empty_holder(&ctx, token_b_gvm.clone(), user_a).await;

        let installed = swap_contract::install_order(user_a, &ctx.sdk_client(user_a), swap_ref)
            .await
            .expect("order install should succeed");
        let order_component_id = *installed.component().component_id();

        approve(&ctx, holder_a_give, user_a, order_component_id, 100).await;

        let result = swap_contract::order::Order::new(order_component_id, ctx.sdk_client(attacker))
            .exchange(token_a_gvm, token_b_gvm, holder_a_give, holder_a_receive, 100, 50)
            .await
            .expect("exchange should submit")
            .wait_for_outcome()
            .await;
        assert!(result.is_err(), "non-owner must not be able to call exchange");
    }

    // -------------------------------------------------------------------------
    // Ownership: non-owner cannot call refund (ignored: #[owner] not enforced in test validator)
    // -------------------------------------------------------------------------

    #[rstest]
    #[tokio::test]
    #[ignore = "TODO(GVM-458): #[owner] enforcement not yet active in test validator"]
    async fn non_owner_cannot_refund(#[future] test_context: TestContext) {
        super::env_utils::assert_gen_cli_available();
        let ctx = test_context.await;

        let user_a = ctx.new_entity();
        let attacker = ctx.new_entity();
        ctx.bootstrap_entities(&[user_a, attacker])
            .await
            .expect("bootstrap should succeed");

        let (ge_root_id, _ge_entity) = deploy_ge(&ctx).await;
        let swap_ref = deploy_swap(&ctx, ge_root_id).await;

        let (token_a_root_id, token_a_gvm) = deploy_token(&ctx).await;
        let (_token_b_root_id, token_b_gvm) = deploy_token(&ctx).await;

        let holder_a_give = mint_to_user(&ctx, token_a_root_id, token_a_gvm.clone(), user_a, 100).await;
        let holder_a_receive = install_empty_holder(&ctx, token_b_gvm.clone(), user_a).await;

        let installed = swap_contract::install_order(user_a, &ctx.sdk_client(user_a), swap_ref)
            .await
            .expect("order install should succeed");
        let order_component_id = *installed.component().component_id();
        let order_a = installed.into_component();

        approve(&ctx, holder_a_give, user_a, order_component_id, 100).await;

        let order_id = order_a
            .exchange(token_a_gvm, token_b_gvm, holder_a_give, holder_a_receive, 100, 50)
            .await
            .expect("exchange should submit")
            .wait_for_outcome()
            .await
            .expect("exchange should succeed")
            .into_result();

        let result = swap_contract::order::Order::new(order_component_id, ctx.sdk_client(attacker))
            .refund(order_id)
            .await
            .expect("refund should submit")
            .wait_for_outcome()
            .await;
        assert!(result.is_err(), "non-owner must not be able to call refund");
    }
}