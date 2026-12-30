mod bundle;
mod cache;
mod icons;
mod install;
mod macros;
mod ps;
mod repo;
mod spec;
mod templates;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{anyhow, bail, Context, Result};
use clap::{Parser, Subcommand};

use crate::spec::Spec;
use appspec::site;

// ===========================================================================
// CLI
// ===========================================================================

#[derive(Parser)]
#[command(
    name = "appspec",
    version,
    about = "Apptainer SIF builder from TOML spec"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
#[allow(clippy::large_enum_variant)]
enum Cmd {
    /// Сгенерировать Dockerfile + launcher (без сборки)
    Gen { spec: PathBuf },

    /// Сгенерировать и собрать SIF (package) или bundle-лаунчер
    ///
    /// Тип определяется по файлу: `[package]` → SIF, `[bundle]` → launcher.
    Build {
        spec: PathBuf,
        /// Для package: пересобрать, даже если SIF уже существует
        #[arg(short, long)]
        force: bool,
        /// Только для bundle: путь к генерируемому launcher
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Только для bundle: не собирать отсутствующие SIF и не скачивать
        #[arg(long)]
        no_build: bool,
        /// Только для bundle: не сверять bundle.lock.toml
        #[arg(long)]
        no_lock: bool,
        /// Только для bundle: требовать bundle.lock.toml и падать при drift
        #[arg(long, conflicts_with = "no_lock")]
        locked: bool,
        /// Только для bundle: корень репозитория для источников
        #[arg(long)]
        repo: Option<PathBuf>,
        /// Только для bundle: ed25519 pubkey для index.json (repeatable)
        #[arg(long = "trusted-key")]
        trusted_keys: Vec<PathBuf>,
        /// Только для bundle: принять неподписанный index.json
        #[arg(long)]
        allow_unsigned: bool,
    },

    /// Запустить: для обычного spec — SIF-лаунчер, для bundle — собранный bundle-лаунчер
    /// Запустить пакет из репозитория или локальный spec/bundle.
    /// Пакет: `foo`, `foo:1.0`, `foo:1.0-1`. Файл: `./foo.appspec`.
    Run {
        /// Имя пакета или путь к `.appspec`
        spec: String,
        /// Источник: PATH | http:// | ipns:// | ipfs:// | oci://
        #[arg(long)]
        from: Option<String>,
        /// Профиль из repos.toml
        #[arg(long)]
        profile: Option<String>,
        /// Локальный репозиторий (sink)
        #[arg(long)]
        root: Option<PathBuf>,
        /// ed25519 pubkey для проверки index.json (repeatable)
        #[arg(long = "trusted-key")]
        trusted_keys: Vec<PathBuf>,
        /// Принять неподписанный index.json
        #[arg(long)]
        allow_unsigned: bool,
        /// Разрешить сделать полученный из IPFS/IPNS пакет доступным через локальный kubo
        #[arg(long, alias = "share", conflicts_with = "no_share_ipfs")]
        share_ipfs: bool,
        /// Не предлагать и не шарить полученный из IPFS пакет
        #[arg(long, conflicts_with = "share_ipfs")]
        no_share_ipfs: bool,
        /// Ignore installed launchers and resolve/pull from the repository
        #[arg(long)]
        refresh: bool,
        /// Перед запуском пересобрать SIF, если spec/Dockerfile новее SIF
        /// (для локального `.appspec`; bundle и так пересобирается)
        #[arg(long)]
        build: bool,
        /// Только подготовить (pull + launcher), не запускать
        #[arg(long)]
        dry_run: bool,
        /// Аргументы, передаваемые запускаемому приложению (после `--`)
        #[arg(last = true)]
        args: Vec<String>,
    },

    /// Остановить instance, оставленный `appspec run` в режиме persist
    Stop { spec: PathBuf },

    /// build + run
    All {
        spec: PathBuf,
        /// Пересобрать, даже если SIF уже существует
        #[arg(short, long)]
        force: bool,
    },

    /// Удалить сгенерированные артефакты
    Clean {
        spec: PathBuf,
        /// Для bundle: удалить ещё и persistent state (home/logs)
        #[arg(long)]
        purge: bool,
    },

    /// Показать запущенные Apptainer instances
    Ps {
        /// JSON-вывод
        #[arg(long)]
        json: bool,
        /// Показать также host-процессы apptainer/singularity
        #[arg(long)]
        processes: bool,
    },

    /// Просмотр и очистка кеша (run, bundles, icons)
    Cache {
        #[command(subcommand)]
        cmd: cache::CacheCommand,
    },

    /// Установить SIF/bundle: локальный `.appspec` или пакет из репозитория
    Install {
        /// Путь к `.appspec` или имя пакета (`foo`, `foo:1.0`)
        spec: String,
        #[arg(long, conflicts_with_all = ["global", "custom"])]
        user: bool,
        #[arg(long, conflicts_with_all = ["user", "custom"])]
        global: bool,
        #[arg(long, conflicts_with_all = ["user", "global"])]
        custom: bool,
        #[arg(long)]
        no_desktop: bool,
        #[arg(long)]
        ipfs: bool,
        /// Источник для пакета: PATH | http:// | ipns:// | ipfs:// | oci://
        #[arg(long)]
        from: Option<String>,
        /// Профиль из repos.toml
        #[arg(long)]
        profile: Option<String>,
        /// Локальный репозиторий (sink)
        #[arg(long)]
        root: Option<PathBuf>,
        /// ed25519 pubkey для проверки index.json (repeatable)
        #[arg(long = "trusted-key")]
        trusted_keys: Vec<PathBuf>,
        /// Принять неподписанный index.json
        #[arg(long)]
        allow_unsigned: bool,
        /// Разрешить сделать полученный из IPFS/IPNS пакет доступным через локальный kubo
        #[arg(long, alias = "share", conflicts_with = "no_share_ipfs")]
        share_ipfs: bool,
        /// Не предлагать и не шарить полученный из IPFS пакет
        #[arg(long, conflicts_with = "share_ipfs")]
        no_share_ipfs: bool,
    },

    /// Удалить установленный пакет или локальный `.appspec`
    Uninstall {
        /// Путь к `.appspec` или имя установленного пакета
        spec: String,
        #[arg(long, conflicts_with = "global")]
        user: bool,
        #[arg(long, conflicts_with = "user")]
        global: bool,
    },

    /// Опубликовать SIF в IPFS и напечатать CID
    IpfsPublish {
        spec: PathBuf,
        #[arg(long)]
        no_pin: bool,
    },

    /// Композитные окружения: base + компоненты (spec|sif|cid|manifest|repo) + extensions
    Bundle {
        #[command(subcommand)]
        cmd: bundle::BundleCommand,
    },

    /// Статическая витрина пакетов репозитория
    Site {
        #[command(subcommand)]
        cmd: site::cli::Command,
    },

    /// Управление URI-схемой appspec://
    Scheme {
        #[command(subcommand)]
        cmd: SchemeCommand,
    },

    /// Управление локальным репозиторием SIF
    Repo {
        #[command(subcommand)]
        cmd: repo::RepoCommand,
    },

    /// Поиск пакетов в репозитории (name, name:ver)
    Search(repo::commands::SearchArgs),

    /// Сгенерировать shell-completion (bash, zsh, fish, elvish, powershell)
    ///
    /// Пример установки bash-completion:
    ///   appspec completions bash > /etc/bash_completion.d/appspec
    ///   # или (только для текущего пользователя):
    ///   mkdir -p ~/.local/share/bash-completion/completions
    ///   appspec completions bash > ~/.local/share/bash-completion/completions/appspec
    Completions {
        /// Целевой shell
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },

    /// Запустить MCP-сервер appspec (обёртка над appspec-mcp)
    ///
    /// Требует собранный `appspec-mcp` рядом с `appspec` или в PATH:
    /// `cargo build --release --workspace`.
    Mcp {
        /// Аргументы appspec-mcp (--config, --transport, --http-port, ...)
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
}

#[derive(Subcommand)]
enum SchemeCommand {
    /// Установить обработчик appspec://
    Install {
        /// Системная установка (/usr/share/applications)
        #[arg(long)]
        global: bool,
    },
    /// Удалить обработчик appspec://
    Uninstall {
        #[arg(long)]
        global: bool,
    },
    /// Показать статус обработчика
    Status,
}

// ===========================================================================
// main
// ===========================================================================

fn main() {
    let cli = Cli::parse();

    let result: Result<i32> = match cli.cmd {
        Cmd::Gen { spec } => cmd_gen(&spec).map(|_| 0),
        Cmd::Build {
            spec,
            force,
            output,
            no_build,
            no_lock,
            locked,
            repo,
            trusted_keys,
            allow_unsigned,
        } => cmd_build(
            &spec,
            BuildOpts {
                force,
                output,
                no_build,
                no_lock,
                locked,
                repo,
                trusted_keys,
                allow_unsigned,
            },
        )
        .map(|_| 0),
        Cmd::Run {
            spec,
            from,
            profile,
            root,
            trusted_keys,
            allow_unsigned,
            share_ipfs,
            no_share_ipfs,
            refresh,
            build,
            dry_run,
            args,
        } => cmd_run(
            &spec,
            from.as_deref(),
            profile.as_deref(),
            root.as_deref(),
            &trusted_keys,
            allow_unsigned,
            crate::repo::share::consent_from_flags(share_ipfs, no_share_ipfs),
            refresh,
            build,
            dry_run,
            &args,
        )
        .map(|_| 0),
        Cmd::Stop { spec } => cmd_stop(&spec).map(|_| 0),
        Cmd::All { spec, force } => {
            let s = spec.display().to_string();
            cmd_build(
                &spec,
                BuildOpts {
                    force,
                    ..Default::default()
                },
            )
            .and_then(|_| {
                cmd_run(
                    &s,
                    None,
                    None,
                    None,
                    &[],
                    false,
                    crate::repo::share::ShareConsent::No,
                    false,
                    false,
                    false,
                    &[],
                )
            })
            .map(|_| 0)
        }
        Cmd::Clean { spec, purge } => cmd_clean(&spec, purge).map(|_| 0),

        Cmd::Ps { json, processes } => ps::run(json, processes),
        Cmd::Cache { cmd } => cache::run(cmd),

        Cmd::Install {
            spec,
            user,
            global,
            custom,
            no_desktop,
            ipfs,
            from,
            profile,
            root,
            trusted_keys,
            allow_unsigned,
            share_ipfs,
            no_share_ipfs,
        } => {
            let _ = user;
            let scope = if global {
                install::Scope::Global
            } else if custom {
                install::Scope::Custom
            } else {
                install::Scope::User
            };
            let opts = install::InstallOpts {
                scope,
                with_desktop: !no_desktop,
                with_ipfs: ipfs,
            };
            if looks_like_spec_path(&spec) {
                install::install(Path::new(&spec), opts).map(|m| {
                    log(format!("installed: {} (scope={})", m.name, m.scope));
                    0
                })
            } else {
                install_package(
                    &spec,
                    opts,
                    from.as_deref(),
                    profile.as_deref(),
                    root.as_deref(),
                    &trusted_keys,
                    allow_unsigned,
                    crate::repo::share::consent_from_flags(share_ipfs, no_share_ipfs),
                )
            }
        }

        Cmd::Uninstall { spec, user, global } => {
            let _ = user;
            let scope = if global {
                install::Scope::Global
            } else {
                install::Scope::User
            };
            if looks_like_spec_path(&spec) {
                install::uninstall(Path::new(&spec), scope).map(|_| 0)
            } else {
                uninstall_package(&spec, scope)
            }
        }

        Cmd::IpfsPublish { spec, no_pin } => cmd_ipfs_publish(&spec, no_pin).map(|_| 0),

        Cmd::Completions { shell } => {
            use clap::CommandFactory;
            let mut cmd = Cli::command();
            clap_complete::generate(shell, &mut cmd, "appspec", &mut std::io::stdout());
            Ok(0)
        }

        Cmd::Mcp { args } => cmd_mcp(&args).map(|_| 0),

        Cmd::Bundle { cmd } => bundle::run(cmd),
        Cmd::Site { cmd } => site::run(cmd),
        Cmd::Scheme { cmd } => cmd_scheme(cmd).map(|_| 0),

        Cmd::Repo { cmd } => match cmd {
            repo::RepoCommand::Add(a) => cmd_repo_add(a),
            other => repo::run(other),
        },
        Cmd::Search(a) => repo::commands::search(a).map(|_| 0),
    };

    match result {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("\x1b[1;31m[appspec]\x1b[0m {e:#}");
            std::process::exit(1);
        }
    }
}

// ===========================================================================
// helpers
// ===========================================================================

pub(crate) fn log(msg: impl AsRef<str>) {
    eprintln!("\x1b[1;36m[appspec]\x1b[0m {}", msg.as_ref());
}

/// Загрузка spec с раскрытием макросов `%{name}`, `%{?name}`,
/// `%{name:default}` и `%%`.
///
/// Порядок: читаем TOML как `toml::Value`, прогоняем через
/// `macros::expand_all`, конвертируем в `Spec`, при необходимости
/// квалифицируем base-образ.
pub(crate) fn load_spec(path: &Path) -> Result<Spec> {
    let text =
        fs::read_to_string(path).with_context(|| format!("reading spec {}", path.display()))?;
    load_spec_from_text(&text).with_context(|| format!("in {}", path.display()))
}

pub(crate) fn load_spec_from_text(text: &str) -> Result<Spec> {
    let mut value: toml::Value = toml::from_str(text).context("parsing spec")?;
    macros::expand_all(&mut value).context("expanding macros")?;
    let mut spec: Spec = value.try_into().context("converting spec")?;
    spec.validate().context("validating spec")?;
    spec.build.qualify_base_image();
    Ok(spec)
}

pub(crate) fn spec_dir(spec_path: &Path) -> PathBuf {
    spec_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Тип spec-файла: обычный (`[package]`) или bundle (`[bundle]`).
fn spec_kind(path: &Path) -> Result<SpecKind> {
    let text =
        fs::read_to_string(path).with_context(|| format!("reading spec {}", path.display()))?;
    let v: toml::Value =
        toml::from_str(&text).with_context(|| format!("parsing spec {}", path.display()))?;
    let has_bundle = v.get("bundle").is_some();
    let has_package = v.get("package").is_some();
    Ok(match (has_bundle, has_package) {
        (true, false) => SpecKind::Bundle,
        (false, true) => SpecKind::App,
        (true, true) => bail!(
            "{}: содержит и [bundle], и [package] — не могу определить тип",
            path.display()
        ),
        (false, false) => bail!(
            "{}: нет ни [package], ни [bundle] — не похоже на spec",
            path.display()
        ),
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum SpecKind {
    App,
    Bundle,
}

fn bundle_name(path: &Path) -> Result<String> {
    let text = fs::read_to_string(path)?;
    let v: toml::Value = toml::from_str(&text)?;
    v.get("bundle")
        .and_then(|b| b.get("name"))
        .and_then(|n| n.as_str())
        .map(str::to_owned)
        .ok_or_else(|| {
            anyhow!(
                "{}: [bundle].name отсутствует или не строка",
                path.display()
            )
        })
}

// ---------------------------------------------------------------------------
// Engine detection
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
enum Engine {
    Docker,
    Podman,
    Buildah,
}

impl Engine {
    fn binary(&self) -> &'static str {
        match self {
            Engine::Docker => "docker",
            Engine::Podman => "podman",
            Engine::Buildah => "buildah",
        }
    }
}

fn detect_engine() -> Result<Engine> {
    if let Ok(want) = std::env::var("APPSPEC_ENGINE") {
        let e = match want.as_str() {
            "docker" => Engine::Docker,
            "podman" => Engine::Podman,
            "buildah" => Engine::Buildah,
            other => bail!("APPSPEC_ENGINE={other} не поддерживается"),
        };
        if !which(e.binary()) {
            bail!("APPSPEC_ENGINE={} но бинарь не найден в PATH", e.binary());
        }
        return Ok(e);
    }

    for (name, engine) in [
        ("buildah", Engine::Buildah),
        ("podman", Engine::Podman),
        ("docker", Engine::Docker),
    ] {
        if which(name) {
            return Ok(engine);
        }
    }
    bail!("ни docker, ни podman, ни buildah не найдены в PATH")
}

fn which(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|p| p.join(name).is_file()))
}

fn run(args: &[&str]) -> Result<()> {
    log(format!("$ {}", args.join(" ")));
    let status = Command::new(args[0])
        .args(&args[1..])
        .status()
        .with_context(|| format!("failed to spawn {}", args[0]))?;
    if !status.success() {
        bail!("command failed: {}", args.join(" "));
    }
    Ok(())
}

#[cfg(unix)]
pub(crate) fn set_exec(p: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut perm = fs::metadata(p)?.permissions();
    perm.set_mode(0o755);
    fs::set_permissions(p, perm)?;
    Ok(())
}

#[cfg(not(unix))]
fn set_exec(_: &Path) -> Result<()> {
    Ok(())
}

// ---------------------------------------------------------------------------
// build / export image (engine-specific)
// ---------------------------------------------------------------------------

fn build_image(engine: Engine, df: &Path, dir: &Path, image: &str) -> Result<()> {
    let df_str = df.to_str().context("non-UTF-8 Dockerfile path")?;
    let dir_str = dir.to_str().context("non-UTF-8 build context")?;

    match engine {
        Engine::Docker | Engine::Podman => run(&[
            engine.binary(),
            "build",
            "--network",
            "host",
            "--no-cache",
            "-t",
            image,
            "-f",
            df_str,
            dir_str,
        ]),
        Engine::Buildah => run(&[
            "buildah",
            "bud",
            "--no-cache",
            "--format",
            "oci",
            "-t",
            image,
            "-f",
            df_str,
            dir_str,
        ]),
    }
}

fn export_image(engine: Engine, image: &str, tar: &Path) -> Result<String> {
    let tar_str = tar.to_str().context("non-UTF-8 tar path")?;

    match engine {
        Engine::Docker | Engine::Podman => {
            run(&[engine.binary(), "save", image, "-o", tar_str])?;
            Ok(format!("docker-archive://{tar_str}"))
        }
        Engine::Buildah => {
            let tag = image.rsplit(':').next().unwrap_or("latest");
            let uri = format!("oci-archive:{tar_str}:{tag}");
            run(&["buildah", "push", image, &uri])?;
            Ok(format!("oci-archive://{tar_str}"))
        }
    }
}

// ===========================================================================
// commands
// ===========================================================================

fn cmd_gen(spec_path: &Path) -> Result<()> {
    match spec_kind(spec_path)? {
        SpecKind::App => cmd_gen_app(spec_path),
        SpecKind::Bundle => cmd_gen_bundle(spec_path),
    }
}

fn write_if_changed(path: &Path, content: impl AsRef<[u8]>) -> Result<bool> {
    let content = content.as_ref();
    if let Ok(old) = fs::read(path) {
        if old == content {
            return Ok(false);
        }
    }
    fs::write(path, content).with_context(|| format!("writing {}", path.display()))?;
    Ok(true)
}

fn cmd_gen_app(spec_path: &Path) -> Result<()> {
    let spec = load_spec(spec_path)?;
    let dir = spec_dir(spec_path);
    let name = &spec.package.name;

    let df_path = dir.join(format!("Dockerfile.{name}"));
    let rl_path = dir.join(format!("run.{name}.sh"));

    // CHANGED: передаём spec_path для метаданных (SHA-256 + base64 спека)
    let df = templates::render_dockerfile(&spec, &dir, spec_path)?;
    let rl = templates::render_launcher(&spec, &dir)?;

    let df_changed = write_if_changed(&df_path, df)?;
    let rl_changed = write_if_changed(&rl_path, rl)?;
    set_exec(&rl_path)?;

    if df_changed {
        log(format!("Wrote {}", df_path.display()));
    }
    if rl_changed {
        log(format!("Wrote {}", rl_path.display()));
    }
    Ok(())
}

fn cmd_gen_bundle(bundle_path: &Path) -> Result<()> {
    use crate::bundle;
    let args = bundle::commands::BuildArgs {
        spec: bundle_path.display().to_string(),
        output: None,
        no_build: true,
        no_lock: false,
        locked: false,
        repo: None,
        trusted_keys: Vec::new(),
        allow_unsigned: false,
    };
    let code = bundle::commands::build(args)?;
    if code != 0 {
        bail!("bundle gen завершился с кодом {code}");
    }
    Ok(())
}

#[derive(Default)]
struct BuildOpts {
    force: bool,
    output: Option<PathBuf>,
    no_build: bool,
    no_lock: bool,
    locked: bool,
    repo: Option<PathBuf>,
    trusted_keys: Vec<PathBuf>,
    allow_unsigned: bool,
}

fn cmd_build(spec_path: &Path, opts: BuildOpts) -> Result<()> {
    match spec_kind(spec_path)? {
        SpecKind::App => {
            let mut bundle_only = Vec::new();
            if opts.output.is_some() {
                bundle_only.push("--output");
            }
            if opts.no_build {
                bundle_only.push("--no-build");
            }
            if opts.no_lock {
                bundle_only.push("--no-lock");
            }
            if opts.locked {
                bundle_only.push("--locked");
            }
            if opts.repo.is_some() {
                bundle_only.push("--repo");
            }
            if !opts.trusted_keys.is_empty() {
                bundle_only.push("--trusted-key");
            }
            if opts.allow_unsigned {
                bundle_only.push("--allow-unsigned");
            }
            if !bundle_only.is_empty() {
                bail!(
                    "{}: {} применимы только к bundle-спекам",
                    spec_path.display(),
                    bundle_only.join(", ")
                );
            }
            cmd_build_app(spec_path, opts.force)
        }
        SpecKind::Bundle => cmd_build_bundle(spec_path, opts),
    }
}

fn file_mtime(path: &Path) -> Option<std::time::SystemTime> {
    fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// SIF is stale when it is missing or the spec/Dockerfile is newer.
fn sif_needs_rebuild(spec_path: &Path, sif: &Path, dockerfile: &Path) -> bool {
    let Some(sif_mtime) = file_mtime(sif) else {
        return true;
    };
    [spec_path, dockerfile]
        .iter()
        .any(|p| file_mtime(p).is_some_and(|t| t > sif_mtime))
}

fn cmd_build_app(spec_path: &Path, force: bool) -> Result<()> {
    let spec = load_spec(spec_path)?;
    let dir = spec_dir(spec_path);
    let sif = dir.join(spec.sif_file());

    cmd_gen_app(spec_path)?;

    let name = &spec.package.name;
    let df = dir.join(format!("Dockerfile.{name}"));

    if sif.is_file() && !force {
        if !sif_needs_rebuild(spec_path, &sif, &df) {
            log(format!("SIF уже свежий: {}", sif.display()));
            return Ok(());
        }
        log(format!(
            "spec/Dockerfile новее SIF — пересобираю {}",
            sif.display()
        ));
    }

    let engine = detect_engine()?;
    log(format!("engine: {:?}", engine));

    let image = spec.image_name();
    let tar = dir.join(format!("{name}.tar"));

    log(format!("Building image {image}…"));
    build_image(engine, &df, &dir, &image)?;

    log(format!("Exporting image to {}…", tar.display()));
    let source_uri = export_image(engine, &image, &tar)?;

    // Пишем временный файл и передаём его через --startscript.
    // Apptainer ставит свой дефолтный startscript при сборке из OCI/tar
    // и игнорирует /.singularity.d/startscript из образа. В версиях,
    // где есть флаг `--startscript` — передаём его флагом. В остальных
    // (Apptainer ≥ 1.x, где startscript задаётся только через .def-секцию
    // `%startscript`) — применяем fallback через sandbox.
    let ss_body = "#!/bin/sh\n\
                   if [ \"$#\" -gt 0 ]; then exec \"$@\"; fi\n\
                   while true; do sleep 3600; done\n";

    let startscript_path = dir.join(format!(".{name}.startscript"));
    fs::write(&startscript_path, ss_body)
        .with_context(|| format!("writing {}", startscript_path.display()))?;
    set_exec(&startscript_path)?;

    let has_startscript_flag = apptainer_supports_startscript();

    if has_startscript_flag {
        log(format!("Building Apptainer SIF {}…", sif.display()));
        let result = run(&[
            "apptainer",
            "build",
            "--force",
            "--startscript",
            startscript_path
                .to_str()
                .context("non-UTF-8 startscript path")?,
            sif.to_str().context("non-UTF-8 SIF path")?,
            &source_uri,
        ]);
        let _ = fs::remove_file(&startscript_path);
        result?;
    } else {
        // Fallback: Apptainer не поддерживает --startscript как флаг,
        // startscript задаётся только через .def-секцию `%startscript`.
        // Последовательность:
        //   1. Собрать SIF из OCI/tar обычным способом.
        //   2. Распаковать SIF в sandbox.
        //   3. Переписать /.singularity.d/startscript и runscript.
        //   4. Упаковать sandbox обратно в SIF.
        let _ = fs::remove_file(&startscript_path);

        log(format!(
            "Building Apptainer SIF {} (pass 1: from OCI)…",
            sif.display()
        ));
        run(&[
            "apptainer",
            "build",
            "--force",
            sif.to_str().context("non-UTF-8 SIF path")?,
            &source_uri,
        ])?;

        patch_startscript_via_sandbox(&sif, ss_body, name, &dir)?;
    }

    let _ = fs::remove_file(&tar);
    log(format!("SIF готов: {}", sif.display()));
    Ok(())
}

/// Проверить, поддерживает ли `apptainer build` флаг `--startscript`.
///
/// На Apptainer 1.x такого флага нет — startscript задаётся только
/// через секцию `%startscript` в `.def`-файле. Функция ищет точное
/// совпадение с `--startscript` (с двумя дефисами). `%startscript`
/// (с процентом) не подходит — значит fallback.
fn apptainer_supports_startscript() -> bool {
    Command::new("apptainer")
        .args(["build", "--help"])
        .output()
        .ok()
        .map(|o| {
            let stdout = String::from_utf8_lossy(&o.stdout);
            let stderr = String::from_utf8_lossy(&o.stderr);
            stdout.contains("--startscript") || stderr.contains("--startscript")
        })
        .unwrap_or(false)
}

/// Fallback для Apptainer без `--startscript`: собрать SIF как sandbox,
/// переписать `/.singularity.d/startscript`, упаковать обратно в SIF.
///
/// Требует, чтобы `sif` уже существовал. Вызывающий обязан сначала
/// собрать SIF из OCI/tar обычным `apptainer build`.
fn patch_startscript_via_sandbox(sif: &Path, ss_body: &str, name: &str, dir: &Path) -> Result<()> {
    let sandbox = dir.join(format!(".{name}.sandbox.tmp"));
    let _ = fs::remove_dir_all(&sandbox);

    // 1) Разбираем SIF в sandbox.
    log(format!(
        "  [startscript] extracting {} → sandbox",
        sif.display()
    ));
    run(&[
        "apptainer",
        "build",
        "--force",
        "--sandbox",
        sandbox.to_str().context("non-UTF-8 sandbox path")?,
        sif.to_str().context("non-UTF-8 SIF path")?,
    ])?;

    // 2) Кладём наш startscript и runscript.
    let ss = sandbox.join(".singularity.d/startscript");
    let rs = sandbox.join(".singularity.d/runscript");
    fs::create_dir_all(ss.parent().unwrap())?;
    fs::write(&ss, ss_body).with_context(|| format!("writing {}", ss.display()))?;
    set_exec(&ss)?;
    fs::copy(&ss, &rs).with_context(|| format!("copy to {}", rs.display()))?;

    // 3) Пакуем sandbox назад в SIF (в тот же файл, --force перезапишет).
    let _ = fs::remove_file(sif);
    log(format!(
        "  [startscript] repacking sandbox → {}",
        sif.display()
    ));
    run(&[
        "apptainer",
        "build",
        "--force",
        sif.to_str().context("non-UTF-8 SIF path")?,
        sandbox.to_str().context("non-UTF-8 sandbox path")?,
    ])?;

    // 4) Чистим временный sandbox.
    let _ = fs::remove_dir_all(&sandbox);

    log(format!("  [startscript] patched: {}", sif.display()));
    Ok(())
}

fn cmd_build_bundle(bundle_path: &Path, opts: BuildOpts) -> Result<()> {
    use crate::bundle;
    if opts.force {
        log("bundle: --force не требуется — launcher пересобирается всегда");
    }
    let args = bundle::commands::BuildArgs {
        spec: bundle_path.display().to_string(),
        output: opts.output.map(|p| p.display().to_string()),
        no_build: opts.no_build,
        no_lock: opts.no_lock,
        locked: opts.locked,
        repo: opts.repo,
        trusted_keys: opts.trusted_keys,
        allow_unsigned: opts.allow_unsigned,
    };
    let code = bundle::commands::build(args)?;
    if code != 0 {
        bail!("сборка bundle завершилась с кодом {code}");
    }
    Ok(())
}

fn is_package_name(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    if s.contains('/') || s.starts_with('.') || s.starts_with('~') || s.ends_with(".appspec") {
        return false;
    }
    true
}

/// `repo add` accepts SIFs and bundle specs. Bundle publishing lives in
/// `bundle::publish` (repo integration tests compile `src/repo` standalone).
enum AddKind {
    Sif,
    AppSpec,
    Bundle,
}

fn classify_add(path: &Path) -> Result<AddKind> {
    let Ok(text) = fs::read_to_string(path) else {
        return Ok(AddKind::Sif);
    };
    let Ok(v) = toml::from_str::<toml::Value>(&text) else {
        return Ok(AddKind::Sif);
    };
    match (v.get("bundle").is_some(), v.get("package").is_some()) {
        (true, true) => bail!(
            "{}: contains both [bundle] and [package] — cannot classify",
            path.display()
        ),
        (true, false) => Ok(AddKind::Bundle),
        (false, true) => Ok(AddKind::AppSpec),
        (false, false) => Ok(AddKind::Sif),
    }
}

/// `.appspec` → SIF (build if missing/stale, unless `--no-build`).
fn resolve_app_spec_sif(path: &Path, allow_build: bool) -> Result<PathBuf> {
    let file_name = path
        .file_name()
        .ok_or_else(|| anyhow!("invalid spec path: {}", path.display()))?
        .to_string_lossy()
        .to_string();
    let base_dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let src = bundle::model::SourceSpec {
        spec: Some(file_name),
        ..Default::default()
    };
    let cache = run_cache_dir();
    let resolved = bundle::loader::resolve_source(
        &src,
        &cache,
        base_dir,
        allow_build,
        &format!("repo add {}", path.display()),
        None,
        &[],
        false,
    )?;
    Ok(resolved.sif)
}

fn bundle_local_spec_paths(path: &Path) -> Result<Vec<PathBuf>> {
    let file = bundle::loader::load_bundle(path)?;
    let base_dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut sources: Vec<&bundle::model::SourceSpec> = vec![&file.bundle.base.source];
    sources.extend(file.components.iter().map(|c| &c.source));
    let mut out: Vec<PathBuf> = Vec::new();
    for src in sources {
        let Some(s) = &src.spec else { continue };
        match bundle::loader::classify_spec_source(s) {
            bundle::loader::SpecSource::LocalPath(_) | bundle::loader::SpecSource::Ambiguous(_) => {
                let p = bundle::loader::resolve_relative(s, base_dir);
                if p.is_file() && !out.contains(&p) {
                    out.push(p);
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

fn force_build_spec(path: &Path) -> Result<()> {
    let exe = std::env::current_exe().context("determining appspec executable")?;
    let status = Command::new(exe)
        .arg("build")
        .arg("--force")
        .arg(path)
        .status()
        .with_context(|| format!("spawning `appspec build --force {}`", path.display()))?;
    if !status.success() {
        bail!("`appspec build --force {}` failed", path.display());
    }
    Ok(())
}

fn bundle_dep_params<'a>(sif: &'a Path, force: bool, pin_ipfs: bool) -> repo::add::AddParams<'a> {
    repo::add::AddParams {
        sif,
        arch: None,
        release_suffix: None,
        force,
        pin_ipfs,
        tag: None,
    }
}

fn publish_bundle_deps(
    root: &repo::layout::RepoRoot,
    bundles: &[PathBuf],
    allow_build: bool,
    pin_ipfs: bool,
    force: bool,
) -> Result<bool> {
    let mut changed = false;
    for bundle in bundles {
        for spec in bundle_local_spec_paths(bundle)? {
            // If the package is already in the repo with a blob, keep it;
            // publishing a dependency is only needed for missing entries.
            if let Ok(spec_obj) = crate::load_spec(&spec) {
                let pkg = spec_obj.package.name.to_ascii_lowercase();
                let ver_spec = match &spec_obj.package.release {
                    Some(r) => format!("{}-{}", spec_obj.package.version, r),
                    None => spec_obj.package.version.clone(),
                };
                if let Ok(text) = fs::read_to_string(root.index_path()) {
                    if let Ok(index) = serde_json::from_str::<crate::repo::meta::IndexV1>(&text) {
                        if let Ok((_, v)) =
                            crate::repo::run_package::pick_version(&index, &pkg, Some(&ver_spec))
                        {
                            if repo::util::blob_path(&root.path, &v.sif_sha256).is_file() {
                                continue;
                            }
                        }
                    }
                }
            }
            let mut sif = resolve_app_spec_sif(&spec, allow_build)?;
            let out = match repo::add::add_one(root, bundle_dep_params(&sif, force, pin_ipfs)) {
                Ok(o) => o,
                Err(e) if allow_build && format!("{e:#}").contains("missing required label") => {
                    log(format!(
                        "dependency SIF {} has no labels; rebuilding {}",
                        sif.display(),
                        spec.display()
                    ));
                    force_build_spec(&spec)?;
                    sif = resolve_app_spec_sif(&spec, true)?;
                    repo::add::add_one(root, bundle_dep_params(&sif, force, pin_ipfs))
                        .with_context(|| {
                            format!("auto-publishing {} (SIF {})", spec.display(), sif.display())
                        })?
                }
                Err(e) => {
                    return Err(e).with_context(|| {
                        format!("auto-publishing {} (SIF {})", spec.display(), sif.display())
                    })
                }
            };
            if !out.already_present {
                log(format!(
                    "dependency added: {}:{}-{}",
                    out.name, out.version, out.release
                ));
                changed = true;
            }
        }
    }
    if changed {
        repo::index_build::rebuild_all(root)?;
    }
    Ok(changed)
}

fn cmd_repo_add(mut a: repo::commands::AddArgs) -> Result<i32> {
    let mut sif = Vec::new();
    let mut specs = Vec::new();
    let mut bundles = Vec::new();
    for p in a.sif.drain(..) {
        match classify_add(&p)? {
            AddKind::Sif => sif.push(p),
            AddKind::AppSpec => specs.push(p),
            AddKind::Bundle => bundles.push(p),
        }
    }
    for spec in specs {
        sif.push(resolve_app_spec_sif(&spec, !a.no_build)?);
    }
    if sif.is_empty() && bundles.is_empty() {
        bail!("no SIF, .appspec or bundle arguments");
    }

    if !sif.is_empty() {
        let mut sif_args = a.clone();
        sif_args.sif = sif;
        repo::commands::add(sif_args)?;
    }
    if bundles.is_empty() {
        return Ok(0);
    }

    let root = repo::commands::require_local_root(a.root.clone(), None, "add")?;
    let _lock = repo::util::FileLock::acquire(&root.lock_path())?;
    let mut changed = if a.no_deps {
        false
    } else {
        publish_bundle_deps(&root, &bundles, !a.no_build, a.pin_ipfs, a.force)?
    };
    let opts = bundle::publish::AddOpts {
        version: a.version.as_deref(),
        release: a.bundle_release.as_deref(),
        epoch: a.bundle_epoch,
        force: a.force,
        pin_ipfs: a.pin_ipfs,
    };
    changed |= bundle::publish::add_bundles(&root, &bundles, &opts)?;
    if changed {
        repo::index_build::rebuild_all(&root)?;
    }
    Ok(0)
}

#[allow(clippy::too_many_arguments)]
fn cmd_run(
    spec: &str,
    from: Option<&str>,
    profile: Option<&str>,
    root: Option<&Path>,
    trusted_keys: &[PathBuf],
    allow_unsigned: bool,
    share_consent: crate::repo::share::ShareConsent,
    refresh: bool,
    build: bool,
    dry_run: bool,
    app_args: &[String],
) -> Result<()> {
    if let Some(cid) = spec.strip_prefix("appspec://") {
        return cmd_run_appspec_uri(cid, dry_run, app_args);
    }
    if is_package_name(spec) {
        if build {
            log("warning: --build applies only to local .appspec; package run uses the repository version");
        }
        return cmd_run_package(
            spec,
            from,
            profile,
            root,
            trusted_keys,
            allow_unsigned,
            share_consent,
            refresh,
            dry_run,
            app_args,
        );
    }
    if dry_run {
        bail!("--dry-run applies to package names, not file paths");
    }
    let spec_path = Path::new(spec);
    match spec_kind(spec_path)? {
        SpecKind::App => cmd_run_app(spec_path, build, app_args),
        SpecKind::Bundle => {
            if build {
                log("bundle: --build не требуется — bundle build сам обновляет SIF");
            }
            cmd_run_bundle(spec_path, app_args)
        }
    }
}

fn writable_dir(p: &Path) -> bool {
    if fs::create_dir_all(p).is_err() {
        return false;
    }
    let probe = p.join(format!(".write-probe-{}", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn run_cache_candidates() -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(v) = std::env::var("XDG_CACHE_HOME") {
        if !v.is_empty() {
            candidates.push(PathBuf::from(v).join("appspec/run"));
        }
    }
    if let Ok(h) = std::env::var("HOME") {
        if !h.is_empty() {
            candidates.push(PathBuf::from(h).join(".cache/appspec/run"));
        }
    }
    if let Ok(v) = std::env::var("XDG_RUNTIME_DIR") {
        if !v.is_empty() {
            candidates.push(PathBuf::from(v).join("appspec/run"));
        }
    }
    let uid = unsafe { libc::geteuid() };
    candidates.push(PathBuf::from(format!("/tmp/appspec-run-{uid}")));
    candidates.push(PathBuf::from("/tmp/appspec-run"));
    candidates
}

/// Existing run-cache roots without creating anything (for `cache ls/clean`).
pub(crate) fn run_cache_existing_roots() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for p in run_cache_candidates() {
        if p.is_dir() && !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// Writable cache directory for launchers/install staging.
/// Falls back to `$XDG_RUNTIME_DIR` and `/tmp` when the home cache is
/// read-only (e.g. CI runners with an unwritable `$HOME`).
pub(crate) fn run_cache_dir() -> PathBuf {
    let mut candidates = run_cache_candidates();

    for c in &candidates {
        if writable_dir(c) {
            return c.clone();
        }
    }
    candidates.remove(0)
}

fn open_local_repo_for_run(root: Option<&Path>) -> Result<crate::repo::layout::RepoRoot> {
    let root_path = match root {
        Some(p) => p.to_path_buf(),
        None => match std::env::var_os("APPSPEC_REPO") {
            Some(v) => {
                let s = v.to_string_lossy().to_string();
                if s.is_empty() || s.contains("://") {
                    crate::repo::default_root()
                } else {
                    PathBuf::from(s)
                }
            }
            None => crate::repo::default_root(),
        },
    };
    if root_path.join("index.json").is_file() {
        return crate::repo::layout::RepoRoot::open(&root_path);
    }
    // bootstrap empty repo
    fs::create_dir_all(root_path.join("blobs/sha256"))?;
    fs::create_dir_all(root_path.join("packages"))?;
    fs::create_dir_all(root_path.join("refs"))?;
    fs::create_dir_all(root_path.join("index"))?;
    let _ = fs::write(root_path.join("index/.keep"), b"");
    let empty = crate::repo::meta::IndexV1 {
        schema: 1,
        repo: "local/auto".into(),
        updated: crate::repo::util::now_iso8601(),
        generator: format!("appspec {}", env!("CARGO_PKG_VERSION")),
        signature: String::new(),
        packages: Default::default(),
    };
    fs::write(
        root_path.join("index.json"),
        serde_json::to_vec_pretty(&empty)?,
    )?;
    crate::repo::layout::RepoRoot::open(&root_path)
}

fn resolve_run_sources(from: Option<&str>, profile: Option<&str>) -> Result<Vec<String>> {
    if let Some(f) = from {
        return Ok(vec![f.to_string()]);
    }
    if let Some(pname) = profile {
        let (_, cc) = crate::repo::config::find_client_config(None)
            .with_context(|| format!("loading client config for profile `{}`", pname))?;
        let p = cc
            .profile(pname)
            .ok_or_else(|| anyhow!("unknown profile `{}`", pname))?;
        return crate::repo::commands::profile_sources(p);
    }
    if let Ok(v) = std::env::var("APPSPEC_REPO") {
        if !v.is_empty() {
            if crate::repo::overlay::is_url_like(&v) {
                return Ok(vec![v]);
            }
            if let Ok((_, cc)) = crate::repo::config::find_client_config(None) {
                if let Some(p) = cc.profile(&v) {
                    return crate::repo::commands::profile_sources(p);
                }
            }
        }
    }
    if let Ok((_, cc)) = crate::repo::config::find_client_config(None) {
        if let Some(def) = &cc.default {
            if let Some(p) = cc.profile(def) {
                return crate::repo::commands::profile_sources(p);
            }
        }
    }
    Ok(Vec::new())
}

fn pin_bundle_source(
    table: &mut toml::value::Table,
    source: &crate::bundle::manifest::ManifestSource,
) -> Result<()> {
    for key in ["spec", "sif", "cid", "manifest", "repo"] {
        table.remove(key);
    }
    if let Some(r) = source.resolved.strip_prefix("repo:") {
        table.insert("spec".into(), toml::Value::String(r.to_string()));
    } else if let Some(c) = source.resolved.strip_prefix("cid:") {
        table.insert("cid".into(), toml::Value::String(c.to_string()));
    } else {
        bail!(
            "bundle manifest source `{}` is not portable",
            source.resolved
        );
    }
    Ok(())
}

fn infer_extension_kind(table: &toml::value::Table) -> &'static str {
    let candidate = table
        .get("file")
        .or_else(|| table.get("url"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if candidate.ends_with(".vsix") {
        "vsix"
    } else if candidate.ends_with(".zip")
        || candidate.ends_with(".tar")
        || candidate.ends_with(".tar.gz")
        || candidate.ends_with(".tgz")
        || candidate.ends_with(".tar.xz")
        || candidate.ends_with(".tar.bz2")
    {
        "archive"
    } else if !candidate.is_empty() {
        "file"
    } else {
        "vsix"
    }
}

/// Run a bundle package from a repository: pull if needed, replace refs with
/// the manifest's canonical `name:version-release`, build and launch.
#[allow(clippy::too_many_arguments)]
fn cmd_run_bundle_package(
    local_root: &crate::repo::layout::RepoRoot,
    name: &str,
    ver_key: &str,
    _v: &crate::repo::meta::IndexVersion,
    origin: &str,
    trusted_keys: &[PathBuf],
    allow_unsigned: bool,
    share_consent: crate::repo::share::ShareConsent,
    dry_run: bool,
    app_args: &[String],
) -> Result<()> {
    let pkg_dir = local_root.packages_dir().join(name).join(ver_key);
    if !pkg_dir.join("manifest.json").is_file() || !pkg_dir.join("spec.appspec").is_file() {
        log(format!("pull bundle {}:{} from {}", name, ver_key, origin));
        let opts = crate::repo::pull::PullOpts {
            sources: vec![origin.to_string()],
            via: None,
            spec_only: false,
            sif_out: None,
            trusted_key: trusted_keys.first().cloned(),
            allow_unsigned,
            share_consent,
        };
        crate::repo::pull::pull(local_root, &format!("{}:{}", name, ver_key), opts)?;
    } else if crate::repo::share::is_network_origin(origin) {
        let _ = crate::repo::share::maybe_share_after_pull(
            local_root,
            name,
            ver_key,
            origin,
            &[],
            share_consent,
        )?;
    }

    let spec_text = fs::read_to_string(pkg_dir.join("spec.appspec"))?;
    let manifest_text = fs::read_to_string(pkg_dir.join("manifest.json"))?;
    let manifest: crate::bundle::manifest::BundleManifestV1 =
        serde_json::from_str(&manifest_text).context("parsing bundle manifest.json")?;
    let mut value: toml::Value =
        toml::from_str(&spec_text).context("parsing published bundle spec")?;

    if let Some(base) = value
        .get_mut("bundle")
        .and_then(|b| b.get_mut("base"))
        .and_then(|b| b.as_table_mut())
    {
        pin_bundle_source(base, &manifest.base)?;
    }
    if let Some(components) = value.get_mut("components").and_then(|c| c.as_array_mut()) {
        for c in components {
            let Some(table) = c.as_table_mut() else {
                continue;
            };
            let cname = table
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if let Some(mc) = manifest.components.iter().find(|x| x.name == cname) {
                pin_bundle_source(table, &mc.source)?;
            }
        }
    }
    if let Some(extensions) = value.get_mut("extensions").and_then(|e| e.as_array_mut()) {
        for ext in extensions {
            let Some(table) = ext.as_table_mut() else {
                continue;
            };
            let name = table
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let Some(me) = manifest.extensions.iter().find(|x| x.name == name) else {
                continue;
            };
            let kind = me
                .kind
                .clone()
                .unwrap_or_else(|| infer_extension_kind(table).to_string());
            table.remove("file");
            table.remove("cid");
            table.remove("url");
            table.insert("type".into(), toml::Value::String(kind));
            if let Some(cid) = &me.cid {
                table.insert("cid".into(), toml::Value::String(cid.clone()));
            } else if let Some(url) = &me.url {
                table.insert("url".into(), toml::Value::String(url.clone()));
            }
        }
    }

    let safe = format!("{}.{}", name, ver_key).replace('/', "_");
    let run_dir = run_cache_dir().join(format!("bundle.{}", safe));
    fs::create_dir_all(&run_dir)?;
    let spec_path = run_dir.join("bundle.appspec");
    fs::write(&spec_path, toml::to_string_pretty(&value)?)?;
    log(format!("bundle spec: {}", spec_path.display()));

    let args = bundle::commands::BuildArgs {
        spec: spec_path.display().to_string(),
        output: None,
        no_build: false,
        no_lock: true,
        locked: false,
        repo: Some(local_root.path.clone()),
        trusted_keys: trusted_keys.to_vec(),
        allow_unsigned,
    };
    let code = bundle::commands::build(args)?;
    if code != 0 {
        bail!("сборка bundle завершилась с кодом {code}");
    }

    let bname = bundle_name(&spec_path)?;
    let launcher = run_dir.join(format!("run.{}.sh", bname));
    if !launcher.is_file() {
        bail!("launcher не найден после сборки: {}", launcher.display());
    }
    if dry_run {
        log("dry-run: not executing");
        return Ok(());
    }
    stop_bundle_base_instances(&bname);
    log(format!("Running {}", launcher.display()));
    let status = Command::new("/bin/sh")
        .arg(&launcher)
        .args(app_args)
        .status()
        .context("failed to spawn bundle launcher")?;
    if !status.success() {
        bail!("bundle launcher вернул ошибку");
    }
    Ok(())
}

fn resolve_package_target(
    local_root: &crate::repo::layout::RepoRoot,
    name: &str,
    ver_spec: Option<&str>,
    from: Option<&str>,
    profile: Option<&str>,
) -> Result<Option<(String, crate::repo::meta::IndexVersion, String)>> {
    let mut resolved: Option<(String, crate::repo::meta::IndexVersion, String)> = None;
    if local_root.index_path().is_file() {
        if let Ok(text) = fs::read_to_string(local_root.index_path()) {
            if let Ok(idx) = serde_json::from_str::<crate::repo::meta::IndexV1>(&text) {
                if let Ok((k, v)) = crate::repo::run_package::pick_version(&idx, name, ver_spec) {
                    resolved = Some((k.clone(), v.clone(), local_root.path.display().to_string()));
                }
            }
        }
    }
    let sources = resolve_run_sources(from, profile)?;
    let mut source_errors: Vec<String> = Vec::new();
    for src in &sources {
        let text = match crate::repo::commands::read_index_text_from(src) {
            Ok(text) => text,
            Err(e) => {
                source_errors.push(format!("{src}: {e:#}"));
                continue;
            }
        };
        let idx: crate::repo::meta::IndexV1 = match serde_json::from_str(&text) {
            Ok(idx) => idx,
            Err(e) => {
                source_errors.push(format!("{src}: parsing index.json: {e:#}"));
                continue;
            }
        };
        if let Ok((k, v)) = crate::repo::run_package::pick_version(&idx, name, ver_spec) {
            let better = match &resolved {
                Some((_, cur, _)) => v.sort_key() > cur.sort_key(),
                None => true,
            };
            if better {
                resolved = Some((k.clone(), v.clone(), src.clone()));
            }
        }
    }
    if resolved.is_none() && !source_errors.is_empty() {
        bail!(
            "package `{}` not found; failed to read source(s):\n  - {}",
            name,
            source_errors.join("\n  - ")
        );
    }
    Ok(resolved)
}

fn looks_like_spec_path(s: &str) -> bool {
    s.contains('/')
        || s.starts_with('.')
        || s.starts_with('~')
        || s.ends_with(".appspec")
        || Path::new(s).is_file()
}

fn read_install_registry(scope: crate::install::Scope, name: &str) -> Option<serde_json::Value> {
    let path = installed_registry_path(scope, name).ok()?;
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn remove_installed_files(state_dir: &Path) -> Result<usize> {
    let manifest_path = state_dir.join("manifest.json");
    let Ok(text) = fs::read_to_string(&manifest_path) else {
        return Ok(0);
    };
    let v: serde_json::Value = serde_json::from_str(&text)?;
    let mut removed = 0;
    if let Some(files) = v.get("files").and_then(|f| f.as_array()) {
        for f in files {
            let Some(s) = f.as_str() else { continue };
            let p = PathBuf::from(s);
            if p.is_file() {
                fs::remove_file(&p)?;
                removed += 1;
            } else if p.is_dir() {
                fs::remove_dir_all(&p)?;
                removed += 1;
            }
        }
    }
    if state_dir.exists() {
        let _ = fs::remove_dir_all(state_dir);
    }
    Ok(removed)
}

fn uninstall_package(name: &str, scope: crate::install::Scope) -> Result<i32> {
    let mut removed = 0usize;
    let registry = read_install_registry(scope, name);
    let mut launcher = registry
        .as_ref()
        .and_then(|v| v.get("launcher"))
        .and_then(|v| v.as_str())
        .map(PathBuf::from);

    // SIF install manifest (works for installs made before the registry).
    let base = match scope {
        crate::install::Scope::User => std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))),
        crate::install::Scope::Global => Some(PathBuf::from("/var/lib")),
        crate::install::Scope::Custom => None,
    };
    if let Some(base) = base {
        removed += remove_installed_files(&base.join("appspec").join(name))?;
    }

    if launcher.is_none() {
        if let Ok(bin) = install_bin_dir(scope) {
            let p = bin.join(name);
            if p.is_file() {
                launcher = Some(p);
            }
        }
    }
    if let Some(l) = launcher {
        if l.is_file() {
            fs::remove_file(&l)?;
            removed += 1;
            log(format!("removed {}", l.display()));
        }
    }

    if let Ok(path) = installed_registry_path(scope, name) {
        if path.is_file() {
            let _ = fs::remove_file(&path);
            removed += 1;
        }
    }

    if removed == 0 {
        bail!("not installed: {}", name);
    }
    log(format!("uninstalled: {}", name));
    Ok(0)
}

fn installed_registry_dir(scope: crate::install::Scope) -> Result<PathBuf> {
    match scope {
        crate::install::Scope::User => {
            let base = std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
                .ok_or_else(|| anyhow!("$HOME/XDG_DATA_HOME не установлен"))?;
            Ok(base.join("appspec/installed"))
        }
        crate::install::Scope::Global => Ok(PathBuf::from("/var/lib/appspec/installed")),
        crate::install::Scope::Custom => {
            bail!("scope = custom для реестра установленных пакетов не поддерживается")
        }
    }
}

fn installed_registry_path(scope: crate::install::Scope, name: &str) -> Result<PathBuf> {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    Ok(installed_registry_dir(scope)?.join(format!("{safe}.json")))
}

fn write_install_registry(
    scope: crate::install::Scope,
    name: &str,
    kind: &str,
    version: &str,
    launcher: &Path,
) -> Result<()> {
    let path = installed_registry_path(scope, name)?;
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    let record = serde_json::json!({
        "name": name,
        "kind": kind,
        "version": version,
        "launcher": launcher.display().to_string(),
        "installed_at": crate::repo::util::now_iso8601(),
    });
    fs::write(&path, serde_json::to_vec_pretty(&record)?)
        .with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}

fn find_installed_launcher(name: &str) -> Option<PathBuf> {
    for scope in [crate::install::Scope::User, crate::install::Scope::Global] {
        if let Ok(path) = installed_registry_path(scope, name) {
            if let Ok(text) = fs::read_to_string(&path) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                    if let Some(l) = v.get("launcher").and_then(|x| x.as_str()) {
                        let p = PathBuf::from(l);
                        if p.is_file() {
                            return Some(p);
                        }
                    }
                }
            }
        }
    }
    // Fallback for launchers installed before the registry existed:
    // `<bin-dir>/<package>` (bundles use the package name).
    for dir in [
        std::env::var_os("XDG_BIN_HOME").map(PathBuf::from),
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/bin")),
        Some(PathBuf::from("/usr/local/bin")),
    ]
    .into_iter()
    .flatten()
    {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }

    // Fallback: install manifest of a SIF package
    // ($XDG_DATA_HOME/appspec/<name>/manifest.json).
    for base in [
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from),
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")),
        Some(PathBuf::from("/var/lib")),
    ]
    .into_iter()
    .flatten()
    {
        let path = base.join(format!("appspec/{name}/manifest.json"));
        if let Ok(text) = fs::read_to_string(&path) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(l) = v.get("launcher").and_then(|x| x.as_str()) {
                    let p = PathBuf::from(l);
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

fn install_bin_dir(scope: crate::install::Scope) -> Result<PathBuf> {
    match scope {
        crate::install::Scope::User => {
            if let Some(v) = std::env::var_os("XDG_BIN_HOME") {
                return Ok(PathBuf::from(v));
            }
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .ok_or_else(|| anyhow!("$HOME не установлен"))?;
            Ok(home.join(".local/bin"))
        }
        crate::install::Scope::Global => Ok(PathBuf::from("/usr/local/bin")),
        crate::install::Scope::Custom => bail!(
            "scope = custom для пакета без локального `.appspec` не поддерживается; \
             передайте путь к спеку"
        ),
    }
}

fn spec_text_from_sif(sif: &Path) -> Result<String> {
    let labels = crate::repo::inspect::inspect(sif)?;
    let b64 = labels
        .get("org.appspec.spec.content.base64")
        .ok_or_else(|| anyhow!("SIF has no org.appspec.spec.content.base64 label"))?;
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .context("decoding SIF spec label")?;
    String::from_utf8(bytes).context("SIF spec label is not UTF-8")
}

#[allow(clippy::too_many_arguments)]
fn install_package(
    target: &str,
    opts: crate::install::InstallOpts,
    from: Option<&str>,
    profile: Option<&str>,
    root: Option<&Path>,
    trusted_keys: &[PathBuf],
    allow_unsigned: bool,
    share_consent: crate::repo::share::ShareConsent,
) -> Result<i32> {
    let (name, ver_spec) = crate::repo::run_package::parse_package_ref(target)?;
    let local_root = open_local_repo_for_run(root)?;
    let (ver_key, ver, origin) =
        resolve_package_target(&local_root, &name, ver_spec.as_deref(), from, profile)?
            .ok_or_else(|| {
                anyhow!(
                    "package `{}` not found (local={}, or in remote sources)",
                    name,
                    local_root.path.display()
                )
            })?;
    let scope = opts.scope;

    let pkg_dir = local_root.packages_dir().join(&name).join(&ver_key);
    let blob = if ver.sif_sha256.len() >= 2 {
        Some(
            local_root
                .path
                .join("blobs/sha256")
                .join(&ver.sif_sha256[..2])
                .join(&ver.sif_sha256[2..]),
        )
    } else {
        None
    };

    if ver.is_bundle() {
        cmd_run_bundle_package(
            &local_root,
            &name,
            &ver_key,
            &ver,
            &origin,
            trusted_keys,
            allow_unsigned,
            share_consent,
            true,
            &[],
        )?;
        let spec_path = pkg_dir.join("spec.appspec");
        let bname = bundle_name(&spec_path)?;
        let run_dir =
            run_cache_dir().join(format!("bundle.{}.{}", name, ver_key.replace('/', "_")));
        let launcher = run_dir.join(format!("run.{}.sh", bname));
        if !launcher.is_file() {
            bail!("launcher не найден после сборки: {}", launcher.display());
        }
        let bin_dir = install_bin_dir(scope)?;
        fs::create_dir_all(&bin_dir)?;
        let dst = bin_dir.join(&bname);
        fs::copy(&launcher, &dst)
            .with_context(|| format!("copy {} → {}", launcher.display(), dst.display()))?;
        set_exec(&dst)?;
        write_install_registry(scope, &name, "bundle", &ver_key, &dst)?;
        log(format!("installed bundle launcher: {}", dst.display()));
        return Ok(0);
    }

    if blob.as_ref().map(|p| !p.is_file()).unwrap_or(true) {
        log(format!("pull {}:{} from {}", name, ver_key, origin));
        let pull_opts = crate::repo::pull::PullOpts {
            sources: vec![origin.clone()],
            via: None,
            spec_only: false,
            sif_out: None,
            trusted_key: trusted_keys.first().cloned(),
            allow_unsigned,
            share_consent,
        };
        crate::repo::pull::pull(&local_root, &format!("{}:{}", name, ver_key), pull_opts)?;
    } else if crate::repo::share::is_network_origin(&origin) {
        let _ = crate::repo::share::maybe_share_after_pull(
            &local_root,
            &name,
            &ver_key,
            &origin,
            &[],
            share_consent,
        )?;
    }
    let sif = blob.ok_or_else(|| anyhow!("package has no sif_sha256: {}:{}", name, ver_key))?;
    if !sif.is_file() {
        bail!("SIF blob missing after pull: {}", sif.display());
    }

    let spec_text = match fs::read_to_string(pkg_dir.join("spec.appspec")) {
        Ok(t) => t,
        Err(_) => spec_text_from_sif(&sif)?,
    };
    let spec = crate::load_spec_from_text(&spec_text)?;
    let work = run_cache_dir().join(format!("install.{}.{}", name, ver_key.replace('/', "_")));
    fs::create_dir_all(&work)?;
    let spec_path = work.join("spec.appspec");
    fs::write(&spec_path, &spec_text)?;
    let sif_name = spec.sif_file();
    fs::copy(&sif, work.join(&sif_name))
        .with_context(|| format!("copy {} → {}/{}", sif.display(), work.display(), sif_name))?;
    let manifest = crate::install::install(&spec_path, opts)?;
    let _ = fs::remove_dir_all(&work);
    write_install_registry(scope, &name, "sif", &ver_key, &manifest.launcher)?;
    log(format!(
        "installed: {} (scope={})",
        manifest.name, manifest.scope
    ));
    Ok(0)
}

#[allow(clippy::too_many_arguments)]
fn cmd_run_package(
    target: &str,
    from: Option<&str>,
    profile: Option<&str>,
    root: Option<&Path>,
    trusted_keys: &[PathBuf],
    allow_unsigned: bool,
    share_consent: crate::repo::share::ShareConsent,
    refresh: bool,
    dry_run: bool,
    app_args: &[String],
) -> Result<()> {
    let (name, ver_spec) = crate::repo::run_package::parse_package_ref(target)?;
    log(format!("run: package={} ver_spec={:?}", name, ver_spec));

    if !refresh
        && from.is_none()
        && profile.is_none()
        && root.is_none()
        && matches!(ver_spec.as_deref(), None | Some("latest"))
    {
        if let Some(launcher) = find_installed_launcher(&name) {
            log(format!("using installed launcher: {}", launcher.display()));
            if dry_run {
                log("dry-run: not executing");
                return Ok(());
            }
            let status = Command::new("/bin/sh")
                .arg(&launcher)
                .args(app_args)
                .status()
                .with_context(|| format!("spawning {}", launcher.display()))?;
            if !status.success() {
                bail!("installed launcher вернул ошибку");
            }
            return Ok(());
        }
    }

    let local_root = open_local_repo_for_run(root)?;
    let (ver_key, ver, origin) =
        resolve_package_target(&local_root, &name, ver_spec.as_deref(), from, profile)?
            .ok_or_else(|| {
                anyhow!(
                    "package `{}` not found (local={}, or in remote sources)",
                    name,
                    local_root.path.display()
                )
            })?;
    if ver.is_bundle() {
        return cmd_run_bundle_package(
            &local_root,
            &name,
            &ver_key,
            &ver,
            &origin,
            trusted_keys,
            allow_unsigned,
            share_consent,
            dry_run,
            app_args,
        );
    }
    log(format!(
        "resolved: {}:{} (sha256={}, ipfs_cid={})",
        name,
        ver_key,
        ver.sif_sha256.get(..12).unwrap_or(&ver.sif_sha256),
        ver.ipfs_cid.as_deref().unwrap_or("<none>")
    ));

    // 3. pull if blob missing
    let blob = local_root
        .path
        .join("blobs/sha256")
        .join(ver.sif_sha256.get(..2).unwrap_or("00"))
        .join(ver.sif_sha256.get(2..).unwrap_or(""));
    let pkg_dir = local_root.packages_dir().join(&name).join(&ver_key);

    let cached = blob.is_file() && pkg_dir.is_dir();
    if !cached {
        log(format!("pull {}:{} from {}", name, ver_key, origin));
        let opts = crate::repo::pull::PullOpts {
            sources: vec![origin.clone()],
            via: None,
            spec_only: false,
            sif_out: None,
            trusted_key: trusted_keys.first().cloned(),
            allow_unsigned,
            share_consent,
        };
        crate::repo::pull::pull(&local_root, &format!("{}:{}", name, ver_key), opts)?;
    } else {
        log(format!("cache hit: {}", blob.display()));
        if crate::repo::share::is_network_origin(&origin) {
            let _ = crate::repo::share::maybe_share_after_pull(
                &local_root,
                &name,
                &ver_key,
                &origin,
                &[],
                share_consent,
            )?;
        }
    }
    if !blob.is_file() {
        bail!("blob missing after pull: {}", blob.display());
    }

    // 4. resolve spec
    let spec_path = pkg_dir.join("spec.appspec");
    let spec = if spec_path.is_file() {
        crate::load_spec(&spec_path)?
    } else {
        log("spec.appspec not in cache; loading from SIF labels");
        let labels = crate::repo::inspect::inspect(&blob)?;
        let b64 = labels
            .get("org.appspec.spec.content.base64")
            .ok_or_else(|| anyhow!("SIF has no org.appspec.spec.content.base64 label"))?;
        use base64::Engine as _;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .context("decoding SIF spec label")?;
        let text = std::str::from_utf8(&bytes).context("spec label is not UTF-8")?;
        crate::load_spec_from_text(text)?
    };

    // 5. render launcher
    let launcher_text = templates::render_launcher_abs(&spec, &blob)?;
    let run_dir = run_cache_dir();
    fs::create_dir_all(&run_dir)?;
    let safe_ver = ver_key.replace('/', "_");
    let launcher_path = run_dir.join(format!("run.{}.{}.sh", name, safe_ver));
    fs::write(&launcher_path, &launcher_text)?;
    set_exec(&launcher_path)?;
    log(format!("launcher: {}", launcher_path.display()));

    if dry_run {
        log("dry-run: not executing");
        return Ok(());
    }

    log(format!("Running {}", launcher_path.display()));
    let status = Command::new("/bin/sh")
        .arg(&launcher_path)
        .args(app_args)
        .status()
        .context("failed to spawn launcher")?;
    if !status.success() {
        bail!("launcher вернул ошибку");
    }
    Ok(())
}

fn cmd_run_app(spec_path: &Path, build: bool, app_args: &[String]) -> Result<()> {
    let spec = load_spec(spec_path)?;
    let dir = spec_dir(spec_path);
    let name = &spec.package.name;

    let sif = dir.join(spec.sif_file());
    let dockerfile = dir.join(format!("Dockerfile.{name}"));

    // Always re-render generated files. `write_if_changed` keeps mtimes stable
    // for unchanged content, so a spec edit cannot leave a stale launcher
    // (old runtime setup/entry) while avoiding a spurious "Dockerfile newer
    // than SIF" warning on every run.
    cmd_gen_app(spec_path)?;

    let stale = sif_needs_rebuild(spec_path, &sif, &dockerfile);
    if build {
        if !sif.is_file() {
            log(format!(
                "run --build: SIF отсутствует — собираю {}",
                sif.display()
            ));
        } else if stale {
            log(format!(
                "run --build: spec/Dockerfile новее SIF — пересобираю {}",
                sif.display()
            ));
        }
        if !sif.is_file() || stale {
            cmd_build_app(spec_path, false)?;
        }
    }

    if !sif.is_file() {
        bail!(
            "SIF не найден: {}\nСобери: appspec build {}\nИли: appspec run --build {}",
            sif.display(),
            spec_path.display(),
            spec_path.display()
        );
    }

    if sif_needs_rebuild(spec_path, &sif, &dockerfile) {
        log(format!(
            "WARNING: {} новее, чем {}.\n\
             \x20        Запускаю устаревший SIF. Пересобери: appspec build -f {}\n\
             \x20        или одной командой: appspec run --build {}",
            dockerfile.display(),
            sif.display(),
            spec_path.display(),
            spec_path.display()
        ));
    }

    let launcher = dir.join(format!("run.{name}.sh"));
    log(format!("Running {}", launcher.display()));
    let status = Command::new("/bin/sh")
        .arg(&launcher)
        .args(app_args)
        .status()
        .context("failed to spawn launcher")?;
    if !status.success() {
        bail!("launcher вернул ошибку");
    }
    Ok(())
}

fn cmd_run_bundle(bundle_path: &Path, app_args: &[String]) -> Result<()> {
    use crate::bundle;

    let args = bundle::commands::BuildArgs {
        spec: bundle_path.display().to_string(),
        output: None,
        no_build: false,
        no_lock: false,
        locked: false,
        repo: None,
        trusted_keys: Vec::new(),
        allow_unsigned: false,
    };
    let code = bundle::commands::build(args)?;
    if code != 0 {
        bail!("сборка bundle завершилась с кодом {code}");
    }

    let name = bundle_name(bundle_path)?;

    // Убиваем старые base-instance'ы этого bundle до запуска нового.
    // Иначе codium с тем же --user-data-dir перехватывает запуск, и
    // пользователь остаётся в старом instance со старыми /opt/utils.
    stop_bundle_base_instances(&name);

    let launcher = bundle_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!("run.{name}.sh"));

    if !launcher.is_file() {
        bail!("launcher не найден после сборки: {}", launcher.display());
    }

    log(format!("Running {}", launcher.display()));
    let status = Command::new("/bin/sh")
        .arg(&launcher)
        .args(app_args)
        .status()
        .context("failed to spawn bundle launcher")?;
    if !status.success() {
        bail!("bundle launcher вернул ошибку");
    }
    Ok(())
}

fn stop_bundle_base_instances(name: &str) {
    let prefix = format!("{name}-");
    let Ok(out) = Command::new("apptainer")
        .args(["instance", "list"])
        .output()
    else {
        return;
    };
    for line in String::from_utf8_lossy(&out.stdout).lines().skip(1) {
        let Some(inst) = line.split_whitespace().next() else {
            continue;
        };
        if inst.starts_with(&prefix) {
            log(format!("Stopping stale instance: {inst}"));
            let _ = Command::new("apptainer")
                .args(["instance", "stop", inst])
                .status();
        }
    }
}

/// Остановить instance, оставленный `appspec run` в режиме persist.
///
/// Для одиночного spec'а имя instance = `[package].name`; для bundle —
/// все instance'ы с префиксом `<bundle.name>-` (base и компоненты).
fn cmd_stop(spec_path: &Path) -> Result<()> {
    match spec_kind(spec_path)? {
        SpecKind::App => {
            let spec = load_spec(spec_path)?;
            let name = &spec.package.name;

            // Проверим, что instance действительно существует — иначе
            // `apptainer instance stop` вернёт ошибку, и это выглядит
            // пугающе для пользователя, который просто «запустил stop
            // на всякий случай».
            let list = Command::new("apptainer")
                .args(["instance", "list"])
                .output()
                .context("failed to run `apptainer instance list`")?;
            let text = String::from_utf8_lossy(&list.stdout);
            let running = text
                .lines()
                .skip(1)
                .filter_map(|l| l.split_whitespace().next())
                .any(|n| n == name);

            if !running {
                log(format!("instance '{}' не запущен", name));
                return Ok(());
            }

            log(format!("stopping instance '{}'", name));
            let status = Command::new("apptainer")
                .args(["instance", "stop", name])
                .status()
                .context("failed to spawn apptainer")?;
            if !status.success() {
                bail!("`apptainer instance stop {}` вернул ошибку", name);
            }
            log(format!("instance '{}' остановлен", name));
            Ok(())
        }
        SpecKind::Bundle => {
            let name = bundle_name(spec_path)?;
            let prefix = format!("{name}-");
            let list = Command::new("apptainer")
                .args(["instance", "list"])
                .output()
                .context("failed to run `apptainer instance list`")?;
            let text = String::from_utf8_lossy(&list.stdout);
            let running: Vec<String> = text
                .lines()
                .skip(1)
                .filter_map(|l| l.split_whitespace().next())
                .filter(|n| n.starts_with(&prefix))
                .map(str::to_string)
                .collect();

            if running.is_empty() {
                log(format!("instance '{}' не запущен", name));
                return Ok(());
            }

            for inst in &running {
                log(format!("stopping instance '{}'", inst));
                let status = Command::new("apptainer")
                    .args(["instance", "stop", inst])
                    .status()
                    .context("failed to spawn apptainer")?;
                if !status.success() {
                    bail!("`apptainer instance stop {}` вернул ошибку", inst);
                }
            }
            log(format!("instance '{}' остановлен", name));
            Ok(())
        }
    }
}

fn cmd_clean(spec_path: &Path, purge: bool) -> Result<()> {
    match spec_kind(spec_path)? {
        SpecKind::App => cmd_clean_app(spec_path),
        SpecKind::Bundle => cmd_clean_bundle(spec_path, purge),
    }
}

fn cmd_clean_app(spec_path: &Path) -> Result<()> {
    let spec = load_spec(spec_path)?;
    let dir = spec_dir(spec_path);
    let name = &spec.package.name;

    // Если instance запущен с persist — сначала остановим,
    // иначе останется висеть на удалённом SIF'е.
    let _ = cmd_stop(spec_path);

    for f in [
        dir.join(format!("Dockerfile.{name}")),
        dir.join(format!("run.{name}.sh")),
        dir.join(spec.sif_file()),
        dir.join(format!("{name}.tar")),
    ] {
        if f.exists() {
            let _ = fs::remove_file(&f);
            log(format!("Removed {}", f.display()));
        }
    }
    Ok(())
}

fn cmd_clean_bundle(bundle_path: &Path, purge: bool) -> Result<()> {
    use crate::bundle;

    let name = bundle_name(bundle_path)?;
    let dir = bundle_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();

    let launcher = dir.join(format!("run.{name}.sh"));
    if launcher.exists() {
        fs::remove_file(&launcher)?;
        log(format!("Removed {}", launcher.display()));
    }

    let cache = bundle::loader::bundle_cache_dir(&name);
    if cache.exists() {
        fs::remove_dir_all(&cache)
            .with_context(|| format!("removing cache {}", cache.display()))?;
        log(format!("Removed {}", cache.display()));
    }

    if purge {
        let state = bundle::loader::bundle_state_dir(&name);
        if state.exists() {
            fs::remove_dir_all(&state)
                .with_context(|| format!("removing state {}", state.display()))?;
            log(format!("Removed {}", state.display()));
        }
    } else {
        let state = bundle::loader::bundle_state_dir(&name);
        if state.exists() {
            log(format!("Kept state: {}", state.display()));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppspecUriAction {
    Run,
    Install,
}

#[derive(Debug, Clone)]
struct AppspecUri {
    cid: String,
    action: AppspecUriAction,
}

fn uri_percent_decode(raw: &str) -> Result<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                if i + 2 >= bytes.len() {
                    bail!("appspec://: неполное percent-кодирование в `{raw}`");
                }
                let hi = uri_hex(bytes[i + 1])
                    .ok_or_else(|| anyhow!("appspec://: неверный %-код в `{raw}`"))?;
                let lo = uri_hex(bytes[i + 2])
                    .ok_or_else(|| anyhow!("appspec://: неверный %-код в `{raw}`"))?;
                out.push((hi << 4) | lo);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).context("appspec://: параметры URI не являются UTF-8")
}

fn uri_hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn parse_appspec_uri(raw: &str) -> Result<AppspecUri> {
    let raw = raw.split('#').next().unwrap_or(raw);
    let (host, query) = raw.split_once('?').unwrap_or((raw, ""));
    let cid = host.trim();
    if cid.is_empty() {
        bail!("appspec://: пустой CID");
    }
    if cid.contains('/') || cid.contains("..") {
        bail!("appspec://: недопустимый CID `{cid}`");
    }
    crate::repo::ipfs::validate_cid(cid)?;

    let mut action: Option<String> = None;
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (key_raw, value_raw) = pair.split_once('=').unwrap_or((pair, ""));
        let key = uri_percent_decode(key_raw)?;
        let value = uri_percent_decode(value_raw)?;
        let key_lower = key.to_ascii_lowercase();
        let value_trim = value.trim();
        if key_lower.is_empty() {
            if !value_trim.is_empty() {
                action = Some(value_trim.to_string());
            }
        } else if key_lower == "action" {
            action = Some(value_trim.to_string());
        } else if key_lower == "install" {
            let truthy = value_trim.is_empty()
                || matches!(
                    value_trim.to_ascii_lowercase().as_str(),
                    "1" | "true" | "yes" | "on" | "install"
                );
            if truthy {
                action = Some("install".to_string());
            } else if action.is_none() {
                action = Some("run".to_string());
            }
        }
        // Any other query parameters are ignored: URI carries only CID and
        // action; client repository/gateway settings come from its config.
    }

    let action = match action
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        None | Some("run") | Some("start") | Some("open") => AppspecUriAction::Run,
        Some("install") => AppspecUriAction::Install,
        Some(other) => bail!("appspec://: неизвестное действие `{other}`"),
    };

    Ok(AppspecUri {
        cid: cid.to_string(),
        action,
    })
}

fn cmd_run_appspec_uri(uri: &str, dry_run: bool, app_args: &[String]) -> Result<()> {
    let uri = parse_appspec_uri(uri)?;
    match uri.action {
        AppspecUriAction::Run => run_appspec_cid(&uri.cid, dry_run, app_args),
        AppspecUriAction::Install => install_appspec_from_cid(&uri.cid, dry_run, app_args),
    }
}

fn fetch_appspec_cid(cid: &str) -> Result<(PathBuf, PathBuf)> {
    let cid = cid.trim();
    if cid.is_empty() {
        bail!("appspec://: пустой CID");
    }
    if cid.contains('/') || cid.contains("..") {
        bail!("appspec://: недопустимый CID `{cid}`");
    }
    crate::repo::ipfs::validate_cid(cid)?;

    let dir = run_cache_dir().join("uri").join(cid);
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let fetched = dir.join(format!("{cid}.sif"));
    if !fetched.is_file() {
        if !cid_client_transport_available() {
            bail!("{}", cid_setup_hint(cid));
        }
        log(format!("appspec://: fetching {} via IPFS", cid));
        let bytes = crate::repo::ipfs::cat_or_gateway(cid).map_err(|e| {
            anyhow!(
                "appspec://{}: не удалось получить артефакт по CID через локальный IPFS/gateway: {:#}\n\
                 Проверьте локальный IPFS daemon или настройте APPSPEC_IPNS_GATEWAY.",
                cid,
                e
            )
        })?;
        fs::write(&fetched, bytes).with_context(|| format!("writing {}", fetched.display()))?;
    }

    let spec_text = spec_text_from_sif(&fetched)?;
    let spec = crate::load_spec_from_text(&spec_text)?;
    let spec_path = dir.join("spec.appspec");
    write_if_changed(&spec_path, spec_text.as_bytes())?;

    let sif_name = spec.sif_file();
    if Path::new(&sif_name).is_absolute() || sif_name.split('/').any(|p| p == "..") {
        bail!(
            "appspec://{}: недопустимый sif_file `{}` в SIF-лейблах",
            cid,
            sif_name
        );
    }
    let sif = dir.join(&sif_name);
    if sif != fetched {
        if let Some(p) = sif.parent() {
            fs::create_dir_all(p)?;
        }
        fs::copy(&fetched, &sif)
            .with_context(|| format!("copy {} → {}", fetched.display(), sif.display()))?;
    }
    Ok((spec_path, sif))
}

fn run_appspec_cid(cid: &str, dry_run: bool, app_args: &[String]) -> Result<()> {
    let (spec_path, sif) = fetch_appspec_cid(cid)?;
    if dry_run {
        log(format!(
            "dry-run: fetched {}; spec={} sif={}",
            cid,
            spec_path.display(),
            sif.display()
        ));
        return Ok(());
    }
    cmd_run_app(&spec_path, false, app_args)
}

fn launch_installed(name: &str, dry_run: bool, app_args: &[String]) -> Result<()> {
    if dry_run {
        log(format!("dry-run: installed {name}; not executing"));
        return Ok(());
    }
    let launcher = find_installed_launcher(name)
        .ok_or_else(|| anyhow!("установленный launcher для `{name}` не найден"))?;
    log(format!("Running {}", launcher.display()));
    let status = Command::new("/bin/sh")
        .arg(&launcher)
        .args(app_args)
        .status()
        .with_context(|| format!("spawning {}", launcher.display()))?;
    if !status.success() {
        bail!("installed launcher вернул ошибку");
    }
    Ok(())
}

fn user_install_opts() -> crate::install::InstallOpts {
    crate::install::InstallOpts {
        scope: crate::install::Scope::User,
        with_desktop: true,
        with_ipfs: false,
    }
}

fn cid_client_transport_available() -> bool {
    let backend = crate::repo::ipfs::backend_from_env();
    backend.is_available() || !crate::repo::ipfs::gateways().is_empty()
}

fn cid_setup_hint(cid: &str) -> String {
    format!(
        "appspec://{cid}: не удалось найти пакет по CID: локальный IPFS недоступен \
         и у клиента не настроены IPFS/IPNS gateway'и.\n\
         Настройте одно из:\n\
         - локальный IPFS: `ipfs` в PATH или APPSPEC_IPFS=/path/to/ipfs;\n\
         - HTTP gateway: APPSPEC_IPNS_GATEWAY=https://ipfs.io (или список через запятую);\n\
         - IPFS/IPNS источник репозитория в repos.toml / APPSPEC_REPO."
    )
}

fn find_cid_in_index(index: &crate::repo::meta::IndexV1, cid: &str) -> Option<(String, String)> {
    for (name, pkg) in &index.packages {
        for (key, v) in &pkg.versions {
            if v.ipfs_cid.as_deref() == Some(cid) {
                return Some((name.clone(), key.clone()));
            }
        }
    }
    None
}

fn configured_cid_sources() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: String| {
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    };
    if let Ok(sources) = resolve_run_sources(None, None) {
        for s in sources {
            push(s);
        }
    }
    if let Ok((_, cc)) = crate::repo::config::find_client_config(None) {
        for profile in &cc.repos {
            if let Ok(sources) = crate::repo::commands::profile_sources(profile) {
                for s in sources {
                    push(s);
                }
            }
        }
    }
    out
}

fn install_appspec_from_cid(cid: &str, dry_run: bool, app_args: &[String]) -> Result<()> {
    let local_root = open_local_repo_for_run(None)?;
    let mut candidates: Vec<(String, Option<String>)> = Vec::new();
    if local_root.index_path().is_file() {
        if let Ok(text) = fs::read_to_string(local_root.index_path()) {
            if let Ok(index) = serde_json::from_str::<crate::repo::meta::IndexV1>(&text) {
                if let Some((name, key)) = find_cid_in_index(&index, cid) {
                    candidates.push((format!("{name}:{key}"), None));
                }
            }
        }
    }

    let mut source_errors: Vec<String> = Vec::new();
    for src in configured_cid_sources() {
        let text = match crate::repo::commands::read_index_text_from(&src) {
            Ok(text) => text,
            Err(e) => {
                source_errors.push(format!("{src}: {e:#}"));
                continue;
            }
        };
        let index: crate::repo::meta::IndexV1 = match serde_json::from_str(&text) {
            Ok(index) => index,
            Err(e) => {
                source_errors.push(format!("{src}: parsing index.json: {e:#}"));
                continue;
            }
        };
        if let Some((name, key)) = find_cid_in_index(&index, cid) {
            candidates.push((format!("{name}:{key}"), Some(src)));
        }
    }

    let mut install_errors: Vec<String> = Vec::new();
    for (target, origin) in &candidates {
        let origin_desc = origin.as_deref().unwrap_or("локальный репозиторий");
        log(format!(
            "appspec://: found {} for CID {} ({})",
            target, cid, origin_desc
        ));
        match install_package(
            target,
            user_install_opts(),
            origin.as_deref(),
            None,
            None,
            &[],
            false,
            crate::repo::share::ShareConsent::Ask,
        ) {
            Ok(_) => {
                let (name, _) = crate::repo::run_package::parse_package_ref(target)?;
                return launch_installed(&name, dry_run, app_args);
            }
            Err(e) => {
                log(format!(
                    "warning: не удалось установить {} из {}: {:#}",
                    target, origin_desc, e
                ));
                install_errors.push(format!("{target} ({origin_desc}): {e:#}"));
            }
        }
    }

    if !cid_client_transport_available() {
        let mut msg = cid_setup_hint(cid);
        if !install_errors.is_empty() {
            msg.push_str("\nОшибки установки из настроенных источников:\n  - ");
            msg.push_str(&install_errors.join("\n  - "));
        }
        if !source_errors.is_empty() {
            msg.push_str("\nОшибки чтения источников:\n  - ");
            msg.push_str(&source_errors.join("\n  - "));
        }
        bail!("{msg}");
    }

    let (spec_path, _sif) = fetch_appspec_cid(cid)?;
    let manifest = crate::install::install(&spec_path, user_install_opts())?;
    write_install_registry(
        crate::install::Scope::User,
        &manifest.name,
        "sif",
        cid,
        &manifest.launcher,
    )?;
    log(format!(
        "installed: {} (scope={})",
        manifest.name, manifest.scope
    ));
    launch_installed(&manifest.name, dry_run, app_args)
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn scheme_desktop_path(global: bool) -> Result<PathBuf> {
    let dir = if global {
        PathBuf::from("/usr/share/applications")
    } else {
        crate::templates::xdg_data_home()
            .ok_or_else(|| anyhow!("$HOME/XDG_DATA_HOME не установлен"))?
            .join("applications")
    };
    Ok(dir.join("appspec-uri-handler.desktop"))
}

fn cmd_scheme(cmd: SchemeCommand) -> Result<()> {
    match cmd {
        SchemeCommand::Status => {
            let user = scheme_desktop_path(false)?;
            println!(
                "user:   {} ({})",
                user.display(),
                if user.is_file() {
                    "installed"
                } else {
                    "missing"
                }
            );
            let global = scheme_desktop_path(true)?;
            println!(
                "global: {} ({})",
                global.display(),
                if global.is_file() {
                    "installed"
                } else {
                    "missing"
                }
            );
            Ok(())
        }
        SchemeCommand::Uninstall { global } => {
            let path = scheme_desktop_path(global)?;
            if path.is_file() {
                fs::remove_file(&path).with_context(|| format!("removing {}", path.display()))?;
                log(format!("removed {}", path.display()));
            } else {
                log(format!("not installed: {}", path.display()));
            }
            if let Some(bin) = find_in_path("update-desktop-database") {
                let dir = path.parent().unwrap_or(Path::new("."));
                let _ = Command::new(bin).arg(dir).status();
            }
            Ok(())
        }
        SchemeCommand::Install { global } => {
            let path = scheme_desktop_path(global)?;
            if let Some(p) = path.parent() {
                fs::create_dir_all(p).with_context(|| format!("creating {}", p.display()))?;
            }
            let exe = std::env::current_exe().context("current_exe")?;
            let exe = exe.display().to_string();
            let content = format!(
                "[Desktop Entry]\n\
                 Type=Application\n\
                 Name=Appspec package\n\
                 Comment=Open or install appspec://CID packages\n\
                 Exec=\"{exe}\" run %u\n\
                 MimeType=x-scheme-handler/appspec;\n\
                 NoDisplay=true\n\
                 Terminal=false\n"
            );
            fs::write(&path, content).with_context(|| format!("writing {}", path.display()))?;
            log(format!("installed {}", path.display()));

            if let Some(bin) = find_in_path("update-desktop-database") {
                let dir = path.parent().unwrap_or(Path::new("."));
                let _ = Command::new(bin).arg(dir).status();
            }
            if let Some(bin) = find_in_path("xdg-mime") {
                let _ = Command::new(bin)
                    .args([
                        "default",
                        "appspec-uri-handler.desktop",
                        "x-scheme-handler/appspec",
                    ])
                    .status();
            }
            Ok(())
        }
    }
}

fn cmd_ipfs_publish(spec_path: &Path, no_pin: bool) -> Result<()> {
    let s = load_spec(spec_path)?;
    let dir = spec_dir(spec_path);
    let sif = dir.join(s.sif_file());
    if !sif.is_file() {
        bail!("нет SIF: {}", sif.display());
    }
    let cid = install::ipfs_publish(&sif, !no_pin)?;
    println!("{cid}");
    Ok(())
}

fn find_mcp_binary() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("APPSPEC_MCP_BIN") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("appspec-mcp");
            if sibling.is_file() {
                return Some(sibling);
            }
        }
    }
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join("appspec-mcp");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn cmd_mcp(args: &[String]) -> Result<()> {
    let bin = find_mcp_binary().ok_or_else(|| {
        anyhow!(
            "appspec-mcp не найден. Собери workspace: \
             `cargo build --release --workspace` \
             (или установи appspec-mcp в PATH)"
        )
    })?;
    log(format!("MCP: {}", bin.display()));
    let status = Command::new(&bin)
        .args(args)
        .status()
        .with_context(|| format!("spawning {}", bin.display()))?;
    if !status.success() {
        bail!(
            "appspec-mcp завершился с кодом {}",
            status.code().unwrap_or(-1)
        );
    }
    Ok(())
}

#[cfg(test)]
mod uri_tests {
    use super::{parse_appspec_uri, AppspecUriAction};

    #[test]
    fn parses_install_shorthand() {
        let uri = parse_appspec_uri("bafkreitest?=install").unwrap();
        assert_eq!(uri.action, AppspecUriAction::Install);
        assert!(!uri.cid.contains('?'));

        let uri = parse_appspec_uri("bafkreitest?action=install").unwrap();
        assert_eq!(uri.action, AppspecUriAction::Install);

        let flag = parse_appspec_uri("bafkreitest?install").unwrap();
        assert_eq!(flag.action, AppspecUriAction::Install);

        // Extra legacy query parameters are ignored: settings come from the
        // client, not from the URI.
        let legacy = parse_appspec_uri(
            "bafkreitest?=install&repo=ipns%3A%2F%2Fk51test&name=foo&version=1.0-1&gateway=https%3A%2F%2Fexample",
        )
        .unwrap();
        assert_eq!(legacy.action, AppspecUriAction::Install);
        assert_eq!(legacy.cid, "bafkreitest");
    }

    #[test]
    fn default_action_is_run_and_unknown_action_fails() {
        let uri = parse_appspec_uri("bafkreitest").unwrap();
        assert_eq!(uri.action, AppspecUriAction::Run);
        assert!(parse_appspec_uri("bafkreitest?=start").is_ok());
        assert!(parse_appspec_uri("bafkreitest?=bogus").is_err());
    }
}

#[cfg(test)]
mod freshness_tests {
    use super::sif_needs_rebuild;
    use std::fs;
    use std::time::Duration;

    #[test]
    fn sif_freshness_tracks_spec_and_dockerfile() {
        let tmp = tempfile::TempDir::new().unwrap();
        let spec = tmp.path().join("app.appspec");
        let df = tmp.path().join("Dockerfile.app");
        let sif = tmp.path().join("app.sif");

        assert!(sif_needs_rebuild(&spec, &sif, &df), "missing SIF is stale");

        fs::write(&spec, "spec").unwrap();
        fs::write(&df, "dockerfile").unwrap();
        std::thread::sleep(Duration::from_millis(1100));
        fs::write(&sif, "sif").unwrap();
        assert!(!sif_needs_rebuild(&spec, &sif, &df));

        std::thread::sleep(Duration::from_millis(1100));
        fs::write(&spec, "spec v2").unwrap();
        assert!(sif_needs_rebuild(&spec, &sif, &df));

        std::thread::sleep(Duration::from_millis(1100));
        fs::write(&sif, "sif v2").unwrap();
        assert!(!sif_needs_rebuild(&spec, &sif, &df));

        std::thread::sleep(Duration::from_millis(1100));
        fs::write(&df, "dockerfile v2").unwrap();
        assert!(sif_needs_rebuild(&spec, &sif, &df));
    }
}
