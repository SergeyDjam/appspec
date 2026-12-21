# Tasks — add-ipfs-p2p-node (backlog)

Фазы идут по порядку; каждая фаза закрывается только с зелёными тестами.
Статус: backlog, не начато.

## T0 — Multiformats / UnixFS hardening

- [ ] CIDv0/v1, base32/base58, multihash/multicodec, peer ID helpers (P2P-1).
- [ ] dag-pb canonical encode/decode, UnixFS File/Raw/Directory/HAMTShard,
      chunker 256 KiB / raw-leaves (P2P-2).
- [ ] Импорт CARv1 из kubo, проверка CID/sha256 всех блоков (P2P-2).
- [ ] Тест-векторы kubo для raw/dag-pb/directory; optional CI with `ipfs`.

## T1 — Standard IPNS records

- [ ] Protobuf `IpnsEntry` (V1/V2 signatures, value, validity, validityType,
      sequence, ttl, pubkey).
- [ ] Канонический CBOR V2 + `ipns-signature:` prefix; test vectors go-ipns.
- [ ] Merge rules (sequence, validity), verification, expiry/clock skew.
- [ ] Миграция локального `ipns.json` (backup + sequence).
- [ ] `repo resolve --trace` шаг `record-validate`.

## T2 — libp2p node transport

- [ ] Feature `p2p` + `libp2p` deps (tcp/noise/yamux/identify/ping/kad).
- [ ] Peer identity key (0600), peer ID, multiaddr parsing/validation.
- [ ] Swarm, connection manager, peerstore, bootstrap dialing (P2P-1).
- [ ] Dedicated Tokio runtime thread + sync bridge for CLI.
- [ ] Два локальных узла: connect, identify, ping, peerstore persistence.
- [ ] `repo ipfs id --config ...` показывает PeerId/listen/peers.

## T3 — Bitswap 1.2.0

- [ ] Protobuf framing, wantlist (WantHave/WantBlock/cancel/priority),
      Block/BlockPresence.
- [ ] Client: queue, batching, timeouts, multi-peer fetch, cancellation.
- [ ] Server: local blockstore lookup, ledger/accounting, лимиты.
- [ ] Валидация CID/sha256 до записи; тест corrupted block.
- [ ] `cat`/`pin`/`pull --from ipfs://` через Bitswap; два узла без HTTP.

## T4 — Kademlia DHT and providers

- [ ] Protocol `/ipfs/kad/1.0.0`: PING/FIND_NODE/GET_VALUE/PUT_VALUE/
      ADD_PROVIDER/GET_PROVIDERS.
- [ ] Routing table (256 k-buckets, k=20), refresh/eviction, persistence.
- [ ] Итеративные lookup peer/content/value (alpha, timeouts, disjoint paths).
- [ ] Provider manager: announce pinned roots after publish/pin (P2P-3),
      reprovide scheduler + TTL.
- [ ] Modes: offline/client/server; private/allowlist (SEC-1).
- [ ] 3 локальных узла: peer discovery + provider lookup + restart.

## T5 — IPNS over DHT

- [ ] `name_publish` → `PUT_VALUE /ipns/<peerid>` + periodic republish.
- [ ] `name_resolve` → local cache → `GET_VALUE` → verify → fallback
      DNSLink/gateway.
- [ ] `repo publish --ipns --pin-all` и `pull --from ipns://` без kubo
      (IPNS-1).
- [ ] Interop test with kubo/or test vectors (IPNS-2).

## T6 — Security, config, API, metrics

- [ ] `[ipfs] network = "p2p"`, `dht`, `listen`, `bootstrap`, `allow_peers`;
      validation with path to `repo-server.toml` (CFG-1).
- [ ] Resource limits: connections, streams, message size, per-peer rate.
- [ ] Запрет публичного gateway/API по умолчанию; loopback/Unix only.
- [ ] Metrics/status: peers, bitswap blocks/bytes, dht latency, providers,
      ipns publish/resolve; `repo ipfs id --json`.
- [ ] GC сохраняет pinned closure/provider queue (GC-1).

## T7 — Packaging and release gates

- [ ] `cargo test --release --features p2p`, clippy `-D warnings`.
- [ ] Offline build/size baseline without `p2p`; release artifacts matrix
      (glibc/musl) updated or documented.
- [ ] Docs: `docs/repo.md`, `docs/repo-config.md`, `docs/troubleshooting.md`,
      `docs/roadmap.md`; ADR/backlog status updated.
- [ ] Optional nightly interop CI with kubo (`ipfs` binary).
