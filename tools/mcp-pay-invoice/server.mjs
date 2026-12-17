#!/usr/bin/env node
// Orbit Allowance MCP server — manual JSON-RPC 2.0 over stdio, zero deps.
//
// Why manual: the official @modelcontextprotocol/sdk is free, but this tool
// must run anywhere Node >= 18 runs with no install step (judge machines,
// agent sandboxes). The MCP stdio transport is newline-delimited JSON-RPC;
// the subset implemented here (initialize, ping, tools/list, tools/call) is
// the whole surface this server needs.
//
// Tools:
//   pay_invoice  Simulate (default) or, only if the operator opted in with
//                ORBIT_ALLOW_SUBMIT=1 + AGENT_SECRET, sign+submit an agent
//                payment from the Orbit vault. Policy blocks return a
//                structured refusal verdict, not a transport error.
//   get_policy   Read the live vault policy (caps, spent, remaining, expiry).
//
// Config via env: ORBIT_VAULT, ORBIT_AGENT, ORBIT_RPC_URL,
// ORBIT_NETWORK_PASSPHRASE. Defaults point at the live testnet demo vault.
// Testnet prototype, not audited. Do not use with real funds.

import { createInterface } from "node:readline";
import { configFromEnv, getPolicy, simulatePay, submitPay, publicVerdict } from "./orbit.mjs";

const cfg = configFromEnv();
const submitEnabled = process.env.ORBIT_ALLOW_SUBMIT === "1" && !!process.env.AGENT_SECRET;

const TOOLS = [
  {
    name: "pay_invoice",
    description:
      "Pay an owner-approved supplier invoice from the Orbit Allowance v2 vault. The invoice " +
      "must already be approved on-chain (bound to supplier + max amount + expiry, single-use); " +
      "the agent cannot invent, redirect, inflate, or replay a payment. Runs a real Soroban " +
      "contract simulation first. Default mode is simulation-only: nothing is signed or " +
      "submitted and no funds move. A policy block returns {allowed:false, code, reason} — " +
      "treat it as a final refusal and escalate to the owner; do not retry with tweaked " +
      "destination/amount. Actual submission additionally requires submit=true AND the " +
      "operator to have set ORBIT_ALLOW_SUBMIT=1 + AGENT_SECRET in the server environment.",
    inputSchema: {
      type: "object",
      properties: {
        destination: { type: "string", description: "Supplier Stellar address (G... or C...)" },
        amount_xlm: { type: "number", description: "Amount in XLM (e.g. 20). Use amount_stroops for exact integers." },
        amount_stroops: { type: "string", description: "Amount in stroops as a decimal string (1 XLM = 10000000). Overrides amount_xlm." },
        invoice_ref: { type: "string", description: "Owner-approved invoice reference, e.g. INV-2026-401. The invoice_id is derived as SHA-256('<ref>|<destination>|<max_amount_stroops>') unless invoice_id is given." },
        invoice_id: { type: "string", description: "Explicit 32-byte invoice id (64 hex chars) if the owner approved a document hash instead of the derived id." },
        max_amount_stroops: { type: "string", description: "Owner-approved maximum for this invoice in stroops, when it differs from the amount being paid (used to derive invoice_id)." },
        submit: { type: "boolean", description: "Request real signing+submission after a passing simulation. Ignored/refused unless the operator opted in via env." },
      },
      required: ["destination", "invoice_ref"],
    },
  },
  {
    name: "get_policy",
    description:
      "Read the live Orbit v2 vault policy: owner, agent, supplier allowlist, per-payment, " +
      "total and rolling-window caps, window spent, spent, remaining cap, vault balance, expiry, revoked flag. " +
      "Check remaining_cap and vault_balance before planning payments.",
    inputSchema: { type: "object", properties: {} },
  },
];

async function callTool(name, args = {}) {
  if (name === "get_policy") return getPolicy(cfg);
  if (name !== "pay_invoice") throw new Error(`unknown tool: ${name}`);
  const { destination, invoice_ref, submit } = args;
  if (!/^[GC][A-Z2-7]{55}$/.test(destination || "")) {
    throw new Error("destination must be a 56-character Stellar address (G... or C...)");
  }
  if (!invoice_ref) throw new Error("invoice_ref is required");
  const amountStroops = args.amount_stroops != null
    ? BigInt(args.amount_stroops)
    : BigInt(Math.round(Number(args.amount_xlm) * 1e7));
  if (!(amountStroops > 0n)) throw new Error("amount must be greater than zero (amount_xlm or amount_stroops)");

  const payArgs = { destination, amountStroops, invoiceRef: invoice_ref, invoiceId: args.invoice_id, maxAmountStroops: args.max_amount_stroops };
  const verdict = await simulatePay(cfg, payArgs);
  const out = publicVerdict(verdict);
  out.submitEnabled = submitEnabled;
  if (submit === true) {
    if (!verdict.allowed) {
      out.submitted = false;
      out.submitNote = "not submitted: simulation was blocked by policy";
    } else if (!submitEnabled) {
      out.submitted = false;
      out.submitNote =
        "not submitted: server is simulation-only. The operator must set " +
        "ORBIT_ALLOW_SUBMIT=1 and AGENT_SECRET to enable signing/submission.";
    } else {
      const res = await submitPay(cfg, verdict, payArgs);
      Object.assign(out, res, { mode: "submitted" });
    }
  }
  return out;
}

function reply(id, result) {
  process.stdout.write(JSON.stringify({ jsonrpc: "2.0", id, result }) + "\n");
}
function replyError(id, code, message) {
  process.stdout.write(JSON.stringify({ jsonrpc: "2.0", id, error: { code, message } }) + "\n");
}

const rl = createInterface({ input: process.stdin });
let queue = Promise.resolve(); // serialize handling so replies stay in order
rl.on("line", (line) => { queue = queue.then(() => handle(line)); });
async function handle(line) {
  if (!line.trim()) return;
  let msg;
  try { msg = JSON.parse(line); } catch { return; }
  const { id, method, params } = msg;
  try {
    switch (method) {
      case "initialize":
        reply(id, {
          protocolVersion: params?.protocolVersion || "2024-11-05",
          capabilities: { tools: {} },
          serverInfo: { name: "orbit-allowance-pay-invoice", version: "0.2.0" },
        });
        break;
      case "notifications/initialized":
      case "notifications/cancelled":
        break; // notifications: no reply
      case "ping":
        reply(id, {});
        break;
      case "tools/list":
        reply(id, { tools: TOOLS });
        break;
      case "tools/call": {
        try {
          const result = await callTool(params?.name, params?.arguments || {});
          reply(id, {
            content: [{ type: "text", text: JSON.stringify(result, null, 2) }],
            structuredContent: result,
            isError: false,
          });
        } catch (e) {
          reply(id, {
            content: [{ type: "text", text: `Error: ${e.message}` }],
            isError: true,
          });
        }
        break;
      }
      default:
        if (id !== undefined) replyError(id, -32601, `method not found: ${method}`);
    }
  } catch (e) {
    if (id !== undefined) replyError(id, -32603, e.message);
  }
}
