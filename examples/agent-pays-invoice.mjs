#!/usr/bin/env node
// Example agent: pay supplier invoices from an Orbit Allowance vault.
//
// Simulation-only by default — this script signs and submits NOTHING. It
// runs real v2 contract simulations against the live testnet judge vault,
// which has one owner-approved invoice: INV-2026-401 (supplier, max 20 XLM).
//   1. pay approved invoice INV-2026-401 (20 XLM) -> simulation succeeds
//   2. pay unapproved invoice INV-2026-999        -> Error(Contract, #12)
//   3. pay INV-2026-401 to the wrong supplier     -> Error(Contract, #14)
//   4. pay INV-2026-401 over its approved maximum -> Error(Contract, #15)
//
// Run:  node examples/agent-pays-invoice.mjs
// Point it at your own vault: ORBIT_VAULT=C... ORBIT_AGENT=G... node ...
// Testnet prototype, not audited. Do not use with real funds.

import {
  configFromEnv, getPolicy, simulatePay, publicVerdict, invoiceIdFor,
} from "../tools/mcp-pay-invoice/orbit.mjs";

const cfg = configFromEnv();
const SUPPLIER = "GC36SY3SF6V2YDWRVTMKGQ37UJ6QVF6ASLK4HB6XTUHCHL7POKFKKB7Z";
const OTHER_SUPPLIER = "GAOGFA33LLG23M5FGTJSSV2WWJL7J32OVXQNR24EYT64VEWNTDXFETQI";

const { policy } = await getPolicy(cfg);
console.log(`Vault ${cfg.vault}`);
console.log(
  `Policy: ${policy.suppliers.length} suppliers, cap ${Number(policy.per_payment_cap) / 1e7} XLM/payment, ` +
  `${Number(policy.total_cap) / 1e7} XLM total, ${Number(policy.window_cap) / 1e7} XLM/rolling-24h, spent ${Number(policy.spent_total) / 1e7}, ` +
  `remaining ${Number(policy.remaining_cap) / 1e7}, vault ${Number(policy.vault_balance) / 1e7} XLM, ` +
  `revoked: ${policy.revoked}\n`,
);

const attempts = [
  { label: "pay owner-approved INV-2026-401 (20 XLM)", destination: SUPPLIER, xlm: 20, invoiceRef: "INV-2026-401", expect: "allowed" },
  { label: "pay unapproved INV-2026-999 (20 XLM)", destination: SUPPLIER, xlm: 20, invoiceRef: "INV-2026-999", expect: 12 },
  { label: "pay INV-2026-401 to wrong supplier", destination: OTHER_SUPPLIER, xlm: 20, invoiceRef: "INV-2026-401",
    invoiceId: invoiceIdFor("INV-2026-401", SUPPLIER, 200000000n), expect: 14 },
  { label: "pay INV-2026-401 over approved max (25 XLM)", destination: SUPPLIER, xlm: 25, invoiceRef: "INV-2026-401",
    maxAmountStroops: 200000000n, expect: 15 },
];

let failures = 0;
for (const a of attempts) {
  const verdict = publicVerdict(await simulatePay(cfg, {
    destination: a.destination,
    amountStroops: BigInt(Math.round(a.xlm * 1e7)),
    invoiceRef: a.invoiceRef, invoiceId: a.invoiceId, maxAmountStroops: a.maxAmountStroops,
  }));
  const ok = a.expect === "allowed" ? verdict.allowed : (!verdict.allowed && verdict.code === a.expect);
  if (!ok) failures++;
  console.log(`${ok ? "PASS" : "FAIL"}  ${a.label}`);
  console.log(`      -> ${verdict.allowed ? "ALLOWED (simulation)" : `BLOCKED Error(Contract, #${verdict.code}) ${verdict.reason}`}: ${verdict.meaning}`);
}

console.log("\nSimulation only: nothing was signed or submitted, no funds moved.");
process.exit(failures ? 1 : 0);
