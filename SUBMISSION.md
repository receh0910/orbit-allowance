# DoraHacks BUIDL draft — Orbit Allowance

> Draft only. Not submitted. **Before submitting:** re-deploy v2 + fresh
> live vault after the 16 Dec 2026 testnet reset, redo the proof run,
> update all contract/tx IDs, re-cut the demo video for the v2 flow, and
> re-verify every link. Current v2 proof is a pre-reset rehearsal; the
> current video shows the v1 flow.

## Title

**Orbit Allowance — Give your AI agent a budget it physically cannot exceed, and only let it pay invoices you already approved**

## One-line claim

Accounts-payable controls for an AI agent on Stellar: a Soroban vault
with constructor-set policy (supplier allowlist, per-payment cap, total
cap, rolling-window cap, expiry) where the agent can only execute
**one-time, owner-approved invoices** inside those caps — it cannot
invent, redirect, inflate, or replay a payment, and it never holds the
treasury key. ("Cannot exceed" = cannot exceed from this vault; the
contract is unaudited and the caps do not bind funds the agent holds
elsewhere.)

## Problem

AI agents are starting to spend money, and capped/allowlisted agent
spend vaults already exist in the Stellar ecosystem (A-Identity,
SpendGuard, Crossmint scoped signers, CleverCon, and others) — we do
not claim to invent the allowance vault. But caps alone still let the
agent **choose what to pay**: inside a 25 XLM/payment cap, a
prompt-injected or buggy agent can pay an approved supplier for an
invoice that does not exist, or pay the same invoice twice. Stellar's
documented classic patterns for delegated spending (multisig, claimable
balances) provide no destination allow-list and no per-period spend rule
(https://developers.stellar.org/docs/tools/cli/agent-cli/guides/delegate-spending);
once funds are claimed they are the agent's outright.

For a small-business owner delegating a supplier-invoice job, the real
control is the one accounts-payable departments already use: payments
execute against approved invoices, once. Orbit Allowance v2 puts that
control in the contract.

## Solution

**Contract v2 (`OrbitVaultV2`, headline design):**

- Policy is set **atomically in the constructor** at deploy — supplier
  allowlist (up to 32, owner add/remove), per-payment cap, total cap,
  **rolling-window cap** (true trailing window, e.g. 40 XLM per 24h;
  capacity returns gradually as payments age out), expiry. No
  `initialize` step to race.
- Owner calls `approve_invoice(invoice_id, supplier, max_amount,
  expires_at, ref)` — a one-time authorization bound on-chain to that
  supplier and maximum. An invoice id can be approved once ever.
- Agent calls `pay(invoice_id, destination, amount)` with
  `require_auth`. The contract checks invoice approved/unused/unexpired,
  supplier binding + allowlist, invoice maximum, per-payment cap,
  rolling-window cap, total cap, policy expiry, and balance, then
  SAC-transfers native XLM and consumes the authorization (even a
  partial payment consumes it — no replayable remainder).
- Owner can `cancel_invoice`, remove a supplier (immediately cutting
  off their pending invoices), or `revoke_and_refund()` at any time;
  the remainder returns in the same call and the policy is dead.

**Contract v1 (live demo vault + fallback):** single supplier,
per-payment/total caps, expiry, revoke/refund — the version the demo
sandbox and MCP tool run against today, with a fresh funded vault live
on testnet. Its permissionless-once `initialize` weakness is what v2's
constructor removes.

**Agent surface:**

- **MCP `pay_invoice` tool** (`tools/mcp-pay-invoice/`): zero-dependency
  MCP server exposing `pay_invoice` + `get_policy` to any agent
  framework. Simulation-first by default (real contract checks via
  Soroban RPC, nothing signed/submitted, structured policy refusals);
  real submission is explicit operator opt-in with the agent key only.
- **x402 policy gate** (`X402-NOTES.md`,
  `examples/x402-challenge-check.mjs`): fetches Stellar's official x402
  demo endpoint, decodes the real HTTP 402 challenge, and maps it onto
  vault policy. We do **not** claim x402/MPP settlement — their
  settlement format (signed SEP-41 `transfer` auth entry) cannot be
  produced by a vault `pay()` today, and we say so plainly. Stellar's
  own spending-policy x402-MCP server is announced as in development;
  the policy layer is what Orbit already ships.

**Demo page** (`web/index.html`, single static file, no build step, no
wallet): recorded replay of the v1 proof run (labeled as a recording),
a judge sandbox simulating real payments against the live v1 vault, and
a v2 section with the invoice-bound rehearsal numbers (labeled
pre-reset rehearsal).

## Stellar 2026 tech choices

- **Soroban smart contracts (Rust, soroban-sdk 29)** — policy enforced
  by the network, one contract per version, no custom token/oracle/
  multi-contract surface.
- **Constructor-arg initialization (v2)** — atomic policy, no race.
- **Native XLM via Stellar Asset Contract (SAC)** — accounts and
  contracts move the same asset, no bridge or wrapped token. Designed
  to accept any SAC id; native XLM and Circle testnet USDC both proven
end-to-end (pre-reset rehearsal, `USDC-PROOF.md`).
- **`Address.require_auth()`** — host verifies the agent authorized
  this exact call and handles replay protection; no secret touches the
  contract.
- **Contract events** — judge-readable audit trail tied to invoices.
- **Storage TTL extension** on every mutation, reducing archive risk
  (an idle policy can still archive eventually).
- **MCP (Model Context Protocol) tool + x402 challenge check** — the
  agent-framework surface the 2026 mixtape invites, with honest limits.
- **Testnet + Friendbot** throwaway identities — full proof at $0.
  Mainnet would require an audit and a real pilot first.

## Proof (Stellar testnet, 14 Dec 2026)

### v2 pre-reset rehearsal (final proof redo after 16 Dec reset)

Contract
[`CCNBYKZH…S6GK`](https://lab.stellar.org/r/testnet/contract/CCNBYKZHWWELMUSRW4A4BWPXA44LBTTTBX5PNNTZVPKUGMRMQQFDS6GK)
· WASM 16,977 bytes · constructor policy: 2 suppliers, 25 XLM/payment,
60 XLM total, 40 XLM per rolling 24h, expires 31 Jan 2027, funded
60 XLM · full record `contracts/orbit-vault-v2/V2-PROOF.md` · design
`contracts/orbit-vault-v2/V2-NOTES.md` · unit tests **28/28 pass** (incl. negative-control guard tests; CI)

| Step | Evidence | Result |
|---|---|---|
| Deploy with constructor policy | [tx `22fe4832…`](https://stellar.expert/explorer/testnet/tx/22fe48321dd23d5ac450666877d1e1641b815a864ba2d3ba3da7df0f7c5a1f84) | Policy atomic at deploy, no initialize |
| Fund 60 XLM | [tx `26293f59…`](https://stellar.expert/explorer/testnet/tx/26293f59afe92329b34ca55fb457196bdc34224cd4570b8e8a4aa72f5ae5b52a) | Vault balance 60 XLM |
| Owner approves INV-2026-101 (max 20 XLM) | [tx `e2c082e5…`](https://stellar.expert/explorer/testnet/tx/e2c082e5616de0e225422685a02f455803a098512ff3d29e31c11cf876aeadcb) | One-time authorization bound on-chain |
| Agent pays INV-2026-101, 20 XLM | [tx `ad986656…`](https://stellar.expert/explorer/testnet/tx/ad986656ebccbcbfeeb50d2cc82f56b949670a4b1ad90679da3d8146c89ef93f) | Paid; authorization consumed |
| Agent replays INV-2026-101 | simulation-rejected `Error(Contract, #13)` | InvoiceAlreadyUsed |
| Agent pays unapproved invoice | simulation-rejected `Error(Contract, #12)` | InvoiceNotApproved |
| Owner approves INV-2026-102 (max 25 XLM) | [tx `59fe3fb3…`](https://stellar.expert/explorer/testnet/tx/59fe3fb39f7459b42537e17fd5eafe69f2c11096fcd50eac7270f1d388fb37d3) | Approved |
| Agent pays 25 XLM (20 in window, cap 40) | simulation-rejected `Error(Contract, #11)` | OverWindowCap |
| Owner revoke + refund | [tx `d8c55223…`](https://stellar.expert/explorer/testnet/tx/d8c55223a6010b8536e0b6d8d5e80c54498af856ff06e9ad3c19116c0c7f5e91) | Vault 0 after refund |
| Agent pays after revoke | simulation-rejected `Error(Contract, #3)` | Revoked |

**Rehearsal warning:** Stellar testnet resets 16 Dec 2026; this
contract and its tx links are expected to vanish. Final v2 deploy +
proof run is scheduled after the reset and IDs will be updated before
submission. This table proves the flow works end-to-end today; it is
not the final submission proof.

### v1 historical run + live demo vault

Vault
[`CDT6OI7J…5ZXU`](https://lab.stellar.org/r/testnet/contract/CDT6OI7JWEURUABV4E7QB5V7IGDVK6TCJSN2LUQDCIVE4AFAYW7F5ZXU)
· Native XLM SAC `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`
· `proof.json` · unit tests **7/7 pass**

| Step | Evidence | Result |
|---|---|---|
| Deploy / initialize / fund 60 XLM | [tx `34f8f2c6…`](https://stellar.expert/explorer/testnet/tx/34f8f2c6739961e386a953dc6c99dd0745b4d5b0c177834671b5b6d0972ff940) · [tx `6e896864…`](https://stellar.expert/explorer/testnet/tx/6e896864b8051e540276f36f0e7fe529133db2e211d1f20e8b59cca1c8b59d48) · [tx `45107b73…`](https://stellar.expert/explorer/testnet/tx/45107b733ae9bb66f76c8d761ea46ec53299b05c44188dc132477e80b9f302aa) | Supplier-only, 25/60 XLM caps |
| Agent pays supplier 20 XLM (`INV-2026-001`) | [tx `066190cc…`](https://stellar.expert/explorer/testnet/tx/066190ccd0045a7b814bdef9d5705d229ef0029b85f1bdf664835c37e95728cb) | Supplier 10,000 → 10,020 XLM |
| Wrong destination 10 XLM / over-cap 30 XLM | simulation-rejected `#8` / `#9` | WrongDestination / OverPerPaymentCap |
| Owner revoke + refund | [tx `b93a69fc…`](https://stellar.expert/explorer/testnet/tx/b93a69fc54ecdb22859ad8c2039e93bb80aeb4a9571c965203616ed43cf63391) | 40 XLM refunded; vault 0 |
| Agent pays after revoke | simulation-rejected `#5` | Revoked |

**Fresh live demo vault (v1):**
[`CCZPD6QB…GCRI`](https://lab.stellar.org/r/testnet/contract/CCZPD6QBHSZBOXZEZU7NKHK2PEFMPOINVIN62YV2SAWAIZYF7HDBGCRI),
funded 60 XLM, expires 31 Jan 2027, non-revoked — judge sandbox + MCP
tool point at it (same 16 Dec reset warning applies).

**MCP + x402 proof:** example agent verified live 14 Dec 2026 —
supplier 20 XLM allowed in simulation, wrong destination blocked `#8`,
30 XLM blocked `#9`, structured refusals; x402 challenge check decoded
Stellar's official demo 402 (0.01 testnet USDC) and blocked it on
destination + asset vs vault policy. No payment was made in either.

Honest note: blocked attempts have no tx hash because the Stellar CLI
simulates first and refuses to submit a failing transaction. The
simulation runs the real contract against live testnet state; identical
checks are unit-tested. We label this instead of inventing hashes.

## Limitations

- Testnet prototype. Not audited, not mainnet, not for real funds.
- Caps bind only funds in the vault; keep the agent account near zero.
- Owner must approve every invoice — the control is also the friction;
  no batch/standing authorization yet.
- `invoice_id` trust depends on the owner's off-chain hashing; the
  contract enforces the binding, not the document's truth.
- Native XLM + Circle testnet USDC proven end-to-end (pre-reset
  rehearsal; repeat after reset). Other SAC assets untested.
- MCP sign+submit implemented but not exercised against the live demo
  vault; x402/MPP settlement not claimed (policy gate only).
- One agent, one policy per vault instance (deploy one vault per job).
- v2 proof is a pre-reset rehearsal until the post-reset redo; current
  video shows v1 flow and must be re-cut.

## Roadmap

1. Post-reset v2 deploy + final proof + fresh live vault + video re-cut.
2. Receipts/export audit trail per invoice (USDC SAC proof done
   pre-reset; repeated post-reset).
3. Batch invoice approval / standing authorizations with tighter caps.
4. MPP session channel funded under vault policy; x402 vault-settlement
   scheme if a facilitator accepts it.
5. Wallet-connect owner UI; audit + mainnet pilot with a real
   small-business user.

## Links

- Public repo: https://github.com/receh0910/orbit-allowance
- Live demo: https://receh0910.github.io/orbit-allowance/
- Demo video (2:38, Unlisted, **v1 flow — re-cut for v2 after
  post-reset deploy**): https://youtu.be/YGJLtqTithA
- v2 rehearsal contract (testnet, pre-reset): https://lab.stellar.org/r/testnet/contract/CCNBYKZHWWELMUSRW4A4BWPXA44LBTTTBX5PNNTZVPKUGMRMQQFDS6GK
- v1 historical proof contract: https://lab.stellar.org/r/testnet/contract/CDT6OI7JWEURUABV4E7QB5V7IGDVK6TCJSN2LUQDCIVE4AFAYW7F5ZXU
- Live demo vault (v1, non-revoked, expires 31 Jan 2027): https://lab.stellar.org/r/testnet/contract/CCZPD6QBHSZBOXZEZU7NKHK2PEFMPOINVIN62YV2SAWAIZYF7HDBGCRI
- In repo: `contracts/orbit-vault-v2/V2-NOTES.md` + `V2-PROOF.md`,
  `INTEGRATION.md`, `tools/mcp-pay-invoice/`, `X402-NOTES.md`,
  `proof.json`

---

## Demo video script outline — v2 flow (2–3 minutes)

> **Re-cut required.** The current video (youtu.be/YGJLtqTithA) shows the
> v1 flow. Record this version after the post-reset v2 deploy, using the
> final contract/tx IDs. Every claim on screen must be a real testnet
> artifact; blocked attempts are labeled simulation-rejected.

### 0:00–0:15 — Hook

> "This AI agent pays my suppliers. I will not give it my treasury key —
> and a spending cap alone is not enough, because inside the cap it
> could still pay an invoice that doesn't exist, or pay the same one
> twice. So it can only pay invoices I already approved. Once."
>
> On screen: title + v2 policy card — 2 suppliers, 25/pay, 60 total,
> 40 per rolling 24 hours.

### 0:15–0:40 — The control (approve)

> "I approve invoice INV-2026-101: this supplier, max 20 XLM, bound
> on-chain to the invoice hash. The agent cannot change the supplier,
> raise the amount, or invent its own invoice."
>
> On screen: approve_invoice tx on explorer; demo page v2 section.

### 0:40–1:10 — Allowed payment

> "The agent executes the approved invoice — 20 XLM, inside every cap.
> The contract transfers via the native-XLM Stellar Asset Contract and
> consumes the authorization."
>
> On screen: pay tx successful on stellar.expert; event with invoice ref.

### 1:10–1:50 — Blocked: replay, unapproved, window cap

> "Pay the same invoice again — blocked, InvoiceAlreadyUsed. Pay an
> invoice I never approved — blocked, InvoiceNotApproved. Try 25 more
> XLM inside the same 24 hours — blocked, OverWindowCap: the rolling
> window already holds 20 of its 40. These rejections come from the
> real contract in simulation; there's no tx hash because the CLI won't
> submit a failing transaction, and we label that honestly."
>
> On screen: three red verdicts with error codes #13 / #12 / #11.

### 1:50–2:15 — Agent surface (MCP + sandbox)

> "Agent frameworks call this through an MCP tool, pay_invoice —
> simulation-first, structured refusals. And you can try the live
> sandbox yourself: change the destination or amount and the contract
> answers."
>
> On screen: MCP/example output allowed + blocked; sandbox simulate.

### 2:15–2:40 — Revoke + proof

> "Job done: I revoke, the remainder comes back in the same call, and
> any further attempt is blocked. Twenty-one of twenty-one v2 unit
> tests pass against a real Stellar Asset Contract."
>
> On screen: revoke/refund tx, vault 0, `cargo test` 28 passed.

### 2:40–3:00 — Close

> "Orbit Allowance: accounts-payable controls for AI agents, enforced
> by Stellar. Testnet prototype today (XLM + USDC proven); roadmap is batch
> approvals, and an audited mainnet pilot."
>
> On screen: title card; end on the claim line.
