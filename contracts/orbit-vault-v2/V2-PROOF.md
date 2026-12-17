# Orbit Allowance v2 — FINAL testnet proof (17 Dec 2026)

> **Reset check first:** the rumored 16 Dec 2026 testnet reset did **not**
> happen — verified on Horizon 17 Dec: owner account
> `GAZCX75RRQ5IAIUV65AZSBE76D6NSFZB2W4YVDHCMHHZSHTO5XEE3FFM` still exists
> with its exact rehearsal balances (USDC 51.1586969), and current
> Stellar docs (developers.stellar.org/docs/networks) list no resets
> scheduled for 2026. We still re-deployed fresh final vaults so judges
> get judge-operable proof. The 14 Dec rehearsal below remains valid
> supporting evidence; nothing here is claimed "post-reset".

- **Live judge vault** (funded, non-revoked, policy expires 31 Mar 2027):
  `CBU75UFEE2CSFLVNZQSQSBPKOFJTPNAV4ELZIH4RWFCQSB4ARWNMVNNE`
  — https://lab.stellar.org/r/testnet/contract/CBU75UFEE2CSFLVNZQSQSBPKOFJTPNAV4ELZIH4RWFCQSB4ARWNMVNNE
  Deploy [`2fe5318a…`](https://stellar.expert/explorer/testnet/tx/2fe5318a4e69848c8ac201c3f851c00906e1d700ab019aed6d74b291efdfcebb),
  fund 60 XLM [`348f20a1…`](https://stellar.expert/explorer/testnet/tx/348f20a117584483097eb3c9b8b02cde2cecfec89f6a9f79ff89d5a2302b7b25),
  owner pre-approves judge invoice `INV-2026-401` (max 20 XLM)
  [`2aeb16cf…`](https://stellar.expert/explorer/testnet/tx/2aeb16cf0c55cfca89b411a09f4d308a6314d2a6a7b18562dd9e179e790ed9f3).
  Sandbox/MCP simulations verified live 17 Dec: approved invoice allowed;
  unapproved `#12`; wrong supplier `#14`; over approved max `#15`.
- **Proof vault** (full flow, ended revoked by design):
  `CDWZ3EEGTDW4MEDWQRCLUCM7YPKQ6BEXDLZKTUWLIDXJQ7L3TMBHO5E6`
  — https://lab.stellar.org/r/testnet/contract/CDWZ3EEGTDW4MEDWQRCLUCM7YPKQ6BEXDLZKTUWLIDXJQ7L3TMBHO5E6
- WASM: 16,977 bytes optimized, hash
  `7643276b941d74c2281f99055e861e733e7ff9a9bcf9b95c1bc7dbd2ce4a6d65`
- Policy (constructor): two allowlisted suppliers, 25 XLM per payment,
  60 XLM total, **40 XLM per rolling 24h window**, expires 31 Mar 2027,
  funded 60 XLM. Token: native XLM SAC
  `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`.
- Invoice ids are SHA-256 of `"<ref>|<supplier>|<max_amount_stroops>"`.

| Step | Tx / result |
|---|---|
| Deploy with constructor policy | [`c26b130a…`](https://stellar.expert/explorer/testnet/tx/c26b130ae6469ed32d127bb13c330052bdf2a8aafd2c3b7bc56116c08d5b6d70) |
| Fund 60 XLM | [`c20c4185…`](https://stellar.expert/explorer/testnet/tx/c20c41858d520c137b865af8d9b7d34bca608ddb136f4bdee98918cd30320c7a) |
| Owner approves INV-2026-301 (max 20 XLM) | [`96c4af99…`](https://stellar.expert/explorer/testnet/tx/96c4af993d827e1ac0370fba8e4a4db070de46e7cecf288cac383947eadacd48) |
| Agent pays INV-2026-301, 20 XLM | [`ae59c133…`](https://stellar.expert/explorer/testnet/tx/ae59c133056a8aa584af208f493edafd5e3dc357b55b827271622336672f24db) |
| Agent replays INV-2026-301 | simulation-rejected `Error(Contract, #13)` InvoiceAlreadyUsed |
| Agent pays unapproved invoice | simulation-rejected `Error(Contract, #12)` InvoiceNotApproved |
| Owner approves INV-2026-302 (max 25 XLM) | [`21112afa…`](https://stellar.expert/explorer/testnet/tx/21112afacd462054ef5928b732a3c294a51503456d500c7fc4bf5ffe67ecac22) |
| Agent pays INV-2026-302 to wrong supplier | simulation-rejected `Error(Contract, #14)` WrongSupplierForInvoice |
| Agent pays 25 XLM (20 already in 24h window, cap 40) | simulation-rejected `Error(Contract, #11)` OverWindowCap |
| Owner revoke + refund (40 XLM) | [`3de2dfe1…`](https://stellar.expert/explorer/testnet/tx/3de2dfe189e4e8a733d886ea057707a7ae208f32f88ac0859a36fd812eebca3c) — vault balance 0 after |
| Agent pays after revoke | simulation-rejected `Error(Contract, #3)` Revoked |

Blocked attempts are simulation-rejected by the real contract against
live testnet state; no tx hash exists for them (honest labeling).
Per-invoice audit export: `docs/receipts.csv` / `docs/receipts.json`.
Unit tests: `cargo test -p orbit-vault-v2` — 28 passed, 0 failed;
`cargo test -p orbit-vault` — 7 passed, 0 failed.

---

# Supporting evidence: 14 Dec 2026 rehearsal proof (still valid — no reset occurred)

> Supporting rehearsal from 14 Dec 2026. The final proof above (17 Dec)
> supersedes it for submission; this run remains valid evidence because
> no testnet reset occurred.

- Vault v2 contract: `CCNBYKZHWWELMUSRW4A4BWPXA44LBTTTBX5PNNTZVPKUGMRMQQFDS6GK`
  — https://lab.stellar.org/r/testnet/contract/CCNBYKZHWWELMUSRW4A4BWPXA44LBTTTBX5PNNTZVPKUGMRMQQFDS6GK
- WASM: 16,977 bytes optimized
- Policy (set in constructor at deploy, no initialize step): two
  allowlisted suppliers, 25 XLM per payment, 60 XLM total,
  **40 XLM per rolling 24h window**, expires 31 Jan 2027, funded 60 XLM
- Token: native XLM SAC `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`
- Invoice ids are SHA-256 of `"<ref>|<supplier>|<max_amount_stroops>"`

| Step | Tx / result |
|---|---|
| Deploy with constructor policy | [`22fe4832…`](https://stellar.expert/explorer/testnet/tx/22fe48321dd23d5ac450666877d1e1641b815a864ba2d3ba3da7df0f7c5a1f84) |
| Fund 60 XLM | [`26293f59…`](https://stellar.expert/explorer/testnet/tx/26293f59afe92329b34ca55fb457196bdc34224cd4570b8e8a4aa72f5ae5b52a) |
| Owner approves INV-2026-101 (max 20 XLM) | [`e2c082e5…`](https://stellar.expert/explorer/testnet/tx/e2c082e5616de0e225422685a02f455803a098512ff3d29e31c11cf876aeadcb) |
| Agent pays INV-2026-101, 20 XLM | [`ad986656…`](https://stellar.expert/explorer/testnet/tx/ad986656ebccbcbfeeb50d2cc82f56b949670a4b1ad90679da3d8146c89ef93f) |
| Agent replays INV-2026-101 | simulation-rejected `Error(Contract, #13)` InvoiceAlreadyUsed |
| Agent pays unapproved invoice | simulation-rejected `Error(Contract, #12)` InvoiceNotApproved |
| Owner approves INV-2026-102 (max 25 XLM) | [`59fe3fb3…`](https://stellar.expert/explorer/testnet/tx/59fe3fb39f7459b42537e17fd5eafe69f2c11096fcd50eac7270f1d388fb37d3) |
| Agent pays 25 XLM (20 already in 24h window, cap 40) | simulation-rejected `Error(Contract, #11)` OverWindowCap |
| Owner revoke + refund | [`d8c55223…`](https://stellar.expert/explorer/testnet/tx/d8c55223a6010b8536e0b6d8d5e80c54498af856ff06e9ad3c19116c0c7f5e91) — vault balance 0 after |
| Agent pays after revoke | simulation-rejected `Error(Contract, #3)` Revoked |

Blocked attempts are simulation-rejected by the real contract against
live testnet state; the CLI refuses to submit failing transactions, so
no tx hash exists for them (same honest labeling as v1).

Final `get_policy` after revoke: spent_total 200000000 stroops (20 XLM),
window_spent 200000000, remaining_cap 400000000, vault_balance 0,
revoked true, two suppliers listed.

Unit tests: `cargo test -p orbit-vault-v2` — 21 passed, 0 failed.
v1 regression check: `cargo test -p orbit-vault` — 7 passed, 0 failed.
