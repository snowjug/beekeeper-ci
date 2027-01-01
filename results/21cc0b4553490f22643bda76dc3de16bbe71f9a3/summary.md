# Windows test of hive-all 5bc2940: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/53193204122

- install: success
- typecheck: success
- unit: failure
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3012 ms
-	910	170	300	300	110	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1327	115	115	100	87	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	611	-209	162	100	102	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	907	-80	300	300	107	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	471	156	156	100	96	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1163	163	300	300	103	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1123	163	300	300	103	screenshot	take a screenshot	D:\a\_temp\bench\said\16.wav
-	959	139	139	80	99	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 103 and 110 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3541 ms
wake: 79 ms of audio after the phrase, then 28 ms of work
107	-	-	-	-	271	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 33 ms of work
372	711	155	311	311	206	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 32 ms of work
371	663	158	158	111	215	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 36 ms of work
375	763	130	130	91	290	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 34 ms of work
373	744	96	96	91	203	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 158 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 215 and 290 ms
installer exit 0
installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
took over the old notes
starts at sign-in
uninstalled
cold start ms: setup 363, ready 509 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 44 | 26 | 20 | 26 | 29 | 100 |
| listening | 140 | 95 | 45 | 51 | 68 | 300 |
| silence waited | 263 | 336 | 227 | 208 | 182 | - |
| recognition | 928 | 1143 | 100 | 109 | 118 | - |
| action | 41 | 20 | 8 | 11 | 5 | - |
| last word to action | 1297 | 1527 | 416 | 368 | 336 | 150 |
- Linux: present=yes pages=success contract=success clippy=failure test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped notch=skipped original=skipped installed=skipped latency=skipped listenbench=skipped
    error: unnecessary closure used with `bool::then`
       --> crates/beekeeper-core/src/actions/panel.rs:990:5
        |
    990 | /     (media.duration_secs > 0.0 && seconds <= media.duration_secs)
    991 | |         .then(|| seconds / media.duration_secs)
        | |_______________________________________________^
        |
        = help: for further information visit https://clippy.rust-lang.org/rust-1.101.0/index.html#unnecessary_lazy_evaluations
        = note: `-D clippy::unnecessary-lazy-evaluations` implied by `-D warnings`
    --
    error: could not compile `beekeeper-core` (lib) due to 1 previous error
    warning: build failed, waiting for other jobs to finish...
    error: could not compile `beekeeper-core` (lib test) due to 1 previous error
- macOS: present=yes pages=success contract=skipped clippy=failure test=success build=success photo=success vosk=success sherpa=success bundle=skipped notch=skipped original=skipped installed=skipped latency=skipped listenbench=skipped
    error: unnecessary closure used with `bool::then`
       --> crates/beekeeper-core/src/actions/panel.rs:990:5
        |
    990 | /     (media.duration_secs > 0.0 && seconds <= media.duration_secs)
    991 | |         .then(|| seconds / media.duration_secs)
        | |_______________________________________________^
        |
        = help: for further information visit https://clippy.rust-lang.org/rust-1.101.0/index.html#unnecessary_lazy_evaluations
        = note: `-D clippy::unnecessary-lazy-evaluations` implied by `-D warnings`
    --
    error: could not compile `beekeeper-core` (lib) due to 1 previous error
    warning: build failed, waiting for other jobs to finish...
    error: could not compile `beekeeper-core` (lib test) due to 1 previous error
notch seen G56: a flat row of glass is dithered: 4 shades
notch seen G40: without a live picture the glass is flat and bluish (30, 29, 47)
notch seen G45: the light comes from the top (37 above, 31 below)
notch seen G53: a band of colour just inside the edge (green over blue -10 there, -18 deeper)
notch seen G42 G76: crystal is lighter than smoked (73 to 56)
notch seen G38 G39: the edge lens splits black and white into colours (125 at the edge, 2 inside)
notch seen G48: a ripple bends what is behind (4016 pixels moved)
notch seen G32: the music bulges the bottom edge (108 loud, 105 quiet)
notch seen G46: a light follows the pointer inside the glass (+19)
notch seen G54: and on the rim by it (+129)
notch seen G5: nothing of the open panel stays under the pill (0 pixels)
notch seen G71: clamped to 1353x572 and 241x64 pixels
notch seen G151: an accent halo flashes as something arrives (+310)
notch seen G41 G42: over red the glass is [133, 29, 33] smoked and [208, 45, 49] crystal
notch seen G40 G64: halfway through a crossfade both pictures show (68, 67)
notch seen G69: the picture behind stays put as the window moves (15 against 175)
notch seen G159: amber 0.47 green to red over a bright screen, 0.76 over a dark one; 12 open, 34 closed
notch seen G176: text shadow [0.3, 0.6, 0.16, 0.0]: bright smoked and crystal, dark crystal and smoked
notch seen G16: drawn anew at another DPI (28172 pixels)
notch seen G77: an 80% pill beside a 150% panel is 0.80 as wide, and centred
notch seen G56: a flat row of glass is dithered: 4 shades
notch seen G40: without a live picture the glass is flat and bluish (30, 29, 47)
notch seen G45: the light comes from the top (37 above, 31 below)
notch seen G53: a band of colour just inside the edge (green over blue -10 there, -18 deeper)
notch seen G42 G76: crystal is lighter than smoked (73 to 56)
notch seen G38 G39: the edge lens splits black and white into colours (125 at the edge, 2 inside)
notch seen G48: a ripple bends what is behind (4016 pixels moved)
notch seen G32: the music bulges the bottom edge (108 loud, 105 quiet)
notch seen G46: a light follows the pointer inside the glass (+19)
notch seen G54: and on the rim by it (+129)
notch seen G5: nothing of the open panel stays under the pill (0 pixels)
notch seen G71: clamped to 1353x572 and 241x64 pixels
notch seen G151: an accent halo flashes as something arrives (+310)
notch seen G41 G42: over red the glass is [133, 29, 33] smoked and [208, 45, 49] crystal
notch seen G40 G64: halfway through a crossfade both pictures show (68, 67)
notch seen G69: the picture behind stays put as the window moves (15 against 175)
notch seen G159: amber 0.47 green to red over a bright screen, 0.76 over a dark one; 12 open, 34 closed
notch seen G176: text shadow [0.3, 0.6, 0.16, 0.0]: bright smoked and crystal, dark crystal and smoked
notch seen G16: drawn anew at another DPI (28172 pixels)
notch seen G77: an 80% pill beside a 150% panel is 0.80 as wide, and centred
notch idle: 31.25ms of processor time in 4 s (debug)
Compiling beekeeper-core v0.1.0 (D:\a\beekeeper-ci\beekeeper-ci\native\crates\beekeeper-core)
   Compiling beekeeper-notch v0.1.0 (D:\a\beekeeper-ci\beekeeper-ci\native\crates\beekeeper-notch)
    Finished `release` profile [optimized] target(s) in 1m 28s
     Running unittests src\lib.rs (target\release\build\beekeeper-notch/dfbb49c3c7abba0f\out\beekeeper_notch-dfbb49c3c7abba0f.exe)

running 97 tests
test agenti::tests::rimasto_come_in_t3 ... ok
test agenti::tests::settimana_finita_vince_sulla_sessione ... ok
test animation::tests::a_risparmio_circa_sessanta_al_secondo ... ok
test animation::tests::buoyant_spring_overshoots_and_converges ... ok
test animation::tests::i_numeri_scorrono_dalla_parte_giusta ... ok
test animation::tests::chi_aspetta_non_copre_la_pillola ... ok
test animation::tests::col_mouse_vicino_le_bolle_non_cambiano_posto ... ok
test animation::tests::chi_arriva_da_un_colpo_al_vetro ... ok

thread 'animation::tests::il_vetro_prende_il_colore_di_chi_parla' (5208) panicked at crates\beekeeper-notch\src\animation.rs:3590:13:
[184, 160, 255], not [158, 192, 255]
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test animation::tests::il_bordo_resta_acceso_finche_non_si_risponde ... ok
test animation::tests::il_vetro_prende_il_colore_di_chi_parla ... FAILED
test animation::tests::l_anello_si_gira_come_una_manopola ... ok
test animation::tests::in_coda_ne_restano_tre_e_di_un_argomento_l_ultimo ... ok
test animation::tests::in_gioco_scende_solo_per_gli_avvisi ... ok
test animation::tests::la_forma_di_ogni_stato_e_quella_dell_originale ... ok
test animation::tests::la_larghezza_precede_l_altezza_e_chiudendo_non_rimbalza ... ok
test animation::tests::le_bolle_escono_rimbalzando_e_cambiano_lato_passando_da_dentro ... ok
test animation::tests::le_bolle_scelgono_cosa_mostrare ... ok
test animation::tests::le_piccole_cose_durano_quanto_nell_originale ... ok
test animation::tests::la_notifica_di_t3_non_copre_l_avviso ... ok
test animation::tests::le_bolle_stanno_sempre_dentro_lo_spazio ... ok
test animation::tests::le_richieste_ci_stanno_sempre_nel_vetro ... ok
test animation::tests::motion_state_settles_at_idle ... ok
test animation::tests::le_tessere_entrano_una_dopo_l_altra_e_copiato_dura_poco ... ok
test animation::tests::ogni_monitor_si_muove_uguale ... ok
test animation::tests::selettore_dei_minuti ... ok
test animation::tests::si_richiude_senza_rimbalzo ... ok
test animation::tests::senza_animazioni_tutto_e_subito_al_suo_posto ... ok
test animation::tests::ogni_agente_che_aspetta_ha_la_sua_riga ... ok
test animation::tests::si_risponde_a_una_richiesta_alla_volta ... ok
test appunti::tests::anteprima_pulita ... ok
test backdrop::tests::blur_spreads_a_bright_stripe ... ok
test backdrop::tests::clipped_region_clamps_to_edge ... ok
test backdrop::tests::da_chiusi_si_rifa_solo_la_parte_in_vista ... ok
test animation::tests::ogni_avviso_resta_il_suo_tempo_e_rimbalza_solo_entrando ... ok
test backdrop::tests::dwm_blackbox_detector_catches_solid_black_cliff_without_false_positives ... ok
test backdrop::tests::it_looks_less_often_when_closed_and_when_saving ... ok
test backdrop::tests::l_impronta_vede_un_pixel_solo_e_ignora_il_margine ... ok
test backdrop::tests::live_backdrop_latency ... ignored
test backdrop::tests::il_vetro_non_mostra_se_stesso ... ok
test animation::tests::un_agente_finito_resta_fermo_dove_era ... ok
test backdrop::tests::saturation_boost_increases_chroma ... ok
test backdrop::tests::solid_region_stays_solid_and_opaque ... ok
test backdrop::tests::the_same_picture_again_is_not_published ... ok
test backdrop::tests::a_plain_screen_copy_can_stand_in_for_the_duplication ... ok
test backdrop::tests::live_duplication_smoke_check ... ok

thread 'casa::tests::carte_e_porte' (3700) panicked at crates\beekeeper-notch\src\casa.rs:791:9:
assertion failed: e_meteo(&d, 2) && carta(scelte(&d)[2], &d).citta
test casa::tests::carte_e_porte ... FAILED
test casa::tests::ogni_voce_ha_la_sua_icon
notch info: start returned after 5 ms, the glass was drawn after 1051 ms
notch seen G1: the app does not wait for the glass to start
notch seen G1 G2: an input window and a glass window: layered, click-through, topmost, tool, never active
notch seen G3: the pill is centred at the top edge of the screen
notch seen G8: it did not take the focus
notch seen G3: the canvas is 688x300 at the screen's scale (688x300 at 1)
notch seen G7: a window put on top of it soon finds it above again
notch seen G8: Alt+F4 (WM_CLOSE) does not close it
notch seen G58: the glass is left out of screen captures
notch seen G160: the first time, the pointer on the pill is seen after 0 ms, the panel is told to open after 250 ms, its first frame is on screen after 326 ms (at most 900) and it has grown after 773 ms; 7 frames of 88.0 ms, 220 ms at most (debug)
notch seen G165: leaving closes it
notch seen G160: again, the pointer on the pill is seen after 0 ms, the panel is told to open after 311 ms, its first frame is on screen after 387 ms (at most 900) and it has grown after 763 ms; 13 frames of 68.1 ms, 177 ms at most (debug)
notch FAILED G6: it takes the open shape at once (Some((572, 0.25783333)))
notch seen G6: its shape is square on top and rounded below
notch seen G165: leaving closes it
notch seen G160: it stays closed while the pointer moves on, and opens once it rests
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
notch unseen G171: the brightness slider is switched off
notch seen G123: the volume slider follows a drag to its end
notch seen G124: pulled past its end it stretches, and springs back
notch seen G165: dragged it does not close, but let go outside it does
notch seen G167: closed and reopened, the mixer is as it was
notch seen G155: with animations off the panel is at its full size at once, and a press makes no ripple
notch seen G165: finished typing with the pointer away, it stays a moment more
notch seen G165: then it closes
notch seen G8: typing a time starts that timer
notch seen G8: after typing the keyboard goes back
notch seen G171: the wheel on the Timer page steps the minutes by one
notch seen G167: reopened, it is back on Home
notch seen G169: a drop-down under the pointer stays past its time
notch seen G162: resting on it does not open the panel
notch seen G97: a click on it tells the app
notch seen G163: after that click, resting there does not open the panel
notch seen G163: moved from there, it opens as usual
notch seen G156: a drop-down leaves after its time (2 s, gone after 7773 ms)
notch FAILED G157: a volume bar passes in front of a drop-down, which then comes back
notch seen G97: a click on it at the screen's top edge is its own
notch seen G169: a click just after it went still counts
notch FAILED G162: right after a drop-down goes, resting there does not open the panel
notch seen G100: a working agent has its bubble
notch seen G161: on the side of the pill by a bubble it opens after Some(658) ms
notch seen G162: resting on a bubble does not open the panel
notch seen G113: a click on a working agent's bubble opens it
notch seen G112: a click at the screen's top edge above a bubble opens it
notch FAILED G113: the timer's, the shelf's and the notifications' bubbles go to them (wrong: ["several notifications'"])
notch seen G171: the wheel scrolls notifications by 48 DIP, the shelf and the clipboard by one tile
notch seen A24: one that arrives while the list sh
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=failure test=failure build=success photo=success vosk=success sherpa=success bundle=success notch=failure original=success installed=success latency=success listenbench=success
    notch rows seen: A24 G1 G2 G3 G5 G6 G7 G8 G10 G11 G14 G16 G17 G18 G19 G20 G21 G22 G24 G32 G38 G39 G40 G41 G42 G45 G46 G47 G48 G53 G54 G56 G57 G58 G59 G64 G68 G69 G71 G76 G77 G78 G97 G98 G99 G100 G112 G113 G114 G115 G123 G124 G151 G155 G156 G159 G160 G161 G162 G163 G164 G165 G166 G167 G168 G169 G170 G171 G176 G186 G189 T14 T24 T25 T32 T37 T38 T39 T41 T42 T44 T46 T47 T48 T49 T50 T51 T53 T54 T55 T56 T57 T59 T60 T61 T62 T63 T64 T65 T66 T68 T77 T78 T79 T81 T82 T90 T91 T93 T94 T96 T97 T98 T100 T105 T107 T109 T110 T111 T112 T113 T114 T116 T117 T123 T124 T125 
    notch FAILED G113: the timer's, the shelf's and the notifications' bubbles go to them (wrong: ["several notifications'"])
    notch FAILED G157: a volume bar passes in front of a drop-down, which then comes back
    notch FAILED G160: it stays closed while the pointer moves on, and opens once it rests
    notch FAILED G160: the first time, the pointer on the pill is seen after 0 ms, the panel is told to open after 377 ms, its first frame is on screen after 707 ms (at most 450) and i
    notch FAILED G162: right after a drop-down goes, resting there does not open the panel
    notch FAILED G187: a working bubble alone is drawn 0 times in 2 s, music 104 times
    notch FAILED G18: the alert gone, it slides back up and hides
    notch FAILED G6: it takes the open shape at once (Some((572, 0.25783333)))
    notch FAILED T119: a download has its bubble
    notch FAILED T16: a song takes the music pill; paused, or with "My picks", the pill keeps the picks
    notch FAILED T85: the music pill widens by 84 DIP while a lyric shows, and not in a gap
    notch unseen G171: the brightness slider is switched off
    notch unseen T65: it opened after the wheel: Windows may have moved the pointer as the bar changed
    release: thread 'animation::tests::il_vetro_prende_il_colore_di_chi_parla' (5208) panicked at crates\beekeeper-notch\src\animation.rs:3590:13:
    release: thread 'casa::tests::carte_e_porte' (3700) panicked at crates\beekeeper-notch\src\casa.rs:791:9:
    release: thread 'banco::the_glass_draws_each_state_and_swells_for_the_voice' (6064) panicked at crates\beekeeper-notch\src\banco.rs:1369:5:
    release: notch info: start returned after 7 ms, the glass was drawn after 1267 ms
    release: notch seen G156: a drop-down leaves after its time (2 s, gone after 6197 ms)
    release: notch seen G161: on the side of the pill by a bubble it opens after Some(660) ms
    release: notch seen G161: with a row waiting under it, resting on the pill opens it after Some(662) ms
    release: thread 'window::scrivania::on_a_real_desktop_the_notch_behaves' (8384) panicked at crates\beekeeper-notch\src\scrivania.rs:588:5:
    installed: installer exit 0
    installed: installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
    installed: took over the old notes
    installed: starts at sign-in
    installed: uninstalled
    cold start ms: setup 363, ready 509 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 44 | 26 | 20 | 26 | 29 | 100 |
    | listening | 140 | 95 | 45 | 51 | 68 | 300 |
    | silence waited | 263 | 336 | 227 | 208 | 182 | - |
    | recognition | 928 | 1143 | 100 | 109 | 118 | - |
    | action | 41 | 20 | 8 | 11 | 5 | - |
    | last word to action | 1297 | 1527 | 416 | 368 | 336 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3012 ms
    -	910	170	300	300	110	datetime	What time is it?
    -	1327	115	115	100	87	open-website	Open YouTube in Brave Browser
    -	611	-209	162	100	102	open-app	Open Notepad
    -	907	-80	300	300	107	timer	set a timer for five minutes
    

Unit tests: 1 of 36809 failed, 1 failing files or specs

End to end: 153 passed, 0 failed, 0 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## tests/unit/renderer/settings/networkList.test.tsx (unit, 1 failing)
- the list of what can use the internet, in Settings > Privacy has an entry for every row of the table of PRIVACY.md, and a row that has none fails here: AssertionError: PRIVACY.md lists "Song lyrics (notch panel)" and the page has no name for it: expected undefined to be defined | at listed (D:/a/beekeeper-ci/beekeeper-ci/tests/unit/renderer/settings/networkList.test.tsx:74:82) | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/renderer/settings/networkList.test.tsx:79:70 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:1632:35 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:26 | at file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:3338:20

## verify:windows failures

No check failed.
