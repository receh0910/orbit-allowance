# Orbit Allowance v2 — design notes

`orbit-vault-v2` is the accounts-payable version of Orbit Allowance. v1
(`contracts/orbit-vault/`) is untouched and remains the fallback.

## Why v2 exists

A capped, allowlisted, expiring agent spend vault is a known pattern in
the Stellar ecosystem (A-Identity, SpendGuard, AgentVault, Crossmint
scoped signers, CleverCon). v2 does not claim to invent the allowance
vault. Its claim is narrower: **an agent doing a supplier-invoice job
should only be able to execute invoices the owner already approved** —
not merely spend up to a cap to an approved address. None of the
scanned competitors bind payment to a one-time, owner-approved invoice.

## What changed vs v1

| Area | v1 | v2 |
|---|---|---|
| Initialization | Permissionless-once `initialize` (race admitted) | Constructor args at deploy; no `initialize` exists |
| Suppliers | One fixed destination | Allowlist up to 32, owner add/remove |
| Rate limit | Total cap + expiry only | + rolling-window cap (trailing window) |
| Payment authority | Agent picks destination/amount/ref inside caps | Agent can only pay an owner-approved invoice, once |
| Invoice ref | Free-text event field | `invoice_id` hash bound on-chain to supplier + max amount + expiry |
| Fund after expiry | Allowed | Rejected (`Expired`) |

## Interface

Amounts are integer stroops. `expires_at` values are Unix seconds.

| Function | Auth | Effect |
|---|---|---|
| `__constructor(owner, agent, token, suppliers, per_payment_cap, total_cap, window_cap, window_seconds, expires_at)` | deployer | Creates policy atomically; invalid params abort deployment |
| `fund(from, amount)` | owner | Transfers policy token into the vault |
| `add_supplier(supplier)` / `remove_supplier(supplier)` | owner | Maintains allowlist (max 32, no duplicates) |
| `approve_invoice(invoice_id, supplier, max_amount, expires_at, invoice_ref)` | owner | Pre-approves one invoice; id usable once ever |
| `cancel_invoice(invoice_id)` | owner | Cancels an unpaid approval permanently |
| `pay(invoice_id, destination, amount)` | agent | Pays an approved invoice inside every cap; consumes it |
| `revoke_and_refund()` | owner | Kills policy, refunds remainder, returns refunded stroops |
| `get_policy()` / `get_invoice(id)` / `is_supplier(addr)` | read-only | Policy + window spent + balance; invoice state; membership |

## Semantics (exact, no fake precision)

- **Invoice binding.** `invoice_id` is a 32-byte id chosen by the owner,
  in practice a hash of the invoice document computed off-chain. The
  contract stores the binding (supplier, `max_amount`, expiry, ref) at
  approval time; the agent cannot alter it. Approval requires the
  supplier to be allowlisted and `max_amount <= per_payment_cap`.
  An id can be approved once ever — paid, cancelled, or expired ids
  cannot be re-armed.
- **One-time use.** Paying consumes the authorization even if the amount
  is below `max_amount`. The remainder is not payable later; if a
  remainder is genuinely owed the owner approves a new invoice id. This
  is deliberate: partial-payment leftovers are exactly where replay and
  double-pay bugs live.
- **Supplier removal cuts off pending invoices.** The allowlist is
  checked again at pay time, so removing a supplier makes their
  approved-but-unpaid invoices unpayable immediately.
- **Rolling window.** A payment counts toward the window while
  `paid_at + window_seconds > now` (ledger timestamp, seconds). Entries
  older than that are pruned on each payment; the payment is rejected
  if `window_spent + amount > window_cap`. This is a true trailing
  window: capacity returns gradually as payments age out, unlike a
  calendar reset where 2× the cap can leave around midnight. Boundary
  precision is the ledger clock's, nothing finer is claimed. History is
  capped at 128 in-window entries (`WindowHistoryFull`) to bound
  storage growth from many tiny payments.
- **Caps compose.** A payment must satisfy all of: invoice maximum,
  per-payment cap, rolling-window cap, total cap, policy expiry,
  invoice expiry, and vault balance. Effects are written before the SAC
  transfer; a failed transfer reverts the whole transaction.
- **TTL.** Instance and invoice storage TTLs are extended on mutation,
  reducing archive risk; an idle policy can still archive eventually.

## Error codes

| Code | Name | Code | Name |
|---:|---|---:|---|
| 1 | InvalidPolicy | 12 | InvoiceNotApproved |
| 2 | Unauthorized | 13 | InvoiceAlreadyUsed |
| 3 | Revoked | 14 | WrongSupplierForInvoice |
| 4 | AlreadyRevoked | 15 | OverInvoiceAmount |
| 5 | Expired | 16 | InvoiceExpired |
| 6 | WrongDestination | 17 | InvoiceAlreadyApproved |
| 7 | OverPerPaymentCap | 18 | SupplierAlreadyAllowed |
| 8 | OverTotalCap | 19 | SupplierNotAllowed |
| 9 | InvalidAmount | 20 | AllowlistFull |
| 10 | InsufficientBalance | 21 | InvoiceCancelled |
| 11 | OverWindowCap | 22 | WindowHistoryFull |

## Limitations (honest)

- **Unaudited testnet prototype.** Do not use with real funds. Mainnet
  would require an audit and a real pilot; constructor init removes the
  v1 race but is not a substitute for either.
- Caps bind only funds locked in this vault. A compromised agent key
  can still spend anything else it holds; keep the agent account near
  zero (fees only).
- The owner must approve every invoice — that is the control, and also
  the friction. There is no batch approval or standing authorization;
  high-volume AP would need one (roadmap, not claimed).
- `invoice_id` is only as trustworthy as the owner's off-chain hashing
  process; the contract enforces the binding, not the document's truth.
- Native XLM and Circle testnet USDC SACs tested end-to-end; other
  tokens are untested, not claimed.
- One agent and one policy per vault instance; deploy one vault per job.
- No x402/MPP surface in the contract itself; that belongs in the agent
  tool layer calling `pay` (separate stage-2 work).

## Tests

```bash
cargo test -p orbit-vault-v2
# 28 passed; 0 failed (21 + 7 negative-control guard-deletion tests)
```

Against a real Stellar Asset Contract in the Soroban test host:
constructor sets policy / rejects invalid params (3 cases), happy
invoice payment, replay rejected, partial payment consumes
authorization, unapproved invoice, wrong supplier for invoice, amount
over invoice authorization, expired invoice, cancelled invoice,
approval validation, rolling-window cap + rollover, gradual capacity
return, multi-supplier add/remove (incl. pending-invoice cutoff),
allowlist bound, per-payment/total caps across windows, expired policy
(pay + fund), revoke/refund + pay-after-revoke + double-revoke, fund
authorization.

Optimized WASM: 16,977 bytes (`stellar contract build --package
orbit-vault-v2`), vs v1's 8,110 bytes.

Final testnet proof (17 Dec 2026, XLM + USDC): see
[`V2-PROOF.md`](./V2-PROOF.md) and [`USDC-PROOF.md`](./USDC-PROOF.md).
No testnet reset occurred on 16 Dec 2026 (verified on Horizon).
