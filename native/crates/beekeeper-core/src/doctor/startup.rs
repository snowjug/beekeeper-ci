//! What starts when the user signs in (`shared/hive/doctor/startup.ts`, `main/hive/doctor/startup.ts` and the reading
//! rules of `resources/scripts/_doctor.ps1`): the Run keys and startup folders of Windows, the autostart entries of Linux
//! and the launch agents of macOS.

use std::collections::BTreeMap;

use super::{
    Check, Gap, Os, Rule, Severity, VALUE_CHARS, plain_name, program_name, without_ending,
};

/// The most entries of one place that are taken (`MAX_STARTUP_PER_SOURCE`).
pub const PER_PLACE: usize = 40;
const STARTUP_NOTE: usize = 12;
const STARTUP_WARN: usize = 20;
/// A longer command is no entry that anyone made by hand.
const COMMAND_CHARS: usize = 1024;

/// Programs that start other programs from their arguments: a command that starts one does not say which program it
/// starts (`$script:StartupWrappers`).
const WRAPPERS: &[&str] = &[
    "cmd",
    "powershell",
    "powershell_ise",
    "pwsh",
    "wscript",
    "cscript",
    "rundll32",
    "mshta",
    "regsvr32",
    "msiexec",
    "conhost",
    "schtasks",
    "explorer",
    "update",
    "wmic",
    "bitsadmin",
    "certutil",
    "forfiles",
    "pcalua",
    "cmstp",
    "installutil",
    "regasm",
    "regsvcs",
    "msbuild",
    "start",
    "chrome",
    "msedge",
    "firefox",
    "brave",
    "opera",
    "iexplore",
    "wsl",
    "bash",
];

/// The same for an entry of Linux or macOS.
const RUNNERS: &[&str] = &[
    "sh",
    "bash",
    "dash",
    "zsh",
    "env",
    "flatpak",
    "snap",
    "gtk-launch",
    "dbus-launch",
    "dbus-send",
    "gdbus",
    "systemctl",
    "nohup",
    "setsid",
    "nice",
    "python",
    "python3",
    "java",
    "mono",
    "wine",
    "open",
    "osascript",
    "xdg-open",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// What the entry is called (a value of a Run key, a file of a startup folder).
    pub name: String,
    /// The program that it starts, when that is certain.
    pub program: Option<String>,
    /// Whether it is on; none when that is not known.
    pub on: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Startup {
    pub entries: Vec<Entry>,
    /// Why a place was not read in full: the entries are then not all that start.
    pub gap: Option<Gap>,
}

impl Startup {
    pub fn missed(&mut self, gap: Gap) {
        self.gap.get_or_insert(gap);
    }

    /// Takes the entries of one place, as many as are taken of one.
    pub fn place(&mut self, entries: impl IntoIterator<Item = Entry>) {
        let mut entries = entries.into_iter();
        self.entries.extend(entries.by_ref().take(PER_PLACE));
        if entries.next().is_some() {
            self.missed(Gap::Partial);
        }
    }
}

/// The program that a command of a Run key starts, as its file's name without ".exe", or none when that is not certain:
/// certain is a path in quotes, or one with no blank in it, that ends in ".exe" (`Get-StartupProgram`).
pub fn run_program(command: &str) -> Option<String> {
    let text = command.trim();
    if text.chars().count() > COMMAND_CHARS {
        return None;
    }
    let path = match text.strip_prefix('"') {
        Some(rest) => &rest[..rest.find('"')?],
        None => text.split_whitespace().next()?,
    };
    let name = without_ending(path, ".exe");
    if name.len() == path.len() {
        return None;
    }
    let name = name.rsplit(['\\', '/']).next()?;
    if WRAPPERS
        .iter()
        .any(|wrapper| name.eq_ignore_ascii_case(wrapper))
    {
        return None;
    }
    // A name that cleaning would change ("Spotify.exe.exe") is another program than it looks like.
    program_name(name).filter(|plain| plain == name)
}

/// Whether an entry is on by the value that Task Manager keeps for it: its first byte is 2 or 6 for on, 3 or 7 for off
/// (`ConvertTo-ApprovalState`); none when that cannot be told.
pub fn approved(value: &[u8]) -> Option<bool> {
    match value.first() {
        Some(2 | 6) => Some(true),
        Some(3 | 7) => Some(false),
        _ => None,
    }
}

fn unix_program(path: &str) -> Option<String> {
    let name = path.rsplit('/').next()?;
    if RUNNERS.contains(&name) {
        return None;
    }
    program_name(name)
}

/// An entry of a `.desktop` file of an autostart folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Autostart {
    pub name: Option<String>,
    pub program: Option<String>,
    pub on: bool,
    /// "NoDisplay": a helper of the desktop more than a program that a person starts.
    pub hidden: bool,
    /// The program that must be there for it to start.
    pub try_exec: Option<String>,
}

/// The entry of an autostart file, or none when it is not one that the session of these `desktops` starts
/// ("XDG Autostart").
pub fn desktop_entry(text: &str, desktops: &[&str]) -> Option<Autostart> {
    let mut keys = BTreeMap::new();
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
            continue;
        }
        if inside
            && !line.starts_with('#')
            && let Some((key, value)) = line.split_once('=')
        {
            keys.entry(key.trim_end()).or_insert(value.trim_start());
        }
    }
    if keys.is_empty() || keys.get("Type").is_some_and(|kind| *kind != "Application") {
        return None;
    }
    let among = |list: &str| list.split(';').any(|item| desktops.contains(&item));
    let elsewhere = keys
        .get("OnlyShowIn")
        .is_some_and(|only| !desktops.is_empty() && !among(only));
    if elsewhere || keys.get("NotShowIn").is_some_and(|not| among(not)) {
        return None;
    }
    let is = |key: &str, word: &str| keys.get(key).is_some_and(|value| *value == word);
    let exec = keys
        .get("Exec")
        .and_then(|exec| match exec.strip_prefix('"') {
            Some(rest) => rest.split('"').next(),
            None => exec.split_whitespace().next(),
        });
    Some(Autostart {
        name: keys.get("Name").map(|name| (*name).to_string()),
        program: exec.and_then(unix_program),
        on: !is("Hidden", "true") && !is("X-GNOME-Autostart-enabled", "false"),
        hidden: is("NoDisplay", "true"),
        try_exec: keys.get("TryExec").map(|program| (*program).to_string()),
    })
}

/// A launch agent that starts at sign-in, or one that is switched off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent {
    pub program: Option<String>,
    pub on: bool,
}

/// The agent of an XML property list; none for one that launchd starts only when something asks for it.
pub fn launch_agent(plist: &str) -> Option<Agent> {
    let value = |key: &str| {
        let (_, after) = plist.split_once(&format!("<key>{key}</key>"))?;
        Some(after.trim_start())
    };
    let yes = |key: &str| value(key).is_some_and(|after| after.starts_with("<true"));
    let on = if yes("Disabled") {
        false
    } else if yes("RunAtLoad")
        || yes("KeepAlive")
        || value("KeepAlive").is_some_and(|after| after.starts_with("<dict"))
    {
        true
    } else {
        return None;
    };
    let first_argument = value("ProgramArguments")
        .and_then(|after| after.strip_prefix("<array>"))
        .map(str::trim_start);
    let program = value("Program")
        .or(first_argument)
        .and_then(|after| after.strip_prefix("<string>")?.split_once("</string>"))
        .and_then(|(path, _)| unix_program(path.trim()));
    Some(Agent { program, on })
}

/// A program whose start with the PC is a convenience (`KNOWN_STARTUP`).
struct Known {
    program: &'static str,
    label: &'static str,
    what: &'static str,
    costs: &'static str,
}

const KNOWN: &[Known] = &[
    Known {
        program: "spotify",
        label: "Spotify",
        what: "a music player",
        costs: "Spotify will not open by itself when you sign in: open it when you want music.",
    },
    Known {
        program: "steam",
        label: "Steam",
        what: "a game store and launcher",
        costs: "Steam will not start by itself, so its friends list and its downloads wait until you open it.",
    },
    Known {
        program: "epicgameslauncher",
        label: "Epic Games Launcher",
        what: "a game store and launcher",
        costs: "The launcher will not start by itself: open it when you want to play or update a game.",
    },
    Known {
        program: "skype",
        label: "Skype",
        what: "a calling and chat app",
        costs: "Skype will not be signed in when the PC starts, so calls and messages wait until you open it.",
    },
    Known {
        program: "zoom",
        label: "Zoom",
        what: "a video-call app",
        costs: "Zoom will not be ready when the PC starts: it opens when you join a meeting.",
    },
    Known {
        program: "utorrent",
        label: "uTorrent",
        what: "a file-sharing (torrent) app",
        costs: "Downloads and seeding wait until you open uTorrent yourself.",
    },
    Known {
        program: "telegram",
        label: "Telegram",
        what: "a chat app",
        costs: "Telegram will not be running when the PC starts, so its messages wait until you open it.",
    },
    Known {
        program: "viber",
        label: "Viber",
        what: "a calling and chat app",
        costs: "Viber will not be running when the PC starts, so its calls and messages wait until you open it.",
    },
];

/// What an entry is called: the program that it starts, else its own name when that is a plain one.
fn label(entry: &Entry) -> String {
    let own = without_ending(without_ending(&entry.name, ".lnk"), ".url");
    entry
        .program
        .clone()
        .or_else(|| plain_name(own).then(|| own.to_string()))
        .unwrap_or_else(|| "an entry that I cannot name".to_string())
}

/// The names that fit in one figure, and how many more there are.
fn fitted(names: &[String]) -> String {
    let all = names.join(", ");
    if all.chars().count() <= VALUE_CHARS {
        return all;
    }
    let mut kept = Vec::new();
    let mut used = 0;
    for name in names {
        used += name.chars().count() + 2;
        if used > VALUE_CHARS - 16 {
            break;
        }
        kept.push(name.as_str());
    }
    format!("{} and {} more", kept.join(", "), names.len() - kept.len())
}

/// What starts at sign-in, as figures and findings (`analyzeStartup`).
pub(super) fn rules(check: &mut Check, os: Os, startup: &Startup) {
    let with = if os == Os::Windows {
        "with Windows"
    } else {
        "when you sign in"
    };
    if let Some(gap) = startup.gap {
        check.missed(&format!("the programs that start {with}"), gap);
        if startup.entries.is_empty() {
            return;
        }
    }
    let count = |on: Option<bool>| {
        startup
            .entries
            .iter()
            .filter(|entry| entry.on == on)
            .count()
    };
    let (on, off, unknown) = (count(Some(true)), count(Some(false)), count(None));
    let blind = match os {
        Os::Windows => " (Store apps not counted)",
        Os::MacOs => " (login items not counted)",
        Os::Linux => "",
    };
    let total = startup.entries.len();
    let value = if total == 0 {
        format!("none found{blind}")
    } else {
        let entries = if total == 1 { "entry" } else { "entries" };
        let unsure = if unknown > 0 {
            format!(", {unknown} not known")
        } else {
            String::new()
        };
        format!("{total} {entries}: {on} on, {off} off{unsure}{blind}")
    };
    check.figure(&format!("Programs that start {with}"), value);

    let running: Vec<&Entry> = startup
        .entries
        .iter()
        .filter(|entry| entry.on == Some(true))
        .collect();
    if !running.is_empty() {
        let names: Vec<String> = running.iter().map(|entry| label(entry)).collect();
        check.figure(&format!("What starts {with} now"), fitted(&names));
    }
    let switch = match os {
        Os::Windows => "Task Manager > Startup apps, or Settings > Apps > Startup",
        Os::MacOs => "System Settings > General > Login Items",
        Os::Linux => "your startup applications settings",
    };
    if on >= STARTUP_NOTE {
        let many = if startup.gap.is_some() {
            format!("At least {on}")
        } else {
            on.to_string()
        };
        let severity = if on >= STARTUP_WARN {
            Severity::Warning
        } else {
            Severity::Info
        };
        check.find(
            Rule::StartupMany,
            severity,
            format!("Many programs start {with}"),
            format!(
                "{many} programs start when you sign in. Each one makes signing in take longer and keeps some memory. Turn off the ones you do not need in {switch}. Keep drivers and security software on."
            ),
        );
    }

    let mut optional: Vec<&Known> = Vec::new();
    for program in running.iter().filter_map(|entry| entry.program.as_deref()) {
        let known = KNOWN
            .iter()
            .find(|known| known.program.eq_ignore_ascii_case(program));
        if let Some(known) = known
            && optional.iter().all(|other| other.program != known.program)
        {
            optional.push(known);
        }
    }
    let Some(first) = optional.first() else {
        return;
    };
    let labels: Vec<String> = optional
        .iter()
        .map(|known| known.label.to_string())
        .collect();
    check.figure("Programs you can open yourself", fitted(&labels));
    let (title, these, them) = if optional.len() == 1 {
        (
            format!("{} starts {with} and does not need to", first.label),
            "this program",
            "it",
        )
    } else {
        (
            format!("Some of what starts {with} does not need to"),
            "these programs",
            "them",
        )
    };
    let lines: Vec<String> = optional
        .iter()
        .map(|known| format!("{} ({}): {}", known.label, known.what, known.costs))
        .collect();
    check.find(
        Rule::StartupOptional,
        Severity::Info,
        title,
        format!(
            "You can stop {these} from starting {with}, and open {them} when you want {them}: {} Turn {them} off in {switch}. Nothing is deleted.",
            lines.join(" ")
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_of_a_command_is_told_only_when_it_is_certain() {
        let quoted = r#""C:\Program Files\Spotify\Spotify.exe" --autostart"#;
        assert_eq!(run_program(quoted).as_deref(), Some("Spotify"));
        let plain = r"C:\Tools\steam.exe -silent";
        assert_eq!(run_program(plain).as_deref(), Some("steam"));
        for command in [
            r"C:\Program Files\x\y.exe",
            r"C:\Discord\Update.exe --processStart Discord.exe",
            r#""C:\a\setup.bat""#,
            r#""unclosed.exe"#,
            "Spotify.exe.exe",
        ] {
            assert_eq!(run_program(command), None, "{command}");
        }
        assert_eq!(approved(&[2, 0, 0]), Some(true));
        assert_eq!(approved(&[3]), Some(false));
        assert_eq!(approved(&[]), None);
    }

    #[test]
    fn an_autostart_entry_is_read_as_the_desktop_reads_it() {
        let text = "[Desktop Entry]\nType=Application\nName=Spotify\nExec=/usr/bin/spotify %U\n";
        let entry = desktop_entry(text, &["ubuntu", "GNOME"]);
        assert_eq!(
            entry.map(|entry| (entry.program, entry.on, entry.hidden)),
            Some((Some("spotify".to_string()), true, false))
        );
        let off = desktop_entry("[Desktop Entry]\nHidden=true\n", &[]);
        assert_eq!(off.map(|entry| entry.on), Some(false));
        let kde = "[Desktop Entry]\nOnlyShowIn=KDE;\nExec=x\n";
        assert_eq!(desktop_entry(kde, &["GNOME"]), None);
        let wrapped = "[Desktop Entry]\nExec=flatpak run org.x.App\nNoDisplay=true\n";
        assert_eq!(
            desktop_entry(wrapped, &["KDE"]).map(|entry| (entry.program, entry.hidden)),
            Some((None, true))
        );
    }

    #[test]
    fn a_launch_agent_starts_at_sign_in_only_when_it_says_so() {
        let plist = "<dict><key>ProgramArguments</key><array>\n<string>/Applications/Steam.app/Contents/MacOS/steam</string></array><key>RunAtLoad</key><true/></dict>";
        assert_eq!(
            launch_agent(plist),
            Some(Agent {
                program: Some("steam".to_string()),
                on: true
            })
        );
        let on_demand = "<dict><key>Program</key><string>/usr/bin/x</string></dict>";
        assert_eq!(launch_agent(on_demand), None);
        let off = launch_agent("<dict><key>Disabled</key><true/></dict>");
        assert_eq!(off.map(|agent| agent.on), Some(false));
    }

    #[test]
    fn many_entries_and_optional_programs_are_told() {
        let entry = |name: &str, on| Entry {
            name: name.to_string(),
            program: run_program(&format!(r"C:\p\{name}.exe")),
            on: Some(on),
        };
        let mut startup = Startup::default();
        startup.place((0..12).map(|at| entry(&format!("tool{at}"), true)));
        startup.place([entry("Spotify", true), entry("Steam", false)]);
        let mut check = Check::default();
        rules(&mut check, Os::Windows, &startup);
        let titles: Vec<&str> = check
            .findings
            .iter()
            .map(|finding| finding.title.as_str())
            .collect();
        assert_eq!(
            titles,
            [
                "Many programs start with Windows",
                "Spotify starts with Windows and does not need to"
            ]
        );
        assert_eq!(
            check.figures[0].value,
            "14 entries: 13 on, 1 off (Store apps not counted)"
        );
        startup.place((0..=PER_PLACE).map(|at| entry(&format!("more{at}"), true)));
        assert_eq!(startup.gap, Some(Gap::Partial));
    }
}
