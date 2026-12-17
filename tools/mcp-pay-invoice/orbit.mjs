// Orbit Allowance core client — dependency-free (Node >= 18, built-ins only).
//
// Simulation-first: simulatePay() runs the real contract checks via Soroban
// RPC `simulateTransaction`. Nothing is signed or submitted in simulation
// mode. Signing/submission happens only in submitPay(), which refuses to run
// unless ORBIT_ALLOW_SUBMIT=1 and AGENT_SECRET are set in the environment.
// The secret is read from the environment at call time and never logged.
//
// Testnet prototype, not audited. Do not use with real funds.

import { createHash, createPrivateKey, createPublicKey, sign as edSign } from "node:crypto";

export const DEFAULTS = {
  rpcUrl: "https://soroban-testnet.stellar.org",
  networkPassphrase: "Test SDF Network ; September 2015",
  // Live v2 judge vault from proof.json (live_policy), deployed 17 Dec 2026
  // with a pre-approved judge invoice INV-2026-401 (max 20 XLM).
  // Override with ORBIT_VAULT.
  vault: "CBU75UFEE2CSFLVNZQSQSBPKOFJTPNAV4ELZIH4RWFCQSB4ARWNMVNNE",
  agent: "GBAVYQRG6FI6JYWDGFASXQ2ASPYNTRF2APZCU3JANHOEVWYTLUX2J5H5",
};

export const ERRORS = {
  1: ["InvalidPolicy", "policy parameters are invalid (caps/expiry/suppliers)"],
  2: ["Unauthorized", "caller is not authorized for this action"],
  3: ["Revoked", "the owner revoked this policy; the budget no longer exists"],
  4: ["AlreadyRevoked", "policy already revoked and refunded"],
  5: ["Expired", "policy expiry has passed; the owner must create a new policy"],
  6: ["WrongDestination", "destination is not an allowlisted supplier; do not retry other destinations"],
  7: ["OverPerPaymentCap", "amount exceeds the per-payment cap; escalate to the owner"],
  8: ["OverTotalCap", "amount would exceed the total cap; budget exhausted, escalate to the owner"],
  9: ["InvalidAmount", "amount must be greater than zero"],
  10: ["InsufficientBalance", "vault balance is below the amount; the owner must fund more"],
  11: ["OverWindowCap", "amount would exceed the rolling-window cap; wait for capacity to return or escalate"],
  12: ["InvoiceNotApproved", "this invoice was never approved by the owner; the agent cannot invent payments"],
  13: ["InvoiceAlreadyUsed", "this invoice was already paid; replay is rejected"],
  14: ["WrongSupplierForInvoice", "destination does not match the supplier this invoice was approved for"],
  15: ["OverInvoiceAmount", "amount exceeds the owner-approved maximum for this invoice"],
  16: ["InvoiceExpired", "the owner approval for this invoice has expired"],
  17: ["InvoiceAlreadyApproved", "this invoice id was already approved once; ids are single-use ever"],
  18: ["SupplierAlreadyAllowed", "supplier is already allowlisted"],
  19: ["SupplierNotAllowed", "supplier is not allowlisted"],
  20: ["AllowlistFull", "supplier allowlist is full (32)"],
  21: ["InvoiceCancelled", "the owner cancelled this invoice approval"],
  22: ["WindowHistoryFull", "rolling-window history is full; wait for old payments to age out"],
};

export function configFromEnv(env = process.env) {
  return {
    rpcUrl: env.ORBIT_RPC_URL || DEFAULTS.rpcUrl,
    networkPassphrase: env.ORBIT_NETWORK_PASSPHRASE || DEFAULTS.networkPassphrase,
    vault: env.ORBIT_VAULT || DEFAULTS.vault,
    agent: env.ORBIT_AGENT || DEFAULTS.agent,
  };
}

/* ---------------- StrKey (base32 + CRC16-XModem) ---------------- */

const B32 = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

export function strkeyDecode(str) {
  if (!/^[A-Z2-7]{56}$/.test(str)) throw new Error(`invalid Stellar address: ${str}`);
  let bits = 0, val = 0;
  const out = [];
  for (const ch of str) {
    val = (val << 5) | B32.indexOf(ch);
    bits += 5;
    if (bits >= 8) { out.push((val >>> (bits - 8)) & 255); bits -= 8; }
  }
  const raw = Buffer.from(out);
  const payload = raw.subarray(1, -2);
  const checksum = raw.readUInt16LE(raw.length - 2);
  if (crc16(raw.subarray(0, -2)) !== checksum) throw new Error(`bad checksum in address: ${str}`);
  return { version: raw[0], payload: Buffer.from(payload) };
}

export function strkeyEncode(version, payload) {
  const body = Buffer.concat([Buffer.from([version]), payload]);
  const tail = Buffer.alloc(2);
  tail.writeUInt16LE(crc16(body));
  const raw = Buffer.concat([body, tail]);
  let bits = 0, val = 0, s = "";
  for (const b of raw) {
    val = (val << 8) | b;
    bits += 8;
    while (bits >= 5) { s += B32[(val >>> (bits - 5)) & 31]; bits -= 5; }
  }
  if (bits > 0) s += B32[(val << (5 - bits)) & 31];
  return s;
}

function crc16(buf) {
  let crc = 0;
  for (const b of buf) {
    crc ^= b << 8;
    for (let i = 0; i < 8; i++) crc = crc & 0x8000 ? ((crc << 1) ^ 0x1021) & 0xffff : (crc << 1) & 0xffff;
  }
  return crc;
}

/* ---------------- Minimal XDR writer/reader ---------------- */

const i32 = (n) => { const b = Buffer.alloc(4); b.writeInt32BE(n); return b; };
const u32 = (n) => { const b = Buffer.alloc(4); b.writeUInt32BE(n); return b; };
const i64 = (n) => { const b = Buffer.alloc(8); b.writeBigInt64BE(BigInt(n)); return b; };
const xdrBytes = (buf) => {
  const pad = (4 - (buf.length % 4)) % 4;
  return Buffer.concat([u32(buf.length), buf, Buffer.alloc(pad)]);
};
const xdrString = (s) => xdrBytes(Buffer.from(s, "utf8"));

function scAddress(addr) {
  const { payload } = strkeyDecode(addr);
  // ScAddress: SC_ADDRESS_TYPE_ACCOUNT=0 {PublicKey: KEY_TYPE_ED25519=0, 32B}
  //            SC_ADDRESS_TYPE_CONTRACT=1 {32B hash}
  return addr[0] === "C"
    ? Buffer.concat([i32(1), payload])
    : Buffer.concat([i32(0), i32(0), payload]);
}
const scValAddress = (addr) => Buffer.concat([i32(18), scAddress(addr)]);
function scValI128(v) {
  const b = Buffer.alloc(16);
  b.writeBigInt64BE(BigInt(v) >> 64n, 0);
  b.writeBigUInt64BE(BigInt(v) & ((1n << 64n) - 1n), 8);
  return Buffer.concat([i32(10), b]);
}
const scValString = (s) => Buffer.concat([i32(14), xdrString(s)]);
const scValSymbol = (s) => Buffer.concat([i32(15), xdrString(s)]);
const scValBytes = (buf) => Buffer.concat([i32(13), xdrBytes(buf)]);
// BytesN<32> is SCV_BYTES with a fixed 32-byte payload.
const scValBytesN32 = (buf) => {
  if (buf.length !== 32) throw new Error("invoice_id must be exactly 32 bytes");
  return Buffer.concat([i32(13), xdrBytes(buf)]);
};

/**
 * Invoice id convention: SHA-256 of "<ref>|<supplier>|<max_amount_stroops>".
 * The owner computes this off-chain and approves it on-chain; the agent
 * derives the same id from the invoice it was handed. Pass an explicit
 * invoiceId (64 hex chars) when the owner used a different document hash.
 */
export function invoiceIdFor(invoiceRef, destination, maxAmountStroops) {
  return createHash("sha256")
    .update(`${invoiceRef}|${destination}|${BigInt(maxAmountStroops).toString()}`)
    .digest("hex");
}
function invoiceIdBytes({ invoiceId, invoiceRef, destination, amountStroops, maxAmountStroops }) {
  const hex = invoiceId || invoiceIdFor(invoiceRef, destination, maxAmountStroops ?? amountStroops);
  if (!/^[0-9a-fA-F]{64}$/.test(hex)) throw new Error("invoice_id must be 64 hex characters (32 bytes)");
  return { hex: hex.toLowerCase(), bytes: Buffer.from(hex, "hex") };
}

class Reader {
  constructor(buf) { this.buf = buf; this.p = 0; }
  u32() { const v = this.buf.readUInt32BE(this.p); this.p += 4; return v; }
  i32() { const v = this.buf.readInt32BE(this.p); this.p += 4; return v; }
  u64() { const v = this.buf.readBigUInt64BE(this.p); this.p += 8; return v; }
  i64() { const v = this.buf.readBigInt64BE(this.p); this.p += 8; return v; }
  bytes(n) { const out = this.buf.subarray(this.p, this.p + n); this.p += n + ((4 - (n % 4)) % 4); return Buffer.from(out); }
  str() { return this.bytes(this.u32()).toString("utf8"); }
  scAddress() {
    const t = this.i32();
    if (t === 0) { this.i32(); return strkeyEncode(0x30, this.bytes(32)); } // 'G'
    if (t === 1) return strkeyEncode(0x10, this.bytes(32)); // 'C'
    throw new Error(`unsupported ScAddress type ${t}`);
  }
  scVal() {
    const t = this.i32();
    switch (t) {
      case 0: return this.u32() !== 0;
      case 1: return null;
      case 3: return this.u32();
      case 4: return this.i32();
      case 5: case 7: case 8: return this.u64();
      case 6: return this.i64();
      case 9: return (this.u64() << 64n) | this.u64();
      case 10: { const hi = this.i64(); return (hi << 64n) | this.u64(); }
      case 13: return this.bytes(this.u32());
      case 14: case 15: return this.str();
      case 16: {
        if (!this.u32()) return null;
        const n = this.u32(), v = [];
        for (let i = 0; i < n; i++) v.push(this.scVal());
        return v;
      }
      case 17: {
        if (!this.u32()) return null;
        const n = this.u32(), o = {};
        for (let i = 0; i < n; i++) { const k = this.scVal(); o[String(k)] = this.scVal(); }
        return o;
      }
      case 18: return this.scAddress();
      default: throw new Error(`unsupported ScVal type ${t}`);
    }
  }
}

/* ---------------- RPC ---------------- */

async function rpc(cfg, method, params) {
  const res = await fetch(cfg.rpcUrl, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ jsonrpc: "2.0", id: 1, method, params }),
  });
  const j = await res.json();
  if (j.error) throw new Error(`RPC ${method} error: ${JSON.stringify(j.error).slice(0, 300)}`);
  return j.result;
}

function invokeEnvelope(cfg, source, fnName, args) {
  // TransactionV1Envelope with one InvokeHostFunction op, seq 0, fee 100.
  // Valid for simulation only; submitPay rebuilds with real seq/fee/auth.
  const tx = Buffer.concat([
    i32(0), strkeyDecode(source).payload, // sourceAccount (muxed ed25519)
    u32(100), i64(0),                      // fee, seqNum
    i32(0), i32(0),                        // preconditions none, memo none
    u32(1),                                // operations length
    i32(0), i32(24),                       // op source absent, INVOKE_HOST_FUNCTION
    i32(0), scAddress(cfg.vault), xdrString(fnName), u32(args.length), ...args,
    u32(0),                                // auth entries (simulation fills them)
    i32(0),                                // tx ext: none
  ]);
  return Buffer.concat([i32(2), tx, u32(0)]).toString("base64"); // envelope type TX, no signatures
}

export async function getPolicy(cfg = configFromEnv()) {
  const sim = await rpc(cfg, "simulateTransaction", {
    transaction: invokeEnvelope(cfg, cfg.agent, "get_policy", []),
  });
  if (sim.error) throw new Error(`get_policy simulation failed: ${sim.error}`);
  const raw = new Reader(Buffer.from(sim.results[0].xdr, "base64")).scVal();
  const plain = {};
  for (const [k, v] of Object.entries(raw)) plain[k] = typeof v === "bigint" ? v.toString() : v;
  return { vault: cfg.vault, latestLedger: sim.latestLedger, policy: plain };
}

/**
 * Simulate an agent payment against the vault. Signs and submits nothing.
 * Returns a verdict object; policy blocks are verdicts, not exceptions.
 */
export async function simulatePay(cfg, { destination, amountStroops, invoiceRef, invoiceId, maxAmountStroops }) {
  const amount = BigInt(amountStroops);
  const inv = invoiceIdBytes({ invoiceId, invoiceRef, destination, amountStroops: amount, maxAmountStroops });
  const sim = await rpc(cfg, "simulateTransaction", {
    transaction: invokeEnvelope(cfg, cfg.agent, "pay", [
      scValBytesN32(inv.bytes), scValAddress(destination), scValI128(amount),
    ]),
  });
  const base = {
    vault: cfg.vault, destination, amountStroops: amount.toString(),
    amountXlm: Number(amount) / 1e7, invoiceRef, invoiceId: inv.hex, mode: "simulation-only",
    latestLedger: sim.latestLedger,
  };
  if (sim.error) {
    const m = /Error\(Contract, #(\d+)\)/.exec(sim.error);
    const code = m ? Number(m[1]) : null;
    const [name, meaning] = ERRORS[code] || ["UnknownError", "unrecognized contract error"];
    return {
      ...base, allowed: false, code, reason: name, meaning,
      guidance: "Policy refusal is final: do not retry with a tweaked destination/amount; escalate to the owner.",
      rawError: sim.error,
    };
  }
  return {
    ...base, allowed: true, code: null, reason: "Allowed",
    meaning: "contract accepted this payment in simulation; nothing was signed or submitted",
    authEntries: (sim.results?.[0]?.auth || []).length,
    minResourceFee: sim.minResourceFee,
    _sim: sim, // internal: reused by submitPay
  };
}

/* ---------------- Optional signing/submission (opt-in) ---------------- */

function keypairFromSecret(secret) {
  const { version, payload } = strkeyDecode(secret.trim());
  if (version !== 0x90) throw new Error("AGENT_SECRET is not a Stellar secret key (S...)");
  // Ed25519 seed -> PKCS8 DER.
  const der = Buffer.concat([Buffer.from("302e020100300506032b657004220420", "hex"), payload]);
  const privateKey = createPrivateKey({ key: der, format: "der", type: "pkcs8" });
  const jwk = createPublicKey(privateKey).export({ format: "jwk" });
  const publicRaw = Buffer.from(jwk.x, "base64url");
  return { privateKey, publicRaw, publicKey: strkeyEncode(0x30, publicRaw) };
}

async function accountSeq(cfg, account) {
  // LedgerKey ACCOUNT = union 0 { accountID: PublicKey union 0 + 32B }
  const key = Buffer.concat([i32(0), i32(0), strkeyDecode(account).payload]).toString("base64");
  const res = await rpc(cfg, "getLedgerEntries", { keys: [key] });
  if (!res.entries?.length) throw new Error(`agent account not found on this network: ${account}`);
  const r = new Reader(Buffer.from(res.entries[0].xdr, "base64"));
  // entries[].xdr is LedgerEntryData only (lastModifiedLedgerSeq is a
  // separate JSON field) — verified against live RPC 17 Dec 2026.
  r.i32();            // LedgerEntryData discriminant (ACCOUNT=0)
  r.i32(); r.bytes(32); // accountID
  r.i64();            // balance
  return r.i64();     // seqNum
}

function signAuthEntry(cfg, entryB64, kp, expirationLedger) {
  const buf = Buffer.from(entryB64, "base64");
  const r = new Reader(buf);
  const credType = r.i32();
  if (credType === 0) return buf; // source-account credentials: tx signature covers it
  if (credType !== 1) throw new Error(`unsupported Soroban credentials type ${credType}`);
  const addrStart = r.p;
  r.scAddress();
  const addrBytes = buf.subarray(addrStart, r.p);
  const nonce = r.i64();
  r.u32(); // old signatureExpirationLedger
  const sigStart = r.p;
  r.scVal(); // old signature (void in simulation output)
  const invocation = buf.subarray(r.p);

  // HashIDPreimage: ENVELOPE_TYPE_SOROBAN_AUTHORIZATION = 9
  const networkId = createHash("sha256").update(cfg.networkPassphrase).digest();
  const preimage = Buffer.concat([
    i32(9), networkId, i64(nonce), u32(expirationLedger), invocation,
  ]);
  const payload = createHash("sha256").update(preimage).digest();
  const signature = edSign(null, payload, kp.privateKey);

  // Signature ScVal: Vec<Map>{ "public_key": Bytes, "signature": Bytes }
  const sigScVal = Buffer.concat([
    i32(16), u32(1), u32(1),
    i32(17), u32(1), u32(2),
    scValSymbol("public_key"), scValBytes(kp.publicRaw),
    scValSymbol("signature"), scValBytes(signature),
  ]);
  return Buffer.concat([
    i32(1), addrBytes, i64(nonce), u32(expirationLedger), sigScVal, invocation,
  ]);
}

/**
 * Sign + submit a payment that already passed simulation.
 * Hard-gated: requires ORBIT_ALLOW_SUBMIT=1 and AGENT_SECRET in env, and the
 * secret must belong to the configured agent account. Never logs the secret.
 * NOTE: implemented dependency-free; not exercised against the live demo
 * vault (that would spend its funds). Test on your own throwaway vault first.
 */
export async function submitPay(cfg, verdict, { destination, amountStroops, invoiceRef, invoiceId, maxAmountStroops }, env = process.env) {
  if (env.ORBIT_ALLOW_SUBMIT !== "1") {
    throw new Error("submission disabled: set ORBIT_ALLOW_SUBMIT=1 to opt in (default is simulation-only)");
  }
  if (!env.AGENT_SECRET) throw new Error("submission requires AGENT_SECRET in the environment");
  if (!verdict.allowed || !verdict._sim) throw new Error("refusing to submit: simulation did not pass");
  const kp = keypairFromSecret(env.AGENT_SECRET);
  if (kp.publicKey !== cfg.agent) {
    throw new Error(`AGENT_SECRET belongs to ${kp.publicKey}, not the configured agent ${cfg.agent}`);
  }
  const sim = verdict._sim;
  const seq = (await accountSeq(cfg, cfg.agent)) + 1n;
  const fee = 100 + Number(sim.minResourceFee || 0);
  const expiration = sim.latestLedger + 100;
  const auth = (sim.results[0].auth || []).map((e) => signAuthEntry(cfg, e, kp, expiration));

  const tx = Buffer.concat([
    i32(0), kp.publicRaw,
    u32(fee), i64(seq),
    i32(0), i32(0),
    u32(1),
    i32(0), i32(24),
    i32(0), scAddress(cfg.vault), xdrString("pay"), u32(3),
    scValBytesN32(invoiceIdBytes({ invoiceId, invoiceRef, destination, amountStroops, maxAmountStroops }).bytes),
    scValAddress(destination), scValI128(BigInt(amountStroops)),
    u32(auth.length), ...auth,
    i32(1), Buffer.from(sim.transactionData, "base64"), // SorobanTransactionData
  ]);
  const networkId = createHash("sha256").update(cfg.networkPassphrase).digest();
  const txHashPayload = createHash("sha256")
    .update(Buffer.concat([networkId, i32(2), tx])).digest();
  const sig = edSign(null, txHashPayload, kp.privateKey);
  const envelope = Buffer.concat([
    i32(2), tx, u32(1), kp.publicRaw.subarray(-4), xdrBytes(sig),
  ]).toString("base64");

  const sent = await rpc(cfg, "sendTransaction", { transaction: envelope });
  if (sent.status === "ERROR") throw new Error(`sendTransaction failed: ${JSON.stringify(sent).slice(0, 300)}`);
  for (let i = 0; i < 15; i++) {
    await new Promise((res) => setTimeout(res, 2000));
    const got = await rpc(cfg, "getTransaction", { hash: sent.hash });
    if (got.status === "SUCCESS") return { submitted: true, txHash: sent.hash, status: got.status };
    if (got.status === "FAILED") throw new Error(`transaction failed on-chain: ${sent.hash}`);
  }
  return { submitted: true, txHash: sent.hash, status: "PENDING (poll getTransaction)" };
}

/** Public verdict (strips internal simulation payload). */
export function publicVerdict(v) {
  const { _sim, ...rest } = v;
  return rest;
}
