# Notch parity with LiquidNotch

One row per feature, interaction, animation and visual of LiquidNotch 1.6.2 (MIT, Copyright (c) 2026 Heska99; the vendor
copy is `~/beekeeper-run/vendor/LiquidNotch`). Each row names the original's `file:line`.

State: `-` not started, `copied` (the code is ported), `wired` (works from the installed app, by click and by voice),
`seen` (on the Windows CI's pictures), `differs` (and why). A row is done only when it is `seen` or `differs`.

## a (lead): notifications, shelf, clipboard, copy text, live alerts, games, agent bubbles, settings, integration

| # | What | Original | State | Notes |
| --- | --- | --- | --- | --- |
| A1 | Source: newest 50 toasts of every app from Windows' wpndatabase.db (+wal, shm) via system winsqlite3.dll; toasts removed from Action Center disappear here too | src/notifications.rs:29 | - | weak: private schema fails silently; DLL loaded by bare name, use System32 |
| A2 | Change watch: ReadDirectoryChangesW on the folder, 48-byte -shm header hashed every 80 ms (NTFS times lag ~1 s), 5 s fallback, forced every 30 s; commands batched over 15 ms | src/notifications.rs:389 | - | |
| A3 | Toasts present at start are read and not announced; each later new id bumps latest_seq (banner); newest first, 50 kept; unread count drives bell and bubble | src/notifications.rs:560 | - | |
| A4 | Parse: title = 1st text, body = other texts, attribution skipped, XML entities, header title; title ≤90, body ≤220 with …; empty title = app name; launch + activationType kept | src/notifications.rs:194 | - | |
| A5 | App name/colour: brand table (Discord 88,101,242, WhatsApp, Telegram, Spotify, Steam, browsers, Teams…), localised Mail/Terminal/Security/System; else header or AUMID tail, FNV hue s.62 v.95 | src/notifications.rs:256 | - | |
| A6 | Each change copies the notification database (+wal, shm) in plain text to %TEMP%\LiquidNotch\wpn and never deletes it, even with banners off | src/notifications.rs:411 | differs | leave no copy: read in place read-only, or delete the copy after each query and at start/exit |
| A7 | Reading all apps' notifications always runs; there is no off switch (only banners can be turned off) | src/monitors.rs:827 | differs | notifications on/off switch in Beekeeper settings; off = database never opened or copied |
| A8 | Banner: a new toast grows the notch to 408×74 (pill 36 high): impulses w+160 h+120 top+110, ripple .9 from top centre, bell rings; 5 s × .65/1/1.8 (Short/Normal/Long); panel open = bell only | src/animation.rs:944 | - | |
| A9 | Drop neck: liquid capsule ties the falling pill to the screen edge, radius 20-30·t^0.7, k 15, ~0.49 s; floating pill only; also for drop-in alerts and panel opening | src/renderer.rs:635 | - | |
| A10 | Arrival glow: accent halo and bottom-band pulse, wave 1.45/s, strength (1-w)·min(9w,1); glass accent springs to the app colour while the banner is up | src/renderer.rs:638 | - | |
| A11 | Banner content: 42 px app icon pops (1-e^-9.5t·cos15t, +.06 s), title 13.5 semibold slides 14 px (+.10 s), body 12.5 2 lines (+.17 s), HH:MM 11 px top right; no icon = tinted square | src/pannelli.rs:505 | - | |
| A12 | Same app again while its banner is up: count badge on the icon (r 8.5 accent, max 99) | src/pannelli.rs:514 | - | |
| A13 | Hovering the banner fades the time into an × button (26×26 hit) that dismisses that toast | src/pannelli.rs:534 | - | |
| A14 | Click the banner: open the message, press ripple, banner closes; the panel won't hover-open under the pointer until it moves 6 px (checked after 1.2 s) | src/main.rs:1673 | - | |
| A15 | Pointer over a clickable banner/alert freezes its countdown and blocks hover-open | src/animation.rs:1017 | - | |
| A16 | A click up to 700 ms after a banner/alert retracted by itself still activates it | src/animation.rs:1028 | - | |
| A17 | No banner when banners are off, Quiet is on, or for Snipping Tool toasts while screenshot alerts are on; toasts still land in the list | src/animation.rs:1174 | - | weak: ignores Windows Do Not Disturb and per-app banner settings |
| A18 | Toast banners and timer-done have no game filter, so they drop over games and full screen too | src/animation.rs:1172 | - | weak: hold them back in games unless asked |
| A19 | T3 Code's own Windows toast is held 1.6 s and shown only if the notch raised no agent alert | src/animation.rs:1176 | - | |
| A20 | Click opens as Windows would: protocol toast launches its URI; else COM toast activator (IID 53E31837…, CLSID from registry/manifest/shell) with launch args; else shell:AppsFolder app; off UI thread | src/avvisi.rs:58 | - | |
| A21 | Notification links filtered by a block list (file, shell, javascript, data, vbscript); search-ms: and other schemes launch on click | src/avvisi.rs:50 | differs | allow list of schemes (https, http, mailto, known app schemes), or ask before opening |
| A22 | An opened item leaves the notch at once (before success is known); foreground right handed to the app; nothing opens = toast "{app} can't be opened from here" | src/monitors.rs:952 | - | weak: remove only after activation succeeds |
| A23 | Header bell: 30 px circle before the tabs; accent fill + badge 9+ when unread; filled when unread or open, slashed in Quiet; swings on arrival (sin 24t·.55·(1-t)², .74 s) | src/pannelli.rs:902 | - | |
| A24 | Bell, header clock or date open the list; bell again returns to tabs; opening marks all read, scrolls to top; toasts arriving while open are read at once; collapse closes it | src/main.rs:951 | - | |
| A25 | List transition: spring .33/.75 in, .26/1 out; tab content fades (1-2.2t) and rises 8 px; list slides up 14 px; no tab highlighted | src/pannelli.rs:927 | - | |
| A26 | List header "Notifications" + count; three 26 px round buttons: Windows notification centre (sends Win+N), Clear all, Quiet (accent tint when on); fire on mouse down | src/pannelli.rs:1977 | - | weak: Clear all has no undo |
| A27 | Empty list: 32 px bell (bell-z in Quiet), "All quiet", then "Alerts are silenced" or "Your notifications, grouped by app" | src/pannelli.rs:1996 | - | |
| A28 | One stack per app (agent rows never stack); cards 44 high, pitch 48, viewport 142; cards behind peek 5 px (max 2), inset 11 px per level, only their edge drawn | src/pile.rs:64 | - | |
| A29 | Closed stack shows "+N" with caret; click opens it in place: header (app icon 17, name, count, "Less" and "Clear" pills, 27 high), scrolled to top; Clear dismisses that app | src/pile.rs:241 | - | |
| A30 | Card: icon 32, 2.6×18 accent bar if new since last look, title 12.5 semibold, body 1 line 11.5, time right ("now", "5 min", HH:MM, "yesterday", "3 days"); hover: x r11; press -2% | src/pannelli.rs:2086 | - | |
| A31 | List motion: cards cascade 45 ms apart (max 6) on open; a new one drops from 26 px above; y spring .42/.84, others .34/.95, slight pop; cards fade at view edges | src/pile.rs:146 | - | |
| A32 | Wheel scrolls the list 48 px per notch on a spring; 3 px scrollbar past the right edge, fading while a card is dragged; at most 5 cards clickable | src/main.rs:2157 | - | |
| A33 | Press and move >6 px drags a card (or a whole closed stack); >84 px, or >24 px with a same-way flick >650 px/s, flies 300 px (spring .34/1) and dismisses; else springs back (.38/.68) | src/pile.rs:99 | - | |
| A34 | While dragged a trash icon shows in the freed gap, red disc once it will be thrown; the card fades past 110 px | src/pannelli.rs:2066 | - | |
| A35 | Flick speed smoothed (0.5), zero if still >90 ms before release; lost mouse capture puts the card back; a press without movement is a click | src/main.rs:1192 | - | |
| A36 | Agent rows can't be thrown or dismissed: rubber band up to 26 px, no x button | src/pile.rs:225 | - | |
| A37 | Dismiss, swipe and Clear only hide inside the notch (memory): items stay in Windows and come back after restart | src/notifications.rs:514 | - | weak: persist hidden ids and/or remove from Windows |
| A38 | Missed bubble beside the pill: newest unread app's icon, badge if several (9+); T3 toasts left out when agent bubbles are on; switch "Unread notifications" | src/pannelli.rs:427 | - | |
| A39 | Hovering it, the pill reads "title · body" (one), "3 new from Discord" (one app) or "5 unread notifications" | src/pannelli.rs:461 | - | |
| A40 | Click the bubble: one unread opens it; several open the list, with that app's stack already open if all from one app | src/main.rs:877 | - | |
| A41 | Quiet (list button or Controls tile): no banners, no alerts but temperature, mic and Caps Lock, no waiting glow; bubbles and list still fill; not saved | src/animation.rs:978 | - | weak: not persisted and not Windows Do Not Disturb |
| A42 | Live alerts: worker ticks 125 ms, starts after 4 s (existing state silent); master + per-kind switches; agent, game, temp, quota, battery, update and copy-text alerts ignore the master | src/eventi.rs:610 | - | |
| A43 | Queue: 6 stored, 3 waiting; same topic replaces; stale after 4 s (900 s for ungated ones, not copy text); dropped while panel open; own alerts return after a volume HUD | src/animation.rs:975 | - | weak: alerts during open panel are lost, no history |
| A44 | Seconds: mic/caps 1.5; unplug, mic/camera in use, charger 2.4; track, audio, plug-in, unlock 3; copy text 4; download 4.5; shot 6; agent done/error 7; temp/quota/battery/update 8; wait/game 12; ×user | src/eventi.rs:131 | - | user = Short .65 / Normal 1 / Long 1.8 |
| A45 | Size: mic/caps one line, 38 high, width 74+7.4·chars (170–280); others 54 high, 236–372 (+34 track, +16 screenshot) | src/eventi.rs:214 | - | |
| A46 | Look: tinted glass lens (r18, 11 short) pops behind the icon; title slides in +.09 s, subtitle +.16 s; tint accent, violet (pad, game), green, orange, red, grey for removals | src/pannelli.rs:677 | - | |
| A47 | Icon gestures: 2 ripple rings (audio, pad, mic/cam in use); shake (audio, pad, mic off, unlock, alarm, quota, low battery, no text, game); drive drops in; caps and update bounce; heat throbs | src/pannelli.rs:699 | - | |
| A48 | Drop neck, top impulse 70 and ripple .6 for audio, pad, drive, download, unlock, agent done/waiting, game summary, alarm | src/animation.rs:962 | - | |
| A49 | Click goes to the thing: player, mixer, Controls, app, Programs, System, Agents, Clipboard, Home, file in Explorer, Windows settings page, chat; nothing to open = just closes | src/eventi.rs:195 | - | |
| A50 | New track: title unchanged for 3 reads 250 ms apart (first one silent); cover flips like a card, EQ bars; title + artist or app; click fronts the player (browser: its tab) | src/eventi.rs:649 | - | |
| A51 | Audio output changed: device name + "Audio output", icon by name (monitor, pad, speaker, headphones); click opens Controls with the mixer | src/eventi.rs:663 | - | |
| A52 | "Microphone off" (red, shake) / "Microphone on" (orange) short pill on mute change; click opens Controls | src/eventi.rs:669 | - | |
| A53 | "Caps Lock on" (green) / "off" (grey) short pill, checked every 125 ms; no click action | src/eventi.rs:636 | - | |
| A54 | Controllers (raw-input HID pads/joysticks, every 2 s): "Connected"/"Disconnected" with DualSense, DualSense Edge, DualShock 4, Xbox, Switch Pro or HID product name | src/eventi.rs:488 | - | |
| A55 | Removable and fixed drives (every 1 s): volume label or "USB drive", "Connected as E:" / "Disconnected"; click opens the drive | src/eventi.rs:678 | - | |
| A56 | Download done: new Downloads file with Mark-of-the-Web (within 20 s), "Downloaded · size"; ring closes, arrow turns into green tick; click selects it in Explorer | src/eventi.rs:459 | - | |
| A57 | Unlock greeting "Welcome back · date · time": padlock shakes then opens; click opens Home | src/main.rs:2667 | - | |
| A58 | Mic/camera in use (ConsentStore, every 2 s; pre-boot leftovers and itself ignored): "{app} is using the microphone/camera"; click fronts it, else Windows privacy page | src/eventi.rs:578 | - | |
| A59 | Privacy dots in pill and music pill: orange = mic, green = camera (r 3.2 + halo 5.6), spring pop, stay while in use | src/pannelli.rs:348 | - | |
| A60 | Screenshot: image on clipboard + PNG <5 s old in Screenshots or Snipping temp: 52×36 preview with white flash, "Saved to Pictures · click to view" or "On the clipboard · click to save" | src/appunti.rs:176 | - | |
| A61 | Screenshot click copies a temporary snip into Pictures\Screenshots, then selects it in Explorer; one file is never announced twice | src/appunti.rs:205 | - | |
| A62 | Battery (laptops, switch off by default): plugged, unplugged, falling to 20% and 10% once each, "NN%"; click opens battery saver settings | src/batteria.rs:33 | - | |
| A63 | AI quota at 90% used: "{agent}: {n} left" or "{agent} at {n}", window + reset time; once per window (reset within 30 min = same), silent at start; click opens Agents | src/agenti.rs:366 | - | |
| A64 | Temperature alarm: 3 reads 1.5 s apart ≥ GPU 85 / CPU 90 °C; again only after cooling 6° and 5 min; "GPU at 88°"; beeps if full screen; click opens Programs | src/gioco.rs:122 | - | |
| A65 | Update alerts: "X is out · Click to update" once per version (not in games or Quiet), "Updated to X · see what's new", "X didn't start" after rollback | src/aggiorna.rs:416 | - | driven by Beekeeper's own updater |
| A66 | Timer done: swinging, pulsing timer icon, "Timer finished" or "{label} · time's up", 3.5 s (7 s with label) | src/animation.rs:1205 | - | |
| A67 | Volume/brightness HUD 300×42 for 1.85 s on any change while closed: icon, 8 px white bar, percent; wheel over the closed pill steps volume ±4% | src/pannelli.rs:539 | - | |
| A68 | Action toasts 2.1 s with green check: "Kept open", "Closes by itself", "Screen capture", "Task Manager", "No microphone", "No agent is waiting for you", "{name} has no open windows" | src/animation.rs:1196 | - | |
| A69 | Dragging files over the notch (any app, shell drag image): panel opens on Shelf; leaving restores the tab; drop ripples and stays open 1.5 s | src/main.rs:399 | - | |
| A70 | Shelf drops are copy or link only, never move; the notch's own drag-out is ignored by its drop target | src/ripiano.rs:332 | - | |
| A71 | Virtual files (browser images, mail attachments) and %TEMP% files copied into data\Ripiano\ms-n\, marked Zone 3, safe names (≤120, reserved prefixed), ≤256 MB each | src/ripiano.rs:237 | - | weak: copied inside Drop on the window thread, freezes UI; do it off-thread |
| A72 | Drops are accepted even when the Shelf tab is turned off | src/ripiano.rs:341 | - | weak: refuse them when the shelf is off |
| A73 | 30 items, newest first, same path (any case) moves to top; paths in ripiano.json; missing ones pruned at start and tab open (not if drive unplugged); unlisted copies >24 h deleted at start | src/ripiano.rs:125 | - | |
| A74 | Tiles 96×133 r17, 5 visible: shell thumbnail/icon 62, name 2 lines; hover lifts icon 2 px, +2%, x removes (file stays); press -5%; slide spring .38/.8, new ones pop 55 ms apart | src/pannelli.rs:1868 | - | |
| A75 | Header "Shelf · N items", "Drag all" pill when >1, round trash empties the list (files untouched) | src/pannelli.rs:1877 | - | weak: no undo |
| A76 | Wheel scrolls one tile; 56×3 scrollbar when >5; a new file scrolls back to the start; tiles fade at the edges | src/main.rs:2168 | - | weak: fractional touchpad scroll leaves tiles unclickable; snap to tiles |
| A77 | Drop zone (empty or while dragging): dashed r24 box that fills accent, marching blue dashes, bouncing tray icon; "Drag files here"/"Drop here" + "They stay handy until you take them back" | src/pannelli.rs:1947 | - | |
| A78 | Drag a tile or "Drag all" (5 px): real shell drag-out, panel closes; any accepted drop removes it (copy too); "none" rechecked 150/1200/5000/20000 ms for Explorer moves | src/ripiano.rs:438 | - | release UI state before the modal drag |
| A79 | Click (on mouse up) opens the file with its default app | src/main.rs:2090 | - | |
| A80 | Only listed types (exe, bat, ps1, lnk, msi, reg…) are shown in Explorer instead of run; .msp, .application, .py, .pyw etc. run on one click | src/ripiano.rs:54 | differs | allow list of safe document/media types opens; anything else shown in its folder or asked first |
| A81 | Shelf bubble with count; hover shows the file name or "N files on the shelf"; click opens Shelf; switch | src/pannelli.rs:423 | - | |
| A82 | Clipboard listener: 60 ms delay, 10 open tries 25 ms apart; text (≤524288 UTF-16 units) preferred, else 24/32-bit image; copied files skipped; memory only, gone on quit | src/appunti.rs:108 | - | |
| A83 | Skips password-manager content: ExcludeClipboardContentFromMonitorProcessing, "Clipboard Viewer Ignore", CanIncludeInClipboardHistory = 0 | src/appunti.rs:284 | - | |
| A84 | 24 entries; images XPRESS-Huffman compressed, ≤96 MB in total (oldest go), thumbnail ≤260 px; copying the same thing again moves it to the top | src/appunti.rs:219 | - | |
| A85 | Turning history off clears it and hides the tab; copied images are still read for screenshot detection | src/appunti.rs:123 | - | weak: read no more than the screenshot alert needs |
| A86 | Tiles 120.5×133 r17, 4 visible, pop 55 ms apart; text preview 7 lines ×150 chars, ≤24 chars 14 px centred else 11 px; image whole, footer "W × H", text "now"/"N min ago" | src/pannelli.rs:1774 | - | |
| A87 | Click a tile to copy it back: dark cover with popping green tick "Copied" for 1.4 s; hover x removes | src/pannelli.rs:1847 | - | |
| A88 | Header "Clipboard · click to copy again", trash clears; wheel one tile, 56×3 scrollbar when >4 | src/main.rs:2177 | - | weak: fractional-scroll bug; no undo on clear |
| A89 | Empty: "Nothing yet / What you copy shows up here. Kept in memory only, never on disk", or "Clipboard is off / Turn it on in Settings" | src/pannelli.rs:1778 | - | |
| A90 | Copy text: "Aa" button inside the Snip tile, or hotkey; panel closes (320 ms) and stays closed while selecting; a pinned panel reopens after | src/main.rs:789 | - | |
| A91 | All monitors frozen and darkened to 115/256, crosshair; hint pill 40 high, Segoe UI 15 semibold, 56 px below the mouse monitor's top: "Draw a box around the text to copy · Esc to cancel" | src/testo.rs:204 | - | |
| A92 | Box in any direction, bright inside with 2 px accent frame, no flicker; under 8×8 px = click; Esc, right click or losing focus cancels | src/testo.rs:171 | - | |
| A93 | Windows OCR with user languages, on device: 2× upscale if it fits and ≤2 MP, 24 px margin of corner colour, zh/ja spaces removed, CRLF lines; nothing saved or sent | src/testo.rs:64 | - | |
| A94 | Result is copied (into history too): "Text copied" alert with preview, click opens Clipboard; "No text found · Try a wider box"; switch hides button and hotkey | src/testo.rs:47 | - | |
| A95 | "Windows can't read text yet · A language is missing: click to add it": the click runs explorer /select on ms-settings:regionlanguage, so Settings likely never opens | src/testo.rs:56 | - | weak: open the URI with ShellExecute |
| A96 | Every 180 ms: foreground covering its monitor on the notch's screen (not desktop, taskbar, Alt-Tab, maximised titled window) slides the notch up 64 px (spring .30/1, back .42/.84) | src/main.rs:575 | - | weak: reappears over full-screen video when focus moves to another screen |
| A97 | Game = Game Bar list (GameConfigStore) or \steamapps\common\ (not wallpaper_engine); unreadable process = game; anything else is video | src/gioco.rs:53 | - | |
| A98 | In games only agents, game, temp, quota, battery, copy text, controller, mic on/off and screenshot drop down (plus toasts and timer), click-through, then leave | src/eventi.rs:117 | - | |
| A99 | Over a full-screen video alerts are clickable and touching one calls the notch; full-screen hotkey (default Ctrl+Alt+N, registered only then) calls it, taking and returning a captured mouse | src/main.rs:299 | - | |
| A100 | Called over a game while an agent asks, the hotkey shows its request card instead of the panel | src/main.rs:308 | - | |
| A101 | Over non-games, pushing the pointer to the top centre (y < top+3, ±180 dp, cursor shown, no button) for 3 ticks (~540 ms) calls the notch | src/schermi.rs:149 | - | |
| A102 | Press the Win key, then move onto the notch area: it takes focus (dummy key 0xE8) and gives it back | src/main.rs:1456 | - | |
| A103 | A called notch leaves after 4 idle ticks (~720 ms), on focus loss or Esc; in games no screen capture (dark glass), so no frame cost | src/main.rs:923 | - | |
| A104 | Game summary after ≥3 min full screen: name (Steam folder, ProductName or exe), "1 h 24 min · GPU max 71° · CPU max 82°"; click opens System; switch | src/gioco.rs:195 | - | |
| A105 | T3 Code chats read-only from ~/.t3/userdata/statev2.sqlite every 0.9 s when -shm changes, only while its engine PID lives (checked every 6 s): working, waiting, finished, error | src/t3.rs:392 | - | weak: private schema fails silently |
| A106 | Finished-unopened: last 12 h, max 8, not archived or sub-agent, until opened in T3 or from the notch; shown 3 s after finishing; a <20 s reply with T3 in front not announced | src/t3.rs:74 | - | |
| A107 | Terminal agents Claude Code, Codex, Gemini, Copilot, OpenCode, Kilo, Qwen: per-agent switch, off by default, adds hooks to their config (honours CLAUDE_CONFIG_DIR, CODEX_HOME, COPILOT_HOME, XDG) | src/attese.rs:79 | - | |
| A108 | Hooks: Claude/Codex PermissionRequest, UserPromptSubmit, Stop; Gemini Notification, Before/AfterAgent; Copilot notification, userPromptSubmitted, agentStop; Qwen; OpenCode/Kilo plugin (300 ms) | src/attese.rs:79 | - | |
| A109 | Hook edits are atomic with a *.prima-di-liquidnotch backup; unreadable files untouched, only own entries removed; exe path refreshed at start | src/attese.rs:149 | - | weak: uninstall leaves hooks; Beekeeper's uninstaller must remove them |
| A110 | Hook runs exe --agente name chiede/aspetta/fine, JSON on stdin (1.5 s, 32 MB), writes ticket attese\agent-hash[-input].json, then exits or waits for the answer | src/attese.rs:380 | - | weak: ticket keeps request text (≤2000) in plain file |
| A111 | Notch scans every 900 ms; wait over when session log grows (after 1.5 s), Codex log shows a result, a child runs ≥4 s, agent exits, a hook clears it, or no PID for 1 h | src/attese.rs:659 | - | |
| A112 | Antigravity (no hooks, on by default): console title "⚑ N need(s) you · Antigravity CLI · chat"; processes listed every 3.6 s, titles every 900 ms | src/attese.rs:848 | - | weak: fragile title format |
| A113 | A new request <60 s old raises "Waiting for your reply" unless that terminal (right Windows Terminal tab) is already in front | src/attese.rs:767 | - | |
| A114 | One bubble per agent with its logo (Claude, OpenAI, Gemini, Copilot, OpenCode, Kilo, Qwen, Cursor, Grok, Antigravity); else T3 app icon or terminal glyph | src/loghi.rs:4 | - | |
| A115 | Bubble states: working = 28% arc spinning (phase×1.1); waiting = breathing amber disc + ring, dark core, amber "?"; finished = still + green dot; error = red dot | src/pannelli.rs:382 | - | weak: done vs error by colour only |
| A116 | Bubble order: waiting, timer, downloads, notifications, finished, working (newest first), shelf; max 4, right side first while they fit, then left; "+N" overflow; no reshuffle near the pointer | src/animation.rs:1777 | - | |
| A117 | Hover a bubble: the pill shows the chat title (project only if tight) + "needs you · 4 min", elapsed "12 min", "finished" or "error" | src/pannelli.rs:441 | - | |
| A118 | Click a bubble: an answerable request reopens its card on top, else that chat opens; "+N" opens the list | src/main.rs:861 | - | |
| A119 | Open chat: t3code://threads/env/thread, codex://threads/id, or first ancestor window (never explorer) + right Windows Terminal tab via UIA by console title (renamed briefly if ambiguous) | src/attese.rs:941 | - | |
| A120 | Clicking a terminal wait clears its light only if the answer can't be detected otherwise (no session log) | src/attese.rs:946 | - | |
| A121 | Agent alerts "Finished · 12 min", "Stopped with an error", "Waiting for your reply": 36 px logo pops with check/x/? badge; click opens the chat | src/t3.rs:479 | - | |
| A122 | Notifications list puts agents first: waiting, finished unopened ("Gemini · Finished · 11 min"), working; logo, status or "Claude wants to run: …", duration; click opens chat | src/t3.rs:208 | - | |
| A123 | Waiting glow: amber (255,200,128; 255,122,0 on light backdrops) rim + halo on pill and bubbles, .72±.28 every 3.2 s for 30 s then steady; restarts per new wait; ×.35 with panel; switch | src/animation.rs:1683 | - | |
| A124 | Waiting rows drop under the unchanged pill, 34 each: 21 px logo, chat, amber "Claude needs you · 4 min" (after 60 s), hover caret, click opens; max 4 in 216 px, then "N more need you" | src/pannelli.rs:565 | - | |
| A125 | Rows spring .34/.9; width 236–440 (340–520 with a card); stay 12 s × user, restarted by a new waiter, held under the pointer | src/animation.rs:807 | - | weak: gone after 12 s, reopened only via bubble |
| A126 | One request card open at a time, its row moved to the top; never over a game; switch "Show what they ask" | src/animation.rs:838 | - | |
| A127 | Card: command/path in Consolas 11.5 on a r11 34% ink box, question 13 px; wraps at 72 cols (62 question), wide glyphs count 2, max 2000 chars, home folder as ~ | src/richiesta.rs:134 | - | |
| A128 | Card text: command (+"(outside the sandbox)"), "path writes N lines", "removes N, adds M", patch "file +a −b", lone URL, unknown tool name + all args, first question "and N more" | src/richiesta.rs:49 | - | |
| A129 | Allow is offered for Write, Edit and apply_patch while only the path and line counts are shown | src/richiesta.rs:70 | differs | show the full content/diff; if it can't all be shown, no Allow (read in chat) |
| A130 | Any tool with a "command" argument (MCP too) shows only it: tool name and other arguments hidden, Allow still offered | src/richiesta.rs:66 | differs | show tool name and every argument, or do not offer Allow |
| A131 | Hidden, bidi, zero-width or control chars become U+FFFD and block Allow; text too long for the card blocks Allow (Deny + "Read it all in the chat"); ExitPlanMode never allowable | src/richiesta.rs:225 | - | |
| A132 | Modes: view only (≤4 lines, click opens chat), Read, Allow (glass Deny + green Allow, 30 high), Choose (1–4 buttons 25 high, no Deny; multi-select or 2+ questions go to chat) | src/richiesta.rs:147 | - | |
| A133 | Buttons dim (.35) and inert for 0.6 s whenever a card appears or changes, so a click in flight can't approve | src/animation.rs:843 | - | |
| A134 | Answer is a plain file (ticket.risposta) that any process, even the asking agent, can write; the hook polls it every 120 ms | src/attese.rs:824 | differs | approvals go through Guardian with a per-request secret or protected pipe; no answer files |
| A135 | Claude Code: hook waits up to 12 h while Claude's own prompt stays open, first answer wins (cli, VS Code, T3); allow, deny "The user declined this request.", or chosen option | src/attese.rs:397 | - | weak: keeps waiting with the notch closed |
| A136 | Codex answering is opt-in: hook holds ≤25 s only if Codex isn't in front and the notch runs; hands back as soon as you return to Codex | src/attese.rs:409 | - | |
| A137 | T3 Code requests shown from its DB, answerable via the Claude hook; after answering, "waiting" hidden 2.5 s; other requests of that chat stay | src/attese.rs:805 | - | |
| A138 | Agent hotkey: to a waiting agent, else a finished unopened one, cycling on repeats; toast if none; no key or voice to Allow/Deny | src/main.rs:702 | - | weak: add voice allow/deny with read-back via Guardian |
| A139 | Global hotkeys, off by default, no auto-repeat: panel Ctrl/Win+Alt+N, notifications Ctrl+Alt+M or Win+Alt+J, copy text Ctrl+Alt+T or Win+Alt+C, mic Ctrl/Win+Alt+V, agent Ctrl/Win+Alt+A | src/scorciatoia.rs:9 | - | |
| A140 | A combination taken by another program is flagged "Already used by another program" in settings | src/scorciatoia.rs:60 | - | |
| A141 | Panel key toggles, unhides a hidden notch, unpins when closing a pinned panel; notifications key opens on the list and, if pinned, closes only the list | src/main.rs:299 | - | weak: no Esc or keyboard nav inside the panel |
| A142 | Mic key mutes/unmutes from anywhere, games too; toast "No microphone", or on/off toast when mic alerts are off | src/main.rs:713 | - | |
| A143 | Tray icon drawn in code 32×32: dark glass capsule, cyan dot, 3 bars, lit rim; tooltip "right-click for options"; re-added after Explorer restarts or language change | src/tray.rs:75 | - | |
| A144 | Menu (tray, or right click anywhere on the notch): Update to X (if any), Settings…, Show/Hide, Keep open ✓, Restart, Quit | src/tray.rs:233 | - | release UI state before TrackPopupMenu |
| A145 | Tray left click unhides and toggles Keep open; header pin does the same; saved, toast "Kept open" / "Closes by itself" | src/main.rs:2228 | - | |
| A146 | Hide removes the windows until Show; Alt+F4 ignored; Quit also closes settings | src/main.rs:2662 | - | |
| A147 | Restart starts itself with --restart, retrying the single-instance mutex for 10 s | src/tray.rs:51 | - | |
| A148 | Single instance (local mutex); launching again opens the running one's settings | src/main.rs:2727 | - | |
| A149 | Start with Windows: HKCU Run value with the quoted exe; off by default; the switch shows what the registry says | src/config.rs:173 | - | |
| A150 | config.json written tmp + fsync + rename with .prima backup; damaged file kept as .rotto and backup loaded; unknown values reset one by one; values clamped | src/config.rs:50 | - | |
| A151 | Defaults: floating pill, dark glass, hover, GPU+CPU+weather, no hotkeys but full-screen Ctrl+Alt+N, lyrics and screenshot-visible off, answering on, Codex off, alarms 85/90 | src/state.rs:319 | - | trap: enum defaults say notch/clear; AppConfig wins |
| A152 | Settings opens from header gear, tray/right-click menu, relaunch and the empty Home card (which lands on General, not Pill) | src/main.rs:1833 | - | opens Beekeeper's web settings; deep-link the right page |
| A153 | Settings window: native 860×612, bg (21,23,31), dark caption, 204 px sidebar with 8 pages, rows 60, eased toggles, page slides in, 1 s refresh, on the notch's screen | src/finestra.rs:1525 | differs | Beekeeper uses its own web settings page |
| A154 | Search: Ctrl+F or just type; ignores accents, every word must match, results are live rows; Esc clears, then closes | src/finestra.rs:482 | differs | Beekeeper uses its own web settings page |
| A155 | Keyboard use: Tab/Shift+Tab, arrows, Enter/Space with focus ring, 72 px smooth wheel scroll | src/finestra.rs:1372 | differs | Beekeeper uses its own web settings page |
| A156 | Welcome on first run: pill logo, "Welcome to LiquidNotch", cards Hover / Drag files / Right-click, language, autostart, weather, amount, "Get started" | src/finestra.rs:1209 | differs | Beekeeper has its own onboarding and web settings page |
| A157 | Option Language: Automatic / English / Italiano | src/finestra.rs:203 | - | web settings page; add Hindi |
| A158 | Option Start with Windows | src/finestra.rs:207 | - | web settings page |
| A159 | Option How much to show: Essential (Home, Controls, Media; no track, download, key, screenshot, greeting alerts; no clipboard, recap, copy text, shelf bubble), Everything, Custom | src/state.rs:253 | - | web settings page; Custom keeps own picks |
| A160 | Option How it opens: Hover or Click only | src/finestra.rs:230 | - | web settings page |
| A161 | Options shortcuts (None or 2 combos) for panel, notifications, copy text, microphone, agents; conflicts shown | src/finestra.rs:232 | - | web settings page |
| A162 | Options Clock 24/12 h, Temperatures °C/°F, weather city Choose/Change | src/finestra.rs:254 | - | web settings page |
| A163 | Options Appearance: Pill/Notch, Dark/Clear glass, pill and panel size 80–150% step 5 (panel previews 1.6 s), display Main/Second/Follow mouse, visible in screenshots | src/finestra.rs:262 | - | web settings page |
| A164 | Options Pill page: live preview; up to 4 of 12 items in order; while music plays Track or My picks; quotas Left/Used; agent in pill Automatic or one | src/finestra.rs:277 | - | web settings page |
| A165 | Options bubbles: agents, finished agents (needs agents), timer, downloads, shelf, unread notifications | src/finestra.rs:295 | - | web settings page |
| A166 | Options Panel page: tabs Home, Media, System, Timer, Shelf, Clipboard, AI agents; second slider Mic/Brightness; copy text; lyrics | src/finestra.rs:317 | - | web settings page |
| A167 | Options Alerts: notification banners, duration; live activities + tracks, devices, downloads, mic & Caps Lock, privacy, screenshots, greeting; battery (laptops) | src/finestra.rs:337 | - | web settings page |
| A168 | Options agents: T3 Code, quota almost reached, glow when it needs you, show what they ask, answer from notch, Codex too, terminal agent switches + Antigravity | src/finestra.rs:362 | - | web settings page |
| A169 | Options Games: hide in full screen, call by shortcut, call by mouse, game recap, GPU and CPU alarm steppers (off, 60–100 by 5) | src/finestra.rs:402 | - | web settings page |
| A170 | Options Performance: Smooth/Power saver (Automatic on laptops), live glass, animations, its own live CPU % and MB | src/finestra.rs:422 | - | web settings page |
| A171 | About page: version and update rows, daily update check switch, privacy line naming the sites, data folder, credits and licences | src/finestra.rs:447 | differs | Beekeeper's own About and updater; keep the privacy line and licences |
| A172 | Reset everything needs a second press within 3.5 s ("Sure?"); keeps autostart | src/finestra.rs:1334 | - | web settings page |
| A173 | Self-update: daily GitHub check, download checked by size and SHA-256 from the same server, swap exe, relaunch, roll back if not alive in 45 s | src/aggiorna.rs:390 | differs | Beekeeper uses its own updater |
| A174 | UI in English and Italian (Italian strings are keys); Automatic = Italian if Windows UI language is Italian, else English; decimal comma, app names and dates follow | src/lingua.rs:19 | - | Beekeeper adds Hindi (B2) |
<!-- rows-a -->

## tools: Home, Controls, Media, System, Programs, Timer, Downloads, weather, AI limits

| # | What | Original | State | Notes |
| --- | --- | --- | --- | --- |
| T1 | Pill picks: 12 items (GPU/CPU temp and load, RAM, VRAM, GPU watts, network, weather, date, AI agent, battery), max 4 in his order; default GPU temp, CPU temp, weather; toggling appends or removes | src/voci.rs:30 | - | |
| T2 | Pick look: label (GPU, CPU, RAM) 10px white 62%, value 14.5px w650 white 97%, 4px apart; picks 11px apart; 1x15px divider (white 22%) after the 15px clock; 17px side margins | src/voci.rs:122 | - | |
| T3 | Temperature tint (°C): 36 (196,220,240), 52 (226,232,234), 64 (240,218,176), 74 (244,182,128), 84+ (246,128,114), interpolated; CPU uses t-8; lifted to max channel 215 plus 12% white | src/theme.rs:74 | - | |
| T4 | RAM, VRAM and load percentages turn orange (255,200,128) from 90% | src/voci.rs:195 | - | |
| T5 | GPU temp and GPU load picked side by side share one label ("GPU 52° 34%", 7px gap); CPU the same | src/voci.rs:251 | - | |
| T6 | Network pick: ↓48 ↑6, arrow icons 10px at 62%, whole Mb/s, no unit | src/voci.rs:228 | - | |
| T7 | GPU watts pick: "118" with a small "W" 2px after | src/voci.rs:227 | - | |
| T8 | Weather pick: tinted icon (sun 255,226,156; night moon 206,200,255; else 235,240,255) + temp; without weather (no city, never fetched) RAM shows instead, unless already picked | src/voci.rs:251 | - | |
| T9 | Date pick "Sun 27 Dec", 13px white 80% | src/voci.rs:237 | - | |
| T10 | CPU temp pick without a sensor shows CPU load under the CPU label, only once if CPU load is picked too | src/voci.rs:251 | - | |
| T11 | Picks with nothing to show leave no gap: GPU, VRAM, watts without NVIDIA; agent with none; battery on desktops; weather or date not ready | src/voci.rs:74 | - | |
| T12 | Pill width fits its content, 120-512px; when too wide, trailing non-agent picks are dropped; re-measured only when text, dots or bars change | src/voci.rs:306 | - | |
| T13 | AI pick per agent: 23px double ring (outer session, inner week; radii .445w and .27w, stroke .105w, track white 17%) + session %, tinted from 80% used; name shown only with 2+ | src/voci.rs:200 | - | |
| T14 | Agents shown: the starred one if set; else up to 3 in use now (working in T3 Code, or finished under 10 min ago); else the one with most session use | src/voci.rs:161 | - | |
| T15 | Battery pick: icon by level (low to 20%, medium to 60, high to 90, full; charging bolt) + %; icon green while charging, icon and % orange at 20% or less | src/batteria.rs:21 | - | |
| T16 | Music playing ("Track" mode, default): pill shows cover, title, artist or lyric, EQ, clock and the picks that fit 108px at 0.76 scale; "My picks" keeps picks plus EQ bars; pause reverts | src/pannelli.rs:250 | - | |
| T17 | Mic (orange) and camera (green) dots in the pill: r3.2 dot in a r5.6 halo at 22%, 11px apart, spring pop in and out (.34s, damping .6) | src/pannelli.rs:348 | - | also A59 |
| T18 | Panel header: GPU and CPU temps stacked, 12px, tinted; "--" without NVIDIA, CPU load % without a CPU sensor | src/pannelli.rs:889 | - | |
| T19 | Stats every 1.5s even when closed: CPU (GetSystemTimes), RAM (GlobalMemoryStatusEx); 32 samples of history for the graphs | src/monitors.rs:664 | - | |
| T20 | GPU temp, load, watts, VRAM from NVML device 0, no processes; else nvidia-smi every 3s (never retried if missing); name shortened ("RTX 5070") | src/monitors.rs:111 | - | fix: NVIDIA only; also read AMD and Intel GPUs |
| T21 | CPU temp from MSI Afterburner shared memory MAHMSharedMemory ("CPU temperature"), only if updated within 30s and 0-130°; else CPU load everywhere | src/monitors.rs:588 | - | |
| T22 | Network Mb/s from GetIfTable2, up hardware NICs only (no loopback, tunnel, filter); free space of fixed disks every 30s | src/monitors.rs:354 | - | |
| T23 | °F and 12-hour settings apply everywhere: temps, header, forecast hours ("2 PM"), clock, timer "ends at" | src/lingua.rs:66 | - | |
| T24 | Home tab (first; the panel reopens on it): one card per pick, max 4, equal width, 10px gap, radius 20, 166px tall (106px with the song strip); cards enter one after another, rising 6px | src/casa.rs:184 | - | |
| T25 | Temp and load picks of one chip share one card; unavailable picks are skipped | src/casa.rs:45 | - | |
| T26 | Card: 16px icon + 12.5px name (80%), value 36px (26 with song) with small unit, 11.5px subline; bottom graph (tall) or 5px bar (short); glass lifts on hover if clickable | src/casa.rs:213 | - | |
| T27 | GPU card: temp, "Load 37%" (+ " · 118 W" if watts not picked and it fits), 57px load graph, or load bar when short | src/casa.rs:92 | - | |
| T28 | CPU card: temp + "Load 23%" + graph; without a sensor the load is the big value over "CPU load" | src/casa.rs:99 | - | |
| T29 | RAM card "44%", "14.2 of 32 GB", bar; VRAM card the same from GPU memory | src/casa.rs:110 | - | |
| T30 | Watts card "118 W", GPU name, watt graph; Network card: down Mb/s big (1 decimal under 10), "↑ 6.0 Mb/s", graph | src/casa.rs:123 | - | |
| T31 | Weather card: temp, description, 38px icon at right, today's min-max bar with a white dot (r4.2) at the current temp | src/casa.rs:128 | - | |
| T32 | Weather card without data: "Choose a city" button (opens the city dialog) or "No weather" when offline | src/casa.rs:139 | - | |
| T33 | Date card: day number big, "Sun · Dec" below | src/casa.rs:140 | - | |
| T34 | AI card, one agent: name, 84px double ring, rolling % "left" or "used", "resets in 2 h 50 min" with model group; compact sizes 48-54px when short | src/casa.rs:308 | - | |
| T35 | AI card, several agents: "AI agents", one row each with gradient double ring, short name and % | src/casa.rs:273 | - | |
| T36 | Battery card: %, "Charging" or "On battery", bar, green or orange tint | src/casa.rs:166 | - | |
| T37 | Card click: stats open System, AI opens Agents, weather opens the forecast; date and battery do nothing; only if that tab is enabled | src/casa.rs:63 | - | |
| T38 | No picks: star tile "Choose what goes here / Settings, Pill" opens settings | src/casa.rs:368 | - | fix: open the Pill page (original opens General) |
| T39 | Song strip (50px) under the cards when a titled session exists: 34px cover, title, lyric in accent or artist, EQ, prev/play/next; left part opens Media | src/casa.rs:348 | - | |
| T40 | Rolling digits (cards, timer, clock): only changed characters move min(0.95×size,13)px, up if rising; old fades 1-2.1p, new 1.7p-0.5; spring .42/.78; no roll on first show | src/pannelli.rs:166 | - | |
| T41 | Controls layout: left 226px column of 48px rows at 59px pitch (volume, mic or brightness, output); right 2x3 tiles 48px: Mic, Night light, Quiet, Stay awake, Snip, Programs | src/pannelli.rs:982 | - | |
| T42 | Tile: glass radius 16, filled accent 24% when on, 21px icon, name 12px, state 10.5px; hover +1.2%, press -3.5%, staggered entry from 88% | src/pannelli.rs:1079 | - | |
| T43 | Toggle icon gestures: moon rotates in, quiet bell wiggles, awake eye dips, mic pops, snip shrinks on press (switch spring .32/.78 on, .24/1.0 off) | src/pannelli.rs:1079 | - | |
| T44 | Volume slider: click or drag sets master volume (unmutes), value 0-100; left 42px toggles mute; icon muted slash, under 34% none, under 67% low, else high | src/pannelli.rs:997 | - | |
| T45 | Thick slider: radius min(16,.36h), fill inset 4px accent 30% with a 3px grip; the number flips to the grip's other side when they meet | src/pannelli.rs:208 | - | |
| T46 | Sliders stretch past the ends like rubber (9×(1-e^(-x/45))px, max 9), thinning; swell 1.5px while held; drag spring .16/1.0, release .42/.5, value spring k480 c34 | src/main.rs:1250 | - | |
| T47 | Slider drags capture the mouse; losing capture snaps back; values apply live while dragging | src/main.rs:2122 | - | |
| T48 | Second slider is mic level (default): drag sets it (unmutes), 0 and slashed icon when muted or absent; no mute zone here | src/pannelli.rs:1017 | - | |
| T49 | A setting swaps it for brightness (sun-dim icon under 50%) of the notch's monitor; wheel over that card steps brightness ±4% | src/pannelli.rs:1008 | - | |
| T50 | DDC/CI only while the brightness slider is chosen; writes at most every 45ms, re-read every 15s, reopened after sleep, follows the notch between screens | src/brightness.rs:106 | - | fix: read before first write (can jump to 54%); say unsupported, not a fake 85% |
| T51 | Output tile: icon from name (monitor, controller, speaker, headphones), short name, "Audio output"; click makes the next device default (all 3 roles) | src/pannelli.rs:1029 | - | |
| T52 | Device names: "Speakers (PRO X 2)" becomes "PRO X 2", else the part before the brackets; strips " Wireless Controller", " High Definition Audio", " Audio" | src/audio.rs:141 | - | |
| T53 | Round r16 button on the output tile swaps Controls for the mixer (14px slide + crossfade, spring .32/.75 open, .26/1 close); X closes; stays open after collapse | src/pannelli.rs:946 | - | |
| T54 | Mixer "Output": first 3 active devices, 34px rows with icon, name and tick; click switches; toast "Output: X"; an output-change alert also opens the mixer | src/pannelli.rs:1107 | - | fix: show all devices |
| T55 | Mixer mic slider (36px) under the devices; its left 34px mutes the mic | src/pannelli.rs:1123 | - | |
| T56 | Mixer "Apps": 3 rows (sounding first; no system sounds, not itself): app icon mutes (dims), bar sets its volume (unmutes), %; empty "No app is playing" | src/pannelli.rs:1142 | - | fix: show all apps |
| T57 | Mixer app name (↗ on hover) brings that app's window forward (or one of the same exe) and closes the panel | src/finestre.rs:208 | - | |
| T58 | Core Audio: default-device changes seen every 2.5s, app sessions every 650ms, levels every 33ms while sounding else 120ms | src/audio.rs:542 | - | |
| T59 | Mic tile state "None", "Off", the app using it, or "On"; lit when on; click (or hotkey, off by default) toggles mute, toast "Microphone muted" or "Microphone on" | src/pannelli.rs:1046 | - | |
| T60 | Night light tile: state read every 1.5s from the CloudStore blob (On, Off, Open); click rewrites it (instant); unknown format opens ms-settings:nightlight | src/notturna.rs:49 | - | |
| T61 | Quiet tile "No alerts" or "Alerts on": mutes banners, waiting glow and alerts except temperature, mic and Caps Lock; also in Notifications; forgotten on restart | src/animation.rs:978 | - | fix: persist; consider Windows Do Not Disturb; also A41 |
| T62 | Stay awake tile "Always" or "Off": SetThreadExecutionState(0x80000003) keeps screen and PC awake while the app runs | src/monitors.rs:921 | - | fix: persist across restarts |
| T63 | Snip tile: closes the panel, opens ms-screenclip:, toast "Screen capture"; its round "Aa" button is copy text (area a) | src/main.rs:2050 | - | |
| T64 | Programs tile opens the process list (temperature alerts too); the list's top-right button opens Task Manager, toast "Task Manager" | src/main.rs:2059 | - | |
| T65 | Wheel anywhere on the notch, closed too, steps volume ±4% (fractional touchpad steps, up unmutes), cancels hover-open; Timer, Shelf, lists scroll instead | src/main.rs:2146 | - | |
| T66 | Closed-notch volume HUD 300x42 for 1.85s: speaker icon, 8px white bar, "62%"; also for changes made outside the notch | src/pannelli.rs:539 | - | also A67 |
| T67 | Brightness HUD: same bar with sun icon, 1.85s, only for changes made from the notch | src/pannelli.rs:545 | - | also A67 |
| T68 | Action toast when closed, 2.1s: green check and text ("Output: X", "Microphone muted", "Timer started", "+1 min added") | src/pannelli.rs:550 | - | also A68 |
| T69 | Mic and camera in use from the registry ConsentStore every 2s; entries older than boot and itself ignored; shows the app's name | src/eventi.rs:578 | - | also A58 |
| T70 | "Is using the microphone/camera" alert (2.4s, orange/green): click brings that app forward; no window: ms-settings:privacy-microphone or -webcam | src/finestre.rs:214 | - | also A58 |
| T71 | Media from the current Windows media session (SMTC), polled every 250ms, commands applied at once; manager retried every 5s | src/media.rs:290 | - | |
| T72 | Player names normalised (Spotify, Brave, Chrome, Edge, Firefox, Apple Music, TIDAL, VLC, foobar2000, Discord), else the exe stem | src/media.rs:35 | - | |
| T73 | Cover: thumbnail up to 8MB, 4 tries after a track change, centre-cropped square 160px; none: accent 35% square with a music note | src/media.rs:102 | - | fix: keep retrying slow thumbnails (gives up after 1s) |
| T74 | Cover colour: 24 hue bins of vivid pixels (sat 22%+), weight sat² and mid brightness; clamp sat .55-.90, value .68-.95; fallback (56,189,248) | src/media.rs:201 | - | |
| T75 | Accent (cover colour) tints EQ, lyrics, player label and glass, spring-blended, lifted to max channel 215 | src/animation.rs:1445 | - | |
| T76 | Media tab: 84px cover r19, 5-layer soft shadow, shrinks to 92% paused (spring .32/.72); title 19px, artist 13.5px, lyric or player name, EQ 26px at right | src/pannelli.rs:1177 | - | |
| T77 | Nothing playing: "Nothing playing / Play something and it shows up here" | src/pannelli.rs:1201 | - | |
| T78 | Cover/title click (dims, ↗) closes the panel and shows the player: window titled with the track, else that browser tab (UI Automation, 900ms), else app window, else relaunch | src/finestre.rs:194 | - | |
| T79 | Seek bar 6px (10 on hover) with "m:ss" and "-m:ss"; drag previews, seeks on release; clickable only if the session can seek | src/pannelli.rs:1212 | - | |
| T80 | Position counted between player reports (report age added), resync if off by >0.45s; bar eases 25% a frame, jumps if off by >18% | src/media.rs:266 | - | |
| T81 | Prev/play/next 27/34/27px, 62px apart, hover disc; play-pause morphs by scale and fade; skip icons nudge 4px on press | src/pannelli.rs:1261 | - | |
| T82 | Media bottom row: mute icon + 92px volume slider (rubber band) left; output icon + name right, click cycles output | src/pannelli.rs:1234 | - | |
| T83 | EQ: 5 bars 2.8px, 2.4 gap, band order 2,0,4,1,3; driven by live stereo peaks (attack 26/s, decay 8.5-12.5/s) with a gentle wave while playing | src/audio.rs:468 | - | |
| T84 | Lyrics, off by default: lrclib.net by title+artist once stable (2 reads, 700ms apart), synced only, duration ±4s; 10s timeout, retry in 20s; memory only | src/parole.rs:101 | - | |
| T85 | Lyric line in accent, 0.30s early, hidden in gaps; shown under title in pill, Media and Home; the music pill widens by 84px | src/parole.rs:39 | - | |
| T86 | Lyric search cleans titles: (Official Video), [HD], remaster tags, " - Topic", VEVO; "Artist - Song" split | src/parole.rs:48 | - | fix: Song - From Film gets swapped; try both orders |
| T87 | System: four rings r25 3px around icons: CPU %, GPU %, RAM "14 GB", VRAM "4.8 GB"; orange above 90% except GPU | src/pannelli.rs:1281 | - | |
| T88 | Network card 138x68: "↓ 48.0 Mb ↑ 6.0 Mb" over a filled history graph (no decimals from 100) | src/pannelli.rs:1305 | - | |
| T89 | Temps card 122px: GPU and CPU temps; "118 W · C: 412 GB" free, fixed disks taking turns every 4s | src/pannelli.rs:1323 | - | |
| T90 | Top-CPU card 138px: app icon, name, "6.4% CPU", caret, never a protected process; click opens Programs | src/pannelli.rs:1341 | - | |
| T91 | Small weather card: icon, temp, "1° / 9°"; click opens forecast; without data "Choose a city" or "No weather" | src/pannelli.rs:1361 | - | |
| T92 | Graphs: smooth bezier, 1.6px line at 90%, 16% accent fill, auto-scale with a minimum ceiling, clipped to the card corners | src/pannelli.rs:1504 | - | |
| T93 | Programs page slides 14px over System (spring .36/.95): back, CPU/RAM switch (thumb spring .30/.8), Task Manager button; resets on collapse | src/pannelli.rs:1384 | - | |
| T94 | 4 rows 32px (pitch 35.5): icon, name, 130px bar relative to the top (floor 4% CPU), "31%", "6.4%" or "1.3 GB"; "One moment…" while sampling | src/pannelli.rs:1409 | - | |
| T95 | Friendly names: msedgewebview2 Edge WebView, msmpeng Antivirus, dwm Windows graphics, explorer File Explorer, else app name or capitalised exe | src/pannelli.rs:74 | - | |
| T96 | Click a row's name, if it has a window (↗ on hover): bring it forward and close the panel; failing, toast "X has no open windows" | src/main.rs:1853 | - | |
| T97 | Close: WM_CLOSE to its top windows, "Closing…" 3s, then red "Force" (TerminateProcess, exe re-checked); no window: Force at once; forgotten after 25s | src/processi.rs:217 | - | fix: no Force while a save prompt is up; confirm |
| T98 | Never closable: Windows core processes, explorer, dwm, antivirus, audio, itself; button reads "Windows" or "that's me" | src/processi.rs:48 | - | |
| T99 | NtQuerySystemInformation, grouped by exe name, CPU over all cores smoothed .55, every 1.4s (first 350ms), only while System is visible | src/processi.rs:120 | - | fix: closing one python must not close every python |
| T100 | Forecast page: back, "City · 6°, Clear", "Change city" pill; "Forecast on its way…" until data | src/pannelli.rs:1458 | - | |
| T101 | Next hours in one 70px card: 8 entries 2h apart from the next hour (time, icon, temp) | src/pannelli.rs:1477 | - | |
| T102 | Next 5 days from tomorrow: 62px cards, weekday, icon, "min° / max°", entering one by one | src/pannelli.rs:1489 | - | |
| T103 | WMO code to 14 descriptions (Clear, Fog, Drizzle, Rain, Snow, Showers, Thunderstorm...) and sun, moon, cloud icons | src/monitors.rs:436 | - | |
| T104 | Open-Meteo current, hourly, daily (6 days, timezone auto), 7s timeout; refresh 15 min, retry 60s, at once on city change; old data kept offline | src/monitors.rs:459 | - | fix: mark stale data; show feels-like and humidity |
| T105 | City dialog "Weather city": Save/Cancel, "Searching...", "City not found: try the full name", "Can't connect, try again"; first geocoding hit saved | src/luogo.rs:161 | - | fix: choose among same-named cities |
| T106 | Timer ring r73, 3px, accent: running or paused it drains (time left); ready it shows the minutes as a share of an hour (spring .45/.86) | src/pannelli.rs:1541 | - | |
| T107 | Not running, the ring is a knob (26px band): one turn 60 min, 1-min steps to 30 then 5, stops at both ends; 12 dots and a glowing head that grows on hover | src/animation.rs:248 | - | fix: do not silently overwrite a paused countdown |
| T108 | Ring centre "19:47" or "1:25:00" rolling (31px, 25 over an hour); under it the label, "running", "paused" or "ready" | src/pannelli.rs:1565 | - | |
| T109 | Play/pause (r24, accent) and reset (icon spins on press); 5/15/25 min presets (current one lit); +1 min adds a minute, max 24h | src/pannelli.rs:1569 | - | fix: a preset must not silently kill a running timer |
| T110 | Duration drum 1-30 then 5-min steps to 180: 3D wheel with ruler ticks and accent line; top/bottom halves step (spring .34/.80); dimmed and locked while running | src/pannelli.rs:1604 | - | |
| T111 | Wheel anywhere on the Timer tab turns the duration, not the volume | src/main.rs:2186 | - | |
| T112 | Click field "Type: 20 pizza, or 18:30 call": takes keyboard focus, returns it after; live preview "20:00 · ends at 22:07", caret, end of long text shown; panel stays open, closes 900ms after if pointer is away | src/pannelli.rs:1650 | - | |
| T113 | Parser: bare number is minutes; 1h30, 1,5 ore, 90s; 18:30, 18.30, 6pm, "at/alle 18" (past is tomorrow); drops in/for/per/tra; label 40 chars | src/timer.rs:151 | - | fix: Hindi and Hinglish (5 baje, 1 ghanta, number words) |
| T114 | Enter starts with its label; unreadable text shakes ±6px "Minutes or a time first"; Esc, outside click or leaving the tab cancels; Ctrl+Backspace word; 60 chars | src/main.rs:748 | - | |
| T115 | Countdown keeps fractions (no drift), catches up after sleep and finishes once; one timer, not persisted | src/timer.rs:190 | - | fix: survive restarts; allow several timers |
| T116 | Time up: one MessageBeep; closed notch shows a pulsing timer icon "Timer finished" or "pizza · time's up", 3.5s (7s with label) | src/pannelli.rs:554 | - | fix: ring until dismissed, show with panel open; also A66 (no swing without a banner) |
| T117 | Running timer bubble beside the pill: draining ring + minutes left ("2h" past 99 min); hover: label and clock; click opens Timer | src/pannelli.rs:369 | - | |
| T118 | Downloads: .crdownload .part .partial .download .opdownload .aria2 .!ut files in Downloads, read each 1s; shown once growing 1.9s, gone after 8s idle | src/eventi.rs:382 | - | |
| T119 | Download bubble: accent ring with a 28% arc spinning (about 2.9 rad/s), down arrow, count badge when 2+ | src/pannelli.rs:377 | - | |
| T120 | Hover: final file name (from the browser's temp name, else "Downloading") with "420 MB · 3 MB/s"; several: "2 downloads in progress" | src/pannelli.rs:455 | - | |
| T121 | Bubble click: original opens the notification list, although its README says it finds the file | src/main.rs:890 | - | fix: show the file in Explorer |
| T122 | Finished (new non-empty file with Mark-of-the-Web): "name, Downloaded · 420 MB", ring closes to a green check, 4.5s; click selects it in Explorer, never runs it | src/eventi.rs:459 | - | also A56 |
| T123 | Agents tab (only with data): up to 3 cards across, 166px: logo, name, model group, star, session and week rings r27 "56% left", "5 hours"/"Week", reset "2 h 50 min" or "unused" | src/pannelli.rs:1697 | - | |
| T124 | More than 3 agents (max 6): 78px cards in two rows with a thin bar per window | src/pannelli.rs:1726 | - | |
| T125 | Card click pins that agent in the pill (filled star), again returns to automatic; a full pill gives up its last pick | src/voci.rs:143 | - | |
| T126 | Agents empty state: "Nothing yet / Limits show up once you use an agent in T3 Code" | src/pannelli.rs:1699 | - | |
| T127 | Ring colour by use: green (140,224,186) 0, (206,228,170) 45, yellow 65, (255,184,122) 82, coral 96, as a gradient along the arc; shows "left" (default) or "used" | src/voci.rs:177 | - | |
| T128 | Limits from T3 Code ~/.t3/caches/*.json: windows and reset times, Antigravity "Gemini" and "Claude + GPT" groups, 2 windows each; checked every 5s | src/agenti.rs:166 | - | |
| T129 | Without T3 or if 10 min stale: ~/.claude.json cachedUsageUtilization and the last 512KB of recent Codex logs; older than 7 days ignored; no tokens, no network | src/agenti.rs:315 | - | |
| T130 | Past its reset a window reads 0% used; a spent week (99.5%+) replaces the session number | src/agenti.rs:93 | - | |
| T131 | Alert at 90% used, once per window, silent on first read: "Claude: 10% left", "5 hours · resets in 2 h"; click opens Agents | src/agenti.rs:366 | - | also A63 |
| T132 | Agent logos (Claude, Antigravity, OpenAI/Codex, Gemini, Copilot, OpenCode, Kilo, Qwen, Cursor, Grok) matched by name | src/loghi.rs:4 | - | |
| T133 | App icons (mixer, programs, top card): the exe's shell icon, 64px, loaded off the UI thread, 256 cached; meanwhile a rounded square (90,90,110) with a white symbol | src/renderer.rs:499 | - | |
<!-- rows-tools -->

## tools2: window, glass, shader, backdrop, pill, bubbles, panel, motion, screens, voice

| # | What | Original | State | Notes |
| --- | --- | --- | --- | --- |
<!-- rows-tools2 -->

## Beyond LiquidNotch

| # | What | Owner | State | Notes |
| --- | --- | --- | --- | --- |
| B1 | The glass swells, glows and ripples with his voice, shows the words live, then the answer | tools2 | - | |
| B2 | Every panel action also by voice in English, Hindi and Hinglish | a, tools | - | |
| B3 | Lower idle CPU and faster to open than the original | tools2 | - | measure both |
| B4 | Right on mixed-DPI and several screens | tools2 | - | |
| B5 | Weak spots found in the original fixed | all | - | list each in Notes |
