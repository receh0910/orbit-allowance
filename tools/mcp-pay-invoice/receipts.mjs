// Orbit Allowance receipt / audit export — dependency-free (Node >= 18).
//
// Turns payment records into the two artifacts a small-business owner
// actually files: a CSV for the spreadsheet/accountant and a JSON summary
// whose totals reconcile against the records. Blocked attempts are kept
// as first-class rows with status "blocked-simulation" and an empty
// tx_hash — a simulation-rejected payment has no on-chain transaction,
// and the export must never invent one.
//
// Record shape (all amounts integer stroops as decimal strings):
//   { invoiceRef, supplier, amountStroops, asset, status,
//     txHash?, ledger?, timestamp?, note? }
// status: "paid" | "blocked-simulation" | "refunded" | "approved" | "cancelled"
//
// Testnet prototype, not audited. Do not use with real funds.

const COLUMNS = [
  "invoice_ref", "supplier", "amount_stroops", "amount", "asset",
  "status", "tx_hash", "ledger", "timestamp", "note",
];

function csvCell(value) {
  const s = value == null ? "" : String(value);
  return /[",\n\r]/.test(s) ? `"${s.replaceAll('"', '""')}"` : s;
}

/** Exact decimal string for stroops (1 unit = 10^7 stroops), no float. */
export function stroopsToDecimal(stroops) {
  const v = BigInt(stroops);
  const sign = v < 0n ? "-" : "";
  const abs = v < 0n ? -v : v;
  const whole = abs / 10_000_000n;
  const frac = (abs % 10_000_000n).toString().padStart(7, "0").replace(/0+$/, "");
  return frac ? `${sign}${whole}.${frac}` : `${sign}${whole}`;
}

function normalize(r) {
  if (!r || typeof r !== "object") throw new Error("receipt record must be an object");
  if (!r.invoiceRef) throw new Error("receipt record missing invoiceRef");
  if (!r.supplier) throw new Error(`receipt ${r.invoiceRef} missing supplier`);
  const amount = BigInt(r.amountStroops ?? (() => { throw new Error(`receipt ${r.invoiceRef} missing amountStroops`); })());
  const status = r.status || "paid";
  if (status === "blocked-simulation" && r.txHash) {
    throw new Error(`receipt ${r.invoiceRef}: blocked-simulation rows must not carry a txHash`);
  }
  if (status === "paid" && !r.txHash) {
    throw new Error(`receipt ${r.invoiceRef}: paid rows must carry the on-chain txHash`);
  }
  return {
    invoice_ref: String(r.invoiceRef),
    supplier: String(r.supplier),
    amount_stroops: amount.toString(),
    amount: stroopsToDecimal(amount),
    asset: String(r.asset || "XLM"),
    status,
    tx_hash: r.txHash ? String(r.txHash) : "",
    ledger: r.ledger ?? "",
    timestamp: r.timestamp ? String(r.timestamp) : "",
    note: r.note ? String(r.note) : "",
  };
}

/** CSV text (header + one row per record, input order preserved). */
export function receiptsToCsv(records) {
  const rows = records.map(normalize);
  return [COLUMNS.join(","), ...rows.map((r) => COLUMNS.map((c) => csvCell(r[c])).join(","))].join("\n") + "\n";
}

/**
 * JSON summary with reconciling totals: per asset+status sums in stroops
 * (decimal strings, exact) plus counts. Only "paid" rows count toward
 * paidTotalStroops; blocked rows are reported, never summed as spend.
 */
export function receiptsSummary(records, meta = {}) {
  const rows = records.map(normalize);
  const byAssetStatus = {};
  for (const r of rows) {
    const key = `${r.asset}:${r.status}`;
    const bucket = byAssetStatus[key] ||= { count: 0, totalStroops: 0n };
    bucket.count += 1;
    bucket.totalStroops += BigInt(r.amount_stroops);
  }
  const totals = {};
  for (const [key, b] of Object.entries(byAssetStatus)) {
    totals[key] = { count: b.count, totalStroops: b.totalStroops.toString(), total: stroopsToDecimal(b.totalStroops) };
  }
  return {
    generatedBy: "orbit-allowance receipt export",
    ...meta,
    recordCount: rows.length,
    totals,
    records: rows,
  };
}
