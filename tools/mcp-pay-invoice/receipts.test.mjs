import { test } from "node:test";
import assert from "node:assert/strict";
import { receiptsToCsv, receiptsSummary, stroopsToDecimal } from "./receipts.mjs";

const paid = {
  invoiceRef: "INV-2026-101", supplier: "GC36SY3SF6V2YDWRVTMKGQ37UJ6QVF6ASLK4HB6XTUHCHL7POKFKKB7Z",
  amountStroops: "200000000", asset: "XLM", status: "paid",
  txHash: "066190ccd0045a7b814bdef9d5705d229ef0029b85f1bdf664835c37e95728cb",
  ledger: 6275421, timestamp: "2026-12-16T05:59:19Z", note: 'kopi, "gula" & susu',
};
const blocked = {
  invoiceRef: "INV-2026-101", supplier: paid.supplier,
  amountStroops: "200000000", asset: "XLM", status: "blocked-simulation",
  note: "replay: Error(Contract, #13) InvoiceAlreadyUsed",
};

test("stroopsToDecimal is exact, no float", () => {
  assert.equal(stroopsToDecimal("200000000"), "20");
  assert.equal(stroopsToDecimal("1"), "0.0000001");
  assert.equal(stroopsToDecimal("12345678"), "1.2345678");
  assert.equal(stroopsToDecimal("-15000000"), "-1.5");
  assert.equal(stroopsToDecimal("0"), "0");
});

test("CSV quotes commas/quotes and leaves blocked tx_hash empty", () => {
  const csv = receiptsToCsv([paid, blocked]);
  const lines = csv.trimEnd().split("\n");
  assert.equal(lines.length, 3);
  assert.match(lines[0], /^invoice_ref,supplier,amount_stroops,amount,asset,status,tx_hash,ledger,timestamp,note$/);
  assert.ok(lines[1].includes('"kopi, ""gula"" & susu"'));
  assert.ok(lines[2].includes(",blocked-simulation,,"));
});

test("summary totals reconcile; blocked never counts as spend", () => {
  const s = receiptsSummary([paid, blocked], { vault: "CCZPD6QBHSZBOXZEZU7NKHK2PEFMPOINVIN62YV2SAWAIZYF7HDBGCRI" });
  assert.equal(s.recordCount, 2);
  assert.deepEqual(s.totals["XLM:paid"], { count: 1, totalStroops: "200000000", total: "20" });
  assert.deepEqual(s.totals["XLM:blocked-simulation"], { count: 1, totalStroops: "200000000", total: "20" });
});

test("honesty guards: paid needs txHash, blocked must not have one", () => {
  assert.throws(() => receiptsToCsv([{ ...paid, txHash: "" }]), /paid rows must carry/);
  assert.throws(() => receiptsToCsv([{ ...blocked, txHash: "abc" }]), /must not carry a txHash/);
  assert.throws(() => receiptsToCsv([{ supplier: "G", amountStroops: "1" }]), /missing invoiceRef/);
});
