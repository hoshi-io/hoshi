mod install;
mod calls;
mod sandbox;
pub mod types;
pub mod html_query;
pub mod dev;

use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use tokio::fs;
use tracing::{error, info, instrument, warn};
use types::{Extension, ExtensionManifest, ExtensionType, SettingDefinition};

pub type ExtensionStateStore = Arc<Mutex<HashMap<String, HashMap<String, Value>>>>;

use crate::error::{CoreError, CoreResult};
use crate::headless::{noop_headless, HeadlessHandle};
use crate::paths::AppPaths;

const BASE: &str  = include_str!("base/Base.js");
const ANIME: &str = include_str!("base/Anime.js");
const MANGA: &str = include_str!("base/Manga.js");
const NOVEL: &str = include_str!("base/Novel.js");
const TORRENT: &str = include_str!("base/Torrent.js");
const LNREADER: &str = include_str!("compatibility/lnreader.js");
const STREMIO: &str = include_str!("compatibility/stremio.js");

/// Compatibility layers that still exist; extensions from dropped ones are skipped at load.
const KNOWN_SOURCES: &[&str] = &["lnreader", "stremio"];

static LNREADER_ARC: OnceLock<Arc<str>> = OnceLock::new();
static STREMIO_ARC: OnceLock<Arc<str>> = OnceLock::new();
const SANDBOX_BOOTSTRAP: &str = include_str!("sandbox/bootstrap.js");

pub struct ExtensionManager {
    extensions: RwLock<HashMap<String, Extension>>,
    extensions_dir: PathBuf,
    headless: HeadlessHandle,
    extension_state: ExtensionStateStore,
    /// One client per extension so each gets its own cookie jar, like a browser profile.
    /// Dropped on (re)insert and remove, so updates and dev reloads start with no cookies.
    clients: Mutex<HashMap<String, reqwest::Client>>,
}

impl ExtensionManager {
    pub fn new(paths: &AppPaths) -> CoreResult<Self> {
        let extensions_dir = paths.base_dir.join("extensions");
        Ok(Self {
            extensions: RwLock::new(HashMap::new()),
            extensions_dir,
            headless: noop_headless(),
            extension_state: Arc::new(Mutex::new(HashMap::new())),
            clients: Mutex::new(HashMap::new()),
        })
    }

    pub(super) fn client_for(&self, extension_id: &str) -> CoreResult<reqwest::Client> {
        let mut clients = self.clients.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(c) = clients.get(extension_id) {
            return Ok(c.clone());
        }
        let client = crate::http_client_builder()
            .cookie_provider(Arc::new(reqwest::cookie::Jar::default()))
            .build()
            .map_err(|e| crate::core_err!(Internal, "error.system.http_client_failed", e))?;
        clients.insert(extension_id.to_string(), client.clone());
        Ok(client)
    }

    fn drop_client(&self, extension_id: &str) {
        self.clients.lock().unwrap_or_else(|p| p.into_inner()).remove(extension_id);
    }

    fn with_registry<T>(&self, f: impl FnOnce(&HashMap<String, Extension>) -> T) -> T {
        f(&self.extensions.read().unwrap_or_else(|p| p.into_inner()))
    }

    pub(super) fn get(&self, extension_id: &str) -> Option<Extension> {
        self.with_registry(|m| m.get(extension_id).cloned())
    }

    pub(super) fn insert(&self, extension: Extension) {
        self.drop_client(&extension.id);
        self.extensions
            .write()
            .unwrap_or_else(|p| p.into_inner())
            .insert(extension.id.clone(), extension);
    }

    pub(super) fn remove(&self, extension_id: &str) {
        self.drop_client(extension_id);
        self.extensions
            .write()
            .unwrap_or_else(|p| p.into_inner())
            .remove(extension_id);
    }

    pub fn list_extensions(&self) -> Vec<Extension> {
        self.with_registry(|m| m.values().filter(|e| !e.dev).cloned().collect())
    }

    pub fn list_dev_extensions(&self) -> Vec<Extension> {
        self.with_registry(|m| m.values().filter(|e| e.dev).cloned().collect())
    }

    pub fn get_extensions_by_type(&self, target_type: ExtensionType) -> Vec<String> {
        self.with_registry(|m| {
            m.values()
                .filter(|e| e.ext_type == target_type)
                .map(|e| e.id.clone())
                .collect()
        })
    }

    pub fn has(&self, extension_id: &str) -> bool {
        self.with_registry(|m| m.contains_key(extension_id))
    }

    pub fn is_nsfw(&self, extension_id: &str) -> bool {
        self.with_registry(|m| m.get(extension_id).map(|ext| ext.nsfw).unwrap_or(false))
    }

    pub fn skip_default_processing(&self, extension_id: &str) -> bool {
        self.with_registry(|m| m.get(extension_id).map(|ext| ext.skip_default_processing).unwrap_or(false))
    }

    pub fn exact_results(&self, extension_id: &str) -> bool {
        self.with_registry(|m| m.get(extension_id).map(|ext| ext.exact_results).unwrap_or(false))
    }

    pub fn content_type(&self, extension_id: &str) -> crate::content::models::ContentType {
        use crate::content::models::ContentType;
        self.with_registry(|m| match m.get(extension_id).map(|e| &e.ext_type) {
            Some(ExtensionType::Manga) => ContentType::Manga,
            Some(ExtensionType::Novel) => ContentType::Novel,
            _ => ContentType::Anime,
        })
    }

    pub fn headless_available(&self) -> bool {
        self.headless.is_available()
    }

    pub fn set_headless(&mut self, headless: HeadlessHandle) {
        self.headless = headless;
    }

    #[instrument(skip(self))]
    pub async fn load_extensions(&mut self) -> CoreResult<()> {
        let mut entries = fs::read_dir(&self.extensions_dir).await.map_err(CoreError::Io)?;
        let mut loaded_count = 0;

        while let Some(entry) = entries.next_entry().await.map_err(CoreError::Io)? {
            let path = entry.path();
            if !path.is_dir() { continue; }

            let manifest_path = path.join("manifest.yaml");
            if !manifest_path.exists() { continue; }

            let yaml_content = match fs::read_to_string(&manifest_path).await {
                Ok(c) => c,
                Err(e) => {
                    warn!(path = %manifest_path.display(), error = ?e, "Could not read manifest file");
                    continue;
                }
            };

            let manifest: ExtensionManifest = match serde_yaml::from_str(&yaml_content) {
                Ok(m) => m,
                Err(e) => {
                    error!(path = %manifest_path.display(), error = ?e, "Invalid YAML format in manifest");
                    continue;
                }
            };

            // Installed manifests are untrusted input too: the id later picks folders
            // and `main` picks a file to read/write. Skip anything that isn't plain.
            if install::validate_extension_id(&manifest.id).is_err()
                || install::validate_script_file(&manifest.main).is_err()
            {
                error!(path = %manifest_path.display(), "Skipping extension with an unsafe id or main script path");
                continue;
            }

            if manifest.source.as_deref().is_some_and(|s| !KNOWN_SOURCES.contains(&s)) {
                warn!(ext = %manifest.id, source = ?manifest.source, "Skipping extension from an unsupported compatibility layer");
                continue;
            }

            let script_path = path.join(&manifest.main);
            if !script_path.exists() {
                error!(ext = %manifest.id, expected_path = %script_path.display(), "Main JS file declared in manifest is missing");
                continue;
            }

            match script_path.extension().and_then(|e| e.to_str()) {
                Some("js") => {}
                _ => {
                    warn!(ext = %manifest.id, script = %script_path.display(), "Only .js extension scripts are supported");
                    continue;
                }
            }

            let settings = load_settings(&path, &manifest.settings).await;

            let extension = Extension {
                id: manifest.id.clone(),
                name: manifest.name,
                version: manifest.version,
                author: manifest.author.unwrap_or_else(|| "Unknown".to_string()),
                icon: manifest.icon,
                ext_type: manifest.ext_type,
                script_path,
                language: manifest.language,
                nsfw: manifest.nsfw,
                skip_default_processing: manifest.skip_default_processing,
                setting_definitions: manifest.settings,
                settings,
                source: manifest.source,
                dev: manifest.dev,
                exact_results: manifest.exact_results,
            };

            self.insert(extension);
            loaded_count += 1;
        }

        info!(count = loaded_count, "Extensions loaded from disk successfully");
        Ok(())
    }
}

pub(super) async fn load_settings(
    ext_dir: &PathBuf,
    definitions: &[SettingDefinition],
) -> HashMap<String, Value> {
    let mut settings: HashMap<String, Value> = definitions
        .iter()
        .map(|d| (d.key.clone(), d.default.clone()))
        .collect();

    let settings_path = ext_dir.join("settings.json");
    if settings_path.exists() {
        if let Ok(raw) = fs::read_to_string(&settings_path).await {
            if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&raw) {
                for def in definitions {
                    if let Some(user_value) = map.get(&def.key) {
                        settings.insert(def.key.clone(), user_value.clone());
                    }
                }
            }
        }
    }

    settings
}

pub(super) async fn persist_settings(ext_dir: &PathBuf, settings: &HashMap<String, Value>) {
    let path = ext_dir.join("settings.json");
    match serde_json::to_string_pretty(settings) {
        Ok(json) => {
            if let Err(e) = fs::write(&path, json).await {
                warn!("Could not write settings.json to {:?}: {}", path, e);
            }
        }
        Err(e) => warn!("Could not serialise settings for {:?}: {}", path, e),
    }
}