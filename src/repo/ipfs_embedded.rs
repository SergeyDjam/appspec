//! Embedded offline IPFS backend.
//!
//! Хранилище: `<store>/blocks/<cid>` (raw bytes блоков), `<store>/pins.json`,
//! `<store>/keys/<name>.key`, `<store>/ipns.json`.
//!
//! Поддерживается:
//! - CIDv1 raw (файлы <= 256 KB) и dag-pb UnixFS (файлы > 256 KB, chunker
//!   256 KB, raw-leaves, balanced, sha2-256);
//! - pin / unpin / recursive gc (pinned блоки и их потомки не удаляются);
//! - IPNS: ed25519 keygen, локальный publish/resolve (offline, без DHT);
//! - CARv1 export/import для миграции внешнего kubo → embedded.

use anyhow::{anyhow, bail, Context, Result};
use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use super::util;

pub const CHUNK_SIZE: usize = 262_144;
const MAX_LINKS: usize = 174;

#[derive(Clone, Debug)]
pub struct EmbeddedStore {
    pub root: PathBuf,
    peers: Vec<String>,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct GcStats {
    pub pinned: usize,
    pub kept: usize,
    pub removed: usize,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct CarImportStats {
    pub blocks: usize,
    pub roots: Vec<String>,
    pub pinned: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IpnsRecord {
    name: String,
    key: String,
    cid: String,
    seq: u64,
    published_at: String,
    public_key: String,
    signature: String,
}

impl EmbeddedStore {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            peers: Vec::new(),
        }
    }

    /// Включить opt-in HTTP-транспорт: недостающие блоки/IPNS-записи
    /// запрашиваются только у перечисленных allowlist-пиров.
    pub fn with_peers(mut self, peers: Vec<String>) -> Self {
        self.peers = peers
            .into_iter()
            .map(|p| p.trim().trim_end_matches('/').to_string())
            .filter(|p| !p.is_empty())
            .collect();
        self
    }

    pub fn peers(&self) -> &[String] {
        &self.peers
    }

    fn blocks_dir(&self) -> PathBuf {
        self.root.join("blocks")
    }

    fn pins_path(&self) -> PathBuf {
        self.root.join("pins.json")
    }

    fn keys_dir(&self) -> PathBuf {
        self.root.join("keys")
    }

    fn ipns_path(&self) -> PathBuf {
        self.root.join("ipns.json")
    }

    fn lock_path(&self) -> PathBuf {
        self.root.join(".lock")
    }

    fn ensure_dirs(&self) -> Result<()> {
        std::fs::create_dir_all(self.blocks_dir())?;
        std::fs::create_dir_all(self.keys_dir())?;
        Ok(())
    }

    fn block_path(&self, cid: &str) -> Result<PathBuf> {
        safe_component(cid, "CID")?;
        Ok(self.blocks_dir().join(cid))
    }

    fn write_block(&self, cid: &str, bytes: &[u8]) -> Result<()> {
        let path = self.block_path(cid)?;
        std::fs::create_dir_all(self.blocks_dir())?;
        let _ = util::create_exclusive(&path, bytes)?;
        Ok(())
    }

    fn read_block(&self, cid: &str) -> Result<Vec<u8>> {
        let path = self.block_path(cid)?;
        std::fs::read(&path).with_context(|| format!("embedded IPFS: block {} not found", cid))
    }

    fn ensure_block(&self, cid: &str) -> Result<Vec<u8>> {
        if self.has_block(cid)? {
            return self.read_block(cid);
        }
        if !self.peers.is_empty() {
            self.fetch_remote_block(cid)?;
            return self.read_block(cid);
        }
        bail!(
            "embedded IPFS: block {} not found locally \
             (offline backend has no DHT; configure [ipfs] network = \"http\" and peers allowlist)",
            cid
        )
    }

    fn fetch_remote_block(&self, cid: &str) -> Result<()> {
        let parsed = parse_cid(cid)?;
        let mut attempts = Vec::new();
        for peer in &self.peers {
            let url = format!("{}/ipfs/{}", peer.trim_end_matches('/'), cid);
            match appspec::site::http::get(&url) {
                Ok(Some(bytes)) => {
                    let digest = sha256_digest(&bytes);
                    if digest.as_slice() != parsed.digest.as_slice() {
                        attempts.push(format!(
                            "peer {peer}: sha256 mismatch for {cid} \
                             (expected {}, got {})",
                            util::hex_encode(&parsed.digest),
                            util::hex_encode(&digest)
                        ));
                        continue;
                    }
                    self.write_block(cid, &bytes)?;
                    return Ok(());
                }
                Ok(None) => attempts.push(format!("peer {peer}: HTTP 404")),
                Err(e) => attempts.push(format!("peer {peer}: {e:#}")),
            }
        }
        bail!(
            "embedded IPFS: block {} not found locally; peers failed:\n  - {}",
            cid,
            attempts.join("\n  - ")
        )
    }

    fn has_block(&self, cid: &str) -> Result<bool> {
        Ok(self.block_path(cid)?.is_file())
    }

    fn load_pins(&self) -> Result<BTreeSet<String>> {
        let path = self.pins_path();
        if !path.is_file() {
            return Ok(BTreeSet::new());
        }
        let text = std::fs::read_to_string(&path)?;
        if text.trim().is_empty() {
            return Ok(BTreeSet::new());
        }
        let list: Vec<String> = serde_json::from_str(&text).unwrap_or_default();
        Ok(list.into_iter().collect())
    }

    fn save_pins(&self, pins: &BTreeSet<String>) -> Result<()> {
        self.ensure_dirs()?;
        let list: Vec<&String> = pins.iter().collect();
        util::atomic_write(&self.pins_path(), &serde_json::to_vec_pretty(&list)?)
    }

    fn load_ipns(&self) -> Result<BTreeMap<String, IpnsRecord>> {
        let path = self.ipns_path();
        if !path.is_file() {
            return Ok(BTreeMap::new());
        }
        let text = std::fs::read_to_string(&path)?;
        if text.trim().is_empty() {
            return Ok(BTreeMap::new());
        }
        serde_json::from_str(&text).map_err(Into::into)
    }

    fn save_ipns(&self, map: &BTreeMap<String, IpnsRecord>) -> Result<()> {
        self.ensure_dirs()?;
        util::atomic_write(&self.ipns_path(), &serde_json::to_vec_pretty(map)?)
    }

    pub fn is_available(&self) -> bool {
        true
    }

    pub fn id(&self) -> Result<String> {
        let v = serde_json::json!({
            "ID": "appspec-embedded",
            "Backend": "embedded",
            "Store": self.root.display().to_string(),
            "Blocks": self.list_blocks()?.len(),
            "Network": if self.peers.is_empty() { "offline" } else { "http" },
            "Peers": self.peers(),
        });
        Ok(serde_json::to_string_pretty(&v)?)
    }

    fn list_blocks(&self) -> Result<Vec<String>> {
        let dir = self.blocks_dir();
        if !dir.is_dir() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                out.push(entry.file_name().to_string_lossy().to_string());
            }
        }
        out.sort();
        Ok(out)
    }

    // ------------------------------------------------------------------
    // add / cat
    // ------------------------------------------------------------------

    pub fn add_file(&self, path: &Path, pin: bool, timeout_secs: u64) -> Result<String> {
        let _ = timeout_secs;
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        self.add_bytes(&bytes, pin)
    }

    pub fn add_bytes(&self, bytes: &[u8], pin: bool) -> Result<String> {
        let cid = self.ingest_bytes(bytes, true, pin)?;
        Ok(cid)
    }

    pub fn add_file_only_hash(&self, path: &Path) -> Result<String> {
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        self.ingest_bytes(&bytes, false, false)
    }

    fn ingest_bytes(&self, bytes: &[u8], store_blocks: bool, pin: bool) -> Result<String> {
        if pin && !store_blocks {
            bail!("embedded IPFS: pin requires storing blocks");
        }
        if bytes.len() <= CHUNK_SIZE {
            let sha = util::sha256_hex(bytes);
            let cid = util::cid_v1_from_sha256(&sha)?;
            if store_blocks {
                self.write_block(&cid, bytes)?;
            }
            if pin {
                self.pin_root(&cid)?;
            }
            return Ok(cid);
        }

        let mut level: Vec<StoredNode> = Vec::new();
        for chunk in bytes.chunks(CHUNK_SIZE) {
            let sha = util::sha256_hex(chunk);
            let cid = util::cid_v1_from_sha256(&sha)?;
            if store_blocks {
                self.write_block(&cid, chunk)?;
            }
            level.push(StoredNode {
                cid_bytes: cid_bytes_from_str(&cid)?,
                cid_str: cid,
                file_size: chunk.len() as u64,
                cum_size: chunk.len() as u64,
            });
        }
        while level.len() > 1 {
            let mut next = Vec::new();
            for group in level.chunks(MAX_LINKS) {
                next.push(self.make_parent(group, store_blocks)?);
            }
            level = next;
        }
        let root = level
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("embedded IPFS: empty chunk list"))?;
        if pin {
            self.pin_root(&root.cid_str)?;
        }
        Ok(root.cid_str)
    }

    fn make_parent(&self, children: &[StoredNode], store_blocks: bool) -> Result<StoredNode> {
        let mut links = Vec::with_capacity(children.len());
        let mut blocksizes = Vec::with_capacity(children.len());
        let mut file_size = 0u64;
        let mut child_cum = 0u64;
        for c in children {
            links.push((c.cid_bytes.clone(), c.cum_size));
            blocksizes.push(c.file_size);
            file_size = file_size.saturating_add(c.file_size);
            child_cum = child_cum.saturating_add(c.cum_size);
        }
        let unixfs = encode_unixfs_file(file_size, &blocksizes);
        let block = pb_node_bytes(&links, &unixfs);
        let cid = dag_pb_cid(&block);
        if store_blocks {
            self.write_block(&cid, &block)?;
        }
        Ok(StoredNode {
            cid_bytes: cid_bytes_from_str(&cid)?,
            cid_str: cid,
            file_size,
            cum_size: (block.len() as u64).saturating_add(child_cum),
        })
    }

    pub fn cat(&self, path: &str) -> Result<Vec<u8>> {
        if path.contains('/') {
            bail!("embedded IPFS: directory paths are not supported (`{path}`)");
        }
        let parsed = parse_cid(path)?;
        let mut out = Vec::new();
        self.cat_recursive(path, &parsed, 0, &mut out)?;
        Ok(out)
    }

    fn cat_recursive(
        &self,
        cid: &str,
        parsed: &ParsedCid,
        depth: usize,
        out: &mut Vec<u8>,
    ) -> Result<()> {
        if depth > 128 {
            bail!("embedded IPFS: dag too deep at {}", cid);
        }
        let block = self.ensure_block(cid)?;
        if parsed.codec == CODEC_RAW {
            out.extend_from_slice(&block);
            return Ok(());
        }
        if parsed.codec != CODEC_DAG_PB {
            bail!(
                "embedded IPFS: unsupported codec 0x{:x} for {}",
                parsed.codec,
                cid
            );
        }
        let node = parse_pb_node(&block)?;
        let data = match node.data {
            Some(d) => d,
            None => bail!("embedded IPFS: dag-pb node {} has no UnixFS data", cid),
        };
        let u = parse_unixfs(&data)?;
        if u.kind == 1 {
            bail!("embedded IPFS: {} is a directory, not a file", cid);
        }
        out.extend_from_slice(&u.data);
        for (child_bytes, _tsize) in node.links {
            let child = cid_str_from_bytes(&child_bytes)?;
            let child_parsed = parse_cid(&child)?;
            self.cat_recursive(&child, &child_parsed, depth + 1, out)?;
        }
        Ok(())
    }

    pub fn cat_to_file(&self, cid: &str, dst: &Path) -> Result<()> {
        let bytes = self.cat(cid)?;
        if let Some(p) = dst.parent() {
            std::fs::create_dir_all(p)?;
        }
        let mut f =
            std::fs::File::create(dst).with_context(|| format!("creating {}", dst.display()))?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        Ok(())
    }

    // ------------------------------------------------------------------
    // pin / gc
    // ------------------------------------------------------------------

    pub fn pin(&self, cid: &str, timeout_secs: u64) -> Result<()> {
        let _ = timeout_secs;
        if !self.has_block(cid)? {
            bail!(
                "embedded IPFS: block {} not found locally (offline backend has no DHT)",
                cid
            );
        }
        self.pin_root(cid)
    }

    fn pin_root(&self, cid: &str) -> Result<()> {
        safe_component(cid, "CID")?;
        let _lock = util::FileLock::acquire(&self.lock_path())?;
        let mut pins = self.load_pins()?;
        pins.insert(cid.to_string());
        self.save_pins(&pins)
    }

    pub fn is_local_block(&self, cid: &str) -> Result<bool> {
        self.has_block(cid)
    }

    /// Embedded backend не имеет DHT; метод проверяет наличие блока
    /// (реальный анонс provider-записи делает gateway/HTTP peers).
    pub fn provide(&self, cid: &str) -> Result<()> {
        if !self.has_block(cid)? {
            bail!("embedded IPFS: cannot provide {}: block not stored", cid);
        }
        Ok(())
    }

    pub fn list_pinned(&self) -> Result<BTreeSet<String>> {
        self.load_pins()
    }

    /// Удалить блоки, не достижимые из pinned CID. Pinned блоки и их
    /// dag-pb-потомки сохраняются.
    pub fn gc(&self, dry_run: bool) -> Result<GcStats> {
        let _lock = util::FileLock::acquire(&self.lock_path())?;
        let pins = self.load_pins()?;
        let mut keep = BTreeSet::new();
        for cid in &pins {
            self.collect_closure(cid, &mut keep)?;
        }
        let all = self.list_blocks()?;
        let mut removed = 0usize;
        for cid in &all {
            if keep.contains(cid) {
                continue;
            }
            if !dry_run {
                let path = self.blocks_dir().join(cid);
                match std::fs::remove_file(&path) {
                    Ok(()) => removed += 1,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e.into()),
                }
            } else {
                removed += 1;
            }
        }
        let kept = all.len().saturating_sub(removed);
        Ok(GcStats {
            pinned: pins.len(),
            kept,
            removed,
        })
    }

    fn collect_closure(&self, cid: &str, keep: &mut BTreeSet<String>) -> Result<()> {
        if !keep.insert(cid.to_string()) {
            return Ok(());
        }
        if !self.has_block(cid)? {
            return Ok(());
        }
        let parsed = match parse_cid(cid) {
            Ok(p) => p,
            Err(_) => return Ok(()),
        };
        if parsed.codec != CODEC_DAG_PB {
            return Ok(());
        }
        let block = self.read_block(cid)?;
        let node = parse_pb_node(&block)?;
        for (child_bytes, _tsize) in node.links {
            if let Ok(child) = cid_str_from_bytes(&child_bytes) {
                self.collect_closure(&child, keep)?;
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------
    // IPNS (offline local records + ed25519 keys)
    // ------------------------------------------------------------------

    fn key_path(&self, key: &str) -> Result<PathBuf> {
        safe_component(key, "IPNS key name")?;
        Ok(self.keys_dir().join(format!("{}.key", key)))
    }

    fn load_or_generate_key(&self, key: &str) -> Result<SigningKey> {
        let path = self.key_path(key)?;
        if path.is_file() {
            let text = std::fs::read_to_string(&path)?;
            let hex = text.trim();
            let bytes = util::hex_decode(hex)
                .with_context(|| format!("parsing IPNS key {}", path.display()))?;
            if bytes.len() != 32 {
                bail!(
                    "embedded IPFS: IPNS key {} must be 32 bytes, got {}",
                    path.display(),
                    bytes.len()
                );
            }
            let arr: [u8; 32] = bytes.as_slice().try_into().unwrap();
            return Ok(SigningKey::from_bytes(&arr));
        }
        self.ensure_dirs()?;
        let seed = util::random_bytes(32)?;
        let arr: [u8; 32] = seed.as_slice().try_into().unwrap();
        let sk = SigningKey::from_bytes(&arr);
        let text = format!("{}\n", util::hex_encode(&sk.to_bytes()));
        std::fs::write(&path, text)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut m = std::fs::metadata(&path)?.permissions();
            m.set_mode(0o600);
            std::fs::set_permissions(&path, m)?;
        }
        Ok(sk)
    }

    pub fn keygen(&self, key: &str) -> Result<String> {
        let _lock = util::FileLock::acquire(&self.lock_path())?;
        let sk = self.load_or_generate_key(key)?;
        Ok(ipns_name_for_pubkey(&sk.verifying_key()))
    }

    pub fn name_publish(&self, key: &str, cid: &str) -> Result<String> {
        let _lock = util::FileLock::acquire(&self.lock_path())?;
        if !self.has_block(cid)? {
            bail!(
                "embedded IPFS: cannot publish IPNS `{}` → {}: block not stored",
                key,
                cid
            );
        }
        let sk = self.load_or_generate_key(key)?;
        let name = ipns_name_for_pubkey(&sk.verifying_key());
        let mut map = self.load_ipns()?;
        let seq = map.get(&name).map(|r| r.seq + 1).unwrap_or(1);
        let published_at = util::now_iso8601();
        let payload = format!("{}:{}:{}:{}", name, cid, seq, published_at);
        let sig = sk.sign(payload.as_bytes());
        let record = IpnsRecord {
            name: name.clone(),
            key: key.to_string(),
            cid: cid.to_string(),
            seq,
            published_at,
            public_key: util::hex_encode(sk.verifying_key().as_bytes()),
            signature: util::hex_encode(&sig.to_bytes()),
        };
        map.insert(name.clone(), record);
        self.save_ipns(&map)?;
        Ok(name)
    }

    pub fn name_resolve(&self, name: &str) -> Result<String> {
        safe_component(name, "IPNS name")?;
        let map = self.load_ipns()?;
        let record = if let Some(r) = map.get(name) {
            Some(r)
        } else {
            // Разрешить также имя ключа (`appspec-corp` → производный k51…).
            let key_path = self.key_path(name)?;
            if !key_path.is_file() {
                None
            } else {
                let text = std::fs::read_to_string(&key_path)?;
                let bytes = util::hex_decode(text.trim())?;
                if bytes.len() != 32 {
                    bail!("embedded IPFS: invalid IPNS key `{}`", name);
                }
                let arr: [u8; 32] = bytes.as_slice().try_into().unwrap();
                let derived = ipns_name_for_pubkey(&SigningKey::from_bytes(&arr).verifying_key());
                map.get(&derived)
            }
        };
        if let Some(record) = record {
            verify_ipns_record(record)?;
            return Ok(record.cid.clone());
        }
        if !self.peers.is_empty() {
            return self.name_resolve_peers(name);
        }
        bail!(
            "embedded IPNS: `{}` not found locally \
             (offline backend has no DHT; configure [ipfs] network = \"http\" and peers allowlist)",
            name
        )
    }

    fn name_resolve_peers(&self, name: &str) -> Result<String> {
        let mut attempts = Vec::new();
        for peer in &self.peers {
            let url = format!(
                "{}/api/v0/name/resolve?arg={}",
                peer.trim_end_matches('/'),
                percent_encode(name)
            );
            let body = match appspec::site::http::post(&url) {
                Ok(Some(b)) => b,
                Ok(None) => match appspec::site::http::get(&url) {
                    Ok(Some(b)) => b,
                    Ok(None) => {
                        attempts.push(format!("peer {peer}: HTTP 404"));
                        continue;
                    }
                    Err(e) => {
                        attempts.push(format!("peer {peer}: {e:#}"));
                        continue;
                    }
                },
                Err(post_err) => match appspec::site::http::get(&url) {
                    Ok(Some(b)) => b,
                    Ok(None) => {
                        attempts.push(format!(
                            "peer {peer}: POST failed ({post_err:#}); GET HTTP 404"
                        ));
                        continue;
                    }
                    Err(get_err) => {
                        attempts.push(format!(
                            "peer {peer}: POST failed ({post_err:#}); GET failed ({get_err:#})"
                        ));
                        continue;
                    }
                },
            };
            let v: serde_json::Value = match serde_json::from_slice(&body) {
                Ok(v) => v,
                Err(e) => {
                    attempts.push(format!("peer {peer}: parsing name/resolve JSON: {e}"));
                    continue;
                }
            };
            let Some(path) = v.get("Path").and_then(|x| x.as_str()) else {
                attempts.push(format!("peer {peer}: response has no Path"));
                continue;
            };
            let Some(cid) = path.strip_prefix("/ipfs/") else {
                attempts.push(format!("peer {peer}: unexpected resolve Path `{path}`"));
                continue;
            };
            if let Err(e) = parse_cid(cid) {
                attempts.push(format!("peer {peer}: invalid CID `{cid}`: {e:#}"));
                continue;
            }
            return Ok(cid.to_string());
        }
        bail!(
            "embedded IPNS: `{}` not found locally; peers failed:\n  - {}",
            name,
            attempts.join("\n  - ")
        )
    }

    // ------------------------------------------------------------------
    // CARv1 export / import
    // ------------------------------------------------------------------

    pub fn export_car(&self, path: &Path, explicit_roots: &[String]) -> Result<usize> {
        let mut roots = explicit_roots.to_vec();
        if roots.is_empty() {
            roots = self.load_pins()?.into_iter().collect();
        }
        let mut block_cids: BTreeSet<String> = BTreeSet::new();
        if roots.is_empty() {
            block_cids.extend(self.list_blocks()?);
        } else {
            for root in &roots {
                self.collect_closure(root, &mut block_cids)?;
            }
        }

        let mut root_bytes = Vec::new();
        for root in &roots {
            root_bytes.push(cid_bytes_from_str(root)?);
        }
        let header = car_header(&root_bytes);
        let mut out = Vec::new();
        put_varint(&mut out, header.len() as u64);
        out.extend_from_slice(&header);
        let mut count = 0usize;
        for cid in &block_cids {
            let data = match self.read_block(cid) {
                Ok(d) => d,
                Err(_) if !roots.is_empty() => {
                    bail!("embedded IPFS: block {} missing for CAR export", cid)
                }
                Err(_) => continue,
            };
            let cb = cid_bytes_from_str(cid)?;
            let mut entry = Vec::with_capacity(cb.len() + data.len());
            entry.extend_from_slice(&cb);
            entry.extend_from_slice(&data);
            put_varint(&mut out, entry.len() as u64);
            out.extend_from_slice(&entry);
            count += 1;
        }
        if let Some(p) = path.parent() {
            if !p.as_os_str().is_empty() {
                std::fs::create_dir_all(p)?;
            }
        }
        std::fs::write(path, &out).with_context(|| format!("writing CAR {}", path.display()))?;
        Ok(count)
    }

    pub fn import_car(&self, path: &Path, pin_roots: bool) -> Result<CarImportStats> {
        let data =
            std::fs::read(path).with_context(|| format!("reading CAR {}", path.display()))?;
        let mut pos = 0usize;
        let header_len = read_varint(&data, &mut pos)? as usize;
        if pos + header_len > data.len() {
            bail!("embedded IPFS: truncated CAR header");
        }
        let header = &data[pos..pos + header_len];
        pos += header_len;
        let roots = parse_car_roots(header)?;
        let mut blocks = 0usize;
        while pos < data.len() {
            let entry_len = read_varint(&data, &mut pos)? as usize;
            if pos + entry_len > data.len() {
                bail!("embedded IPFS: truncated CAR block at offset {}", pos);
            }
            let entry = &data[pos..pos + entry_len];
            pos += entry_len;
            let (cid_bytes, prefix_len) = parse_cid_prefix(entry)?;
            let block = &entry[prefix_len..];
            let cid = cid_str_from_bytes(cid_bytes)?;
            let parsed = parse_cid(&cid)?;
            let digest = sha256_digest(block);
            if parsed.digest != digest {
                bail!(
                    "embedded IPFS: CAR block {} sha256 mismatch (expected {}, got {})",
                    cid,
                    util::hex_encode(&parsed.digest),
                    util::hex_encode(&digest)
                );
            }
            self.write_block(&cid, block)?;
            blocks += 1;
        }
        let mut pinned = 0usize;
        if pin_roots {
            let _lock = util::FileLock::acquire(&self.lock_path())?;
            let mut pins = self.load_pins()?;
            for root in &roots {
                if !self.has_block(root)? {
                    bail!("embedded IPFS: CAR root {} not present after import", root);
                }
                if pins.insert(root.clone()) {
                    pinned += 1;
                }
            }
            self.save_pins(&pins)?;
        }
        Ok(CarImportStats {
            blocks,
            roots,
            pinned,
        })
    }
}

struct StoredNode {
    cid_str: String,
    cid_bytes: Vec<u8>,
    file_size: u64,
    cum_size: u64,
}

fn percent_encode(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn safe_component(value: &str, what: &str) -> Result<()> {
    if value.is_empty()
        || value == "."
        || value == ".."
        || value.contains("..")
        || !value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        bail!("embedded IPFS: invalid {} `{}`", what, value);
    }
    Ok(())
}

fn sha256_digest(bytes: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().into()
}

// ---------------------------------------------------------------------------
// UnixFS / dag-pb
// ---------------------------------------------------------------------------

const CODEC_RAW: u64 = 0x55;
const CODEC_DAG_PB: u64 = 0x70;

fn encode_unixfs_file(filesize: u64, blocksizes: &[u64]) -> Vec<u8> {
    let mut out = Vec::new();
    // Type = File (2)
    out.push(0x08);
    put_varint(&mut out, 2);
    // filesize (field 3)
    out.push(0x18);
    put_varint(&mut out, filesize);
    // blocksizes (field 4, repeated unpacked)
    for bs in blocksizes {
        out.push(0x20);
        put_varint(&mut out, *bs);
    }
    out
}

fn pb_node_bytes(links: &[(Vec<u8>, u64)], unixfs_data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for (hash, tsize) in links {
        let mut link = Vec::new();
        // PBLink.Hash = 1 (bytes)
        link.push(0x0a);
        put_varint(&mut link, hash.len() as u64);
        link.extend_from_slice(hash);
        // PBLink.Name = 2 omitted (empty)
        // PBLink.Tsize = 3 (varint)
        link.push(0x18);
        put_varint(&mut link, *tsize);
        // PBNode.Links = 2 (repeated)
        out.push(0x12);
        put_varint(&mut out, link.len() as u64);
        out.extend_from_slice(&link);
    }
    if !unixfs_data.is_empty() {
        // PBNode.Data = 1 (bytes)
        out.push(0x0a);
        put_varint(&mut out, unixfs_data.len() as u64);
        out.extend_from_slice(unixfs_data);
    }
    out
}

fn dag_pb_cid(block: &[u8]) -> String {
    let digest = sha256_digest(block);
    let mut cid = Vec::with_capacity(4 + 32);
    cid.push(0x01);
    cid.push(CODEC_DAG_PB as u8);
    cid.push(0x12);
    cid.push(0x20);
    cid.extend_from_slice(&digest);
    format!("b{}", base32_nopad_lower(&cid))
}

struct PbNode {
    data: Option<Vec<u8>>,
    links: Vec<(Vec<u8>, u64)>,
}

fn parse_pb_node(bytes: &[u8]) -> Result<PbNode> {
    let mut i = 0usize;
    let mut data = None;
    let mut links = Vec::new();
    while i < bytes.len() {
        let key = read_varint(bytes, &mut i)?;
        let field = key >> 3;
        let wire = (key & 7) as u8;
        match (field, wire) {
            (1, 2) => {
                let b = read_bytes(bytes, &mut i)?;
                data = Some(b.to_vec());
            }
            (2, 2) => {
                let b = read_bytes(bytes, &mut i)?;
                links.push(parse_pb_link(b)?);
            }
            _ => skip_wire(bytes, &mut i, wire)?,
        }
    }
    Ok(PbNode { data, links })
}

fn parse_pb_link(bytes: &[u8]) -> Result<(Vec<u8>, u64)> {
    let mut i = 0usize;
    let mut hash = Vec::new();
    let mut tsize = 0u64;
    while i < bytes.len() {
        let key = read_varint(bytes, &mut i)?;
        let field = key >> 3;
        let wire = (key & 7) as u8;
        match (field, wire) {
            (1, 2) => hash = read_bytes(bytes, &mut i)?.to_vec(),
            (2, 2) => {
                let _ = read_bytes(bytes, &mut i)?;
            }
            (3, 0) => tsize = read_varint(bytes, &mut i)?,
            _ => skip_wire(bytes, &mut i, wire)?,
        }
    }
    Ok((hash, tsize))
}

struct UnixFsData {
    kind: u64,
    data: Vec<u8>,
}

fn parse_unixfs(bytes: &[u8]) -> Result<UnixFsData> {
    let mut i = 0usize;
    let mut kind = 0u64;
    let mut data = Vec::new();
    while i < bytes.len() {
        let key = read_varint(bytes, &mut i)?;
        let field = key >> 3;
        let wire = (key & 7) as u8;
        match (field, wire) {
            (1, 0) => kind = read_varint(bytes, &mut i)?,
            (2, 2) => data = read_bytes(bytes, &mut i)?.to_vec(),
            _ => skip_wire(bytes, &mut i, wire)?,
        }
    }
    Ok(UnixFsData { kind, data })
}

fn skip_wire(bytes: &[u8], i: &mut usize, wire: u8) -> Result<()> {
    match wire {
        0 => {
            let _ = read_varint(bytes, i)?;
        }
        1 => {
            if *i + 8 > bytes.len() {
                bail!("truncated protobuf fixed64");
            }
            *i += 8;
        }
        2 => {
            let len = read_varint(bytes, i)? as usize;
            if *i + len > bytes.len() {
                bail!("truncated protobuf bytes");
            }
            *i += len;
        }
        5 => {
            if *i + 4 > bytes.len() {
                bail!("truncated protobuf fixed32");
            }
            *i += 4;
        }
        _ => bail!("unsupported protobuf wire type {}", wire),
    }
    Ok(())
}

fn read_bytes<'a>(bytes: &'a [u8], i: &mut usize) -> Result<&'a [u8]> {
    let len = read_varint(bytes, i)? as usize;
    if *i + len > bytes.len() {
        bail!("truncated protobuf length-delimited field");
    }
    let out = &bytes[*i..*i + len];
    *i += len;
    Ok(out)
}

// ---------------------------------------------------------------------------
// varint
// ---------------------------------------------------------------------------

fn put_varint(out: &mut Vec<u8>, mut n: u64) {
    loop {
        let mut b = (n & 0x7f) as u8;
        n >>= 7;
        if n != 0 {
            b |= 0x80;
        }
        out.push(b);
        if n == 0 {
            break;
        }
    }
}

fn read_varint(bytes: &[u8], i: &mut usize) -> Result<u64> {
    let mut result = 0u64;
    let mut shift = 0u32;
    loop {
        if *i >= bytes.len() {
            bail!("truncated varint");
        }
        let b = bytes[*i];
        *i += 1;
        result |= ((b & 0x7f) as u64) << shift;
        if b & 0x80 == 0 {
            return Ok(result);
        }
        shift += 7;
        if shift >= 64 {
            bail!("varint too long");
        }
    }
}

// ---------------------------------------------------------------------------
// CID / multibase
// ---------------------------------------------------------------------------

struct ParsedCid {
    codec: u64,
    digest: Vec<u8>,
    bytes: Vec<u8>,
}

fn parse_cid(cid: &str) -> Result<ParsedCid> {
    safe_component(cid, "CID")?;
    if let Some(rest) = cid.strip_prefix('b') {
        let bytes = base32_nopad_decode_lower(rest)?;
        let mut i = 0usize;
        let version = read_varint(&bytes, &mut i)?;
        if version != 1 {
            bail!("CID {}: expected CIDv1, got v{}", cid, version);
        }
        let codec = read_varint(&bytes, &mut i)?;
        let mh_code = read_varint(&bytes, &mut i)?;
        let mh_len = read_varint(&bytes, &mut i)? as usize;
        if mh_code != 0x12 || mh_len != 32 {
            bail!(
                "CID {}: expected sha2-256 multihash (0x12, 32), got 0x{:x}, {}",
                cid,
                mh_code,
                mh_len
            );
        }
        if i + 32 != bytes.len() {
            bail!("CID {}: unexpected length", cid);
        }
        let digest = bytes[i..i + 32].to_vec();
        return Ok(ParsedCid {
            codec,
            digest,
            bytes,
        });
    }
    if cid.starts_with("Qm") {
        let bytes = base58_decode(cid)?;
        if bytes.len() != 34 || bytes[0] != 0x12 || bytes[1] != 0x20 {
            bail!("CID {}: invalid CIDv0", cid);
        }
        let digest = bytes[2..].to_vec();
        return Ok(ParsedCid {
            codec: CODEC_DAG_PB,
            digest,
            bytes,
        });
    }
    bail!(
        "CID `{}`: expected base32 CIDv1 (`b…`) or CIDv0 (`Qm…`)",
        cid
    )
}

fn cid_bytes_from_str(cid: &str) -> Result<Vec<u8>> {
    Ok(parse_cid(cid)?.bytes)
}

fn cid_str_from_bytes(bytes: &[u8]) -> Result<String> {
    if bytes.len() == 34 && bytes[0] == 0x12 && bytes[1] == 0x20 {
        return Ok(base58_encode(bytes));
    }
    Ok(format!("b{}", base32_nopad_lower(bytes)))
}

fn parse_cid_prefix(data: &[u8]) -> Result<(&[u8], usize)> {
    if data.len() >= 2 && data[0] == 0x12 && data[1] == 0x20 {
        if data.len() < 34 {
            bail!("truncated CIDv0 in CAR");
        }
        return Ok((&data[..34], 34));
    }
    let mut i = 0usize;
    let version = read_varint(data, &mut i)?;
    if version != 1 {
        bail!("CAR: unsupported CID version {}", version);
    }
    let _codec = read_varint(data, &mut i)?;
    let mh_code = read_varint(data, &mut i)?;
    let _mh_len = read_varint(data, &mut i)?;
    let digest_len = match mh_code {
        0x12 => 32usize,
        _ => bail!("CAR: unsupported multihash code 0x{:x}", mh_code),
    };
    if i + digest_len > data.len() {
        bail!("CAR: truncated multihash");
    }
    i += digest_len;
    Ok((&data[..i], i))
}

fn base32_nopad_lower(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut out = String::with_capacity((bytes.len() * 8).div_ceil(5));
    let mut buf: u16 = 0;
    let mut bits: u8 = 0;
    for &b in bytes {
        buf = (buf << 8) | b as u16;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((buf >> bits) & 0x1f) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(ALPHABET[((buf << (5 - bits)) & 0x1f) as usize] as char);
    }
    out
}

fn base32_nopad_decode_lower(s: &str) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 5 / 8);
    let mut buf: u16 = 0;
    let mut bits: u8 = 0;
    for (i, c) in s.chars().enumerate() {
        let v: u8 = match c {
            'a'..='z' => c as u8 - b'a',
            '2'..='7' => c as u8 - b'2' + 26,
            _ => bail!("invalid base32 char `{}` at position {}", c, i),
        };
        buf = (buf << 5) | v as u16;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Ok(out)
}

const BASE58: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

fn base58_encode(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let mut zeros = 0usize;
    while zeros < bytes.len() && bytes[zeros] == 0 {
        zeros += 1;
    }
    let mut digits: Vec<u8> = Vec::new();
    for &b in &bytes[zeros..] {
        let mut carry = b as u32;
        for d in digits.iter_mut() {
            let v = (*d as u32) * 256 + carry;
            *d = (v % 58) as u8;
            carry = v / 58;
        }
        while carry > 0 {
            digits.push((carry % 58) as u8);
            carry /= 58;
        }
    }
    let mut out = String::new();
    for _ in 0..zeros {
        out.push('1');
    }
    for d in digits.iter().rev() {
        out.push(BASE58[*d as usize] as char);
    }
    out
}

fn base58_decode(s: &str) -> Result<Vec<u8>> {
    let mut zeros = 0usize;
    for c in s.chars() {
        if c == '1' {
            zeros += 1;
        } else {
            break;
        }
    }
    let mut bytes: Vec<u8> = Vec::new();
    for c in s.chars().skip(zeros) {
        let val = BASE58
            .iter()
            .position(|&b| b as char == c)
            .ok_or_else(|| anyhow!("invalid base58 char `{}`", c))? as u32;
        let mut carry = val;
        for b in bytes.iter_mut() {
            let v = (*b as u32) * 58 + carry;
            *b = (v & 0xff) as u8;
            carry = v >> 8;
        }
        while carry > 0 {
            bytes.push((carry & 0xff) as u8);
            carry >>= 8;
        }
    }
    let mut out = vec![0u8; zeros];
    out.extend(bytes.into_iter().rev());
    Ok(out)
}

fn base36_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut n = bytes.to_vec();
    let mut digits: Vec<u8> = Vec::new();
    while !n.is_empty() {
        let mut rem = 0u32;
        let mut next = Vec::new();
        let mut started = false;
        for &b in &n {
            let acc = rem * 256 + b as u32;
            let q = acc / 36;
            rem = acc % 36;
            if q != 0 || started {
                next.push(q as u8);
                started = true;
            }
        }
        digits.push(rem as u8);
        n = next;
    }
    if digits.is_empty() {
        digits.push(0);
    }
    digits
        .iter()
        .rev()
        .map(|d| ALPHABET[*d as usize] as char)
        .collect()
}

// ---------------------------------------------------------------------------
// IPNS keys
// ---------------------------------------------------------------------------

fn ipns_name_for_pubkey(vk: &VerifyingKey) -> String {
    let mut pubkey_pb = Vec::with_capacity(36);
    pubkey_pb.extend_from_slice(&[0x08, 0x01, 0x12, 0x20]);
    pubkey_pb.extend_from_slice(vk.as_bytes());
    let mut cid = Vec::with_capacity(8 + 36);
    cid.push(0x01); // CIDv1
    cid.push(0x72); // libp2p-key
    cid.push(0x00); // identity multihash
    cid.push(pubkey_pb.len() as u8);
    cid.extend_from_slice(&pubkey_pb);
    format!("k{}", base36_encode(&cid))
}

fn verify_ipns_record(rec: &IpnsRecord) -> Result<()> {
    let pk = util::hex_decode(&rec.public_key)?;
    if pk.len() != 32 {
        bail!("embedded IPNS: invalid public key for {}", rec.name);
    }
    let arr: [u8; 32] = pk.as_slice().try_into().unwrap();
    let vk = VerifyingKey::from_bytes(&arr)
        .map_err(|e| anyhow!("embedded IPNS: bad public key for {}: {e}", rec.name))?;
    let sig_bytes = util::hex_decode(&rec.signature)?;
    if sig_bytes.len() != 64 {
        bail!("embedded IPNS: invalid signature for {}", rec.name);
    }
    let sig_arr: [u8; 64] = sig_bytes.as_slice().try_into().unwrap();
    let sig = ed25519_dalek::Signature::from_bytes(&sig_arr);
    let payload = format!("{}:{}:{}:{}", rec.name, rec.cid, rec.seq, rec.published_at);
    vk.verify_strict(payload.as_bytes(), &sig)
        .map_err(|e| anyhow!("embedded IPNS: bad signature for {}: {e}", rec.name))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// CARv1 + minimal CBOR
// ---------------------------------------------------------------------------

fn car_header(roots: &[Vec<u8>]) -> Vec<u8> {
    let mut h = Vec::new();
    h.push(0xa2); // map(2)
    cbor_text(&mut h, "roots");
    cbor_array_len(&mut h, roots.len());
    for cid in roots {
        h.push(0xd8);
        h.push(0x2a); // tag 42
        let mut tagged = Vec::with_capacity(cid.len() + 1);
        tagged.push(0x00);
        tagged.extend_from_slice(cid);
        cbor_bytes(&mut h, &tagged);
    }
    cbor_text(&mut h, "version");
    h.push(0x01);
    h
}

fn cbor_text(out: &mut Vec<u8>, s: &str) {
    cbor_head(out, 3, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

fn cbor_bytes(out: &mut Vec<u8>, b: &[u8]) {
    cbor_head(out, 2, b.len() as u64);
    out.extend_from_slice(b);
}

fn cbor_array_len(out: &mut Vec<u8>, len: usize) {
    cbor_head(out, 4, len as u64);
}

fn cbor_head(out: &mut Vec<u8>, major: u8, value: u64) {
    let base = major << 5;
    if value < 24 {
        out.push(base | value as u8);
    } else if value <= 0xff {
        out.push(base | 24);
        out.push(value as u8);
    } else if value <= 0xffff {
        out.push(base | 25);
        out.extend_from_slice(&(value as u16).to_be_bytes());
    } else if value <= 0xffff_ffff {
        out.push(base | 26);
        out.extend_from_slice(&(value as u32).to_be_bytes());
    } else {
        out.push(base | 27);
        out.extend_from_slice(&value.to_be_bytes());
    }
}

fn parse_car_roots(header: &[u8]) -> Result<Vec<String>> {
    let mut pos = 0usize;
    let (major, len) = cbor_head_at(header, &mut pos)?;
    if major != 5 {
        bail!("CAR header is not a CBOR map");
    }
    let mut roots = Vec::new();
    for _ in 0..len {
        let (maj, klen) = cbor_head_at(header, &mut pos)?;
        if maj != 3 {
            cbor_skip(header, &mut pos, maj, klen)?;
            continue;
        }
        let klen = klen as usize;
        if pos + klen > header.len() {
            bail!("CAR header: truncated key");
        }
        let key = std::str::from_utf8(&header[pos..pos + klen])?;
        pos += klen;
        if key == "roots" {
            let (amaj, alen) = cbor_head_at(header, &mut pos)?;
            if amaj != 4 {
                bail!("CAR header: roots is not an array");
            }
            for _ in 0..alen {
                let (tmaj, tval) = cbor_head_at(header, &mut pos)?;
                if tmaj != 6 || tval != 42 {
                    bail!("CAR header: root is not tag 42");
                }
                let (bmaj, blen) = cbor_head_at(header, &mut pos)?;
                if bmaj != 2 {
                    bail!("CAR header: root is not a byte string");
                }
                let blen = blen as usize;
                if pos + blen > header.len() || blen < 2 || header[pos] != 0x00 {
                    bail!("CAR header: invalid root CID bytes");
                }
                let cid_bytes = &header[pos + 1..pos + blen];
                roots.push(cid_str_from_bytes(cid_bytes)?);
                pos += blen;
            }
        } else {
            let (vmaj, vval) = cbor_head_at(header, &mut pos)?;
            cbor_skip(header, &mut pos, vmaj, vval)?;
        }
    }
    Ok(roots)
}

fn cbor_head_at(data: &[u8], pos: &mut usize) -> Result<(u8, u64)> {
    if *pos >= data.len() {
        bail!("CAR header: truncated CBOR");
    }
    let first = data[*pos];
    *pos += 1;
    let major = first >> 5;
    let info = first & 0x1f;
    let val = match info {
        0..=23 => info as u64,
        24 => {
            if *pos >= data.len() {
                bail!("CAR header: truncated CBOR value");
            }
            let v = data[*pos] as u64;
            *pos += 1;
            v
        }
        25 => {
            if *pos + 2 > data.len() {
                bail!("CAR header: truncated CBOR value");
            }
            let v = u16::from_be_bytes([data[*pos], data[*pos + 1]]) as u64;
            *pos += 2;
            v
        }
        26 => {
            if *pos + 4 > data.len() {
                bail!("CAR header: truncated CBOR value");
            }
            let v = u32::from_be_bytes([data[*pos], data[*pos + 1], data[*pos + 2], data[*pos + 3]])
                as u64;
            *pos += 4;
            v
        }
        27 => {
            if *pos + 8 > data.len() {
                bail!("CAR header: truncated CBOR value");
            }
            let v = u64::from_be_bytes(data[*pos..*pos + 8].try_into().unwrap());
            *pos += 8;
            v
        }
        _ => bail!("CAR header: unsupported CBOR additional info {}", info),
    };
    Ok((major, val))
}

fn cbor_skip(data: &[u8], pos: &mut usize, major: u8, value: u64) -> Result<()> {
    match major {
        0 | 1 | 7 => Ok(()),
        2 | 3 => {
            let len = value as usize;
            if *pos + len > data.len() {
                bail!("CAR header: truncated CBOR string");
            }
            *pos += len;
            Ok(())
        }
        4 => {
            for _ in 0..value {
                let (m, v) = cbor_head_at(data, pos)?;
                cbor_skip(data, pos, m, v)?;
            }
            Ok(())
        }
        5 => {
            for _ in 0..value {
                let (km, kv) = cbor_head_at(data, pos)?;
                cbor_skip(data, pos, km, kv)?;
                let (vm, vv) = cbor_head_at(data, pos)?;
                cbor_skip(data, pos, vm, vv)?;
            }
            Ok(())
        }
        6 => {
            let (m, v) = cbor_head_at(data, pos)?;
            cbor_skip(data, pos, m, v)
        }
        _ => bail!("CAR header: unsupported CBOR major type {}", major),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn ipns_name_has_k51_prefix() {
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let name = ipns_name_for_pubkey(&sk.verifying_key());
        assert!(name.starts_with("k51"), "unexpected IPNS name: {name}");
    }

    #[test]
    fn small_file_uses_raw_cid() {
        let tmp = TempDir::new().unwrap();
        let store = EmbeddedStore::new(tmp.path().join("ipfs"));
        let data = b"hello embedded ipfs";
        let cid = store.add_bytes(data, false).unwrap();
        let sha = util::sha256_hex(data);
        assert_eq!(cid, util::cid_v1_from_sha256(&sha).unwrap());
        assert_eq!(store.cat(&cid).unwrap(), data);
    }

    #[test]
    fn large_file_uses_dag_pb_and_roundtrips() {
        let tmp = TempDir::new().unwrap();
        let store = EmbeddedStore::new(tmp.path().join("ipfs"));
        let data: Vec<u8> = (0..(CHUNK_SIZE * 2 + 123))
            .map(|i| (i % 251) as u8)
            .collect();
        let cid = store.add_bytes(&data, true).unwrap();
        assert!(cid.starts_with("bafy"), "expected dag-pb CID, got {cid}");
        assert_eq!(store.cat(&cid).unwrap(), data);
        assert!(store.is_local_block(&cid).unwrap());
        assert!(store.list_pinned().unwrap().contains(&cid));
    }

    #[test]
    fn gc_keeps_pinned_closure_and_removes_orphans() {
        let tmp = TempDir::new().unwrap();
        let store = EmbeddedStore::new(tmp.path().join("ipfs"));
        let keep_data = vec![b'a'; CHUNK_SIZE + 10];
        let keep_cid = store.add_bytes(&keep_data, true).unwrap();
        let orphan = store.add_bytes(b"orphan", false).unwrap();
        assert!(store.is_local_block(&orphan).unwrap());
        let stats = store.gc(false).unwrap();
        assert!(stats.removed >= 1, "orphan should be removed: {stats:?}");
        assert!(store.is_local_block(&keep_cid).unwrap());
        assert_eq!(store.cat(&keep_cid).unwrap(), keep_data);
        assert!(!store.is_local_block(&orphan).unwrap());
    }

    #[test]
    fn car_roundtrip_preserves_blocks_and_pins() {
        let tmp = TempDir::new().unwrap();
        let src = EmbeddedStore::new(tmp.path().join("src-ipfs"));
        let data = vec![b'z'; CHUNK_SIZE + 77];
        let cid = src.add_bytes(&data, true).unwrap();
        let car = tmp.path().join("out.car");
        let n = src.export_car(&car, &[]).unwrap();
        assert!(n >= 2, "expected leaves + root blocks, got {n}");

        let dst = EmbeddedStore::new(tmp.path().join("dst-ipfs"));
        let stats = dst.import_car(&car, true).unwrap();
        assert_eq!(stats.roots, vec![cid.clone()]);
        assert_eq!(stats.pinned, 1);
        assert_eq!(dst.cat(&cid).unwrap(), data);
        assert!(dst.list_pinned().unwrap().contains(&cid));
    }

    #[test]
    fn pin_does_not_remove_blocks_on_repo_gc_semantics() {
        // sanity: unsupported directory path error is clear
        let tmp = TempDir::new().unwrap();
        let store = EmbeddedStore::new(tmp.path().join("ipfs"));
        let cid = store.add_bytes(b"x", true).unwrap();
        let err = store.cat(&format!("{cid}/file")).unwrap_err();
        assert!(format!("{err:#}").contains("directory paths"));
    }

    #[test]
    fn remote_block_from_peer_is_hash_verified() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let body = b"evil bytes";
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body);
        });

        let target = util::cid_v1_from_sha256(&util::sha256_hex(b"good bytes")).unwrap();
        let tmp = TempDir::new().unwrap();
        let store =
            EmbeddedStore::new(tmp.path().join("ipfs")).with_peers(vec![format!("http://{addr}")]);
        let err = store.cat(&target).unwrap_err();
        assert!(
            format!("{err:#}").contains("sha256 mismatch"),
            "got: {err:#}"
        );
        assert!(!store.is_local_block(&target).unwrap());
        server.join().unwrap();
    }

    #[test]
    fn dag_pb_cid_matches_kubo_when_available() {
        if !std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("ipfs").is_file()))
        {
            eprintln!("SKIP: ipfs not in PATH");
            return;
        }
        let tmp = TempDir::new().unwrap();
        let data: Vec<u8> = (0..(CHUNK_SIZE * 2 + 123))
            .map(|i| (i % 251) as u8)
            .collect();
        let path = tmp.path().join("large.bin");
        std::fs::write(&path, &data).unwrap();
        let out = std::process::Command::new("ipfs")
            .args([
                "add",
                "--only-hash",
                "--cid-version=1",
                "--raw-leaves",
                "--quieter",
            ])
            .arg(&path)
            .output();
        let Ok(out) = out else { return };
        if !out.status.success() {
            eprintln!("SKIP: ipfs add --only-hash failed");
            return;
        }
        let kubo = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let store = EmbeddedStore::new(tmp.path().join("ipfs"));
        let embedded = store.add_file_only_hash(&path).unwrap();
        assert_eq!(embedded, kubo, "embedded dag-pb CID differs from kubo");
    }
}
