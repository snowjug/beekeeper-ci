//! The smart model: the choice of the setup (`llm:*`), the app's own model (downloaded as a pack, its server run and
//! kept warm while it is chosen) and the providers that the smart path asks.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use beekeeper_core::actions::Platform as _;
use beekeeper_core::llm::{self, Provider};
use beekeeper_core::local_model::{LocalModel, PACK, local_model};
use beekeeper_core::packs::Packs;
use beekeeper_core::setup::{self, Choice};
use beekeeper_core::smart::{self, guard};
use beekeeper_platform::keys::KeyStore;
use beekeeper_platform::llm_server::{LlmServer, unpack};
use beekeeper_platform::{Https, KeyCheck, SystemPlatform, check_key, ollama_models};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::onboarding::ONBOARDING;
use crate::preferences::SETTINGS;
use crate::shell::{self, Shell};

/// A large model loads from a slow disk in minutes.
const PATIENCE: Duration = Duration::from_secs(600);

#[derive(Default)]
struct Server {
    running: Option<LlmServer>,
    starting: bool,
    /// It did not start, until it is chosen again.
    failed: bool,
}

struct Local {
    model: LocalModel,
    packs: Arc<Packs>,
    server: Mutex<Server>,
}

pub struct Models {
    local: Option<Arc<Local>>,
    keys: KeyStore,
    ollama: Mutex<Vec<String>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The setup's screens hear how it goes.
fn tell(app: &AppHandle) {
    let models = app.state::<Models>();
    let status = models.status(&app.state::<Shell>().settings());
    for page in [SETTINGS, ONBOARDING] {
        if app.get_webview_window(page).is_some() {
            shell::send(app, page, "llm:state", status.clone());
        }
    }
}

/// Whether the settings ask for the app's own model to answer.
fn wanted(settings: &Value) -> bool {
    settings["ai"]["localModel"] == true && settings["ai"]["preferredFast"] != "off"
}

impl Local {
    fn folder(&self) -> Option<PathBuf> {
        self.packs.folder(PACK)
    }

    /// The app's own model as the smart path asks it.
    fn provider(&self, server: &LlmServer) -> Provider {
        Provider {
            id: "local".to_string(),
            base_url: server.base_url(),
            model: self.model.name.clone(),
            key: Some(server.key().to_string()),
            local: true,
        }
    }

    /// Unpacks the server and starts it, then waits until the model is loaded.
    fn start(&self) -> Result<LlmServer, String> {
        let folder = self.folder().ok_or("The model is not downloaded.")?;
        let version = &self.model.pack.files[0].sha256[..8];
        let runtime = folder.join(format!("runtime-{version}"));
        let program = runtime.join(&self.model.server);
        if !program.is_file() {
            unpack(&folder.join(&self.model.archive), &runtime)
                .map_err(|error| error.to_string())?;
        }
        let mut server = LlmServer::start(&program, &folder.join(&self.model.file))
            .map_err(|error| error.to_string())?;
        if !server.wait_ready(PATIENCE) {
            return Err("The model server did not start.".to_string());
        }
        Ok(server)
    }
}

impl Models {
    /// `models` is the app's models folder; keys are kept by the system, or in `data` where it has no store.
    pub fn open(app: &AppHandle, data: &Path, models: &Path) -> Self {
        let pages = app.clone();
        let local = local_model(std::env::consts::OS, std::env::consts::ARCH).map(|model| {
            let packs = Arc::new(Packs::new(
                [(PACK.to_string(), model.pack.clone())].into(),
                vec![models.to_path_buf()],
                Arc::new(Https::new()),
                move || {
                    shell::on_main(&pages, |app| {
                        app.state::<Models>()
                            .follow(app, &app.state::<Shell>().settings());
                        tell(app);
                    });
                },
            ));
            Arc::new(Local {
                model,
                packs,
                server: Mutex::default(),
            })
        });
        Models {
            local,
            keys: KeyStore::new(data.to_path_buf()),
            ollama: Mutex::default(),
        }
    }

    fn local_state(&self) -> Value {
        let Some(local) = &self.local else {
            return json!({ "state": "unsupported", "receivedBytes": 0, "totalBytes": 0 });
        };
        let mut pack = local.packs.status(true)[PACK].take();
        let server = lock(&local.server);
        let state = match pack["state"].as_str() {
            Some("ready") if server.starting => "starting",
            Some("ready") if server.failed => "error",
            Some("extracting") => "downloading",
            Some(state) => state,
            None => "missing",
        };
        pack["state"] = state.into();
        if server.failed {
            pack["message"] = "The model did not start.".into();
        }
        pack
    }

    /// `llm:status`.
    pub fn status(&self, settings: &Value) -> Value {
        json!({
            "chosen": setup::chosen(settings),
            "localOnly": settings["ai"]["localOnly"] == true,
            "local": self.local_state(),
            "ollama": lock(&self.ollama).clone(),
        })
    }

    /// Looks for an Ollama on this PC, then `llm:status`.
    pub fn look(&self, settings: &Value) -> Value {
        let found = ollama_models(setup::OLLAMA);
        *lock(&self.ollama) = found;
        self.status(settings)
    }

    /// `llm:use`: a key is checked and kept before the settings name its service. Slow: off the main thread.
    pub fn use_choice(&self, app: &AppHandle, input: &Value) -> Result<Value, String> {
        let choice = setup::choice(input).ok_or("Invalid input for llm:use")?;
        if let Some(key) = setup::new_key(&choice)? {
            match check_key(&key.address, &key.key, key.name == "llm:anthropic") {
                KeyCheck::Refused => return Err("That key didn't work.".to_string()),
                KeyCheck::Unreachable => {
                    return Err("Couldn't reach it. Check your internet.".to_string());
                }
                KeyCheck::Taken => self.keys.set(&key.name, &key.address, &key.key)?,
            }
        }
        let patch = setup::patch(&app.state::<Shell>().settings(), &choice)?;
        let settings = shell::change_settings(app, SETTINGS, &patch)?;
        if choice == Choice::Local
            && let Some(local) = &self.local
        {
            lock(&local.server).failed = false;
            local.packs.ensure(PACK);
        }
        Ok(self.status(&settings))
    }

    /// `llm:cancel`.
    pub fn cancel(&self, settings: &Value) -> Value {
        if let Some(local) = &self.local {
            local.packs.cancel(PACK);
        }
        self.status(settings)
    }

    /// Runs the server while the app's own model is chosen and downloaded, and ends it when not.
    pub fn follow(&self, app: &AppHandle, settings: &Value) {
        let Some(local) = &self.local else {
            return;
        };
        let mut server = lock(&local.server);
        if !wanted(settings) {
            server.running = None;
            server.failed = false;
            return;
        }
        if server
            .running
            .as_mut()
            .is_some_and(|server| server.running())
        {
            return;
        }
        server.running = None;
        if server.starting || server.failed || local.folder().is_none() {
            return;
        }
        server.starting = true;
        drop(server);
        let (local, app) = (Arc::clone(local), app.clone());
        let started = std::thread::Builder::new()
            .name("model-server".into())
            .spawn(move || {
                let started = local.start();
                let settings = app.state::<Shell>().settings();
                let mut server = lock(&local.server);
                server.starting = false;
                let mut warm = None;
                match started {
                    Ok(running) if wanted(&settings) => {
                        let may_act = guard::may_act(&settings);
                        warm = Some(smart::warm_up(&local.provider(&running), may_act));
                        server.running = Some(running);
                    }
                    Ok(_) => {}
                    Err(why) => {
                        eprintln!("The model server: {why}");
                        server.failed = true;
                    }
                }
                drop(server);
                shell::on_main(&app, tell);
                // Read ahead, so that the first request is as quick as the next.
                if let Some(post) = warm {
                    let platform = app.state::<SystemPlatform>();
                    let _ = platform.post_lines(&post, &mut |_| true);
                }
            });
        if let Err(error) = started {
            eprintln!("The model server cannot be started: {error}");
        }
    }

    /// The models that the smart path asks, best first (`llm::providers`): the app's own where its server is ready.
    pub fn providers(&self, settings: &Value) -> Vec<Provider> {
        let own = self.local.as_ref().and_then(|local| {
            let mut server = lock(&local.server);
            let running = server.running.as_mut()?;
            running.running().then(|| local.provider(running))
        });
        llm::providers(settings, |name, address| self.keys.get(name, address), own)
    }

    /// The server ends with the app.
    pub fn stop(&self) {
        if let Some(local) = &self.local {
            lock(&local.server).running = None;
        }
    }
}
