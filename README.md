# Orbit Allowance

**Give your AI agent a budget it physically cannot exceed — and only let
it pay invoices you already approved.**

Orbit Allowance is accounts-payable control for an AI agent doing a
supplier-invoice job on Stellar (Soroban). A small-business owner locks
XLM in a vault whose policy is set atomically in the contract
constructor: an allowlist of approved suppliers, a per-payment cap, a
total cap, a **rolling-window cap** (e.g. 40 XLM per trailing 24 hours),
and an expiry. On top of the caps, the owner **pre-approves each invoice**
— a one-time authorization bound on-chain to a specific supplier, maximum
amount, and expiry. The agent can only execute approved invoices, once
each, inside every cap. It cannot invent a payment, redirect one, raise
the amount, or replay an invoice it already paid. The agent never holds
the treasury key, and the owner can revoke and refund the remainder at
any time.

Allowed payments and refunds are verifiable on-chain; blocked attempts
are rejected in simulation by the real contract and are labeled as such
(no tx hash exists for a transaction the tooling refuses to submit).

"Physically cannot exceed" means cannot exceed **from this vault**: the
caps bind only funds locked in the vault, the contract is unaudited, and
a compromised agent key could still spend any other funds it holds
outside the vault (keep the agent account near zero — fees only).

> Testnet prototype for Stellar Hacks: Full Orbit. Not audited. Do not use
> with real funds.

## Two contract versions, honestly labeled

- **v2 (`contracts/orbit-vault-v2/`) — the headline design.** Constructor
  initialization (no `initialize` race), multi-supplier allowlist (up to
  32, owner add/remove), true rolling-window cap, and invoice-bound
  one-time authorizations. 28/28 unit tests (incl. 7 negative-control
guard-deletion tests; CI in `.github/workflows/ci.yml`); proven
end-to-end in a
  **pre-reset testnet rehearsal** on 14 Dec 2026
  ([`V2-PROOF.md`](./contracts/orbit-vault-v2/V2-PROOF.md),
  [`V2-NOTES.md`](./contracts/orbit-vault-v2/V2-NOTES.md)). Stellar
  testnet resets 16 Dec 2026, so the rehearsal contract/tx links are
  expected to vanish; final v2 deploy + proof run happens after the
  reset, before submission.
- **v1 (`contracts/orbit-vault/`) — the live demo vault + fallback.**
  Single supplier, per-payment/total caps, expiry, revoke/refund. This
  is what the demo page replay, judge sandbox, and MCP tool run against
  today, because a fresh v1 vault is live and funded on testnet right
  now. v1's known weakness (permissionless-once `initialize`) is exactly
  what v2's constructor removes.

## Demo (judge surface)

Open [`web/index.html`](./web/index.html) — a single static file, no
build step, no wallet, works from `file://` or GitHub Pages:

1. **Recorded replay** of the completed 14 Dec v1 testnet run in six
   steps (policy → allowed payment → wrong destination blocked →
   over-cap blocked → revoke/refund → after-revoke blocked). That
   historical policy is revoked; the replay is labeled as a recording,
   not live interaction.
2. **Judge sandbox** against a fresh, live, non-revoked v1 vault: edit
   destination/amount and run a real `pay` simulation against Soroban
   testnet RPC — no signing, nothing submitted. The page attempts a
   live read-only `get_policy()` read and labels whether the state
   shown is live or the recorded `proof.json` fallback.
3. **v2 section**: the invoice-bound flow with the pre-reset rehearsal
   numbers, labeled as a rehearsal.

![Demo desktop, step 1: owner sets the policy](docs/demo-desktop.png)
![Demo desktop, step 3: wrong destination blocked](docs/demo-blocked.png)
![Demo mobile width](docs/demo-mobile.png)
![Judge sandbox: wrong destination blocked by live simulation](docs/demo-sandbox.png)

Demo video (2:38, Unlisted, **v1 flow — will be re-cut for v2 after the
post-reset deploy**): https://youtu.be/YGJLtqTithA

Submission draft: [`SUBMISSION.md`](./SUBMISSION.md). Agent integration
guide: [`INTEGRATION.md`](./INTEGRATION.md). MCP tool:
[`tools/mcp-pay-invoice/`](./tools/mcp-pay-invoice/README.md).
x402/MPP research: [`X402-NOTES.md`](./X402-NOTES.md).

## Why this exists

Capped, allowlisted, expiring agent spend vaults already exist — in the
Stellar ecosystem and elsewhere (see the comparison below). Orbit
Allowance does not claim to invent the allowance vault, and Stellar's
documented classic patterns (multisig, claimable balances) lacking a
destination allow-list or per-period spend rule
(https://developers.stellar.org/docs/tools/cli/agent-cli/guides/delegate-spending)
is a gap in the classic patterns, not proof the ecosystem has nothing.

The narrower claim: **caps alone still let an agent choose what to pay.**
A prompt-injected or buggy agent inside a 25 XLM/payment cap can pay the
approved supplier 25 XLM for an invoice that does not exist, or pay the
same invoice twice. Accounts-payable departments solved this long ago:
payments execute against approved invoices, once. v2 puts that control
in the contract — the owner approves the invoice (supplier + max amount
+ expiry, bound to an invoice id hash), and the agent's only power is to
execute it inside the caps. None of the competitors we scanned claim
invoice-bound one-time authorization.

## How v2 works

```text
Owner ──deploy(constructor policy: 2 suppliers, 25/pay, 60 total,
        40 per rolling 24h, expiry) + fund(60 XLM)──▶ OrbitVaultV2
Owner ──approve_invoice(INV-2026-101, supplier, max 20 XLM)──▶ bound on-chain
Agent ──pay(INV-2026-101, supplier, 20 XLM)──▶ checks pass ──▶ SAC transfer
Agent ──pay(INV-2026-101, ...) again──▶ Error #13 InvoiceAlreadyUsed (blocked)
Agent ──pay(unapproved invoice)──▶ Error #12 InvoiceNotApproved (blocked)
Agent ──pay(25 XLM, 20 already in 24h window, cap 40)──▶ Error #11 OverWindowCap
Owner ──revoke_and_refund()──▶ remainder back to owner; policy dead
```

Exact semantics (no fake precision) are in
[`V2-NOTES.md`](./contracts/orbit-vault-v2/V2-NOTES.md). The load-bearing
ones:

- **Invoice binding.** `invoice_id` is a 32-byte id chosen by the owner
  (in practice a hash of the invoice document, computed off-chain). The
  contract stores supplier + `max_amount` + expiry at approval; the
  agent cannot alter them. An id can be approved once ever — paid,
  cancelled, or expired ids cannot be re-armed.
- **One-time use.** Paying consumes the authorization even below
  `max_amount`; the remainder is not payable later (the owner approves a
  new invoice id if more is owed). Deliberate: partial-payment leftovers
  are where replay/double-pay bugs live.
- **True rolling window.** A payment counts while
  `paid_at + window_seconds > now` (ledger timestamp); capacity returns
  gradually as payments age out — not a calendar reset where 2× the cap
  can leave around midnight. History capped at 128 in-window entries to
  bound storage.
- **Supplier removal cuts off pending invoices** — the allowlist is
  re-checked at pay time.
- **Caps compose:** invoice maximum, per-payment cap, rolling-window
  cap, total cap, policy expiry, invoice expiry, vault balance. Effects
  are written before the SAC transfer.

v2 interface (amounts are integer stroops, 1 XLM = 10,000,000 stroops):

| Function | Auth | Effect |
|---|---|---|
| `__constructor(owner, agent, token, suppliers, per_payment_cap, total_cap, window_cap, window_seconds, expires_at)` | deployer | Policy set atomically at deploy; invalid params abort deployment |
| `fund(from, amount)` | owner | Transfers policy token into the vault (rejected after expiry) |
| `add_supplier` / `remove_supplier` | owner | Allowlist maintenance, max 32, no duplicates |
| `approve_invoice(invoice_id, supplier, max_amount, expires_at, invoice_ref)` | owner | One-time invoice authorization; id usable once ever |
| `cancel_invoice(invoice_id)` | owner | Cancels an unpaid approval permanently |
| `pay(invoice_id, destination, amount)` | agent `require_auth` | Pays an approved invoice inside every cap; consumes it |
| `revoke_and_refund()` | owner `require_auth` | Kills policy, refunds remainder, returns refunded stroops |
| `get_policy()` / `get_invoice(id)` / `is_supplier(addr)` | read-only | Policy + window spent + balance; invoice state; membership |

v1 interface (`contracts/orbit-vault/src/lib.rs`): `initialize(owner,
agent, token, destination, per_payment_cap, total_cap, expires_at)`
once, `fund`, `pay(destination, amount, invoice_ref)`,
`revoke_and_refund`, `get_policy`. Same caps/revoke shape, one supplier,
no invoice binding, no rolling window.

## How this differs from generic allowance vaults

Based on our 14 Dec 2026 scan of the public landscape. "Invoice-bound"
means payment only against a one-time, owner-approved invoice
authorization; we mark it only where the scanned material claims it.

| Project | What it does (per scanned material) | Invoice-bound one-time auth? | Honest comparison |
|---|---|---|---|
| **A-Identity** | Mainnet Soroban spend policy: per-day cap, per-payment ceiling, payee allowlist, freeze, session expiry, USDC, proof page | Not claimed | Ahead of us: mainnet today. We are testnet (XLM + USDC proven). Difference: invoice binding + SMB supplier job |
| **SpendGuard** | Apr 2026 Stellar Hacks entry: daily limit, per-tx cap, approved recipients, emergency pause | Not claimed | Same caps/allowlist shape as our v1; v2's invoice binding is the delta |
| **Crossmint scoped signers** | Per-token spend limit + reset interval, recipient allowlist, signer expiry in Soroban `__check_auth` | Not claimed | Production signer infrastructure; broader than us. Difference: AP invoice workflow, not signer scoping |
| **CleverCon** | Agents hackathon winner: bounded session key (cap + payee allowlist + expiry), SDK + MCP, private lane | Not claimed | Ahead of us: won its hackathon, shipped SDK/MCP. We now have an MCP tool too; difference is invoice binding |
| **Orbit Allowance v2** | Constructor policy, multi-supplier allowlist, rolling-window cap, **one-time invoice-bound authorization**, revoke/refund, MCP `pay_invoice` tool | **Yes — core design** | Testnet only, unaudited (XLM + USDC proven); owner must approve every invoice (control = friction) |

## Agent surface: MCP tool + x402 policy gate

- **MCP `pay_invoice` tool** ([`tools/mcp-pay-invoice/`](./tools/mcp-pay-invoice/README.md)):
  a zero-dependency MCP server (manual JSON-RPC over stdio, Node ≥ 18)
  exposing `pay_invoice` and `get_policy` to any MCP-capable agent
  framework. Simulation-first by default — every call runs the real
  contract checks via Soroban RPC, nothing is signed or submitted, and
  policy blocks return structured refusals
  (`{allowed: false, code: 8, reason: "WrongDestination"}`). Real
  submission is operator opt-in (`ORBIT_ALLOW_SUBMIT=1` + agent secret
  in env, never logged, refused if it doesn't belong to the configured
  agent). Honest caveat: the sign+submit path is implemented but was
  **not exercised against the live demo vault** (that would spend its
  funds); test it on your own throwaway vault first. Runnable examples:
  `examples/agent-pays-invoice.mjs` (allowed + two blocked simulations,
  verified live 14 Dec 2026).
- **x402 / MPP policy gate** ([`X402-NOTES.md`](./X402-NOTES.md)): both
  protocols are Stellar-native today, but their settlement is a signed
  SEP-41 `transfer(...)` auth entry that a vault `pay()` cannot directly
  produce — so Orbit does **not** claim x402/MPP settlement. What is
  proven: `examples/x402-challenge-check.mjs` fetches Stellar's official
  x402 demo endpoint, decodes the real HTTP 402 challenge (0.01 testnet
  USDC), and maps it onto vault policy, correctly blocking on
  destination + asset. Stellar's own "x402-MCP server with spending
  policies" is announced as in development, not shipped — that policy
  layer is exactly what Orbit already has. Roadmap: MPP session channel
  funded under vault policy, or a facilitator that accepts vault
  settlement proofs.

## Stellar technology choices (2026)

- **Soroban smart contracts (Rust, soroban-sdk 29)** — the policy must be
  enforced by the network, not by trusting agent software. One contract
  per version, no custom token, no oracle, no multi-contract surface.
- **Constructor-arg initialization (v2)** — policy is set atomically at
  deploy; there is no `initialize` to race.
- **Native XLM via its Stellar Asset Contract (SAC)** — accounts and
  contracts move the same asset with no bridge or wrapped token.
  Designed to accept any SAC token id; native XLM and Circle testnet
  USDC both proven end-to-end (see `USDC-PROOF.md`).
- **`Address.require_auth()`** — the host verifies the agent authorized
  this exact call and handles replay protection; no secret ever touches
  the contract.
- **Contract events** — a judge-readable audit trail tying each payment
  to its invoice.
- **Storage TTL extension** on every mutation, reducing archive risk
  (a policy left idle long enough can still archive; TTL extension is
  not a guarantee).
- **Testnet + Friendbot throwaway identities** — full end-to-end proof
  at $0. Mainnet would require an audit and a real pilot first; it is
  not a flip-the-switch deployment.

## Testnet proof (14 Dec 2026)

### v2 pre-reset rehearsal

Full record: [`V2-PROOF.md`](./contracts/orbit-vault-v2/V2-PROOF.md).
Contract `CCNBYKZHWWELMUSRW4A4BWPXA44LBTTTBX5PNNTZVPKUGMRMQQFDS6GK`,
WASM 16,977 bytes, constructor policy: 2 suppliers, 25 XLM/payment,
60 XLM total, **40 XLM per rolling 24h**, expires 31 Jan 2027, funded
60 XLM. **Rehearsal only** — the 16 Dec testnet reset is expected to
wipe this contract and its tx links; final deploy + proof after reset.

| Step | Tx / result |
|---|---|
| Deploy with constructor policy | [`22fe4832…`](https://stellar.expert/explorer/testnet/tx/22fe48321dd23d5ac450666877d1e1641b815a864ba2d3ba3da7df0f7c5a1f84) |
| Fund 60 XLM | [`26293f59…`](https://stellar.expert/explorer/testnet/tx/26293f59afe92329b34ca55fb457196bdc34224cd4570b8e8a4aa72f5ae5b52a) |
| Owner approves INV-2026-101 (max 20 XLM) | [`e2c082e5…`](https://stellar.expert/explorer/testnet/tx/e2c082e5616de0e225422685a02f455803a098512ff3d29e31c11cf876aeadcb) |
| Agent pays INV-2026-101, 20 XLM | [`ad986656…`](https://stellar.expert/explorer/testnet/tx/ad986656ebccbcbfeeb50d2cc82f56b949670a4b1ad90679da3d8146c89ef93f) |
| Agent replays INV-2026-101 | simulation-rejected `Error(Contract, #13)` InvoiceAlreadyUsed |
| Agent pays unapproved invoice | simulation-rejected `Error(Contract, #12)` InvoiceNotApproved |
| Owner approves INV-2026-102 (max 25 XLM) | [`59fe3fb3…`](https://stellar.expert/explorer/testnet/tx/59fe3fb39f7459b42537e17fd5eafe69f2c11096fcd50eac7270f1d388fb37d3) |
| Agent pays 25 XLM (20 already in window, cap 40) | simulation-rejected `Error(Contract, #11)` OverWindowCap |
| Owner revoke + refund | [`d8c55223…`](https://stellar.expert/explorer/testnet/tx/d8c55223a6010b8536e0b6d8d5e80c54498af856ff06e9ad3c19116c0c7f5e91) — vault 0 after |
| Agent pays after revoke | simulation-rejected `Error(Contract, #3)` Revoked |

Final `get_policy`: spent 20 XLM, window_spent 20 XLM, remaining cap
40 XLM, vault 0, revoked true.

### v1 historical proof run + live demo vault

Machine-readable record: [`proof.json`](./proof.json). Historical vault
`CDT6OI7JWEURUABV4E7QB5V7IGDVK6TCJSN2LUQDCIVE4AFAYW7F5ZXU`, native XLM
SAC `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`, policy
supplier-only, 25 XLM/payment, 60 XLM total, funded 60 XLM.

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

**Fresh live demo policy (v1, for judging):** a second v1 vault,
`CCZPD6QBHSZBOXZEZU7NKHK2PEFMPOINVIN62YV2SAWAIZYF7HDBGCRI`, deployed
14 Dec 2026, funded 60 XLM (supplier-only, 25/60 caps, expires 31 Jan
2027), left live and non-revoked. The demo sandbox and MCP tool point
at it. Sandbox simulations verified: supplier 20 XLM simulates OK,
wrong destination → `#8`, 30 XLM → `#9`.

**Testnet reset warning:** Stellar testnet resets 16 Dec 2026, so both
v2 rehearsal links and the v1 live vault (and historical tx links) may
vanish. Re-deploy / re-fund / re-proof after the reset and update IDs
before submission; `proof.json`, `V2-PROOF.md`, and screenshots are the
durable record.

Honest note on blocked attempts: the Stellar CLI simulates before
sending and refuses to submit a transaction that will fail, so blocked
attempts have no on-chain tx hash. The simulation runs the real contract
code against live testnet state; the same checks are covered by unit
tests below.

## Tests

```bash
cargo test -p orbit-vault-v2   # 28 passed; 0 failed (21 + 7 negative-control)
cargo test -p orbit-vault      # 7 passed; 0 failed
```

Both suites run against a real Stellar Asset Contract in the Soroban
test host. v2 coverage: constructor sets policy / rejects invalid params
(3 cases), happy invoice payment, replay rejected, partial payment
consumes authorization, unapproved invoice, wrong supplier for invoice,
amount over invoice authorization, expired invoice, cancelled invoice,
approval validation, rolling-window cap + rollover, gradual capacity
return, multi-supplier add/remove (incl. pending-invoice cutoff),
allowlist bound, per-payment/total caps across windows, expired policy
(pay + fund), revoke/refund + pay-after-revoke + double-revoke, fund
authorization. v1 coverage: allowed pay, wrong destination, over
per-payment cap, over total cap (incl. exactly reaching it), expired
policy, pay-after-revoke with refund, double-revoke.

## Reproduce

Prerequisites: Rust + `wasm32v1-none` target + Stellar CLI
(https://developers.stellar.org/docs/build/smart-contracts/getting-started/hello-world).

```bash
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
cd orbit-allowance
cargo test -p orbit-vault-v2
cargo test -p orbit-vault
stellar contract build --package orbit-vault-v2
stellar contract build --package orbit-vault

# Throwaway testnet identities (secrets stay in your stellar config dir,
# never in this repo). Fund each via Friendbot.
for n in orbit-owner orbit-agent orbit-supplier orbit-blocked; do
  stellar keys generate $n --network testnet
  curl "https://friendbot.stellar.org/?addr=$(stellar keys address $n)"
done

# Native XLM SAC id on testnet:
stellar contract id asset --asset native --network testnet
# CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC
```

Deploy v2 with the policy as constructor arguments (owner, agent, token,
supplier list, caps in stroops, window, expiry — see the interface table
above and `V2-NOTES.md`), then `fund`, `approve_invoice`, and agent
`pay` exactly as in the rehearsal table. The v1 flow is: deploy
`orbit_vault.wasm`, `initialize` immediately (permissionless-once), `fund`,
agent `pay --destination <SUPPLIER_G> --amount 200000000
--invoice_ref INV-2026-001`, blocked attempts return `Error(Contract,
#8/#9)`, owner `revoke_and_refund`, `get_policy` to verify.

Note: on this build VM the Stellar CLI could not use the egress proxy, so
network calls went through a localhost JSON-RPC relay
(`--rpc-url http://127.0.0.1:18080` + testnet passphrase) instead of
`--network testnet`. On a normal connection `--network testnet` works
directly; the transactions are ordinary testnet transactions either way.

Agent side, no contract work needed:

```bash
node examples/agent-pays-invoice.mjs   # allowed + two blocked simulations
node examples/x402-challenge-check.mjs # read-only x402 challenge vs policy
node tools/mcp-pay-invoice/server.mjs  # MCP stdio server (pay_invoice, get_policy)
```

## Limitations / roadmap

- **Unaudited testnet prototype.** No mainnet, no real funds. Mainnet
  would require an audit and a real pilot; constructor init removes the
  v1 race but is not a substitute for either.
- Caps bind only funds in the vault; keep the agent account near zero.
- The owner must approve every invoice — that is the control and also
  the friction. No batch approval or standing authorization yet
  (roadmap for high-volume AP).
- `invoice_id` is only as trustworthy as the owner's off-chain hashing;
  the contract enforces the binding, not the document's truth.
- Native XLM and Circle testnet USDC both proven end-to-end
  (`USDC-PROOF.md`, pre-reset rehearsal; repeat after 16 Dec reset).
  Other SAC assets untested.
- MCP sign+submit path implemented but not exercised against the live
  demo vault; x402/MPP settlement not claimed (policy gate only, see
  `X402-NOTES.md`).
- One agent, one policy per vault instance; deploy one vault per job.
- Next: post-reset v2 deploy + proof (XLM + USDC) + video re-cut,
  receipts/export, batch invoice approval, MPP session channel under
  vault policy, audit + mainnet pilot with a real small-business user.
