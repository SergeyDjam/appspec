//! Pure-Rust native window for the desktop storefront (feature `desktop`).
//!
//! Uses `eframe`/`egui` (winit + glow, no WebKitGTK/WebView/GTK/Qt/Chromium)
//! and renders the same `appspec::site` model as the HTML storefront.

use anyhow::{Context, Result};
use eframe::egui;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

use crate::site::builtin_icons;
use crate::site::cli::BuildArgs;
use crate::site::config::Config;
use crate::site::i18n;
use crate::site::model::{CatalogModel, SitePackage, VersionView};
use crate::site::nav;
use crate::site::source::Source;
use crate::site::thesvg;

use super::{
    classify_url, display_name, install_uri, load_with_cache, markdown_blocks, package_strings,
    package_summary, save_last_known_good, start_uri, write_data_artifacts, MdBlock, UrlDecision,
};

struct LoadedImage {
    texture: egui::TextureHandle,
    size: egui::Vec2,
}

struct RefreshPayload {
    source: Source,
    model: CatalogModel,
}

enum WorkerCmd {
    RefreshNow,
}

struct RefreshWorker {
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    cmd_tx: Sender<WorkerCmd>,
    result_rx: Receiver<Result<RefreshPayload, String>>,
    join: Option<JoinHandle<()>>,
}

impl Drop for RefreshWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.cmd_tx.send(WorkerCmd::RefreshNow);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Route {
    Home,
    Package { name: String, key: Option<String> },
    Category(String),
    Tag(String),
    Letter(String),
    New,
    Updated,
    Search,
    NotFound,
}

pub fn run_gui(args: &BuildArgs) -> Result<i32> {
    #[cfg(target_os = "linux")]
    {
        let has_display =
            std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some();
        if !has_display {
            anyhow::bail!(
                "desktop display unavailable: DISPLAY/WAYLAND_DISPLAY is not set \
                 (desktop storefront needs a graphical session)"
            );
        }
    }

    let mut cfg = Config::load(args)?;
    let out_dir = super::desktop_output_dir(args, &cfg);
    cfg.out = out_dir.clone();
    std::fs::create_dir_all(&cfg.out).with_context(|| format!("creating {}", cfg.out.display()))?;

    let (source, model, stale_error) = load_with_cache(&cfg, &cfg.out)?;
    let lang = cfg
        .languages
        .first()
        .cloned()
        .unwrap_or_else(|| "en".to_string());
    let state_path = window_state_path();
    let initial_size = load_window_size(&state_path).unwrap_or([1180.0, 780.0]);

    let (action_tx, action_rx) = mpsc::channel::<Result<String, String>>();
    let worker = if cfg.runtime_enabled {
        let (result_tx, result_rx) = mpsc::channel::<Result<RefreshPayload, String>>();
        let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCmd>();
        let stop = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(false));
        let cfg_worker = cfg.clone();
        let stop_worker = Arc::clone(&stop);
        let paused_worker = Arc::clone(&paused);
        let interval = Duration::from_secs(cfg.runtime_refresh_secs.max(1));
        let join = thread::spawn(move || {
            let mut next = Instant::now() + interval;
            loop {
                if stop_worker.load(Ordering::Relaxed) {
                    break;
                }
                let mut force = false;
                while let Ok(WorkerCmd::RefreshNow) = cmd_rx.try_recv() {
                    force = true;
                }
                if force || (!paused_worker.load(Ordering::Relaxed) && Instant::now() >= next) {
                    let res = crate::site::load_model(&cfg_worker)
                        .map(|(source, model)| RefreshPayload { source, model })
                        .map_err(|e| format!("{e:#}"));
                    let _ = result_tx.send(res);
                    next = Instant::now() + interval;
                }
                thread::sleep(Duration::from_millis(200));
            }
        });
        Some(RefreshWorker {
            stop,
            paused,
            cmd_tx,
            result_rx,
            join: Some(join),
        })
    } else {
        None
    };

    let app = DesktopApp {
        cfg: cfg.clone(),
        source,
        model,
        lang,
        strings: i18n::strings(&cfg.languages[0]).unwrap_or_default(),
        route: Route::Home,
        history: vec![Route::Home],
        history_idx: 0,
        search_query: String::new(),
        status: None,
        stale_error,
        last_updated: Some(SystemTime::now()),
        action_running: None,
        action_tx,
        action_rx,
        worker,
        paused: false,
        icons: HashMap::new(),
        shots: HashMap::new(),
        thesvg_resolver: None,
        thesvg_loaded: false,
        state_path,
        last_window_size: Some(initial_size),
    };

    let title = format!("appspec storefront — {}", cfg.title);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(initial_size)
            .with_min_inner_size([760.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(&title, options, Box::new(move |_cc| Box::new(app)))
        .map_err(|e| anyhow::anyhow!("desktop window failed: {e}"))?;
    Ok(0)
}

struct DesktopApp {
    cfg: Config,
    source: Option<Source>,
    model: CatalogModel,
    lang: String,
    strings: BTreeMap<String, String>,
    route: Route,
    history: Vec<Route>,
    history_idx: usize,
    search_query: String,
    status: Option<String>,
    stale_error: Option<String>,
    last_updated: Option<SystemTime>,
    action_running: Option<String>,
    action_tx: Sender<Result<String, String>>,
    action_rx: Receiver<Result<String, String>>,
    worker: Option<RefreshWorker>,
    paused: bool,
    icons: HashMap<String, Option<LoadedImage>>,
    shots: HashMap<(String, String), Option<LoadedImage>>,
    thesvg_resolver: Option<thesvg::Resolver>,
    thesvg_loaded: bool,
    state_path: PathBuf,
    last_window_size: Option<[f32; 2]>,
}

impl Drop for DesktopApp {
    fn drop(&mut self) {
        if let Some(size) = self.last_window_size {
            save_window_size(&self.state_path, size);
        }
    }
}

impl DesktopApp {
    fn t(&self, key: &str) -> String {
        self.strings
            .get(key)
            .cloned()
            .unwrap_or_else(|| key.to_string())
    }

    fn navigate(&mut self, route: Route) {
        if self.route == route {
            return;
        }
        self.history.truncate(self.history_idx + 1);
        self.history.push(route.clone());
        self.history_idx = self.history.len() - 1;
        self.route = route;
    }

    fn back(&mut self) {
        if self.history_idx > 0 {
            self.history_idx -= 1;
            self.route = self.history[self.history_idx].clone();
        }
    }

    fn forward(&mut self) {
        if self.history_idx + 1 < self.history.len() {
            self.history_idx += 1;
            self.route = self.history[self.history_idx].clone();
        }
    }

    fn reload(&mut self) {
        if let Some(worker) = &self.worker {
            self.status = Some(self.t("runtime.checking"));
            let _ = worker.cmd_tx.send(WorkerCmd::RefreshNow);
        } else {
            let cfg = self.cfg.clone();
            match crate::site::load_model(&cfg) {
                Ok((source, model)) => {
                    let _ = save_last_known_good(&cfg.out, &model);
                    let _ = write_data_artifacts(&cfg, &model, &cfg.out);
                    self.source = Some(source);
                    self.model = model;
                    self.icons.clear();
                    self.shots.clear();
                    self.last_updated = Some(SystemTime::now());
                    self.stale_error = None;
                    self.status = Some("Reloaded".to_string());
                }
                Err(e) => self.stale_error = Some(format!("{e:#}")),
            }
        }
    }

    fn switch_lang(&mut self, lang: &str) {
        self.lang = lang.to_string();
        self.strings = i18n::strings(lang).unwrap_or_default();
    }

    fn updated_label(&self) -> String {
        let Some(then) = self.last_updated else {
            return String::new();
        };
        let secs = SystemTime::now()
            .duration_since(then)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if secs < 60 {
            format!("{secs}s")
        } else if secs < 3600 {
            format!("{}m", secs / 60)
        } else {
            format!("{}h", secs / 3600)
        }
    }

    fn open_url(&mut self, url: &str) {
        match classify_url(url) {
            UrlDecision::Appspec => self.run_appspec_action(url),
            UrlDecision::External => match super::open_external(url) {
                Ok(()) => self.status = Some(format!("Opened {url}")),
                Err(e) => self.status = Some(format!("ERROR: {e:#}")),
            },
            UrlDecision::Internal => self.status = Some(format!("Internal link: {url}")),
            UrlDecision::Rejected => {
                self.status = Some(format!("Blocked URL: {}", url.trim()));
            }
        }
    }

    fn run_appspec_action(&mut self, uri: &str) {
        if self.action_running.is_some() {
            self.status = Some("Another appspec action is still running".to_string());
            return;
        }
        self.action_running = Some(uri.to_string());
        self.status = Some(format!("Running {uri}..."));
        let tx = self.action_tx.clone();
        let uri = uri.to_string();
        thread::spawn(move || {
            let res = match super::run_appspec_uri(&uri) {
                Ok(msg) => Ok(msg),
                Err(e) => Err(format!("{e:#}")),
            };
            let _ = tx.send(res);
        });
    }

    fn poll_channels(&mut self) {
        while let Ok(res) = self.action_rx.try_recv() {
            self.action_running = None;
            match res {
                Ok(msg) => self.status = Some(msg),
                Err(e) => self.status = Some(format!("ERROR: {e}")),
            }
        }
        while let Some(res) = self
            .worker
            .as_ref()
            .and_then(|w| w.result_rx.try_recv().ok())
        {
            match res {
                Ok(payload) => {
                    let _ = save_last_known_good(&self.cfg.out, &payload.model);
                    let _ = write_data_artifacts(&self.cfg, &payload.model, &self.cfg.out);
                    self.source = Some(payload.source);
                    self.model = payload.model;
                    self.icons.clear();
                    self.shots.clear();
                    self.last_updated = Some(SystemTime::now());
                    self.stale_error = None;
                    self.status = Some(self.t("runtime.updated"));
                }
                Err(e) => {
                    self.stale_error = Some(e);
                    self.status = Some(self.t("runtime.offline"));
                }
            }
        }
    }

    fn update_visibility(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.focused);
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let paused = !focused || minimized;
        if paused != self.paused {
            self.paused = paused;
            if let Some(worker) = &self.worker {
                worker.paused.store(paused, Ordering::Relaxed);
                if !paused {
                    let _ = worker.cmd_tx.send(WorkerCmd::RefreshNow);
                }
            }
        }
        let size = ctx.screen_rect().size();
        if size.x > 0.0 && size.y > 0.0 {
            self.last_window_size = Some([size.x, size.y]);
        }
    }

    fn find_package(&self, name: &str) -> Option<SitePackage> {
        self.model.packages.iter().find(|p| p.name == name).cloned()
    }

    fn selected_version<'a>(
        &self,
        pkg: &'a SitePackage,
        key: &Option<String>,
    ) -> Option<&'a VersionView> {
        if let Some(key) = key {
            if let Some(v) = pkg.versions.iter().find(|v| &v.key == key) {
                return Some(v);
            }
        }
        pkg.versions.last()
    }

    fn ensure_icon(&mut self, ctx: &egui::Context, pkg: &SitePackage) {
        if self.icons.contains_key(&pkg.name) {
            return;
        }
        let mut bytes: Option<Vec<u8>> = None;
        for view in pkg.versions.iter().rev() {
            if let Some(data) = &view.icon_data {
                bytes = Some(data.clone());
                break;
            }
            if let (Some(original), Some(source)) = (&view.icon_filename, self.source.as_ref()) {
                let rel = format!("packages/{}/{}/{}", pkg.name, view.key, original);
                if let Ok(Some(b)) = source.read_asset(&rel) {
                    bytes = Some(b);
                    break;
                }
            }
        }
        if bytes.is_none() {
            if let Some(icon) = builtin_icons::find(&pkg.name) {
                bytes = Some(icon.bytes.to_vec());
            }
        }
        if bytes.is_none() && self.cfg.icons_thesvg {
            if !self.thesvg_loaded {
                self.thesvg_resolver = thesvg::load_resolver(&self.cfg);
                self.thesvg_loaded = true;
            }
            if let Some(resolver) = &self.thesvg_resolver {
                if let Ok(Some(b)) = thesvg::icon_for(&self.cfg, resolver, &pkg.name) {
                    bytes = Some(b);
                }
            }
        }
        let image = bytes.and_then(|b| load_texture(ctx, &format!("icon-{}", pkg.name), &b));
        self.icons.insert(pkg.name.clone(), image);
    }

    fn ensure_shots(&mut self, ctx: &egui::Context, pkg: &SitePackage) {
        for shot in &pkg.screenshots {
            let key = (pkg.name.clone(), shot.file.clone());
            if self.shots.contains_key(&key) {
                continue;
            }
            let bytes = self.source.as_ref().and_then(|source| {
                source
                    .read_catalog_file(&self.cfg, &pkg.name, &format!("screenshots/{}", shot.file))
                    .ok()
                    .flatten()
            });
            let image = bytes
                .and_then(|b| load_texture(ctx, &format!("shot-{}-{}", pkg.name, shot.file), &b));
            self.shots.insert(key, image);
        }
    }
}

impl eframe::App for DesktopApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_channels();
        self.update_visibility(ctx);
        ctx.request_repaint_after(Duration::from_millis(500));

        let nav_home = self.t("nav.home");
        let nav_catalog = self.t("nav.catalog");
        let sec_new = self.t("section.new");
        let sec_updated = self.t("section.newest");
        let refresh_label = self.t("runtime.refresh");
        let updated_label = self.updated_label();

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading(&self.cfg.title);
                if ui.button(&nav_home).clicked() {
                    self.navigate(Route::Home);
                }
                if ui.button(&nav_catalog).clicked() {
                    self.navigate(Route::Home);
                }
                if ui.button(&sec_new).clicked() {
                    self.navigate(Route::New);
                }
                if ui.button(&sec_updated).clicked() {
                    self.navigate(Route::Updated);
                }
                ui.separator();
                if ui
                    .add_enabled(self.history_idx > 0, egui::Button::new("◀"))
                    .clicked()
                {
                    self.back();
                }
                if ui
                    .add_enabled(
                        self.history_idx + 1 < self.history.len(),
                        egui::Button::new("▶"),
                    )
                    .clicked()
                {
                    self.forward();
                }
                if ui.button("⟳").clicked() {
                    self.reload();
                }
                if self.cfg.runtime_enabled && ui.button(&refresh_label).clicked() {
                    if let Some(worker) = &self.worker {
                        self.status = Some(self.t("runtime.checking"));
                        let _ = worker.cmd_tx.send(WorkerCmd::RefreshNow);
                    }
                }
                ui.label(format!("{}: {}", self.t("runtime.updated"), updated_label));
                ui.separator();
                let languages = self.cfg.languages.clone();
                for lang in languages {
                    if ui
                        .selectable_label(self.lang == lang, lang.to_uppercase())
                        .clicked()
                    {
                        self.switch_lang(&lang);
                    }
                }
            });
            if self.cfg.search {
                let label = self.t("search.label");
                ui.horizontal(|ui| {
                    ui.label(label);
                    if ui.text_edit_singleline(&mut self.search_query).changed()
                        && !self.search_query.trim().is_empty()
                        && self.route != Route::Search
                    {
                        self.navigate(Route::Search);
                    }
                });
            }
        });

        let mut categories: Vec<(String, usize)> = Vec::new();
        let mut tags: Vec<(String, usize)> = Vec::new();
        let mut letters: Vec<String> = Vec::new();
        if matches!(
            self.route,
            Route::Home
                | Route::Category(_)
                | Route::Tag(_)
                | Route::Letter(_)
                | Route::Search
                | Route::New
                | Route::Updated
        ) {
            categories = nav::categories(&self.model)
                .into_iter()
                .map(|(k, v)| (k, v.len()))
                .collect();
            tags = nav::tags(&self.model)
                .into_iter()
                .map(|(k, v)| (k, v.len()))
                .collect();
            letters = nav::letter_index(&self.model);
        }

        if !categories.is_empty() || !letters.is_empty() {
            let sec_categories = self.t("section.categories");
            let sec_alphabet = self.t("section.alphabet");
            egui::SidePanel::left("sidebar")
                .resizable(true)
                .default_width(210.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        if !categories.is_empty() {
                            ui.heading(&sec_categories);
                            for (slug, count) in &categories {
                                let group = self
                                    .strings
                                    .get(&format!("group.{slug}"))
                                    .cloned()
                                    .unwrap_or_else(|| slug.clone());
                                let label = format!("{group} ({count})");
                                if ui.selectable_label(false, label).clicked() {
                                    self.navigate(Route::Category(slug.clone()));
                                }
                            }
                            ui.separator();
                        }
                        if !tags.is_empty() {
                            for (slug, count) in &tags {
                                if ui
                                    .selectable_label(false, format!("#{slug} ({count})"))
                                    .clicked()
                                {
                                    self.navigate(Route::Tag(slug.clone()));
                                }
                            }
                            ui.separator();
                        }
                        if !letters.is_empty() {
                            ui.heading(&sec_alphabet);
                            ui.horizontal_wrapped(|ui| {
                                for letter in &letters {
                                    if ui.button(letter).clicked() {
                                        self.navigate(Route::Letter(letter.clone()));
                                    }
                                }
                            });
                        }
                    });
                });
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(err) = &self.stale_error {
                let offline = self.t("runtime.offline");
                ui.colored_label(
                    egui::Color32::from_rgb(180, 90, 20),
                    format!("{offline} ({err})"),
                );
                ui.separator();
            }
            if let Some(status) = &self.status {
                ui.label(status);
                ui.separator();
            }
            egui::ScrollArea::vertical()
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    self.show_route(ui, ctx);
                });
        });
    }
}

impl DesktopApp {
    fn show_route(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let route = self.route.clone();
        match route {
            Route::Home => self.show_home(ui, ctx),
            Route::Package { name, key } => {
                if self.find_package(&name).is_none() {
                    self.route = Route::NotFound;
                    ui.heading(self.t("notfound.title"));
                    ui.label(self.t("notfound.text"));
                } else {
                    self.show_package(ui, ctx, &name, &key);
                }
            }
            Route::Category(slug) => {
                let names: Vec<String> = nav::categories(&self.model)
                    .get(&slug)
                    .map(|list| list.iter().map(|p| p.name.clone()).collect())
                    .unwrap_or_default();
                let heading = format!("{}: {}", self.t("list.category"), slug);
                self.show_package_list(ui, ctx, &heading, &names);
            }
            Route::Tag(slug) => {
                let names: Vec<String> = nav::tags(&self.model)
                    .get(&slug)
                    .map(|list| list.iter().map(|p| p.name.clone()).collect())
                    .unwrap_or_default();
                let heading = format!("{}: {slug}", self.t("list.tag"));
                self.show_package_list(ui, ctx, &heading, &names);
            }
            Route::Letter(letter) => {
                let names: Vec<String> = nav::letters(&self.model)
                    .get(&letter)
                    .map(|list| list.iter().map(|p| p.name.clone()).collect())
                    .unwrap_or_default();
                let heading = format!("{}: {letter}", self.t("list.letter"));
                self.show_package_list(ui, ctx, &heading, &names);
            }
            Route::New => {
                let mut refs: Vec<&SitePackage> = self
                    .model
                    .packages
                    .iter()
                    .filter(|p| p.versions.len() <= 1)
                    .collect();
                let key = |p: &&SitePackage| {
                    p.versions
                        .last()
                        .map(|v| v.built_at.clone())
                        .unwrap_or_default()
                };
                refs.sort_by_key(|p| std::cmp::Reverse(key(p)));
                let names: Vec<String> = refs.iter().map(|p| p.name.clone()).collect();
                let heading = self.t("section.new");
                self.show_package_list(ui, ctx, &heading, &names);
            }
            Route::Updated => {
                let mut refs: Vec<&SitePackage> = self
                    .model
                    .packages
                    .iter()
                    .filter(|p| p.versions.len() > 1)
                    .collect();
                let key = |p: &&SitePackage| {
                    p.versions
                        .last()
                        .map(|v| v.built_at.clone())
                        .unwrap_or_default()
                };
                refs.sort_by_key(|p| std::cmp::Reverse(key(p)));
                let names: Vec<String> = refs.iter().map(|p| p.name.clone()).collect();
                let heading = self.t("section.newest");
                self.show_package_list(ui, ctx, &heading, &names);
            }
            Route::Search => {
                let q = self.search_query.trim().to_ascii_lowercase();
                let mut names: Vec<String> = self
                    .model
                    .packages
                    .iter()
                    .filter(|p| {
                        q.is_empty()
                            || p.name.to_ascii_lowercase().contains(&q)
                            || p.display_name
                                .as_deref()
                                .unwrap_or("")
                                .to_ascii_lowercase()
                                .contains(&q)
                            || p.summary
                                .as_deref()
                                .unwrap_or("")
                                .to_ascii_lowercase()
                                .contains(&q)
                            || p.categories
                                .iter()
                                .any(|c| c.to_ascii_lowercase().contains(&q))
                            || p.tags.iter().any(|t| t.to_ascii_lowercase().contains(&q))
                    })
                    .map(|p| p.name.clone())
                    .collect();
                names.sort();
                let heading = self.t("search.title");
                if names.is_empty() {
                    ui.heading(heading);
                    ui.label(self.t("search.empty"));
                } else {
                    self.show_package_list(ui, ctx, &heading, &names);
                }
            }
            Route::NotFound => {
                ui.heading(self.t("notfound.title"));
                ui.label(self.t("notfound.text"));
                if ui.button(self.t("nav.catalog")).clicked() {
                    self.navigate(Route::Home);
                }
            }
        }
    }

    fn show_home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let featured: Vec<String> = nav::featured(&self.model)
            .into_iter()
            .map(|p| p.name.clone())
            .collect();
        let mut all_refs: Vec<&SitePackage> = self.model.packages.iter().collect();
        nav::sort_packages(&mut all_refs);
        let all_names: Vec<String> = all_refs.iter().map(|p| p.name.clone()).collect();
        let new_names: Vec<String> = self
            .model
            .packages
            .iter()
            .filter(|p| p.versions.len() <= 1)
            .map(|p| p.name.clone())
            .collect();
        let updated_names: Vec<String> = self
            .model
            .packages
            .iter()
            .filter(|p| p.versions.len() > 1)
            .map(|p| p.name.clone())
            .collect();

        let versions: usize = self.model.packages.iter().map(|p| p.versions.len()).sum();
        ui.label(format!(
            "{}: {} · {}: {}",
            self.t("nav.catalog").to_lowercase(),
            self.model.packages.len(),
            self.t("section.versions").to_lowercase(),
            versions
        ));
        if !self.cfg.description.is_empty() {
            ui.label(&self.cfg.description);
        }
        if !featured.is_empty() {
            ui.add_space(8.0);
            ui.heading(self.t("section.featured"));
            self.show_package_list_inner(ui, ctx, &featured);
        }
        if !new_names.is_empty() {
            ui.add_space(8.0);
            ui.heading(self.t("section.new"));
            self.show_package_list_inner(ui, ctx, &new_names);
        }
        if !updated_names.is_empty() {
            ui.add_space(8.0);
            ui.heading(self.t("section.newest"));
            self.show_package_list_inner(ui, ctx, &updated_names);
        }
        ui.add_space(8.0);
        ui.heading(self.t("section.all"));
        self.show_package_list_inner(ui, ctx, &all_names);
    }

    fn show_package_list(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        heading: &str,
        names: &[String],
    ) {
        ui.heading(heading);
        self.show_package_list_inner(ui, ctx, names);
    }

    fn show_package_list_inner(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        names: &[String],
    ) {
        for name in names {
            ui.group(|ui| self.show_card(ui, ctx, name));
            ui.add_space(4.0);
        }
    }

    fn show_card(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, name: &str) {
        let Some(pkg) = self.find_package(name) else {
            return;
        };
        let strings = package_strings(
            self.source.as_ref(),
            &self.cfg,
            &pkg.name,
            &self.lang,
            &self.strings,
        );
        let view = pkg.versions.last().cloned();
        let title = display_name(&pkg, &strings);
        let summary = package_summary(&pkg, view.as_ref(), &strings);
        self.ensure_icon(ctx, &pkg);
        ui.horizontal(|ui| {
            if let Some(Some(img)) = self.icons.get(&pkg.name) {
                let id = img.texture.id();
                let size = fit_size(img.size, 48.0);
                ui.add(egui::Image::new(egui::load::SizedTexture::new(id, size)));
            } else {
                let initial = pkg
                    .name
                    .chars()
                    .next()
                    .map(|c| c.to_ascii_uppercase().to_string())
                    .unwrap_or_else(|| "?".to_string());
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(48.0, 48.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(rect, 6.0, egui::Color32::from_rgb(70, 100, 120));
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    initial,
                    egui::FontId::proportional(22.0),
                    egui::Color32::WHITE,
                );
            }
            ui.vertical(|ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(egui::Button::new(egui::RichText::new(&title).strong()).frame(false))
                        .clicked()
                    {
                        self.navigate(Route::Package {
                            name: pkg.name.clone(),
                            key: None,
                        });
                    }
                    if let Some(v) = &view {
                        ui.label(format!("{} {}-{}", pkg.name, v.version, v.release));
                        if pkg.versions.len() > 1 {
                            ui.label(format!(
                                "({} {}, {} {})",
                                pkg.versions.len(),
                                self.t("card.releases"),
                                count_distinct_versions(&pkg),
                                self.t("card.versions")
                            ));
                        }
                    }
                });
                if !summary.is_empty() {
                    ui.label(summary);
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("arch: {}", pkg.arch));
                    if let Some(lic) = &pkg.license {
                        ui.label(format!("license: {lic}"));
                    }
                    if let Some(v) = &view {
                        if let Some(uri) = start_uri(v.ipfs_cid.as_deref()) {
                            if ui.button(self.t("action.start")).clicked() {
                                self.run_appspec_action(&uri);
                            }
                        }
                        if let Some(uri) = install_uri(v.ipfs_cid.as_deref()) {
                            if ui.button(self.t("action.install")).clicked() {
                                self.run_appspec_action(&uri);
                            }
                        }
                    }
                    if let Some(url) = pkg.source_url.clone().or_else(|| pkg.url.clone()) {
                        if ui.button(self.t("action.source_link")).clicked() {
                            self.open_url(&url);
                        }
                    }
                });
            });
        });
    }

    fn show_package(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        name: &str,
        key: &Option<String>,
    ) {
        let Some(pkg) = self.find_package(name) else {
            ui.heading(self.t("notfound.title"));
            ui.label(name);
            return;
        };
        let Some(view) = self.selected_version(&pkg, key).cloned() else {
            ui.heading(self.t("notfound.title"));
            return;
        };
        let strings = package_strings(
            self.source.as_ref(),
            &self.cfg,
            &pkg.name,
            &self.lang,
            &self.strings,
        );
        let title = display_name(&pkg, &strings);
        let summary = package_summary(&pkg, Some(&view), &strings);
        let is_latest = view.key == pkg.latest;

        self.ensure_icon(ctx, &pkg);
        ui.horizontal(|ui| {
            if let Some(Some(img)) = self.icons.get(&pkg.name) {
                let id = img.texture.id();
                let size = fit_size(img.size, 72.0);
                ui.add(egui::Image::new(egui::load::SizedTexture::new(id, size)));
            }
            ui.vertical(|ui| {
                ui.heading(&title);
                ui.label(format!(
                    "{} · {}-{} ({})",
                    pkg.name, view.version, view.release, view.arch
                ));
                if !summary.is_empty() {
                    ui.label(summary);
                }
                if !is_latest {
                    ui.colored_label(
                        egui::Color32::from_rgb(180, 120, 20),
                        self.t("label.not_latest"),
                    );
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if let Some(uri) = start_uri(view.ipfs_cid.as_deref()) {
                if ui.button(self.t("action.start")).clicked() {
                    self.run_appspec_action(&uri);
                }
            }
            if let Some(uri) = install_uri(view.ipfs_cid.as_deref()) {
                if ui.button(self.t("action.install")).clicked() {
                    self.run_appspec_action(&uri);
                }
            }
            if let Some(url) = pkg.source_url.clone().or_else(|| pkg.url.clone()) {
                if ui.button(self.t("label.source")).clicked() {
                    self.open_url(&url);
                }
            }
            if let Some(url) = pkg.documentation_url.clone() {
                if ui.button(self.t("label.documentation")).clicked() {
                    self.open_url(&url);
                }
            }
            if let Some(url) = pkg.url.clone() {
                if ui.button(self.t("label.homepage")).clicked() {
                    self.open_url(&url);
                }
            }
            if let Some(cid) = view.ipfs_cid.as_deref() {
                let url = format!("https://ipfs.io/ipfs/{cid}");
                if ui.button(self.t("action.ipfs")).clicked() {
                    self.open_url(&url);
                }
            }
        });
        ui.separator();

        egui::CollapsingHeader::new(self.t("section.facts"))
            .default_open(true)
            .show(ui, |ui| {
                let size = if view.kind == "bundle" {
                    crate::site::assets::format_size(view.bundle_size.unwrap_or(view.sif_size))
                } else {
                    crate::site::assets::format_size(view.sif_size)
                };
                egui::Grid::new("facts")
                    .num_columns(2)
                    .striped(true)
                    .show(ui, |ui| {
                        fact(
                            ui,
                            &self.t("label.version"),
                            &format!("{}-{}", view.version, view.release),
                        );
                        if view.epoch > 0 {
                            fact(ui, &self.t("label.epoch"), &view.epoch.to_string());
                        }
                        fact(ui, &self.t("label.arch"), &view.arch);
                        fact(ui, &self.t("label.kind"), &view.kind);
                        fact(ui, &self.t("label.size"), &size);
                        if let Some(lic) = &view.license {
                            fact(ui, &self.t("label.license"), lic);
                        }
                        fact(ui, &self.t("label.sha256"), &view.sif_sha256);
                        fact(ui, &self.t("label.built"), &view.built_at);
                        fact(ui, &self.t("label.generator"), &view.generator);
                        if let Some(base) = &view.base_digest {
                            fact(ui, &self.t("label.base"), base);
                        }
                        if !view.requires.is_empty() {
                            fact(ui, &self.t("label.requires"), &view.requires.join(", "));
                        }
                        if !view.provides.is_empty() {
                            fact(ui, &self.t("label.provides"), &view.provides.join(", "));
                        }
                        if !view.conflicts.is_empty() {
                            fact(ui, &self.t("label.conflicts"), &view.conflicts.join(", "));
                        }
                    });
            });

        let description = view
            .description
            .clone()
            .or_else(|| pkg.description.clone())
            .unwrap_or_default();
        let blocks = markdown_blocks(&description);
        if blocks.is_empty() {
            ui.label(self.t("label.no_description"));
        } else {
            let clicked = show_markdown(ui, &blocks);
            for url in clicked {
                self.open_url(&url);
            }
        }

        if pkg.versions.len() > 1
            || pkg
                .versions
                .first()
                .map(|v| v.key != pkg.latest)
                .unwrap_or(false)
        {
            egui::CollapsingHeader::new(self.t("section.versions"))
                .default_open(true)
                .show(ui, |ui| {
                    for v in pkg.versions.iter().rev() {
                        let label = format!(
                            "{}-{} · {} · {}",
                            v.version,
                            v.release,
                            v.arch,
                            crate::site::assets::format_size(v.sif_size)
                        );
                        let selected = v.key == view.key;
                        if ui.selectable_label(selected, label).clicked() {
                            self.navigate(Route::Package {
                                name: pkg.name.clone(),
                                key: if v.key == pkg.latest {
                                    None
                                } else {
                                    Some(v.key.clone())
                                },
                            });
                        }
                    }
                });
        }

        if !pkg.screenshots.is_empty() {
            self.ensure_shots(ctx, &pkg);
            egui::CollapsingHeader::new(self.t("section.gallery"))
                .default_open(false)
                .show(ui, |ui| {
                    for shot in &pkg.screenshots {
                        let key = (pkg.name.clone(), shot.file.clone());
                        if let Some(Some(img)) = self.shots.get(&key) {
                            let id = img.texture.id();
                            let size = fit_size(img.size, 640.0);
                            ui.add(egui::Image::new(egui::load::SizedTexture::new(id, size)));
                            if !shot.caption.is_empty() {
                                ui.label(&shot.caption);
                            } else if !shot.alt.is_empty() {
                                ui.label(&shot.alt);
                            }
                            ui.add_space(6.0);
                        }
                    }
                });
        }

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if let Some(url) = pkg.source_url.clone().or_else(|| pkg.url.clone()) {
                if ui.button(self.t("action.source_link")).clicked() {
                    self.open_url(&url);
                }
            }
            ui.label(format!(
                "{}: {}",
                self.t("label.summary"),
                pkg.summary.clone().unwrap_or_default()
            ));
        });
    }
}

fn fact(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.label(egui::RichText::new(label).strong());
    ui.label(value);
    ui.end_row();
}

fn count_distinct_versions(pkg: &SitePackage) -> usize {
    pkg.versions
        .iter()
        .map(|v| v.version.as_str())
        .collect::<std::collections::BTreeSet<_>>()
        .len()
}

fn fit_size(size: egui::Vec2, max: f32) -> egui::Vec2 {
    let m = size.x.max(size.y).max(1.0);
    let scale = (max / m).min(1.0);
    size * scale
}

fn show_markdown(ui: &mut egui::Ui, blocks: &[MdBlock]) -> Vec<String> {
    let mut clicked = Vec::new();
    for block in blocks {
        ui.horizontal_wrapped(|ui| {
            if let Some(level) = block.heading {
                let size = match level {
                    1 => 24.0,
                    2 => 20.0,
                    3 => 18.0,
                    _ => 16.0,
                };
                let text: String = block.spans.iter().map(|s| s.text.as_str()).collect();
                ui.label(egui::RichText::new(text).size(size).strong());
                return;
            }
            if let Some(bullet) = &block.bullet {
                ui.label(bullet);
            }
            let prefix_quote = if block.quote { "│ " } else { "" };
            if block.quote {
                ui.label(prefix_quote);
            }
            for span in &block.spans {
                if let Some(link) = &span.link {
                    if ui.link(&span.text).clicked() {
                        clicked.push(link.clone());
                    }
                } else {
                    let mut rt = egui::RichText::new(&span.text);
                    if span.strong {
                        rt = rt.strong();
                    }
                    if span.italic {
                        rt = rt.italics();
                    }
                    if span.code || block.code_block {
                        rt = rt.code();
                    }
                    ui.label(rt);
                }
            }
        });
        ui.add_space(2.0);
    }
    clicked
}

fn load_texture(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Option<LoadedImage> {
    let is_svg = std::str::from_utf8(bytes)
        .ok()
        .map(|s| s.contains("<svg"))
        .unwrap_or(false);
    if is_svg {
        let tree = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default()).ok()?;
        let size = tree.size();
        let w = size.width().ceil().max(1.0) as u32;
        let h = size.height().ceil().max(1.0) as u32;
        let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::default(),
            &mut pixmap.as_mut(),
        );
        let rgba = pixmap.data().to_vec();
        let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
        let texture = ctx.load_texture(name, image, egui::TextureOptions::LINEAR);
        return Some(LoadedImage {
            size: egui::vec2(w as f32, h as f32),
            texture,
        });
    }
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
    let texture = ctx.load_texture(name, image, egui::TextureOptions::LINEAR);
    Some(LoadedImage {
        size: egui::vec2(w as f32, h as f32),
        texture,
    })
}

fn window_state_path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("appspec/site-desktop-window.txt")
}

fn load_window_size(path: &std::path::Path) -> Option<[f32; 2]> {
    let text = std::fs::read_to_string(path).ok()?;
    let (w, h) = text.trim().split_once('x')?;
    let w: f32 = w.parse().ok()?;
    let h: f32 = h.parse().ok()?;
    if w.is_finite() && h.is_finite() && w >= 400.0 && h >= 300.0 {
        Some([w, h])
    } else {
        None
    }
}

fn save_window_size(path: &std::path::Path, size: [f32; 2]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, format!("{}x{}", size[0], size[1]));
}
