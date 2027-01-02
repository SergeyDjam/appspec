//! Модуль `site` — merge target для `appspec/src/site/`.
//!
//! Не импортирует `main.rs` и не знает о standalone-обёртке. Текущая версия
//! реализует T0–T3: CLI, источник репозитория, подпись, latest, каталог
//! презентации, HTML-страницы, `data/catalog.json`.

pub mod assets;
pub mod builtin_icons;
pub mod catalog;
pub mod cli;
pub mod config;
pub mod desktop;
pub mod feed;
pub mod http;
pub mod i18n;
pub mod init;
pub mod markdown;
pub mod model;
pub mod nav;
pub mod output;
pub mod render;
pub mod report;
pub mod signature;
pub mod source;
pub mod thesvg;

use anyhow::{Context, Result};

use self::cli::Command;
use self::config::Config;
use self::model::CatalogModel;
use self::report::Report;
use self::source::Source;

/// Shared model builder used by both the HTML site and the desktop frontend.
pub(crate) fn load_model(cfg: &Config) -> Result<(Source, CatalogModel)> {
    let source = Source::open(cfg)?;
    let mut model = source.collect(cfg)?;
    catalog::apply(&mut model.packages, &source, cfg, &mut model.warnings)?;
    Ok((source, model))
}

pub fn run(cmd: Command) -> Result<i32> {
    let args = match &cmd {
        Command::Init(a) => return init::run(a),
        Command::Desktop(a) => return desktop::run(a),
        Command::Build(a) | Command::Check(a) => a,
    };
    let cfg = Config::load(args)?;
    let check = cmd.is_check();

    let (source, model) = load_model(&cfg)?;
    let expected = serde_json::to_vec_pretty(&model).context("serializing catalog model")?;
    let target = cfg.out.join("data/catalog.json");

    if cfg.strict && !model.warnings.is_empty() {
        let report = Report::new(
            &model,
            &source.describe(),
            &cfg.out.display().to_string(),
            vec![],
            0,
        );
        if cfg.json {
            println!("{}", report.to_json()?);
        } else {
            report.print_human();
            eprintln!(
                "strict: {} warning(s) treated as error",
                model.warnings.len()
            );
        }
        return Ok(1);
    }

    let mut drift: Vec<String> = Vec::new();
    let mut pages = 0usize;
    if check {
        // Сравниваем дерево, которое должен занять --out, с текущим состоянием.
        static CHECK_TMP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = CHECK_TMP.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp =
            std::env::temp_dir().join(format!("appspec-site-check-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp)?;
        output::write_atomic(&tmp.join("data/catalog.json"), &expected)?;
        let _ = render::render(&cfg, &model, &source, &tmp)?;
        drift = output::diff_files(&tmp, &cfg.out)?;
        let _ = std::fs::remove_dir_all(&tmp);
    } else {
        if cfg.clean {
            output::clean(&cfg.out)?;
        }
        output::write_atomic(&target, &expected)?;
        pages = render::render(&cfg, &model, &source, &cfg.out)?;
    }

    let report = Report::new(
        &model,
        &source.describe(),
        &cfg.out.display().to_string(),
        drift.clone(),
        pages,
    );
    if cfg.json {
        println!("{}", report.to_json()?);
    } else {
        report.print_human();
    }

    Ok(if drift.is_empty() { 0 } else { 1 })
}
