# x402 / MPP on Stellar — research notes for Orbit Allowance

Checked 14 Dec 2026 against official Stellar docs. Short version: both
protocols are real and Stellar-native today, but neither can be settled
directly by an Orbit vault `pay()` call as-is. The honest integration shape
is policy-checking in front of a protocol client, or a future contract that
speaks the protocol's authorization format.

## What verifiably exists

- **x402 on Stellar** (official docs, updated days before this check):
  per-request HTTP payments for AI agents/APIs. On Stellar it works through
  Soroban authorization entries; any SEP-41 token, default USDC. Facilitators
  exist (Coinbase hosted, testnet; OpenZeppelin "Built on Stellar" relayer
  plugin, self-hostable). Client packages: `@x402/stellar`, `@x402/fetch`.
  Official demo endpoint charges 0.01 testnet USDC:
  `https://stellar.org/x402-demo/api/protected/testnet`.
  Source: https://developers.stellar.org/docs/build/agentic-payments/x402
  and https://developers.stellar.org/docs/tools/cli/agent-cli/guides/pay-for-apis-x402
- **MPP (Machine Payments Protocol) on Stellar** (official docs): also
  HTTP 402-based, Soroban SAC transfers, no external facilitator. SDK
  `@stellar/mpp` with two intents: `charge` (one SAC transfer per request,
  pull/push modes) and `session` (unidirectional payment channel: deposit
  once, off-chain cumulative commitments). Live demo at mpp.stellar.buzz.
  Source: https://developers.stellar.org/docs/build/agentic-payments/mpp
- Stellar's own x402 announcement mentions an "x402-MCP server" that would
  let an agent "authorize payments via smart wallets within user-defined
  spending policies" — listed as in active development, not shipped (per the
  official pay-for-APIs guide). That gap is exactly Orbit Allowance's angle.

## Proof of concept (run, read-only)

`examples/x402-challenge-check.mjs` fetches the official demo endpoint,
decodes the `payment-required` header, and maps the challenge onto the demo
vault policy. Actual output 14 Dec 2026:

```text
GET https://stellar.org/x402-demo/api/protected/testnet -> HTTP 402
accepts: [{ scheme: "exact", network: "stellar:testnet", amount: "100000",
  asset: "CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA" (testnet USDC SAC),
  payTo: "GCHEI4PQEFJOA27MNZRPQNLGURS6KASW76X5UZCUZIXCOJLKXYCXOR2W",
  maxTimeoutSeconds: 300, extra: { areFeesSponsored: true } }]

Orbit policy mapping:
  PASS  scheme is exact
  PASS  network is stellar:testnet
  BLOCK payTo is allowlisted destination
  BLOCK asset matches vault asset
  PASS  amount within per-payment cap
Verdict: BLOCKED by vault policy
```

No payment was made. The challenge terms are machine-readable and small
enough to policy-check before any signing — that part works today.

## The blocker, honestly

x402 `exact` (and MPP `charge`) settlement is a signed Soroban authorization
entry for a specific SEP-41 `transfer(from, to, amount)` invocation, verified
by the facilitator/server against the challenge terms. An Orbit vault payment
is a different invocation — `orbit_vault.pay(destination, amount,
invoice_ref)`, which internally SAC-transfers from the vault. A facilitator
checking for `transfer(agent, payTo, amount)` will not accept a vault `pay()`
auth entry, and the vault cannot produce a `transfer(from=agent, ...)` entry
because the funds sit in the vault, not the agent account. So today:

1. **Policy gate in front of a protocol client (works now, weaker):** the
   MCP `pay_invoice` simulation / challenge check decides *whether* the
   agent may pay; a separate x402/MPP client with its own funded account
   actually pays. The cap is then enforced by software checks, not by the
   vault contract — the exact trust gap Orbit exists to close. Acceptable
   demo, not the end state.
2. **Vault as x402 payer via a custom scheme (future contract work):** a
   server/facilitator that accepts a vault `pay()` settlement proof
   (tx hash + PaymentEvent with invoice ref) as the credential. Needs
   counterparty support; no public facilitator does this today.
3. **MPP `session` channel funded from the vault (future):** MPP's channel
   intent (deposit once, cumulative off-chain commitments) is structurally
   closest to a capped allowance. Funding/closing a channel through vault
   policy checks would put per-request micropayments under the same cap.
   Requires contract integration with the channel contract; not attempted
   here.

Also note the asset mismatch: x402/MPP on Stellar default to USDC, while
the Orbit MVP is proven with native XLM. The contract accepts any SAC id at
`initialize`, but a USDC vault is untested end-to-end (see README
Limitations).

## Bottom line for judges

Orbit Allowance does not claim x402/MPP settlement today. What is proven:
the MCP `pay_invoice` tool (simulation-first, structured policy refusals),
and a read-only x402 challenge check that maps real challenge terms onto
vault policy. The roadmap item is option 3 (MPP session channel under vault
policy) or option 2 if a facilitator accepts vault settlement proofs.
