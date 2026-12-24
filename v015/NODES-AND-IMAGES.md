# Nodes and public images in Zecmail Masquerade v0.1.5

## Choosing a node

Open **Node settings** on the welcome screen or go to Settings, select the connection and choose **Save and test**. Existing profiles keep their saved choice on upgrade. Wallet and Community use the same node. A local connection failure leaves local mode offline until you fix it or choose another mode.

| Fresh mainnet profile | Default | Requirements |
| --- | --- | --- |
| Windows x64 | Built-in full node | Set up a compatible x86-64 Linux distribution under WSL 2 first. Make it the default and use an ordinary Linux user. Zecmail does not install or convert WSL. |
| Linux x64 | Built-in full node | A non-root desktop session with a writable home directory |
| macOS Apple silicon and Intel | Built-in full node | Experimental native builds from pinned upstream source |
| Android ARM64 | Public | Internet access. Loopback on a phone refers to the phone itself. |
| Web wallet and Viewer | Public | Open a trusted HTML file and start the requested operation. Browser access depends on RPC cross-origin support. |

The desktop bundle contains Zecnero 1.0.1. It verifies the executable before use and keeps chain data in `~/.zecmail-node-v1` (the Linux user's home on WSL). Allow at least 20 GiB free for first launch and reserve more for growth. The RPC listener uses cookie authentication on 127.0.0.1:38732. No inbound internet port or router setup is required. A separately installed node on 8732 remains independent. Closing the application stops its managed services. An initial sync can take time. The wallet scan and community history each have their own progress.

If you already run a node, select your existing local or custom endpoint to avoid a second chain download. Public mode sends requests to rpc.zecnero.org. See [native RPC usage](zecnero-wallet-gui/docs/COMMUNITY-RPC.md) and [browser RPC usage](release-web/RPC-BUDGET.md).

## Sharing a public image

1. Unlock Community on a desktop. Keep bundled IPFS enabled and wait for peers. Existing disabled preferences stay disabled.
2. Add a picture to a public post. Wait until the content has been added to IPFS. Review the post and fee before confirming publication. No provider account or dedicated pinning server is required.
3. Keep Zecmail running with Community unlocked to serve your pictures. Readers can fetch and verify the image by its content identifier. Android and browser readers can use public gateways. Android publishing requires separately configured local Kubo. The Viewer is read-only.

A public post records the image reference on the chain. Image bytes travel over IPFS. Network reachability, peer discovery, gateway availability and the sender's uptime affect delivery. A remote peer may keep or reshare a copy even after you disconnect. Closing the app does not revoke a public image. A gateway can see the requested identifier and the requester's network address. This setting does not publish private mail or decide how mail attachments are sent.

[Zecnero operator guide](https://docs.zecnero.org/docs/node/operator-guide) · [IPFS persistence](https://docs.ipfs.tech/concepts/persistence/)
