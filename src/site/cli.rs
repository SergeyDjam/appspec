//! CLI-поверхность `appspec site`.
//!
//! В standalone-проекте бинарник называется `appspec-site`; после слияния
//! те же аргументы используются подкомандой `appspec site`.

use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "appspec-site",
    version,
    about = "Static storefront generator from appspec repository metadata"
)]
pub struct Cli {
    #[command(subcommand)]
    pub cmd: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Создать каркас сайта и первичные настройки
    Init(InitArgs),
    /// Собрать статический сайт
    Build(BuildArgs),
    /// Проверить, что сайт соответствует текущим метаданным (без записи)
    Check(BuildArgs),
    /// Открыть витрину в нативном desktop-окне (pure Rust, opt-in feature `desktop`)
    Desktop(BuildArgs),
}

impl Command {
    pub fn args(&self) -> Option<&BuildArgs> {
        match self {
            Command::Init(_) => None,
            Command::Build(a) | Command::Check(a) | Command::Desktop(a) => Some(a),
        }
    }

    pub fn is_check(&self) -> bool {
        match self {
            Command::Check(_) => true,
            Command::Build(a) => a.check,
            Command::Init(_) | Command::Desktop(_) => false,
        }
    }
}

#[derive(Args, Debug, Clone)]
pub struct InitArgs {
    /// Источник метаданных: путь, http(s):// URL, ipns://<name> или ipfs://<cid>
    #[arg(long, value_name = "SOURCE")]
    pub source: String,

    /// Каталог каркаса (по умолчанию ./site)
    #[arg(long, value_name = "DIR")]
    pub out: Option<PathBuf>,

    /// Интервал самообновления (по умолчанию 60m)
    #[arg(long, value_name = "INTERVAL", default_value = "60m")]
    pub refresh: String,

    /// HTTP-gateway для IPNS/IPFS (упорядоченный список через запятую; первый
    /// имеет приоритет; alias: --gateway)
    #[arg(
        long,
        alias = "gateway",
        env = "APPSPEC_IPNS_GATEWAY",
        value_name = "URL"
    )]
    pub ipns_gateway: Option<String>,

    /// Языки через запятую, первый — primary
    #[arg(long, value_name = "LANGS")]
    pub lang: Option<String>,

    /// Перезаписать существующий site.toml
    #[arg(long)]
    pub force: bool,

    /// Машиночитаемый отчёт
    #[arg(long)]
    pub json: bool,
}

#[derive(Args, Debug, Clone, Default)]
pub struct BuildArgs {
    /// Конфигурация site.toml (CLI переопределяет её)
    #[arg(short, long, value_name = "PATH")]
    pub config: Option<PathBuf>,

    /// Локальный каталог репозитория
    #[arg(long, value_name = "PATH", conflicts_with = "from")]
    pub root: Option<PathBuf>,

    /// HTTP-источник метаданных (http(s)://, ipns://<name>, ipfs://<cid>)
    #[arg(long, value_name = "URL", conflicts_with = "root")]
    pub from: Option<String>,

    /// Источник: путь, http(s):// URL, ipns://<name> или ipfs://<cid>
    #[arg(long, value_name = "SOURCE", conflicts_with_all = ["root", "from"])]
    pub source: Option<String>,

    /// HTTP-gateway для IPNS/IPFS (упорядоченный список через запятую; первый
    /// имеет приоритет, локальный gateway просто ставится первым; alias: --gateway)
    #[arg(
        long,
        alias = "gateway",
        env = "APPSPEC_IPNS_GATEWAY",
        value_name = "URL"
    )]
    pub ipns_gateway: Option<String>,

    /// HTTPS-прокси для HTTP-источников в браузере (шаблон с {url});
    /// по умолчанию APPSPEC_IPNS_PROXY
    #[arg(long, env = "APPSPEC_IPNS_PROXY", value_name = "URL")]
    pub runtime_proxy: Option<String>,

    /// Профиль из repos.toml
    #[arg(long, value_name = "NAME")]
    pub profile: Option<String>,

    /// Каталог презентации (скриншоты, категории, переводы)
    #[arg(long, value_name = "DIR")]
    pub catalog: Option<PathBuf>,

    /// Выходной каталог
    #[arg(short, long, value_name = "DIR")]
    pub out: Option<PathBuf>,

    /// Базовый URL для GitHub Pages project path
    #[arg(long, value_name = "URL")]
    pub base_url: Option<String>,

    /// Языки через запятую; первый — primary (по умолчанию en,ru)
    #[arg(long, value_name = "LANGS")]
    pub lang: Option<String>,

    /// Размер страницы каталога
    #[arg(long, value_name = "N")]
    pub page_size: Option<usize>,

    /// Добавить лёгкий поиск (vanilla JS)
    #[arg(long)]
    pub search: bool,

    /// Не генерировать RSS/Atom ленты
    #[arg(long = "no-feeds")]
    pub no_feeds: bool,

    /// Включить клиентский рантайм (по умолчанию включён)
    #[arg(long, conflicts_with = "no_runtime")]
    pub runtime: bool,

    /// Отключить клиентский рантайм (чистый SSG без JS)
    #[arg(long = "no-runtime", conflicts_with = "runtime")]
    pub no_runtime: bool,

    /// Интервал самообновления: 60m, 1h, 30s
    #[arg(long, value_name = "INTERVAL")]
    pub refresh: Option<String>,

    /// Добавить fallback-иконки из theSVG
    #[arg(long)]
    pub thesvg: bool,

    /// Ref (тег/коммит) theSVG
    #[arg(long, value_name = "REF")]
    pub thesvg_ref: Option<String>,

    /// Базовый raw-URL theSVG
    #[arg(long, value_name = "URL")]
    pub thesvg_base: Option<String>,

    /// Каталог кэша иконок theSVG
    #[arg(long, value_name = "DIR")]
    pub thesvg_cache: Option<PathBuf>,

    /// Удалить устаревшие файлы только внутри --out
    #[arg(long)]
    pub clean: bool,

    /// Превратить warning'и в ошибки
    #[arg(long)]
    pub strict: bool,

    /// Не писать, сравнить с текущим выходом (alias для `site check`)
    #[arg(long)]
    pub check: bool,

    /// Использовать только index.json (без per-package meta)
    #[arg(long)]
    pub index_only: bool,

    /// Параллелизм обработки пакетов
    #[arg(long, value_name = "N")]
    pub jobs: Option<usize>,

    /// Публичный ключ для проверки подписи index.json (повторяемо)
    #[arg(long = "trusted-key", value_name = "PATH")]
    pub trusted_keys: Vec<PathBuf>,

    /// Принять неподписанный индекс
    #[arg(long)]
    pub allow_unsigned: bool,

    /// Машиночитаемый отчёт в stdout
    #[arg(long)]
    pub json: bool,
}
