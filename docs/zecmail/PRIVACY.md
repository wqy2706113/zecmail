# Privacy Model

## Messaging

ZecMail uses Orchard shielded transaction memos
to deliver signed message envelopes.

Confidentiality depends on the underlying Orchard
protocol and protection of the relevant wallet keys.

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

Experimental independent HPKE encryption exists in
the wallet core but is not active in ZMAIL1 transport.

This release does not guarantee forward secrecy.

## Threat Model

ZecMail cannot protect against compromised devices,
stolen recovery phrases or all traffic correlation attacks.
