// Ported from LiquidNotch (MIT), Copyright (c) 2026 Heska99.
//! The Controls page's sound: the output's volume and bands, the microphone, the output devices and each program's own
//! volume. Core Audio, on the thread that makes the mixer.

#[cfg(windows)]
pub use core_audio::Mixer;
#[cfg(not(windows))]
pub use none::Mixer;

#[cfg(windows)]
mod core_audio {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::time::{Duration, Instant};

    use beekeeper_core::actions::{ErrorKind, SystemError};
    use beekeeper_core::panel::sound::{
        AUDIBLE, Bands, app_name, device_name, own_process, rows, step,
    };
    use beekeeper_core::panel::{Action, AppSound, Controls, Device, Level, Mic, log};
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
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

    use crate::panel::open;
    use crate::process::check_change;
    use crate::windows_audio::{self, failed};
    use crate::windows_com::Com;

    /// How often the devices and the programs' sessions are listed again; levels and peaks are read on each call.
    const DEVICES_EVERY: Duration = Duration::from_millis(2500);
    const SESSIONS_EVERY: Duration = Duration::from_millis(650);
    /// The devices are listed sooner while there is no output, or no microphone.
    const NO_OUTPUT_EVERY: Duration = Duration::from_millis(500);
    const NO_MIC_EVERY: Duration = Duration::from_secs(2);
    /// Between two `fill`s: while something plays or has sounded lately, and else.
    const FAST: Duration = Duration::from_millis(33);
    const SLOW: Duration = Duration::from_millis(120);
    /// How long after the last sound the bands still move fast, and the peak that counts as one.
    const SOUNDING: Duration = Duration::from_millis(1600);
    const HEARD: f32 = 0.008;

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

    /// Beekeeper's own programs: this one and those it started, whose web views play its pages' sounds. Looked up once
    /// for each process that sounds.
    #[derive(Default)]
    struct Own(HashMap<u32, bool>);

    /// The sound's probe and controls, made, used and dropped on one thread. Nothing runs between calls.
    pub struct Mixer {
        devices: Option<IMMDeviceEnumerator>,
        output: Option<Output>,
        mic: Option<Capture>,
        outputs: Vec<Device>,
        apps: Vec<AppSound>,
        own: Own,
        bands: Bands,
        stepped: Instant,
        /// When something sounded last.
        sounded: Option<Instant>,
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
                own: Own::default(),
                bands: Bands::default(),
                stepped: Instant::now(),
                sounded: None,
                listed: None,
                sessions_listed: None,
            }
        }

        /// How long to wait until the next `fill`, as LiquidNotch: 30 a second while something plays or has sounded in
        /// the last 1.6 s, so that the bands move; else 8.
        pub fn pace(&self, playing: bool) -> Duration {
            if playing || self.sounded.is_some_and(|at| at.elapsed() < SOUNDING) {
                FAST
            } else {
                SLOW
            }
        }

        /// Puts the volume, bands, microphone, output devices and programs into `controls`; its other fields stay. The
        /// lists are read again only now and then, so it may be called as often as the bands move.
        pub fn fill(&mut self, controls: &mut Controls) {
            let now = Instant::now();
            let every = match (&self.output, &self.mic) {
                (None, _) => NO_OUTPUT_EVERY,
                (_, None) => NO_MIC_EVERY,
                _ => DEVICES_EVERY,
            };
            if self.listed.is_none_or(|at| now.duration_since(at) >= every) {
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
            let (mut peak, mut left, mut right) = (0.0, 0.0, 0.0);
            if let Some(output) = &self.output {
                match level(&output.volume) {
                    Ok(read) => {
                        volume = read;
                        (peak, left, right) = output.meter.as_ref().map_or((0.0, 0.0, 0.0), peaks);
                    }
                    // The device is gone: the next call finds the new one.
                    Err(_) => (self.output, self.listed) = (None, None),
                }
            }
            if !volume.muted && peak > HEARD {
                self.sounded = Some(now);
            }
            let dt = now.duration_since(self.stepped).as_secs_f32();
            self.stepped = now;
            controls.volume = volume;
            controls.bands = self.bands.update(left, right, volume.muted, dt);
            controls.peak = if volume.muted { 0.0 } else { peak };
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
                    .and_then(|volume| set_level(&volume, *to)),
                Action::VolumeStep(by) => {
                    self.output_volume().and_then(|volume| nudge(&volume, *by))
                }
                Action::ToggleMute => self.output_volume().and_then(|volume| toggle(&volume)),
                Action::Output(id) => self.set_output(id),
                Action::MicVolume(to) => {
                    self.mic_volume().and_then(|volume| set_level(&volume, *to))
                }
                Action::ToggleMic => self.mic_volume().and_then(|volume| toggle(&volume)),
                // Raising a program's volume unmutes it.
                Action::AppVolume(pid, to) => {
                    let to = to.clamp(0.0, 1.0);
                    self.set_app(*pid, Some(to), |_| (to > AUDIBLE).then_some(false))
                }
                Action::ToggleApp(pid) => self.set_app(*pid, None, |muted| Some(!muted)),
                _ => return None,
            })
        }

        /// Brings forward the window of the app that the last `fill` listed as `name` (a click on it in the mixer, which
        /// the panel sends as a program's name); None where it listed none of that name.
        pub fn show_app(&self, name: &str) -> Option<Result<(), SystemError>> {
            let pid = self.apps.iter().find(|app| app.name == name)?.pid;
            Some(open::program(pid, name))
        }

        /// Every program's sound, those that play first, for voice.
        pub fn app_sounds(&mut self) -> Result<Vec<AppSound>, SystemError> {
            let manager = self.sessions_manager()?;
            Ok(self.apps_on(&manager))
        }

        /// Sets a program's volume (0..=1); its mute stays as it is.
        pub fn set_app_volume(&mut self, pid: u32, level: f32) -> Result<(), SystemError> {
            self.set_app(pid, Some(level.clamp(0.0, 1.0)), |_| None)
        }

        pub fn set_app_muted(&mut self, pid: u32, muted: bool) -> Result<(), SystemError> {
            self.set_app(pid, None, move |_| Some(muted))
        }

        /// The devices that sound can play on, the one that it plays on marked current.
        pub fn audio_outputs(&mut self) -> Result<Vec<Device>, SystemError> {
            self.list_devices();
            if self.devices.is_none() {
                return Err(no_output());
            }
            Ok(self.outputs.clone())
        }

        /// The devices with the whole names that Windows gives them, which voice matches ("use the speakers").
        pub fn full_outputs(&mut self) -> Result<Vec<Device>, SystemError> {
            self.list_devices();
            let Some(devices) = &self.devices else {
                return Err(no_output());
            };
            let current = self.output.as_ref().map(|output| output.id.as_str());
            outputs(devices, current, full_name).map_err(failed)
        }

        /// The default microphone.
        pub fn mic(&mut self) -> Result<Mic, SystemError> {
            self.list_devices();
            self.mic
                .as_ref()
                .and_then(Capture::read)
                .ok_or_else(|| SystemError::new(ErrorKind::Unsupported, "There is no microphone."))
        }

        /// Makes the output with `id` the default one, for every role.
        pub fn set_output(&mut self, id: &str) -> Result<(), SystemError> {
            check_change()?;
            set_default(id).map_err(failed)?;
            // Read anew on the next call: the device, its level and its programs.
            (self.output, self.listed) = (None, None);
            Ok(())
        }

        pub fn set_mic_muted(&mut self, muted: bool) -> Result<(), SystemError> {
            let volume = self.mic_volume()?;
            set_muted(&volume, muted)
        }

        /// Sets the microphone's level; its mute stays as it is.
        pub fn set_mic_level(&mut self, level: f32) -> Result<(), SystemError> {
            let volume = self.mic_volume()?;
            write_level(&volume, level.clamp(0.0, 1.0), false)
        }

        /// Reads which devices are there, and takes the default ones.
        fn list_devices(&mut self) {
            if self.devices.is_none() {
                self.devices = windows_audio::devices()
                    .inspect_err(|error| log::why("sound", &error.to_string()))
                    .ok();
            }
            let Some(devices) = &self.devices else { return };
            let output = default_device(devices, false);
            if output.is_none() {
                log::why("sound", "Windows names no default output device");
            }
            if self.output.as_ref().map(|output| &output.id) != output.as_ref().map(|(_, id)| id) {
                self.output = output.and_then(|(device, id)| Output::new(&device, id));
                self.sessions_listed = None;
            }
            let mic = default_device(devices, true);
            if self.mic.as_ref().map(|mic| &mic.id) != mic.as_ref().map(|(_, id)| id) {
                self.mic = mic.and_then(|(device, id)| Capture::new(&device, id));
            }
            let current = self.output.as_ref().map(|output| output.id.as_str());
            self.outputs = outputs(devices, current, friendly_name).unwrap_or_default();
        }

        fn list_apps(&mut self) -> Vec<AppSound> {
            let Ok(manager) = self.current_sessions() else {
                return Vec::new();
            };
            self.apps_on(&manager)
        }

        /// One row for each program on the device, but Beekeeper's own.
        fn apps_on(&mut self, manager: &IAudioSessionManager2) -> Vec<AppSound> {
            let mut sessions = sessions(manager).unwrap_or_default();
            self.own.leave_out(&mut sessions);
            rows(sessions.iter().map(|session| AppSound {
                pid: session.pid,
                name: session.name(),
                sound: session.sound(),
                active: session.active,
            }))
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

        fn current_sessions(&self) -> Result<IAudioSessionManager2, SystemError> {
            self.output
                .as_ref()
                .and_then(|output| output.sessions.clone())
                .ok_or_else(no_output)
        }

        fn sessions_manager(&mut self) -> Result<IAudioSessionManager2, SystemError> {
            if self.output.is_none() {
                self.list_devices();
            }
            self.current_sessions()
        }

        fn mic_volume(&mut self) -> Result<IAudioEndpointVolume, SystemError> {
            if self.mic.is_none() {
                self.list_devices();
            }
            self.mic
                .as_ref()
                .map(|mic| mic.volume.clone())
                .ok_or_else(|| SystemError::new(ErrorKind::Unsupported, "No microphone"))
        }

        /// Sets each of a program's sessions to `level`, where given, and to the mute that `mute` answers for the one
        /// shown.
        fn set_app(
            &mut self,
            pid: u32,
            level: Option<f32>,
            mute: impl FnOnce(bool) -> Option<bool>,
        ) -> Result<(), SystemError> {
            let manager = self.sessions_manager()?;
            let mut found = sessions(&manager).map_err(failed)?;
            found.retain(|session| session.pid == pid);
            // What is shown is the state of a session that plays, if any (`sound::rows`).
            let shown = found
                .iter()
                .find(|session| session.active)
                .or_else(|| found.first())
                .ok_or_else(plays_nothing)?
                .sound()
                .muted;
            let mute = mute(shown);
            // As LiquidNotch, a session that refuses does not keep the others from changing.
            let mut done = Err(plays_nothing());
            for session in &found {
                check_change()?;
                done = done.or(session.apply(mute, level).map_err(failed));
            }
            self.sessions_listed = None;
            done
        }
    }

    impl Own {
        /// Leaves out the sessions of this program and of its helpers.
        fn leave_out(&mut self, sessions: &mut Vec<Session>) {
            if sessions
                .iter()
                .any(|session| !self.0.contains_key(&session.pid))
            {
                let mut system = System::new();
                system.refresh_processes_specifics(
                    ProcessesToUpdate::All,
                    true,
                    ProcessRefreshKind::nothing(),
                );
                let look = |pid| {
                    system.process(Pid::from_u32(pid)).map(|process| {
                        let name = process.name().to_string_lossy().into_owned();
                        (
                            process.parent().map(Pid::as_u32),
                            process.start_time(),
                            name,
                        )
                    })
                };
                let me = std::process::id();
                self.0 = sessions
                    .iter()
                    .map(|session| (session.pid, own_process(session.pid, me, look)))
                    .collect();
            }
            sessions.retain(|session| self.0.get(&session.pid) != Some(&true));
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

        /// The mute and then the level, each where given; both are tried.
        fn apply(&self, muted: Option<bool>, level: Option<f32>) -> windows::core::Result<()> {
            // SAFETY: a live session, and no event context.
            unsafe {
                let muting =
                    muted.map_or(Ok(()), |muted| self.volume.SetMute(muted, std::ptr::null()));
                let setting = level.map_or(Ok(()), |level| {
                    self.volume.SetMasterVolume(level, std::ptr::null())
                });
                muting.and(setting)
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
        device_name(&full_name(device))
    }

    fn full_name(device: &IMMDevice) -> String {
        // SAFETY: a live device; the value is cleared as it drops.
        let name = unsafe {
            device
                .OpenPropertyStore(STGM_READ)
                .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName))
        };
        name.map(|name| name.to_string()).unwrap_or_default()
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
        name: fn(&IMMDevice) -> String,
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
                        name: name(&device),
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

    /// The output's peak now, and its left and right channels'.
    fn peaks(meter: &IAudioMeterInformation) -> (f32, f32, f32) {
        // SAFETY: a live meter, and a buffer of the length that is passed.
        unsafe {
            let peak = meter.GetPeakValue().unwrap_or(0.0).clamp(0.0, 1.0);
            if peak < 0.002 {
                return (0.0, 0.0, 0.0);
            }
            let mut channels = [0.0_f32; 16];
            match meter.GetMeteringChannelCount() {
                Ok(count @ 2..=16)
                    if meter
                        .GetChannelsPeakValues(&mut channels[..count as usize])
                        .is_ok() =>
                {
                    let [left, right] = [channels[0], channels[1]].map(|at| at.clamp(0.0, 1.0));
                    (peak, left, right)
                }
                _ => (peak, peak, peak),
            }
        }
    }

    /// The sessions of programs on the device, not the sounds of Windows.
    fn sessions(manager: &IAudioSessionManager2) -> windows::core::Result<Vec<Session>> {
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
                    if pid == 0 {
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

    /// Sets a device's volume (0..=1), and unmutes it where that can be heard.
    fn set_level(volume: &IAudioEndpointVolume, to: f32) -> Result<(), SystemError> {
        let to = to.clamp(0.0, 1.0);
        write_level(volume, to, to > AUDIBLE)
    }

    /// A step of the wheel from the device's volume as it is: only a raise unmutes.
    fn nudge(volume: &IAudioEndpointVolume, by: f32) -> Result<(), SystemError> {
        let (to, unmute) = step(level(volume).map_err(failed)?.level, by);
        write_level(volume, to, unmute)
    }

    fn write_level(
        volume: &IAudioEndpointVolume,
        to: f32,
        unmute: bool,
    ) -> Result<(), SystemError> {
        if unmute {
            check_change()?;
            // SAFETY: a live endpoint, and no event context. The level is set even where this is refused.
            let _ = unsafe { volume.SetMute(false, std::ptr::null()) };
        }
        check_change()?;
        // SAFETY: as above.
        unsafe { volume.SetMasterVolumeLevelScalar(to, std::ptr::null()) }.map_err(failed)
    }

    fn set_muted(volume: &IAudioEndpointVolume, muted: bool) -> Result<(), SystemError> {
        check_change()?;
        // SAFETY: a live endpoint, and no event context.
        unsafe { volume.SetMute(muted, std::ptr::null()) }.map_err(failed)
    }

    fn toggle(volume: &IAudioEndpointVolume) -> Result<(), SystemError> {
        let muted = level(volume).map_err(failed)?.muted;
        set_muted(volume, !muted)
    }

    fn no_output() -> SystemError {
        SystemError::new(
            ErrorKind::Unsupported,
            "No audio output device is available.",
        )
    }

    fn plays_nothing() -> SystemError {
        SystemError::new(ErrorKind::NotFound, "That program plays nothing now.")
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

    /// Makes the device with `id` the default output of every role, as Windows' sound settings do; done where it became
    /// the console's or the multimedia default.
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
        let set = |role| {
            // SAFETY: a live object, an id that ends with a zero, and a role.
            unsafe { (table.set_default_endpoint)(policy.as_raw(), PCWSTR(id.as_ptr()), role) }.ok()
        };
        let (console, multimedia) = (set(eConsole), set(eMultimedia));
        let _ = set(eCommunications);
        console.or(multimedia)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        #[allow(clippy::explicit_write)]
        fn the_sound_is_followed_at_liquidnotchs_pace() {
            let mixer = Mixer::new();
            assert_eq!(mixer.pace(true), Duration::from_millis(33));
            assert_eq!(mixer.pace(false), Duration::from_millis(120));
            assert_eq!(DEVICES_EVERY, Duration::from_millis(2500));
            assert_eq!(SESSIONS_EVERY, Duration::from_millis(650));
            // Past the test harness, for the Windows CI's report of the checklist rows.
            use std::io::Write as _;
            let _ = writeln!(
                std::io::stdout(),
                "\nnotch seen T58: devices looked at every 2.5 s, programs every 650 ms, levels every 33 or 120 ms"
            );
        }
    }
}

#[cfg(not(windows))]
mod none {
    use std::time::Duration;

    use beekeeper_core::actions::SystemError;
    use beekeeper_core::panel::{Action, AppSound, Controls, Device, Mic};

    /// The sound's controls need Windows for now: nothing is read.
    #[derive(Debug, Default)]
    pub struct Mixer;

    impl Mixer {
        pub fn new() -> Self {
            Self
        }

        pub fn pace(&self, _playing: bool) -> Duration {
            Duration::from_millis(120)
        }

        pub fn fill(&mut self, _: &mut Controls) {}

        /// An error for a sound action; None for any other.
        pub fn act(&mut self, action: &Action) -> Option<Result<(), SystemError>> {
            matches!(
                action,
                Action::Volume(_)
                    | Action::VolumeStep(_)
                    | Action::ToggleMute
                    | Action::Output(_)
                    | Action::MicVolume(_)
                    | Action::ToggleMic
                    | Action::AppVolume(..)
                    | Action::ToggleApp(_)
            )
            .then(|| Err(unsupported()))
        }

        pub fn show_app(&self, _name: &str) -> Option<Result<(), SystemError>> {
            None
        }

        pub fn app_sounds(&mut self) -> Result<Vec<AppSound>, SystemError> {
            Err(unsupported())
        }

        pub fn set_app_volume(&mut self, _pid: u32, _level: f32) -> Result<(), SystemError> {
            Err(unsupported())
        }

        pub fn set_app_muted(&mut self, _pid: u32, _muted: bool) -> Result<(), SystemError> {
            Err(unsupported())
        }

        pub fn audio_outputs(&mut self) -> Result<Vec<Device>, SystemError> {
            Err(unsupported())
        }

        pub fn full_outputs(&mut self) -> Result<Vec<Device>, SystemError> {
            Err(unsupported())
        }

        pub fn mic(&mut self) -> Result<Mic, SystemError> {
            Err(unsupported())
        }

        pub fn set_output(&mut self, _id: &str) -> Result<(), SystemError> {
            Err(unsupported())
        }

        pub fn set_mic_muted(&mut self, _muted: bool) -> Result<(), SystemError> {
            Err(unsupported())
        }

        pub fn set_mic_level(&mut self, _level: f32) -> Result<(), SystemError> {
            Err(unsupported())
        }
    }

    fn unsupported() -> SystemError {
        crate::unsupported("The mixer needs Windows for now.")
    }
}
