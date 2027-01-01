# Windows test of hive-all 8c0b8a1: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/53167367412

- install: success
- typecheck: success
- unit: failure
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 4129 ms
-	949	209	300	300	149	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1365	148	148	100	125	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	627	199	199	100	139	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	956	-66	300	300	156	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	499	220	220	100	160	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1207	207	300	300	147	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1169	209	300	300	149	screenshot	Take a screenshot	D:\a\_temp\bench\said\16.wav
-	1000	180	180	80	140	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 149 and 160 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 4718 ms
wake: 79 ms of audio after the phrase, then 46 ms of work
125	-	-	-	-	424	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 53 ms of work
392	783	178	311	311	279	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 56 ms of work
395	738	184	184	111	286	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 57 ms of work
396	852	190	190	91	343	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 55 ms of work
394	844	103	103	91	290	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 190 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 290 and 343 ms
installer exit 0
installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
took over the old notes
starts at sign-in
uninstalled
cold start ms: setup 1240, ready 1417 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 50 | 25 | 29 | 25 | 27 | 100 |
| listening | 164 | 66 | 77 | 58 | 61 | 300 |
| silence waited | 295 | 287 | 276 | 226 | 262 | - |
| recognition | 11 | 78 | 38 | 90 | 68 | - |
| action | 64 | 14 | 13 | 8 | 8 | - |
| last word to action | 481 | 411 | 363 | 340 | 371 | 150 |
over the limit: ready 1417 > 1000
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped notch=skipped installed=skipped latency=skipped listenbench=skipped
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped notch=skipped installed=skipped latency=skipped listenbench=skipped
notch idle: 46.875ms of processor time in 4 s (debug)
Compiling windows-numerics v0.3.1
   Compiling beekeeper-core v0.1.0 (D:\a\beekeeper-ci\beekeeper-ci\native\crates\beekeeper-core)
   Compiling bitflags v2.13.2
   Compiling windows v0.62.2
   Compiling png v0.18.1
   Compiling beekeeper-notch v0.1.0 (D:\a\beekeeper-ci\beekeeper-ci\native\crates\beekeeper-notch)
    Finished `release` profile [optimized] target(s) in 1m 37s
     Running unittests src\lib.rs (target\release\build\beekeeper-notch/dfbb49c3c7abba0f\out\beekeeper_notch-dfbb49c3c7abba0f.exe)

running 75 tests
test agenti::tests::rimasto_come_in_t3 ... ok
test agenti::tests::settimana_finita_vince_sulla_sessione ... ok
test animation::tests::buoyant_spring_overshoots_and_converges ... ok
test animation::tests::i_numeri_scorrono_dalla_parte_giusta ... ok
test animation::tests::col_mouse_vicino_le_bolle_non_cambiano_posto ... ok
test animation::tests::in_gioco_scende_solo_per_gli_avvisi ... ok
test animation::tests::l_anello_si_gira_come_una_manopola ... ok
test animation::tests::il_bordo_resta_acceso_finche_non_si_risponde ... ok
test animation::tests::le_bolle_scelgono_cosa_mostrare ... ok
test animation::tests::chi_aspetta_non_copre_la_pillola ... ok
test animation::tests::la_notifica_di_t3_non_copre_l_avviso ... ok
test animation::tests::le_richieste_ci_stanno_sempre_nel_vetro ... ok
test animation::tests::motion_state_settles_at_idle ... ok
test animation::tests::ogni_monitor_si_muove_uguale ... ok
test animation::tests::selettore_dei_minuti ... ok
test animation::tests::si_richiude_senza_rimbalzo ... ok
test animation::tests::ogni_agente_che_aspetta_ha_la_sua_riga ... ok
test animation::tests::le_bolle_stanno_sempre_dentro_lo_spazio ... ok
test appunti::tests::anteprima_pulita ... ok
test backdrop::tests::blur_spreads_a_bright_stripe ... ok
test backdrop::tests::clipped_region_clamps_to_edge ... ok
test animation::tests::si_risponde_a_una_richiesta_alla_volta ... ok
test backdrop::tests::da_chiusi_si_rifa_solo_la_parte_in_vista ... ok
test backdrop::tests::dwm_blackbox_detector_catches_solid_black_cliff_without_false_positives ... ok
test backdrop::tests::live_backdrop_latency ... ignored
test backdrop::tests::l_impronta_vede_un_pixel_solo_e_ignora_il_margine ... ok
test backdrop::tests::il_vetro_non_mostra_se_stesso ... ok
test backdrop::tests::saturation_boost_increases_chroma ... ok
test animation::tests::un_agente_finito_resta_fermo_dove_era ... ok
test backdrop::tests::solid_region_stays_solid_and_opaque ... ok
test caratteri::tests::la_memoria_non_cresce_e_non_sbaglia ... ok
test casa::tests::carte_e_porte ... ok
test casa::tests::ogni_voce_ha_la_sua_icona ... ok
test eventi::tests::ogni_avviso_porta_al_posto_giusto ... ok
test feed::tests::a_new_unread_notification_drops_down_but_not_the_first_push ... ok
test feed::tests::a_new_wait_or_finish_drops_down_once ... ok
test feed::tests::a_snapshot_fills_what_the_pages_draw ... ok
test feed::tests::agents_and_settings_map_onto_the_drawing ... ok
test iconapp::tests::un_processo_vale_il_suo_programma ... ok
test icone::tests::nessuna_icona_mancante ... ok
test backdrop::tests::live_duplication_smoke_check ... ok
test lingua::tests::niente_testi_senza_traduzione ... ok
test lingua::tests::riempie_i_segnaposto ... ok
test parole::tests::segue_il_tempo_e_tace_nelle_pause ... ok
test loghi::tests::ogni_agente_ha_il_suo_logo ... ok
test pile::tests::il_tempo_parla_la_lingua_scelta ... ok
test pile::tests::scartando_restano_le_altre ... ok
test pile::tests::si_apre_e_si_richiude ... ok
test pile::tests::una_pila_per_app ... ok
test pile::tests::si_trascina_via ... ok
test processi::tests::i_processi_di_windows_non_si_chiudono ... ok
test richiesta::tests::andando_a_capo_non_si_perde_niente ... ok
test richiesta::tests::le_domande_intere_si_scelgono_da_qui ... ok
test richiesta::tests::si_dice_di_si_solo_a_quello_che_si_vede_tutto ... ok
test ripiano::tests::mai_sposta ... ok
test schermi::tests::capisce_se_il_gioco_tiene_il_mouse ... ok
test schermi::tests::il_bordo_
notch seen G1 G2: an input window and a glass window: layered, click-through, topmost, tool, never active
notch seen G3: the pill is centred at the top edge of the screen
notch seen G8: it did not take the focus
notch seen G8: Alt+F4 (WM_CLOSE) does not close it
notch seen G58: the glass is left out of screen captures
notch seen G160: the first time, the pointer on the pill is seen after 1 ms, the panel is told to open after 240 ms, its first frame is on screen after 300 ms (at most 900) and it has grown after 651 ms; 11 frames of 66.8 ms, 128 ms at most (debug)
notch seen G165: leaving closes it
notch seen G160: again, the pointer on the pill is seen after 4 ms, the panel is told to open after 230 ms, its first frame is on screen after 338 ms (at most 900) and it has grown after 583 ms; 13 frames of 63.0 ms, 137 ms at most (debug)
notch seen G165: leaving closes it
notch seen G164 G47: a click on the closed pill opens it at once, with a ripple, and does nothing else
notch seen G162: in open-by-click mode hovering does not open it
notch seen G162: in open-by-click mode a click opens it
notch seen G166: kept open, it stays open with the pointer away
notch seen G166: its pin button unpins and tells the app
notch seen G170: a button acts as the mouse goes down
notch seen G165: unpinned, it closes
notch seen G166: the panel's shortcut opens it, and closes it
notch seen G166: closing it by the shortcut also unpins it
notch seen G171: the wheel over the pill turns the volume up
notch FAILED G123: the Controls page has its sliders
notch seen G155: with animations off the panel is at its full size at once, and a press makes no ripple
notch seen G8: typing a time starts that timer
notch seen G8: after typing the keyboard goes back
notch seen G171: the wheel on the Timer page steps the minutes by one
notch seen G167: reopened, it is back on Home
notch FAILED G96: an alert drops down
notch FAILED G156: a drop-down leaves after its time (2 s, gone after 0 ms)
notch FAILED G157: an alert drops down
notch FAILED G100: a working agent has its bubble
notch FAILED G161: on the side of the pill by a bubble it opens after Some(221) ms
notch seen G171: the wheel scrolls notifications by 48 DIP, the shelf and the clipboard by one tile
notch seen G170: a notification card acts when let go
notch seen G10 G11 G16: at 150% panel size, drawn anew, a click lands on its button
notch FAILED G98 G99: a waiting agent's card drops down with its buttons
notch unseen G17 G18: no window could be brought to the front here
notch unseen G17: no maximized window could be made here
notch seen G57 G59: the glass shows what is behind it, live (red behind: Some([117, 46, 48]), green: Some([40, 108, 43]))
notch seen G40 G68: with live glass off it is flat whatever is behind (Some([61, 52, 67]))
notch seen G24: a right click opens its menu, and Esc closes it
notch seen G14: after a display change it still opens, and is still left out of captures
notch seen G186: closed with nothing moving, it draws no frames
notch seen G114: a request opens the panel at its page, over the desktop
notch seen G1: quit closes the windows
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success sherpa=success bundle=success notch=failure installed=success latency=failure listenbench=success
    notch rows seen: G1 G2 G3 G8 G10 G11 G14 G16 G24 G40 G47 G57 G58 G59 G68 G114 G155 G160 G162 G164 G165 G166 G167 G170 G171 G186 
    notch FAILED G123: the Controls page has its sliders
    notch FAILED G96: an alert drops down
    notch FAILED G156: a drop-down leaves after its time (2 s, gone after 0 ms)
    notch FAILED G157: an alert drops down
    notch FAILED G100: a working agent has its bubble
    notch FAILED G161: on the side of the pill by a bubble it opens after Some(221) ms
    notch FAILED G98 G99: a waiting agent's card drops down with its buttons
    notch FAILED G123: the Controls page has its sliders
    release: notch FAILED G156: a drop-down leaves after its time (2 s, gone after 0 ms)
    release: notch FAILED G161: on the side of the pill by a bubble it opens after Some(236) ms
    release: thread 'window::scrivania::on_a_real_desktop_the_notch_behaves' (4364) panicked at crates\beekeeper-notch\src\scrivania.rs:542:5:
    release: notch FAILED G156: a drop-down leaves after its time (2 s, gone after 0 ms)
    release: notch FAILED G161: on the side of the pill by a bubble it opens after Some(236) ms
    release: test result: FAILED. 73 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 99.10s
    installed: installer exit 0
    installed: installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
    installed: took over the old notes
    installed: starts at sign-in
    installed: uninstalled
    cold start ms: setup 1240, ready 1417 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 50 | 25 | 29 | 25 | 27 | 100 |
    | listening | 164 | 66 | 77 | 58 | 61 | 300 |
    | silence waited | 295 | 287 | 276 | 226 | 262 | - |
    | recognition | 11 | 78 | 38 | 90 | 68 | - |
    | action | 64 | 14 | 13 | 8 | 8 | - |
    | last word to action | 481 | 411 | 363 | 340 | 371 | 150 |
    over the limit: ready 1417 > 1000
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 4129 ms
    -	949	209	300	300	149	datetime	What time is it?
    -	1365	148	148	100	125	open-website	Open YouTube in Brave Browser
    -	627	199	199	100	139	open-app	Open Notepad
    -	956	-66	300	300	156	timer	set a timer for five minutes
    -	499	220	220	100	160	volume	turn up the volume
    -	1207	207	300	300	147	weather	What's the weather today?
    -	1169	209	300	300	149	screenshot	Take a screenshot
    -	1000	180	180	80	140	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 149 and 160 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 4718 ms
    wake: 79 ms of audio after the phrase, then 46 ms of work
    125	-	-	-	-	424	-	
    wake: 339 ms of audio after the phrase, then 53 ms of work
    392	783	178	311	311	279	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 56 ms of work
    395	738	184	184	111	286	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 57 ms of work
    396	852	190	190	91	343	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 55 ms of work
    394	844	103	103	91	290	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 190 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 290 and 343 ms
    webview fake microphone: False
    latency: setup 1240
    latency: ready 1417
    latency: start hotkey
    latency: shown 50
    latency: listening 164
    latency: listening 224
    latency: heard 1531
    latency: words 1533
    latency: decoded 1535
    latency:
- e2e flaky: [TO-10] [TO-16] puts the window of a named program on the left half and back, and keeps it away while focus is on: Error: expect(received).toBe(expected) // Object.is equality | Expected: "back" | Received: "{\"state\":\"Normal\",\"left\":-7,\"top\":0,\"width\":526,\"height\":727}, was {\"state\":\"Normal\",\"left\":272,\"top\":240,\"width\":480,\"height\":240}" | Call Log: | - Timeout 30000ms exceeded while waiting on the predicate

Unit tests: 3 of 36809 failed, 1 failing files or specs

End to end: 152 passed, 0 failed, 1 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## e2e passed only on a retry (make these steady)
- assistant.spec.ts: [TO-10] [TO-16] puts the window of a named program on the left half and back, and keeps it away while focus is on

## tests/unit/renderer/settings/App.native.test.tsx (unit, 3 failing)
- the settings window of the Rust app has the pages of what it does, and asks only what it answers on each of them: AssertionError: expected [ 'clipboard:status', 'focus:status' ] to deeply equal [] | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/renderer/settings/App.native.test.tsx:184:87 | at async file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:20
- the settings window of the Rust app turns on the looking for files and the arranging of windows, of the tools the ones it has: Error: expect(element).not.toBeInTheDocument() | expected document not to contain element, found <span | class="min-w-0 max-w-full text-[14px] leading-5 font-medium text-fg [overflow-wrap:anywhere]" | > | Organize files and folders | </span> instead
- the settings window of the Rust app offers none of the rows that it cannot do: Error: expect(element).not.toBeInTheDocument() | expected document not to contain element, found <span | class="min-w-0 max-w-full text-[14px] leading-5 font-medium text-fg [overflow-wrap:anywhere]" | > | Organize files and folders | </span> instead

## verify:windows failures

No check failed.
