# The Rust app: what it does so far

The Electron app stays the one to install until every row here says **done**. The Rust app reads the Electron app's
settings file (`BEEKEEPER_USER_DATA` moves its folder, as there); a change of the file takes effect within a second or
two. It writes the file only to keep what its settings, its first-run screen or its tray are told, never while the file
can't be read.

| Step | Part                                            | State              |
| ---- | ----------------------------------------------- | ------------------ |
| 1    | Assistant bar: shortcut, tray, second launch    | done               |
| 1    | Bar on the pointer's screen; hides on Esc, blur | done               |
| 1    | Wake word                                       | done               |
| 2    | Commands (typed or spoken)                      | partly             |
| 3    | Screenshot, Capture Studio, scroll capture      | partly (see below) |
| 4    | Speech in and out, push-to-talk, dictation      | done (see below)   |
| 5    | First-run tour                                  | done (see below)   |
| 5    | Settings window                                 | done (see below)   |
| 5    | Edge glow while the bar listens                 | done               |
| 5    | Circle to Search                                | partly (see below) |
| 5    | History and private session                     | done               |
| 5    | Memory ("remember that …")                      | done               |
| 5    | Workflows (by voice and Settings > Workflows)   | done (see below)   |
| 5    | Guardian: rules, audit log, Stop                | done (see below)   |
| 5    | PC doctor (Settings > Doctor)                   | partly (see below) |
| 5    | Dashboard                                       | done (no bees)     |
| 5    | Bees (planning agents)                          | partly (see below) |
| 5    | Focus mode                                      | done (no tray)     |
| 5    | Start at sign-in (its tray)                     | done               |
| 5    | Installer, updates                              | done (see below)   |

The wake word wakes as often as the Electron app's on the same audio (98% of synthesized sayings; 5.5% of near-phrases;
none in 1.5 hours of read speech or an hour of noise), about as the phrase ends (on the synthesized recordings, within
0.1 s after their end for 9 in 10; it was 0.84 s at first): the phrase is read as soon as the words so far hold it and
the speaker pauses for 0.1 s or goes on. It opens the bar listening, and is paused while the bar is open. It needs the
small speech model (see [Speech models](#speech-models)), `libvosk` beside the program (or `BEEKEEPER_VOSK_LIB`), and
uses the default microphone; it does not pause in battery saver. When it cannot listen, a notification says why.

Speech in and out use the Whisper and natural voice packs with the same sherpa-onnx as the Electron app's, which the
program looks for beside itself (or `BEEKEEPER_SHERPA_LIB`); the voice makes the same audio as the Electron app's. The
shortcut, the tray and the wake word open the bar listening, where the app can listen itself or a Whisper pack is there,
and a question of a command is listened to for its answer; push-to-talk sends the words when the shortcut is let go.
Dictation (its shortcut, the tray item or "start dictation") types into the window that has the keyboard on Windows and
X11, and copies on macOS and Wayland; its paste method pastes there with Ctrl+V and puts back what was on the clipboard,
and types instead where a password manager marked the clipboard or it holds what couldn't be put back.
Into a window of an elevated program (on X11, of root's or another user's) it types nothing and copies instead, unless on
Windows Beekeeper itself runs as administrator. Esc stops it also while it types (the Electron app finishes typing).

ElevenLabs and Azure Speech work as in the Electron app, with your own keys: saved, tested and removed in Settings >
Voice and AI, and kept by the system, each for its own service (Azure's for the region that is set, so another region
wants its key again). The cloud voice that is chosen says the replies (Azure's only the bar's); without its key (or
ElevenLabs' voice ID, or Azure's switch and region) the voices of this PC do. With Azure as the recognition engine the
bar's page records and Azure's short-audio API reads it, in US English as in the Electron app; where Azure can't be
reached, Whisper reads it and the bar says so. Dictation stays on this PC. As in the Electron app, a private session,
"Keep questions on this PC" and the monthly limit on cloud models leave cloud speech as it is.

While the bar listens, the app itself hears (`app/src/listen.rs`) once the streaming recogniser is there, instead of the
page: the microphone is shared with the wake word, so words said in the same breath as "Hey Beekeeper" are kept. The
recogniser (Kroko's English streaming model) reads 1.3 s of audio at a time. Meanwhile the wake word's small model,
where it is there (libvosk and its download), shows the words as they are said, and Kroko's replace them; only Kroko's
words are acted on. At a pause the app hands Kroko 2 s of silence ahead of time, so that the last words come at once,
and reads the sentence again if the speaker goes on; where more may follow, a soft sound that is going on when the end
is due is waited for, up to 1 s, so that a quiet "in Brave" is not cut off (after "mute" it is only read with the rest).
A second reading that hears a "not" wins, and a soft sound can add a
close, lock or cancel only by going on from what was said. The request ends by what was said: after 0.1 s of quiet for a
step such as "volume up" or "mute", and for opening an app that no other app's name goes on from; 0.3 s for
"open youtube", "open visual studio" or "what time is it", 0.7 s for a search or anything destructive. It is biased to
the names of this PC's apps, known sites and browsers, and of past requests (from the saved history only, so a private
session and "Clear history" forget them).
Once the words so far make a weather request (or a briefing), the forecast is fetched while the rest is said, for the
saved city or a place looked up in the last six hours only.
Whisper reads again only what is no command (where the language is not set to English: questions, Hindi). Dictation
hears the same way: the pill shows the words, and each phrase is typed at a pause; a command split by a pause ("full"
... "stop") is still read as one. A dictation set to Hindi, or (where a Whisper model is installed) to automatic while
the voice is set to English, is recorded by the pill and read by Whisper; otherwise the app hears it. The model (57 MB,
CC-BY-SA, Banafo) comes with a Whisper download or when the wake word is turned on; without it, with Hindi, or (the bar
only) where Azure Speech hears, the page records as before. It runs on the CPU (the sherpa-onnx builds have no DirectML, only CUDA,
and it needs a small part of real time), stays loaded (about 200 MB), and Whisper and the voice stay loaded while the
wake word is on or the PC is on mains power (about 1.2 GB with Whisper small, as the Electron app's README measures).
`examples/listen_bench.rs` times the whole path on recordings. Talking over a reply (Settings > Voice > Interrupt by
talking: off at first, with the natural voice) works as in the Electron app; without a Whisper model the app hears what
was said over the reply, from its first word.

History keeps the last 200 requests in the app's own `history.json`, copied from the Electron app's on the first start
while "Save conversation history" is on; after that the two are apart. A private session (the bar's lock) saves none.

"Remember that …", "what do you remember" and "forget …" answer as the Electron app does, with its refusals of secrets.
The memory is the Rust app's own `memory.bin`, not the Electron app's, sealed for your account: by DPAPI on Windows,
elsewhere with a key kept in the Keychain on macOS and in a file that only you can read on Linux. It is on when
Settings > Memory is; the settings page lists, edits and forgets it. "Open my browser" opens the browser that was said
("remember that my browser is Brave").

A workflow saved by the Electron app runs by its voice command, said or typed, while workflows are on (Settings >
Tools), never in a private session: a window of the system lists every step, and OK runs them, as Guardian lets each. A
value that would be asked for, or a tool that only the Electron app has, runs nothing. Settings > Workflows lists them
from the same files, runs one the same way, changes its phrase, deletes, exports and imports, and shows the latest runs.
Workflows can also be recorded by voice or typing ("record a workflow", then "save recording as Morning"), or from
Settings > Workflows: the commands Beekeeper runs become steps, and a window of the system lists them before they are
saved. Their steps can be changed, reordered, removed and renamed there. Drafting, undoing and timing workflows stay in
the Electron app.

Guardian's audit log is the Rust app's own (`audit/` in its data folder, the Electron log's chained format): what a
model and saved workflows do, saved recordings and edits of workflows, questions and answers, stops, private sessions and
changes of the Guardian settings. Settings > Guardian shows, checks and clears it, and has the Stop button, which ends
what runs for you as Esc does.

The PC doctor (Settings > Doctor, off at first) shows processor, memory, system drive and uptime, and a check says what
may slow the PC down: drives nearly full, memory or processor pressure, heavy programs, many startup entries, large
temporary files and a long time without a restart, remembered by kind and day if you say so. On Windows it also checks
the network, services that should run, the System and Application logs of the last 7 days (unexpected shutdowns, blue
screens, drive and display errors, crashed programs) and the age of the graphics driver. It changes only what you click:
old temporary files (asked first) or a page of Windows Settings. Closing programs, turning off startup entries, history
and notices are not there.

## The notch

On Windows the bar shows as a liquid glass notch at the top of the screen (`beekeeper-notch`, ported from LiquidNotch,
MIT), switchable in Settings > Notch; macOS and Linux keep the bar. Its features are listed one by one, with their
state, in [NOTCH-PARITY.md](NOTCH-PARITY.md).

## Installing and updating

A release adds `Beekeeper-Rust-Setup-<version>.exe` (Windows, x64) to the Electron app's GitHub release
(`.github/workflows/release.yml`). It installs for you alone, without elevation, as "Beekeeper Rust" beside the Electron
app; it is unsigned, so SmartScreen warns on its first run. A release build updates itself as the Electron app does: it
asks GitHub shortly after starting and every six hours (Settings > Updates, "Update automatically") or when you press
"Check for updates", downloads a newer installer, checks its size and SHA-256 against what GitHub lists, and runs it when
you press "Restart to update", once your notes, timers and history are saved. Unlike the Electron app it installs
nothing by itself when you quit. The CI's "Rust Preview" and development builds don't update themselves. The tray's
**Check for updates** opens Settings > Updates and checks.

## Taking over from the Electron app

On Windows a release build never ends a running Electron app, as what it holds back is saved for sure only when it is
quit (the released 1.1.1 saves nothing when told that the session ends). On its first start, while the Electron app
runs, it copies nothing, asks you to quit it (right-click its tray icon, then Quit) and starts by itself once it is
gone. It then removes the Electron app's start at sign-in (once this app's is registered, if the setting wants one); an
Electron app that runs anyway, also one started later, is named in a notice, and the shortcuts are taken once it is quit.
A shortcut that another app holds is named in a notification. The settings file is shared; notes, timers and history are
copied once, from the files the Electron app left. So are the saved keys of your models (Azure and the ones you added),
of Azure Speech and of ElevenLabs: Windows opens them for you, and they go into the Credential Manager, each for the
address it was saved for (a key added to the Electron app later isn't copied). A notification then says that it is
running, and, where no model is set up yet, that one is chosen in Settings > AI. The Clear buttons of the history (bar
and Settings) and of the notes (Settings) also delete the Electron app's copy.

## Settings

The tray's **Settings**, "open settings" and the bar's **Settings** open the Electron app's settings window with the pages
of what the Rust app does: Dashboard, General, Voice, Hotkeys, Circle to Search, Capture Studio, Dictation, Tools
(arranging windows by voice, on Windows, and running saved workflows), AI, Memory, Workflows, Privacy, Doctor, Guardian
(how much a model may do on its own, rules for apps, read-only mode, the microphone, covering sensitive programs in
pictures, the Stop button, private sessions and the audit log), Updates and About. A change is written to the settings
file at once, and applies to the Rust app from then on. What
restricts Beekeeper (the microphone, wake word or dictation turned off, Guardian, privacy, "Keep questions on this PC")
also applies when the file cannot be written, for as long as the app runs. Rows for what the Rust app lacks are not
shown.

## The first-run screen

It opens at the start until the settings say that it was finished or skipped, and shows the Electron app's screens,
without the "Light" voice (the Rust app has none) and with one screen more, **Smart answers**. The tray's **Welcome
tour** and the settings' **Replay** open it again, and the tray's **Listen for the wake word** switches the wake word;
turned on, its model is downloaded. The tray's **Start with Windows** ("Start at login" elsewhere) and the settings'
switch are one setting, `general.startWithWindows`, shared with the Electron app: a release build registers itself with
the system to match it.

## Smart answers

What no command reads goes to the model chosen in the first-run screen or Settings > AI: the app's own model on this PC
(downloaded once, about 1.7 GB; a quit or restart that cuts the download off is made up at the next start, a Cancel is
not), your key for OpenAI, Gemini, Claude or Azure, an Ollama on this PC (not its cloud models), or none. A question
asked while the app's own model downloads or starts says so. While a model on this PC is chosen (its own or Ollama's), or
"Keep questions on this PC" is on, no model off this PC is asked and no search is opened for words that nothing read.
With the toggle on, a model's call sends nothing off the PC; with the model on this PC, what a model would send (a
search, a video, a place, a page) is asked about first, with the words in the question; a weather question with no place
names the saved city, or says that it finds the PC from its internet address. The setup's **Do what you ask**
(`ai.agentEnabled`) lets the model act through Guardian, asking about each step or only the risky ones. With it on, a
request in several steps ("find my resume and open it") is carried out one step at a time: the model is told what each
step did and goes on, within the task's step and time limits. Once it has read a result, every change and send is asked
about, and a model off this PC is told only whether a step was done and what a few look-ups said (time, battery, system
information, volume, brightness, weather, definitions, sums). It is one model: the Electron app's team of bees, its task
card and custom bees are not there. While the
Electron app's monthly limit on cloud models is set, none is asked, as this app can't count spending; Settings > AI can
take the limit away. The model may also find and organize files, find copies, summarize a document or the clipboard,
open a workspace, focus and search everything, each only while switched on in Settings > Tools and asking as the command
does. The app's own model runs on a discrete graphics card when there is one (on Windows) and is kept warm while the PC
is on mains power.

## Speech models

The first-run screen and the settings' Voice page offer the Whisper and natural voice packs, and turning the wake word
on there downloads its model. The bar downloads the Whisper pack when nothing can hear, and the small model when
"offline" recognition is chosen and there is none. It cannot hear with the small model, so Whisper hears there, and the
Rust app's screens do not offer that choice. Replies use the system's voice until the natural voice is there.

Downloads resume, are checked against the pinned SHA-256 and go into the app's own data folder, `models/` in
`%APPDATA%\com.atharv.beekeeper.native` (Windows), `~/Library/Application Support/com.atharv.beekeeper.native` (macOS)
or `~/.local/share/com.atharv.beekeeper.native` (Linux). A model is looked for there first and then in the Electron
app's `models/`, which is only read, so nothing is downloaded twice; removing one removes this app's copy. A model that
becomes ready is used at once (the wake word starts, if it is on). Behind a proxy set `HTTPS_PROXY`: unlike the
Electron app, this one does not read the system's proxy settings.

## Commands

The Rust engine reads requests as the Electron app's does (checked on thousands of sentences). Typed requests that no
command takes are searched on the web; spoken ones show the words with a Search button.

| Commands                                                 | State                                 |
| -------------------------------------------------------- | ------------------------------------- |
| Time and date, battery, volume, brightness, lock, stop   | done                                  |
| Weather                                                  | done                                  |
| Dictionary definitions                                   | done                                  |
| Calculator, unit conversion                              | done                                  |
| Timers, alarms, reminders, notes                         | done (copied from the Electron app)   |
| Web search, YouTube, websites                            | done, in the browser you name         |
| Open apps                                                | done                                  |
| Close apps                                               | done (asks before force closing)      |
| Play, pause, next, previous, stop                        | done                                  |
| Switch to an app, close this window                      | done (macOS: switching only)          |
| Repeat that, copy that, system info, dark mode           | done (Linux dark mode: GNOME)         |
| "open that in brave" after a search, video or site       | done (not in the Electron app)        |
| "no, in brave", "brave mein" right after one             | done (not in the Electron app)        |
| Two or three commands at once ("mute and lock my pc")    | done (not in the Electron app)        |
| Shut down, restart, sleep                                | done (asks, then 10 s to cancel)      |
| Empty the Recycle Bin                                    | done (asks first)                     |
| Wi-Fi, Bluetooth, display and sound settings pages       | done (Linux: GNOME)                   |
| Help ("what can you do")                                 | done (lists what works)               |
| "Open settings", "open dashboard"                        | done (both open the settings window)  |
| Daily briefing ("good morning", "brief me")              | done                                  |
| "What are you doing?"                                    | done (no task runs here yet)          |
| Focus mode                                               | done, while on in Settings > Tools    |
| Meetings and your day ("start a meeting", "wrap up")     | done, while on in Settings > Tools    |
| Find files and folders, then "open 2" or "show 1"        | done (off until on)                   |
| Organise, rename and undo files; duplicates              | done (off until on; asks first)       |
| Arranging windows (snap, maximize, tile, put back)       | done on Windows (off until on)        |
| Clipboard history, pasting into a program                | done on Windows (off until on)        |
| Rewrite, proofread, summarize, translate what you copied | done (off until on)                   |
| Summarize a document you name                            | done (off until on)                   |
| Workspaces (save your windows, start them again)         | done (off until on; asks first)       |
| "Search everything for …"                                | done, in the places switched on       |
| Screenshot                                               | done, previewed in Capture Studio     |
| Circle to Search                                         | partly (see below)                    |
| Hindi and Hinglish requests                              | done (replies in English)             |
| Plain ways to ask ("shut chrome down", "…, i'm leaving") | done (not in the Electron app)        |
| Everything else the Electron app has                     | not yet (a typed one is web searched) |

Volume needs `wpctl` or `pactl` on Linux; brightness needs `brightnessctl` there, and macOS has none. Closing apps
and switching need `wmctrl` on Linux (X11), "close this window" also `xprop`, and the media keys `playerctl`. macOS
asks once for permission to control other apps; its media keys reach Spotify and Music only. A screenshot is of the
screen under the pointer, without the bar, and its shortcut and the tray take one too; Linux needs X11 (not Wayland),
and macOS asks for Screen Recording. With "Black out sensitive programs" on, the windows of programs that are never
touched are painted black (on macOS no picture is taken then). Capture Studio edits, copies, saves (also with "Save as")
and deletes, scroll capture makes one long picture of the window under the screenshot on Windows and Linux (not on macOS
yet), "Extract text" reads the picture with Windows' own text recognition and "Hide sensitive info" blurs the e-mail
addresses, phone, card and ID numbers, keys and passwords that it reads there (both Windows only), "Share" copies it as a
file, shows it in its folder, opens it with another app (Windows only) or starts an e-mail with it on the clipboard, and
"Set as wallpaper" sets it (on Linux, GNOME's). "Pin to screen" keeps it on top in its own window that is dragged,
zoomed with the wheel, made see-through, copied, saved and closed, and can let clicks through to what is behind it (but
for the lock in its corner).

The everyday tools of Settings > Tools are off until switched on there. **Clipboard history** keeps up to 50 texts for
a day (five pinned for a week) in memory, or sealed on disk with "Keep it when Beekeeper closes"; never secrets,
password-manager copies or anything of a private session. **Pasting into a program** asks first and never types into a
terminal, a remote desktop, a password manager or an elevated window. **Rewriting and summaries** use a model on this
PC; a cloud model only with "Let a cloud model read what you ask about", after a yes each time. **Workspaces** are kept
in `workspaces.json` (copied once from the Electron app); starting, replacing and deleting one are asked about first and
nothing is ever closed. **Search everything** looks only in the places switched on and indexes nothing. **Organizing and
renaming files and removing copies** show the whole plan and change nothing before a yes; "undo" puts the last sorting
or renaming back, and a removed copy goes to the Recycle Bin.

Circle to Search (its shortcut, "circle to search") freezes the screen under the pointer for a circle, scribble, box or
tap. Windows' own text recognition reads it, on Windows only. It copies, searches or translates (in the browser) the
text, copies, saves (into Pictures/Beekeeper) or searches the picture, reads aloud, and opens links, e-mail drafts, phone
numbers, dates (as reminders) and sums found in the text. **Ask about this** asks your model that reads pictures (Settings
\> AI), and **Translate here** draws your model's translation over the text; with a monthly spending limit, which is not
counted here yet, both use only a model on this PC. A piece in which a password, a key or a card number is detected is
not sent and keeps its original. The detection is a heuristic, as in the Electron app: a secret that nothing marks as
one, such as a password without its label, is sent with the other words. Stop, closing it or read-only mode hold back
what it would copy, save, open or set.

## Speed

The owner's budgets: the wake word or the shortcut to listening under 300 ms, the last word to the action under 150 ms
for everyday commands (below zero when the app starts before the last word), and the first request after an idle hour
no slower than any other. CI times them on real Windows: a synthesized request is played into a fake microphone, two
more are typed, and the app, started with `BEEKEEPER_LATENCY=1`, prints when each step was reached
(`native/gen/latency.mjs`), and when its setup was done and the bar could be used (`setup`, `ready`: the cold start,
under 1 s on the owner's budget; `ready` once the bar's page has its settings and is drawn).

| What made the Electron app slow (measured)                 | The Rust app                                           |
| ---------------------------------------------------------- | ------------------------------------------------------ |
| Speech models released after 3 idle minutes; 9 s to reload | Kept while the wake word is on and on mains power      |
| The end of speech waited for 1.2 s of silence              | 0.1 s after a whole command, 0.3 s if more may follow, |
|                                                            | 0.7 s for open text (`core::pace`)                     |
| Recognition began only then (about 2 s)                    | Words are recognised while they are said               |
| "open youtube in brave browser" opened the wrong thing     | The named browser is part of the command               |

Measured on real Windows (CI, 2026-12-24): the bar is shown 16–26 ms after the shortcut (budget 100); a typed request
acts 47 ms after Enter for a command and 82 ms for starting an app. With synthesized speech the wake word fired 433 ms
after the phrase (budget 300), and from the last word to the decision took 310 ms, all of it silence waited (budget 150).
The next run (hive-all `0c9e7e1`) heard from 48 to 107 ms after the shortcut (budget 300), the first time the slowest,
and acted 291 to 338 ms after the last word, 650 ms for the first request. The cold start, from the launch to a bar that
can be used, took 506 ms, of which the setup 372 (hive-all `108efc1`; the report fails over 1 s unless
`BEEKEEPER_LATENCY_LIMITS=0`). The voice path is timed by itself, stage by
stage (`beekeeper-speech`'s `listen_bench`: wake, first words, last word to the decision), in CI with a budget of 700 ms
for the median. On the Linux build machine (31 spoken requests, processors shared with other builds) the last word to the
decision took 432 ms in the median and 1.2 s for the slowest tenth, about 0.3 s of it waiting for silence.

A screenshot's preview and Circle to Search are to be on screen within 150 ms of their shortcut. On Linux (a 1920×1080
X display without a graphics card, release builds) they took a median 75 ms and 88 ms on a machine at load 30, and about
120–165 ms on 16 cores at load 40–48, most of it reading the screen; the first after a start took 240–400 ms then.
Before, the first screenshot took 1.2 s: its window was made then. Their windows are now made at start, the preview comes
up before the picture is copied and saved, and the picture is encoded on several threads (the PNG of a 4K Windows screen
in 25–62 ms instead of 82–120 ms at load 33, and a third of the size). A 4K screen is over the budget on that X display:
240–690 ms at load 48, reading it 190–390 ms. CI presses both shortcuts in the running app on real Windows, photographs
what came up and closes it with Esc (`native/app/tests/windows_capture.rs`), and fails when either is up after more than
a second, or the better of its two times after more than 300 ms (a debug build). On real Windows (CI, 2026-12-24, a debug
build with its PNG encoder optimised) the preview was on screen 143 ms after the first press and 103 ms after the
second, Circle to Search after 87 and 82 ms, reading the screen 34–53 ms of it.

## What differs per system

| System  | Note                                                                                                |
| ------- | --------------------------------------------------------------------------------------------------- |
| Windows | Needs WebView2 (part of Windows 10 and 11).                                                         |
| macOS   | The see-through bar uses a private Apple API: no App Store build.                                   |
| Linux   | The global shortcut works on X11, not on Wayland. Without a compositor the bar's corners are black. |
| Linux   | No listening glow without a compositor or on Wayland: it would black out or miss the screen.        |

## Run it

```sh
npm ci
npx vite build -c native/ui/vite.config.mjs   # the pages, the same React screens as the Electron app
cd native && cargo run -p beekeeper-app      # BEEKEEPER_GLOW_DEMO=1 lights the glow with the bar (debug builds)
```

Linux needs `libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libasound2-dev libxdo-dev`.
For the wake word, download `libvosk` for the system from the [Vosk releases](https://github.com/alphacep/vosk-api/releases)
(0.3.45 for Windows and Linux, 0.3.42 for macOS) and set `BEEKEEPER_VOSK_LIB` to it. For speech, set
`BEEKEEPER_SHERPA_LIB` to the `sherpa-onnx-c-api` library in `node_modules/sherpa-onnx-<system>-<arch>` (version 2.0.1).
`BEEKEEPER_SPEECH_MODELS` reads packs from that folder instead of the Electron app's.

## Check it

```sh
(cd native && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace)
node native/gen/generate.mjs   # after a change to channels, settings or looks in src/: the result must be committed
```
