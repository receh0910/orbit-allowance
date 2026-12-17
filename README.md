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
  end-to-end on testnet in XLM and USDC, final proof run 17 Dec 2026
  ([`V2-PROOF.md`](./contracts/orbit-vault-v2/V2-PROOF.md),
  [`USDC-PROOF.md`](./contracts/orbit-vault-v2/USDC-PROOF.md),
  [`V2-NOTES.md`](./contracts/orbit-vault-v2/V2-NOTES.md)). The judge
  sandbox and the MCP `pay_invoice` tool run against a **live, funded,
  non-revoked v2 vault** with one owner-approved invoice judges can
  simulate paying. (We verified on Horizon 17 Dec that the rumored
  16 Dec testnet reset did not happen — owner account and exact
  rehearsal balances survived, and current Stellar docs list no 2026
  resets — and still re-deployed fresh final vaults for judge-operable
  proof. The 14 Dec rehearsal remains valid supporting evidence.)
- **v1 (`contracts/orbit-vault/`) — historical fallback.** Single
  supplier, per-payment/total caps, expiry, revoke/refund; the recorded
  replay on the demo page shows its 14 Dec proof run. v1's known
  weakness (permissionless-once `initialize`) is exactly what v2's
  constructor removes.

## Demo (judge surface)

Open [`web/index.html`](./web/index.html) — a single static file, no
build step, no wallet, works from `file://` or GitHub Pages:

1. **Judge sandbox** against the live, funded, non-revoked **v2** vault
   `CBU75UFEE2CSFLVNZQSQSBPKOFJTPNAV4ELZIH4RWFCQSB4ARWNMVNNE`: the owner
   pre-approved `INV-2026-401` (supplier, max 20 XLM). Simulate paying
   it, then change the invoice ref / destination / amount and watch the
   contract refuse (`#12` unapproved, `#14` wrong supplier, `#15` over
   approved max) via Soroban testnet RPC — no signing, nothing
   submitted, the approved invoice stays unused for the next judge.
2. **v2 final proof** (17 Dec 2026, XLM + USDC) with explorer links.
3. **Recorded replay** of the completed 14 Dec v1 testnet run in six
   steps, labeled as a recording (that policy ended revoked).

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
Owner ──approve_invoice(INV-2026-301, supplier, max 20 XLM)──▶ bound on-chain
Agent ──pay(INV-2026-301, supplier, 20 XLM)──▶ checks pass ──▶ SAC transfer
Agent ──pay(INV-2026-301, ...) again──▶ Error #13 InvoiceAlreadyUsed (blocked)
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
  (`{allowed: false, code: 12, reason: "InvoiceNotApproved"}`). Real
  submission is operator opt-in (`ORBIT_ALLOW_SUBMIT=1` + agent secret
  in env, never logged, refused if it doesn't belong to the configured
  agent). Sign+submit exercised on-chain 17 Dec 2026 on a throwaway
  vault (tx `9dacd561…`, agent key only; deliberately not on the live
  judge vault, whose approved invoice judges simulate with). Runnable
  examples: `examples/agent-pays-invoice.mjs` (approved allowed +
  #12/#14/#15 blocked, verified live 17 Dec 2026).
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

## Testnet proof (final run, 17 Dec 2026)

### v2 final proof — XLM

Full record: [`V2-PROOF.md`](./contracts/orbit-vault-v2/V2-PROOF.md).
Proof vault `CDWZ3EEGTDW4MEDWQRCLUCM7YPKQ6BEXDLZKTUWLIDXJQ7L3TMBHO5E6`
(ended revoked by design), WASM 16,977 bytes
(hash `7643276b941d74c2281f99055e861e733e7ff9a9bcf9b95c1bc7dbd2ce4a6d65`),
constructor policy: 2 suppliers, 25 XLM/payment, 60 XLM total,
**40 XLM per rolling 24h**, policy expires 31 Mar 2027, funded 60 XLM.
Live judge vault (non-revoked, funded, `INV-2026-401` pre-approved):
`CBU75UFEE2CSFLVNZQSQSBPKOFJTPNAV4ELZIH4RWFCQSB4ARWNMVNNE`.

| Step | Tx / result |
|---|---|
| Deploy with constructor policy | [`c26b130a…`](https://stellar.expert/explorer/testnet/tx/c26b130ae6469ed32d127bb13c330052bdf2a8aafd2c3b7bc56116c08d5b6d70) |
| Fund 60 XLM | [`c20c4185…`](https://stellar.expert/explorer/testnet/tx/c20c41858d520c137b865af8d9b7d34bca608ddb136f4bdee98918cd30320c7a) |
| Owner approves INV-2026-301 (max 20 XLM) | [`96c4af99…`](https://stellar.expert/explorer/testnet/tx/96c4af993d827e1ac0370fba8e4a4db070de46e7cecf288cac383947eadacd48) |
| Agent pays INV-2026-301, 20 XLM | [`ae59c133…`](https://stellar.expert/explorer/testnet/tx/ae59c133056a8aa584af208f493edafd5e3dc357b55b827271622336672f24db) |
| Agent replays INV-2026-301 | simulation-rejected `Error(Contract, #13)` InvoiceAlreadyUsed |
| Agent pays unapproved invoice | simulation-rejected `Error(Contract, #12)` InvoiceNotApproved |
| Agent pays INV-2026-302 to wrong supplier | simulation-rejected `Error(Contract, #14)` WrongSupplierForInvoice |
| Owner approves INV-2026-302 (max 25 XLM) | [`21112afa…`](https://stellar.expert/explorer/testnet/tx/21112afacd462054ef5928b732a3c294a51503456d500c7fc4bf5ffe67ecac22) |
| Agent pays 25 XLM (20 already in window, cap 40) | simulation-rejected `Error(Contract, #11)` OverWindowCap |
| Owner revoke + refund | [`3de2dfe1…`](https://stellar.expert/explorer/testnet/tx/3de2dfe189e4e8a733d886ea057707a7ae208f32f88ac0859a36fd812eebca3c) — vault 0 after |
| Agent pays after revoke | simulation-rejected `Error(Contract, #3)` Revoked |

Final `get_policy`: spent 20 XLM, window_spent 20 XLM, remaining cap
40 XLM, vault 0, revoked true.

### v2 final proof — USDC

Full record: [`USDC-PROOF.md`](./contracts/orbit-vault-v2/USDC-PROOF.md).
Vault `CA76JOG2MXYR3TDYHYQXH4GTPKWA4HSC7RI2XSRWXIMFH24UE36ZGC45`, Circle
testnet USDC SAC `CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA`,
policy 20 USDC/payment, 40 total, 30 per rolling 24h, funded 40 USDC:
agent pays owner-approved `INV-2026-501` 15 USDC on-chain
([`24afd84f…`](https://stellar.expert/explorer/testnet/tx/24afd84f870e970e434ce839d5eabc22283ba882c8afbafadd5d81ed01cfdd2b));
replay `#13`, unapproved `#12`, wrong-supplier `#14`, window-cap `#11`
all simulation-rejected; revoke refunds 25 USDC
([`c597214e…`](https://stellar.expert/explorer/testnet/tx/c597214e911cd2782a0159798cee4c893542fd8e754213089cbcda7833071aaa)).

### Per-invoice receipt / audit export

Every proof payment and blocked attempt above is exported as the audit
trail a shop owner files: [`docs/receipts.csv`](./docs/receipts.csv) +
[`docs/receipts.json`](./docs/receipts.json) (12 records, reconciling
totals per asset/status), generated from
[`docs/receipt-records.json`](./docs/receipt-records.json) by
`node examples/export-receipts.mjs docs/receipt-records.json docs/receipts`.
Paid rows must carry their on-chain tx hash; blocked-simulation rows
must not — the exporter enforces both and its tests run with
`node --test tools/mcp-pay-invoice/receipts.test.mjs` (4/4).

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

**Live judge vault (v2, for judging):**
`CBU75UFEE2CSFLVNZQSQSBPKOFJTPNAV4ELZIH4RWFCQSB4ARWNMVNNE`, deployed
17 Dec 2026, funded 60 XLM (2 suppliers, 25/payment, 60 total, 40 per
rolling 24h, policy expires 31 Mar 2027), left live and non-revoked
with `INV-2026-401` (max 20 XLM) pre-approved. The demo sandbox, MCP
tool, and `examples/agent-pays-invoice.mjs` point at it; simulations
verified live 17 Dec: approved invoice allowed, unapproved → `#12`,
wrong supplier → `#14`, over approved max → `#15`.

**Reset note:** no testnet reset occurred on 16 Dec 2026 (verified on
Horizon 17 Dec; current Stellar docs list no resets scheduled for
2026). A future reset would wipe testnet vaults; `proof.json`,
`V2-PROOF.md`, `USDC-PROOF.md`, receipts, and screenshots are the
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
`pay` exactly as in the final proof table. The v1 flow is: deploy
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
node examples/agent-pays-invoice.mjs   # approved allowed + #12/#14/#15 blocked (live v2 judge vault)
node --test tools/mcp-pay-invoice/receipts.test.mjs  # receipt export tests (4/4)
node examples/export-receipts.mjs docs/receipt-records.json docs/receipts  # regenerate audit export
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
  (final run 17 Dec 2026, `USDC-PROOF.md`). Other SAC assets untested.
- MCP sign+submit exercised on-chain 17 Dec 2026 on a throwaway vault
  (tx `9dacd561…`); x402/MPP settlement not claimed (policy gate only,
  see `X402-NOTES.md`).
- One agent, one policy per vault instance; deploy one vault per job.
- Next: batch invoice approval, MPP session channel under vault policy,
  wallet-connect owner UI, audit + mainnet pilot with a real
  small-business user. (Per-invoice receipt/audit export shipped:
  `docs/receipts.csv` / `docs/receipts.json`.)
