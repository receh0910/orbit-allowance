# Orbit Allowance

**Give your AI agent a budget it physically cannot exceed.**

A capped, expiring, destination-allowlisted spending vault on Stellar
(Soroban). A small-business owner locks XLM in a vault with a policy —
approved supplier only, max per payment, max total, expiry — and an AI
agent can pay invoices only inside that policy. The agent never holds the
treasury key, and every allowed payment and blocked attempt is verifiable
on-chain.

> Testnet prototype for Stellar Hacks: Full Orbit. Not audited. Do not use
> with real funds.

## Demo (judge surface)

Open [`web/index.html`](./web/index.html) — a single static file, no
build step, no wallet, works from `file://` or GitHub Pages. It walks
through the real testnet run in six steps (policy → allowed payment →
wrong destination blocked → over-cap blocked → revoke/refund →
after-revoke blocked) across three panels: Owner policy, Agent payment
attempt, Proof/receipt. It also tries a live read-only `get_policy()`
simulation against Soroban testnet RPC (dependency-free XDR) and labels
whether the state shown is live or the recorded `proof.json` fallback.
Deep-link a step with `?step=3`.

![Demo desktop, step 1: owner sets the policy](docs/demo-desktop.png)
![Demo desktop, step 3: wrong destination blocked](docs/demo-blocked.png)
![Demo mobile width](docs/demo-mobile.png)

Submission draft (BUIDL text + 2–3 minute video script):
[`SUBMISSION.md`](./SUBMISSION.md).

## Why this exists

Stellar's current agent-spending guidance documents classic patterns
(multisig, claimable balances) but notes they provide no rolling window,
no destination allow-list, and no per-period spend rule
(https://developers.stellar.org/docs/tools/cli/agent-cli/guides/delegate-spending).
Orbit Allowance fills exactly that gap with one small Soroban contract.

## How it works

```text
Owner ──initialize(policy) + fund(60 XLM)──▶ OrbitVault (Soroban)
Agent ──pay(supplier, 20 XLM, "INV-2026-001")──▶ checks pass ──▶ SAC transfer to supplier
Agent ──pay(attacker, 10 XLM, ...)──▶ Error #8 WrongDestination (blocked)
Agent ──pay(supplier, 30 XLM, ...)──▶ Error #9 OverPerPaymentCap (blocked)
Owner ──revoke_and_refund()──▶ remaining 40 XLM back to owner; policy dead
```

Contract interface (`contracts/orbit-vault/src/lib.rs`, amounts are integer
stroops, 1 XLM = 10,000,000 stroops):

| Function | Auth | Effect |
|---|---|---|
| `initialize(owner, agent, token, destination, per_payment_cap, total_cap, expires_at)` | once | Creates the single policy this vault enforces |
| `fund(from, amount)` | owner | Transfers policy token into the vault |
| `pay(destination, amount, invoice_ref)` | agent `require_auth` | Checks revoked / expired / allowlist / per-payment cap / total cap / balance, then SAC-transfers to destination and emits `PaymentEvent` |
| `revoke_and_refund()` | owner `require_auth` | Marks revoked, refunds remaining balance, returns refunded stroops; second call errors |
| `get_policy()` | read-only | Policy + spent + remaining cap + live vault balance |

## Stellar technology choices (2026)

- **Soroban smart contract (Rust, soroban-sdk 29)** — the policy must be
  enforced by the network, not by trusting agent software. One contract,
  no custom token, no oracle, no multi-contract surface to audit.
- **Native XLM via its Stellar Asset Contract (SAC)** — accounts and
  contracts move the same asset with no bridge or wrapped token; the vault
  calls the standard token interface (`transfer`/`balance`).
- **`Address.require_auth()`** — the host verifies the agent authorized
  this exact call (function + arguments) and handles replay protection;
  the contract never sees or stores a secret key.
- **Contract events** (`InitializedEvent`, `FundedEvent`, `PaymentEvent`,
  `RevokedEvent`) — a judge-readable audit trail tying each payment to its
  invoice reference.
- **Storage TTL extension** — instance storage TTL is extended on every
  mutation so a live policy cannot archive mid-use.
- **Testnet + Friendbot throwaway identities** — full end-to-end proof at
  $0; mainnet is a deployment parameter, not a code change.

## Testnet proof (14 Dec 2026)

Full machine-readable record: [`proof.json`](./proof.json).

- Vault contract: `CDT6OI7JWEURUABV4E7QB5V7IGDVK6TCJSN2LUQDCIVE4AFAYW7F5ZXU`
  — https://lab.stellar.org/r/testnet/contract/CDT6OI7JWEURUABV4E7QB5V7IGDVK6TCJSN2LUQDCIVE4AFAYW7F5ZXU
- Native XLM SAC: `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`
- Policy: supplier-only, 25 XLM per payment, 60 XLM total, funded 60 XLM

| Step | Tx | Result |
|---|---|---|
| Deploy | [`34f8f2c6…`](https://stellar.expert/explorer/testnet/tx/34f8f2c6739961e386a953dc6c99dd0745b4d5b0c177834671b5b6d0972ff940) | WASM 8,110 bytes |
| Initialize | [`6e896864…`](https://stellar.expert/explorer/testnet/tx/6e896864b8051e540276f36f0e7fe529133db2e211d1f20e8b59cca1c8b59d48) | Policy created |
| Fund 60 XLM | [`45107b73…`](https://stellar.expert/explorer/testnet/tx/45107b733ae9bb66f76c8d761ea46ec53299b05c44188dc132477e80b9f302aa) | Vault balance 60 XLM |
| Agent pays supplier 20 XLM (`INV-2026-001`) | [`066190cc…`](https://stellar.expert/explorer/testnet/tx/066190ccd0045a7b814bdef9d5705d229ef0029b85f1bdf664835c37e95728cb) | Supplier 10,000 → 10,020 XLM |
| Agent pays wrong destination 10 XLM | simulation-rejected | `Error(Contract, #8)` WrongDestination; blocked account stayed 10,000 XLM |
| Agent pays 30 XLM (over cap) | simulation-rejected | `Error(Contract, #9)` OverPerPaymentCap |
| Owner revoke + refund | [`b93a69fc…`](https://stellar.expert/explorer/testnet/tx/b93a69fc54ecdb22859ad8c2039e93bb80aeb4a9571c965203616ed43cf63391) | 40 XLM refunded; owner 9,938.29 → 9,978.29 XLM; vault 0 |
| Agent pays after revoke | simulation-rejected | `Error(Contract, #5)` Revoked |

Honest note on blocked attempts: the Stellar CLI simulates before sending
and refuses to submit a transaction that will fail, so blocked attempts
have no on-chain tx hash. The simulation runs the real contract code
against live testnet state; the same checks are covered by unit tests
below. Final policy state: spent 20 XLM, remaining cap 40 XLM,
vault balance 0, `revoked: true`.

## Tests

```bash
cargo test -p orbit-vault
# 7 passed; 0 failed
```

Covered: allowed pay (+ spent/balance assertions), wrong destination,
over per-payment cap, over total cap (including exactly reaching the cap),
expired policy, pay-after-revoke with refund amount, double-revoke.
Tests run against a real Stellar Asset Contract in the Soroban test host.

## Reproduce

Prerequisites: Rust + `wasm32v1-none` target + Stellar CLI
(https://developers.stellar.org/docs/build/smart-contracts/getting-started/hello-world).

```bash
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
cd orbit-allowance
cargo test -p orbit-vault
stellar contract build --package orbit-vault

# Throwaway testnet identities (secrets stay in your stellar config dir,
# never in this repo). Fund each via Friendbot.
for n in orbit-owner orbit-agent orbit-supplier orbit-blocked; do
  stellar keys generate $n --network testnet
  curl "https://friendbot.stellar.org/?addr=$(stellar keys address $n)"
done

stellar contract deploy \
  --wasm target/wasm32v1-none/release/orbit_vault.wasm \
  --source-account orbit-owner --network testnet --alias orbit-vault

# Native XLM SAC id on testnet:
stellar contract id asset --asset native --network testnet
# CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC

stellar contract invoke --id orbit-vault --source-account orbit-owner \
  --network testnet --send=yes -- initialize \
  --owner <OWNER_G> --agent <AGENT_G> \
  --token CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC \
  --destination <SUPPLIER_G> \
  --per_payment_cap 250000000 --total_cap 600000000 \
  --expires_at <UNIX_TIMESTAMP>

stellar contract invoke --id orbit-vault --source-account orbit-owner \
  --network testnet --send=yes -- fund --from <OWNER_G> --amount 600000000

stellar contract invoke --id orbit-vault --source-account orbit-agent \
  --network testnet --send=yes -- pay \
  --destination <SUPPLIER_G> --amount 200000000 --invoice_ref INV-2026-001

# Blocked: wrong destination -> Error(Contract, #8)
stellar contract invoke --id orbit-vault --source-account orbit-agent \
  --network testnet --send=yes -- pay \
  --destination <BLOCKED_G> --amount 100000000 --invoice_ref INV-EVIL-001

stellar contract invoke --id orbit-vault --source-account orbit-owner \
  --network testnet --send=yes -- revoke_and_refund

stellar contract invoke --id orbit-vault --source-account orbit-owner \
  --network testnet -- get_policy
```

Note: on this build VM the Stellar CLI could not use the egress proxy, so
network calls went through a localhost JSON-RPC relay
(`--rpc-url http://127.0.0.1:18080` + testnet passphrase) instead of
`--network testnet`. On a normal connection `--network testnet` works
directly; the transactions above are ordinary testnet transactions either
way.

## Limitations / roadmap

- One agent, one allowlisted destination, one policy per vault instance
  (deploy one vault per job — cheap and auditable).
- Total cap + expiry only; rolling-window reset (e.g. 60 XLM/day) is the
  first roadmap item.
- Native XLM only in MVP; any SAC token (e.g. USDC) works by passing its
  contract id to `initialize` — untested here, not claimed.
- `initialize` is permissionless-once: whoever deploys should initialize
  in the same flow (as done here). A constructor-arg version would remove
  the race entirely.
- No mainnet deployment, no audit, no real-fund use.
