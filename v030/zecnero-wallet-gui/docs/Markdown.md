# Markdown in ZecMail

Choose **Plain text**, **Markdown** or **Live preview** in the editor. Selecting
text and pressing a formatting button inserts Markdown into the draft. Live
preview keeps the source editable. On the review screen, check the encoded
length, number of memo parts and network fee produced by the wallet. Plain text
remains the default.

The **Markdown** switch in the mail and community headers changes how you
read messages on this device. Turn it off to show only the source in readers
and live previews. It does not change editing mode, signed bytes or fees.
The setting applies across windows sharing the same origin. A storage error
can make a change temporary. The control does not disable separate attachment
viewers or the community's ordinary gallery setting.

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

The lexer runs in a fresh dedicated worker with no DOM, wallet bridge or
command forwarding. Its only input is the display text without any attachment
envelope. The page accepts a limited tree of formatting data and rechecks
types, sizes, element names and URLs. The worker stops after one document.
This isolates JavaScript contexts within the WebView. It does not provide a
separate operating system security boundary. The blob worker inherits the
page's CSP. Common network and storage functions are also disabled before
the lexer starts. No user input is included in the worker program.

The reader limits input to 4,096 UTF-8 bytes, parser depth to 12 and the
formatting budget to 1,200 units. It runs up to two workers with 96 waiting
slots. Startup has a two-second timer, followed by a 300 ms parsing timer.
If a limit is exceeded or workers are unavailable, the reader keeps the
message legible as text. Device scheduling can delay timer callbacks.

The wallet never navigates to a link in a message. Select a supported HTTPS
link to review its destination, then use **Copy URL** if you trust it. You
decide whether to visit that URL in an external browser.
Compare the full ASCII destination with a trusted reference. Lookalike
warnings do not determine site reputation. The wallet and identity QR hints
are reminders to verify the address or fingerprint through another channel.
The app does not inspect QR codes embedded in arbitrary images.

In public posts, use `![caption](ipfs://CID)` with a ZecMail-compatible raw
CIDv1 image. Select **Load IPFS image** and confirm the displayed CID to use
your configured node or gateway. Requests may reveal your IP address and
interest in a particular image. This consent applies even when ordinary
community thumbnails load automatically. External image references and
private Markdown image references remain literal text. The Markdown renderer
does not upload attachments.

## Private attachments

Desktop and Android support Mainnet, Testnet and Regtest. Use a disposable
test profile. On Mainnet, mail requires HPKE consent for the current unlocked
wallet session. Private groups require separate consent each time their
dialog opens. Every upload and every fetch needs its own approval, including
a risk acknowledgement on Mainnet. Approval applies to the selected network
and to the current mail or group operation only.

### Small encrypted file

Choose a verified HPKE contact, enter a subject and message, then tap
**Small encrypted file**. In a private group, enter your message first.
Attach one UTF-8 text file up to 1,536 bytes, or choose a JPEG, PNG, WebP or
GIF up to 4 MiB to send a static thumbnail. The app scales it to at most
128 pixels on the longest edge, reducing it further to fit 1,536 bytes.
The recipient needs a compatible client. No IPFS node is required.

The complete attachment travels inside the signed HPKE letter or encrypted
group message. Mail has a 4,096-byte signed JSON limit, including the card,
subject and signature. Group bodies have a 4,096-byte limit including the
attachment. Shorten the message or remove the attachment if it does not fit.
Check the memo count and ZMR total when adding the file and in the final
send preview. A fee estimate may query the wallet node. It does not broadcast.

For this mode the line after `ZATT1` starts with `i1.`, followed by the
unpadded base64url encoding of the 32-byte key and authenticated block
described below. That line alone grants access. Keep it inside the encrypted
message. Opening it asks for confirmation and makes no IPFS request.

### IPFS · Kubo

Unlock Community and configure Kubo and a gateway. In mail, choose a contact
with a verified HPKE card. Enter a message, select **IPFS · Kubo**, choose
the file and confirm the upload. This option also works in encrypted groups.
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

Both modes use a new random 32-byte key and 24-byte nonce. The raw block
contains the nonce and XChaCha20-Poly1305 ciphertext with its 16-byte tag.
The authenticated context is `ZecMail/ZATT1/mainnet`, `ZecMail/ZATT1/testnet`
or `ZecMail/ZATT1/regtest`. The first encrypted byte selects an image (0)
or UTF-8 text (1). No original filename or public thumbnail is included.

Copies of the ciphertext may persist even after you remove a draft or
cancel a transaction. Nodes can observe request timing, size and your network
address. Anyone with a copy of the decrypted reference can retrieve and read
the file while it remains available. Avoid sharing raw signed message bodies.

## Offline checks

Run `node tools/build-markdown-source.cjs --check` to compare the bundled
lexer with the reviewed source and pinned hash. With Playwright installed,
run `node tools/markdown-isolation.cjs`, `node tools/markdown-preference.cjs`
and `node tools/link-safety.cjs` for the worker, timer, input separation,
display, QR and link review checks. The isolation fixture serves local scripts
under the configured CSP. Use a real WebView on each OS for final validation.

Run `node tools/markdown.test.cjs` with Playwright and Edge (Chromium on
other systems). All wallet and node calls use synthetic data, and browser
network access is disabled. The test covers signed-body formatting, link and
image handling, the mail fee and cancellation flow, attachment consent, a
public post and a reply. Run `cargo test community::media::sealed::tests`
from `src-tauri` to check private attachments, including a loopback-only
transport fixture. Run `node tools/inline-attachments.cjs` for offline touch
tests of small files, HPKE enforcement, budgets and consent in three languages.
