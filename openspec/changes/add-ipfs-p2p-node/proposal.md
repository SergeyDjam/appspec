# Add pure-Rust IPFS/IPNS P2P node (ТЗ, backlog)

> **Статус:** backlog / не начато. Короткий путь для сети — интеграция с
> локальным kubo (`repo share`, pin + provide). Этот документ описывает
> полноценную in-process ноду на чистом Rust без внешнего `ipfs` binary.

## Why

Сейчас `appspec` как IPFS/IPNS-узел умеет:
- локальный blockstore (`EmbeddedStore`): CIDv1 raw/dag-pb, UnixFS,
  pin/gc, CARv1;
- локальные IPNS-записи и HTTP gateway (`/ipfs/<cid>`, `/ipns/<name>`,
  `/api/v0/name/resolve`, только loopback/Unix socket);
- opt-in HTTP peers allowlist (загрузка блоков `/ipfs/<cid>` с проверкой
  sha256 и IPNS resolve через `/api/v0/name/resolve`);
- Yggdrasil/Mycelium IPv6 overlay URL.

Этого недостаточно для полноценной ноды в публичной сети: нет libp2p,
Bitswap, Kademlia DHT, provider records и стандартных IPNS-записей.
Сейчас сетевой путь закрывается интеграцией с kubo (pin/provide), но для
автономного узла нужен собственный P2P-стек.

## Goals

1. **Multiformats/UnixFS hardening:** CIDv0/v1, base32/base58, dag-pb
   (File/Raw/Directory/Symlink/HAMTShard), chunker 256 KiB/raw-leaves,
   каноническая сериализация PBNode/PBLink и проверка CID.
2. **libp2p transport:** приватный identity key / PeerId, multiaddr,
   TCP + Noise XX (или TLS 1.3), yamux, multistream-select,
   identify `/ipfs/id/1.0.0` и ping `/ipfs/ping/1.0.0`.
3. **Bitswap 1.2.0:** wantlist (WantHave/WantBlock/cancel/priority),
   Block/BlockPresence, ledger/accounting, batching, лимиты, проверка
   CID/sha256 до записи в blockstore; клиент и сервер.
4. **Kademlia DHT `/ipfs/kad/1.0.0`:** routing table (256 k-buckets, k=20),
   FIND_NODE/GET_VALUE/PUT_VALUE/ADD_PROVIDER/GET_PROVIDERS, итеративные
   lookup, provider records + reprovide, value store для IPNS, режимы
   offline/client/server/private.
5. **Стандартный IPNS:** protobuf `IpnsEntry`, V1/V2 подписи
   (`ipns-signature:` + канонический CBOR), validity/sequence/TTL,
   publish `PUT_VALUE`, resolve `GET_VALUE`, merge rules, миграция текущих
   локальных записей.
6. **Datastore и lifecycle:** peerstore, routing table, provider queue,
   IPNS records, атомарные обновления, graceful shutdown.
7. **Безопасность и лимиты:** проверка блоков/записей, allowlist/private
   mode, rate limits, connection limits, loopback-only gateway/API.
8. **Интеграция:** feature-флаг `p2p`, `[ipfs] network = "p2p"`,
   `bootstrap`, `listen`, `dht`, `allow_peers`; `publish --ipns --pin-all`,
   `pull`, `resolve` работают без kubo и интероперабельны с kubo.

## Non-goals

- Замена kubo как universal daemon и полный набор его API.
- Публичный HTTP API/gateway без явного opt-in.
- Встраивание Tor/I2P daemon'ов (остаются внешними; см. overlay-план).
- Обязательная поддержка QUIC/WebTransport/WebRTC в первой версии.
- DHT-безопасность уровня анонимной сети: доверие к контенту держится на
  подписи `index.json`/`trusted_keys` и проверке CID.

## Requirements (observable)

- **P2P-1:** `appspec repo ipfs id --config ...` при `network = "p2p"`
  печатает PeerId и listen-адреса; два локальных узла устанавливают
  соединение и видят друг друга в peerstore.
- **P2P-2:** узел A отдаёт блок по запросу узла B через Bitswap без
  HTTP/gateway; повреждённый блок отклоняется с `sha256 mismatch`.
- **P2P-3:** после `repo publish --ipns --pin-all --config node-a.toml`
  провайдер index/pub-блока находится через DHT `GET_PROVIDERS`.
- **IPNS-1:** `repo resolve <k51…> --config node-b.toml` резолвит запись
  через DHT и возвращает CID; запись с плохой подписью/истёкшим validity
  отклоняется.
- **IPNS-2:** kubo `ipfs name resolve <k51…>` видит запись, опубликованную
  встроенной нодой (и наоборот) — интероп-тест с test vectors.
- **GC-1:** `repo ipfs gc` сохраняет pinned-замыкание и provider-записи.
- **SEC-1:** в `network = "offline"` и `dht = "offline"` нет исходящих
  сетевых соединений; private/allowlist отклоняет неразрешённых пиров.
- **CFG-1:** невалидные ключи `network/dht/listen/bootstrap` дают ошибку
  конфигурации с путём к `repo-server.toml`.

## Impact

- Новые модули: `src/ipfs/multiformats`, `unixfs`, `net/libp2p`,
  `bitswap`, `dht`, `ipns/record`, `node`, `datastore`.
- Расширение `IpfsBackend`/`StoredNode` и замена локального IPNS-формата
  на стандартный `IpnsEntry` (с миграцией).
- Новые зависимости (feature `p2p`): `libp2p`, `tokio`/`futures`, `cid`,
  `multihash`, `multibase`, `unsigned-varint`, `prost`/`quick-protobuf`,
  `serde_ipld_dagcbor`.
- Рост бинаря и усложнение статических musl-сборок; offline-сборка без
  feature `p2p` остаётся прежней.
- Существующие HTTP/embedded локальные режимы и короткий путь с kubo
  сохраняются как fallback.

## Acceptance criteria

- AC-1: два узла в одном процессе/на loopback обмениваются SIF-блоком
  через Bitswap; квитанции/лимиты/таймауты покрыты тестами.
- AC-2: Kademlia provider/value lookup проходит на 3+ локальных узлах;
  bootstrap/routing table переживают рестарт.
- AC-3: IPNS-запись проходит официальные test vectors и перекрёстный
  тест с kubo (если `ipfs` есть в PATH, иначе unit vectors).
- AC-4: private/allowlist режим не подключается к неразрешённым peer ID;
  offline не делает сетевых вызовов.
- AC-5: `cargo test --release --features p2p` и `cargo clippy
  --all-targets --features p2p -- -D warnings` зелёные; сборка без
  `p2p` не меняет поведение offline/HTTP режимов.

## Open decisions

1. Async boundary: отдельный Tokio runtime-поток внутри sync CLI vs
   постепенный перевод сетевых команд на async.
2. Datastore: файлы + flock vs `redb`/`sled` (проверить MSRV/musl/лицензии).
3. Порог входа: `libp2p` meta-crate целиком vs точечные крейты.
4. Объём первой сети: только `dht = "client"` + публикация через kubo
   fallback vs сразу `server`.
5. Поддержка QUIC/relay/DCUtR — в первой версии или отдельной фазой.

План: [`tasks.md`](tasks.md). Архитектура: [`design.md`](design.md).
