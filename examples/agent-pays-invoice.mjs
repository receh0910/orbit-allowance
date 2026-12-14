#!/usr/bin/env node
// Example agent: pay supplier invoices from an Orbit Allowance vault.
//
// Simulation-only by default — this script signs and submits NOTHING. It
// runs three real contract simulations against the live testnet demo vault:
//   1. allowed payment   (supplier, 20 XLM)  -> simulation succeeds
//   2. wrong destination (attacker, 10 XLM)  -> Error(Contract, #8)
//   3. over per-pay cap  (supplier, 30 XLM)  -> Error(Contract, #9)
//
// Run:  node examples/agent-pays-invoice.mjs
// Point it at your own vault: ORBIT_VAULT=C... ORBIT_AGENT=G... node ...
// Testnet prototype, not audited. Do not use with real funds.

import {
  configFromEnv, getPolicy, simulatePay, publicVerdict,
} from "../tools/mcp-pay-invoice/orbit.mjs";

const cfg = configFromEnv();
const SUPPLIER = "GC36SY3SF6V2YDWRVTMKGQ37UJ6QVF6ASLK4HB6XTUHCHL7POKFKKB7Z";
const ATTACKER = "GAOGFA33LLG23M5FGTJSSV2WWJL7J32OVXQNR24EYT64VEWNTDXFETQI";

const { policy } = await getPolicy(cfg);
console.log(`Vault ${cfg.vault}`);
console.log(
  `Policy: supplier-only, cap ${Number(policy.per_payment_cap) / 1e7} XLM/payment, ` +
  `${Number(policy.total_cap) / 1e7} XLM total, spent ${Number(policy.spent_total) / 1e7}, ` +
  `remaining ${Number(policy.remaining_cap) / 1e7}, vault ${Number(policy.vault_balance) / 1e7} XLM, ` +
  `revoked: ${policy.revoked}\n`,
);

const attempts = [
  { label: "pay supplier invoice INV-2026-001 (20 XLM)", destination: SUPPLIER, xlm: 20, invoiceRef: "INV-2026-001", expect: "allowed" },
  { label: "pay wrong destination (10 XLM)", destination: ATTACKER, xlm: 10, invoiceRef: "INV-EVIL-001", expect: 8 },
  { label: "pay supplier over cap (30 XLM)", destination: SUPPLIER, xlm: 30, invoiceRef: "INV-2026-002", expect: 9 },
];

let failures = 0;
for (const a of attempts) {
  const verdict = publicVerdict(await simulatePay(cfg, {
    destination: a.destination,
    amountStroops: BigInt(Math.round(a.xlm * 1e7)),
    invoiceRef: a.invoiceRef,
  }));
  const ok = a.expect === "allowed" ? verdict.allowed : (!verdict.allowed && verdict.code === a.expect);
  if (!ok) failures++;
  console.log(`${ok ? "PASS" : "FAIL"}  ${a.label}`);
  console.log(`      -> ${verdict.allowed ? "ALLOWED (simulation)" : `BLOCKED Error(Contract, #${verdict.code}) ${verdict.reason}`}: ${verdict.meaning}`);
}

console.log("\nSimulation only: nothing was signed or submitted, no funds moved.");
process.exit(failures ? 1 : 0);
