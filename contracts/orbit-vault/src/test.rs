#![cfg(test)]
extern crate std;

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    token, Address, Env, String,
};

const PER_PAYMENT_CAP: i128 = 100;
const TOTAL_CAP: i128 = 250;
const FUNDED: i128 = 250;

struct Fixture {
    env: Env,
    client: OrbitVaultClient<'static>,
    token_client: token::TokenClient<'static>,
    owner: Address,
    supplier: Address,
    blocked: Address,
    expires_at: u64,
}

fn setup() -> Fixture {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = 1_000_000);
    let expires_at = 1_000_000 + 86_400;

    let owner = Address::generate(&env);
    let agent = Address::generate(&env);
    let supplier = Address::generate(&env);
    let blocked = Address::generate(&env);

    // Real Stellar Asset Contract in the test host, owner as admin.
    let sac = env.register_stellar_asset_contract_v2(owner.clone());
    let token_addr = sac.address();
    token::StellarAssetClient::new(&env, &token_addr).mint(&owner, &1_000);

    let contract_id = env.register(OrbitVault, ());
    let client = OrbitVaultClient::new(&env, &contract_id);
    client.initialize(
        &owner,
        &agent,
        &token_addr,
        &supplier,
        &PER_PAYMENT_CAP,
        &TOTAL_CAP,
        &expires_at,
    );
    client.fund(&owner, &FUNDED);

    Fixture {
        token_client: token::TokenClient::new(&env, &token_addr),
        env,
        client,
        owner,
        supplier,
        blocked,
        expires_at,
    }
}

fn invoice(env: &Env) -> String {
    String::from_str(env, "INV-001")
}

#[test]
fn allowed_pay_succeeds_and_updates_spent() {
    let f = setup();
    f.client.pay(&f.supplier, &40, &invoice(&f.env));
    assert_eq!(f.token_client.balance(&f.supplier), 40);
    let view = f.client.get_policy();
    assert_eq!(view.spent_total, 40);
    assert_eq!(view.remaining_cap, TOTAL_CAP - 40);
    assert_eq!(view.vault_balance, FUNDED - 40);
    assert!(!view.revoked);
}

#[test]
fn wrong_destination_is_blocked() {
    let f = setup();
    let result = f.client.try_pay(&f.blocked, &10, &invoice(&f.env));
    assert_eq!(result, Err(Ok(Error::WrongDestination)));
    assert_eq!(f.token_client.balance(&f.blocked), 0);
    assert_eq!(f.client.get_policy().spent_total, 0);
}

#[test]
fn over_per_payment_cap_is_blocked() {
    let f = setup();
    let result = f.client.try_pay(&f.supplier, &(PER_PAYMENT_CAP + 1), &invoice(&f.env));
    assert_eq!(result, Err(Ok(Error::OverPerPaymentCap)));
    assert_eq!(f.token_client.balance(&f.supplier), 0);
}

#[test]
fn over_total_cap_is_blocked() {
    let f = setup();
    f.client.pay(&f.supplier, &100, &invoice(&f.env));
    f.client.pay(&f.supplier, &100, &invoice(&f.env));
    // 200 spent; 51 more is within per-payment cap but over total cap 250.
    let result = f.client.try_pay(&f.supplier, &51, &invoice(&f.env));
    assert_eq!(result, Err(Ok(Error::OverTotalCap)));
    assert_eq!(f.client.get_policy().spent_total, 200);
    // Exactly reaching the total cap is allowed.
    f.client.pay(&f.supplier, &50, &invoice(&f.env));
    assert_eq!(f.client.get_policy().spent_total, TOTAL_CAP);
}

#[test]
fn expired_policy_is_blocked() {
    let f = setup();
    f.env.ledger().with_mut(|l| l.timestamp = f.expires_at + 1);
    let result = f.client.try_pay(&f.supplier, &10, &invoice(&f.env));
    assert_eq!(result, Err(Ok(Error::Expired)));
    assert_eq!(f.token_client.balance(&f.supplier), 0);
}

#[test]
fn pay_after_revoke_is_blocked_and_refund_returns_remainder() {
    let f = setup();
    f.client.pay(&f.supplier, &40, &invoice(&f.env));
    let owner_before = f.token_client.balance(&f.owner);
    let refunded = f.client.revoke_and_refund();
    assert_eq!(refunded, FUNDED - 40);
    assert_eq!(f.token_client.balance(&f.owner), owner_before + FUNDED - 40);
    assert!(f.client.get_policy().revoked);

    let result = f.client.try_pay(&f.supplier, &10, &invoice(&f.env));
    assert_eq!(result, Err(Ok(Error::Revoked)));
}

#[test]
fn double_revoke_is_blocked() {
    let f = setup();
    assert_eq!(f.client.revoke_and_refund(), FUNDED);
    let result = f.client.try_revoke_and_refund();
    assert_eq!(result, Err(Ok(Error::AlreadyRevoked)));
}
