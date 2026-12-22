# Shielded ZMR tips

## Receiving a tip

To accept tips, copy a unified address with an Orchard receiver from **Wallet → Receive** for your current network. Open **Community → Profile → Edit profile** and paste the address into the optional public tip field. Inspect the disclosure before publishing.

Publishing links that address to your social key. Anyone can copy an address into a different profile. The social signature authenticates the profile author. Control of the destination needs independent verification. Clearing the field later cannot retract copies held by other people or relays. Leave the field empty to avoid publishing this link.

## Sending a tip

1. Select **Tip ZMR** on a post or profile. Verify the network and full destination.
2. Choose 0.01, 0.1 or 1 ZMR, or type a positive decimal with at most eight fractional digits. Select **Review tip**. The wallet checks the address, sync state, shielded funds and fee. A missing balance means the wallet has insufficient scan data to show one.
3. Check the amount, network fee and total. Cancel to discard the preview. To authorize payment, tick the verification box and explicitly select **Confirm and broadcast**. A payment cannot be reversed.
4. Keep the dialog open to follow inclusion. On this page, reopening the same address also retrieves the last result. After leaving Community, open **Wallet → History** and select **TXID** on a row to compare the full transaction ID. The app does not save a separate tip ledger.

| State | Meaning |
| --- | --- |
| Awaiting approval | A wallet preview exists. No approval has been given. |
| Signing and broadcasting | The user authorized a single preview ID. |
| Broadcast | The wallet obtained the expected transaction ID from its node. |
| Confirmed | Wallet history reports a mined height and at least one confirmation for that exact ID. Finality can change after a chain reorganization. |
| Failed | The preview was rejected or the wallet reported a definitive pre-broadcast error. |
| Result uncertain | The outcome could not be established. Check wallet history and allow the wallet to sync before considering another payment. |

A timeout does not prove failure. The wallet saves an authorized transaction before contacting its node. Existing wallet synchronization may rebroadcast those same signed bytes. The Community UI never creates a replacement or retries confirmation automatically. The dialog reads the wallet's recent history window of 500 entries. Missing or pending entries never count as confirmation.

## Privacy and implementation

The UI uses `wallet_overview`, `send_preview`, `send_cancel`, `send_confirm` and `wallet_history`. It passes the decimal amount as text to the existing wallet library. The optional `tip` flag defaults to false for backward compatibility. With that flag the Rust command requires shielded inputs, a network-matching unified destination with an Orchard receiver, an explicit amount and no memo. The wallet applies its active network and pool rules. No transparent balance fallback is offered.

The confirmation sends only the preview ID to the wallet command. Transaction IDs stay in the wallet and the current local page. No receipt, payer identifier, amount or post reference is sent to a community relay. Observers of payment timing or network traffic can still correlate activity. Using a public destination may associate multiple profiles or other published identifiers.

## Offline checks

From the repository root, run these commands with the sibling wallet dependencies described in the build guide.

```powershell
node --test tools/community-tip.test.cjs
cargo test --manifest-path src-tauri/Cargo.toml --locked tip
```

The JavaScript tests use scripted IPC responses. The Rust tests use a disposable offline wallet for address validation and a cancelled synthetic preview for the confirmation guard. They do not demonstrate a funded on-chain transfer or a live confirmation. No real assets are required.
