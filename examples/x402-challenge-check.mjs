#!/usr/bin/env node
// x402 challenge check — read-only proof of concept, pays NOTHING.
//
// Fetches Stellar's official x402 demo endpoint, decodes the HTTP 402
// `payment-required` challenge, and maps it onto Orbit Allowance policy
// questions an owner would ask before an agent may pay:
//   - Is the payTo address the allowlisted destination?
//   - Is the amount inside the per-payment cap?
//   - Is the asset the one the vault holds?
// The demo charges 0.01 testnet USDC to a fixed payTo, so against the demo
// v2 judge vault policy (supplier allowlist, native XLM, invoice-bound) the
// honest verdict is BLOCKED on
// destination and asset. That mismatch is the point: see X402-NOTES.md for
// why a vault `pay()` cannot directly settle an x402 `exact` challenge today
// and what integration shape would work.
//
// Run: node examples/x402-challenge-check.mjs [url]

const URL_ = process.argv[2] || "https://stellar.org/x402-demo/api/protected/testnet";
// Live v2 judge vault policy (proof.json live_policy): approved supplier,
// 25 XLM/payment, 40 XLM/rolling-24h,
// native XLM SAC.
const POLICY = {
  destination: "GC36SY3SF6V2YDWRVTMKGQ37UJ6QVF6ASLK4HB6XTUHCHL7POKFKKB7Z",
  perPaymentCapStroops: 250_000_000n,
  asset: "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC", // native XLM SAC
};

const res = await fetch(URL_);
console.log(`GET ${URL_} -> HTTP ${res.status}`);
if (res.status !== 402) {
  console.log("No payment challenge returned; nothing to check.");
  process.exit(0);
}
const header = res.headers.get("payment-required");
if (!header) {
  console.log("402 without a payment-required header; cannot decode terms.");
  process.exit(1);
}
const challenge = JSON.parse(Buffer.from(header, "base64").toString("utf8"));
console.log("Decoded challenge:", JSON.stringify(challenge, null, 2));

for (const accept of challenge.accepts || []) {
  const amount = BigInt(accept.amount);
  const checks = [
    ["scheme is exact", accept.scheme === "exact", accept.scheme],
    ["network is stellar:testnet", accept.network === "stellar:testnet", accept.network],
    ["payTo is allowlisted destination", accept.payTo === POLICY.destination, accept.payTo],
    ["asset matches vault asset", accept.asset === POLICY.asset, accept.asset],
    ["amount within per-payment cap", amount <= POLICY.perPaymentCapStroops, `${amount} stroops`],
  ];
  console.log("\nOrbit policy mapping:");
  for (const [label, ok, detail] of checks) {
    console.log(`  ${ok ? "PASS" : "BLOCK"}  ${label} (${detail})`);
  }
  const allowed = checks.every(([, ok]) => ok);
  console.log(allowed
    ? "\nVerdict: challenge fits the vault policy (still not paid — read-only PoC)."
    : "\nVerdict: BLOCKED by vault policy — an Orbit-governed agent must not pay this challenge as-is.");
}
console.log("\nNo payment was made; this script only reads the 402 challenge.");
