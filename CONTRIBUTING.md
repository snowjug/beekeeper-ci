# Contributing to Beekeeper

Thanks for helping! Beekeeper is an Electron + React + TypeScript app for Windows 11.

## Setup

```powershell
git clone https://github.com/snowjug/Beekeeper.git
cd Beekeeper
npm ci
npm run dev          # electron-vite dev server + Electron with hot reload
```

Requirements: Windows 10/11, Node.js 22.12 or newer (CI uses 24), npm 10 or newer.

Optional: copy `.env.example` to `.env` to try the Azure features without typing keys into Settings.

## Scripts

| Script                   | What it does                                                                                                                                                                                                                                                                            |
| ------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `npm run dev`            | Development build with hot reload                                                                                                                                                                                                                                                       |
| `npm run build`          | Production build into `out/`                                                                                                                                                                                                                                                            |
| `npm run typecheck`      | `tsc` for the Node (main/preload/shared), web (renderer), end-to-end and Windows-check projects                                                                                                                                                                                         |
| `npm run lint`           | ESLint (type-aware, `--max-warnings=0`) and `prettier --check`                                                                                                                                                                                                                          |
| `npm run format`         | Prettier write                                                                                                                                                                                                                                                                          |
| `npm test`               | Vitest with coverage (>= 80 % for `src/main/commands` and `src/shared`)                                                                                                                                                                                                                 |
| `npm run test:e2e`       | Playwright against the built app (run `npm run build` first)                                                                                                                                                                                                                            |
| `npm run verify:windows` | On Windows: runs the checks against the real Windows adapters (the window probe, the helper scripts, the window reader) and writes `windows-verification-report.md` with PASS, FAIL, SKIPPED or MANUAL per row of `docs/WINDOWS-VERIFICATION.md`; elsewhere it says so and does nothing |
| `npm run icons`          | Regenerates every icon, tray frame and installer image from `scripts/gen-icons.mjs`                                                                                                                                                                                                     |
| `npm run dist`           | Builds the installer and the portable exe into `release/`                                                                                                                                                                                                                               |

End-to-end tests drive the real app. The voice tests need the offline model once:
`node scripts/fetch-model.mjs --dir node_modules/.cache/beekeeper/models` and use Windows' own
speech synthesizer to create the audio they "speak" into a fake microphone. Run them on an
unlocked desktop (they open real windows and take real screenshots of the screen). To run them
against a packaged build, set `BEEKEEPER_EXE` to its program (`release\win-unpacked\Beekeeper.exe`
after `npm run dist`); a test run never updates Beekeeper or changes what starts with Windows.

The README screenshots come from the running app: `$env:BEEKEEPER_DOCS = '1'; npm run build;
npx playwright test tests/e2e/docs-screenshots.spec.ts` regenerates `docs/screenshots` on a
neutral wallpaper window, so no personal desktop content is captured.

## Architecture in one minute

```
src/main        Electron main process: windows, tray, hotkeys, IPC handlers, services, commands
src/preload     One tiny contextBridge per window role
src/renderer    One React app per window (assistant, circle, edge-glow, settings, onboarding, worker)
src/shared      Types, zod IPC contracts and pure helpers used by both sides
```

- A **voice command** is a module in `src/main/commands/**` (`defineCommand`): it declares its
  phrases/slots, a scoring `match`, and a `run` that returns UI cards. Services (system, weather,
  timers ...) are injected, so commands are plain, unit-testable TypeScript.
- A **new IPC channel** needs an entry in `src/shared/ipc/channels.ts` (who may call/receive it) and
  `schemas.ts` (zod input/output). `contractIsConsistent()` is tested.
- **Animations** use transforms and opacity, springs from `src/renderer/motion/tokens.ts`, and must
  respect `prefers-reduced-motion`.

The **Rust app** in `native/` (what it does so far: `native/PARITY.md`):

```
native/crates/beekeeper-core      commands, actions, context, memory, the model's tools; the PC through Platform
native/crates/beekeeper-platform  the system behind the Platform trait: windows, apps, sound, capture, sealed files
native/crates/beekeeper-speech    the wake word, live and whole-utterance recognition, the natural voice
native/app                        the Tauri shell (windows, tray, shortcuts, IPC); its pages are src/renderer's
```

- A request: the wake word or a shortcut, live recognition whose end `core::pace` decides (a whole command, or one that
  is often said as it stands, at once), `core::commands` (rules, no network), then `core::actions` on `Platform`. Only
  what no command takes goes to a model (`core::smart`), which acts through the same actions, confirmations and Guardian.
- **Speed:** nothing that a request waits for is made on its path. The parser's patterns, the app list and the speech
  models are warmed at start, no shell is started to run a command, and a slow list is served as known while it is read
  again. The budgets and their CI checks are in `native/PARITY.md`, "Speed".
- A new command: its words in `core/src/commands`, what it does in `core/src/actions`, anything of the system behind
  `Platform` with a "not here yet" default. Where the Electron app does the same, its cases are generated into the Rust
  tests (`node native/gen/phrases.mjs && node native/gen/generate.mjs`).

## Pull requests

- Keep changes focused; use conventional commits (`feat(circle): ...`, `fix(voice): ...`).
- Add tests for new behaviour. Run `npm run typecheck && npm run lint && npm test` before pushing.
- No secrets, models or binaries in git. Never log API keys.
- Security-sensitive changes (IPC, CSP, process execution) deserve a note in the PR description.
