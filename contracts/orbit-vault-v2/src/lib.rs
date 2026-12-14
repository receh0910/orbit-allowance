#![no_std]
//! Orbit Allowance vault v2: accounts-payable controls for an AI agent.
//!
//! v1 was a capped, expiring, single-destination spending vault. v2 keeps
//! that policy core and adds the controls a business owner actually needs
//! before delegating supplier payments to an agent:
//!
//! 1. **Constructor initialization** — the policy is set atomically at
//!    deploy time. There is no `initialize` function and no race where a
//!    third party initializes someone else's freshly deployed vault.
//! 2. **Multi-supplier allowlist** — up to [`MAX_SUPPLIERS`] approved
//!    supplier addresses, added/removed by the owner only.
//! 3. **Rolling-window cap** — at most `window_cap` stroops may leave the
//!    vault in any trailing `window_seconds` interval (e.g. 60 XLM per
//!    rolling 24h). This is a true trailing window, not a calendar-day
//!    reset: the contract keeps the recent payment history, prunes entries
//!    older than the window, and sums what remains. See
//!    [`OrbitVaultV2::pay`] for exact semantics and limits.
//! 4. **Invoice-bound one-time authorization** — the agent cannot invent a
//!    payment. The owner first approves a specific invoice (an
//!    `invoice_id` hash bound on-chain to one supplier, a maximum amount,
//!    and an expiry). The agent may then pay only against that approval,
//!    only to that supplier, only up to that amount, and only once:
//!    paying consumes the authorization, even if the amount paid is less
//!    than the approved maximum. Replaying the same invoice is rejected.
//!
//! Per-payment cap, total cap, policy expiry, and owner revoke/refund are
//! retained from v1. All amounts are integer stroops
//! (1 XLM = 10_000_000 stroops).
//!
//! Testnet prototype only; not audited, not for real funds. The caps bind
//! only funds locked in this vault.

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token, Address, BytesN,
    Env, String, Vec,
};

/// Extend instance storage TTL when it drops below ~50k ledgers (~2.9 days
/// at 5s/ledger), back up to ~100k ledgers. Extension happens on mutation;
/// a policy left idle long enough can still archive.
const TTL_THRESHOLD: u32 = 50_000;
const TTL_EXTEND_TO: u32 = 100_000;

/// Maximum number of allowlisted suppliers. Bounded so policy reads and
/// membership checks stay cheap and predictable.
pub const MAX_SUPPLIERS: u32 = 32;

/// Maximum number of payments retained in the rolling-window history.
/// Entries older than the window are pruned on every payment, so this
/// bounds storage growth from many tiny payments inside one window. If the
/// history is full of in-window payments, further payments are rejected
/// with [`Error::WindowHistoryFull`] until old entries age out.
pub const MAX_WINDOW_HISTORY: u32 = 128;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    InvalidPolicy = 1,
    Unauthorized = 2,
    Revoked = 3,
    AlreadyRevoked = 4,
    Expired = 5,
    WrongDestination = 6,
    OverPerPaymentCap = 7,
    OverTotalCap = 8,
    InvalidAmount = 9,
    InsufficientBalance = 10,
    OverWindowCap = 11,
    InvoiceNotApproved = 12,
    InvoiceAlreadyUsed = 13,
    WrongSupplierForInvoice = 14,
    OverInvoiceAmount = 15,
    InvoiceExpired = 16,
    InvoiceAlreadyApproved = 17,
    SupplierAlreadyAllowed = 18,
    SupplierNotAllowed = 19,
    AllowlistFull = 20,
    InvoiceCancelled = 21,
    WindowHistoryFull = 22,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Policy {
    pub owner: Address,
    pub agent: Address,
    pub token: Address,
    pub suppliers: Vec<Address>,
    pub per_payment_cap: i128,
    pub total_cap: i128,
    pub window_cap: i128,
    pub window_seconds: u64,
    pub spent_total: i128,
    pub expires_at: u64,
    pub revoked: bool,
}

/// One payment retained for rolling-window accounting.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WindowEntry {
    pub paid_at: u64,
    pub amount: i128,
}

/// An owner-approved, one-time invoice authorization.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InvoiceAuth {
    pub supplier: Address,
    pub max_amount: i128,
    pub expires_at: u64,
    pub invoice_ref: String,
    pub used: bool,
    pub cancelled: bool,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicyView {
    pub owner: Address,
    pub agent: Address,
    pub token: Address,
    pub suppliers: Vec<Address>,
    pub per_payment_cap: i128,
    pub total_cap: i128,
    pub window_cap: i128,
    pub window_seconds: u64,
    /// Sum of payments inside the trailing window as of this read.
    pub window_spent: i128,
    pub spent_total: i128,
    pub remaining_cap: i128,
    pub vault_balance: i128,
    pub expires_at: u64,
    pub revoked: bool,
}

#[contracttype]
enum DataKey {
    Policy,
    WindowHistory,
    Invoice(BytesN<32>),
}

#[contractevent]
pub struct CreatedEvent {
    pub owner: Address,
    pub agent: Address,
    pub supplier_count: u32,
    pub per_payment_cap: i128,
    pub total_cap: i128,
    pub window_cap: i128,
    pub window_seconds: u64,
    pub expires_at: u64,
}

#[contractevent]
pub struct FundedEvent {
    pub from: Address,
    pub amount: i128,
}

#[contractevent]
pub struct SupplierAddedEvent {
    pub supplier: Address,
}

#[contractevent]
pub struct SupplierRemovedEvent {
    pub supplier: Address,
}

#[contractevent]
pub struct InvoiceApprovedEvent {
    pub invoice_id: BytesN<32>,
    pub supplier: Address,
    pub max_amount: i128,
    pub expires_at: u64,
    pub invoice_ref: String,
}

#[contractevent]
pub struct InvoiceCancelledEvent {
    pub invoice_id: BytesN<32>,
}

#[contractevent]
pub struct PaymentEvent {
    pub invoice_id: BytesN<32>,
    pub destination: Address,
    pub amount: i128,
    pub invoice_ref: String,
    pub spent_total: i128,
    pub window_spent: i128,
}

#[contractevent]
pub struct RevokedEvent {
    pub owner: Address,
    pub refunded: i128,
}

#[contract]
pub struct OrbitVaultV2;

#[contractimpl]
impl OrbitVaultV2 {
    /// Create the vault and its policy atomically at deploy time.
    ///
    /// There is deliberately no separate `initialize`: a deployed v2 vault
    /// either exists with exactly this policy or does not exist at all.
    /// Invalid parameters abort the deployment.
    #[allow(clippy::too_many_arguments)]
    pub fn __constructor(
        env: Env,
        owner: Address,
        agent: Address,
        token: Address,
        suppliers: Vec<Address>,
        per_payment_cap: i128,
        total_cap: i128,
        window_cap: i128,
        window_seconds: u64,
        expires_at: u64,
    ) -> Result<(), Error> {
        if per_payment_cap <= 0
            || total_cap <= 0
            || per_payment_cap > total_cap
            || window_cap <= 0
            || window_cap > total_cap
            || window_seconds == 0
            || expires_at <= env.ledger().timestamp()
            || suppliers.is_empty()
            || suppliers.len() > MAX_SUPPLIERS
            || has_duplicates(&suppliers)
        {
            return Err(Error::InvalidPolicy);
        }
        let supplier_count = suppliers.len();
        let policy = Policy {
            owner: owner.clone(),
            agent: agent.clone(),
            token,
            suppliers,
            per_payment_cap,
            total_cap,
            window_cap,
            window_seconds,
            spent_total: 0,
            expires_at,
            revoked: false,
        };
        env.storage().instance().set(&DataKey::Policy, &policy);
        env.storage()
            .instance()
            .set(&DataKey::WindowHistory, &Vec::<WindowEntry>::new(&env));
        extend_ttl(&env);
        CreatedEvent {
            owner,
            agent,
            supplier_count,
            per_payment_cap,
            total_cap,
            window_cap,
            window_seconds,
            expires_at,
        }
        .publish(&env);
        Ok(())
    }

    /// Owner funds the vault with the policy token (native XLM SAC in the
    /// proof run; designed to accept any SAC id, only native XLM tested).
    pub fn fund(env: Env, from: Address, amount: i128) -> Result<(), Error> {
        let policy = load(&env);
        from.require_auth();
        if from != policy.owner {
            return Err(Error::Unauthorized);
        }
        if policy.revoked {
            return Err(Error::Revoked);
        }
        if env.ledger().timestamp() > policy.expires_at {
            return Err(Error::Expired);
        }
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        token::TokenClient::new(&env, &policy.token).transfer(
            &from,
            &env.current_contract_address(),
            &amount,
        );
        extend_ttl(&env);
        FundedEvent { from, amount }.publish(&env);
        Ok(())
    }

    /// Owner adds a supplier to the allowlist (bounded, no duplicates).
    pub fn add_supplier(env: Env, supplier: Address) -> Result<(), Error> {
        let mut policy = load(&env);
        policy.owner.require_auth();
        if policy.revoked {
            return Err(Error::Revoked);
        }
        if policy.suppliers.contains(&supplier) {
            return Err(Error::SupplierAlreadyAllowed);
        }
        if policy.suppliers.len() >= MAX_SUPPLIERS {
            return Err(Error::AllowlistFull);
        }
        policy.suppliers.push_back(supplier.clone());
        save(&env, &policy);
        SupplierAddedEvent { supplier }.publish(&env);
        Ok(())
    }

    /// Owner removes a supplier. Already-approved invoices for that
    /// supplier become unpayable (the allowlist check runs at pay time),
    /// which is the point: removing a supplier cuts them off immediately.
    /// Removing the last supplier is allowed; the policy then pays nobody
    /// until the owner adds one back or revokes.
    pub fn remove_supplier(env: Env, supplier: Address) -> Result<(), Error> {
        let mut policy = load(&env);
        policy.owner.require_auth();
        if policy.revoked {
            return Err(Error::Revoked);
        }
        let index = policy
            .suppliers
            .first_index_of(&supplier)
            .ok_or(Error::SupplierNotAllowed)?;
        policy.suppliers.remove(index);
        save(&env, &policy);
        SupplierRemovedEvent { supplier }.publish(&env);
        Ok(())
    }

    /// Owner pre-approves one specific invoice for the agent to pay.
    ///
    /// `invoice_id` is a 32-byte identifier chosen by the owner — in
    /// practice a hash of the invoice document (supplier, amount, invoice
    /// number, due date) computed off-chain. The contract binds that id
    /// on-chain to `supplier`, `max_amount`, and `expires_at`; the agent
    /// cannot change any of them. An id can be approved only once, ever,
    /// so a paid or cancelled invoice can never be re-armed under the
    /// same id. `max_amount` must fit inside the per-payment cap,
    /// otherwise the invoice could never be paid in full.
    pub fn approve_invoice(
        env: Env,
        invoice_id: BytesN<32>,
        supplier: Address,
        max_amount: i128,
        expires_at: u64,
        invoice_ref: String,
    ) -> Result<(), Error> {
        let policy = load(&env);
        policy.owner.require_auth();
        if policy.revoked {
            return Err(Error::Revoked);
        }
        if !policy.suppliers.contains(&supplier) {
            return Err(Error::WrongDestination);
        }
        if max_amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        if max_amount > policy.per_payment_cap {
            return Err(Error::OverPerPaymentCap);
        }
        let now = env.ledger().timestamp();
        if expires_at <= now || expires_at > policy.expires_at {
            return Err(Error::InvalidPolicy);
        }
        let key = DataKey::Invoice(invoice_id.clone());
        if env.storage().persistent().has(&key) {
            return Err(Error::InvoiceAlreadyApproved);
        }
        let auth = InvoiceAuth {
            supplier: supplier.clone(),
            max_amount,
            expires_at,
            invoice_ref: invoice_ref.clone(),
            used: false,
            cancelled: false,
        };
        env.storage().persistent().set(&key, &auth);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        extend_ttl(&env);
        InvoiceApprovedEvent {
            invoice_id,
            supplier,
            max_amount,
            expires_at,
            invoice_ref,
        }
        .publish(&env);
        Ok(())
    }

    /// Owner cancels an approved-but-unpaid invoice. A cancelled invoice
    /// can never be paid or re-approved under the same id.
    pub fn cancel_invoice(env: Env, invoice_id: BytesN<32>) -> Result<(), Error> {
        let policy = load(&env);
        policy.owner.require_auth();
        let key = DataKey::Invoice(invoice_id.clone());
        let mut auth: InvoiceAuth = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(Error::InvoiceNotApproved)?;
        if auth.used {
            return Err(Error::InvoiceAlreadyUsed);
        }
        if auth.cancelled {
            return Err(Error::InvoiceCancelled);
        }
        auth.cancelled = true;
        env.storage().persistent().set(&key, &auth);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        extend_ttl(&env);
        InvoiceCancelledEvent { invoice_id }.publish(&env);
        Ok(())
    }

    /// Agent pays an owner-approved invoice, inside every cap.
    ///
    /// Checks, in order: agent authorization, policy not revoked/expired,
    /// invoice was approved, not already used, not cancelled, invoice not
    /// expired, destination is exactly the supplier bound to the invoice,
    /// that supplier is still allowlisted, amount positive, amount within
    /// the approved maximum, per-payment cap, total cap, rolling-window
    /// cap, and vault balance. Paying consumes the authorization even if
    /// `amount` is below the approved maximum — the remainder is not
    /// payable later; the owner approves a new invoice id if a remainder
    /// is genuinely owed.
    ///
    /// Rolling-window semantics (exact): let `now` be the ledger
    /// timestamp. Payments with `paid_at + window_seconds > now` count
    /// toward the window; older entries are pruned. The payment is
    /// rejected if `window_spent + amount > window_cap`. This is a true
    /// trailing window — unlike a calendar reset, spending the full cap
    /// at 23:59 does not free another full cap at 00:01; capacity returns
    /// gradually as individual payments age out. Timestamps are ledger
    /// timestamps (seconds), so the boundary is only as precise as the
    /// ledger clock.
    pub fn pay(
        env: Env,
        invoice_id: BytesN<32>,
        destination: Address,
        amount: i128,
    ) -> Result<(), Error> {
        let mut policy = load(&env);
        policy.agent.require_auth();
        if policy.revoked {
            return Err(Error::Revoked);
        }
        let now = env.ledger().timestamp();
        if now > policy.expires_at {
            return Err(Error::Expired);
        }
        let key = DataKey::Invoice(invoice_id.clone());
        let mut auth: InvoiceAuth = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(Error::InvoiceNotApproved)?;
        if auth.used {
            return Err(Error::InvoiceAlreadyUsed);
        }
        if auth.cancelled {
            return Err(Error::InvoiceCancelled);
        }
        if now > auth.expires_at {
            return Err(Error::InvoiceExpired);
        }
        if destination != auth.supplier {
            return Err(Error::WrongSupplierForInvoice);
        }
        if !policy.suppliers.contains(&destination) {
            return Err(Error::WrongDestination);
        }
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        if amount > auth.max_amount {
            return Err(Error::OverInvoiceAmount);
        }
        if amount > policy.per_payment_cap {
            return Err(Error::OverPerPaymentCap);
        }
        let new_spent_total = policy
            .spent_total
            .checked_add(amount)
            .ok_or(Error::OverTotalCap)?;
        if new_spent_total > policy.total_cap {
            return Err(Error::OverTotalCap);
        }

        // Rolling window: prune aged-out entries, sum the rest.
        let mut history = load_history(&env);
        let mut pruned = Vec::new(&env);
        let mut window_spent: i128 = 0;
        for entry in history.iter() {
            if entry.paid_at.saturating_add(policy.window_seconds) > now {
                window_spent = window_spent
                    .checked_add(entry.amount)
                    .ok_or(Error::OverWindowCap)?;
                pruned.push_back(entry);
            }
        }
        let new_window_spent = window_spent
            .checked_add(amount)
            .ok_or(Error::OverWindowCap)?;
        if new_window_spent > policy.window_cap {
            return Err(Error::OverWindowCap);
        }
        if pruned.len() >= MAX_WINDOW_HISTORY {
            return Err(Error::WindowHistoryFull);
        }

        let token_client = token::TokenClient::new(&env, &policy.token);
        if token_client.balance(&env.current_contract_address()) < amount {
            return Err(Error::InsufficientBalance);
        }

        // Effects before interaction; a failed transfer reverts the tx.
        auth.used = true;
        env.storage().persistent().set(&key, &auth);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        policy.spent_total = new_spent_total;
        save(&env, &policy);
        history = pruned;
        history.push_back(WindowEntry {
            paid_at: now,
            amount,
        });
        env.storage()
            .instance()
            .set(&DataKey::WindowHistory, &history);
        extend_ttl(&env);

        token_client.transfer(&env.current_contract_address(), &destination, &amount);
        PaymentEvent {
            invoice_id,
            destination,
            amount,
            invoice_ref: auth.invoice_ref,
            spent_total: new_spent_total,
            window_spent: new_window_spent,
        }
        .publish(&env);
        Ok(())
    }

    /// Owner kills the policy and takes back whatever is left. Returns the
    /// refunded amount in stroops. A second call errors (AlreadyRevoked).
    /// Unpaid invoice approvals become unpayable because `pay` checks the
    /// revoked flag first.
    pub fn revoke_and_refund(env: Env) -> Result<i128, Error> {
        let mut policy = load(&env);
        policy.owner.require_auth();
        if policy.revoked {
            return Err(Error::AlreadyRevoked);
        }
        policy.revoked = true;
        save(&env, &policy);
        let token_client = token::TokenClient::new(&env, &policy.token);
        let balance = token_client.balance(&env.current_contract_address());
        if balance > 0 {
            token_client.transfer(&env.current_contract_address(), &policy.owner, &balance);
        }
        extend_ttl(&env);
        RevokedEvent {
            owner: policy.owner.clone(),
            refunded: balance,
        }
        .publish(&env);
        Ok(balance)
    }

    pub fn get_policy(env: Env) -> PolicyView {
        let policy = load(&env);
        let now = env.ledger().timestamp();
        let mut window_spent: i128 = 0;
        for entry in load_history(&env).iter() {
            if entry.paid_at.saturating_add(policy.window_seconds) > now {
                window_spent += entry.amount;
            }
        }
        let vault_balance =
            token::TokenClient::new(&env, &policy.token).balance(&env.current_contract_address());
        PolicyView {
            owner: policy.owner,
            agent: policy.agent,
            token: policy.token,
            suppliers: policy.suppliers,
            per_payment_cap: policy.per_payment_cap,
            total_cap: policy.total_cap,
            window_cap: policy.window_cap,
            window_seconds: policy.window_seconds,
            window_spent,
            spent_total: policy.spent_total,
            remaining_cap: policy.total_cap - policy.spent_total,
            vault_balance,
            expires_at: policy.expires_at,
            revoked: policy.revoked,
        }
    }

    /// Read one invoice authorization, if it was ever approved.
    pub fn get_invoice(env: Env, invoice_id: BytesN<32>) -> Option<InvoiceAuth> {
        env.storage()
            .persistent()
            .get(&DataKey::Invoice(invoice_id))
    }

    pub fn is_supplier(env: Env, supplier: Address) -> bool {
        load(&env).suppliers.contains(&supplier)
    }
}

fn load(env: &Env) -> Policy {
    // The constructor always writes the policy before any other function
    // can run, so a missing policy is unreachable in practice.
    env.storage()
        .instance()
        .get(&DataKey::Policy)
        .expect("policy set by constructor")
}

fn save(env: &Env, policy: &Policy) {
    env.storage().instance().set(&DataKey::Policy, policy);
    extend_ttl(env);
}

fn load_history(env: &Env) -> Vec<WindowEntry> {
    env.storage()
        .instance()
        .get(&DataKey::WindowHistory)
        .unwrap_or_else(|| Vec::new(env))
}

fn has_duplicates(suppliers: &Vec<Address>) -> bool {
    for i in 0..suppliers.len() {
        for j in (i + 1)..suppliers.len() {
            if suppliers.get(i) == suppliers.get(j) {
                return true;
            }
        }
    }
    false
}

fn extend_ttl(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
}

#[cfg(test)]
mod test;
