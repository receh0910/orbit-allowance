#![cfg(test)]
extern crate std;

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    token, Address, BytesN, Env, String, Vec,
};

const NOW: u64 = 1_000_000;
const PER_PAYMENT_CAP: i128 = 100;
const TOTAL_CAP: i128 = 1_000;
const WINDOW_CAP: i128 = 150;
const WINDOW_SECONDS: u64 = 86_400; // rolling 24h
const FUNDED: i128 = 1_000;

struct Fixture {
    env: Env,
    client: OrbitVaultV2Client<'static>,
    token_client: token::TokenClient<'static>,
    owner: Address,
    agent: Address,
    token_addr: Address,
    supplier: Address,
    supplier2: Address,
    blocked: Address,
    expires_at: u64,
}

fn setup() -> Fixture {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = NOW);
    let expires_at = NOW + 7 * 86_400;

    let owner = Address::generate(&env);
    let agent = Address::generate(&env);
    let supplier = Address::generate(&env);
    let supplier2 = Address::generate(&env);
    let blocked = Address::generate(&env);

    // Real Stellar Asset Contract in the test host, owner as admin.
    let sac = env.register_stellar_asset_contract_v2(owner.clone());
    let token_addr = sac.address();
    token::StellarAssetClient::new(&env, &token_addr).mint(&owner, &10_000);

    // Policy is set by the constructor at registration; there is no
    // initialize call to make (or for anyone else to race).
    let mut suppliers = Vec::new(&env);
    suppliers.push_back(supplier.clone());
    let contract_id = env.register(
        OrbitVaultV2,
        (
            owner.clone(),
            agent.clone(),
            token_addr.clone(),
            suppliers,
            PER_PAYMENT_CAP,
            TOTAL_CAP,
            WINDOW_CAP,
            WINDOW_SECONDS,
            expires_at,
        ),
    );
    let client = OrbitVaultV2Client::new(&env, &contract_id);
    client.fund(&owner, &FUNDED);

    Fixture {
        token_client: token::TokenClient::new(&env, &token_addr),
        env,
        client,
        owner,
        agent,
        token_addr,
        supplier,
        supplier2,
        blocked,
        expires_at,
    }
}

fn invoice_id(env: &Env, n: u8) -> BytesN<32> {
    BytesN::from_array(env, &[n; 32])
}

/// Approve an invoice expiring in one day, ref "INV-<n>".
fn approve(f: &Fixture, n: u8, supplier: &Address, max_amount: i128) {
    f.client.approve_invoice(
        &invoice_id(&f.env, n),
        supplier,
        &max_amount,
        &(NOW + 86_400),
        &String::from_str(&f.env, "INV-TEST"),
    );
}

#[test]
fn constructor_sets_policy_immediately() {
    let f = setup();
    let view = f.client.get_policy();
    assert_eq!(view.owner, f.owner);
    assert_eq!(view.agent, f.agent);
    assert_eq!(view.suppliers.len(), 1);
    assert_eq!(view.per_payment_cap, PER_PAYMENT_CAP);
    assert_eq!(view.total_cap, TOTAL_CAP);
    assert_eq!(view.window_cap, WINDOW_CAP);
    assert_eq!(view.window_seconds, WINDOW_SECONDS);
    assert_eq!(view.window_spent, 0);
    assert_eq!(view.spent_total, 0);
    assert_eq!(view.vault_balance, FUNDED);
    assert!(!view.revoked);
    assert!(f.client.is_supplier(&f.supplier));
    assert!(!f.client.is_supplier(&f.blocked));
}

fn register_with(
    per_payment_cap: i128,
    suppliers_empty: bool,
    expires_at: u64,
) -> Address {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = NOW);
    let owner = Address::generate(&env);
    let agent = Address::generate(&env);
    let supplier = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(owner.clone());
    let mut suppliers = Vec::new(&env);
    if !suppliers_empty {
        suppliers.push_back(supplier);
    }
    env.register(
        OrbitVaultV2,
        (
            owner,
            agent,
            sac.address(),
            suppliers,
            per_payment_cap,
            TOTAL_CAP,
            WINDOW_CAP,
            WINDOW_SECONDS,
            expires_at,
        ),
    )
}

#[test]
#[should_panic]
fn constructor_rejects_per_payment_cap_over_total() {
    register_with(TOTAL_CAP + 1, false, NOW + 86_400);
}

#[test]
#[should_panic]
fn constructor_rejects_empty_allowlist() {
    register_with(PER_PAYMENT_CAP, true, NOW + 86_400);
}

#[test]
#[should_panic]
fn constructor_rejects_past_expiry() {
    register_with(PER_PAYMENT_CAP, false, NOW - 1);
}

#[test]
fn happy_invoice_payment_succeeds_and_consumes_authorization() {
    let f = setup();
    approve(&f, 1, &f.supplier, 40);
    f.client.pay(&invoice_id(&f.env, 1), &f.supplier, &40);
    assert_eq!(f.token_client.balance(&f.supplier), 40);
    let view = f.client.get_policy();
    assert_eq!(view.spent_total, 40);
    assert_eq!(view.window_spent, 40);
    assert_eq!(view.vault_balance, FUNDED - 40);
    let auth = f.client.get_invoice(&invoice_id(&f.env, 1)).unwrap();
    assert!(auth.used);
    assert!(!auth.cancelled);
}

#[test]
fn replay_of_same_invoice_is_rejected() {
    let f = setup();
    approve(&f, 1, &f.supplier, 40);
    f.client.pay(&invoice_id(&f.env, 1), &f.supplier, &40);
    let result = f.client.try_pay(&invoice_id(&f.env, 1), &f.supplier, &40);
    assert_eq!(result, Err(Ok(Error::InvoiceAlreadyUsed)));
    assert_eq!(f.token_client.balance(&f.supplier), 40);
    // Re-approving the same id to re-arm it is also rejected.
    let reapprove = f.client.try_approve_invoice(
        &invoice_id(&f.env, 1),
        &f.supplier,
        &40,
        &(NOW + 86_400),
        &String::from_str(&f.env, "INV-TEST"),
    );
    assert_eq!(reapprove, Err(Ok(Error::InvoiceAlreadyApproved)));
}

#[test]
fn partial_payment_consumes_whole_authorization() {
    let f = setup();
    approve(&f, 1, &f.supplier, 40);
    // Agent pays less than the approved maximum...
    f.client.pay(&invoice_id(&f.env, 1), &f.supplier, &25);
    // ...and cannot come back for the remaining 15 under the same invoice.
    let result = f.client.try_pay(&invoice_id(&f.env, 1), &f.supplier, &15);
    assert_eq!(result, Err(Ok(Error::InvoiceAlreadyUsed)));
    assert_eq!(f.token_client.balance(&f.supplier), 25);
}

#[test]
fn unapproved_invoice_is_rejected() {
    let f = setup();
    // Agent invents an invoice the owner never approved.
    let result = f.client.try_pay(&invoice_id(&f.env, 99), &f.supplier, &10);
    assert_eq!(result, Err(Ok(Error::InvoiceNotApproved)));
    assert_eq!(f.token_client.balance(&f.supplier), 0);
}

#[test]
fn wrong_supplier_for_invoice_is_rejected() {
    let f = setup();
    f.client.add_supplier(&f.supplier2);
    approve(&f, 1, &f.supplier, 40);
    // Even another allowlisted supplier cannot take this invoice's money.
    let result = f.client.try_pay(&invoice_id(&f.env, 1), &f.supplier2, &40);
    assert_eq!(result, Err(Ok(Error::WrongSupplierForInvoice)));
    assert_eq!(f.token_client.balance(&f.supplier2), 0);
    // And the invoice is still payable to the right supplier afterwards.
    f.client.pay(&invoice_id(&f.env, 1), &f.supplier, &40);
    assert_eq!(f.token_client.balance(&f.supplier), 40);
}

#[test]
fn amount_over_invoice_authorization_is_rejected() {
    let f = setup();
    approve(&f, 1, &f.supplier, 40);
    // 41 is inside every policy cap but above what the owner approved
    // for this invoice.
    let result = f.client.try_pay(&invoice_id(&f.env, 1), &f.supplier, &41);
    assert_eq!(result, Err(Ok(Error::OverInvoiceAmount)));
    assert_eq!(f.token_client.balance(&f.supplier), 0);
}

#[test]
fn expired_invoice_is_rejected() {
    let f = setup();
    approve(&f, 1, &f.supplier, 40); // expires NOW + 1 day
    f.env.ledger().with_mut(|l| l.timestamp = NOW + 86_401);
    let result = f.client.try_pay(&invoice_id(&f.env, 1), &f.supplier, &40);
    assert_eq!(result, Err(Ok(Error::InvoiceExpired)));
    assert_eq!(f.token_client.balance(&f.supplier), 0);
}

#[test]
fn cancelled_invoice_is_rejected() {
    let f = setup();
    approve(&f, 1, &f.supplier, 40);
    f.client.cancel_invoice(&invoice_id(&f.env, 1));
    let result = f.client.try_pay(&invoice_id(&f.env, 1), &f.supplier, &40);
    assert_eq!(result, Err(Ok(Error::InvoiceCancelled)));
    assert_eq!(f.token_client.balance(&f.supplier), 0);
}

#[test]
fn approve_invoice_validates_supplier_and_amount() {
    let f = setup();
    // Supplier not on the allowlist cannot be approved.
    let bad_supplier = f.client.try_approve_invoice(
        &invoice_id(&f.env, 1),
        &f.blocked,
        &40,
        &(NOW + 86_400),
        &String::from_str(&f.env, "INV-TEST"),
    );
    assert_eq!(bad_supplier, Err(Ok(Error::WrongDestination)));
    // Approval above the per-payment cap could never be paid: rejected.
    let too_big = f.client.try_approve_invoice(
        &invoice_id(&f.env, 2),
        &f.supplier,
        &(PER_PAYMENT_CAP + 1),
        &(NOW + 86_400),
        &String::from_str(&f.env, "INV-TEST"),
    );
    assert_eq!(too_big, Err(Ok(Error::OverPerPaymentCap)));
}

#[test]
fn rolling_window_cap_blocks_then_rolls_over() {
    let f = setup();
    // Spend 100 of the 150 window cap.
    approve(&f, 1, &f.supplier, 100);
    f.client.pay(&invoice_id(&f.env, 1), &f.supplier, &100);
    // 51 more inside the same trailing 24h would exceed 150.
    approve(&f, 2, &f.supplier, 51);
    let blocked = f.client.try_pay(&invoice_id(&f.env, 2), &f.supplier, &51);
    assert_eq!(blocked, Err(Ok(Error::OverWindowCap)));
    // Exactly reaching the window cap is allowed.
    approve(&f, 3, &f.supplier, 50);
    f.client.pay(&invoice_id(&f.env, 3), &f.supplier, &50);
    assert_eq!(f.client.get_policy().window_spent, WINDOW_CAP);
    // Advance past the window: both payments age out, capacity returns.
    f.env
        .ledger()
        .with_mut(|l| l.timestamp = NOW + WINDOW_SECONDS + 1);
    assert_eq!(f.client.get_policy().window_spent, 0);
    // Invoice 2 expired with the day; approve a fresh one and pay it.
    f.client.approve_invoice(
        &invoice_id(&f.env, 4),
        &f.supplier,
        &51,
        &(NOW + WINDOW_SECONDS + 86_400),
        &String::from_str(&f.env, "INV-TEST"),
    );
    f.client.pay(&invoice_id(&f.env, 4), &f.supplier, &51);
    assert_eq!(f.client.get_policy().window_spent, 51);
    assert_eq!(f.token_client.balance(&f.supplier), 100 + 50 + 51);
}

#[test]
fn rolling_window_capacity_returns_gradually() {
    let f = setup();
    // Pay 100 at T, then 50 at T + 12h. Window is full (150).
    approve(&f, 1, &f.supplier, 100);
    f.client.pay(&invoice_id(&f.env, 1), &f.supplier, &100);
    f.env.ledger().with_mut(|l| l.timestamp = NOW + 43_200);
    f.client.approve_invoice(
        &invoice_id(&f.env, 2),
        &f.supplier,
        &50,
        &(NOW + 2 * 86_400),
        &String::from_str(&f.env, "INV-TEST"),
    );
    f.client.pay(&invoice_id(&f.env, 2), &f.supplier, &50);
    assert_eq!(f.client.get_policy().window_spent, 150);
    // At T + 24h + 1s only the first payment has aged out: 50 still
    // counts, so 100 fits exactly but 101 does not. A calendar-day reset
    // would have freed the full 150; the trailing window does not.
    f.env
        .ledger()
        .with_mut(|l| l.timestamp = NOW + WINDOW_SECONDS + 1);
    assert_eq!(f.client.get_policy().window_spent, 50);
    f.client.approve_invoice(
        &invoice_id(&f.env, 3),
        &f.supplier,
        &100,
        &(NOW + 3 * 86_400),
        &String::from_str(&f.env, "INV-TEST"),
    );
    f.client.pay(&invoice_id(&f.env, 3), &f.supplier, &100);
    assert_eq!(f.client.get_policy().window_spent, 150);
}

#[test]
fn multi_supplier_add_and_remove() {
    let f = setup();
    // Second supplier starts unapproved: cannot approve invoices for them.
    assert!(!f.client.is_supplier(&f.supplier2));
    f.client.add_supplier(&f.supplier2);
    assert!(f.client.is_supplier(&f.supplier2));
    // Duplicate add is rejected.
    let dup = f.client.try_add_supplier(&f.supplier2);
    assert_eq!(dup, Err(Ok(Error::SupplierAlreadyAllowed)));
    // Pay supplier2 through their own approved invoice.
    approve(&f, 1, &f.supplier2, 30);
    f.client.pay(&invoice_id(&f.env, 1), &f.supplier2, &30);
    assert_eq!(f.token_client.balance(&f.supplier2), 30);
    // Approve another invoice, then remove the supplier: the pending
    // invoice becomes unpayable immediately.
    approve(&f, 2, &f.supplier2, 30);
    f.client.remove_supplier(&f.supplier2);
    assert!(!f.client.is_supplier(&f.supplier2));
    let result = f.client.try_pay(&invoice_id(&f.env, 2), &f.supplier2, &30);
    assert_eq!(result, Err(Ok(Error::WrongDestination)));
    // Removing a non-supplier errors.
    let missing = f.client.try_remove_supplier(&f.supplier2);
    assert_eq!(missing, Err(Ok(Error::SupplierNotAllowed)));
    // Original supplier is unaffected.
    approve(&f, 3, &f.supplier, 10);
    f.client.pay(&invoice_id(&f.env, 3), &f.supplier, &10);
    assert_eq!(f.token_client.balance(&f.supplier), 10);
}

#[test]
fn allowlist_is_bounded() {
    let f = setup();
    // Fixture starts with 1 supplier; fill to MAX_SUPPLIERS.
    for _ in 1..MAX_SUPPLIERS {
        f.client.add_supplier(&Address::generate(&f.env));
    }
    assert_eq!(f.client.get_policy().suppliers.len(), MAX_SUPPLIERS);
    let overflow = f.client.try_add_supplier(&Address::generate(&f.env));
    assert_eq!(overflow, Err(Ok(Error::AllowlistFull)));
}

#[test]
fn per_payment_and_total_caps_still_bind() {
    let f = setup();
    // Approval itself is capped at per-payment cap, so pay checks are
    // defense in depth; total cap binds across invoices and windows.
    // Spend in window-sized chunks, advancing time between them.
    let mut invoice_no = 1u8;
    let mut day = 0u64;
    // 6 full windows of 150 = 900, then 100 more reaches total cap 1000.
    for _ in 0..6 {
        f.env.ledger().with_mut(|l| l.timestamp = NOW + day * 86_400);
        for amount in [100i128, 50] {
            f.client.approve_invoice(
                &invoice_id(&f.env, invoice_no),
                &f.supplier,
                &amount,
                &(NOW + (day + 1) * 86_400),
                &String::from_str(&f.env, "INV-TEST"),
            );
            f.client
                .pay(&invoice_id(&f.env, invoice_no), &f.supplier, &amount);
            invoice_no += 1;
        }
        day += 1;
    }
    f.env.ledger().with_mut(|l| l.timestamp = NOW + day * 86_400);
    f.client.approve_invoice(
        &invoice_id(&f.env, invoice_no),
        &f.supplier,
        &100,
        &(NOW + (day + 1) * 86_400),
        &String::from_str(&f.env, "INV-TEST"),
    );
    f.client
        .pay(&invoice_id(&f.env, invoice_no), &f.supplier, &100);
    invoice_no += 1;
    assert_eq!(f.client.get_policy().spent_total, TOTAL_CAP);
    // Total cap reached: even a small approved invoice cannot pay.
    // (Total-cap check runs before the window check, so this errors
    // OverTotalCap even though the current window is also full.)
    f.client.approve_invoice(
        &invoice_id(&f.env, invoice_no),
        &f.supplier,
        &1,
        &(NOW + (day + 1) * 86_400),
        &String::from_str(&f.env, "INV-TEST"),
    );
    let result = f.client.try_pay(&invoice_id(&f.env, invoice_no), &f.supplier, &1);
    assert_eq!(result, Err(Ok(Error::OverTotalCap)));
}

#[test]
fn expired_policy_blocks_pay_and_fund() {
    let f = setup();
    approve(&f, 1, &f.supplier, 10);
    f.env.ledger().with_mut(|l| l.timestamp = f.expires_at + 1);
    let pay = f.client.try_pay(&invoice_id(&f.env, 1), &f.supplier, &10);
    assert_eq!(pay, Err(Ok(Error::Expired)));
    let fund = f.client.try_fund(&f.owner, &10);
    assert_eq!(fund, Err(Ok(Error::Expired)));
    assert_eq!(f.token_client.balance(&f.supplier), 0);
}

#[test]
fn revoke_refunds_and_blocks_everything() {
    let f = setup();
    approve(&f, 1, &f.supplier, 40);
    f.client.pay(&invoice_id(&f.env, 1), &f.supplier, &40);
    approve(&f, 2, &f.supplier, 40);
    let owner_before = f.token_client.balance(&f.owner);
    let refunded = f.client.revoke_and_refund();
    assert_eq!(refunded, FUNDED - 40);
    assert_eq!(f.token_client.balance(&f.owner), owner_before + FUNDED - 40);
    assert!(f.client.get_policy().revoked);
    // Pending approved invoice is dead too.
    let pay = f.client.try_pay(&invoice_id(&f.env, 2), &f.supplier, &40);
    assert_eq!(pay, Err(Ok(Error::Revoked)));
    // Double revoke errors.
    let again = f.client.try_revoke_and_refund();
    assert_eq!(again, Err(Ok(Error::AlreadyRevoked)));
}

#[test]
fn fund_rejects_non_owner_and_bad_amount() {
    let f = setup();
    let non_owner = f.client.try_fund(&f.blocked, &10);
    assert_eq!(non_owner, Err(Ok(Error::Unauthorized)));
    let zero = f.client.try_fund(&f.owner, &0);
    assert_eq!(zero, Err(Ok(Error::InvalidAmount)));
    assert_eq!(f.client.get_policy().vault_balance, FUNDED);
}

// ---------------------------------------------------------------------------
// Negative-control (guard-deletion) tests.
//
// Each test below is written so that deleting exactly one guard in
// `pay` turns the suite red: the payment the guard blocks would
// succeed, the asserted error would not occur, and the asserted
// unchanged balance would move. The mutation each test catches is
// named in its doc comment. Verified 14 Dec 2026 by actually applying
// the invoice-used, window-cap, and allowlist mutations locally and
// watching the matching test fail, then restoring lib.rs unchanged
// CI (.github/workflows/ci.yml) runs this suite on every push/PR.
// ---------------------------------------------------------------------------

/// Mutation caught: removing the `auth.used` check in `pay`
/// (InvoiceAlreadyUsed). Without it, the replay below pays a second
/// time and the supplier balance reaches 40 instead of staying 25.
#[test]
fn negative_control_invoice_used_guard() {
    let f = setup();
    approve(&f, 1, &f.supplier, 40);
    f.client.pay(&invoice_id(&f.env, 1), &f.supplier, &25);
    let replay = f.client.try_pay(&invoice_id(&f.env, 1), &f.supplier, &15);
    assert_eq!(replay, Err(Ok(Error::InvoiceAlreadyUsed)));
    assert_eq!(f.token_client.balance(&f.supplier), 25);
    assert_eq!(f.client.get_policy().spent_total, 25);
}

/// Mutation caught: removing the rolling-window cap check in `pay`
/// (OverWindowCap). Without it, spending past WINDOW_CAP inside one
/// trailing window succeeds.
#[test]
fn negative_control_window_cap_guard() {
    let f = setup();
    approve(&f, 1, &f.supplier, 100);
    f.client.pay(&invoice_id(&f.env, 1), &f.supplier, &100);
    approve(&f, 2, &f.supplier, 50);
    f.client.pay(&invoice_id(&f.env, 2), &f.supplier, &50);
    // Window is now exactly full (150/150); one more unit must block.
    approve(&f, 3, &f.supplier, 1);
    let over = f.client.try_pay(&invoice_id(&f.env, 3), &f.supplier, &1);
    assert_eq!(over, Err(Ok(Error::OverWindowCap)));
    assert_eq!(f.token_client.balance(&f.supplier), WINDOW_CAP);
    assert_eq!(f.client.get_policy().window_spent, WINDOW_CAP);
}

/// Mutation caught: removing the allowlist re-check in `pay`
/// (WrongDestination). Without it, an invoice approved before the
/// supplier was removed stays payable to the removed supplier.
#[test]
fn negative_control_allowlist_recheck_guard() {
    let f = setup();
    f.client.add_supplier(&f.supplier2);
    approve(&f, 1, &f.supplier2, 30);
    f.client.remove_supplier(&f.supplier2);
    let result = f.client.try_pay(&invoice_id(&f.env, 1), &f.supplier2, &30);
    assert_eq!(result, Err(Ok(Error::WrongDestination)));
    assert_eq!(f.token_client.balance(&f.supplier2), 0);
}

/// Mutation caught: treating a missing invoice authorization as
/// payable (removing the InvoiceNotApproved `ok_or`). Without it, an
/// agent-invented invoice pays out with no owner approval at all.
#[test]
fn negative_control_invoice_not_approved_guard() {
    let f = setup();
    let result = f.client.try_pay(&invoice_id(&f.env, 77), &f.supplier, &10);
    assert_eq!(result, Err(Ok(Error::InvoiceNotApproved)));
    assert_eq!(f.token_client.balance(&f.supplier), 0);
    assert_eq!(f.client.get_policy().vault_balance, FUNDED);
}

/// Mutation caught: removing the `amount > auth.max_amount` check in
/// `pay` (OverInvoiceAmount). Without it, the agent can raise an
/// approved 40-unit invoice to the per-payment cap.
#[test]
fn negative_control_over_invoice_amount_guard() {
    let f = setup();
    approve(&f, 1, &f.supplier, 40);
    let result = f
        .client
        .try_pay(&invoice_id(&f.env, 1), &f.supplier, &PER_PAYMENT_CAP);
    assert_eq!(result, Err(Ok(Error::OverInvoiceAmount)));
    assert_eq!(f.token_client.balance(&f.supplier), 0);
}

/// Mutation caught: removing the supplier-binding check in `pay`
/// (WrongSupplierForInvoice). Without it, an invoice approved for one
/// allowlisted supplier can be redirected to another allowlisted
/// supplier — allowlist alone does not stop redirection.
#[test]
fn negative_control_wrong_supplier_binding_guard() {
    let f = setup();
    f.client.add_supplier(&f.supplier2);
    approve(&f, 1, &f.supplier, 40);
    let result = f.client.try_pay(&invoice_id(&f.env, 1), &f.supplier2, &40);
    assert_eq!(result, Err(Ok(Error::WrongSupplierForInvoice)));
    assert_eq!(f.token_client.balance(&f.supplier2), 0);
    assert_eq!(f.token_client.balance(&f.supplier), 0);
}

/// Mutation caught: removing the revoked check in `pay` (Revoked).
/// Without it, a pending approved invoice stays payable after the
/// owner revoked (vault would be empty post-refund, so this also
/// pins the error precedence: Revoked, not InsufficientBalance).
#[test]
fn negative_control_revoked_guard() {
    let f = setup();
    approve(&f, 1, &f.supplier, 40);
    f.client.revoke_and_refund();
    let result = f.client.try_pay(&invoice_id(&f.env, 1), &f.supplier, &40);
    assert_eq!(result, Err(Ok(Error::Revoked)));
    assert_eq!(f.token_client.balance(&f.supplier), 0);
}
