# Orbit Allowance v2 — pre-reset testnet rehearsal proof (14 Dec 2026)

> **Rehearsal only.** Stellar testnet resets 16 Dec 2026; this contract
> and these tx links are expected to vanish. Final deploy + proof run
> must be redone after the reset (scheduled 17 Dec) and IDs updated
> before any DoraHacks submission. This file proves the v2 flow works
> end-to-end on live testnet today; it is not the submission proof.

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
