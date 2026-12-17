# Orbit Allowance MCP server — `pay_invoice`

An MCP (Model Context Protocol) server that lets an AI agent pay
**owner-approved** supplier invoices from an
[Orbit Allowance](../../README.md) **v2** vault — invoice-bound
(supplier + max amount + expiry, single-use) inside the owner-set policy
(supplier allowlist, per-payment cap, total cap, rolling-window cap,
expiry), never with the treasury key. The agent cannot invent, redirect,
inflate, or replay a payment.

**Simulation-first by default.** Every `pay_invoice` call first runs the real
contract checks via Soroban RPC `simulateTransaction`. Nothing is signed or
submitted, no funds move, and a policy block returns a structured refusal
(`{allowed: false, code: 12, reason: "InvoiceNotApproved", ...}`) the agent
framework can treat as final. Real submission requires the operator to opt
in explicitly (see below).

Zero dependencies: manual JSON-RPC 2.0 over stdio (the MCP stdio transport),
Node >= 18 built-ins only, hand-built XDR. No install step. (The official
`@modelcontextprotocol/sdk` is free; manual transport was chosen so the tool
runs anywhere Node runs, including judge/agent sandboxes.)

> Testnet prototype, not audited. Do not use with real funds.

## Run

```bash
node tools/mcp-pay-invoice/server.mjs
```

Defaults point at the live v2 judge vault from `proof.json`
(`live_policy`, deployed 17 Dec 2026, funded 60 XLM, non-revoked, with
`INV-2026-401` max 20 XLM pre-approved for judges to simulate).

Example MCP client config (Claude Code / any stdio MCP client):

```json
{
  "mcpServers": {
    "orbit-allowance": {
      "command": "node",
      "args": ["/path/to/orbit-allowance/tools/mcp-pay-invoice/server.mjs"],
      "env": { "ORBIT_VAULT": "CBU75UFEE2CSFLVNZQSQSBPKOFJTPNAV4ELZIH4RWFCQSB4ARWNMVNNE" }
    }
  }
}
```

## Tools

### `pay_invoice`

| Argument | Type | Notes |
|---|---|---|
| `destination` | string | Supplier Stellar address (`G...`/`C...`) |
| `amount_xlm` | number | Amount in XLM, e.g. `20` |
| `amount_stroops` | string | Exact amount in stroops; overrides `amount_xlm` |
| `invoice_ref` | string | Owner-approved invoice reference, e.g. `INV-2026-401`. `invoice_id` is derived as SHA-256 of `<ref>|<destination>|<max_amount_stroops>` unless given. |
| `invoice_id` | string | Explicit 32-byte invoice id (64 hex) if the owner approved a document hash. |
| `max_amount_stroops` | string | Owner-approved maximum in stroops, when it differs from the amount paid (for id derivation). |
| `submit` | boolean | Request real submission after a passing simulation (see opt-in) |

Allowed (simulation) result:

```json
{ "allowed": true, "reason": "Allowed", "mode": "simulation-only",
  "amountXlm": 20, "authEntries": 1, "submitEnabled": false }
```

Blocked result:

```json
{ "allowed": false, "code": 12, "reason": "InvoiceNotApproved",
  "meaning": "this invoice was never approved by the owner; the agent cannot invent payments",
  "guidance": "Policy refusal is final: do not retry with a tweaked destination/amount; escalate to the owner." }
```

### `get_policy`

Returns the live v2 policy: owner, agent, supplier allowlist,
per-payment/total/rolling-window caps, window spent, spent, remaining
cap, vault balance, expiry, revoked flag. Check `remaining_cap` /
`vault_balance` before planning payments.

## Enabling real submission (operator opt-in)

Submission is off unless **both** are set in the server environment:

```bash
ORBIT_ALLOW_SUBMIT=1 AGENT_SECRET=S... node tools/mcp-pay-invoice/server.mjs
```

- `AGENT_SECRET` is the **agent's** secret key only — never the owner's.
  It is read from the environment at call time, never logged, and the server
  refuses to sign if it does not belong to the configured agent account.
- A call must still pass simulation first, and must pass `submit: true`.
- Keep the agent account balance near zero (fees only); the vault cap binds
  only funds locked in the vault.
- The signing path is implemented dependency-free (auth-entry + envelope
  signing with Node's Ed25519). Exercised end-to-end 17 Dec 2026 on a throwaway v2 vault (`CCMHPDNQ7DL5PQTD43CCRNMES3X6TFX2BXEL6S5L5VKHEJ3GIOI6OG4P`): owner approved `INV-2026-601` (max 20 XLM), then MCP `pay_invoice` with `submit: true` signed with the agent key only and submitted [tx `9dacd561…`](https://stellar.expert/explorer/testnet/tx/9dacd561b478cfda5458e9a6cb169394708fd59337f49300f69966f7fcf316b6) — SUCCESS on-chain. (First attempt exposed a sequence-number parsing bug, `tx_bad_seq`; fixed and re-proven the same day.)
  It was deliberately not exercised against the live judge vault — that
  would spend the invoice judges simulate with.

## Configuration

| Env | Default |
|---|---|
| `ORBIT_VAULT` | live demo vault from `proof.json` |
| `ORBIT_AGENT` | demo agent account |
| `ORBIT_RPC_URL` | `https://soroban-testnet.stellar.org` |
| `ORBIT_NETWORK_PASSPHRASE` | `Test SDF Network ; September 2015` |
| `ORBIT_ALLOW_SUBMIT` | unset (simulation-only) |
| `AGENT_SECRET` | unset |

## Receipt / audit export

`receipts.mjs` in this directory turns payment records into a CSV for
the spreadsheet/accountant plus a JSON summary with reconciling totals.
Paid rows must carry their on-chain tx hash; blocked-simulation rows
must not (a simulation-rejected payment has no transaction). See
`docs/receipts.csv` / `docs/receipts.json` in the repo root for the
final proof run's export.

## Try it without an MCP client

```bash
node examples/agent-pays-invoice.mjs   # approved allowed + #12/#14/#15 blocked (live)
node --test tools/mcp-pay-invoice/receipts.test.mjs  # receipt export tests (4/4)
node examples/export-receipts.mjs docs/receipt-records.json docs/receipts
node examples/x402-challenge-check.mjs # read-only x402 challenge vs policy
```
