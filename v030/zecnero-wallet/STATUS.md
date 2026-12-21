# zecnero-wallet status

## 0.4.4 (birthdays, sent memos, send-many, split sends; the multisig fee cap)

The first release after the Mainnet launch, on 0.4.2 (fefe9b0); API v4.8. Upload: the folder
wallet-v0.4.4, which holds `zecnero-multisig` for Linux, Windows and macOS beside the wallet,
and a BUILD-INFO.txt. The README badge and download links name 0.4.4 already, so push with the
upload. The founder payout of 1,014 inputs needs this build's `zecnero-multisig` (below).

Where a scan starts (API v4.8):
- `create` asks the node for its tip, with retries for about 15 s. When the node does not
  answer, or is on another network, it makes nothing and returns the node's error. Before, the
  wallet was made with birthday 1 and downloaded the whole chain without a word.
  `create_with_birthday` and `new --birthday H` start where the user chose.
- A created wallet keeps the time its seed was made (`created`, Unix seconds; absent for
  restored and watch-only wallets and in older files, which older versions ignore). A wallet of
  the same seed on another network can start near that time instead of at block 1.
- `birthday_at` turns a time into the last block a day or more before it, by a binary search
  over the node's block times (`getblock <h> 0`, the form the public node allows; about 13 calls
  for a tip of 5,000). The day covers block times that run behind, a clock that is off and a
  date read as midnight UTC. `restore --birthday` and `rescan --birthday` take a YYYY-MM-DD date
  as well as a height; a restore turns the date into a height before it asks for the phrase.

Sent memos (API v4.8): the outgoing viewing keys already recovered every output a wallet pays;
their text memos are now kept with them, and `HistoryEntry.sent_memos` has them once the
transaction is mined. Transactions on file from before have none until a rescan. The CLI's
`history` prints received memos as before; the desktop wallet shows both.

Sweeps and shields (API v4.6): a transparent coin worth less than the 5,000-zat fee its input
adds is left out, before the input cap, and stays spendable (`SendPreview.skipped`; the CLI
prints their count and total, "1 coin" for one). When every coin is such a coin the sweep or
shield is refused with their count and total. Reported on Mainnet: dust coins raised the fee of
a sweep and could leave a shield short of its fee. Ordinary sends are unchanged.

Split sends and the prover (API v4.7): an Orchard proof grows by about 0.93 s per action on an
i7-13700KF and by several seconds on a phone, so a send of 76 pool payouts of 0.1 ZMR took about
70 s in one proof. `preview_send_split` consolidates notes at the wallet's own Orchard address in
parts of at most `split_spends` notes and leaves the payment for after; `preview_sweep_notes`
sweeps every Orchard note in such parts. `prepare_orchard_prover` builds the proving key ahead
(about 3 s on the i7) and `orchard_build_estimate` scales the benchmark's times
(`orchard_send_times`, ignored) for a progress display. The CLI does not split: `send-many`
refuses where one transaction cannot hold the notes and says to combine them first.

The wallet file and the scan:
- A header that asks the KDF for more memory or passes than a release writes (64 MiB, 3), or
  for other than 1 lane, is refused as corrupt before the KDF runs (the header is authenticated
  only by the key it derives: a changed file could ask for 4 TiB of memory or 2^32 passes).
- An open wallet saves with the key it derived at create or open, under a fresh nonce. Before,
  every save drew a new salt and ran Argon2id (64 MiB, 3 passes), and every sync round saves.
  The file format is unchanged; a passphrase change derives a new salt and key.
- While the scan is behind the tip, a sync round saves at most every 30 s; the round that
  reaches the tip saves at once, and a dropped wallet saves what is left.
- A round asks about the transparent addresses only once its scan is at the tip; the send gate
  still waits for both.

Also: `send-many` and the `zecnero-multisig` fee cap (the two sections below), and a test fix
(1af5c1c: the signed v5 test holds the Regtest lock, so another test's NU1 height cannot refuse
it).

Tests at the release commit (2026-12-19): `cargo test --release` 169 passed, 0 failed, 23 ignored
(the Regtest tests, which need `ZECNEROD_BIN`, and the benchmark); clippy --all-targets clean.
The Regtest results of the sections below are from the same code.

## send-many: up to 50 recipients in one transaction (for 0.4.4)

Branch release/0.4.4, on e1f17ba; not released. `zecnero-wallet send-many FILE [--yes]` pays
every recipient in FILE from shielded notes in one transaction, for payouts such as the 19
Genesis draw winners. No library change: the CLI reads the file, checks each address with
`validate_address` after a sync, previews with `preview_send_many_shielded` (the path of the
`serve` withdrawal) and signs, records and broadcasts as `send` does, with the kept-send message
after a failed broadcast and the retry with fewer inputs after an HTTP 413.

- File: one recipient per line, `ADDRESS AMOUNT` and optionally `"MEMO"` (from the first double
  quote after the amount to the last, which ends the line); blank lines and `#` lines skipped;
  a byte-order mark and CRLF line ends are read. Refused whole, by line, before the passphrase
  is asked: no amount, an amount that is not in ZMR, 0 or below 54 zats, text after the amount
  that is not a quoted memo, a memo over 512 bytes, an address twice, no recipients, more than
  50. After the sync, before any preview: an address of another network or one the wallet
  cannot pay now (transparent where payments are shielded-only, always on Mainnet; Sapling
  where the network is Orchard only; a memo to a transparent address).
- One transaction only. When the shielded notes hold enough but the 150 largest of a pool (the
  input cap) do not, it refuses and says to send part of the balance to the wallet's own unified
  address with `send --from-shielded` first; it never splits (e1f17ba's splitting is not used).
  A plain shortfall names pending change and transparent coins still to shield.
- The preview lists every recipient with its full address, amount and memo, then the total
  (`Amount`), the fee and the change; with `--yes` it is printed and sent without asking.

Tests (zecnerod 1.0.0 from agent-wt/launch-dec12; every run inside `unshare -rn` after
`cargo test --release --no-run`): `cargo test --release --lib --bins`: library 150 pass, 2
ignored; the CLI's 4 new unit tests pass (file format, each refusal by line, address checks on
offline Mainnet and Regtest wallets, the one-transaction refusal). `ZECNEROD_BIN=... cargo test
--release --test regtest_send_many -- --ignored` (new, 40 s): NU1 and NU2 from block 1; 31
rewards shielded into one Orchard note; a wrong line, a transparent recipient and too large an
amount refused, nothing in the mempool; without `--yes` the preview shows the 19 addresses and
amounts, 190 ZMR, fee 0.001 ZMR and the change, and sends nothing; with `--yes` one
transaction (branch 0x03524D5A, no Sapling or transparent bundle, 20 Orchard actions, fee
100,000 zats), each of 19 wallets receives exactly 10 ZMR (two with their memo), and the
payer's balance falls by 190.001 ZMR. `regtest_kept_send` and `regtest_orchard_only` pass as
before. clippy --all-targets clean; the new functions and test are rustfmt-clean (the CLI keeps
its 23 older rustfmt hunks).

## zecnero-multisig: a fee cap per spend, up to the mempool's input limit (2026-12-18)

Branch change/multisig-max-fee, on release/0.4.4 (e1f17ba); API v4.5. For the genesis payouts:
19 x 10 ZMR from the founder 2-of-3 in one transaction of 1,014 coinbase inputs (0.1875 ZMR
each) into Orchard, signed in one session per key.

```sh
zecnero-multisig create --from <founder> --redeem-script <hex> --to <unified address> \
    --amount <ZMR> --change <unified address> --max-fee 0.11 --out payout.psbt
zecnero-multisig sign payout.psbt --seed-prompt --max-fee 0.11 --expect-to <ua> --expect-change <ua>
```
- `create --max-fee <ZMR>`: the spend's fee cap, at most 0.25 ZMR (`MAX_FEE_CEILING`); without it
  0.01 ZMR as before. The file records a cap other than 0.01 as `max_fee` (zatoshis); a file
  without it means 0.01, so files made without `--max-fee` are unchanged. `create` names the cap
  in the summary and in the `sign` command it prints.
- Inputs: the fewer of what the cap pays for and what zecnerod's mempool takes (4,000 signature
  operations, legacy and P2SH: 1,333 2-of-3 inputs, 800 3-of-5; a P2PKH output counts 1).
  `MAX_INPUTS` (100) is gone; under the default cap a 2-of-3 spend still takes at most 100
  inputs with transparent outputs and 99 into Orchard. A 1-of-1 or 1-of-2 multisig can now take
  more than 100 under the default cap (its input is fewer actions).
- `sign --max-fee <ZMR>`: the key holder's own cap, default 0.01, at most 0.25. A fee above it or
  above the file's cap is refused before the key is asked for ("the fee is 0.10120000 ZMR (1014
  inputs), above the cap of 0.01000000 ZMR ..."). `sign` prints "Checked: the fee, X ZMR for N
  inputs, is within ..." and asks "Sign all N inputs of transaction T (fee X ZMR)?".
- Every command (review, `inspect`, `combine`, `broadcast`) checks the fee against the file's
  cap, refuses a recorded cap above 0.25 ZMR, and refuses more inputs than the mempool takes.
  `broadcast` has no `--max-fee`: it uses the file's cap.
- The signature status shows a line per run of inputs with as many signatures ("inputs 0 to
  1013: 1 of 2 signatures"), not one per input, so the review stays on the signer's screen.
- Releases before this one refuse a file with more than 100 inputs or a fee above 0.01 ZMR:
  create, sign and broadcast the payout with this build.

Measured on Regtest (zecnerod 1.0.0 from launch-dec12, NU1 and NU2 from blocks 2 and 3, Mainnet's
coinbase rule): 1,014 inputs, one Orchard payment and Orchard change: fee 0.10120000 ZMR (ZIP-317,
2,024 actions), 308,798 and 308,828 bytes in two runs (DER signatures vary in length), accepted
by the mempool and mined; `create` 3.5 s, each signature 1.8 s, `broadcast` 2.2 s. `--all
--max-fee 0.25`: 1,333 inputs (3,999 signature operations), fee 0.13300000 ZMR, about 403,000
bytes, accepted and mined. Refused: the spend without `--max-fee` (at most 99 inputs),
`--max-fee 0.26`, 1,334 inputs at 0.25, `sign` without `--max-fee`, with 0.1 and with 0.26.

Tests:
```
cargo test --release --lib     # 154 passed, 2 ignored; new: mempool_input_limit_follows_the_redeem_script,
                               # the_file_check_refuses_more_inputs_than_the_mempool_takes,
                               # a_higher_fee_cap_selects_up_to_the_mempool_limit,
                               # the_fee_cap_is_in_the_file_and_typed_at_sign
cargo test --release --test regtest_multisig --test regtest_multisig_ceremony -- --ignored --nocapture
                               # 4 passed; founder_spend_of_1014_inputs_into_orchard 441 to 467 s:
                               # it mines 2,160 blocks (0.2 s each) to the founder P2SH
```
Regtest's founder stream ends at its first halving (block 288), so the test mines the blocks'
whole reward to the P2SH: 1,338 mature coinbase coins at block 1,150.

## 0.4.2 (0.4.1 and the main line's November fixes; pre-release review fixes)

Released: [CONFIRM]. Wallet main 4eb80d1 (fixes since 0.4.0 that no release had) with 0.4.1
(4417fe3) merged, and the fixes of the pre-release review of 2026-11-25; API v4.5. Build against
zecnerod rc/mainnet-v2 (ad9f7b25a at the review): the wallet uses only its vendored
zcash_protocol, which starts Mainnet under NU2, and refuses to run against a tree that does not.

From the main line (not in 0.4.1):
- A pending send settles only once its block is final (20 deep). A reorg that removes the block
  leaves it pending with its inputs locked, and a sync broadcasts it again: zecnerod does not
  take back into its mempool a transaction it has seen mined. Before, a send was dropped once
  mined, and after such a reorg the payment was in no block and no mempool while its coins
  showed as spendable again.
- The balance counts a pending send's change once (before: twice, for a block or more).
- A transaction too large for the node (HTTP 413, from nginx or zecnero-gateway) is
  `WalletError::TooLarge`: the send is dropped and its inputs are free at once; `send`, `sweep`,
  `shield` and `move-to-orchard` halve the input cap and try again, down to one input. The
  exchange records such a withdrawal or shield as rejected, not pending, and halves the input
  cap for the rest of the `serve` session.
- Transparent sends and sweeps keep to the input cap. Coin selection, shielded sends and
  `zecnero-multisig` refuse an amount above the money supply.

Review fixes (2026-11-25):
- 0.4.1 merged into the main line: `zecnero-multisig` pays Orchard (`sign --expect-to` required
  on Mainnet) and takes no more inputs than the fee cap pays for; a passphrase change that fails
  to save keeps the old passphrase. Main's money-supply check in `plan` stays.
- `--node own` reads `<cache dir>/zecnerod/.cookie`, where zecnerod writes it, or the `zebra`
  directory's cookie only for a Zecnero install from before the rename (one with Mainnet data
  belongs to a Zcash Zebra node). Before, it read `<cache dir>/zebra/.cookie`, so
  `--network mainnet`, whose default is the own node, failed on the cookie or sent a Zcash
  node's (tests/own_node_cookie.rs, `a_zcash_zebra_directory_is_not_zecnerods`).
- `zecnero-multisig` `create` and `broadcast` check only the inputs they spend
  (`multisig::fetch_inputs`). Before, each fetched the transaction of every coin at the founder
  address, which gains 1,152 a day (`fresh_fetch_asks_only_for_the_spent_inputs`).
- `sign_send` loads the Sapling parameters only for a plan with a Sapling spend or output, so
  Orchard and transparent payments, every Mainnet payment among them, never read or download
  them. Before, a new install's first Mainnet shield or send downloaded 51 MB from the Zecnero
  mirror, and failed offline (`orchard_builds_need_no_sapling_prover`).
- `check_linked_constants` requires NU2's branch id (0x03524D5A) on Mainnet from block 1
  (spec §6, 2026.1.2). Before, it also took NU1's, so a build against an older zecnerod tree
  (founder/gate-v1, the 0.3.2 kit's) ran and signed for NU1 (`mainnet_signs_nu2_from_height_1`).
- Regtest `regtest_orchard_reorg_under_a_note` follows the settle-once-final rule: the spend
  whose block the reorg removes stays pending, is broadcast again and mined, and the balance is
  exact then and once its block is 20 deep.
- Release: when 0.4.2 is uploaded it becomes the recommended release in place of 0.4.1; the
  README badge and download links name 0.4.2 already, so push this branch with the upload. The
  published 0.4.1 (4417fe3) is an ancestor of this branch: check that again for the commit built.

## 0.4.1 (zecnero-multisig pays Orchard addresses, with Orchard change; two fixes)

Released: [CONFIRM]. 0.4.0 with nu2/multisig-orchard 2bf43eb merged (section below) and two
fixes, API v4.5. Built against zecnerod release/0.3.0 c3b3b6743, as 0.4.0.

- zecnero-multisig: a founder spend can pay an Orchard unified address, with Orchard change, on
  Mainnet and on the Testnet before and after NU2; `sign --expect-to` is required on Mainnet.
  File format version 2 for a spend with an Orchard output; 0.4.0 and the 0.3.0-beta and 0.3.2
  ceremony kits refuse a version 2 file (Regtest ceremony test). Version 1 files are unchanged.
- zecnero-multisig: `create` takes no more inputs than the 0.01 ZMR fee cap pays for: 100 with
  transparent outputs only, 99 with a shielded output (its two padded actions). Before, a
  `create --all` to an Orchard address was refused for its fee once the address held 100 or
  more spendable coins (test `inputs_stay_within_the_fee_cap_with_shielded_outputs`).
- Library: `Wallet::change_passphrase` keeps the old passphrase when the save fails. Before, the
  next save of the same session (a sync, a new address) wrote the file under the new passphrase
  (test `a_passphrase_change_that_was_not_saved_changes_nothing`).
- The `zecnero-wallet` command is unchanged from 0.4.0 apart from the version.
- Release: when 0.4.1 is uploaded it becomes the recommended Testnet release in place of 0.4.0;
  the README badge and download links name 0.4.1 already, so push this branch with the upload.
  Before that, merge the freeze's NU2 heights (the zecnerod tree the release builds against
  carries them; the wallet has no copy) and build from the signed merge.

## zecnero-multisig: the Orchard output path (on 0.4.0)

Branch nu2/multisig-orchard, API v4.5, with nu2/orchard-only-testnet merged in. A founder spend
(P2SH 2-of-3 inputs) can pay an Orchard unified address with Orchard change, wherever the
network has Orchard: Mainnet (Orchard only from block 1) and the Testnet before and after NU2.
Without it no founder spend can be made on Mainnet, or on the Testnet from NU2.

- `create` (online) builds the Orchard bundle: outputs under a random outgoing viewing key stored
  in the file, padded to two actions, anchored at the empty tree's root (every spend is a dummy;
  zecnerod keeps that root among its anchors from genesis), the Halo2 proof (no parameter files)
  and the bundle's binding and dummy-spend signatures over the ZIP-244 shielded sighash. The
  offline signers sign the transparent inputs only; each input's SIGHASH_ALL digest covers every
  Orchard action's note commitment and ciphertexts and the value balance.
- Every command checks the bundle against the file: branch defaults for version and flags, the
  empty-tree anchor, no more actions than the outputs need, the outputs decrypted with the file's
  key (receiver, value, empty memo), the value balance, and the proof and signatures as zecnerod
  verifies them.
- `sign` and `inspect` show an Orchard destination and change as the unified address and the
  receiver decrypted from the transaction, in groups of 8 characters, with the branch id;
  `sign --expect-to` (required on Mainnet) and `--expect-change` compare Orchard receivers. The
  recovery kit's spend steps give `--expect-to`.
- File format version 2, only for a spend with an Orchard output; every other spend is still
  version 1, field for field as 0.4.0 writes it (0.4.0 fixtures in tests/vectors). 0.4.0 and the
  0.3.0-beta ceremony kit refuse a version 2 file when loading it.
- Sapling outputs stay refused where the network is Orchard only; Orchard is refused before NU1.

Tests (worktree with ../zecnerod at release/0.3.0 d6ce5eda5; node = zecnerod 0.3.0, the shared
v2 Regtest build; builds through run/rust2.sh): `cargo test --release --lib` 103 pass, 1
ignored; clippy --all-targets clean; the CLI tests 4 pass (new: a Mainnet Orchard spend signed
offline by two seeds, refused without `--expect-to` and with a wrong one). Regtest
regtest_multisig_ceremony 2 pass: founder_spends_across_nu2 (NU1 at 2, NU2 at 140) now also
makes an Orchard spend with Orchard change before NU2 (0x02524D5A, expiry NU2 - 1) and one
after it (0x03524D5A), each signed by two seeds in network-less processes, mined, with exact
balances; a Sapling spend from NU2 is refused with no file written; a wrong `--expect-to` is
refused before a seed is asked for; the ceremony kit (0.3.0-beta) and 0.4.0 each refuse the
version 2 file. Each Orchard rule broken on purpose fails tests (sighash or finalize without
the Orchard bundle, version and flags, anchor, action count, value balance, proof check,
`--expect-to` optional on Mainnet or unchecked, Sapling where Orchard only, Orchard before NU1:
11 of 11 caught). `create` with an Orchard output took 3 to 11 s and 109 MiB peak RSS on the
WSL2 build machine (i7-13700KF, other builds running); a review (`inspect`) 0.7 s and 14 MiB.
The crate is not rustfmt-formatted: new functions are rustfmt-clean; lines added inside
existing functions follow their style (multisig.rs +5 rustfmt hunks, tests.rs and the CLI +1).

## 0.4.0 (Testnet NU2: branch id 0x03524D5A, Orchard only from NU2, move-to-orchard)

Branch nu2/orchard-only-testnet, API v4.4. On 0.3.2 (mainnet/orchard-only) with the ceremony
branch (mainnet/recovery-kit-on-main) merged first. NU2 code ported from nu2/wallet 2b0cbb6
(0.3.1, never released on this line), built against zecnerod's v2 vendored zcash_protocol.

- NU2 is the Nu6_3 variant, branch id 0x03524D5A, from the Testnet's NU2 height (read from the
  vendored zcash_protocol: a placeholder until the NU2 freeze; the wallet keeps no copy) and
  from the Regtest node's "NU6.3" height. Transactions stay v5. Mainnet's heights are the
  vendored ones, so Mainnet's branch id is set in zecnerod alone.
- The Testnet is Orchard only from NU2: Sapling and Sapling-only unified recipients, Sapling
  shields (`--pool sapling`), Sapling change and Sapling addresses are refused from NU2, as on
  Mainnet, and the refusals name the height. Sapling notes left at NU2 can never be spent: the
  balance shows them as frozen.
- Before NU2: change goes to Orchard, and a transaction with a Sapling part expires below NU2.
  `move-to-orchard` (library `preview_move_to_orchard`) moves every Sapling note into the
  wallet's Orchard address, up to 150 notes a transaction, until none is left. `balance` says
  when a Sapling balance has to be moved by.
- zecnero-multisig: expiry below the next branch change, the kit lists NU2, and `create` and
  `review` refuse a Sapling output where the network is Orchard only. The tool pays Sapling and
  transparent addresses only, so it cannot make a spend on Mainnet or on the Testnet from NU2
  until its Orchard path is built.
- Release builds ignore `ZWALLET_TEST_FAST_KDF` (fix/release-kdf merged).
- Release: when 0.4.0 is uploaded it becomes the recommended Testnet release in place of 0.3.2;
  the README badge and download links name 0.4.0 already, so push this branch with the upload.
  The Testnet NU2 height is the vendored placeholder until the freeze re-sets it in zecnerod:
  build the release against the re-heighted node tree (the wallet itself has no copy to change).

Tests (worktree ~/zecnero/agent-wt/d22-w1/zecnero-wallet with ../zecnerod at
v2-node/orchard-only-regtest-nodate 39c56b5fa; node = zecnerod 0.3.0 built from it; builds
through run/rust2.sh): `cargo test --release --lib` 89 pass, 1 ignored (the params download);
clippy --all-targets clean. The crate is not rustfmt-formatted, so `cargo fmt` is not run
crate-wide: new functions and tests/regtest_nu2.rs are rustfmt-clean; lines added inside
existing functions follow those functions' style (params.rs +8 rustfmt hunks, multisig.rs,
multisig/ceremony.rs and multisig/tests.rs +2 each; wallet.rs and shield.rs no more than base). Regtest (`--release --test <each> -- --ignored --test-threads=1`):
14 pass: regtest_nu2 (new: NU1 at 2, NU2 at 160; move-to-orchard through the CLI moves both
of a wallet's Sapling notes in one transaction expiring at NU2 - 1; from NU2 the wallet
refuses Sapling recipients, Sapling shields and a late move, shows the unmoved note as frozen;
the node refuses a Sapling payment signed before NU2 and a Sapling output built by hand for
NU2; Orchard spends after NU2; no Sapling bundle in any block from NU2; exact balances),
regtest_multisig_ceremony (2, with founder_spends_across_nu2), regtest_orchard_only, e2e,
batch, orchard_wallet (2), orchard_nu1, exchange, reorg, shielded_only, shielded,
exchange_rpc; lock and kdf pass. Each rule broken on purpose fails tests: Sapling allowed
from NU2 (5 lib tests), no NU2 branch id (20), Sapling change before NU2 (1), both builder
expiry guards removed (1). Not run: regtest_multisig and regtest_node_modes (need
zecnero-gateway), regtest_migration_021 (needs the 0.2.1 binary).

## 0.3.2 (Mainnet line: Orchard only; replaces 0.2.2 as the recommended Testnet release)

Branch mainnet/orchard-only, API v4.3. Built on 0.3.0-beta (main 0cf1fa4) with the exchange
tooling merged in (exch/exchange-tooling e87f4fe, its NU2 Regtest switch removed). Nothing from
the NU2 wallet line: Mainnet runs NU1 (0x02524D5A) from height 1.

- Mainnet is Orchard only (decided 2026-10-14): no Sapling payments, change, shields or
  addresses; Sapling addresses and unified addresses without an Orchard receiver are refused
  (OrchardOnly); unified addresses carry the Orchard receiver only; viewing keys carry the
  Orchard part only. The Testnet keeps Sapling. On Regtest, `--regtest-orchard-only`
  (`Wallet::set_orchard_only`) gives a wallet Mainnet's rule, for a node run with
  `orchard_only = true` (the name zecnerod's Regtest key is to take).
- Unified addresses never carry a transparent receiver. The transparent address is the mining
  address: `receive` (alias `mining-address`) labels it coinbase only on standard error and
  prints the address alone on standard output.
- `shield` goes to Orchard by default, in one step; with only immature coinbase it says from
  which block it can be shielded, and after a shield it says what is still immature.
- Exchange tooling: Mainnet deposit addresses are unified (Orchard) only, Sapling withdrawal
  targets are refused there, and `serve` has a `shield` method (repeat-safe by request id).
- Mainnet coin type 8733, now also checked against zecnerod's vendored constant at startup.
- Release: when 0.3.2 is uploaded it becomes the recommended Testnet release in place of 0.2.2;
  the README badge and download links name 0.3.2 already, so push this branch with the upload.

Tests (2026-10-15; worktree ~/zecnero/agent-wt/r15/wallet with `../zecnerod` linked to
~/zecnero/zecnerod, whose vendored zcash_protocol equals origin/main's but for one comment;
node = testnet-v0.2.0's shipped zecnerod 0.2.0; builds through heavy.sh):
`cargo test --release --lib` 79 pass, 1 ignored (the params download: passes with --ignored);
clippy --all-targets: only the 2 known warnings in tests/regtest_multisig_ceremony.rs;
exchange.rs and viewkey.rs rustfmt-clean, other changed files no less clean than their base.
Regtest (`--tests -- --ignored --test-threads=1`): 15 pass, among them the new
regtest_orchard_only (with the switch: coinbase to the mining address, the CLI's coinbase-only
label, shield refused while immature and then into Orchard, Orchard send with Orchard change,
exchange_shield repeat-safe, Sapling address / unified without Orchard / Sapling shield /
Sapling deposit address / z-address refused; without the switch the default shield is Orchard
too; every built transaction has no Sapling bundle; exact balances). The node has no
Orchard-only rule of its own, so this shows the wallet's refusals; run it again on the
Orchard-only zecnerod. Not run: regtest_multisig (needs zecnero-keygen beside zecnerod) and
regtest_migration_021 (needs the 0.2.1 binary).

## Exchange tooling (branch exch/exchange-tooling, API v4.2; proposed release 0.3.2)

Mainnet blocker (tracker 3.8): what an exchange needs to take shielded deposits and pay
shielded withdrawals. Guide: docs/exchange-integration.md.

- Viewing keys: `viewing-key` prints the unified full (`nuview1…`) or incoming (`nuivk1…`)
  viewing key, the Sapling extended full viewing key (`nxviews1…`) or the bare Sapling IVK
  (`nivks1…`, spec "Sapling Encodings"), each after a warning about what it reveals; `--json`
  gives every form. Account 0, coin type 8733 on Mainnet; no transparent key is exported.
- Watch-only wallets: `import-viewing-key --birthday H` (UFVK, UIVK or Sapling extfvk). File
  format 2 with the viewing key and no seed (older wallets refuse the file). Scans, history,
  balances; every send, shield, sign and seed reveal refused (`WatchOnly`); says "watch-only"
  on every command. An incoming key sees incoming payments only (no spends, no change).
- Deposit addresses and attribution: an address book of diversified Sapling and unified
  (Orchard + Sapling, no transparent receiver) addresses with labels; every deposit is
  attributed by its diversifier index, so a unified address is credited whichever receiver
  was paid. Deposits report txid, output index, height, block hash, confirmations, value,
  memo, pool and the address/label.
- Polling: `list_deposits(cursor, minconf, limit)` with cursors that name a chain position and
  its block hash; from 21 confirmations (the node's 20-block reorg limit + 1) a listed deposit
  is final and nothing can appear before the cursor, so no miss and no double count across
  restarts, rescans and reorgs; below 21 a reorg under the cursor is reported with a rewind
  cursor. `pending_deposits`, `received_by_address`, balances by confirmations.
- Withdrawals: `exchange_send(request_id, payments)`, idempotent by request id (signed and
  recorded before broadcast; a retry re-broadcasts the same transaction), Sapling/unified
  recipients only under the wallet's shielded-only rule; `tx_status` (pending, mined, final,
  rejected, expired once the expiry height is final).
- Interface: `zecnero-wallet serve`, a JSON-RPC 2.0 server on 127.0.0.1 (8735 Mainnet, 18735
  Testnet/Regtest) with a bearer token (file `<wallet>.rpc-token`, mode 0600) and a
  background sync; plus CLI commands with `--json`. A server, because the wallet must stay open
  and synced between polls (one process holds the wallet lock; opening costs an Argon2 run
  and a sync), and exchanges expect a bitcoind-style JSON-RPC.

Tests (2026-10-01; own target ~/zecnero/away-build/3.8/target, -j4, through heavy.sh; node =
the testnet-v0.2.0 recipe zecnerod 47002c3c7 the Orchard 0.3.0 runs used,
~/zecnero/orchard-build/bin; no zecnerod built): `cargo test --release --lib` 74 pass, 1 ignored
(params download; passes in the --ignored run); clippy --all-targets: only the 2 known warnings in
tests/regtest_multisig_ceremony.rs; new code rustfmt-clean, modified files no less clean than
the base. Regtest, whole suite (`--tests -- --ignored --test-threads=1`): 15/15 pass, the 13
before plus regtest_exchange (export -> import -> export; full and incoming watch-only views see
the 5 deposits with the same diversifier indices as the hot wallet; Sapling, Sapling, unified via
Orchard, unified via its Sapling receiver, all attributed to their book entries and labels;
neither view can spend; transparent withdrawal refused (ShieldedOnly) and not recorded;
withdrawal idempotent by request id, one transaction in the mempool; the full view follows the
spend, the incoming view does not; final listing in pages of 2 gives the 5 deposits once, in
chain order) and regtest_exchange_rpc (CLI `viewing-key --incoming` -> `import-viewing-key`;
`serve` with token (401 without); a final poller (minconf 21) and a fast one (minconf 1) across a
reorg under a deposit the fast one had credited (reorg notice, rewind, listed again, no double
credit), a `rescan`, and finality: both end with exactly the wallet's deposits, each once, the
final one never saw a reorg; withdrawals over JSON-RPC: transparent refused, `send` idempotent,
`tx_status` pending -> mined). In both runs with a full log zecnerod returned the reorged
transaction to its mempool, so the "reversed" branch of the poller was not taken (the test
accepts both outcomes). Trial merge with nu2/wallet: see ready-to-sign.

Left / known limits: no mempool (0-conf) deposits; no offline signing of shielded
withdrawals (cold reserve moves need its seed online); one account per seed; only one wallet
may issue deposit addresses for an account; a wallet before v4.2 that rewrites a hot wallet
file drops its address book and withdrawal records (attribution by index is unaffected); the
reversal branch of the reorg test depends on whether zecnerod returns the reorged transaction
to its mempool (both outcomes are asserted; see the run notes).

## 0.3.0-beta (Orchard, testnet beta; 0.2.2 stays the recommended release)

Orchard keys, unified addresses (nu/nutest/nuregtest), Orchard scan, spends, shield to Orchard,
wallet file v2 (API.md v4.0). Orchard only from NU1: before the NU1 height the wallet shields
to Sapling, pays a unified address through its Sapling receiver and refuses one with only an
Orchard receiver, so a 0.3.0 installed early is safe on the Testnet (`TESTNET_NU1_HEIGHT`,
16,529). Released as 0.3.0-beta before the activation, beside 0.2.2: files at
https://downloads.zecnero.org/wallet-v0.3.0-beta/. The README badge and download links still
name 0.2.2, the recommended release. A 0.2.x wallet cannot open a format 2 file; the README's
Download section says how to keep a 0.2.2 copy (`<wallet>.v1.bak`, or try the beta on a copy).
Tests (zecnerod testnet-v0.2.0 recipe build 47002c3c7, Regtest): regtest_orchard_nu1 (NU1 at
130: shield asked for Orchard goes to Sapling before NU1, unified address paid through Sapling,
Orchard-only refused; after NU1 shield to Orchard, Sapling -> Orchard, Orchard -> Sapling, exact
balances), and the whole Regtest suite: 13 tests in 11 files pass (with regtest_orchard_wallet,
regtest_migration_021 on the real 0.2.1 CLI, the multisig ceremony and node modes); lib 63 pass,
1 ignored (the params download, run separately: pass). GUI: windows-gnu build, 37 unit tests,
and the driven Windows run (shield before NU1 to Sapling, after NU1 to Orchard) pass.

## 0.2.2 (NU1 release, October 5, 2026)

The shielded-only / NU1 wallet is 0.2.2. The released 0.2.1 fails at NU1 (it expects branch id
01524d5a), so the upgrade needs its own number; Orchard stays 0.3.0 (branch ws-b/orchard-lib).
Only the crate version changed here. Files: https://downloads.zecnero.org/wallet-v0.2.2/ (the
README badge and download links name 0.2.2).

## zecnero-multisig: change below the dust limit is never added to the fee (2026-10-23)

`create` pays exactly the ZIP-317 fee. A remainder too small for a change output is no longer
added to the fee: another coin is taken, and with none left the spend is refused with the
wallet's words ("the change would be below the dust limit of 54 zats and no other input can be
added; pay N zats more (no change) or at least M zats less"). Sapling change has no dust limit,
so any remainder can be Sapling change. `review`, and so `sign`, `combine`, `inspect` and
`broadcast`, refuses a file whose fee is above ZIP-317 (one made by an older release with a
remainder in the fee is made again). `Plan.dust_to_fee` is always 0.

Tests: `cargo test --release --lib` 92 pass, 1 ignored (71 on the Mainnet line): new
change_below_dust_never_goes_to_the_fee (one coin 50 zats over: refused with "pay 50 zats more
(no change) or at least 4 zats less", and both ways out work at the ZIP-317 fee; 20 zats left
over with Sapling payment and change is Sapling change; a spend 50 zats over ZIP-317 is refused
by `create`); selection_change_dust_and_cap now takes a second coin where it used to add 50
zats to the fee.

## zecnero-multisig: keygen, verify-seed and redeem-script need --network (2026-10-23)

```sh
zecnero-multisig keygen --dice                     # refused: keygen needs --network mainnet, testnet or regtest
zecnero-multisig --network mainnet keygen --dice   # as before
```
keygen, verify-seed and redeem-script make keys and addresses for one network (the key path is
m/44'/8733'/0'/0/0 on Mainnet and m/44'/1'/0'/0/0 on the Testnet and Regtest, and the addresses
differ), so they no longer default to the Testnet: without `--network` each is refused before it
asks for anything, shows a key or an address, or writes a file. Commands that read a spend file
use the file's network as before (a `--network` given must agree); balance, create and pubkey
still default to the Testnet.

Tests: `cargo test --release --test regtest_multisig_ceremony` (no node): new
ceremony_commands_need_the_network (keygen --dice, keygen --random, verify-seed and
redeem-script --out without --network: refused with the message, nothing shown, no file; with
--network mainnet, redeem-script gives the vectors' Mainnet 2-of-3), with the two keygen_random
tests: 3 pass, 2 ignored (the two Regtest ceremonies, which pass --network everywhere; on the Mainnet
line 3 pass, 1 ignored).

## zecnero-multisig: the branch id on the signing screen; the recovery kit's spending steps per network (2026-10-23)

```
  Expiry:    block 22881
  Branch id: 0x02524D5A (NU1), the Testnet id for block 20001
  Txid:      ...
```
- Every screen that shows a spend (`create`; `sign` before the seed or key is typed; `combine`,
  `inspect`, `broadcast`) has a `Branch id:` line: the consensus branch id the spend is signed
  for, its upgrade, and the block it is the network's id for. ZIP 244 commits every sighash to
  that id. It was already checked (the network's id for the creation height and for the expiry
  block; any other id is refused); now the key holder sees it on the offline computer too.
- Recovery kit (`redeem-script --out`), spending steps under each network's rules. On Mainnet,
  and on the Testnet from NU1, a spend has no transparent outputs and mined coins only go into
  shielded outputs, so the change never goes back to the multisig: the steps give `create
  --change <your shielded address>` and `sign --expect-change <your shielded address>`, or
  `--all`. The kits also say that Mainnet, and the Testnet from NU2, are Orchard only, which
  needs a zecnero-multisig release that pays Orchard addresses. Every step names the network. A Regtest kit made without
  a node keeps the change-back steps and points to the Testnet ones for after NU1.
- Recovery kit, branch id: the Mainnet kit names no id. Mainnet's id from height 1 is the one its
  launch release activates there, not one build's schedule; the kit says to take the id from the
  node's `nextblock` and to check the one `sign` shows. Testnet and Regtest kits still list the
  ids this build signs with.

Tests: `cargo test --release --lib` 91 pass, 1 ignored (the params download; 70 on the Mainnet line,
where review_shows_the_branch_id also has a Mainnet case): new
review_shows_the_branch_id (Regtest, Testnet before NU1, and with the Sapling parameters the
Testnet after NU1; Mainnet and the Testnet from NU2 are Orchard only; a file claiming another
id is refused) and
kit_spend_steps_per_network; kit_has_no_secrets_and_all_the_public_data now checks that the
Mainnet kit names no id. `cargo clippy --all-targets -- -D warnings` clean.

## zecnero-multisig: keygen --random on Mainnet, behind a typed confirmation (2026-09-29)

```sh
zecnero-multisig --network mainnet keygen --random [--out key-1.txt]   # asks for MAINNET first
zecnero-multisig --network mainnet keygen --dice   [--out key-1.txt]   # unchanged
```
Mainnet keys can now be made from the operating system's random number generator as well as
from dice. Design (the key holder chooses per key; the choice is public):
- Same safeguards as the Testnet `--random`: keygen runs only when standard input and output
  are a terminal (so `> file`, `| tee` and pipes are refused before anything is made); the 24
  words are shown on the terminal only, then the screen and scrollback are cleared; checking
  is by `verify-seed` (hidden word-by-word prompt); only public data is ever written (`--out`).
- Mainnet only, before any entropy is read: the screen names the entropy source, says the key
  is only as good as this computer and program, names the dice alternative, discards anything
  already typed or pasted but not yet read (tcflush of the terminal input), and asks the key
  holder to type `MAINNET` (capitals). Anything else ends with "not confirmed ... no key was
  made". There is no flag, environment variable or build option that skips the question, in
  any build; the tests answer it through a pseudo-terminal like a person. `--random` must be
  given explicitly (keygen has no default source), so a Mainnet OS-RNG key takes the flag, a
  terminal, and MAINNET typed after the question appears.
- Entropy: 32 bytes from `getrandom(2)` with flags 0, called directly (libc), on every network:
  it waits until the kernel generator is seeded; any error (including ENOSYS on a kernel
  without getrandom) or all-zero output fails with no key made; no fallback to /dev/urandom.
  Mainnet `--random` is refused on non-Linux builds (the Windows build of the crate keeps
  `OsRng` for Testnet/Regtest rehearsals only).
- The source is on screen (`Entropy source: ...` before, `Entropy: os-rng|dice` with the public
  key) and in the public key record as a last line, `entropy: os-rng` or `entropy: dice`, so the
  ceremony log shows how each key was made. Existing readers (`sed -n 's/^pubkey: //p'`) are
  unaffected.
- `--dice` is unchanged on all networks apart from the two entropy lines.

Tests: `cargo test --release --lib` 58 (new: os_entropy_is_fresh, mainnet_confirmation_is_exact,
key_record_names_the_entropy_source); `cargo test --release --test regtest_multisig_ceremony
keygen_random` (no node): keygen_random_mainnet_needs_typed_confirmation (no terminal refused;
stdin a terminal but stdout redirected to a file refused with MAINNET typed ahead, file empty,
for Mainnet/Testnet --random and Mainnet --dice; "", yes, mainnet, Mainnet, "MAINNET please"
refused with no words and no record; MAINNET typed before the program started is discarded;
MAINNET at the question makes an N1... key at m/44'/8733'/0'/0/0 with record `entropy: os-rng`
and no words, verify-seed MATCH; Mainnet --dice of vector 1 gives the vector key, record
`entropy: dice`, no question). Positive control: without the tcflush the type-ahead case fails.

## zecnero-multisig: keygen --random for Testnet rehearsals (2026-09-29)

```sh
zecnero-multisig --network testnet keygen --random [--out key-1.txt]   # 256 bits from getrandom, no dice
```
- `--random` takes the 32 bytes of BIP-39 entropy from the operating system's random number
  generator (`rand::rngs::OsRng`, the `getrandom` system call on Linux) instead of 99 dice
  rolls. Testnet and Regtest only: refused on Mainnet, whose keys are made with `--dice`
  (superseded above: Mainnet allows it after a typed confirmation).
  Same key path, output, screen clearing and optional public `--out` record as `--dice`.
- keygen (both modes) now refuses to run unless standard input and output are a terminal, so
  the 24 words never go into a file or a pipe (`keygen > f`, `keygen | tee f`).
- `create` names `sign --seed-prompt` (or `--key-prompt`) as the next step.
- Test: `cargo test --release --test regtest_multisig_ceremony keygen_random` (no node):
  words on the terminal, `--out` record without words, verify-seed MATCH from 4-letter words,
  two runs differ, Mainnet refused, no terminal refused, `--random` with `--dice` refused.

## zecnero-multisig offline ceremony (2026-09-27): dice keys, seed signing, static binary

For the Mainnet founder 2-of-3 on Tails; procedure in docs/plans/founder-ceremony.md (docs
repo). New commands, all offline (tested in a network namespace with no interfaces):
```sh
zecnero-multisig --network mainnet keygen --dice [--echo] [--out key-1.txt]   # 99 d6 rolls -> 24 words
zecnero-multisig --network mainnet verify-seed --expect-pubkey <hex>        # MATCH / MISMATCH
zecnero-multisig --network mainnet redeem-script --m 2 --pubkeys a,b,c --out recovery-kit.txt
zecnero-multisig sign spend.psbt --seed-prompt [--expect-change <address>]
```
- Dice: rolls typed at a hidden prompt (never argv, never a pipe), in any number of lines,
  count shown, a line with a character other than 1-6 is discarded, more than 99 refused.
  The rolls are one base-6 number (face 1 = 0, first roll most significant) written as 32
  bytes big-endian and used as BIP-39 entropy directly: 6^99 < 2^256, so no reduction and no
  bias beyond the entropy being 255.91 bits (top bit 1 with probability 0.47). Coldcard and
  SeedSigner hash the roll string with SHA-256 instead; the exact conversion here can be
  checked by hand and needs no hash, at the price of different words for the same rolls.
  A warning when face counts or runs are implausible for a fair die.
- Key: `m/44'/8733'/0'/0/0` (Mainnet), `m/44'/1'/0'/0/0` (Testnet, Regtest), empty
  passphrase; `keys::derive_secret(External, 0)`, the wallet's own first transparent key.
- keygen prints the 24 words, the path, the compressed public key and the address, waits for
  Enter, then clears the screen and scrollback and prints the public data again. `--out`
  writes only the public data. Secrets are in `Zeroizing` buffers, the key erased on drop.
- verify-seed / sign --seed-prompt: 24 hidden prompts, each word checked against the BIP-39
  list (or a unique 4-letter start) and re-asked if wrong, then the checksum.
- NU1 and shielded-only (on ws-b/shielded-only's params): `create` signs with
  `branch_id_for(network, tip + 1)` (0x01524D5A before NU1, 0x02524D5A from it: Mainnet from
  block 1, Testnet from `TESTNET_NU1_HEIGHT` 16,529, Regtest from the node's "NU6.2" height,
  read from getblockchaininfo and stored in the file as `regtest_nu1_height` for offline
  signers). Before NU1 the expiry is capped at NU1 - 1 (never "no expiry"), so a spend is
  never mined under another branch or rule than it was signed for. Every command checks the
  file's and the transaction's branch id against the schedule at the creation target and the
  expiry. Under shielded-only (`Network::shielded_only_height()`, the same height) `create`
  refuses a transparent destination or change for any input, and every later command
  refuses such a file; before NU1 transparent payments and change back to the P2SH still
  work. Change under the rule goes to a Sapling `--change` (or none: exact amount, `--all`).
  Regtest `--shielded-only` forces the rule without a node NU1. The review shows each
  output's pool and "Rule: shielded-only".
- sign: refuses change anywhere but the multisig address unless `--expect-change <that
  address>` (under shielded-only, change is always a Sapling address, so signers name it).
- redeem-script --out: the recovery kit (network, m-of-n, keys in order, redeem script, P2SH,
  path, tool version and SHA-256, instructions), no secrets.
- Static binary: `scripts/build-static-multisig.sh [REF]` (rust:1.98.1-alpine3.22 by digest,
  x86_64-unknown-linux-musl, crt-static, relocation-model=static, paths remapped, stripped);
  `REPRO=1` builds twice and compares. `ldd`: not a dynamic executable; no build paths; runs
  in debian:12 and ubuntu:24.04 with no network.

Vectors: `tests/vectors/ceremony-vectors.json` (5 roll sequences -> entropy -> words -> seed
-> Mainnet/Testnet/Regtest pubkey and address, and the 2-of-3 of the first three), checked
by the unit tests and by `tests/vectors/check_ceremony_vectors.py`, an independent Python
(stdlib only) implementation that first passes the BIP-39 Trezor, BIP-32 vector 1 and
RIPEMD-160 vectors.

Tests:
```
cargo test --release --lib multisig        # 18 (7 ceremony); whole lib 55
python3 tests/vectors/check_ceremony_vectors.py
ZECNEROD_BIN=<zecnerod with NU1> \
  cargo test --release --test regtest_multisig_ceremony -- --ignored --nocapture
```
`regtest_multisig_ceremony`: keygen --dice x3 from the vector rolls (pubkeys = vectors),
verify-seed MATCH x3 (one with 4-letter words), MISMATCH, bad word, bad checksum, no terminal,
too many rolls; kit; P2SH as Regtest founder address, 101 blocks; change elsewhere refused,
NU1 at block 160: before it, 0.3 ZMR t->t with change back to the P2SH, branch 0x01524D5A and
expiry 159 read back from the chain, recipient exactly 0.3; after it, t destination, default
change and t change refused from the node's schedule alone; 0.3 ZMR to Sapling with Sapling
change, change not named / wrong --expect-change refused, seeds 2 and 3 on copies in
`unshare --net` processes, combined offline, branch 0x02524D5A on chain, no transparent
outputs, recipient exactly 0.3 shielded, change wallet exactly 0.0747. Node:
~/zecnero/target-ws-h-node/release/zecnerod (a ws-a/consensus-v2 build with NU1).

## zecnero-multisig (2026-09-26): spending from the founder P2SH (2-of-3)

A second binary, `zecnero-multisig`, and the library module `multisig` (API v3.1). It spends
from a P2SH m-of-n address with a partially signed transaction file (JSON, format
`zecnero-multisig-pst` v1) that the key holders sign in turn, each on their own computer.

```sh
zecnero-multisig balance n2RY7SPTGa9K9YRQvZokbh3jUpAX9W8LNWc          # public node by default
zecnero-multisig pubkey --key-prompt                                  # each holder: WIF -> public key
zecnero-multisig redeem-script --m 2 --pubkeys <pk1>,<pk2>,<pk3>      # prints script hex + address
zecnero-multisig create --from n2RY7... --redeem-script <hex> --to <t- or Sapling address> \
    --amount 10 --out spend.psbt [--change <address>] [--all] [--expiry-blocks 2880]
zecnero-multisig sign spend.psbt --key-prompt [--out copy.psbt]       # one key, hidden prompt
zecnero-multisig combine a.psbt b.psbt --out c.psbt
zecnero-multisig inspect spend.psbt
zecnero-multisig broadcast spend.psbt
```
Node flags as in the wallet: `--node public|own|custom`, `--node-url`, `--rpc-url`, `--cookie`.
`create` accepts `--pubkeys a,b,c --m 2` instead of `--redeem-script`; if the keys are given in
another order than the address's script, it finds the order that matches `--from`.

**Where the redeem script comes from.** zecnero-keygen prints the address, WIF and secret, not
the public key. Each key holder runs `zecnero-multisig pubkey --key-prompt` and types their WIF
into the hidden prompt; it prints the compressed public key. With the three public keys,
`redeem-script --m 2 --pubkeys ...` prints the script and its address, which must be the founder
address (the script fixes the key order; `create --pubkeys` tries every order). The redeem
script and public keys are not secret; keep the script hex with the founder address.

**What each step checks.**
- `create`: hash160(redeem script) = the address; standard `OP_m <33-byte keys> OP_n
  OP_CHECKMULTISIG` (also checked with zcash_script's solver); mature coins only (coinbase needs
  100 confirmations), largest first, at most 100 inputs; UTXO values and scripts checked
  against the funding transaction's txid, coinbase flag from `getrawtransaction`; ZIP-317 fee
  from zcash_primitives' `FeeRule` with the P2SH input size from zcash_transparent
  (`p2sh_input_serialized_len`: 299 bytes, 2 logical actions per 2-of-3 input); fee cap 0.01
  ZMR; change back to the P2SH unless `--change`; change under 54 zatoshis goes to the fee.
  Sapling outputs are proven and the binding signature made here (ZIP-244: signatures cover
  only effecting data, so the txid is final before anyone signs), with a random outgoing
  viewing key stored in the file so that signers can decrypt and check them. Mainnet: coinbase
  inputs with any transparent output (payment or change) are refused; shield with a Sapling
  `--to` and a Sapling `--change` (or `--all`).
- Every command re-reads the file's transaction: v5, branch 0x01524D5A, txid, inputs = the
  multisig's outputs, transparent outputs by script and value, Sapling outputs decrypted and
  equal to the file's, value balance = minus the Sapling payments, fee = ZIP-317 (+ dust at
  most), the Mainnet rule, every sighash recomputed (ZIP-244 SIGHASH_ALL) and compared with the
  stored one, every signature verified (strict DER, low-S, SIGHASH_ALL, a key of the script).
- `sign`: a hidden prompt only (refuses without a terminal), network from the WIF, refuses a key
  outside the script or one that has signed, shows the review and asks `yes` before signing,
  signs every input (RFC 6979, low-S), saves atomically (temp file + rename), erases the key.
- `broadcast`: at least m valid signatures per input, `OP_0 <sigs in key order> <script>`,
  each input evaluated by zcash_script's interpreter (P2SH, STRICTENC, LOW_S, NULLDUMMY,
  SIGPUSHONLY, MINIMALDATA, CLEANSTACK), txid and fee unchanged, not expired, inputs still
  unspent on the node; then `sendrawtransaction` and the explorer link on Testnet.
Public node: only `getblockchaininfo`, `getblockhash 0`, `getaddressutxos`, `getrawtransaction`
(verbose, batched) and `sendrawtransaction`, all on the gateway's allowlist. Coinbase facts are
cached by txid in the user cache folder (`zecnero-multisig/<network>-txfacts.json`).

Tests (all pass):
```
cargo test                    # 43 unit (9 multisig) + 1 ignored download test, lock 1
export ZECNEROD_BIN=~/zecnero/releases/testnet-v0.1.1/zecnerod    # zecnero-keygen beside it
export ZECNERO_GATEWAY_BIN=../zecnero-gateway/target/release/zecnero-gateway
cargo test --release --test regtest_multisig -- --ignored --nocapture      # 56 s
```
plus the six earlier Regtest tests (e2e, shielded, reorg, batch, node modes x2), all passing.
`regtest_multisig`: three zecnero-keygen keys -> 2-of-3 set as Regtest's `founder_address`;
105 blocks (0.1875 ZMR founder stream each, all coinbase, 6 mature); every CLI call through a
local zecnero-gateway; each key typed into a pseudo-terminal in its own process.
Transparent: 0.3 ZMR, 2 inputs, fee 0.0002, change 0.0748 back to the P2SH; refused before
it was complete: broadcast with 0 and 1 signatures, a 4th key, key 1 twice, "no" at the prompt,
no terminal, a wrong key set; mined, recipient exactly 0.30000000; rebroadcast refused
(inputs spent). Sapling: 0.25 ZMR, fee 0.0003 (4 transparent + 2 Sapling actions), key 3 and
key 1 signing copies with `--out` and `combine`; mined, recipient's wallet shows exactly
0.25000000 shielded.
Live, read only: `balance` of the Testnet founder address through https://node.zecnero.org:
tip 2568, 2469 spendable outputs (462.9375 ZMR), 99 immature; 0.5 s on the next run (cache).
Release: `target/release/zecnero-multisig` and the Windows `.exe`, built with the same
`--remap-path-prefix` / `-ffile-prefix-map` flags as the wallet; check-no-build-paths.sh: no
build paths found.

Limits: 100 inputs per transaction, so one spend of 0.1875 ZMR founder outputs moves at most
about 18.7 ZMR (fee 0.01); larger amounts need several transactions (or `--all` rounds to
consolidate first).

## 0.2.1, rebuilt (2026-09-26): node modes, sync without the lock, fast scan

The first 0.2.1 build was never uploaded; this rebuild replaces it (API v3.0, see API.md).

**Scan speed.** From Windows to zecnerod in WSL every RPC call took 46-50 ms on a reused
keep-alive connection: the request goes out as two writes (headers, then body) and the WSL
localhost relay holds the second until the first is acknowledged. A fresh connection takes
about 1 ms, a single-write request 0.1 ms. The old scan made two calls per block (`getblock`,
`getblockhash`), each sync made about 50 more (40 single gap-limit lookups), and one GUI poll
ran two full syncs. Now: fresh connections for plain HTTP, `getblock` in batches of 20 from a
prefetch thread, block hashes computed from headers, one look-ahead call, checkpoints only in
reorg reach, saves only when something changed, history and balances from local data.

Same range (Testnet blocks 1-2100, throwaway node on 38732, `abandon ... art` seed):

| | before | after |
|---|---|---|
| Windows exe -> WSL node, `sapling::scan` | 10.6 blocks/s (199 s) | 4,355 blocks/s (0.48 s) |
| Windows, restore with birthday 1 incl. first sync | 208 s | 0.84 s |
| Windows, sync with no new blocks | 2,448 ms | 20 ms |
| Windows, one GUI overview refresh | 4,563 ms (node_status + balance + history) | 0.4 ms (snapshot) + a 20 ms background round |
| Linux, `sapling::scan` | 3,406 blocks/s | 11,354 blocks/s |
| Windows via a local zecnero-gateway (default limits) | n/a | 19.5 blocks/s (the gateway's 20 calls/s) |
| Windows CLI, restore from block 1 via https://node.zecnero.org | n/a | 2,238 blocks in 138 s |

**Node modes.** Public node (default for new Testnet wallets), own node (loopback and cookie;
old files keep it), custom URL (https, or http on loopback). No auth header except to your own
node. Retries with backoff on unreachable / 429 / 502-504, then a plain error.
`~/zecnero/gateway-methods.md` lists the nine methods; zecnero-gateway allows exactly those.

**Send gate** in every mode: scanned height = transparent height = node tip, plus peers (own
node) or `/health` (public node). One unit test per mode (`sync::tests::gate_*`).

**Lagging node.** A node more than 20 blocks behind the wallet is lagging, not a reorg: the
wallet keeps its state and says so (it used to rewind its checkpoints and report a reorg
deeper than 20 blocks, and showed the lagging node's lower balance).

Tests at 18bc6f3 (all pass):
```
cargo test                                                                # 34 unit (+1 ignored download test), lock
export ZECNEROD_BIN=~/zecnero/releases/testnet-v0.1.1/zecnerod
export ZECNERO_GATEWAY_BIN=../zecnero-gateway/target/release/zecnero-gateway
cargo test --release --test regtest_e2e -- --ignored        # transparent
cargo test --release --test regtest_shielded -- --ignored   # Mainnet rule, shield, z->z, z->t, t->z, restore, rescan
cargo test --release --test regtest_reorg -- --ignored      # 3-block reorg under a shielded note
cargo test --release --test regtest_batch -- --ignored      # pool payouts (API v2.4)
cargo test --release --test regtest_node_modes -- --ignored --test-threads 1
```
`regtest_node_modes`: one wallet mines, shields and sends through zecnero-gateway as its
public node (100 requests, all 200), then reads identical balances as a custom URL and from its
own node, and restores from block 1 through the gateway; an unreachable public node gives up
after 5 tries in 15.0 s; a node answering 429 gives "rate-limiting" after 4.0 s; a gateway
tighter than the wallet's batches (burst 10, 5/s, batch 10) is still synced through; a node 30
blocks behind leaves the wallet untouched (NotSynced).

Public node, live (2026-09-26): the release CLI restored the `abandon ... art` wallet from block
1 through https://node.zecnero.org (TLS, 7 peers, synced) in 138 s; the GUI test is in the GUI's
STATUS. The faucet at https://faucet.zecnero.org is up but needs a Cloudflare Turnstile captcha
per claim, so receiving from it needs a person; it was not automated.

Packaging: `~/zecnero/wallet-release-staging/v0.2.1/` (the old unuploaded files replaced).
Built with `--remap-path-prefix` (`$HOME=/build` first, then cargo registry, rustup, sources
and target dir) and the same maps as `-ffile-prefix-map`; `check-no-build-paths.sh`: no build
paths found.

## Phase 2 (Mainnet-equivalent wallet): progress 2026-09-24 (evening)
| # | Item | State |
|---|------|-------|
| 1 | Live proof, released build | PASSED (see below). Was WAITING on maturity: live tip 85, the first coinbase matures at tip 100 (blocks are currently ~2-3 min apart). Step 1 passed; the miner WIF is imported into a scratch CLI wallet (it resolves to nmNLhptc...); GUI wallet A was created through the released GUI |
| 2 | Mainnet coinbase rule on every network | DONE (97f034e). Opt-in `--testnet-allow-unshielded-coinbase`, session-only; genesis detection removed |
| 3 | Sapling (library + CLI) | DONE for the minimal scope (98993d7): address, scan, balance, shield, z->z with memo, z->t, t->z, rescan, restore with birthday. Regtest e2e with the Mainnet rule ON passes, balances exact |
| 4 | GUI parity | moved to zecnero-wallet-gui (API.md v2.1) |
| 5 | Reorg <= 20 / maturity / SLIP-44 | Reorg: Sapling state keeps 21 checkpoints; a 3-block invalidateblock reorg test passes. Maturity 100 (unchanged, tested). SLIP-44 proposal below |
| 6 | Throwaway Testnet e2e + live rerun | Live rerun PASSED on the new build (1 mismatch fixed). A private Testnet mine is not feasible; see below |
| 7 | Packaging | READY to sign (see below) |

### Item 1 live proof: PASSED (2026-09-24, released build, live Testnet node 33e177f)
1. Node on 33e177fd7, genesis 004aa9ae..., branch 01524d5a; staged binaries match SHA256SUMS.
2. Wallet A was created in the released GUI (nmJ58SHht8bzf34P2jne7smfe4pPcqj8dka). Wallet B
   is a CLI wallet (nmHnvWdjXTZiwLGrkW4hn2jsiPEcWoHwcWw), because the GUI holds one wallet
   per network at a fixed path.
3. Miner WIF imported into a scratch CLI wallet: spendable 12.12500000 (2 x 6.0625),
   shield-only 0.
4. CLI send 10 ZMR to A: fee 0.0001, change 2.1249 to the wallet, 2 inputs. txid
   554cf6a791062ef5cbd57d10ba982f5a83b819622c7f2e0bf2c7e9abb7cdf339, mined at 102, v5.
5. GUI A showed 10.00000000. GUI send 1 ZMR to B: fee 0.0001, change 8.9999, 1 input. txid
   42481f45fa2fc00b89fcc70336ab2b8fd67407e19358628eb3ac50fda00f28f9, mined at 103.
6. A 8.99990000, B 1.00000000 (1 conf), miner 14.24990000 spendable (2.1249 change +
   2 newly matured coinbase). Histories are correct.
7. A restored from its seed into a spare file: 8.99990000, same 2 addresses, same history.
8. All numbers exact. No mismatches.

### Item 6: throwaway Testnet node and live rerun on the new build (2026-09-24 night)
- A private Testnet fork mined from genesis is **not feasible here**. The release zecnerod has
  no internal miner, so mining went through a local bridge + XMRig with 4 threads on a
  throwaway node with no peers. Block 1 needs about 2^20 hashes (genesis target 2^236), and
  timestamps are capped at MTP + 2700 s, so aserti cannot ease the difficulty. 100+ blocks
  would take hours. It was stopped after 5 minutes (0 blocks). The live miner was untouched.
- Instead, a throwaway Testnet node (own state, ports 48752/48753, no mining) synced from
  seed1/seed2 served as a second-node cross-check. The mining flows are covered on Regtest
  with the Mainnet rule ON. The wallet side of the Mainnet rule is identical on Testnet;
  only the node rule differs there.
- **Live rerun, new build (phase2) on the live Testnet node:** all exact.
  - Old wallet files (v1) opened and migrated by the new CLI and GUI.
  - Miner wallet: 90.9375 mined coins shown as "must be shielded", transparent 2.1249.
  - `shield --from nmNLhptc...`: 16 coinbase inputs (97.0), fee 0.0009 (ZIP-317 18
    actions), 96.9991 to our Sapling address. txid cc032325..., height 118, 0 transparent
    outputs, valueBalance -96.9991.
  - CLI z->z 10 ZMR to A's Sapling address, memo "live rerun v0.2.0": fee 0.0001, change
    86.999 to our change address. txid 1c94700a..., height 120.
  - GUI (gui-parity build) A: shielded 10.00000000, transparent 8.9999, total 18.9999. GUI
    shielded send 1 ZMR with memo "gui to B" to B's Sapling address: fee 0.0001, change
    8.9999. txid 8a9aba3b..., height 122.
  - Afterwards: A 8.9999 t + 8.9999 z; B 1 t + 1 z (memo shown); miner z 86.999.
  - A restored from its seed (birthday 1): 17.9998 total, same history.
  - **Mismatch found and fixed (3326814):** the GUI labelled A's confirmed z->z send
    "Moved between your addresses", because the library gave no counterparty for
    shielded sends. Recipients are now recovered with the OVK; this is verified on the live
    chain and in the Regtest test.
  - Second node: the same restored wallet pointed at the throwaway node (which had
    stalled at 116) showed only the transparent part, because Sapling state rewinds to the
    node's tip. This is correct and nothing is lost, but it shows a lagging node reports a
    lower balance.

### Item 7: packaging (ready to sign; not uploaded)
~/zecnero/wallet-release-staging/ (the old v0.1.0 files moved to v0.1.0/):
- zecnero-wallet-linux-x86_64, zecnero-wallet.exe (0.2.0, zecnero-wallet debd621)
- zecnero-wallet-gui-0.2.0-win64.zip: the exe (gui-parity 5815c5f), WebView2Loader.dll,
  sapling-spend.params, sapling-output.params (BLAKE2b-verified)
- Built with RUSTFLAGS remap ($HOME=/build first) and -ffile-prefix-map;
  check-no-build-paths.sh: "no build paths found". See SHA256SUMS there.

### SLIP-44: 8733 CONFIRMED (2026-09-24) and applied in the wallet
- `params::MAINNET_COIN_TYPE = 8733` (hardened 0x8000221D). BIP-44 `m/44'/8733'/0'/c/i`,
  ZIP-32 Sapling `m_Sapling/32'/8733'/0'`. Testnet and Regtest stay at 1.
- Test vector (independent pure-Python BIP-39/32/44, which also reproduces the Bitcoin
  testnet vector for coin 1): "abandon x11 about", m/44'/8733'/0'/0/0 ->
  N172JtzDXQpTWVg36MwgwznTcBEB5TRnAc1.
- The wallet no longer refuses Mainnet. The unshielded-coinbase opt-in is refused on Mainnet.
- **Still blocking Mainnet use** (zecnerod side, not the wallet):
  1. The Mainnet genesis is not set: `main-checkpoints.txt` height 0 is `ffff…`
     (`UNDECIDED_GENESIS_HASH`, `checkpoint/list.rs:29 TODO(zecnero): decide genesis`), so
     no Mainnet node can run yet.
  2. The Mainnet founder script is undecided (`testnet.rs:1351 TODO(zecnero)`).
  3. zecnerod's vendored `constants/mainnet.rs COIN_TYPE` is still 133. The node does not use
     it and the wallet overrides it, but it should be set to 8733 for consistency
     (zecnerod 9f2d000a6). The SLIP-44 registration PR upstream is not filed yet.
  4. No end-to-end run on Mainnet is possible until 1-2 are done. The Mainnet paths are
     covered by unit tests only.
- The 0.2.0 packages do NOT include this. It ships in the next release.

### 0.2.1 (2026-09-25)
- CLI double-clicked from Explorer now explains itself and waits for Enter
  (it used to print usage and exit 2, closing the console at once).
- `node_status().synced` / `is_synced`: reachable, right network, a tip and
  a connected peer (Regtest exempt); never verificationprogress.
- Release profile strips symbols (0.2.0's Windows CLI carried
  "_head__home_<user>_..." import-stub symbols).
- Tests: 27 unit + lock, regtest_e2e, regtest_shielded, regtest_reorg pass.

### Tests (exact commands)
```
cargo test                                                        # 22 unit + lock
cargo test --release --test regtest_e2e -- --ignored --nocapture       # transparent, node allows unshielded coinbase, wallet opts in
cargo test --release --test regtest_shielded -- --ignored --nocapture  # Mainnet rule ON: shield, z->z memo, z->t, t->z, restore, rescan
cargo test --release --test regtest_reorg -- --ignored --nocapture     # 3-block reorg under a shielded note
```

Sapling activation (item 3 precondition), zecnerod 33e177fd7:
- `zebra-chain/src/parameters/constants.rs:82` Testnet NU6 = Height(1); `:90` Mainnet NU6 = Height(1).
- `zebra-chain/src/parameters/network_upgrade.rs:104-127`: the activation lists hold only
  (0, Genesis) and (NU6, Nu6); `:335-345` `activation_height` falls forward, so Sapling
  (and Overwinter..NU5) activate at NU6's height 1.
- `zebra-chain/src/parameters/network/testnet.rs:417-444` `for_regtest`: overwinter defaults
  to 1, and sapling..nu6 default to it.
- Live Testnet node `getblockchaininfo.upgrades`: Sapling activationheight 1 (as all others).
Sapling params proposal: fetch sapling-spend.params and sapling-output.params (~51 MB), verified
against the BLAKE2b-512 hashes pinned in zcash_proofs 0.30 (`src/lib.rs:50-51`); reuse
~/.zcash-params if present and valid. Awaiting confirmation (download source: download.z.cash, or a
downloads.zecnero.org mirror, or bundled in the GUI zip).

## Estimate
Estimated 2026-09-24: about 5 hours. Done the same day.

## Progress
- [x] API.md v1 (early deliverable for the Tauri GUI), now v1.1 (additive only)
- [x] Library: BIP-39 24 words, BIP-44 m/44'/1'/0'/{0,1}/i, WIF import (zecnero-keygen format),
      Argon2id + XChaCha20-Poly1305 wallet file with atomic writes, loopback-only RPC with
      cookie auth, ZIP-317 fees, fee cap, v5 signing under branch 0x01524D5A
- [x] CLI: new, restore, import, addresses, balance, history, receive, send, sweep, status
- [x] Unit tests (19) + cross-process lock test
- [x] Testnet coinbase spendable per zecnerod 19a186671 (genesis-keyed, see below)
- [x] Exclusive wallet-file lock
- [x] Regtest end-to-end test against a real zecnerod: mine, mature, send, confirm, sweep,
      restore, imported-key spend
- [x] Linux release build
- [x] Windows build (x86_64-pc-windows-gnu, mingw cross). The .exe was run natively on this
      Windows host against the WSL regtest node and read a Linux-written wallet file.

## Exact commands
```sh
cd ~/zecnero/zecnero-wallet
cargo test                                   # 19 unit + 1 lock test; e2e is #[ignore]d
cargo clippy --all-targets
# Testnet policy against a running non-mining Testnet node:
ZWALLET_TESTNET_RPC=http://127.0.0.1:PORT ZWALLET_TESTNET_COOKIE=/path/.cookie \
  cargo test --release --test testnet_policy -- --ignored --nocapture
# End-to-end (starts its own ephemeral Regtest zecnerod on random 127.0.0.1 ports, no peers):
ZECNEROD_BIN=../zecnerod/target/release/zecnerod \
  cargo test --release --test regtest_e2e -- --ignored --nocapture
cargo build --release                        # target/release/zecnero-wallet
cargo build --release --target x86_64-pc-windows-gnu --bin zecnero-wallet
```
Last results (2026-09-24, after the coinbase/lock change): unit `19 passed; 0 failed`, lock
`1 passed`, e2e `1 passed; 0 failed` (24 s), clippy clean;
both builds OK. target/ is ~1 GB.

## CLI on a local Testnet node
Its cookie is not in zecnerod's default place, so pass it once (it is saved in the wallet):
```sh
zecnero-wallet --network testnet --rpc-url http://127.0.0.1:18732 \
  --cookie ~/.local/share/zecnero/.cookie new
```

## Consensus values (checked against zecnerod source)
- Branch ID 0x01524D5A: `zecnerod/vendor/zcash_protocol/src/consensus.rs` (BranchId::Nu6),
  `zebra-chain/src/parameters/network_upgrade.rs`. Regtest node reports
  `consensus.nextblock = "01524d5a"`; the wallet refuses a node that reports anything else.
- Prefixes: `vendor/zcash_protocol/src/constants/{mainnet,testnet,regtest}.rs`:
  N1 0x0BD3 / N3 0x0BD8 / nm 0x19C4 / n2 0x1959; WIF 0x80 / 0xEF.
- Coin type: Testnet/Regtest 1. Mainnet is still Zcash's 133 with
  `TODO(zecnero): decide the SLIP-44 coin type`, so the wallet refuses Mainnet.
- The vendored crate goes in through `[patch.crates-io]`. zcash_primitives is pinned
  `=0.30.0` and orchard `=0.15.3`: with 0.30.1 cargo quietly resolved upstream
  zcash_protocol 0.10.6 and dropped the patch, which would have signed under Zcash's branch.
  `params::check_linked_constants()` runs on every create/open and refuses to work if that
  happens again.

## Coinbase spending (updated after zecnerod 19a186671)
Zecnero keeps Zcash §7.1.2 on Mainnet: transparent coinbase can only be spent into a
shielded output. zecnerod 19a186671 sets `should_allow_unshielded_coinbase_spends`
to true for the default public Testnet (`zebra-chain/src/parameters/network/testnet.rs`).
zecnerod exposes that setting over no RPC (checked `zebra-rpc/src`), so the wallet
decides from the node's genesis hash, `getblockhash 0`:
- Testnet, genesis == `params::TESTNET_UNSHIELDED_COINBASE_GENESIS`
  (`004aa9ae10c69d42dfba2ecd1485aab0881109c73d49796336a5c976461df0a8`, zecnerod's
  `TESTNET_GENESIS_HASH`): mature coinbase is spendable.
- Any other genesis, or before the first sync: `coinbase_shield_only`, never selected.
- Regtest: follows `set_regtest_coinbase_spendable` (the node's config file value).
- Mainnet: refused entirely for now. When it is added it must stay shield-only.

**Resolved:** the final Testnet genesis is `004aa9ae…1df0a8` at zecnerod launch commit
`33e177fd741bbcb00892118b9bc480b399737d93`. That is the value pinned here. Checked against a
live, non-mining Testnet node (release binary sha256
`5811fe65dd993306fbb441ae6a337737f11e9e3baf0604af0811f36fe2fb681e`): `getblockhash 0`
matches and `transparent_coinbase_spendable() == true` after sync
(`tests/testnet_policy.rs`).

## Wallet file lock
`create`/`restore`/`open` take an exclusive `fs2` lock on `<wallet>.lock` and hold it for the
life of the `Wallet`. A second opener (GUI, CLI, same or another process) gets
`WalletInUse`. Tests: `storage::tests::lock_is_exclusive_and_released_on_drop`,
`wallet::tests::create_open_import_addresses`, `tests/lock.rs` (library holds it, CLI
process is refused, then succeeds after drop).

## Open risks
- The lock is advisory, via flock/LockFileEx. Copying the wallet file elsewhere and opening both
  copies is not prevented.
- Zeroize is best effort. Seed and keys are zeroized in our structs, but serde_json and
  secp256k1 make intermediate copies.
- History and address discovery use one RPC per address/tx. Fine on Testnet, slow for
  wallets with thousands of coinbase outputs.
- Testnet vs Regtest are told apart by the Regtest genesis hash, since zecnerod reports
  chain "test" for both.
