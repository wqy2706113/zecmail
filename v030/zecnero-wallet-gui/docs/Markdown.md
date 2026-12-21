# Markdown in ZecMail

Choose **Plain text**, **Markdown** or **Live preview** in the editor. Selecting
text and pressing a formatting button inserts Markdown into the draft. Live
preview keeps the source editable. On the review screen, check the encoded
length, number of memo parts and network fee produced by the wallet. Plain text
remains the default.

## Signed message bodies

| Format | Signed UTF-8 prefix | Content |
| --- | --- | --- |
| Plain | None | Original body |
| Markdown | `ZMD1` followed by LF | Markdown source |
| Escaped plain | `ZPL1` followed by LF | Plain text beginning with a reserved prefix |

These five-byte prefixes are part of the signed message. A board marker, when
used, precedes the format prefix. Older clients can read the literal Markdown
source. The new reader decodes only the first prefix. A pre-existing message
that begins with one of these exact reserved lines could be interpreted as
formatted text. The signed record is unchanged.

## Rendering and network access

The shared reader takes tokens from the bundled Marked 17.0.5 lexer, licensed
in `ui/vendor/marked-LICENSE.md`. It builds a small set of DOM elements locally.
HTML remains text. Large or deeply nested content falls back to plain text.
Code fences labelled JS, TypeScript, Rust, Python or JSON receive simple token
highlighting.

The wallet never navigates to a link in a message. Select a supported HTTPS
link to review its destination, then use **Copy URL** if you trust it. You
decide whether to visit that URL in an external browser.

In public posts, use `![caption](ipfs://CID)` with a ZecMail-compatible raw
CIDv1 image. Select **Load IPFS image** and confirm the displayed CID to use
your configured node or gateway. Requests may reveal your IP address and
interest in a particular image. This consent applies even when ordinary
community thumbnails load automatically. External image references and
private Markdown image references remain literal text. The Markdown renderer
does not upload attachments.

## Private attachments on Testnet and Regtest

Unlock Community first and configure its Kubo node and gateway. In mail,
choose a contact with a verified HPKE card. Enter a message, select
**Encrypted attachment**, choose the file and confirm the upload. The same
control is available to editors configured for encrypted group messages.
You can attach one image (JPEG, PNG, WebP or GIF, up to 4 MiB input) or one
UTF-8 text file up to 64 KiB. Images are decoded and re-encoded to remove
metadata. The encrypted IPFS block must fit in 1 MiB. A reader must approve
the CID request before fetching anything.

The signed, encrypted body has a `ZATT1` line followed by a line containing
the raw CIDv1, a dot and a 64-digit lowercase hex key. Both lines end with LF.
The remaining text uses the format above. This reference adds 131 bytes to
the message before outer encoding. The app checks the CID and authenticates
the ciphertext before interpreting the payload. Public posts and legacy mail
cannot activate this viewer.

Each upload uses a new random 32-byte key and 24-byte nonce. The raw block
contains the nonce and XChaCha20-Poly1305 ciphertext with its 16-byte tag.
The authenticated context is `ZecMail/ZATT1/regtest` or
`ZecMail/ZATT1/testnet`. The first encrypted byte selects an image (0)
or UTF-8 text (1). No original filename or public thumbnail is included.

Copies of the ciphertext may persist even after you remove a draft or
cancel a transaction. Nodes can observe request timing, size and your network
address. Anyone with a copy of the decrypted reference can retrieve and read
the file while it remains available. Avoid sharing raw signed message bodies.

## Offline checks

Run `node tools/markdown.test.cjs` with Playwright and Edge (Chromium on
other systems). All wallet and node calls use synthetic data, and browser
network access is disabled. The test covers signed-body formatting, link and
image handling, the mail fee and cancellation flow, attachment consent, a
public post and a reply. Run `cargo test community::media::sealed::tests`
from `src-tauri` to check private attachments, including a loopback-only
transport fixture.
