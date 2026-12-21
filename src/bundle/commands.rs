use anyhow::{anyhow, bail, Context, Result};
use clap::Args;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};

use super::model::{ComponentMode, PreparedExtension, ResolvedFile};
use super::{codegen, loader, model, validate};

#[derive(Debug, Args)]
pub struct BuildArgs {
    pub spec: String,
    #[arg(long, short)]
    pub output: Option<String>,
    #[arg(long)]
    pub no_build: bool,
    #[arg(long)]
    pub no_lock: bool,
    /// Strict lock: require bundle.lock.toml, fail on drift
    #[arg(long, conflicts_with = "no_lock")]
    pub locked: bool,
    #[arg(long)]
    pub repo: Option<PathBuf>,
    #[arg(long = "trusted-key")]
    pub trusted_keys: Vec<PathBuf>,
    #[arg(long)]
    pub allow_unsigned: bool,
}
#[derive(Debug, Args)]
pub struct LsArgs {
    pub spec: String,
    #[arg(long)]
    pub json: bool,
    /// Path to the repository root. Default: $APPSPEC_REPO / XDG.
    #[arg(long)]
    pub repo: Option<PathBuf>,
    /// Trusted signing key(s) for index.json verification. Repeatable.
    #[arg(long = "trusted-key")]
    pub trusted_keys: Vec<PathBuf>,
    /// Accept unsigned index.json (explicit opt-out).
    #[arg(long)]
    pub allow_unsigned: bool,
}
#[derive(Debug, Args)]
pub struct CheckArgs {
    pub spec: String,
    /// Strict lock: require bundle.lock.toml, fail on drift
    #[arg(long)]
    pub locked: bool,
    #[arg(long)]
    pub repo: Option<PathBuf>,
    #[arg(long = "trusted-key")]
    pub trusted_keys: Vec<PathBuf>,
    #[arg(long)]
    pub allow_unsigned: bool,
}
#[derive(Debug, Args)]
pub struct AddArgs {
    pub spec: String,
    pub name: String,
    #[arg(long)]
    pub from_spec: Option<String>,
    #[arg(long)]
    pub provide: Option<String>,
    #[arg(long)]
    pub dry_run: bool,
}
#[derive(Debug, Args)]
pub struct RemoveArgs {
    pub spec: String,
    pub name: String,
}
#[derive(Debug, Args)]
pub struct LockArgs {
    pub spec: String,
    #[arg(long, short)]
    pub output: Option<PathBuf>,
    /// Path to the repository root. Default: $APPSPEC_REPO / XDG.
    #[arg(long)]
    pub repo: Option<PathBuf>,
    /// Trusted signing key(s) for index.json verification. Repeatable.
    #[arg(long = "trusted-key")]
    pub trusted_keys: Vec<PathBuf>,
    /// Accept unsigned index.json (explicit opt-out).
    #[arg(long)]
    pub allow_unsigned: bool,
}

fn print_issues(issues: &[validate::Issue]) {
    for i in issues {
        let p = if i.level == "error" {
            "error:"
        } else {
            "warn: "
        };
        eprintln!("{p} [{}] {}", i.scope, i.msg);
        if !i.detail.is_empty() {
            eprintln!("       {}", i.detail);
        }
    }
}

/// Local repository path from the default client profile, if it is a path.
/// Remote profiles (url/ipns/ipfs) cannot be used by `bundle build` directly.
fn client_default_repo_path() -> Option<PathBuf> {
    let (_, cc) = crate::repo::config::find_client_config(None).ok()?;
    let name = cc.default.as_ref()?;
    let profile = cc.profile(name)?;
    let path = profile.local_path()?;
    Some(crate::repo::config::expand_user_path(&path))
}

fn open_repo_root(a: Option<PathBuf>) -> Result<crate::repo::layout::RepoRoot> {
    // Client-side operation: never use `repo-server.toml` here — the client
    // machine may not be the server. Precedence: --repo, $APPSPEC_REPO
    // (path/profile, handled by default_root), client default profile path,
    // then the usual XDG local cache.
    let root_path = if let Some(p) = a {
        p
    } else if std::env::var_os("APPSPEC_REPO").is_some_and(|v| !v.is_empty()) {
        crate::repo::default_root()
    } else {
        client_default_repo_path().unwrap_or_else(crate::repo::default_root)
    };
    crate::repo::layout::RepoRoot::open(&root_path)
        .with_context(|| format!("opening repository at {}", root_path.display()))
}

fn load_trusted_all(extras: &[PathBuf]) -> Result<Vec<crate::repo::sign::TrustedKey>> {
    let mut out = crate::repo::sign::load_trusted_keys(None)?;
    for k in extras {
        out.extend(crate::repo::sign::load_trusted_keys(Some(k.as_path()))?);
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|(_, k)| seen.insert(k.to_bytes()));
    Ok(out)
}

fn load(spec: &str) -> Result<(model::BundleFile, PathBuf, PathBuf)> {
    let spec_path = PathBuf::from(spec);
    if !spec_path.is_file() {
        anyhow::bail!("bundle spec не найден: {}", spec_path.display());
    }
    let file = loader::load_bundle(&spec_path)?;
    let cache = loader::bundle_cache_dir(&file.bundle.name);
    Ok((file, spec_path, cache))
}

fn spec_base_dir(spec_path: &std::path::Path) -> PathBuf {
    spec_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Sources of the default client profile (or $APPSPEC_REPO URL/profile).
fn client_pull_sources() -> Vec<String> {
    if let Ok(v) = std::env::var("APPSPEC_REPO") {
        if !v.is_empty() {
            if v.contains("://") {
                return vec![v];
            }
            if let Ok((_, cc)) = crate::repo::config::find_client_config(None) {
                if let Some(p) = cc.profile(&v) {
                    return crate::repo::commands::profile_sources(p).unwrap_or_default();
                }
            }
            return Vec::new();
        }
    }
    if let Ok((_, cc)) = crate::repo::config::find_client_config(None) {
        if let Some(def) = &cc.default {
            if let Some(p) = cc.profile(def) {
                return crate::repo::commands::profile_sources(p).unwrap_or_default();
            }
        }
    }
    Vec::new()
}

fn repo_has_package(root: &crate::repo::layout::RepoRoot, name: &str, ver_spec: &str) -> bool {
    let Ok(text) = std::fs::read_to_string(root.index_path()) else {
        return false;
    };
    let Ok(index) = serde_json::from_str::<crate::repo::meta::IndexV1>(&text) else {
        return false;
    };
    match crate::repo::run_package::pick_version(&index, name, Some(ver_spec)) {
        Ok((_, v)) => crate::repo::util::blob_path(&root.path, &v.sif_sha256).is_file(),
        Err(_) => false,
    }
}

/// Best-effort pull of local `spec` packages that are not built locally and
/// not present in the local repo yet. Uses the default client profile.
fn prefetch_local_specs(
    file: &model::BundleFile,
    base_dir: &Path,
    root: &crate::repo::layout::RepoRoot,
    trusted_keys: &[PathBuf],
    allow_unsigned: bool,
) -> Result<()> {
    let sources: Vec<String> = client_pull_sources()
        .into_iter()
        .filter(|s| {
            s.contains("://")
                || crate::repo::layout::norm_path(Path::new(s))
                    != crate::repo::layout::norm_path(&root.path)
        })
        .collect();
    if sources.is_empty() {
        return Ok(());
    }
    let _lock = crate::repo::util::FileLock::acquire(&root.lock_path())?;

    let mut specs: Vec<&model::SourceSpec> = vec![&file.bundle.base.source];
    specs.extend(file.components.iter().map(|c| &c.source));
    let mut seen: HashSet<String> = HashSet::new();
    for src in specs {
        let Some(s) = &src.spec else { continue };
        match loader::classify_spec_source(s) {
            loader::SpecSource::LocalPath(_) | loader::SpecSource::Ambiguous(_) => {}
            _ => continue,
        }
        let sp = loader::resolve_relative(s, base_dir);
        if !sp.is_file() {
            continue;
        }
        let Ok(spec) = crate::load_spec(&sp) else {
            continue;
        };
        let local_sif = sp
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(spec.sif_file());
        if local_sif.is_file() {
            continue;
        }
        let name = spec.package.name.to_ascii_lowercase();
        let ver_spec = match &spec.package.release {
            Some(r) => format!("{}-{}", spec.package.version, r),
            None => spec.package.version.clone(),
        };
        let key = format!("{name}:{ver_spec}");
        if !seen.insert(key.clone()) || repo_has_package(root, &name, &ver_spec) {
            continue;
        }
        crate::log(format!(
            "bundle: auto-pull {} from client sources ({})",
            key,
            sources.join(", ")
        ));
        let opts = crate::repo::pull::PullOpts {
            sources: sources.clone(),
            via: None,
            spec_only: false,
            sif_out: None,
            trusted_key: trusted_keys.first().cloned(),
            allow_unsigned,
            share_consent: crate::repo::share::ShareConsent::Ask,
        };
        if let Err(e) = crate::repo::pull::pull(root, &key, opts) {
            eprintln!("warning: auto-pull {} failed: {:#}", key, e);
        }
    }
    Ok(())
}

struct Resolved {
    base: model::ResolvedBase,
    comps: Vec<(model::Component, PathBuf)>,
    exts: Vec<PreparedExtension>,
    files: Vec<ResolvedFile>,
    #[allow(dead_code)]
    auto_added: HashSet<String>,
}

fn resolve_all(
    file: &model::BundleFile,
    base_dir: &std::path::Path,
    cache: &std::path::Path,
    allow_fetch: bool,
    repo_root: Option<&crate::repo::layout::RepoRoot>,
    trusted: &[crate::repo::sign::TrustedKey],
    allow_unsigned: bool,
) -> Result<Resolved> {
    let base = loader::resolve_base(
        &file.bundle.base,
        cache,
        base_dir,
        allow_fetch,
        repo_root,
        trusted,
        allow_unsigned,
    )?;

    let mut comps: Vec<(model::Component, PathBuf)> = Vec::new();
    let mut files: Vec<ResolvedFile> = Vec::new();
    for c in &file.components {
        let r = loader::resolve_source(
            &c.source,
            cache,
            base_dir,
            allow_fetch,
            &format!("component `{}`", c.name),
            repo_root,
            trusted,
            allow_unsigned,
        )?;
        comps.push((c.clone(), r.sif));
        for fr in &c.files {
            let rf =
                loader::resolve_file(fr, &c.name, base_dir, &format!("component `{}`", c.name))?;
            files.push(rf);
        }
    }

    let provide_map: std::collections::BTreeMap<String, String> = comps
        .iter()
        .map(|(c, _)| (c.provide(), c.name.clone()))
        .collect();

    let resolve_deps = file.bundle.resolve_dependencies;
    let expand_packs = file.bundle.expand_packs;

    let mut queue: VecDeque<model::Extension> = VecDeque::new();
    let mut auto_added: HashSet<String> = HashSet::new();
    for e in &file.extensions {
        queue.push_back(e.clone());
    }

    let mut prepared: Vec<PreparedExtension> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    while let Some(ext) = queue.pop_front() {
        let p = loader::prepare_extension(&ext, cache, base_dir, allow_fetch)?;
        if !seen_ids.insert(p.id.clone()) {
            continue;
        }
        for req in &p.requires {
            match provide_map.get(req) {
                Some(comp) => crate::log(format!(
                    "bundle: `{}` требует CLI `{}` — предоставляется компонентом `{}`",
                    p.id, req, comp
                )),
                None => crate::log(format!(
                    "bundle: `{}` требует CLI `{}` — компонент не найден",
                    p.id, req
                )),
            }
        }
        if resolve_deps {
            for dep in &p.dependencies {
                if !seen_ids.contains(dep) {
                    auto_added.insert(dep.clone());
                    queue.push_back(model::Extension::online(dep));
                }
            }
        }
        if expand_packs {
            for pack in &p.extension_pack {
                if !seen_ids.contains(pack) {
                    auto_added.insert(pack.clone());
                    queue.push_back(model::Extension::online(pack));
                }
            }
        }
        prepared.push(p);
    }

    Ok(Resolved {
        base,
        comps,
        exts: prepared,
        files,
        auto_added,
    })
}

fn entry_hint(file: &model::BundleFile) -> Option<&str> {
    let b = &file.bundle.base;
    if b.entry.is_some() {
        return Some("");
    }
    if b.setup.is_some() {
        return Some("");
    }
    if b.source.spec.is_some() {
        return Some("");
    }
    if b.source.repo.is_some() {
        return Some("");
    }
    None
}

/// Return Option — explicit absence of repo. Bundle without repo refs and
/// without explicit --repo/$APPSPEC_REPO → None. Callers must not use the
/// root then (resolve_repo_source is not called).
fn source_needs_repo(src: &model::SourceSpec) -> bool {
    loader::source_repo_ref(src).is_some() || src.repo.is_some()
}

fn source_may_need_repo(src: &model::SourceSpec) -> bool {
    loader::source_repo_ref(src).is_some()
        || matches!(
            src.spec.as_deref().map(loader::classify_spec_source),
            Some(loader::SpecSource::Ambiguous(_))
        )
        || src.repo.is_some()
}

fn source_is_local(src: &model::SourceSpec) -> bool {
    matches!(
        src.spec.as_deref().map(loader::classify_spec_source),
        Some(loader::SpecSource::LocalPath(_))
    )
}

fn open_repo_root_for(
    file: &model::BundleFile,
    a: Option<PathBuf>,
) -> Result<Option<crate::repo::layout::RepoRoot>> {
    let needs_repo = source_needs_repo(&file.bundle.base.source)
        || file.components.iter().any(|c| source_needs_repo(&c.source));
    let may_need_repo = source_may_need_repo(&file.bundle.base.source)
        || file
            .components
            .iter()
            .any(|c| source_may_need_repo(&c.source));
    let explicit = a.is_some() || std::env::var_os("APPSPEC_REPO").is_some();
    if needs_repo || explicit {
        return Ok(Some(open_repo_root(a.clone())?));
    }
    let has_local = source_is_local(&file.bundle.base.source)
        || file.components.iter().any(|c| source_is_local(&c.source));
    if may_need_repo || has_local {
        // Ambiguous/local specs may prefer an already published repo package
        // over rebuilding a local SIF. Probe the configured/default repo but
        // do not fail when it is absent: local files still work.
        if let Ok(root) = open_repo_root(None) {
            return Ok(Some(root));
        }
    }
    Ok(None)
}

pub fn build(a: BuildArgs) -> Result<i32> {
    let (file, spec_path, cache) = load(&a.spec)?;
    let base_dir = spec_base_dir(&spec_path);
    let allow_fetch = !a.no_build;
    let explicit_repo = a.repo.is_some();
    let repo_root = open_repo_root_for(&file, a.repo)?;
    let trusted = load_trusted_all(&a.trusted_keys)?;

    // Auto-pull missing local spec packages from the default client profile
    // (only when the user did not pin an explicit repository).
    if !explicit_repo {
        if let Some(root) = repo_root.as_ref() {
            if let Err(e) =
                prefetch_local_specs(&file, &base_dir, root, &a.trusted_keys, a.allow_unsigned)
            {
                eprintln!("warning: auto-pull: {e:#}");
            }
        }
    }

    let static_issues = validate::validate_static(
        &file.bundle.base.source,
        entry_hint(&file),
        &file.components,
        &file.extensions,
        file.bundle.strict,
    );
    let preflight_issues = validate::preflight(
        &file,
        &base_dir,
        &cache,
        repo_root.as_ref(),
        &trusted,
        a.allow_unsigned,
    );

    print_issues(&static_issues);
    print_issues(&preflight_issues);
    if validate::has_errors(&static_issues) || validate::has_errors(&preflight_issues) {
        return Ok(2);
    }

    // bundle.lock.toml: если есть — сверяем, но идём по индексу (§9.2).
    if a.locked {
        let lock_path_l = super::lock::default_path(&spec_path);
        if !lock_path_l.is_file() {
            bail!(
                "locked mode requires bundle.lock.toml at {}; \
                 run `appspec bundle lock {}`",
                lock_path_l.display(),
                a.spec
            );
        }
    }

    let lock_path = super::lock::default_path(&spec_path);
    if !a.no_lock && lock_path.is_file() {
        match super::lock::LockFile::load(&lock_path) {
            Ok(lk) => {
                match super::lock::check_drift(&lk, repo_root.as_ref(), &trusted, a.allow_unsigned)
                {
                    Ok(warns) => {
                        if !warns.is_empty() {
                            for w in &warns {
                                eprintln!("warning: {w}");
                            }
                            if a.locked {
                                bail!(
                                    "lock drift detected and --locked was passed; \
                                 rerun `appspec bundle lock {}` or drop --locked",
                                    a.spec
                                );
                            }
                        }
                    }
                    Err(e) => eprintln!("warning: не могу сверить lock: {e:#}"),
                }
            }
            Err(e) => eprintln!("warning: не читается {}: {e:#}", lock_path.display()),
        }
    }

    let r = resolve_all(
        &file,
        &base_dir,
        &cache,
        allow_fetch,
        repo_root.as_ref(),
        &trusted,
        a.allow_unsigned,
    )?;
    let resolved_issues =
        validate::validate_resolved(&r.base, &r.comps, &r.exts, file.bundle.strict);
    print_issues(&resolved_issues);
    if validate::has_errors(&resolved_issues) {
        return Ok(2);
    }

    loader::gc_extensions_cache(&cache, &r.exts);
    loader::reset_extensions_index(&cache);
    let launcher = codegen::render_launcher(&file, &r.base, &r.comps, &r.exts, &r.files)?;

    let out_path = match a.output {
        Some(o) => PathBuf::from(o),
        None => spec_path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join(format!("run.{}.sh", file.bundle.name)),
    };
    std::fs::write(&out_path, launcher)
        .with_context(|| format!("не могу записать: {}", out_path.display()))?;
    set_exec(&out_path)?;

    println!("ok: {}", out_path.display());
    println!("    cache      = {}", cache.display());
    println!(
        "    state      = {}",
        loader::bundle_state_dir(&file.bundle.name).display()
    );
    println!("    base       = {}", r.base.origin);
    println!(
        "    utils      = {}",
        if r.comps.is_empty() {
            "-".to_string()
        } else {
            r.comps
                .iter()
                .map(|(c, _)| c.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        }
    );
    println!(
        "    instances  = {}",
        if r.comps.iter().any(|(c, _)| c.has_instance()) {
            r.comps
                .iter()
                .filter(|(c, _)| c.has_instance())
                .map(|(c, _)| c.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            "-".to_string()
        }
    );
    println!("    extensions = {}", r.exts.len());
    Ok(0)
}

pub fn lock(a: LockArgs) -> Result<i32> {
    let spec_path = PathBuf::from(&a.spec);
    if !spec_path.is_file() {
        anyhow::bail!("bundle spec не найден: {}", spec_path.display());
    }
    let file = loader::load_bundle(&spec_path)?;
    let repo_root = open_repo_root_for(&file, a.repo)?;
    let trusted = load_trusted_all(&a.trusted_keys)?;
    let lk = super::lock::generate(
        &file,
        &spec_path,
        repo_root.as_ref(),
        &trusted,
        a.allow_unsigned,
    )?;
    let out = a
        .output
        .unwrap_or_else(|| super::lock::default_path(&spec_path));
    lk.save(&out)?;
    println!(
        "wrote {} ({} repo components)",
        out.display(),
        lk.components.len()
    );
    Ok(0)
}

pub fn check(a: CheckArgs) -> Result<i32> {
    let (file, spec_path, cache) = load(&a.spec)?;
    let base_dir = spec_base_dir(&spec_path);
    let repo_root = open_repo_root_for(&file, a.repo)?;
    let trusted = load_trusted_all(&a.trusted_keys)?;

    if a.locked {
        let lock_path = super::lock::default_path(&spec_path);
        if !lock_path.is_file() {
            bail!(
                "locked mode requires bundle.lock.toml at {}; \
                 run `appspec bundle lock {}`",
                lock_path.display(),
                a.spec
            );
        }
        let lk = super::lock::LockFile::load(&lock_path)?;
        let warns = super::lock::check_drift(&lk, repo_root.as_ref(), &trusted, a.allow_unsigned)?;
        if !warns.is_empty() {
            for w in &warns {
                eprintln!("warning: {w}");
            }
            bail!(
                "lock drift detected and --locked was passed; \
                 rerun `appspec bundle lock {}` or drop --locked",
                a.spec
            );
        }
    }

    let static_issues = validate::validate_static(
        &file.bundle.base.source,
        entry_hint(&file),
        &file.components,
        &file.extensions,
        file.bundle.strict,
    );
    let preflight_issues = validate::preflight(
        &file,
        &base_dir,
        &cache,
        repo_root.as_ref(),
        &trusted,
        a.allow_unsigned,
    );

    print_issues(&static_issues);
    print_issues(&preflight_issues);
    if validate::has_errors(&static_issues) || validate::has_errors(&preflight_issues) {
        eprintln!("check: FAILED");
        return Ok(2);
    }
    match resolve_all(
        &file,
        &base_dir,
        &cache,
        false,
        repo_root.as_ref(),
        &trusted,
        a.allow_unsigned,
    ) {
        Ok(r) => {
            let ri = validate::validate_resolved(&r.base, &r.comps, &r.exts, file.bundle.strict);
            print_issues(&ri);
            if validate::has_errors(&ri) {
                eprintln!("check: FAILED");
                return Ok(2);
            }
        }
        Err(e) => eprintln!("warn: {e:#}"),
    }
    println!("check: ok");
    Ok(0)
}

pub fn ls(a: LsArgs) -> Result<i32> {
    let (file, spec_path, cache) = load(&a.spec)?;
    let base_dir = spec_base_dir(&spec_path);
    let repo_root = open_repo_root_for(&file, a.repo)?;
    let trusted = load_trusted_all(&a.trusted_keys)?;

    let static_issues = validate::validate_static(
        &file.bundle.base.source,
        entry_hint(&file),
        &file.components,
        &file.extensions,
        file.bundle.strict,
    );
    let preflight_issues = validate::preflight(
        &file,
        &base_dir,
        &cache,
        repo_root.as_ref(),
        &trusted,
        a.allow_unsigned,
    );
    print_issues(&static_issues);
    print_issues(&preflight_issues);

    println!("Bundle:  {}", file.bundle.name);
    println!("Spec:    {}", spec_path.display());
    println!("Cache:   {}", cache.display());
    println!(
        "State:   {}",
        loader::bundle_state_dir(&file.bundle.name).display()
    );
    println!();

    println!("Components ({}):", file.components.len());
    for c in &file.components {
        let mode = match c.mode() {
            ComponentMode::Chroot => "chroot",
            ComponentMode::Instance => "instance",
            ComponentMode::Both => "both",
        };
        println!("  [{}] {:<8} {}", mode, c.name, c.source.origin());
        println!("       provide: {}", c.provide());
        if !c.bins.is_empty() {
            println!(
                "       bins:    {}",
                c.bins
                    .iter()
                    .map(|b| b.name())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        if let Some(sd) = c.socket_dir() {
            println!("       socket:  {}", sd);
        }
        if let Some(sd) = c.state_dir() {
            println!("       state:   {}", sd);
        }
        if let Some(d) = c.daemon() {
            println!("       daemon:  {}", d);
        }
        for fr in &c.files {
            let scope = fr.scope.as_deref().unwrap_or("base");
            println!("       file:    {} [{}]", fr.to, scope);
        }
    }
    println!();

    let _ = (a.json, cache);
    Ok(0)
}

pub fn add(a: AddArgs) -> Result<i32> {
    let spec_path = PathBuf::from(&a.spec);
    if !spec_path.is_file() {
        anyhow::bail!("bundle spec не найден: {}", spec_path.display());
    }
    let base_dir = spec_base_dir(&spec_path);
    let file = loader::load_bundle(&spec_path)?;
    if file.components.iter().any(|c| c.name == a.name) {
        anyhow::bail!("component `{}` уже присутствует", a.name);
    }

    let spec_rel = a
        .from_spec
        .clone()
        .unwrap_or_else(|| format!("./{}.appspec", a.name));
    let spec_abs = loader::resolve_relative(&spec_rel, &base_dir);
    let spec_exists = spec_abs.is_file();

    let provide = a.provide.clone().unwrap_or_else(|| a.name.clone());

    let block = format!(
        "[[components]]\n\
         name    = \"{name}\"\n\
         spec    = \"{spec_rel}\"\n\
         provide = \"{provide}\"\n",
        name = a.name,
        spec_rel = spec_rel,
        provide = provide
    );

    if a.dry_run {
        print!("{block}");
        return Ok(0);
    }

    let mut text = std::fs::read_to_string(&spec_path)?;
    if !text.ends_with('\n') {
        text.push('\n');
    }
    if !text.ends_with("\n\n") {
        text.push('\n');
    }
    text.push_str(&block);
    std::fs::write(&spec_path, text)?;

    println!("ok: component `{}` добавлен", a.name);
    if !spec_exists {
        eprintln!("ВНИМАНИЕ: {} не существует", spec_abs.display());
    }
    Ok(0)
}

pub fn remove(a: RemoveArgs) -> Result<i32> {
    let spec_path = PathBuf::from(&a.spec);
    if !spec_path.is_file() {
        anyhow::bail!("bundle spec не найден: {}", spec_path.display());
    }
    let file = loader::load_bundle(&spec_path)?;
    if !file.components.iter().any(|c| c.name == a.name) {
        anyhow::bail!("component `{}` не найден", a.name);
    }

    let text = std::fs::read_to_string(&spec_path)?;
    let lines: Vec<&str> = text.lines().collect();
    let (start, end) = locate_component_block(&lines, &a.name)
        .ok_or_else(|| anyhow!("не смог найти блок `{}`", a.name))?;

    let mut new_lines: Vec<&str> = Vec::with_capacity(lines.len());
    new_lines.extend_from_slice(&lines[..start]);
    new_lines.extend_from_slice(&lines[end..]);

    let mut out_lines: Vec<&str> = Vec::new();
    let mut prev_blank = false;
    for ln in new_lines {
        let blank = ln.trim().is_empty();
        if blank && prev_blank {
            continue;
        }
        out_lines.push(ln);
        prev_blank = blank;
    }
    let mut out = out_lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    std::fs::write(&spec_path, out)?;

    println!("ok: component `{}` удалён", a.name);
    Ok(0)
}

fn locate_component_block(lines: &[&str], name: &str) -> Option<(usize, usize)> {
    let mut i = 0;
    while i < lines.len() {
        if lines[i].starts_with("[[components]]") {
            let mut found = false;
            let mut j = i + 1;
            while j < lines.len() && !lines[j].starts_with('[') {
                if is_name_assignment(lines[j], name) {
                    found = true;
                    break;
                }
                j += 1;
            }
            if found {
                let mut k = i + 1;
                while k < lines.len() {
                    let lk = lines[k];
                    if lk.starts_with('[') {
                        if lk.starts_with("[components.") {
                            k += 1;
                            continue;
                        }
                        break;
                    }
                    k += 1;
                }
                return Some((i, k));
            }
        }
        i += 1;
    }
    None
}

fn is_name_assignment(line: &str, name: &str) -> bool {
    let t = line.trim();
    let Some((k, v)) = t.split_once('=') else {
        return false;
    };
    if k.trim() != "name" {
        return false;
    }
    v.trim().trim_start_matches('"').trim_end_matches('"') == name
}

fn set_exec(p: &std::path::Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut m = std::fs::metadata(p)?.permissions();
        m.set_mode(0o755);
        std::fs::set_permissions(p, m)?;
    }
    #[cfg(not(unix))]
    {
        let _ = p;
    }
    Ok(())
}
