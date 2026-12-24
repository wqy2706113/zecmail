//! One-shot Android exports. The renderer cannot nominate a source path or a destination URI.
use std::path::PathBuf;
use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::{AppHandle, Manager, Wry};

struct Picker(PluginHandle<Wry>);

pub(crate) fn init() -> TauriPlugin<Wry> {
    Builder::new("zecmail-documents")
        .setup(|app, api| {
            let picker =
                api.register_android_plugin("app.zecmail.masquerade", "BackupExportPlugin")?;
            app.manage(Picker(picker));
            Ok(())
        })
        .build()
}

pub(super) struct Document {
    pub(super) path: PathBuf,
    name: String,
}

impl Document {
    pub(super) fn new(app: &AppHandle, extension: &str) -> Result<Self, String> {
        let cache = app
            .path()
            .app_cache_dir()
            .map_err(|_| "Local cache unavailable.")?;
        let name = format!("ZecMail-{:032x}.{extension}", rand::random::<u128>());
        Ok(Self {
            path: cache.join(&name),
            name,
        })
    }

    pub(super) async fn save(self, app: &AppHandle) -> Result<String, String> {
        let picker = app.state::<Picker>();
        let saved: bool = picker
            .inner()
            .0
            .run_mobile_plugin_async("save", serde_json::json!({ "name": &self.name }))
            .await
            .map_err(|_| "Could not save the file. Choose a writable location and try again.")?;
        if !saved {
            return Err("Export canceled. No copy was saved.".into());
        }
        Ok(self.name.clone())
    }
}

impl Drop for Document {
    fn drop(&mut self) {
        // Only the fresh, app-generated staging file. The selected document is owned by Android.
        let _ = std::fs::remove_file(&self.path);
    }
}
