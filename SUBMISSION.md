# DoraHacks BUIDL draft — Orbit Allowance

> Draft only. Not submitted. Repo/demo/video links filled; re-verify after 16 Dec testnet reset re-deploy.

## Title

**Orbit Allowance — Give your AI agent a budget it physically cannot exceed**

## One-line claim

A capped, expiring, destination-allowlisted Soroban vault that lets a
small-business owner delegate supplier payments to an AI agent without
giving it the treasury key or an unrestricted balance — the network
enforces the budget, not a prompt. ("Cannot exceed" = cannot exceed
from this vault, assuming correct initialization; the contract is
unaudited and the cap does not bind funds the agent holds elsewhere.)

## Problem

AI agents are starting to spend money. Spend-policy vaults already
exist in other ecosystems, and Stellar's documented classic patterns
for delegated spending (multisig, claimable balances) provide no
destination allow-list and no per-period spend rule
(https://developers.stellar.org/docs/tools/cli/agent-cli/guides/delegate-spending).
Once funds are claimed, they are the agent's outright. For a small
business delegating a supplier-invoice job, that means choosing between
not automating payments at all and trusting agent software with money
it could redirect or overspend — exactly what a prompt injection or a
buggy agent would do. Orbit Allowance's angle is accounts-payable
controls for that job: approved supplier, job-sized caps, invoice
reference on every payment, owner revoke/refund, and auditable proof.

## Solution

One small Soroban contract, `OrbitVault`, holds the funds and the policy:

- Owner initializes a policy: approved supplier only, **25 XLM max per
  payment, 60 XLM max total**, expiry — then funds the vault.
- Agent calls `pay(destination, amount, invoice_ref)` with
  `require_auth`. The contract checks revoked / expired / allowlist /
  per-payment cap / total cap / balance, then transfers native XLM via
  its Stellar Asset Contract and emits a `PaymentEvent` with the invoice
  reference.
- Owner can `revoke_and_refund()` at any time; the remainder returns in
  the same call and the policy is dead.

The demo page (`web/index.html`, single static file, no build step, no
wallet needed) has two parts: a **recorded replay** of the completed
testnet run in six steps (that policy is revoked — labeled as a
recording), and a **judge sandbox** against a fresh live vault where a
judge can edit destination/amount and run a real `pay` simulation via
Soroban RPC (no signing, nothing submitted). The page attempts a live
read-only `get_policy()` read of the fresh vault and falls back to
recorded proof with the source labeled either way.

## Stellar 2026 tech choices

- **Soroban smart contract (Rust, soroban-sdk 29)** — policy enforced by
  the network, one contract, no custom token/oracle/multi-contract
  surface.
- **Native XLM via Stellar Asset Contract (SAC)** — accounts and
  contracts move the same asset, no bridge or wrapped token.
- **`Address.require_auth()`** — host verifies the agent authorized this
  exact call and handles replay protection; no secret touches the
  contract.
- **Contract events** (`Initialized`, `Funded`, `Payment`, `Revoked`) —
  judge-readable audit trail tied to invoice references.
- **Storage TTL extension** on every mutation, reducing archive risk
  (an idle policy can still archive eventually).
- **Testnet + Friendbot** throwaway identities — full proof at $0. The
  same code path would run on mainnet, but mainnet would require
  constructor-arg initialization, an audit, and a real pilot first.

## Proof (Stellar testnet, 14 Dec 2026)

Vault contract:
[`CDT6OI7JWEURUABV4E7QB5V7IGDVK6TCJSN2LUQDCIVE4AFAYW7F5ZXU`](https://lab.stellar.org/r/testnet/contract/CDT6OI7JWEURUABV4E7QB5V7IGDVK6TCJSN2LUQDCIVE4AFAYW7F5ZXU)
· Native XLM SAC: `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`
· Machine-readable record: `proof.json` · Unit tests: **7/7 pass**
(`cargo test -p orbit-vault`, against a real SAC in the Soroban test host)

| Step | Evidence | Result |
|---|---|---|
| Deploy | [tx `34f8f2c6…`](https://stellar.expert/explorer/testnet/tx/34f8f2c6739961e386a953dc6c99dd0745b4d5b0c177834671b5b6d0972ff940) | WASM 8,110 bytes |
| Initialize policy | [tx `6e896864…`](https://stellar.expert/explorer/testnet/tx/6e896864b8051e540276f36f0e7fe529133db2e211d1f20e8b59cca1c8b59d48) | Supplier-only, 25/60 XLM caps |
| Fund 60 XLM | [tx `45107b73…`](https://stellar.expert/explorer/testnet/tx/45107b733ae9bb66f76c8d761ea46ec53299b05c44188dc132477e80b9f302aa) | Vault balance 60 XLM |
| Agent pays supplier 20 XLM (`INV-2026-001`) | [tx `066190cc…`](https://stellar.expert/explorer/testnet/tx/066190ccd0045a7b814bdef9d5705d229ef0029b85f1bdf664835c37e95728cb) | Supplier 10,000 → 10,020 XLM |
| Agent pays wrong destination 10 XLM | simulation-rejected, `Error(Contract, #8)` | WrongDestination; blocked account stayed 10,000 XLM |
| Agent pays 30 XLM (over cap) | simulation-rejected, `Error(Contract, #9)` | OverPerPaymentCap |
| Owner revoke + refund | [tx `b93a69fc…`](https://stellar.expert/explorer/testnet/tx/b93a69fc54ecdb22859ad8c2039e93bb80aeb4a9571c965203616ed43cf63391) | 40 XLM refunded; vault 0 |
| Agent pays after revoke | simulation-rejected, `Error(Contract, #5)` | Revoked |

**Fresh live demo policy:** a second vault from the same WASM,
[`CCZPD6QB…GCRI`](https://lab.stellar.org/r/testnet/contract/CCZPD6QBHSZBOXZEZU7NKHK2PEFMPOINVIN62YV2SAWAIZYF7HDBGCRI),
was deployed 14 Dec 2026, funded 60 XLM (supplier-only, 25/60 caps,
expires 31 Jan 2027), and left live and non-revoked for judging.
Deploy [tx `c4557d69…`](https://stellar.expert/explorer/testnet/tx/c4557d690c99da4fe080475ed16dd070f94e71d2fcff267d6e5bdc738e70daf1) ·
initialize [tx `be435b22…`](https://stellar.expert/explorer/testnet/tx/be435b220d4c29d6114b706eb692d65fd401aa45481470f1f564f89b6b0e97a1) ·
fund [tx `fd70eab3…`](https://stellar.expert/explorer/testnet/tx/fd70eab350390c42093c2117ae11c550c1930eeb52bfdddd41aa7cd6b662e5ac).
Judge sandbox simulations against it: supplier 20 XLM simulates OK,
wrong destination → `Error(Contract, #8)`, 30 XLM → `Error(Contract,
#9)`. **Testnet reset 16 Dec 2026:** this vault may vanish at reset —
re-deploy/re-proof after 16 Dec and update IDs before submitting.

Honest note: blocked attempts have no tx hash because the Stellar CLI
simulates first and refuses to submit a failing transaction. The
simulation runs the real contract against live testnet state; identical
checks are unit-tested. We label this instead of inventing hashes.

## Limitations

- Testnet prototype. Not audited, not mainnet, not for real funds.
- One agent, one allowlisted destination, one policy per vault instance
  (deploy one vault per job — cheap and auditable).
- Total cap + expiry only; no rolling-window reset yet.
- Native XLM tested end-to-end; the contract is designed to accept any
  SAC token id in `initialize` (e.g. USDC), untested for other tokens.
- `initialize` is permissionless-once; deployer initializes in the same
  flow. Constructor args would remove the race.

## Roadmap

1. Rolling-window caps (e.g. 60 XLM/day) + multiple allowlist entries.
2. USDC (SAC) end-to-end test + anchor off-ramp story for real supplier
   payments.
3. Constructor-arg initialization; policy templates (per-job,
   per-supplier, per-agent).
4. Wallet-connect owner UI + agent SDK snippet (`pay_invoice()` one-liner
   for agent frameworks).
5. Audit + mainnet pilot with a real small-business user.

## Links

- Public repo: https://github.com/receh0910/orbit-allowance
- Live demo: https://receh0910.github.io/orbit-allowance/
- Demo video (2:38, Unlisted): https://youtu.be/YGJLtqTithA
  (shows the v1 flow; if stage-2 v2 changes the flow materially, re-cut before submission)
- Contract (testnet, historical proof run): https://lab.stellar.org/r/testnet/contract/CDT6OI7JWEURUABV4E7QB5V7IGDVK6TCJSN2LUQDCIVE4AFAYW7F5ZXU
- Live demo vault (testnet, non-revoked, expires 31 Jan 2027): https://lab.stellar.org/r/testnet/contract/CCZPD6QBHSZBOXZEZU7NKHK2PEFMPOINVIN62YV2SAWAIZYF7HDBGCRI
- Agent integration guide: `INTEGRATION.md` in the repo

---

## Demo video script (2–3 minutes)

Recording setup: demo page open at step 1 (full screen, 1280×720+),
explorer tabs pre-opened for the payment and revoke txs, terminal ready
with `cargo test -p orbit-vault` already run. Speak over screen actions;
every claim on screen is a real testnet artifact.

### 0:00–0:10 — Hook (demo page, step 1 visible)

> "This AI agent needs to pay a supplier — but I will not give it my
> treasury key. So I gave it a budget it cannot exceed — from this
> vault, the contract simply won't let it."
>
> On screen: title + policy card — supplier only, max 25 XLM per
> payment, max 60 total. Cursor traces the three numbers.

### 0:10–0:35 — The problem (scroll to "Why Stellar")

> "Stellar's own agent-spending guide says the classic patterns have no
> destination allow-list and no spend rule. Once an agent claims funds,
> they're gone. Orbit Allowance brings accounts-payable controls to
> that job: one Soroban contract that holds the money and the rules."
>
> On screen: "accounts-payable controls" card, then back to top.

### 0:35–1:05 — Allowed payment (click Next → step 2, then explorer tab)

> "The agent pays invoice INV-2026-001 — 20 XLM to the approved
> supplier, inside both caps. The contract checks every rule, transfers
> via the native-XLM Stellar Asset Contract, and emits an event with the
> invoice reference."
>
> On screen: step 2 verdict "Paid, supplier 10,000 → 10,020", click the
> payment tx link, show it successful on stellar.expert, back to demo.

### 1:05–1:40 — Blocked attempts (Next → step 3, Next → step 4)

> "Now the agent tries to pay the wrong address — blocked,
> WrongDestination, error 8. Then it tries 30 XLM, over the per-payment
> cap — blocked, error 9. These were rejected in simulation by the real
> contract against live testnet state; there's no tx hash because the
> CLI won't submit a failing transaction, and we label that honestly.
> A prompt-injected agent cannot redirect or overspend — the network
> says no."
>
> On screen: red verdicts on steps 3 and 4, proof panel error codes.

### 1:40–2:05 — Revoke (Next → step 5, Next → step 6)

> "Job done, owner revokes: the remaining 40 XLM comes back in the same
> call. And if the agent tries again — error 5, Revoked. The budget no
> longer exists."
>
> On screen: refund verdict, vault 0, status REVOKED; step 6 blocked.

### 2:05–2:35 — Proof and code (scroll proof table; terminal flash)

> "The allowed payment and refund are on-chain and linked here; the
> blocked attempts are simulation-rejected and labeled. Seven of seven
> unit tests pass against a real Stellar Asset Contract. And this
> isn't only a recording: a fresh vault is live right now — watch me
> simulate a payment against it, and a blocked one."
>
> On screen: proof table, judge sandbox simulate allowed + blocked,
> `cargo test` 7 passed.

### 2:35–3:00 — Close (back to top, step 1)

> "Orbit Allowance: bounded authority for AI agents, enforced by
> Stellar. Roadmap: rolling daily caps, USDC, an agent SDK one-liner.
> Testnet prototype today — accounts-payable controls for agent
> payments, enforced by Stellar."
>
> On screen: title card; end on the claim line.
