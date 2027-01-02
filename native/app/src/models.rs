//! The smart model: the choice of the setup (`llm:*`), the app's own model (downloaded as a pack, its server run and
//! kept warm while it is chosen) and the providers that the smart path asks.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use beekeeper_core::actions::Platform as _;
use beekeeper_core::cloud_speech;
use beekeeper_core::download::Failure;
use beekeeper_core::live;
use beekeeper_core::llm::{self, Provider};
use beekeeper_core::local_model::{LocalModel, PACK, local_model};
use beekeeper_core::packs::Packs;
use beekeeper_core::setup::{self, Choice};
use beekeeper_core::smart::{self, guard};
use beekeeper_core::speech::detect_language;
use beekeeper_platform::keys::KeyStore;
use beekeeper_platform::llm_server::{LlmServer, Stopper, graphics, unpack};
use beekeeper_platform::{Https, KeyCheck, SystemPlatform, check_key, ollama_models};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::cloud;
use crate::onboarding::ONBOARDING;
use crate::preferences::SETTINGS;
use crate::shell::{self, Shell};

/// A large model loads from a slow disk in minutes.
const PATIENCE: Duration = Duration::from_secs(600);
/// How often a running server is looked at.
const WATCH: Duration = Duration::from_secs(5);
/// How often an idle model on this PC reads ahead again.
const WARM: Duration = Duration::from_secs(10 * 60);
/// How long after a failed download of the model it is tried again.
const RETRY: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Server {
    running: Option<LlmServer>,
    /// The one that loads, which a change of the choice ends.
    loading: Option<Stopper>,
    starting: bool,
    /// It did not start, until it is chosen again.
    failed: bool,
    /// The app ends.
    closing: bool,
    /// How many servers have been started: the watch of an earlier one ends.
    loads: u64,
    /// The running one uses the graphics card.
    on_graphics: bool,
    /// One on the graphics card ended by itself: the processor runs the model from then on.
    no_graphics: bool,
}

struct Local {
    model: LocalModel,
    packs: Arc<Packs>,
    server: Mutex<Server>,
}

pub struct Models {
    local: Option<Arc<Local>>,
    /// Kept while the download of the app's own model is cancelled, so that a start doesn't begin it again.
    cancelled: PathBuf,
    keys: KeyStore,
    ollama: Mutex<Vec<String>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The setup's screens hear how it goes.
pub fn tell(app: &AppHandle) {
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

    /// Unpacks the server anew from its checked archive: its program, and the model's file.
    fn unpacked(&self) -> Result<(PathBuf, PathBuf), String> {
        let folder = self.folder().ok_or("The model is not downloaded.")?;
        let archive = &self.model.pack.files[0];
        let runtime = folder.join(format!("runtime-{}", &archive.sha256[..8]));
        unpack(
            &folder.join(&self.model.archive),
            archive.bytes,
            &archive.sha256,
            &runtime,
        )
        .map_err(|error| error.to_string())?;
        Ok((
            runtime.join(&self.model.server),
            folder.join(&self.model.file),
        ))
    }
}

/// Until another server is started or the choice ends this one: one that ends on its own (short of memory, or ended by
/// another program) shows so in an open setup, and the next request starts it again (`providers`). On mains power it
/// reads ahead again every so often, so that the system does not page it out and the first request after an idle hour is
/// as quick as any.
fn watch(app: &AppHandle, local: &Local, load: u64) {
    let mut warmed = Instant::now();
    loop {
        std::thread::sleep(WATCH);
        let mut server = lock(&local.server);
        if server.loads != load {
            return;
        }
        let Some(running) = server.running.as_mut() else {
            return;
        };
        if !running.running() {
            drop(server);
            shell::on_main(app, tell);
            return;
        }
        if warmed.elapsed() < WARM {
            continue;
        }
        let may_act = guard::may_act(&app.state::<Shell>().settings());
        let post = smart::warm_up(&local.provider(running), may_act);
        drop(server);
        warmed = Instant::now();
        let platform = app.state::<SystemPlatform>();
        if platform.battery().is_ok_and(|battery| battery.on_ac) {
            let _ = platform.post_lines(&post, &mut |_| true);
        }
    }
}

/// Starts the server and waits until it is ready; None when the choice changed meanwhile. A discrete graphics card
/// with room for the model runs it; the processor does where there is none, or the server does not come up on it.
fn load(app: &AppHandle, local: &Local) -> Result<Option<LlmServer>, String> {
    let (program, model) = local.unpacked()?;
    let needed = local.model.pack.files[1].bytes / (1024 * 1024) + 800;
    let mut device = if lock(&local.server).no_graphics {
        None
    } else {
        graphics(&program, needed)
    };
    loop {
        let mut server = LlmServer::start(&program, &model, device.as_deref())
            .map_err(|error| error.to_string())?;
        {
            let mut state = lock(&local.server);
            if state.closing || !wanted(&app.state::<Shell>().settings()) {
                return Ok(None);
            }
            state.loading = Some(server.stopper());
            state.on_graphics = device.is_some();
        }
        let ready = server.wait_ready(PATIENCE);
        // Taken by `follow` or `stop`, which ended it while it loaded (c-adv 065009 F4).
        match lock(&local.server).loading.take() {
            None => return Ok(None),
            Some(_) if ready => return Ok(Some(server)),
            Some(_) if device.is_some() => device = None,
            Some(_) => return Err("The model server did not start.".to_string()),
        }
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
            cancelled: data.join("local-model-cancelled"),
            keys: KeyStore::new(data.to_path_buf()),
            ollama: Mutex::default(),
        }
    }

    /// Gemini's provider with its key, for a live conversation.
    pub fn gemini(&self, settings: &Value) -> Option<Provider> {
        let keys = |name: &str, address: &str| self.keys.get(name, address);
        live::gemini(&llm::word_providers(settings, keys, None)).cloned()
    }

    /// Groq's provider, where its Whisper hears him first: a Groq key is there, and the words may leave this PC (not
    /// while questions stay on it, nor under the monthly limit).
    fn cloud_ears(&self, settings: &Value) -> Option<Provider> {
        if llm::monthly_limit(settings).is_some() {
            return None;
        }
        let keys = |name: &str, address: &str| self.keys.get(name, address);
        cloud_speech::groq_ears(&llm::word_providers(settings, keys, None)).cloned()
    }

    /// Whether a request with words of his own is heard by Groq first (not dictation, which stays on this PC).
    pub fn hears_in_cloud(&self, settings: &Value) -> bool {
        self.cloud_ears(settings).is_some()
    }

    /// What Groq's Whisper hears in a recording, and its language, where `hears_in_cloud`.
    pub fn hear(&self, settings: &Value, samples: &[f32]) -> Option<(String, String)> {
        let groq = self.cloud_ears(settings)?;
        let language = settings["voice"]["language"].as_str().unwrap_or("auto");
        let text = cloud_speech::groq_hear(&cloud::send, &groq, samples, language)
            .inspect_err(|why| eprintln!("{why}"))
            .ok()
            .filter(|text| !text.is_empty())?;
        let lang = detect_language(&text).to_string();
        Some((text, lang))
    }

    /// A user of the old app who never chose a model (it had no first-run like this one's) gets the app's own, so that a
    /// question is not met with silence (the owner, 2 January). True when it was chosen now.
    pub fn choose_for_the_old_apps_user(&self, app: &AppHandle, electron: Option<&Path>) -> bool {
        let settings = app.state::<Shell>().settings();
        // Electron's own profile beside the settings: they are the old app's, not this app's written in its place.
        if self.local.is_none()
            || self.cancelled.exists()
            || !electron.is_some_and(|data| data.join("Local State").is_file())
            || settings["onboarding"]["completed"] != true
            || setup::chosen(&settings).is_some()
        {
            return false;
        }
        let chosen = setup::patch(&settings, &Choice::Local)
            .and_then(|patch| shell::change_settings(app, SETTINGS, &patch));
        chosen
            .inspect_err(|why| eprintln!("The model could not be chosen: {why}"))
            .is_ok()
    }

    /// At the start: a download that a quit or a restart cut off goes on, unless it was cancelled. One that fails for a
    /// reason that may pass (the connection) is tried again by itself.
    pub fn resume(&self, app: &AppHandle, settings: &Value) {
        let Some(local) = &self.local else {
            return;
        };
        if wanted(settings) && !self.cancelled.exists() {
            local.packs.ensure(PACK);
        }
        let (app, local) = (app.clone(), Arc::clone(local));
        let started = std::thread::Builder::new()
            .name("model-retry".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(RETRY);
                    let models = app.state::<Models>();
                    if local.packs.failure(PACK).is_some_and(Failure::may_pass)
                        && wanted(&app.state::<Shell>().settings())
                        && !models.cancelled.exists()
                    {
                        local.packs.ensure(PACK);
                    }
                }
            });
        if let Err(error) = started {
            eprintln!("A failed model download is not tried again: {error}");
        }
    }

    /// Why the app's own model, when the settings ask for it, can't be asked yet.
    pub fn pending(&self, settings: &Value) -> Option<String> {
        if !wanted(settings) {
            return None;
        }
        let status = self.local_state();
        let bytes = |name: &str| status[name].as_u64().unwrap_or_default();
        Some(match status["state"].as_str()? {
            "downloading" => format!(
                "{}% downloaded.",
                bytes("receivedBytes") * 100 / bytes("totalBytes").max(1)
            ),
            "starting" => "It is starting.".to_string(),
            "missing" => "Download it in Settings > AI.".to_string(),
            "error" => match self.local.as_ref()?.packs.failure(PACK) {
                Some(failure) if failure.may_pass() => {
                    "Its download stopped. I'll try again in a minute.".to_string()
                }
                Some(failure) => failure.pack_message(),
                None => "It didn't start. Check Settings > AI.".to_string(),
            },
            _ => return None,
        })
    }

    fn local_state(&self) -> Value {
        let Some(local) = &self.local else {
            return json!({ "state": "unsupported", "receivedBytes": 0, "totalBytes": 0 });
        };
        let mut pack = local.packs.status(true)[PACK].take();
        let mut server = lock(&local.server);
        // One that ended after it was ready shows as an error, with Retry (c-wire 073706 F2). Nothing changes here, so
        // that the next request still starts it again (`providers`).
        let ended = server
            .running
            .as_mut()
            .is_some_and(|running| !running.running());
        let state = match pack["state"].as_str() {
            Some("ready") if server.starting => "starting",
            Some("ready") if server.failed || ended => "error",
            Some("extracting") => "downloading",
            Some(state) => state,
            None => "missing",
        };
        pack["state"] = state.into();
        if server.failed || ended {
            pack["message"] = "The model did not start.".into();
        }
        pack
    }

    /// `llm:status`.
    pub fn status(&self, settings: &Value) -> Value {
        json!({
            "chosen": setup::chosen(settings),
            "acts": guard::may_act(settings),
            "confirm": settings["guardian"]["autonomy"],
            "localOnly": settings["ai"]["localOnly"] == true,
            "limit": llm::monthly_limit(settings),
            "local": self.local_state(),
            "ollama": lock(&self.ollama).clone(),
            "ollamaModel": setup::ollama_model(settings),
        })
    }

    /// `llm:act`: whether the model may do what is asked, and when it asks first.
    pub fn act(&self, app: &AppHandle, input: &Value) -> Result<Value, String> {
        let patch = setup::act_patch(input).ok_or("Invalid input for llm:act")?;
        let settings = shell::change_settings(app, SETTINGS, &patch)?;
        Ok(self.status(&settings))
    }

    /// Looks for an Ollama on this PC, then `llm:status`.
    pub fn look(&self, settings: &Value) -> Value {
        let mut found = ollama_models(setup::OLLAMA);
        // The card says "Already on this PC": Ollama's cloud models are not.
        found.retain(|model| !llm::passed_on(model));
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
        if let Some(local) = &self.local {
            if choice == Choice::Local {
                lock(&local.server).failed = false;
                if let Err(error) = fs::remove_file(&self.cancelled)
                    && error.kind() != io::ErrorKind::NotFound
                {
                    eprintln!("The next start won't resume the download: {error}");
                }
                local.packs.ensure(PACK);
            } else {
                // Its download ends too; chosen again, it goes on from there.
                local.packs.cancel(PACK);
            }
        }
        // The settings apply on the main thread a moment later, and a retry changes none: the server follows the choice
        // here too (c-adv 065009 F3, F4).
        self.follow(app, &settings);
        Ok(self.status(&settings))
    }

    /// `llm:cancel`.
    pub fn cancel(&self, settings: &Value) -> Value {
        if let Some(local) = &self.local {
            local.packs.cancel(PACK);
            if let Err(error) = fs::write(&self.cancelled, "") {
                eprintln!("The next start resumes the download: {error}");
            }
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
            if let Some(loading) = server.loading.take() {
                loading.stop();
            }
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
        if server.starting || server.failed || server.closing || local.folder().is_none() {
            return;
        }
        server.starting = true;
        drop(server);
        let (theirs, handle) = (Arc::clone(local), app.clone());
        let started = std::thread::Builder::new()
            .name("model-server".into())
            .spawn(move || {
                let (local, app) = (theirs, handle);
                let started = load(&app, &local);
                let settings = app.state::<Shell>().settings();
                let mut server = lock(&local.server);
                server.starting = false;
                let mut warm = None;
                let mut load = None;
                match started {
                    Ok(Some(running)) if wanted(&settings) && !server.closing => {
                        let may_act = guard::may_act(&settings);
                        warm = Some(smart::warm_up(&local.provider(&running), may_act));
                        server.running = Some(running);
                        server.loads += 1;
                        load = Some(server.loads);
                    }
                    Ok(_) => {}
                    Err(why) => {
                        eprintln!("The model server: {why}");
                        server.failed = true;
                    }
                }
                drop(server);
                shell::on_main(&app, |app| {
                    // It may have been chosen again while the last one ended.
                    app.state::<Models>()
                        .follow(app, &app.state::<Shell>().settings());
                    tell(app);
                });
                // Read ahead, so that the first request is as quick as the next.
                if let Some(post) = warm {
                    let platform = app.state::<SystemPlatform>();
                    let _ = platform.post_lines(&post, &mut |_| true);
                }
                if let Some(load) = load {
                    watch(&app, &local, load);
                }
            });
        if let Err(error) = started {
            eprintln!("The model server cannot be started: {error}");
            // Not "Starting…" forever: it failed, and Retry starts it (c-cor 072214 F5).
            let mut server = lock(&local.server);
            server.starting = false;
            server.failed = true;
            drop(server);
            tell(app);
        }
    }

    /// The models that the smart path asks, best first (`llm::providers`): the app's own where its server is ready.
    pub fn providers(&self, app: &AppHandle, settings: &Value) -> Vec<Provider> {
        let own = self.own(app, settings);
        llm::providers(settings, |name, address| self.keys.get(name, address), own)
    }

    /// The models that "Translate here" may ask (`llm::word_providers`): also one that cannot call tools.
    pub fn word_providers(&self, app: &AppHandle, settings: &Value) -> Vec<Provider> {
        let own = self.own(app, settings);
        llm::word_providers(settings, |name, address| self.keys.get(name, address), own)
    }

    /// The app's own model where its server is ready. One that ended on its own (short of memory, or ended by another
    /// program) is started again.
    fn own(&self, app: &AppHandle, settings: &Value) -> Option<Provider> {
        let mut ended = false;
        let own = self.local.as_ref().and_then(|local| {
            let mut server = lock(&local.server);
            let running = server.running.as_mut()?;
            if !running.running() {
                server.running = None;
                server.no_graphics |= server.on_graphics;
                ended = true;
                return None;
            }
            Some(local.provider(running))
        });
        if ended {
            self.follow(app, settings);
        }
        own
    }

    /// The models that "Ask about this" may show a picture to (`llm::vision_providers`).
    pub fn vision_providers(&self, settings: &Value) -> Vec<Provider> {
        llm::vision_providers(settings, |name, address| self.keys.get(name, address))
    }

    /// The server ends with the app, also one that still loads.
    pub fn stop(&self) {
        if let Some(local) = &self.local {
            let mut server = lock(&local.server);
            server.closing = true;
            server.running = None;
            if let Some(loading) = server.loading.take() {
                loading.stop();
            }
        }
    }
}
