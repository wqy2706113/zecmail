# Privacy Model

## Community Alpha

All [five boards](../COMMUNITY.md#forum-boards) are public. A signed board tag and your social public key travel with each root post. People can connect posts across boards, including Midnight. Board filters run on this device. No server registration is required. The client stores the rules version as a local WebView preference shared by social identities using that WebView profile. Clearing it brings back the reminder. Acknowledgement makes no signature, transaction or network request.

Windows [image sharing](../IPFS.md) starts only after consent. The embedded node has its own persistent IPFS identity per network and profile. Other peers can associate your IP address, peer identity and requested or served CIDs. Viewing an image can cache and temporarily serve its blocks. Choosing **Save and share** keeps a public copy across restarts. Locking or closing stops the built-in node. A separately managed Kubo keeps its own lifecycle. Neither action removes copies from disk or from other users.

In [Zecnero mode](../CHAIN.md) the public incoming viewing key can be derived by anyone. A reader can identify the carrying transaction, event author, block time and all media identifiers. This includes likes, follows, deletions and profile links. No wallet viewing key is shared. The same community public key can correlate your posts across both modes. A wallet node can learn your IP, scan range and broadcast time. Removing a like leaves the original action readable. Private mail, bookmarks, reports, blocked keys and saved filters stay outside the public channel.

New community profiles use the wallet node for public chain history by default. The chain index is encrypted separately beside the social vault. Back up both files together. A local cache limit never guarantees erasure from other readers or the chain.

Public profiles, posts, image identifiers, reactions, replies, reposts, follows, unfollows and deletion requests are readable by relay operators and other clients. A relay observes the connection IP, times and signed history. No anonymity network is built in. Multiple relays increase availability and disclosure. Clients use the same social key for all configured relays on a network. A shared configuration folder means one community vault per network, even if you replace the wallet. Use separate configuration folders for separate people.

Social participation is optional. No relay is preselected. The first synchronization to a new relay can include previously deleted posts. A deletion marker hides content in cooperating clients. It cannot erase relay logs, caches, screenshots or pinned IPFS blocks. Uploading an image can make it public before publishing a post. Gateways see the requesting IP and CID. Automatic media fetching and personalized ranking are opt-in.

Local bookmarks, block lists, reports, filter terms, endpoint choices, social key and event log live inside the encrypted vault. Reports hide posts locally and never contact a moderator. The bounded **public media cache is plaintext** and can reveal viewing activity. The wallet recovery phrase cannot restore the social vault. Back up its encrypted file separately and retain its independent password.

Linking your public mail card or tip address makes the link observable. The mail action validates the card, shows the fingerprint and places the approved address in session storage just for the transition to Compose. It does not import a contact, send a message or publish a transaction. Text and images you choose to publish may themselves disclose sensitive details. No wallet key, seed, private contact list, private mail or tip receipt is part of the social wire format.

Public events have no confidentiality. ZMAIL1 has no forward secrecy. Compromised viewing material may expose past Orchard memos. Shielded payments cannot conceal every timing or network correlation.

## Messaging

ZecMail uses Orchard shielded transaction memos
to deliver signed message envelopes.

An Orchard viewing key may reveal legacy message contents. For HPKE mail,
the memo carries an encrypted envelope protected by a separate mail key.

## Local Storage

Wallet data, identities, contacts and outgoing messages
are stored locally. Sensitive records use encrypted storage.

A recovery phrase alone does not necessarily restore
contacts and the outgoing mail archive.

## Public Metadata

Transaction identifiers, fees, timing, block inclusion
and transaction structure may remain observable.

Confirmed blockchain records cannot generally be erased.

## Network Privacy

RPC providers and network infrastructure may observe
IP addresses and request timing.

ZecMail does not guarantee network anonymity.

## HPKE

The [native alpha.5 clients](../MASQUERADE.md#native-alpha5) can carry
`HPKE2.` envelopes inside ZMAIL1. On Mainnet the feature defaults to off.
Enable it in Mail privacy for one unlocked wallet session. Disabling the
feature or locking the wallet ends consent. Locking the HPKE inbox alone
keeps the session setting. Verify the full fingerprint independently and
choose **Require HPKE** when you need this protection.

HPKE mail has no forward secrecy. A compromised long-term mail key can
expose past messages. Keep the encrypted mail vault and separate password
safe. The wallet seed alone cannot recreate the mail key. Sending still
requires confirmation and costs real ZMR on Mainnet.

## Private groups and encrypted files

Mainnet [groups](../MASQUERADE.md#private-groups) require approval every
time the dialog opens. Members exchange cards and invitations manually.
Optional [encrypted relay sync](../RELAY.md#encrypted-group-delivery) requires
separate consent per dialog. IPs, opaque route IDs, sizes and times can
be correlated. Each device joins separately and sees new messages. Check
signing keys through another trusted channel. Clipboard tools and recipients
can retain copies. The encrypted MLS state is outside the wallet archive.
Avoid cloning a device state or restoring an old epoch to resume sending.

Every [private attachment](../Markdown.md#private-attachments) upload and
fetch requires separate consent. Uploading can leave persistent ciphertext
even if you cancel the message. IPFS peers can observe size, timing, CIDs
and network addresses. Anyone with the CID and key can read a retained copy.

## Threat Model

ZecMail cannot protect against compromised devices,
stolen recovery phrases or all traffic correlation attacks.
