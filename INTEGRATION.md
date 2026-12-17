# Orbit Allowance — agent integration guide (v2, invoice-bound)

Give an AI agent a bounded accounts-payable budget on Stellar: the owner
locks funds in an `OrbitVaultV2` Soroban contract whose policy is set
atomically in the constructor (supplier allowlist, per-payment cap, total
cap, rolling-window cap, expiry), then **pre-approves each invoice**
on-chain. The agent can only execute approved invoices — once each,
inside every cap. It cannot invent, redirect, inflate, or replay a
payment, and never holds the treasury key. Testnet prototype, not
audited — do not use with real funds.

Live judge vault (testnet, funded 60 XLM, non-revoked, policy expires
31 Mar 2027, `INV-2026-401` max 20 XLM pre-approved):
`CBU75UFEE2CSFLVNZQSQSBPKOFJTPNAV4ELZIH4RWFCQSB4ARWNMVNNE`
Try simulations against it in the demo page sandbox (`web/index.html`) or
`node examples/agent-pays-invoice.mjs` before integrating anything.

## Contract interface (real, from `contracts/orbit-vault-v2/src/lib.rs`)

Amounts are integer stroops (1 XLM/USDC = 10,000,000 stroops).
`expires_at` values are Unix timestamps (seconds). `invoice_id` is a
32-byte id; our convention is
`SHA-256("<invoice_ref>|<supplier>|<max_amount_stroops>")` computed
off-chain by the owner (any document hash works — the contract enforces
the binding stored at approval, not the document's truth).

| Function | Auth | Returns / effect |
|---|---|---|
| `__constructor(owner, agent, token, suppliers, per_payment_cap, total_cap, window_cap, window_seconds, expires_at)` | deployer | Policy set atomically at deploy; invalid params abort deployment. No `initialize` exists. |
| `fund(from, amount)` | owner | Transfers policy token into the vault. |
| `add_supplier(supplier)` / `remove_supplier(supplier)` | owner | Maintains allowlist (max 32). Removal immediately cuts off that supplier's pending invoices. |
| `approve_invoice(invoice_id, supplier, max_amount, expires_at, invoice_ref)` | owner | One-time authorization bound to supplier + max + expiry. An id can be approved once ever. |
| `cancel_invoice(invoice_id)` | owner | Cancels an unpaid approval permanently. |
| `pay(invoice_id, destination, amount)` | agent `require_auth` | Checks revoked, expiry, invoice approved/unused/unexpired, supplier binding + allowlist, invoice max, per-payment/window/total caps, balance; then SAC-transfers and consumes the authorization (even a partial payment consumes it). |
| `revoke_and_refund()` | owner | Kills policy, refunds remainder, returns refunded stroops. |
| `get_policy()` / `get_invoice(id)` / `is_supplier(addr)` | read-only | Policy + `window_spent` + balance; invoice state; membership. |

Native XLM SAC on testnet:
`CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`;
Circle testnet USDC SAC:
`CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA`.
Both proven end-to-end 17 Dec 2026 (`contracts/orbit-vault-v2/V2-PROOF.md`,
`USDC-PROOF.md`).

## MCP tool: `pay_invoice` (runnable, zero dependencies)

[`tools/mcp-pay-invoice/`](./tools/mcp-pay-invoice/README.md) is a working
MCP server (manual JSON-RPC over stdio, Node >= 18, no install step)
exposing invoice-bound `pay_invoice` and `get_policy` to any MCP-capable
agent framework, simulation-first by default:

```bash
node tools/mcp-pay-invoice/server.mjs        # MCP stdio server (live v2 judge vault)
node examples/agent-pays-invoice.mjs         # approved allowed + #12/#14/#15 blocked, live
node examples/x402-challenge-check.mjs       # read-only x402 challenge check
node --test tools/mcp-pay-invoice/receipts.test.mjs   # receipt export tests (4/4)
node examples/export-receipts.mjs docs/receipt-records.json docs/receipts  # audit export
```

`pay_invoice` arguments: `destination`, `amount_xlm` or
`amount_stroops`, `invoice_ref` (required), optional `invoice_id`
(64 hex) and `max_amount_stroops` when the approved maximum differs from
the amount paid, optional `submit`. Policy blocks return structured
refusals, e.g. `{allowed: false, code: 12, reason: "InvoiceNotApproved"}`.
Real submission requires the operator to set `ORBIT_ALLOW_SUBMIT=1` +
`AGENT_SECRET` (agent key only) and the call to pass `submit: true` after
a clean simulation. Exercised end-to-end 17 Dec 2026 on a throwaway v2 vault
(`CCMHPDNQ7DL5PQTD43CCRNMES3X6TFX2BXEL6S5L5VKHEJ3GIOI6OG4P`): owner
approved `INV-2026-601` (max 20 XLM), then MCP `pay_invoice` with
`submit: true` signed with the agent key only and submitted
[tx `9dacd561…`](https://stellar.expert/explorer/testnet/tx/9dacd561b478cfda5458e9a6cb169394708fd59337f49300f69966f7fcf316b6)
— SUCCESS on-chain. (First attempt exposed a sequence-number parsing
bug, `tx_bad_seq`; fixed and re-proven the same day.)
It was deliberately not exercised against the live judge vault (that
would spend the invoice judges simulate with).

## Receipt / audit export

`tools/mcp-pay-invoice/receipts.mjs` turns payment records into
`receipts.csv` (for the spreadsheet/accountant) + `receipts.json`
(reconciling totals per asset/status). Paid rows must carry their
on-chain tx hash; blocked-simulation rows must not — the exporter
enforces both. The final proof run's export is committed at
`docs/receipts.csv` / `docs/receipts.json` (12 records: XLM + USDC paid,
replay/unapproved/wrong-supplier/window blocks, refunds).

## 10-minute integration (testnet)

1. **Install the Stellar CLI** and Rust + `wasm32v1-none` target
   (https://developers.stellar.org/docs/build/smart-contracts/getting-started/hello-world).
2. **Create throwaway identities** (owner, agent, suppliers) and fund via
   Friendbot — commands in README "Reproduce".
3. **Build + deploy one vault per job** with the policy as constructor
   arguments (see README / `V2-NOTES.md` for the exact argument list):
   `stellar contract build --package orbit-vault-v2`, then deploy
   `orbit_vault_v2.wasm` with `-- --owner <G> --agent <G> --token <SAC>
   --suppliers '["<G>","<G>"]' --per_payment_cap <stroops>
   --total_cap <stroops> --window_cap <stroops> --window_seconds 86400
   --expires_at <unix>`.
4. **Fund** from the owner: `fund --from <owner> --amount <stroops>`.
5. **Owner approves each invoice** before the agent may pay it:
   `approve_invoice --invoice_id <sha256 hex> --supplier <G>
   --max_amount <stroops> --expires_at <unix> --invoice_ref INV-...`.
6. **Wire the agent:** point the MCP server (or your own client) at the
   vault with the agent secret in env. Simulate-first is the default;
   only sign after a clean simulation.
7. **Verify:** `get_policy` shows caps/window spent/balance; paying an
   unapproved invoice simulates to `Error(Contract, #12)`.
8. **End the job:** owner calls `revoke_and_refund()`; remainder returns
   in the same call and further `pay` attempts fail with `#3`.
9. **File the audit trail:** export receipts CSV/JSON per invoice.

## Error codes (v2)

| Code | Name | Agent action |
|---:|---|---|
| 1 | InvalidPolicy | Fix constructor policy parameters |
| 2 | Unauthorized | Wrong caller for this action |
| 3 | Revoked | Stop; budget no longer exists |
| 4 | AlreadyRevoked | Nothing left to refund |
| 5 | Expired | Owner must create a new policy |
| 6 | WrongDestination | Destination not allowlisted; do not retry others |
| 7 | OverPerPaymentCap | Escalate to owner |
| 8 | OverTotalCap | Budget exhausted; escalate |
| 9 | InvalidAmount | Fix the amount |
| 10 | InsufficientBalance | Owner must fund more |
| 11 | OverWindowCap | Wait for window capacity to return, or escalate |
| 12 | InvoiceNotApproved | Owner never approved this invoice; do not invent payments |
| 13 | InvoiceAlreadyUsed | Replay rejected; invoice already paid |
| 14 | WrongSupplierForInvoice | Destination is not the approved supplier for this invoice |
| 15 | OverInvoiceAmount | Amount exceeds owner-approved maximum |
| 16 | InvoiceExpired | Approval expired; owner must re-approve under a new id |
| 17 | InvoiceAlreadyApproved | Id already used once ever; use a new id |
| 18 | SupplierAlreadyAllowed | Already allowlisted |
| 19 | SupplierNotAllowed | Not allowlisted |
| 20 | AllowlistFull | Max 32 suppliers |
| 21 | InvoiceCancelled | Owner cancelled this approval |
| 22 | WindowHistoryFull | Wait for old payments to age out of the window |

Treat policy refusals as final: do not retry with a tweaked
destination/amount/invoice to probe the policy; escalate to the owner.

x402/MPP status: both protocols are Stellar-native today, but their
settlement is a signed SEP-41 `transfer(...)` auth entry, which a vault
`pay()` cannot directly produce. [`X402-NOTES.md`](./X402-NOTES.md)
records the verified state and honest integration options; settlement
through the vault is not claimed.

## Safety boundaries

- Caps bind only funds locked in the vault. Keep the agent's own account
  balance near zero (fees only).
- One agent, one policy per vault. Deploy a fresh vault per job; revoke
  when done. The owner must approve every invoice — that control is also
  the friction (batch approval is roadmap, not claimed).
- Unaudited testnet prototype. Mainnet would require an audit and a real
  pilot first.
