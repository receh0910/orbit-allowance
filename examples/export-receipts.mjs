#!/usr/bin/env node
// Export Orbit Allowance receipts (CSV + JSON summary) from a records file.
//
// Usage:
//   node examples/export-receipts.mjs records.json [out-prefix]
//
// records.json: an array of { invoiceRef, supplier, amountStroops, asset,
// status, txHash?, ledger?, timestamp?, note? } — or an object
// { vault?, network?, records: [...] }. Writes <out-prefix>.csv and
// <out-prefix>.json (default prefix: receipts). Zero dependencies.
//
// Testnet prototype, not audited. Do not use with real funds.

import { readFileSync, writeFileSync } from "node:fs";
import { receiptsToCsv, receiptsSummary } from "../tools/mcp-pay-invoice/receipts.mjs";

const [input, prefix = "receipts"] = process.argv.slice(2);
if (!input) {
  console.error("usage: node examples/export-receipts.mjs records.json [out-prefix]");
  process.exit(2);
}
const data = JSON.parse(readFileSync(input, "utf8"));
const records = Array.isArray(data) ? data : data.records;
if (!Array.isArray(records)) throw new Error("input must be a records array or { records: [...] }");
const meta = Array.isArray(data) ? {} : { vault: data.vault, network: data.network };

writeFileSync(`${prefix}.csv`, receiptsToCsv(records));
writeFileSync(`${prefix}.json`, JSON.stringify(receiptsSummary(records, meta), null, 2) + "\n");
console.log(`wrote ${prefix}.csv and ${prefix}.json (${records.length} records)`);
