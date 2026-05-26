#![cfg(test)]

use crate::{Waste2WalletContract, Waste2WalletContractClient};
use soroban_sdk::{
    symbol_short,
    testutils::{Address as _, Ledger},
    token, Address, Env, Symbol,
};

// Helper function to create a mock token contract for testing
fn create_token_contract<'a>(env: &Env, admin: &Address) -> token::StellarAssetClient<'a> {
    let contract_address = env.register_stellar_asset_contract_v2(admin.clone());
    token::StellarAssetClient::new(env, &contract_address.address())
}

// Helper to set up a fully initialized contract with rates and junkshop
fn setup_contract<'a>(
    env: &Env,
) -> (
    Waste2WalletContractClient<'a>,
    Address,
    Address,
    Address,
    Address,
) {
    let contract_id = env.register(Waste2WalletContract, ());
    let client = Waste2WalletContractClient::new(env, &contract_id);

    let admin = Address::generate(env);
    let junkshop = Address::generate(env);
    let collector = Address::generate(env);

    // Create token and get its address
    let token_admin = Address::generate(env);
    let token_client = create_token_contract(env, &token_admin);
    let token_address = token_client.address.clone();

    // Initialize contract
    client.initialize(&admin, &token_address);

    // Register junkshop (requires admin auth)
    client
        .mock_auths(&[soroban_sdk::testutils::MockAuth {
            address: &admin,
            invoke: &soroban_sdk::testutils::MockAuthInvoke {
                contract: &contract_id,
                fn_name: "register_junkshop",
                args: (&junkshop,).into_val(env),
                sub_invokes: &[],
            },
        }])
        .register_junkshop(&junkshop);

    // Set material rate for PLASTIC: 500 units per kg
    let plastic: Symbol = symbol_short!("PLASTIC");
    client
        .mock_auths(&[soroban_sdk::testutils::MockAuth {
            address: &admin,
            invoke: &soroban_sdk::testutils::MockAuthInvoke {
                contract: &contract_id,
                fn_name: "set_material_rate",
                args: (&plastic, &500u64).into_val(env),
                sub_invokes: &[],
            },
        }])
        .set_material_rate(&plastic, &500u64);

    // Fund the contract with tokens for rewards
    token_client.mint(&contract_id, &1_000_000i128);

    (client, admin, junkshop, collector, token_address)
}

/// TEST 1: Happy path end-to-end transaction
/// Verifies complete flow: register → submit → verify → claim
#[test]
fn test_complete_recycling_flow() {
    let env = Env::default();
    env.mock_all_auths();

    let (client, _admin, junkshop, collector, token_address) = setup_contract(&env);
    let plastic: Symbol = symbol_short!("PLASTIC");

    // Step 1: Register collector
    client.register_user(&collector);

    // Verify registration
    let user = client.get_user(&collector);
    assert_eq!(user.address, collector);
    assert_eq!(user.total_weight_kg, 0);
    assert_eq!(user.submission_count, 0);

    // Step 2: Submit 2000 grams (2kg) of plastic
    let submission_id = client.submit_waste(&collector, &junkshop, &plastic, &2000u64);
    assert_eq!(submission_id, 1);

    // Verify submission created
    let submission = client.get_submission(&submission_id);
    assert_eq!(submission.collector, collector);
    assert_eq!(submission.weight_kg, 2000);
    assert!(!submission.verified);
    assert!(!submission.claimed);

    // Step 3: Junkshop verifies the submission
    client.verify_waste(&submission_id);

    let verified_submission = client.get_submission(&submission_id);
    assert!(verified_submission.verified);
    // Reward: 2000g * 500 / 1000 = 1000 tokens
    assert_eq!(verified_submission.reward_amount, 1000);

    // Step 4: Collector claims reward
    let token_client = token::Client::new(&env, &token_address);
    let balance_before = token_client.balance(&collector);

    client.claim_reward(&submission_id);

    // Verify token transfer
    let balance_after = token_client.balance(&collector);
    assert_eq!(balance_after - balance_before, 1000);

    // Verify submission marked as claimed
    let claimed_submission = client.get_submission(&submission_id);
    assert!(claimed_submission.claimed);

    // Verify user stats updated
    let updated_user = client.get_user(&collector);
    assert_eq!(updated_user.total_weight_kg, 2000);
    assert_eq!(updated_user.total_rewards, 1000);
    assert_eq!(updated_user.submission_count, 1);
}

/// TEST 2: Unauthorized junkshop cannot verify submissions
/// Ensures only registered junkshops can verify waste
#[test]
#[should_panic(expected = "Junkshop not authorized")]
fn test_unauthorized_junkshop_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (client, _admin, _junkshop, collector, _token_address) = setup_contract(&env);

    // Create an unauthorized junkshop
    let fake_junkshop = Address::generate(&env);
    let plastic: Symbol = symbol_short!("PLASTIC");

    // Register collector
    client.register_user(&collector);

    // Attempt to submit to unauthorized junkshop - should panic
    client.submit_waste(&collector, &fake_junkshop, &plastic, &1000u64);
}

/// TEST 3: Double-claim prevention
/// Ensures rewards cannot be claimed twice for the same submission
#[test]
#[should_panic(expected = "Reward already claimed")]
fn test_double_claim_prevented() {
    let env = Env::default();
    env.mock_all_auths();

    let (client, _admin, junkshop, collector, _token_address) = setup_contract(&env);
    let plastic: Symbol = symbol_short!("PLASTIC");

    // Complete a successful claim
    client.register_user(&collector);
    let submission_id = client.submit_waste(&collector, &junkshop, &plastic, &1000u64);
    client.verify_waste(&submission_id);
    client.claim_reward(&submission_id);

    // Attempt to claim again - should panic
    client.claim_reward(&submission_id);
}

/// TEST 4: State validation after transaction
/// Verifies all state changes are correctly persisted
#[test]
fn test_state_consistency_after_operations() {
    let env = Env::default();
    env.mock_all_auths();

    // Set a specific timestamp for testing
    env.ledger().with_mut(|li| {
        li.timestamp = 1700000000;
    });

    let (client, _admin, junkshop, collector, _token_address) = setup_contract(&env);
    let plastic: Symbol = symbol_short!("PLASTIC");

    // Register user and verify timestamp captured
    client.register_user(&collector);
    let user = client.get_user(&collector);
    assert_eq!(user.registered_at, 1700000000);

    // Submit multiple transactions
    let sub1 = client.submit_waste(&collector, &junkshop, &plastic, &1500u64);
    let sub2 = client.submit_waste(&collector, &junkshop, &plastic, &2500u64);

    // Verify submission counter increments correctly
    assert_eq!(sub1, 1);
    assert_eq!(sub2, 2);

    // Verify and claim both
    client.verify_waste(&sub1);
    client.verify_waste(&sub2);
    client.claim_reward(&sub1);
    client.claim_reward(&sub2);

    // Validate cumulative user stats
    let final_user = client.get_user(&collector);
    assert_eq!(final_user.total_weight_kg, 4000); // 1500 + 2500
    assert_eq!(final_user.total_rewards, 2000); // (1500*500/1000) + (2500*500/1000) = 750 + 1250
    assert_eq!(final_user.submission_count, 2);

    // Validate junkshop registration persists
    assert!(client.is_junkshop(&junkshop));
    assert!(!client.is_junkshop(&collector));

    // Validate material rate persists
    let rate = client.get_material_rate(&plastic);
    assert_eq!(rate.rate_per_kg, 500);
    assert!(rate.active);
}

/// TEST 5: Reward calculation correctness across material types
/// Verifies reward math is accurate for different materials and weights
#[test]
fn test_reward_calculation_accuracy() {
    let env = Env::default();
    env.mock_all_auths();

    let (client, admin, junkshop, collector, _token_address) = setup_contract(&env);
    let contract_id = client.address.clone();

    // Set up multiple material types with different rates
    let plastic: Symbol = symbol_short!("PLASTIC");
    let metal: Symbol = symbol_short!("METAL");
    let paper: Symbol = symbol_short!("PAPER");

    // PLASTIC already set to 500/kg in setup
    // Set METAL to 1500/kg (higher value)
    client
        .mock_auths(&[soroban_sdk::testutils::MockAuth {
            address: &admin,
            invoke: &soroban_sdk::testutils::MockAuthInvoke {
                contract: &contract_id,
                fn_name: "set_material_rate",
                args: (&metal, &1500u64).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .set_material_rate(&metal, &1500u64);

    // Set PAPER to 200/kg (lower value)
    client
        .mock_auths(&[soroban_sdk::testutils::MockAuth {
            address: &admin,
            invoke: &soroban_sdk::testutils::MockAuthInvoke {
                contract: &contract_id,
                fn_name: "set_material_rate",
                args: (&paper, &200u64).into_val(&env),
                sub_invokes: &[],
            },
        }])
        .set_material_rate(&paper, &200u64);

    // Test calculate_reward view function (no state change)
    // 3500g plastic at 500/kg = 3500 * 500 / 1000 = 1750
    assert_eq!(client.calculate_reward(&plastic, &3500u64), 1750);

    // 1200g metal at 1500/kg = 1200 * 1500 / 1000 = 1800
    assert_eq!(client.calculate_reward(&metal, &1200u64), 1800);

    // 5000g paper at 200/kg = 5000 * 200 / 1000 = 1000
    assert_eq!(client.calculate_reward(&paper, &5000u64), 1000);

    // Edge case: small amounts
    // 100g plastic at 500/kg = 100 * 500 / 1000 = 50
    assert_eq!(client.calculate_reward(&plastic, &100u64), 50);

    // Verify actual submission uses same calculation
    client.register_user(&collector);
    let sub_id = client.submit_waste(&collector, &junkshop, &metal, &1200u64);
    client.verify_waste(&sub_id);

    let submission = client.get_submission(&sub_id);
    assert_eq!(submission.reward_amount, 1800);
}
