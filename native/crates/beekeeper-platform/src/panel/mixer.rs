// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The Controls page's sound: the output's volume and bands, the microphone, the output devices and each program's own
//! volume. Core Audio, on the thread that makes the mixer.

#[cfg(windows)]
pub use core_audio::Mixer;
#[cfg(not(windows))]
pub use none::Mixer;

#[cfg(windows)]
mod core_audio {
    use std::ffi::c_void;
    use std::time::{Duration, Instant};

    use beekeeper_core::actions::{ErrorKind, SystemError};
    use beekeeper_core::panel::sound::{APPS_SHOWN, Bands, app_name, device_name, rows};
    use beekeeper_core::panel::{Action, AppSound, Controls, Device, Level, Mic};
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Foundation::S_OK;
    use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
    use windows::Win32::Media::Audio::{
        AudioSessionStateActive, AudioSessionStateExpired, DEVICE_STATE_ACTIVE, ERole,
        IAudioSessionControl, IAudioSessionControl2, IAudioSessionManager2, IMMDevice,
        IMMDeviceEnumerator, ISimpleAudioVolume, eCapture, eCommunications, eConsole, eMultimedia,
        eRender,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoTaskMemFree, STGM_READ,
    };
    use windows::core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, PWSTR};

    use crate::process::check_change;
    use crate::sound::{self, Change};
    use crate::windows_audio::{self, Endpoint, failed};
    use crate::windows_com::Com;

    /// How often the devices and the programs' sessions are listed again; levels and peaks are read on each call.
    const DEVICES_EVERY: Duration = Duration::from_millis(2500);
    const SESSIONS_EVERY: Duration = Duration::from_millis(650);

    /// The default output device.
    struct Output {
        id: String,
        volume: IAudioEndpointVolume,
        meter: Option<IAudioMeterInformation>,
        sessions: Option<IAudioSessionManager2>,
    }

    /// The default microphone.
    struct Capture {
        id: String,
        name: String,
        volume: IAudioEndpointVolume,
        meter: Option<IAudioMeterInformation>,
    }

    /// One program's sound on the default output; a program may have several.
    struct Session {
        pid: u32,
        active: bool,
        control: IAudioSessionControl,
        volume: ISimpleAudioVolume,
    }

    /// The sound's probe and controls, made, used and dropped on one thread. Nothing runs between calls.
    pub struct Mixer {
        devices: Option<IMMDeviceEnumerator>,
        output: Option<Output>,
        mic: Option<Capture>,
        outputs: Vec<Device>,
        apps: Vec<AppSound>,
        bands: Bands,
        stepped: Instant,
        listed: Option<Instant>,
        sessions_listed: Option<Instant>,
        // Last: the interfaces above are released before COM is.
        _com: Com,
    }

    impl Default for Mixer {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Mixer {
        pub fn new() -> Self {
            Self {
                _com: Com::new(COINIT_MULTITHREADED),
                devices: None,
                output: None,
                mic: None,
                outputs: Vec::new(),
                apps: Vec::new(),
                bands: Bands::default(),
                stepped: Instant::now(),
                listed: None,
                sessions_listed: None,
            }
        }

        /// Puts the volume, bands, microphone, output devices and programs into `controls`; its other fields stay. The
        /// lists are read again only now and then, so it may be called as often as the bands move.
        pub fn fill(&mut self, controls: &mut Controls) {
            let now = Instant::now();
            if self
                .listed
                .is_none_or(|at| now.duration_since(at) >= DEVICES_EVERY)
            {
                self.list_devices();
                self.listed = Some(now);
            }
            if self
                .sessions_listed
                .is_none_or(|at| now.duration_since(at) >= SESSIONS_EVERY)
            {
                self.apps = self.list_apps();
                self.sessions_listed = Some(now);
            }
            let mut volume = Level::default();
            let (mut left, mut right) = (0.0, 0.0);
            if let Some(output) = &self.output {
                match level(&output.volume) {
                    Ok(read) => {
                        volume = read;
                        (left, right) = output.meter.as_ref().map_or((0.0, 0.0), peaks);
                    }
                    // The device is gone: the next call finds the new one.
                    Err(_) => (self.output, self.listed) = (None, None),
                }
            }
            let dt = now.duration_since(self.stepped).as_secs_f32();
            self.stepped = now;
            controls.volume = volume;
            controls.bands = self.bands.update(left, right, volume.muted, dt);
            controls.mic = self.mic.as_ref().and_then(Capture::read);
            if controls.mic.is_none() {
                self.mic = None;
            }
            controls.outputs = self.outputs.clone();
            controls.apps = self.apps.clone();
        }

        /// Does a sound action; None for any other.
        pub fn act(&mut self, action: &Action) -> Option<Result<(), SystemError>> {
            Some(match action {
                Action::Volume(to) => self
                    .output_volume()
                    .and_then(|volume| set(&volume, Change::Set(percent(*to)))),
                Action::ToggleMute => self.output_volume().and_then(|volume| toggle(&volume)),
                Action::Output(id) => self.select(id),
                Action::MicVolume(to) => self
                    .mic_volume()
                    .and_then(|volume| set(&volume, Change::Set(percent(*to)))),
                Action::ToggleMic => self.mic_volume().and_then(|volume| toggle(&volume)),
                Action::AppVolume(pid, to) => self.set_app(*pid, Some(*to)),
                Action::ToggleApp(pid) => self.set_app(*pid, None),
                _ => return None,
            })
        }

        /// Reads which devices are there, and takes the default ones.
        fn list_devices(&mut self) {
            if self.devices.is_none() {
                self.devices = windows_audio::devices().ok();
            }
            let Some(devices) = &self.devices else { return };
            let output = default_device(devices, false);
            if self.output.as_ref().map(|output| &output.id) != output.as_ref().map(|(_, id)| id) {
                self.output = output.and_then(|(device, id)| Output::new(&device, id));
                self.sessions_listed = None;
            }
            let mic = default_device(devices, true);
            if self.mic.as_ref().map(|mic| &mic.id) != mic.as_ref().map(|(_, id)| id) {
                self.mic = mic.and_then(|(device, id)| Capture::new(&device, id));
            }
            let current = self.output.as_ref().map(|output| output.id.as_str());
            self.outputs = outputs(devices, current).unwrap_or_default();
        }

        fn list_apps(&self) -> Vec<AppSound> {
            let Some(manager) = self
                .output
                .as_ref()
                .and_then(|output| output.sessions.as_ref())
            else {
                return Vec::new();
            };
            let sessions = sessions(manager).unwrap_or_default();
            let mut apps = rows(sessions.iter().map(|session| AppSound {
                pid: session.pid,
                name: session.name(),
                sound: session.sound(),
                active: session.active,
            }));
            apps.truncate(APPS_SHOWN);
            apps
        }

        fn output_volume(&mut self) -> Result<IAudioEndpointVolume, SystemError> {
            if self.output.is_none() {
                self.list_devices();
            }
            self.output
                .as_ref()
                .map(|output| output.volume.clone())
                .ok_or_else(no_output)
        }

        fn mic_volume(&mut self) -> Result<IAudioEndpointVolume, SystemError> {
            if self.mic.is_none() {
                self.list_devices();
            }
            self.mic
                .as_ref()
                .map(|mic| mic.volume.clone())
                .ok_or_else(|| {
                    SystemError::new(ErrorKind::Unsupported, "No microphone is available.")
                })
        }

        /// Makes the output with `id` the default one.
        fn select(&mut self, id: &str) -> Result<(), SystemError> {
            check_change()?;
            set_default(id).map_err(failed)?;
            // Read anew on the next call: the device, its level and its programs.
            (self.output, self.listed) = (None, None);
            Ok(())
        }

        /// Sets the volume of one program's sessions to `to`, or toggles their mute.
        fn set_app(&mut self, pid: u32, to: Option<f32>) -> Result<(), SystemError> {
            if self.output.is_none() {
                self.list_devices();
            }
            let manager = self
                .output
                .as_ref()
                .and_then(|output| output.sessions.clone())
                .ok_or_else(no_output)?;
            let mut found = sessions(&manager).map_err(failed)?;
            found.retain(|session| session.pid == pid);
            // What is shown is the state of a session that plays, if any (`sound::rows`).
            let muted = found
                .iter()
                .find(|session| session.active)
                .or_else(|| found.first())
                .ok_or_else(|| {
                    SystemError::new(ErrorKind::NotFound, "That program plays nothing now.")
                })?
                .sound()
                .muted;
            for session in &found {
                check_change()?;
                // SAFETY: a live session, and no event context.
                unsafe {
                    match to.map(|to| to.clamp(0.0, 1.0)) {
                        Some(to) => {
                            if to > 0.005 {
                                session
                                    .volume
                                    .SetMute(false, std::ptr::null())
                                    .map_err(failed)?;
                            }
                            session
                                .volume
                                .SetMasterVolume(to, std::ptr::null())
                                .map_err(failed)?;
                        }
                        None => session
                            .volume
                            .SetMute(!muted, std::ptr::null())
                            .map_err(failed)?,
                    }
                }
            }
            self.sessions_listed = None;
            Ok(())
        }
    }

    impl Output {
        fn new(device: &IMMDevice, id: String) -> Option<Self> {
            // SAFETY: a live device, and no activation parameters.
            unsafe {
                Some(Self {
                    id,
                    volume: device.Activate(CLSCTX_ALL, None).ok()?,
                    meter: device.Activate(CLSCTX_ALL, None).ok(),
                    sessions: device.Activate(CLSCTX_ALL, None).ok(),
                })
            }
        }
    }

    impl Capture {
        fn new(device: &IMMDevice, id: String) -> Option<Self> {
            // SAFETY: a live device, and no activation parameters.
            unsafe {
                Some(Self {
                    id,
                    name: friendly_name(device),
                    volume: device.Activate(CLSCTX_ALL, None).ok()?,
                    meter: device.Activate(CLSCTX_ALL, None).ok(),
                })
            }
        }

        fn read(&self) -> Option<Mic> {
            let sound = level(&self.volume).ok()?;
            let peak = match &self.meter {
                // SAFETY: a live meter.
                Some(meter) if !sound.muted => unsafe { meter.GetPeakValue() }
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0),
                _ => 0.0,
            };
            Some(Mic {
                name: self.name.clone(),
                sound,
                peak,
            })
        }
    }

    impl Session {
        fn sound(&self) -> Level {
            // SAFETY: a live session.
            unsafe {
                Level {
                    level: self.volume.GetMasterVolume().unwrap_or(1.0).clamp(0.0, 1.0),
                    muted: self.volume.GetMute().is_ok_and(|muted| muted.as_bool()),
                }
            }
        }

        /// The program's name, else what the session calls itself.
        fn name(&self) -> String {
            crate::windows::process_name(self.pid)
                .map(|program| app_name(&program))
                .or_else(|| {
                    // SAFETY: a live session.
                    let name = unsafe { self.control.GetDisplayName() }.ok()?;
                    // A "@file,-id" name is a string resource of the system.
                    taken(name).filter(|name| !name.trim().is_empty() && !name.starts_with('@'))
                })
                .unwrap_or_else(|| format!("App {}", self.pid))
        }
    }

    /// A string that Windows allocated, which is freed here.
    fn taken(text: PWSTR) -> Option<String> {
        if text.is_null() {
            return None;
        }
        // SAFETY: a string that ends with a zero, read and then freed once.
        unsafe {
            let read = text.to_string().ok();
            CoTaskMemFree(Some(text.0.cast()));
            read
        }
    }

    fn device_id(device: &IMMDevice) -> Option<String> {
        // SAFETY: a live device.
        taken(unsafe { device.GetId() }.ok()?)
    }

    fn friendly_name(device: &IMMDevice) -> String {
        // SAFETY: a live device; the value is cleared as it drops.
        let name = unsafe {
            device
                .OpenPropertyStore(STGM_READ)
                .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
        };
        device_name(&name.map(|name| name.to_string()).unwrap_or_default())
    }

    /// The default microphone, or else the default output, and its id.
    fn default_device(
        devices: &IMMDeviceEnumerator,
        microphone: bool,
    ) -> Option<(IMMDevice, String)> {
        // The output that Beekeeper's volume commands change, and the microphone that it hears.
        let (flow, role) = if microphone {
            (eCapture, eConsole)
        } else {
            (eRender, eMultimedia)
        };
        // SAFETY: a live enumerator.
        let device = unsafe { devices.GetDefaultAudioEndpoint(flow, role) }.ok()?;
        let id = device_id(&device)?;
        Some((device, id))
    }

    fn outputs(
        devices: &IMMDeviceEnumerator,
        current: Option<&str>,
    ) -> windows::core::Result<Vec<Device>> {
        // SAFETY: a live enumerator and its collection; each index is below the count.
        unsafe {
            let list = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            Ok((0..list.GetCount()?)
                .filter_map(|index| {
                    let device = list.Item(index).ok()?;
                    let id = device_id(&device)?;
                    Some(Device {
                        current: current == Some(id.as_str()),
                        name: friendly_name(&device),
                        id,
                    })
                })
                .collect())
        }
    }

    fn level(volume: &IAudioEndpointVolume) -> windows::core::Result<Level> {
        // SAFETY: a live endpoint.
        unsafe {
            Ok(Level {
                level: volume.GetMasterVolumeLevelScalar()?.clamp(0.0, 1.0),
                muted: volume.GetMute()?.as_bool(),
            })
        }
    }

    /// The left and right channels' peaks now.
    fn peaks(meter: &IAudioMeterInformation) -> (f32, f32) {
        // SAFETY: a live meter, and a buffer of the length that is passed.
        unsafe {
            let peak = meter.GetPeakValue().unwrap_or(0.0).clamp(0.0, 1.0);
            if peak < 0.002 {
                return (0.0, 0.0);
            }
            let mut channels = [0.0_f32; 16];
            match meter.GetMeteringChannelCount() {
                Ok(count @ 2..=16)
                    if meter
                        .GetChannelsPeakValues(&mut channels[..count as usize])
                        .is_ok() =>
                {
                    (channels[0].clamp(0.0, 1.0), channels[1].clamp(0.0, 1.0))
                }
                _ => (peak, peak),
            }
        }
    }

    /// The sessions of programs on the device: not the sounds of Windows, nor Beekeeper's own.
    fn sessions(manager: &IAudioSessionManager2) -> windows::core::Result<Vec<Session>> {
        let own = std::process::id();
        // SAFETY: a live manager and its enumerator; each index is below the count.
        unsafe {
            let list = manager.GetSessionEnumerator()?;
            Ok((0..list.GetCount()?)
                .filter_map(|index| {
                    let control = list.GetSession(index).ok()?;
                    let state = control.GetState().ok()?;
                    let owner: IAudioSessionControl2 = control.cast().ok()?;
                    // S_OK: the session of Windows' own sounds.
                    if state == AudioSessionStateExpired || owner.IsSystemSoundsSession() == S_OK {
                        return None;
                    }
                    let pid = owner.GetProcessId().ok()?;
                    if pid == 0 || pid == own {
                        return None;
                    }
                    Some(Session {
                        pid,
                        active: state == AudioSessionStateActive,
                        volume: control.cast().ok()?,
                        control,
                    })
                })
                .collect())
        }
    }

    fn set(volume: &IAudioEndpointVolume, change: Change) -> Result<(), SystemError> {
        sound::change(&Endpoint(volume.clone()), change).map(drop)
    }

    fn toggle(volume: &IAudioEndpointVolume) -> Result<(), SystemError> {
        let muted = level(volume).map_err(failed)?.muted;
        set(volume, Change::Mute(!muted))
    }

    fn percent(level: f32) -> u8 {
        (level.clamp(0.0, 1.0) * 100.0).round() as u8
    }

    fn no_output() -> SystemError {
        SystemError::new(
            ErrorKind::Unsupported,
            "No audio output device is available.",
        )
    }

    const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const IID_POLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

    /// `IPolicyConfig`, which Windows does not document; its layout has held since Windows 7.
    // Read through the pointer that `QueryInterface` gives, and never built here.
    #[allow(dead_code)]
    #[repr(C)]
    struct PolicyConfigVtbl {
        _unknown: IUnknown_Vtbl,
        /// `GetMixFormat` to `SetPropertyValue`, which are not called.
        _unused: [usize; 10],
        set_default_endpoint: unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT,
    }

    /// Makes the device with `id` the default output of every role, as Windows' sound settings do.
    fn set_default(id: &str) -> windows::core::Result<()> {
        let id: Vec<u16> = id.encode_utf16().chain([0]).collect();
        // SAFETY: no outer object; COM is initialized on this thread.
        let class: IUnknown = unsafe { CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL) }?;
        let mut policy = std::ptr::null_mut();
        // SAFETY: the interface id and the out pointer live through the call.
        unsafe { class.query(&IID_POLICY_CONFIG, &mut policy) }.ok()?;
        // SAFETY: `query` succeeded, so this is a reference of its own, released as it drops.
        let policy = unsafe { IUnknown::from_raw(policy) };
        // SAFETY: an `IPolicyConfig` pointer leads to its table.
        let table = unsafe { &**policy.as_raw().cast::<*const PolicyConfigVtbl>() };
        let mut result = Ok(());
        for role in [eConsole, eMultimedia, eCommunications] {
            // SAFETY: a live object, an id that ends with a zero, and a role.
            let done =
                unsafe { (table.set_default_endpoint)(policy.as_raw(), PCWSTR(id.as_ptr()), role) };
            result = result.and(done.ok());
        }
        result
    }
}

#[cfg(not(windows))]
mod none {
    use beekeeper_core::actions::SystemError;
    use beekeeper_core::panel::{Action, Controls};

    /// The sound's controls need Windows for now: nothing is read.
    #[derive(Debug, Default)]
    pub struct Mixer;

    impl Mixer {
        pub fn new() -> Self {
            Self
        }

        pub fn fill(&mut self, _: &mut Controls) {}

        /// An error for a sound action; None for any other.
        pub fn act(&mut self, action: &Action) -> Option<Result<(), SystemError>> {
            matches!(
                action,
                Action::Volume(_)
                    | Action::ToggleMute
                    | Action::Output(_)
                    | Action::MicVolume(_)
                    | Action::ToggleMic
                    | Action::AppVolume(..)
                    | Action::ToggleApp(_)
            )
            .then(|| Err(crate::unsupported("The mixer needs Windows for now.")))
        }
    }
}
