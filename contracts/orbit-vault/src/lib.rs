#![no_std]
//! Orbit Allowance vault: a capped, expiring, destination-allowlisted
//! spending vault. An owner delegates one bounded payment job to an agent;
//! the contract — not the agent's key — enforces the policy.
//!
//! All amounts are integer stroops (1 XLM = 10_000_000 stroops).
//! Testnet prototype only; not audited, not for real funds.

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token, Address, Env,
    String,
};

/// Extend instance storage TTL when it drops below ~50k ledgers (~2.9 days
/// at 5s/ledger), back up to ~100k ledgers, so a demo policy cannot archive
/// mid-judging.
const TTL_THRESHOLD: u32 = 50_000;
const TTL_EXTEND_TO: u32 = 100_000;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    InvalidPolicy = 3,
    Unauthorized = 4,
    Revoked = 5,
    AlreadyRevoked = 6,
    Expired = 7,
    WrongDestination = 8,
    OverPerPaymentCap = 9,
    OverTotalCap = 10,
    InvalidAmount = 11,
    InsufficientBalance = 12,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Policy {
    pub owner: Address,
    pub agent: Address,
    pub token: Address,
    pub destination: Address,
    pub per_payment_cap: i128,
    pub total_cap: i128,
    pub spent_total: i128,
    pub expires_at: u64,
    pub revoked: bool,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicyView {
    pub owner: Address,
    pub agent: Address,
    pub token: Address,
    pub destination: Address,
    pub per_payment_cap: i128,
    pub total_cap: i128,
    pub spent_total: i128,
    pub remaining_cap: i128,
    pub vault_balance: i128,
    pub expires_at: u64,
    pub revoked: bool,
}

#[contracttype]
enum DataKey {
    Policy,
}

#[contractevent]
pub struct InitializedEvent {
    pub owner: Address,
    pub agent: Address,
    pub destination: Address,
    pub per_payment_cap: i128,
    pub total_cap: i128,
    pub expires_at: u64,
}

#[contractevent]
pub struct FundedEvent {
    pub from: Address,
    pub amount: i128,
}

#[contractevent]
pub struct PaymentEvent {
    pub destination: Address,
    pub amount: i128,
    pub invoice_ref: String,
    pub spent_total: i128,
}

#[contractevent]
pub struct RevokedEvent {
    pub owner: Address,
    pub refunded: i128,
}

#[contract]
pub struct OrbitVault;

#[contractimpl]
impl OrbitVault {
    /// Create the one policy this vault enforces. Callable once.
    pub fn initialize(
        env: Env,
        owner: Address,
        agent: Address,
        token: Address,
        destination: Address,
        per_payment_cap: i128,
        total_cap: i128,
        expires_at: u64,
    ) -> Result<(), Error> {
        if env.storage().instance().has(&DataKey::Policy) {
            return Err(Error::AlreadyInitialized);
        }
        if per_payment_cap <= 0
            || total_cap <= 0
            || per_payment_cap > total_cap
            || expires_at <= env.ledger().timestamp()
        {
            return Err(Error::InvalidPolicy);
        }
        let policy = Policy {
            owner: owner.clone(),
            agent: agent.clone(),
            token,
            destination: destination.clone(),
            per_payment_cap,
            total_cap,
            spent_total: 0,
            expires_at,
            revoked: false,
        };
        env.storage().instance().set(&DataKey::Policy, &policy);
        extend_ttl(&env);
        InitializedEvent {
            owner,
            agent,
            destination,
            per_payment_cap,
            total_cap,
            expires_at,
        }
        .publish(&env);
        Ok(())
    }

    /// Owner funds the vault with the policy token (native XLM SAC in MVP).
    pub fn fund(env: Env, from: Address, amount: i128) -> Result<(), Error> {
        let policy = load(&env)?;
        from.require_auth();
        if from != policy.owner {
            return Err(Error::Unauthorized);
        }
        if policy.revoked {
            return Err(Error::Revoked);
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

    /// Agent pays the allowlisted destination, inside every cap.
    pub fn pay(
        env: Env,
        destination: Address,
        amount: i128,
        invoice_ref: String,
    ) -> Result<(), Error> {
        let mut policy = load(&env)?;
        policy.agent.require_auth();
        if policy.revoked {
            return Err(Error::Revoked);
        }
        if env.ledger().timestamp() > policy.expires_at {
            return Err(Error::Expired);
        }
        if destination != policy.destination {
            return Err(Error::WrongDestination);
        }
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        if amount > policy.per_payment_cap {
            return Err(Error::OverPerPaymentCap);
        }
        let new_spent = policy
            .spent_total
            .checked_add(amount)
            .ok_or(Error::OverTotalCap)?;
        if new_spent > policy.total_cap {
            return Err(Error::OverTotalCap);
        }
        let token_client = token::TokenClient::new(&env, &policy.token);
        if token_client.balance(&env.current_contract_address()) < amount {
            return Err(Error::InsufficientBalance);
        }
        // Effects before interaction; a failed transfer reverts the whole tx.
        policy.spent_total = new_spent;
        env.storage().instance().set(&DataKey::Policy, &policy);
        token_client.transfer(&env.current_contract_address(), &destination, &amount);
        extend_ttl(&env);
        PaymentEvent {
            destination,
            amount,
            invoice_ref,
            spent_total: new_spent,
        }
        .publish(&env);
        Ok(())
    }

    /// Owner kills the policy and takes back whatever is left. Returns the
    /// refunded amount in stroops. A second call errors (AlreadyRevoked).
    pub fn revoke_and_refund(env: Env) -> Result<i128, Error> {
        let mut policy = load(&env)?;
        policy.owner.require_auth();
        if policy.revoked {
            return Err(Error::AlreadyRevoked);
        }
        policy.revoked = true;
        env.storage().instance().set(&DataKey::Policy, &policy);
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

    pub fn get_policy(env: Env) -> Result<PolicyView, Error> {
        let policy = load(&env)?;
        let vault_balance =
            token::TokenClient::new(&env, &policy.token).balance(&env.current_contract_address());
        Ok(PolicyView {
            owner: policy.owner,
            agent: policy.agent,
            token: policy.token,
            destination: policy.destination,
            per_payment_cap: policy.per_payment_cap,
            total_cap: policy.total_cap,
            spent_total: policy.spent_total,
            remaining_cap: policy.total_cap - policy.spent_total,
            vault_balance,
            expires_at: policy.expires_at,
            revoked: policy.revoked,
        })
    }
}

fn load(env: &Env) -> Result<Policy, Error> {
    env.storage()
        .instance()
        .get(&DataKey::Policy)
        .ok_or(Error::NotInitialized)
}

fn extend_ttl(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
}

#[cfg(test)]
mod test;
