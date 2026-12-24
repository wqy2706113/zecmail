# Where the payment goes

Before approval, the wallet displays the actual network fee and total for the current transaction. A network fee has no fixed recipient address. The app does not collect it. A preview does not broadcast a transaction.

| Action | Value sent to an address | Project service fee |
| --- | --- | --- |
| Send mail, including attachments | 54 zats per memo fragment to the recipient shown in the preview | 0 |
| Publish a post or reply | Zero-value public memo outputs. Expand the memo addresses to inspect them. | 0 |
| Reserve a pin | Zero-value reservation. Funding or splitting an input may involve a separate transaction. | 0 at reservation |
| Pay for a pin or a replacement | The quoted service fee goes to the fixed Zecmail project treasury. Any compensation goes separately to the displayed previous beneficiary. | The amount on the final quote, after any verified discount |

One ZMR equals 100,000,000 zats. The native apps support pins, with an undiscounted six-hour price of 2 ZMR for the whole community or 0.2 ZMR for a board. Confirm each step separately. The browser wallet supports mail and reading the community. The standalone viewer only reads.

The [developer-controlled project treasury](zecnero-wallet-gui/src-tauri/src/community/official_treasury.txt) is fixed in this build. It is separate from Zecnero network fees. Compare the full address on screen before paying.

```text
nu19jw7h5gwg85jdyeeky0g576gc0778zqhelkyumdjy0vexv83ama9a30sdfegerz78delxqgsv2tq4fyjefaxasy0e2yazlrpkvtrtpvn
```

The wallet checks the quoted amounts and recipients before broadcasting. Mainnet payments spend real ZMR. A signed build identifies the issuer and does not constitute an audit.
