# Orbit Allowance v2 — FINAL USDC SAC proof (17 Dec 2026)

> No testnet reset occurred on 16 Dec 2026 (verified on Horizon 17 Dec;
> see `V2-PROOF.md`). This final USDC run was still re-deployed fresh on
> 17 Dec for judge-operable proof; the 14 Dec rehearsal below remains
> valid supporting evidence.

- Vault v2 contract: `CA76JOG2MXYR3TDYHYQXH4GTPKWA4HSC7RI2XSRWXIMFH24UE36ZGC45`
  — https://lab.stellar.org/r/testnet/contract/CA76JOG2MXYR3TDYHYQXH4GTPKWA4HSC7RI2XSRWXIMFH24UE36ZGC45
- Token: Circle testnet USDC SAC
  `CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA`
  (asset `USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5`)
- Policy (constructor): two allowlisted suppliers, 20 USDC per payment,
  40 USDC total, **30 USDC per rolling 24h window**, expires 31 Mar 2027,
  funded 40 USDC (from the owner's existing testnet USDC balance).

| Step | Tx / result |
|---|---|
| Deploy with constructor policy (USDC SAC) | [`7f6352cb…`](https://stellar.expert/explorer/testnet/tx/7f6352cb643331f4ac8c8bd851e9dfdeb6c9439f2273bf14070599a8c6e13459) |
| Fund 40 USDC | [`476e5037…`](https://stellar.expert/explorer/testnet/tx/476e503738277decae3115a05a86c74a9862e67706dd087f3be1caab1c927d48) |
| Owner approves INV-2026-501 (max 15 USDC) | [`d9abadc0…`](https://stellar.expert/explorer/testnet/tx/d9abadc07ea15a1dac4864e1c03707bfd8f0398d991795f50b9b5f78dd8c81d6) |
| Agent pays INV-2026-501, 15 USDC | [`24afd84f…`](https://stellar.expert/explorer/testnet/tx/24afd84f870e970e434ce839d5eabc22283ba882c8afbafadd5d81ed01cfdd2b) |
| Agent replays INV-2026-501 | simulation-rejected `Error(Contract, #13)` InvoiceAlreadyUsed |
| Agent pays unapproved invoice | simulation-rejected `Error(Contract, #12)` InvoiceNotApproved |
| Owner approves INV-2026-502 (max 20 USDC) | [`e897fc4f…`](https://stellar.expert/explorer/testnet/tx/e897fc4f7c83a32e29b09fa58d83206397d3fe4ace2459cbc301fb87f0704daa) |
| Agent pays INV-2026-502 to wrong supplier | simulation-rejected `Error(Contract, #14)` WrongSupplierForInvoice |
| Agent pays 20 USDC (15 already in 24h window, cap 30) | simulation-rejected `Error(Contract, #11)` OverWindowCap |
| Owner revoke + refund (25 USDC) | [`c597214e…`](https://stellar.expert/explorer/testnet/tx/c597214e911cd2782a0159798cee4c893542fd8e754213089cbcda7833071aaa) — vault 0 after |
| Agent pays after revoke | simulation-rejected `Error(Contract, #3)` Revoked |

Per-invoice audit export: `docs/receipts.csv` / `docs/receipts.json`.

---

# Supporting evidence: 14 Dec 2026 USDC rehearsal proof (still valid — no reset occurred)

> Supporting rehearsal from 14 Dec 2026; the final proof above
> supersedes it for submission.

- Vault v2 contract: `CCWXR5KNMQQLA2MR5KPFY6UHUHNUPXOBLWLCLSLHOVFQ5HYMG4FCNBYJ`
  — https://lab.stellar.org/r/testnet/contract/CCWXR5KNMQQLA2MR5KPFY6UHUHNUPXOBLWLCLSLHOVFQ5HYMG4FCNBYJ
- Token: Circle testnet USDC SAC
  `CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA`
  (asset `USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5`;
  issuer per Circle docs,
  https://developers.circle.com/stablecoins/quickstarts/transfer-usdc-stellar;
  SAC id computed with `stellar contract id asset` and matches the
  asset in Stellar's official x402 demo challenge)
- Policy (constructor, no initialize): two allowlisted suppliers,
  25 USDC per payment, 60 USDC total, **40 USDC per rolling 24h
  window**, expires 31 Jan 2027, funded 60 USDC
- Invoice ids are SHA-256 of `"<ref>|<supplier>|<max_amount_stroops>"`
  (1 USDC = 10,000,000 stroops, same 7-decimal convention as XLM)

## Getting testnet USDC (what actually happened)

Circle's faucet (https://faucet.circle.com/, 20 USDC / 2h, Stellar
testnet supported) is a web form behind reCAPTCHA with no API, so it
cannot be scripted. Instead, free and fully scriptable: owner and
supplier added USDC trustlines, then the owner swapped 30 testnet XLM
(Friendbot funds) for USDC on the testnet DEX via
`path-payment-strict-send` (min 60 USDC; received 71.1586969 USDC at
the testnet book price). Post-reset, either path works; the DEX path
needs no captcha and no human.

| Step | Tx / result |
|---|---|
| Owner adds USDC trustline | [`65ddd420…`](https://stellar.expert/explorer/testnet/tx/65ddd4203c9f70b4cfd2a85eae2bc0f5242ea4343d3946210bff1a315d171702) |
| Supplier adds USDC trustline | [`9d6d5d0c…`](https://stellar.expert/explorer/testnet/tx/9d6d5d0c0904f6aa375e4780156c9da62a7ea10acd340a8960bffdb462f0b0e6) |
| Owner swaps 30 XLM → 71.1586969 USDC (testnet DEX) | [`cc78d244…`](https://stellar.expert/explorer/testnet/tx/cc78d244d92aede78fff2abf4929bd1e0ac416199c4e6f571844fe7aa805d30a) |
| Deploy v2 with constructor policy (USDC SAC token) | [`b7115f7b…`](https://stellar.expert/explorer/testnet/tx/b7115f7bb1d0236ab9f715877db8e1ec62845779dd0ded08c70459c5cb5c559d) |
| Fund 60 USDC | [`c2991c0f…`](https://stellar.expert/explorer/testnet/tx/c2991c0fc161fd04cbc974908f11be7f516d36c11d2d53b4232d4c6ee8479690) |
| Owner approves INV-2026-201 (max 20 USDC) | [`b1e5163b…`](https://stellar.expert/explorer/testnet/tx/b1e5163bdb4492a6f8888df3161f299a4f19352a0b8d896413c858e9d55c0e8f) |
| Agent pays INV-2026-201, 20 USDC | [`df8b929b…`](https://stellar.expert/explorer/testnet/tx/df8b929bbc5c0c97fb0d76c9c8ef8ef67c6ef47a9c29c39a4510a7a248d7d504) — supplier USDC balance 0 → 20.0000000 |
| Agent replays INV-2026-201 | simulation-rejected `Error(Contract, #13)` InvoiceAlreadyUsed |
| Owner approves INV-2026-202 (max 25 USDC) | [`12f4b04f…`](https://stellar.expert/explorer/testnet/tx/12f4b04fc86e756a8136f9bd552b60554e9bc58fe78b6524fa046ff6745766ee) |
| Agent pays 25 USDC (20 already in 24h window, cap 40) | simulation-rejected `Error(Contract, #11)` OverWindowCap |
| Owner revoke + refund | [`2d4f736e…`](https://stellar.expert/explorer/testnet/tx/2d4f736e8385a94cda14609996f3e0a52db55e8ac2689f9e7b56368dfa720b54) — returned 400000000 stroops (40 USDC); vault 0 after |

Blocked attempts are simulation-rejected by the real contract against
live testnet state; the CLI refuses to submit failing transactions, so
no tx hash exists for them (same honest labeling as the XLM proofs).

Final `get_policy` after revoke: token = USDC SAC above,
spent_total 200000000 stroops (20 USDC), window_spent 200000000,
remaining_cap 400000000, vault_balance 0, revoked true.
Balances after: owner 51.1586969 USDC (71.1586969 − 60 funded + 40
refunded), supplier 20.0000000 USDC. Arithmetic closes exactly.

## Exact repeat steps after the 16 Dec reset

```bash
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
CFG="$HOME/.config/orbit-allowance"   # throwaway identities, outside repo
PASS="Test SDF Network ; September 2015"
ISSUER=GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5
USDC_SAC=$(stellar contract id asset --asset "USDC:$ISSUER" --network testnet)
# 1. Re-fund identities via Friendbot (accounts reset too), then:
# 2. Trustlines for owner + supplier:
stellar --config-dir "$CFG" tx new change-trust --source-account orbit-owner \
  --line "USDC:$ISSUER" --rpc-url http://127.0.0.1:18080 --network-passphrase "$PASS"
stellar --config-dir "$CFG" tx new change-trust --source-account orbit-supplier \
  --line "USDC:$ISSUER" --rpc-url http://127.0.0.1:18080 --network-passphrase "$PASS"
# 3. Swap testnet XLM -> USDC on the testnet DEX (check the book first;
#    set --dest-min from the live path quote, do not reuse 60 blindly):
stellar --config-dir "$CFG" tx new path-payment-strict-send \
  --source-account orbit-owner --send-asset native --send-amount 300000000 \
  --destination "$(stellar --config-dir "$CFG" keys address orbit-owner)" \
  --dest-asset "USDC:$ISSUER" --dest-min 600000000 \
  --rpc-url http://127.0.0.1:18080 --network-passphrase "$PASS"
#    (Alternative: Circle faucet https://faucet.circle.com/ — web +
#    reCAPTCHA, 20 USDC/2h; three claims cover the 60 USDC fund.)
# 4. Deploy v2 with --token "$USDC_SAC" and the same constructor policy
#    (25/60/40 USDC caps in stroops, window 86400, expiry after judging),
#    then fund 600000000, approve_invoice INV-2026-201 max 200000000,
#    agent pay 200000000, replay (expect #13), approve INV-2026-202
#    max 250000000, pay 250000000 (expect #11 OverWindowCap),
#    revoke_and_refund (expect 400000000 back), get_policy to verify.
#    Leave a separate fresh, funded, non-revoked USDC vault live for
#    judges if the sandbox/MCP are pointed at USDC.
```

Note: `--rpc-url http://127.0.0.1:18080` is this VM's localhost relay
(the Stellar CLI cannot use the egress proxy here); on a normal
connection `--network testnet` works directly.
