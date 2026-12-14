# Orbit Allowance — agent integration guide

Give an AI agent a bounded payment budget on Stellar: the owner locks
funds in an `OrbitVault` Soroban contract with a policy (one allowlisted
destination, per-payment cap, total cap, expiry); the agent can only call
`pay` inside that policy. Testnet prototype, not audited — do not use
with real funds.

Live demo vault (testnet, funded 60 XLM, expires 31 Jan 2027):
`CCZPD6QBHSZBOXZEZU7NKHK2PEFMPOINVIN62YV2SAWAIZYF7HDBGCRI`
Try simulations against it in the demo page sandbox (`web/index.html`)
before integrating anything.

## Contract interface (real, from `contracts/orbit-vault/src/lib.rs`)

Amounts are integer stroops (1 XLM = 10,000,000 stroops). `expires_at` is
a Unix timestamp (seconds).

| Function | Auth | Returns / effect |
|---|---|---|
| `initialize(owner, agent, token, destination, per_payment_cap, total_cap, expires_at)` | once, permissionless | Creates the single policy. Initialize immediately after deploy (see Limitations in README). |
| `fund(from, amount)` | `from` = owner, `require_auth` | Transfers policy token from owner into the vault. |
| `pay(destination, amount, invoice_ref)` | agent `require_auth` | Checks revoked → expired → allowlist → amount → per-payment cap → total cap → vault balance, then SAC-transfers to `destination` and emits `PaymentEvent`. |
| `revoke_and_refund()` | owner `require_auth` | Marks revoked, refunds remaining balance to owner, returns refunded stroops. Second call errors. |
| `get_policy()` | read-only | `{owner, agent, token, destination, per_payment_cap, total_cap, spent_total, remaining_cap, vault_balance, expires_at, revoked}` |

Native XLM SAC on testnet:
`CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`
(designed to accept any SAC token id; native XLM and Circle testnet USDC both proven end-to-end, see contracts/orbit-vault-v2/USDC-PROOF.md).

## `pay_invoice()` — agent-side snippet (JS/TS)

Pseudocode against the real interface using `@stellar/stellar-sdk`'s
contract client. The agent holds only its own keypair; it never sees the
owner/treasury key. Simulate first so a blocked payment costs nothing
and returns the contract error code.

```ts
import { contract, Keypair } from "@stellar/stellar-sdk";

const VAULT = "CCZPD6QBHSZBOXZEZU7NKHK2PEFMPOINVIN62YV2SAWAIZYF7HDBGCRI"; // your vault
const RPC_URL = "https://soroban-testnet.stellar.org";
const PASSPHRASE = "Test SDF Network ; September 2015";
const agent = Keypair.fromSecret(process.env.AGENT_SECRET!); // agent key only

const vault = await contract.Client.from({
  contractId: VAULT,
  networkPassphrase: PASSPHRASE,
  rpcUrl: RPC_URL,
  publicKey: agent.publicKey(),
  signTransaction: async (xdr) => {
    const tx = new (await import("@stellar/stellar-sdk")).Transaction(xdr, PASSPHRASE);
    tx.sign(agent);
    return tx.toXDR();
  },
});

const ERRORS: Record<number, string> = {
  5: "Revoked", 7: "Expired", 8: "WrongDestination",
  9: "OverPerPaymentCap", 10: "OverTotalCap",
  11: "InvalidAmount", 12: "InsufficientBalance",
};

export async function payInvoice(destination: string, xlm: number, invoiceRef: string) {
  const amount = BigInt(Math.round(xlm * 10_000_000)); // stroops
  try {
    // 1) Simulate: real contract check, no signing, no fee.
    const sim = await vault.pay(
      { destination, amount, invoice_ref: invoiceRef },
      { simulate: true },
    );
    // 2) Simulation passed -> sign + submit for real.
    const sent = await sim.signAndSend();
    return { ok: true, txHash: sent.sendTransactionResponse?.hash };
  } catch (e: any) {
    // Blocked by policy: parse Error(Contract, #N) and surface it to the
    // agent framework as a hard refusal, not a retryable failure.
    const code = Number(/#(\d+)/.exec(String(e?.message ?? e))?.[1]);
    return { ok: false, code, reason: ERRORS[code] ?? "UnknownContractError" };
  }
}

// Example: inside policy -> pays; wrong destination / over cap -> blocked.
await payInvoice("GC36SY3SF6V2YDWRVTMKGQ37UJ6QVF6ASLK4HB6XTUHCHL7POKFKKB7Z", 20, "INV-2026-001");
```

Notes:

- `pay` requires the **agent's** authorization (`require_auth` on the
  policy's agent address). A different signer cannot spend from the vault.
- Treat policy errors (#5, #7–#12) as final: do not retry with a tweaked
  destination/amount to probe the policy; escalate to the owner instead.
- Read `get_policy()` before planning a batch: `remaining_cap` and
  `vault_balance` tell the agent what budget actually remains.

## 10-minute integration (testnet)

1. **Install the Stellar CLI** and Rust + `wasm32v1-none` target
   (https://developers.stellar.org/docs/build/smart-contracts/getting-started/hello-world).
2. **Create throwaway identities** (owner, agent, supplier) and fund via
   Friendbot — commands in README "Reproduce".
3. **Build + deploy one vault per job:**
   `stellar contract build --package orbit-vault`, then
   `stellar contract deploy --wasm target/wasm32v1-none/release/orbit_vault.wasm --source-account <owner> --network testnet`.
4. **Initialize immediately** (permissionless-once — do not leave a
   deployed vault uninitialized): supplier destination, caps in stroops,
   expiry timestamp. Full command in README.
5. **Fund** from the owner: `fund --from <owner> --amount <stroops>`.
6. **Wire the agent:** drop `payInvoice()` above into your agent tool
   layer with the vault id + agent secret in env. Simulate-first is the
   default; only sign after a clean simulation.
7. **Verify:** `get_policy` shows spent/remaining/vault balance; a wrong
   destination simulation returns `Error(Contract, #8)`.
8. **End the job:** owner calls `revoke_and_refund()`; remainder returns
   in the same call and further `pay` attempts fail with #5.

## Error codes

| Code | Name | Meaning | Agent action |
|---:|---|---|---|
| 1 | AlreadyInitialized | `initialize` called twice | Use the existing policy or deploy a new vault |
| 2 | NotInitialized | Call before `initialize` | Owner must initialize first |
| 3 | InvalidPolicy | Caps ≤ 0, per-payment > total, or expiry in the past | Fix policy parameters |
| 4 | Unauthorized | `fund` from a non-owner | Fund from the owner account |
| 5 | Revoked | Policy revoked by owner | Stop; budget no longer exists |
| 6 | AlreadyRevoked | Second `revoke_and_refund` | Nothing left to refund |
| 7 | Expired | Ledger time past `expires_at` | Stop; owner must create a new policy |
| 8 | WrongDestination | Destination ≠ allowlisted supplier | Stop; do not retry other destinations |
| 9 | OverPerPaymentCap | Amount > per-payment cap | Split only if the owner intended it; otherwise escalate |
| 10 | OverTotalCap | Spent + amount > total cap | Budget exhausted; escalate to owner |
| 11 | InvalidAmount | Amount ≤ 0 | Fix the amount |
| 12 | InsufficientBalance | Vault balance < amount | Owner must fund more, or escalate |

## MCP tool: `pay_invoice` (runnable, zero dependencies)

[`tools/mcp-pay-invoice/`](./tools/mcp-pay-invoice/README.md) is a working
MCP server (manual JSON-RPC over stdio, Node >= 18, no install step) that
exposes `pay_invoice` and `get_policy` to any MCP-capable agent framework.
It implements the simulate-first pattern above against the live demo vault:

```bash
node tools/mcp-pay-invoice/server.mjs        # MCP stdio server
node examples/agent-pays-invoice.mjs         # allowed + blocked simulations
node examples/x402-challenge-check.mjs       # read-only x402 challenge check
```

Default mode is simulation-only: nothing is signed or submitted, and policy
blocks return structured refusals (`{allowed: false, code: 8, reason:
"WrongDestination"}`). Real submission requires the operator to set
`ORBIT_ALLOW_SUBMIT=1` + `AGENT_SECRET` (agent key only) and the call to pass
`submit: true` after a clean simulation. See the tool README for client
config, arguments, and result shapes.

x402/MPP status: both protocols are Stellar-native today, but their
settlement is a signed SEP-41 `transfer(...)` auth entry, which a vault
`pay()` cannot directly produce. [`X402-NOTES.md`](./X402-NOTES.md) records
the verified state, a read-only challenge-check proof of concept against
Stellar's official x402 demo endpoint, and the honest integration options.

## Safety boundaries

- The cap binds only funds locked in the vault. Keep the agent's own
  account balance near zero (fees only) so a compromised agent key has
  nothing else to spend.
- One agent, one destination, one policy per vault. Deploy a fresh vault
  per job/supplier; revoke when done.
- Unaudited testnet prototype. Mainnet would require constructor-arg
  initialization, an audit, and a real pilot first.
