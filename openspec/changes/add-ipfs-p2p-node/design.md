# Design — pure-Rust IPFS/IPNS P2P node

## Architecture

```
CLI / repo commands
        │
        ▼
   IpfsBackend (trait)
        │
   ┌────┴─────────────┐
   ▼                  ▼
ExternalBackend    EmbeddedStore
(kubo CLI)         (blockstore + gateway + HTTP peers)
                        │ (feature p2p)
                        ▼
                   P2pNode
        ┌────────────┼────────────┐
        ▼            ▼            ▼
   libp2p swarm  Bitswap      Kademlia DHT
   (Noise/Yamux)  (1.2.0)    (provider/value)
        │            │            │
        └────────────┴────────────┘
                     │
          IPNS standard records (IpnsEntry)
                     │
          datastore: blocks / peerstore / routing / providers / ipns
```

## Module layout

- `src/ipfs/multiformats.rs` — CIDv0/v1, varint, base32/base58, peer ID.
- `src/ipfs/unixfs.rs` — dag-pb, UnixFS, chunker, directory/HAMTShard.
- `src/ipfs/node.rs` — `P2pNode` lifecycle, config, `IpfsBackend` impl.
- `src/ipfs/net/` — libp2p swarm setup, transport, identify/ping, peerstore.
- `src/ipfs/bitswap/` — protobuf wire, wantlist, ledger, client/server.
- `src/ipfs/dht/` — Kademlia protocol, routing table, lookups, providers.
- `src/ipfs/ipns_record.rs` — protobuf `IpnsEntry`, V1/V2 signatures,
  validity/sequence/TTL, publish/resolve, migration from legacy `ipns.json`.
- `src/ipfs/datastore.rs` — blocked/atomic persistence.

## Key decisions

1. **Reuse Rust `libp2p` crates** (`tcp`, `noise`, `yamux`, `identify`,
   `ping`, `kad`, опционально `relay`, `dcutr`, `autonat`) instead of
   implementing transport/muxer/DHT wire from scratch. Bitswap protocol logic
   реализуется отдельно поверх stream/request-response.
2. **Feature `p2p`** gated; offline/HTTP embedded and kubo integration remain
   default and small. New deps only pulled with `--features p2p`.
3. **Security defaults:** `network = "offline"`, `dht = "offline"`;
   `p2p` requires explicit `network = "p2p"` + bootstrap/listen; private
   allowlist mode rejects unknown PeerId; gateway remains loopback/Unix.
4. **Trust model unchanged:** Block CID verification and IPNS record
   signature/validity validation are mandatory; DHT provider records are only
   hints, repository index signatures/trusted_keys still decide trust.
5. **Migration:** local `ipns.json` stays readable in offline mode; on first
   p2p publish/resolve migrate records to standard `IpnsEntry` files with
   sequence conversion and backup.
6. **Runtime:** P2P node runs on dedicated Tokio runtime thread inside the
   sync CLI, with channels/timeouts; CLI commands remain sync.

## Risks

- NAT/relay/hole-punching: без relay/DCUtR часть узлов недоступна; для
  корпоративных сетей использовать private/allowlist и HTTP peers.
- Interop: IPNS CBOR/signature и dag-pb canonical ordering требуют
  официальных test vectors и kubo-проверки в CI.
- Resource usage: libp2p+tokio увеличивают бинарь и память; нужны лимиты
  соединений/сообщений и rate-limit.
- DHT spam/Sybil: публичная DHT не является trust anchor.
