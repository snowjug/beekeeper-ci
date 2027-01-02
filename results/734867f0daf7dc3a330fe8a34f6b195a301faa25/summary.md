# Windows test of hive-all 3dc8e06: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/53245920389

- install: success
- typecheck: success
- unit: success
- windows: success
- installer: success
- e2e: failure

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3018 ms
-	893	153	300	300	93	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1308	103	103	100	68	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	607	-213	137	100	77	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	883	-99	300	300	83	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	475	140	140	100	80	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1140	140	300	300	80	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1102	142	300	300	82	screenshot	take a screenshot	D:\a\_temp\bench\said\16.wav
-	939	119	119	80	79	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 80 and 93 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3201 ms
wake: 79 ms of audio after the phrase, then 29 ms of work
108	-	-	-	-	275	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 36 ms of work
375	704	129	311	311	178	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 38 ms of work
377	615	130	130	111	185	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 36 ms of work
375	708	110	110	91	221	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 37 ms of work
376	737	80	91	91	175	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 130 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 185 and 221 ms
installer exit 0
installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
took over the old notes
starts at sign-in
uninstalled
cold start ms: setup 360, ready 522 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 13 | 14 | 18 | 15 | 15 | 100 |
| listening | 89 | 59 | 42 | 38 | 32 | 300 |
| silence waited | 167 | 163 | 171 | 178 | 180 | - |
| recognition | 112 | 111 | 154 | 141 | 148 | - |
| action | 39 | 13 | 7 | 7 | 7 | - |
| last word to action | 350 | 303 | 354 | 338 | 357 | 150 |
- Linux: present=yes pages=success contract=success clippy=success test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped notch=skipped original=skipped installed=skipped latency=skipped listenbench=skipped
    notch rows seen: A170
- macOS: present=yes pages=success contract=skipped clippy=success test=success build=success photo=success vosk=success sherpa=success bundle=skipped notch=skipped original=skipped installed=skipped latency=skipped listenbench=skipped
    notch rows seen: A170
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
notch seen G120: a newer version puts a dot on the gear (161 pixels, 161 blue)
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
notch seen G120: a newer version puts a dot on the gear (161 pixels, 161 blue)
notch seen G16: drawn anew at another DPI (28172 pixels)
notch seen G77: an 80% pill beside a 150% panel is 0.80 as wide, and centred
notch idle: 734.375ms of processor time in 4 s (debug)
Compiling beekeeper-core v0.1.0 (D:\a\beekeeper-ci\beekeeper-ci\native\crates\beekeeper-core)
   Compiling beekeeper-notch v0.1.0 (D:\a\beekeeper-ci\beekeeper-ci\native\crates\beekeeper-notch)
    Finished `release` profile [optimized] target(s) in 1m 38s
     Running unittests src\lib.rs (target\release\build\beekeeper-notch/dfbb49c3c7abba0f\out\beekeeper_notch-dfbb49c3c7abba0f.exe)

running 103 tests
test agenti::tests::rimasto_come_in_t3 ... ok
test agenti::tests::settimana_finita_vince_sulla_sessione ... ok
test animation::tests::a_risparmio_circa_sessanta_al_secondo ... ok
test animation::tests::buoyant_spring_overshoots_and_converges ... ok
test animation::tests::a_new_live_picture_crossfades_in_50_ms_only_while_the_panel_is_open ... ok
test animation::tests::i_numeri_scorrono_dalla_parte_giusta ... ok
test animation::tests::chi_aspetta_non_copre_la_pillola ... ok
test animation::tests::col_mouse_vicino_le_bolle_non_cambiano_posto ... ok
test animation::tests::chi_arriva_da_un_colpo_al_vetro ... ok
test animation::tests::in_coda_ne_restano_tre_e_di_un_argomento_l_ultimo ... ok
test animation::tests::il_vetro_prende_il_colore_di_chi_parla ... ok
test animation::tests::l_anello_si_gira_come_una_manopola ... ok
test animation::tests::in_gioco_scende_solo_per_gli_avvisi ... ok
test animation::tests::il_bordo_resta_acceso_finche_non_si_risponde ... ok
test animation::tests::la_larghezza_precede_l_altezza_e_chiudendo_non_rimbalza ... ok
test animation::tests::la_forma_di_ogni_stato_e_quella_dell_originale ... ok
test animation::tests::le_bolle_scelgono_cosa_mostrare ... ok
test animation::tests::le_bolle_escono_rimbalzando_e_cambiano_lato_passando_da_dentro ... ok
test animation::tests::le_barre_la_luce_e_il_colore_scivolano ... ok
test animation::tests::le_piccole_cose_durano_quanto_nell_originale ... ok
test animation::tests::la_notifica_di_t3_non_copre_l_avviso ... ok
test animation::tests::le_bolle_stanno_sempre_dentro_lo_spazio ... ok
test animation::tests::le_richieste_ci_stanno_sempre_nel_vetro ... ok
test animation::tests::le_viste_entrano_con_un_rimbalzo_ed_escono_senza ... ok
test animation::tests::le_tessere_entrano_una_dopo_l_altra_e_copiato_dura_poco ... ok
test animation::tests::ogni_monitor_si_muove_uguale ... ok
test animation::tests::selettore_dei_minuti ... ok
test animation::tests::motion_state_settles_at_idle ... ok
test animation::tests::si_richiude_senza_rimbalzo ... ok
test animation::tests::ogni_agente_che_aspetta_ha_la_sua_riga ... ok
test animation::tests::senza_animazioni_tutto_e_subito_al_suo_posto ... ok
test appunti::tests::anteprima_pulita ... ok
test animation::tests::si_risponde_a_una_richiesta_alla_volta ... ok
test backdrop::tests::blur_spreads_a_bright_stripe ... ok
test backdrop::tests::clipped_region_clamps_to_edge ... ok
test backdrop::tests::da_chiusi_si_rifa_solo_la_parte_in_vista ... ok
test backdrop::tests::dwm_blackbox_detector_catches_solid_black_cliff_without_false_positives ... ok
test backdrop::tests::il_vetro_non_mostra_se_stesso ... ok
test backdrop::tests::it_looks_less_often_when_closed_and_when_saving ... ok
test backdrop::tests::l_impronta_vede_un_pixel_solo_e_ignora_il_margine ... ok
test backdrop::tests::live_backdrop_latency ... ignored
test animation::tests::un_agente_finito_resta_fermo_dove_era ... ok
test animation::tests::ogni_avviso_resta_il_suo_tempo_e_rimbalza_solo_entrando ... ok
test backdrop::tests::saturation_boost_increases_chroma ... ok
test backdrop::tests::solid_region_stays_solid_and_opaque ... ok
test backdrop::tests::the_same_picture_again_is_not_published ... ok
test backdrop::tests::a_plain_screen_copy_can_stand_in_for_the_duplication ... ok
test backdrop::tests::live_duplication_smoke_check ... ok
test casa::tests::carte_e_porte ... ok
test casa::tests::ogni_voce_ha_la_sua_icona ... ok
test eventi::tests::ogni_avviso_porta_al_posto_giusto ... ok
test eventi::tests::un_avviso_e_grande_quanto_il_suo_testo ... ok
test feed::tests::a_new_unread_notificat
notch info: start returned after 6 ms, the glass was drawn after 678 ms
notch info: 20 waits on the compositor clock took 363 ms
notch seen G1: the app does not wait for the glass to start
notch seen G1 G2: an input window and a glass window: layered, click-through, topmost, tool, never active
notch seen G3: the pill is centred at the top edge of the screen
notch seen G8: it did not take the focus
notch seen G3: the canvas is 688x300 at the screen's scale (688x300 at 1)
notch seen G7: a window put on top of it soon finds it above again
notch seen G8: Alt+F4 (WM_CLOSE) does not close it
notch seen G58: the glass is left out of screen captures
notch seen G160: the first time, the pointer on the pill is seen after 0 ms, the panel is told to open after 226 ms, its first frame is on screen after 243 ms (at most 900) and it has grown after 405 ms; 15 frames of 19.1 ms, 49 ms at most (debug)
notch seen G165: leaving closes it
notch seen G160: again, the pointer on the pill is seen after 0 ms, the panel is told to open after 197 ms, its first frame is on screen after 212 ms (at most 900) and it has grown after 396 ms; 17 frames of 19.6 ms, 47 ms at most (debug)
notch seen G6: it takes the open shape at once (Some((572, 0.0375502)), then 574 wide of 572)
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
notch seen G171: the wheel over the brightness slider turns it up by 4%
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
notch seen G171: a paused timer keeps its time when the wheel turns over it
notch seen G167: reopened, it is back on Home
notch seen G169: a drop-down under the pointer stays past its time
notch seen G162: resting on it does not open the panel
notch seen G97: a click on it tells the app
notch seen G163: after that click, resting there does not open the panel
notch seen G163: moved from there, it opens as usual
notch FAILED G156: a drop-down leaves after its time (2 s, gone after 8023 ms; 42 looks, 0.0 s left, inside false)
notch FAILED G157: a volume bar passes in front of a drop-down, which then comes back
notch seen G97: a click on it at the screen's top edge is its own
notch FAILED G169: a click just after it went still counts
notch seen G162: right after a drop-down goes, resting there does not open the panel
notch seen G100: a working agent has its bubble
notch seen G161: on the side of the pill by a bubble it opens after Some(695) ms
notch seen G162: resting on a bubble does not open the panel
notch seen G113: a click on a working agent's bubble opens it
notch seen G112: a click at the screen's top edge above a bubble opens it
notch FAILED G113: the timer's, the shelf's and the notifications' bu
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=success test=failure build=success photo=success vosk=success sherpa=success bundle=success notch=failure original=success installed=success latency=success listenbench=success
    notch rows seen: A1 A2 A3 A4 A5 A6 A7 A8 A9 A10 A11 A12 A13 A14 A15 A17 A20 A21 A22 A23 A24 A25 A26 A28 A29 A30 A31 A32 A35 A36 A37 A38 A39 A40 A41 A42 A44 A48 A49 A53 A55 A56 A57 A58 A59 A60 A61 A64 A68 A69 A70 A71 A72 A73 A74 A75 A76 A77 A78 A79 A80 A81 A82 A83 A84 A85 A87 A88 A89 A90 A91 A92 A93 A94 A95 A96 A97 A98 A99 A100 A101 A102 A103 A104 A105 A106 A107 A108 A109 A110 A111 A112 A114 A116 A118 A119 A120 A121 A126 A127 A128 A129 A130 A131 A132 A134 A135 A136 A137 A138 A139 A140 A141 A142 A143 A144 A145 A146 A147 A148 A149 A152 A153 A154 A155 A163 A170 B3 G1 G2 G3 G5 G6 G7 G8 G10 G11 G14 G16 G17 G18 G19 G20 G21 G22 G24 G32 G38 G39 G40 G41 G42 G45 G46 G47 G48 G53 G54 G56 G57 G58 G59 G64 G68 G69 G71 G76 G77 G78 G97 G98 G99 G100 G112 G113 G114 G115 G120 G123 G124 G151 G155 G159 G160 G161 G162 G163 G164 G165 G166 G167 G168 G169 G170 G171 G176 G186 G187 G189 G205 T11 T14 T16 T18 T19 T20 T21 T22 T23 T24 T25 T28 T29 T30 T31 T32 T37 T38 T39 T41 T42 T44 T46 T47 T48 T49 T50 T51 T53 T54 T55 T56 T57 T59 T60 T61 T62 T63 T64 T65 T66 T68 T71 T72 T73 T74 T77 T78 T79 T80 T81 T82 T84 T85 T86 T89 T90 T91 T93 T94 T95 T96 T97 T98 T99 T100 T101 T102 T104 T105 T107 T109 T110 T111 T112 T113 T114 T116 T117 T118 T119 T120 T121 T122 T123 T124 T125 T128 T129 T130 T131 
    notch FAILED A16: a click just after the banner left by itself still opens it
    notch FAILED A26 A27: Clear all empties the list: "All quiet", and that alerts are muted under Quiet (pictured)
    notch FAILED A33 A34: a card pulled past 84 px flies off and is dismissed, the trash showing where it came from (pictured)
    notch FAILED A65: 'Updated to 0.1.0' drops once after an update
    notch FAILED B3: idle processor time in 10 s, ours 407 ms, LiquidNotch 374 ms
    notch FAILED G113: the timer's, the shelf's and the notifications' bubbles go to them (wrong: ["several notifications'"], then open false, list false, bubble false)
    notch FAILED G156: a drop-down leaves after its time (2 s, gone after 8023 ms; 42 looks, 0.0 s left, inside false)
    notch FAILED G156: a drop-down leaves after its time (2 s, gone after 8028 ms; 42 looks, 0.0 s left, inside false)
    notch FAILED G157: a volume bar passes in front of a drop-down, which then comes back
    notch FAILED G169: a click just after it went still counts
    notch FAILED G18: the alert gone, it slides back up and hides
    notch unseen A139: a repeated key sent by the test was taken as a new press
    notch unseen A94: no drop-down of the notch seen here
    notch unseen T15 T36: this machine has no battery
    notch unseen T44 T48 T51 T52 T54 T56 T59: no sound output: reading fails safely, and notch.log says ["2027-01-02 04:30:18 sound: Windows names no default output device"]
    notch unseen T49 T50: no DDC/CI on this screen; Windows' panel brightness: Ok(None)
    notch unseen T63 T116: on CI the Snipping Tool would only show a 'no app' box, and no sound can be heard
    notch unseen T65: it opened after the wheel: Windows may have moved the pointer as the bar changed
    release: notch info: start returned after 5 ms, the glass was drawn after 616 ms
    release: notch info: 20 waits on the compositor clock took 419 ms
    release: notch seen G161: on the side of the pill by a bubble it opens after Some(653) ms
    release: notch seen G161: with a row waiting under it, resting on the pill opens it after Some(669) ms
    release: notch FAILED B3: idle processor time in 10 s, ours 407 ms, LiquidNotch 374 ms
    release: notch seen B3: pointer on the pill to the panel, ours 347 ms, LiquidNotch 360 ms
    release: thread 'window::scrivania::on_a_real_desktop_the_notch_behaves' (9584) panicked at crates\beekeeper-notch\src\scrivania.rs:633:5:
    release: notch info: start returned 
- e2e flaky: takes the whole of a web page with a sticky header and a fixed footer: Error: expect(locator).toBeVisible() failed | Locator: getByTestId('studio-tall') | Expected: visible | Error: Target page, context or browser has been closed | Call log:

Unit tests: 0 of 36870 failed, 2 failing files or specs

End to end: 150 passed, 2 failed, 1 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## e2e passed only on a retry (make these steady)
- scroll-capture.spec.ts: takes the whole of a web page with a sticky header and a fixed footer

## tests/e2e/screens.spec.ts (e2e, 1 failing)
- the settings pages are short and photographed: Error: expect(received).toEqual(expected) // deep equality | - Expected  - 1 | + Received  + 6 | - Object {} | + Object { | +   "About": Array [

## tests/e2e/screens.spec.ts (e2e, 1 failing)
- the settings pages stay short with every feature switched on: Error: expect(received).toEqual(expected) // deep equality | - Expected  - 1 | + Received  + 6 | - Object {} | + Object { | +   "About": Array [

## verify:windows failures

No check failed.
