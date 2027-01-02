# Windows test of hive-all 7cb986a: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/53295043424

- install: success
- typecheck: success
- lint: failure
- unit: failure
- windows: success
- installer: success
- e2e: failure

## lint
```
> beekeeper@1.1.1 lint
> eslint . --max-warnings=0 && prettier --check .


<--- Last few GCs --->

[9176:0000023EDEDEE000]   178889 ms: Scavenge 4049.4 (4102.3) -> 4035.3 (4134.5) MB, pooled: 0 MB, 5.87 / 0.00 ms  (average mu = 0.339, current mu = 0.308) allocation failure; 
[9176:0000023EDEDEE000]   180664 ms: Mark-Compact (reduce) 4050.4 (4134.5) -> 4025.9 (4064.7) MB, pooled: 0 MB, 88.81 / 0.01 ms  (+ 1468.0 ms in 238 steps since start of marking, biggest step 27.9 ms, walltime since start of marking 1774 ms) (average mu =
FATAL ERROR: Ineffective mark-compacts near heap limit Allocation failed - JavaScript heap out of memory
----- Native stack trace -----

 1: 00007FF70D09BAA6 node::SetAbortHandler+54
 2: 00007FF70D09BE99 node::OnFatalError+937
 3: 00007FF70C4F201C v8::Object::GetCreationContext+444
 4: 00007FF70C4F1FB5 v8::Object::GetCreationContext+341
 5: 00007FF70BE705A7 v8::api_internal::ToLocalEmpty+72375
 6: 00007FF70B21E174 v8::base::TimeDelta::InMilliseconds+1156
 7: 00007FF70B21C263 SHA512_Init+1187
 8: 00007FF70B21C02B SHA512_Init+619
 9: 00007FF70BDFED8D v8::ArrayBuffer::Allocator::MaxAllocationSize+18045
10: 00007FF70B1B5B86 v8::internal::ThreadIsolation::TryLookupJitPageLocked+3798
11: 00007FF70B44E74D v8::base::OS::SetPermissions+2013
12: 00007FF70B44E15E v8::base::OS::SetPermissions+494
13: 0000023E9FE775FA
```

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3905 ms
-	933	193	300	300	133	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1350	116	116	100	110	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	616	-204	169	100	109	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	920	-75	300	300	127	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	475	181	181	100	121	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1177	177	300	300	117	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1141	181	300	300	121	screenshot	take a screenshot	D:\a\_temp\bench\said\16.wav
-	965	145	145	80	105	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 121 and 133 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 4486 ms
wake: 79 ms of audio after the phrase, then 40 ms of work
119	-	-	-	-	348	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 50 ms of work
389	725	160	311	311	233	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 51 ms of work
390	688	156	156	111	247	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 50 ms of work
389	820	140	140	91	316	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 56 ms of work
395	776	101	101	91	247	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 156 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 247 and 316 ms
installer exit 0
installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
took over the old notes
starts at sign-in
uninstalled
cold start ms: setup 509, ready 672 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 13 | 29 | 18 | 26 | 22 | 100 |
| listening | 109 | 95 | 42 | 52 | 51 | 300 |
| silence waited | 227 | 183 | 193 | 203 | 173 | - |
| recognition | 115 | 86 | 101 | 94 | 125 | - |
| action | 41 | 13 | 5 | 7 | 7 | - |
| last word to action | 401 | 301 | 314 | 320 | 315 | 150 |
- Linux: present=yes pages=success contract=success clippy=failure test=failure build=success photo=skipped vosk=success sherpa=success bundle=skipped notch=skipped original=skipped installed=skipped latency=skipped listenbench=skipped
    notch rows seen: T1 T3 T4 T5 T6 T7 T8 T9 T10 T11 T13 T14 T15 T18 T19 T23 T25 T27 T28 T29 T30 T31 T32 T33 T34 T35 T36 T52 T72 T80 T83 T84 T85 T86 T88 T89 T92 T94 T103 T104 T105 T109 T113 T114 T115 T118 T120 T122 T123 T125 T127 T128 T129 T130 T131 
    rust tests failed: every_button_and_page_of_the_panel_has_words_in_english_hindi_and_hinglish 
    test no_command_that_the_app_reads_is_taken_but_open_timer ... ok
    
    failures:
    
    ---- every_button_and_page_of_the_panel_has_words_in_english_hindi_and_hinglish stdout ----
    
    thread 'every_button_and_page_of_the_panel_has_words_in_english_hindi_and_hinglish' (8332) panicked at crates/beekeeper-core/tests/panel.rs:408:5:
    [
        "गाना श\u{941}र\u{942} स\u{947} चलाओ: Some(\"song {\\\"action\\\":\\\"restart\\\"}\"), not song {\"action\":\"seek\"}",
        "gaana shuru se bajao: Some(\"song {\\\"action\\\":\\\"restart\\\"}\"), not song {\"action\":\"seek\"}",
    ]
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        every_button_and_page_of_the_panel_has_words_in_english_hindi_and_hinglish
    
    test result: FAILED. 21 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.49s
    
    error: test failed, to rerun pass `-p beekeeper-core --test panel`
         Running tests/panel_cards.rs (target/debug/build/beekeeper-core/c6c55e72e7e2405c/out/panel_cards-c6c55e72e7e2405c)
    
    running 11 tests
    
    notch seen T25 T27 T28: a chip's temperature and load share one card the first pick leads, with "Load 45%" and the watts
    
    notch seen T23: forecast hours read "2 PM" on the 12-hour clock, "14:00" on the 24-hour one
    
    notch seen T23: °F in every temperature of the cards and the weather's range
    
    notch seen T29 T30 T31 T33 T36: RAM and VRAM cards with their sizes, watts and network cards, the weather's icon and range, the date card, a low battery in orange
    test a_chips_temperature_and_load_make_one_card_that_the_first_pick_leads ... ok
         Running tests/scroll_target.rs (target/debug/build/beekeeper-core/1d1860bc9fce410c/out/scroll_target-1d1860bc9fce410c)
         Running tests/secret.rs (target/debug/build/beekeeper-core/7853ca260a0d6b8d/out/secret-7853ca260a0d6b8d)
         Running tests/sensitive.rs (target/debug/build/beekeeper-core/42dad949ce58de54/out/sensitive-42dad949ce58de54)
         Running tests/setup.rs (target/debug/build/beekeeper-core/3be21b371da03d3a/out/setup-3be21b371da03d3a)
         Running tests/smart.rs (target/debug/build/beekeeper-core/0c79d0d3878efd44/out/smart-0c79d0d3878efd44)
    test a_live_conversations_own_ideas_are_held_to_guardians_rules has been running for over 60 seconds
    test with_a_monthly_spending_limit_only_a_model_on_this_pc_is_asked ... ok
    test with_keep_questions_here_or_private_words_a_model_sends_nothing_off_this_pc ... ok
    test words_about_the_users_own_things_go_to_no_model_off_this_pc ... ok
    test what_is_saved_on_this_pc_goes_to_no_model_off_it ... ok
    test a_live_conversations_own_ideas_are_held_to_guardians_rules has been running for over 60 seconds
    total 25404
    drwxr-xr-x 2 runner runner     4096 Dec 14  2022 .
    drwxr-xr-x 4 runner runner     4096 Jan  2 12:10 ..
    -rwxr-xr-x 1 runner runner 25986496 Dec 14  2022 libvosk.so
    -rw-r--r-- 1 runner runner    12445 Dec 14  2022 vosk_api.h
- macOS: present=yes pages=success contract=skipped clippy=failure test=failure build=success photo=success vosk=success sherpa=success bundle=skipped notch=skipped original=skipped installed=skipped latency=skipped listenbench=skipped
    notch rows seen: T1 T3 T4 T5 T6 T7 T8 T9 T10 T11 T13 T14 T15 T18 T19 T23 T25 T27 T28 T29 T30 T31 T32 T33 T34 T35 T36 T52 T72 T80 T83 T84 T85 T86 T88 T89 T92 T94 T103 T104 T105 T109 T113 T114 T115 T118 T120 T122 T123 T125 T127 T128 T129 T130 T131 
    rust tests failed: every_button_and_page_of_the_panel_has_words_in_english_hindi_and_hinglish 
    test no_command_that_the_app_reads_is_taken_but_open_timer ... ok
    
    failures:
    
    ---- every_button_and_page_of_the_panel_has_words_in_english_hindi_and_hinglish stdout ----
    
    thread 'every_button_and_page_of_the_panel_has_words_in_english_hindi_and_hinglish' (25395) panicked at crates/beekeeper-core/tests/panel.rs:408:5:
    [
        "गाना श\u{941}र\u{942} स\u{947} चलाओ: Some(\"song {\\\"action\\\":\\\"restart\\\"}\"), not song {\"action\":\"seek\"}",
        "gaana shuru se bajao: Some(\"song {\\\"action\\\":\\\"restart\\\"}\"), not song {\"action\":\"seek\"}",
    ]
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        every_button_and_page_of_the_panel_has_words_in_english_hindi_and_hinglish
    
    test result: FAILED. 21 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.23s
    
    error: test failed, to rerun pass `-p beekeeper-core --test panel`
         Running tests/panel_cards.rs (target/debug/build/beekeeper-core/8e2830816954d7c3/out/panel_cards-8e2830816954d7c3)
    
    running 11 tests
    
    notch seen T23: °F in every temperature of the cards and the weather's range
    
    notch seen T25 T27 T28: a chip's temperature and load share one card the first pick leads, with "Load 45%" and the watts
    test fahrenheit_is_shown_in_every_temperature ... ok
    test a_chips_temperature_and_load_make_one_card_that_the_first_pick_leads ... ok
    
    notch seen T29 T30 T31 T33 T36: RAM and VRAM cards with their sizes, watts and network cards, the weather's icon and range, the date card, a low battery in orange
    
         Running tests/scroll_target.rs (target/debug/build/beekeeper-core/1c78b8d2d8c7175a/out/scroll_target-1c78b8d2d8c7175a)
         Running tests/secret.rs (target/debug/build/beekeeper-core/8693f52ce2da52c7/out/secret-8693f52ce2da52c7)
         Running tests/sensitive.rs (target/debug/build/beekeeper-core/dfa38e15524f20ae/out/sensitive-dfa38e15524f20ae)
         Running tests/setup.rs (target/debug/build/beekeeper-core/bc2ea3090f347472/out/setup-bc2ea3090f347472)
         Running tests/smart.rs (target/debug/build/beekeeper-core/e78df29db31814c5/out/smart-e78df29db31814c5)
    test a_live_conversations_own_ideas_are_held_to_guardians_rules has been running for over 60 seconds
    test with_a_monthly_spending_limit_only_a_model_on_this_pc_is_asked ... ok
    test with_keep_questions_here_or_private_words_a_model_sends_nothing_off_this_pc ... ok
    test words_about_the_users_own_things_go_to_no_model_off_this_pc ... ok
    test what_is_saved_on_this_pc_goes_to_no_model_off_it ... ok
    test a_live_conversations_own_ideas_are_held_to_guardians_rules has been running for over 60 seconds
    total 24504
    drwxr-xr-x  4 runner  staff       128 May 24  2022 .
    drwxr-xr-x  7 runner  staff       224 Jan  2 12:08 ..
    -rwxr-xr-x  1 runner  staff  12533472 May 17  2022 libvosk.dylib
    -rw-r--r--  1 runner  staff     12079 May 15  2022 vosk_api.h
notch seen G56: a flat row of glass is dithered: 4 shades
notch seen G40: without a live picture the glass is flat and bluish (30, 29, 47)
notch seen G45: the light comes from the top (37 above, 31 below)
notch seen G53: a band of colour just inside the edge (green over blue -10 there, -18 deeper)
notch seen G42 G76: crystal is lighter than smoked (73 to 56)
notch seen G38 G39: the edge lens splits black and white into colours (125 at the edge, 2 inside)
notch seen G48: a ripple bends what is behind (4016 pixels moved)
notch seen G32: the music bulges the bottom edge (108 loud, 105 quiet)
notch seen G46: a light follows the pointer inside the glass (+19)
notch seen G54: and on the rim by it (+131)
notch seen G5: nothing of the open panel stays under the pill (0 pixels)
notch seen G71: clamped to 1353x572 and 241x64 pixels
notch seen G151: an accent halo flashes as something arrives (+279)
notch seen G41 G42: over red the glass is [133, 29, 33] smoked and [208, 45, 49] crystal
notch seen G40 G64: halfway through a crossfade both pictures show (68, 67)
notch seen G69: the picture behind stays put as the window moves (15 against 175)
notch seen G159: amber 0.47 green to red over a bright screen, 0.76 over a dark one; 12 open, 34 closed
notch seen G176: text shadow [0.3, 0.6, 0.16, 0.0]: bright smoked and crystal, dark crystal and smoked
notch seen G120: a newer version puts a dot on the gear (164 pixels, 164 blue)
notch seen G16: drawn anew at another DPI (28172 pixels)
notch seen G77: an 80% pill beside a 150% panel is 0.80 as wide, and centred
notch seen G96 A46: a lens pops in the kind's colour: sky [12, 30, 35], green [22, 38, 21], red [46, 20, 11], orange [46, 34, 13], ice [12, 30, 35], grey [24, 23, 17]
notch seen G97 A46: the title slides in from the right (10 DIP at 0.12 s), the subtitle follows [0, 2004]
notch seen G96 A47: two rings spread for audio, pad, microphone and camera: [1017, 1017, 1042, 1024], drive 0
notch seen G96 A47: refusals and warnings shake: turned [0.19999999, 0.19999999, 0.08, 0.12, 0.12, 0.12, 0.19999999, 0.12] rad and the padlock 0.24, the others [0.04, 0.04, 0.0]
notch seen G96 A47: a drive drops in and one goes up, caps lock and an update bounce: [-5.153351, 4.200218, 2.1876888, -0.79678726, -3.7413445]
notch seen G96 A47: the thermometer throbs ([646, 496] pixels)
notch seen G96: a cover flips like a card [4, 152], a download's ring closes into a tick [0, 3543], a screenshot flashes [227, 105]
notch seen G95 A11 A12 A13: the icon pops (6577), title then body slide in [1947, 0, 2968], a count (920) and a cross on hover (844)
notch seen G94: the finished timer's icon pulses ([357, 293] pixels)
notch seen G102: the bubbles rest 26 and 69 DIP out, 36 wide: [(25.75, 36.5), (68.75, 36.5)]
notch seen G103: a budding bubble hangs by a neck, then snaps off ([true, false], [[(175.5, 549.0), (563.0, 599.5)], [(175.5, 512.5), (520.0, 556.5), (563.0, 599.5)]])
notch seen G106: halfway out only the nearer bubble shows its logo [0, 302], later both [508, 568]
notch seen G107 G108: the download and the working agent spin, the waiting one breathes: [566, 1055, 584, 0]
notch seen G111: the pill tells the pointed bubble [0, 700], and nothing of them otherwise [0, 0]
notch seen G31: a falling drop's neck reaches the edge, then lets go ([true, false, false])
notch seen G43: the cover's colours glow left and right [-14, -87] and drift (5809 pixels)
notch seen G44: they are the means of its top left and bottom right quarters Some(([255, 0, 0], [0, 0, 255]))
notch seen G79: at 70% of its width the panel's words are 0.70 as far from the middle
notch seen G49: content is cut by the shape as it changes (78004 pixels inside, 0 out)
notch seen G129 G50: the pill fades, blurs and grows out as the panel opens [(2898, 492, 228), (4291, 466, 87), (0, 0, 0)]
notch seen G130: pill to alert: [pill, alert] pixels at 0.3 [3117, 0], at 0.8 [0, 5102]
notch seen G117 G118: closed tabs [25.5, 25.5, 25.5, 25.5, 25.5, 25.5], the open one 69.92383; with Media and Timer off [29.0, 29.0, 29.0, 29.0]; the middle at 343.5 and 343.5; the Agents tab without and with data [false, true]
notch seen G119: the tab's pill slides 313.5, 328.0, 339.0 and stretches by 8 DIP at speed
notch seen G119: a tab's icon grows under the pointer and shrinks pressed [249, 284, 193]
notch seen G120: the gear turns 0.56 rad under the pointer, and the pin lights when on [0, 474]
notch seen G120: GPU over CPU temperature, each in its heat's tint (red and blue pixels above (0, 318), below (359, 0))
notch seen G121 A25: the notifications light the bell and no tab [16, 31], the page lifts 1.5 DIP and the list rises 4 DIP; halfway the pages differ by 0, before 51224
notch seen G125: a round button grows under the pointer and shrinks pressed (top at [370, 368, 372] px)
notch seen G126: early on only the first tiles are in, and the later ones follow [38816, 0, 38824]
notch seen G132: a tile lit fills (48), the moon turns 0.48, the bell wiggles 0.24, the eye blinks [10.0, 14.5], the microphone pops [25.5, 21.5], the snip shrinks pressed [551, 313]
notch seen G131: sub-pages slide and fade across: the mixer 11 143703, programs 112737
notch seen G133: paused the cover shrinks [308, 336], play and pause cross-fade [1797, 0, 2383], skip nudges 3.1 DIP
notch seen G134: 12 dots only while stopped [48, 0], and a bad time shakes the field 4.3 DIP
notch seen G136: held files turn the dashes blue and march them [0, 1868, 1322], the zone grows (top at 53) and its icon bounces 2744
notch seen G127: the panel comes in from the top: halfway [0.61256063, 0.26300746] of the top and bottom
notch seen G128 G26: a new tab's wave comes from its side first: changed [0.071534894, 0.9767164] on the left and right
notch seen A9: a falling drop-down hangs from the screen's edge by a neck that thins: [35.0, 16.0, 0.0]
notch seen A10: [112964, 153146] glow under a new toast, left and right: more where its wave passes
notch seen A30: pointed at, a card's time gives way to an × (1340, 83); pressed it shrinks (192, 0 at its edge)
notch seen A32: a long list has a scrollbar past its edge (478), which steps aside while a card is dragged (0); 3 take a click
notch seen A34: a dragged card shows a trash in the gap (350), a red disc once it would be thrown [0, 2080], and fades past 110 px (148130 of 324472)
notch seen B1: listening, the glass swells from 49470 to 96786 pixels, its edge ripples [11.0, 11.0, 11.0, 11.0, 11.0] and glows (39237)
notch seen B19: 44 deep once said, 121 showing, 44 idle; 438 px of a small wave: the answer shrinks to the pill, still listening
Compiling beekeeper-core v0.1.0 (D:\a\beekeeper-ci\beekeeper-ci\native\crates\beekeeper-core)
   Compiling beekeeper-notch v0.1.0 (D:\a\beekeeper-ci\beekeeper-ci\native\crates\beekeeper-notch)
    Finished `release` profile [optimized] target(s) in 1m 56s
     Running unittests src\lib.rs (target\release\build\beekeeper-notch/3f005982fb04e5d3\out\beekeeper_notch-3f005982fb04e5d3.exe)

running 136 tests
test agenti::tests::rimasto_come_in_t3 ... ok
test animation::tests::a_risparmio_circa_sessanta_al_secondo ... ok
test agenti::tests::settimana_finita_vince_sulla_sessione ... ok
test animation::tests::buoyant_spring_overshoots_and_converges ... ok
test animation::tests::a_new_live_picture_crossfades_in_50_ms_only_while_the_panel_is_open ... ok
test animation::tests::chi_aspetta_non_copre_la_pillola ... ok
test animation::tests::col_mouse_vicino_le_bolle_non_cambiano_posto ... ok
notch seen T40: only the changed digits roll, up when rising; the first show does not roll
test animation::tests::chi_arriva_da_un_colpo_al_vetro ... ok
test animation::tests::i_numeri_scorrono_dalla_parte_giusta ... ok
notch seen T43: a switch turns on with a small bounce, and off without one
notch seen T110: the drum springs to the new minutes
notch seen T26 T81 T107: what the pointer is on lights up and lifts, and lets go
notch seen T93: Programs slides in without a bounce, the CPU/RAM thumb with a small one
test animation::tests::gli_interruttori_e_la_ruota_rimbalzano_e_il_mouse_accende_quel_che_tocca ... ok
notch seen T76: playing again, the cover springs back to full size
test animation::tests::dal_bordo_cade_solo_cio_che_si_collega_o_arriva ... ok
test animation::tests::i_programmi_scivolano_dentro_e_la_copertina_rimbalza ... ok
test animation::tests::i_puntini_di_microfono_e_camera_saltano_fuori ... ok
test animation::tests::in_coda_ne_restano_tre_e_di_un_argomento_l_ultimo ... ok
test animation::tests::il_timer_finito_fa_dondolare_la_sua_icona ... ok
test animation::tests::il_vetro_prende_il_colore_di_chi_parla ... ok
notch seen T107: one turn of the ring is 60 minutes, in the drum's steps, stopping at both ends
test animation::tests::l_anello_si_gira_come_una_manopola ... ok
notch seen T80: the seek bar eases a quarter of the way a frame, and jumps when off by over 18%
test animation::tests::l_anello_del_timer_scivola_al_suo_posto ... ok
notch seen T106: the timer's ring drains with the time left, else shows the minutes, springing there
test animation::tests::il_bordo_resta_acceso_finche_non_si_risponde ... ok
test animation::tests::la_barra_del_brano_scivola_e_l_anello_del_timer_si_svuota ... ok
test animation::tests::in_gioco_scende_solo_per_gli_avvisi ... ok
test animation::tests::la_larghezza_precede_l_altezza_e_chiudendo_non_rimbalza ... ok
test animation::tests::la_forma_di_ogni_stato_e_quella_dell_originale ... ok
test animation::tests::le_bolle_scelgono_cosa_mostrare ... ok
test animation::tests::le_bolle_escono_rimbalzando_e_cambiano_lato_passando_da_dentro ... ok
test animation::tests::le_barre_la_luce_e_il_colore_scivolano ... ok
test animation::tests::le_richieste_ci_stanno_sempre_nel_vetro ... ok
test animation::tests::la_notifica_di_t3_non_copre_l_avviso ... ok
test animation::tests::le_piccole_cose_durano_quanto_nell_originale ... ok
test animation::tests::le_bolle_stanno_sempre_dentro_lo_spazio ... ok
notch seen T17: the microphone's dot pops out with a bounce and goes back
test animation::tests::le_spie_di_microfono_e_webcam_saltano_fuori_e_rientrano ... ok
test animation::tests::le_tessere_entrano_una_dopo_l_altra_e_copiato_dura_poco ... ok
test animation::tests::le_viste_entrano_con_un_rimbalzo_ed_escono_senza ... ok
test animation::tests::ogni_monitor_si_muove_uguale ... ok
notch seen T110: the drum runs 1 to 30 minutes, then in 5-minute steps to 180
test animation::tests::selettore_dei_minuti ... ok
test animation::tests::motion_state_settles_at_idle ... ok
test animation::tests::si_richiude_senza_rimbalzo ... ok
test animation::tests::senza_animazioni_tutto_e_subito_al_suo_posto ... ok
test animation::tests::ogni_agente_che_aspetta_ha_la_sua_riga ... ok
test animation::tests::si_risponde_a_una_richiesta_alla_volta ... ok
test animation::tests::un_avviso_arrivato_prima_del_primo_fotogramma_si_vede ... ok
test animation::tests::ogni_avviso_resta_il_suo_tempo_e_rimbalza_solo_entrando ... ok
test animation::tests::un_avviso_scaduto_si_ritira_anche_con_tutto_fermo ... ok
test animation::tests::un_agente_finito_resta_fermo_dove_era ... ok
test appunti::tests::anteprima_pulita ... ok
test backdrop::tests::blur_spreads_a_bright_stripe ... ok
test backdrop::tests::clipped_region_clamps_to_edge ... ok
test backdrop::tests::da_chiusi_si_rifa_solo_la_parte_in_vista ... ok
test backdrop::tests::dwm_blackbox_detector_catches_solid_black_cliff_without_false_positives ... ok
test backdrop::tests::il_vetro_non_mostra_se_stesso ... ok
test backdrop::tests::it_looks_less_often_when_closed_and_when_saving ... ok
test backdrop::tests::l_impronta_vede_un_pixel_solo_e_ignora_il_margine ... ok
test backdrop::tests::live_backdrop_latency ... ignored
notch seen T70 T122: a finished download shows 4.5 s, who uses the microphone 2.4 s
test animation::tests::un_file_arrivato_e_chi_usa_il_microfono_restano_il_loro_tempo ... ok
test backdrop::tests::saturation_boost_increases_chroma ... ok
test animation::tests::una_notifica_dura_quanto_scelto_e_a_pannello_aperto_non_scende ... ok
test backdrop::tests::solid_region_stays_solid_and_opaque ... ok
test backdrop::tests::the_same_picture_again_is_not_published ... ok
test backdrop::tests::a_plain_screen_copy_can_stand_in_for_the_duplication ... ok
test backdrop::tests::live_duplication_smoke_check ... ok
test caratteri::tests::la_memoria_non_cresce_e_non_sbaglia ... ok
test casa::tests::carte_e_porte ... ok
test casa::tests::ogni_voce_ha_la_sua_icona ... ok
test eventi::tests::ogni_avviso_porta_al_posto_giusto ... ok
test eventi::tests::un_avviso_e_grande_quanto_il_suo_testo ... ok
test feed::tests::a_new_unread_notification_drops_down_but_not_the_first_push ... ok
test feed::tests::a_new_wait_drops_its_card_once_and_the_app_says_the_rest ... ok
test feed::tests::a_snapshot_fills_what_the_pages_draw ... ok
test feed::tests::agents_and_settings_map_onto_the_drawing ... ok
test feed::tests::once_the_answer_is_said_the_glass_is_the_pill_until_something_new ... ok
test feed::tests::with_no_city_the_system_page_asks_for_one ... ok
test gpu::tests::a_compiled_shader_is_kept_for_the_next_start ... ok
test gpu::tests::lo_sfondo_vecchio_non_si_riscrive_con_misure_nuove ... ok
notch seen T133: at most 256 icons are kept, and those on their way stay
test iconapp::tests::l_archivio_tiene_al_piu_256_icone ... ok
notch seen T133: programs' own shell icons, 64 px, made on a thread of their own
test iconapp::tests::the_shell_gives_programs_their_icon_and_pictures_a_thumbnail ... ok
test iconapp::tests::un_processo_vale_il_suo_programma ... ok
test icone::tests::nessuna_icona_mancante ... ok
test lingua::tests::niente_testi_senza_traduzione ... ok
test lingua::tests::riempie_i_segnaposto ... ok
notch seen T132: each agent's logo, by its name
test loghi::tests::ogni_agente_ha_il_suo_logo ... ok
notch seen T23: the pill's clock and the timer's "ends at" follow the 12-hour setting
test monitors::tests::il_dodici_ore_conta_da_dodici ... ok
notch seen T119: the download bubble's arc turns 2.9 rad a second
test pannelli::tests::chi_scarica_gira_di_continuo ... ok
notch seen T89: fixed disks take turns every 4 s
notch seen T94: program bars against the heaviest, CPU not under 4%
test pannelli::tests::i_dischi_si_danno_il_cambio_e_le_barre_hanno_un_pieno ... ok
notch seen T49: the brightness slider's sun is dim under half
notch seen T109: the reset arrow spins while pressed
test pannelli::tests::il_sole_fioco_e_la_freccia_che_gira ... ok
test pannelli::tests::la_bolla_delle_notifiche_dice_chi_scrive ... ok
notch seen T76: the cover draws back to 92% while paused
notch seen T81: play and pause morph by size and fade, the skip arrows nudge 4 px when pressed
test pannelli::tests::la_copertina_in_pausa_si_ritira_e_i_tasti_si_trasformano ... ok
test pannelli::tests::la_copertina_si_gira_come_una_carta ... ok
test pannelli::tests::la_schermata_lampeggia_di_bianco_e_si_posa ... ok
notch seen T24 T102: cards come in one after another, each rising 6 px
test pannelli::tests::le_carte_entrano_una_dopo_l_altra_salendo ... ok
notch seen T42: a tile enters from 88%, grows 1.2% under the pointer and shrinks 3.5% pressed
test pannelli::tests::le_caselle_entrano_rispondono_al_mouse_e_si_premono ... ok
test pannelli::tests::le_icone_saltano_fuori_e_le_righe_scivolano_dentro ... ok
test pannelli::tests::le_icone_seguono_il_volume_l_uscita_e_il_tempo ... ok
notch seen T43: the moon turns in, the bell shakes, the eye dips, the mic pops, the snip squeezes
test pannelli::tests::ogni_casella_ha_il_suo_gesto_mentre_cambia ... ok
test parole::tests::segue_il_tempo_e_tace_nelle_pause ... ok
test pile::tests::all_apertura_entrano_a_cascata_e_le_nuove_scendono_dall_alto ... ok
test pile::tests::il_tempo_parla_la_lingua_scelta ... ok
test pile::tests::scartando_restano_le_altre ... ok
test pile::tests::si_apre_e_si_richiude ... ok
test pile::tests::si_trascina_via ... ok
test pile::tests::una_pila_per_app ... ok
test renderer::tests::the_timer_ring_takes_the_mouse_on_its_band_only ... ok
test richiesta::tests::andando_a_capo_non_si_perde_niente ... ok
test richiesta::tests::le_domande_intere_si_scelgono_da_qui ... ok
test richiesta::tests::si_dice_di_si_solo_a_quello_che_si_vede_tutto ... ok
notch seen B18: the screen's glass: [255, 255, 255, 255] along the sides, 0 in the middle, 0 tinted pixels, 1832 pixels bent along the top, steps 136 behind and 24 through it, 412 lit, 26176 pixels of glass and 40147 with the voice, 927 swayed in 0.5 s, frost 34
test rim::tests::the_glass_round_the_screen_bends_what_is_behind_and_has_no_colour_of_its_own ... ok
test ripiano::tests::giro_completo_con_file_veri ... ok
test ripiano::tests::mai_sposta ... ok
test schermi::tests::capisce_se_il_gioco_tiene_il_mouse ... ok
test schermi::tests::il_bordo_in_alto_chiama_il_notch ... ok
test schermi::tests::sceglie_lo_schermo ... ok
test schermi::tests::si_scansa_solo_se_una_finestra_gli_arriva_sotto ... ok
[Schermo { id: "\\\\?\\DISPLAY#MSH062E#5&1a097cd8&0&UID5527112#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}", nome: "HyperVMonitor", sorgente: "\\\\.\\DISPLAY1", area: RECT { left: 0, top: 0, right: 1024, bottom: 768 }, principale: true, h: 65537 }] 64 Hz
test schermi::tests::trova_gli_schermi_veri ... ok
test t3::tests::durate_leggibili ... ok
test t3::tests::le_righe_dell_elenco_seguono_la_conversazione ... ok
notch seen T3: temperatures tint smoothly from cool to coral, the CPU eight degrees later
test theme::tests::il_colore_segue_la_temperatura ... ok
notch seen T127: ring colours run green, yellow, coral with use, with no jump
test theme::tests::la_quota_va_dal_verde_al_corallo_e_i_colori_scuri_si_accendono ... ok
test timer::tests::l_orologio ... ok
test view::tests::the_settings_reach_the_glass ... ok
test voci::tests::al_massimo_quattro ... ok
test voci::tests::l_arco_arriva_dove_deve ... ok
notch seen T12: the pill is as wide as what it shows, at most 512, and drops the last picks
test voci::tests::la_pillola_si_allarga_con_quello_che_mostra ... ok
notch seen T12: the pill is measured again only when what it says changes
test voci::tests::la_pillola_si_rimisura_solo_quando_cambia_quello_che_c_e_scritto ... ok
test voci::tests::nell_ordine_scelto_e_senza_ripetere_la_sigla ... ok
test voci::tests::si_sceglie_l_agente ... ok
test voice::tests::long_words_keep_their_end_and_the_glass_stays_in_its_canvas ... ok
test voice::tests::the_glass_shows_only_when_there_is_something ... ok
test window::scrivania::a_window_to_step_aside_for ... ok
notch seen G56: a flat row of glass is dithered: 4 shades
notch seen G40: without a live picture the glass is flat and bluish (30, 29, 47)
notch seen G45: the light comes from the top (37 above, 31 below)
notch seen G53: a band of colour just inside the edge (green over blue -10 there, -18 deeper)
notch seen G42 G76: crystal is lighter than smoked (73 to 56)
notch seen G38 G39: the edge lens splits black and white into colours (125 at the edge, 2 inside)
notch seen G48: a ripple bends what is behind (4016 pixels moved)
notch seen G32: the music bulges the bottom edge (108 loud, 105 quiet)
notch seen G46: a light follows the pointer inside the glass (+19)
notch seen G54: and on the rim by it (+131)
notch seen G5: nothing of the open panel stays under the pill (0 pixels)
notch seen G71: clamped to 1353x572 and 241x64 pixels
notch seen G151: an accent halo flashes as something arrives (+279)
notch seen G41 G42: over red the glass is [133, 29, 33] smoked and [208, 45, 49] crystal
notch seen G40 G64: halfway through a crossfade both pictures show (68, 67)
notch seen G69: the picture behind stays put as the window moves (15 against 175)
notch seen G159: amber 0.47 green to red over a bright screen, 0.76 over a dark one; 12 open, 34 closed
notch seen G176: text shadow [0.3, 0.6, 0.16, 0.0]: bright smoked and crystal, dark crystal and smoked
notch seen G120: a newer version puts a dot on the gear (164 pixels, 164 blue)
notch seen G16: drawn anew at another DPI (28172 pixels)
notch seen G77: an 80% pill beside a 150% panel is 0.80 as wide, and centred
test banco::the_shader_lights_bends_and_dithers_the_glass ... ok
test window::tests::a_flick_is_forgotten_when_held_still ... ok
test window::tests::a_maximised_editor_is_not_full_screen ... ok
test window::tests::it_follows_the_pointer_after_three_looks_or_at_once_at_the_top ... ok
test window::tests::saver_saves_smooth_never_auto_on_battery ... ok
notch seen T67: the brightness bar only for changes made from the notch
test window::tests::solo_la_luminosita_cambiata_dal_notch_mostra_la_barra ... ok
test banco::moto::the_glass_moves_as_it_should has been running for over 60 seconds
test banco::the_glass_draws_each_state_and_swells_for_the_voice has been running for over 60 seconds
test window::scrivania::on_a_real_desktop_the_notch_behaves has been running for over 60 seconds
notch seen G96 A46: a lens pops in the kind's colour: sky [12, 30, 35], green [22, 38, 21], red [46, 20, 11], orange [46, 34, 13], ice [12, 30, 35], grey [24, 23, 17]
notch seen G97 A46: the title slides in from the right (10 DIP at 0.12 s), the subtitle follows [0, 2004]
notch seen G96 A47: two rings spread for audio, pad, microphone and camera: [1017, 1017, 1042, 1024], drive 0
notch seen G96 A47: refusals and warnings shake: turned [0.19999999, 0.19999999, 0.08, 0.12, 0.12, 0.12, 0.19999999, 0.12] rad and the padlock 0.24, the others [0.04, 0.04, 0.0]
notch seen G96 A47: a drive drops in and one goes up, caps lock and an update bounce: [-5.153351, 4.200218, 2.1876888, -0.79678726, -3.7413445]
notch seen G96 A47: the thermometer throbs ([646, 496] pixels)
notch seen G96: a cover flips like a card [4, 152], a download's ring closes into a tick [0, 3543], a screenshot flashes [227, 105]
notch seen G95 A11 A12 A13: the icon pops (6577), title then body slide in [1947, 0, 2968], a count (920) and a cross on hover (844)
notch seen G94: the finished timer's icon pulses ([357, 293] pixels)
notch seen G102: the bubbles rest 26 and 69 DIP out, 36 wide: [(25.75, 36.5), (68.75, 36.5)]
notch seen G103: a budding bubble hangs by a neck, then snaps off ([true, false], [[(175.5, 549.0), (563.0, 599.5)], [(175.5, 512.5), (520.0, 556.5), (563.0, 599.5)]])
notch seen G106: halfway out only the nearer bubble shows its logo [0, 302], later both [508, 568]
notch seen G107 G108: the download and the working agent spin, the waiting one breathes: [566, 1055, 584, 0]
notch seen G111: the pill tells the pointed bubble [0, 700], and nothing of them otherwise [0, 0]
notch seen G31: a falling drop's neck reaches the edge, then lets go ([true, false, false])
notch seen G43: the cover's colours glow left and right [-14, -87] and drift (5809 pixels)
notch seen G44: they are the means of its top left and bottom right quarters Some(([255, 0, 0], [0, 0, 255]))
notch seen G79: at 70% of its width the panel's words are 0.70 as far from the middle
notch seen G49: content is cut by the shape as it changes (78004 pixels inside, 0 out)
notch seen G129 G50: the pill fades, blurs and grows out as the panel opens [(2898, 492, 228), (4291, 466, 87), (0, 0, 0)]
notch seen G130: pill to alert: [pill, alert] pixels at 0.3 [3117, 0], at 0.8 [0, 5102]
notch seen G117 G118: closed tabs [25.5, 25.5, 25.5, 25.5, 25.5, 25.5], the open one 69.92383; with Media and Timer off [29.0, 29.0, 29.0, 29.0]; the middle at 343.5 and 343.5; the Agents tab without and with data [false, true]
notch seen G119: the tab's pill slides 313.5, 328.0, 339.0 and stretches by 8 DIP at speed
notch seen G119: a tab's icon grows under the pointer and shrinks pressed [249, 284, 193]
notch seen G120: the gear turns 0.56 rad under the pointer, and the pin lights when on [0, 474]
notch seen G120: GPU over CPU temperature, each in its heat's tint (red and blue pixels above (0, 318), below (359, 0))
notch seen G121 A25: the notifications light the bell and no tab [16, 31], the page lifts 1.5 DIP and the list rises 4 DIP; halfway the pages differ by 0, before 51224
notch seen G125: a round button grows under the pointer and shrinks pressed (top at [370, 368, 372] px)
notch seen G126: early on only the first tiles are in, and the later ones follow [38816, 0, 38824]
notch seen G132: a tile lit fills (48), the moon turns 0.48, the bell wiggles 0.24, the eye blinks [10.0, 14.5], the microphone pops [25.5, 21.5], the snip shrinks pressed [551, 313]
notch seen G131: sub-pages slide and fade across: the mixer 11 143703, programs 112737
notch seen G133: paused the cover shrinks [308, 336], play and pause cross-fade [1797, 0, 2383], skip nudges 3.1 DIP
notch seen G134: 12 dots only while stopped [48, 0], and a bad time shakes the field 4.3 DIP
notch seen G136: held files turn the dashes blue and march them [0, 1868, 1322], the zone grows (top at 53) and its icon bounces 2744
notch seen G127: the panel comes in from the top: halfway [0.61256063, 0.26300746] of the top and bottom
notch seen G128 G26: a new tab's wave comes from its side first: changed [0.071534894, 0.9767164] on the left and right
notch seen A9: a falling drop-down hangs from the screen's edge by a neck that thins: [35.0, 16.0, 0.0]
notch seen A10: [112964, 153146] glow under a new toast, left and right: more where its wave passes
notch seen A30: pointed at, a card's time gives way to an × (1340, 83); pressed it shrinks (192, 0 at its edge)
notch seen A32: a long list has a scrollbar past its edge (478), which steps aside while a card is dragged (0); 3 take a click
notch seen A34: a dragged card shows a trash in the gap (350), a red disc once it would be thrown [0, 2080], and fades past 110 px (148130 of 324472)
notch seen B1: listening, the glass swells from 49470 to 96786 pixels, its edge ripples [11.0, 11.0, 11.0, 11.0, 11.0] and glows (39237)
notch seen B19: 44 deep once said, 121 showing, 44 idle; 438 px of a small wave: the answer shrinks to the pill, still listening
test banco::moto::the_glass_moves_as_it_should ... ok
test banco::the_glass_draws_each_state_and_swells_for_the_voice ... ok
notch info: start returned after 6 ms, the glass was drawn after 850 ms
notch info: 20 waits on the compositor clock took 327 ms
notch seen G1: the app does not wait for the glass to start
notch seen G1 G2: an input window and a glass window: layered, click-through, topmost, tool, never active
notch seen G4: the glass takes its pixels from UpdateLayeredWindow, not from a swap chain
notch seen G3: the pill is centred at the top edge of the screen
notch seen G8: it did not take the focus
notch seen G3: the canvas is 688x300 at the screen's scale (688x300 at 1)
not
search 1: last word to action 415 ms (silence waited -824, recognition 1087, action 136, ended-Search-behind0-reread2-gap379-read379), to Google's page 3187 ms (budget 500)
search 2: last word to action 984 ms (silence waited -825, recognition 1504, action 245, ended-Search-behind280-reread2-gap607-read589), to Google's page 1316 ms (budget 500)
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=failure test=failure build=success photo=success vosk=success sherpa=success bundle=success notch=failure original=success installed=success latency=success listenbench=success
    notch rows seen: A9 A10 A11 A12 A13 A24 A25 A30 A32 A34 A46 A47 A48 A49 A50 A53 A56 A57 A65 A68 A90 A91 A92 A93 A94 A96 A97 A98 A99 A100 A101 A103 A139 A140 A141 A142 A143 A144 A145 A146 A147 A148 A152 A153 A154 A155 A163 A170 B1 B3 B8 B10 B11 B18 B19 G1 G2 G3 G4 G5 G6 G7 G8 G10 G11 G14 G16 G17 G18 G19 G20 G21 G22 G23 G24 G26 G31 G32 G38 G39 G40 G41 G42 G43 G44 G45 G46 G47 G48 G49 G50 G53 G54 G56 G57 G58 G59 G60 G63 G64 G68 G69 G71 G76 G77 G78 G79 G94 G95 G96 G97 G98 G99 G100 G102 G103 G106 G107 G108 G111 G112 G113 G114 G115 G117 G118 G119 G120 G121 G123 G124 G125 G126 G127 G128 G129 G130 G131 G132 G133 G134 G136 G151 G155 G156 G157 G159 G160 G161 G162 G163 G164 G165 G166 G167 G168 G169 G170 G171 G176 G186 G187 G189 G205 T1 T3 T4 T5 T6 T7 T8 T9 T10 T11 T12 T13 T14 T15 T16 T17 T18 T19 T23 T24 T25 T26 T27 T28 T29 T30 T31 T32 T33 T34 T35 T36 T37 T38 T39 T40 T41 T42 T43 T44 T46 T47 T48 T49 T50 T51 T52 T53 T54 T55 T56 T57 T59 T60 T61 T62 T63 T64 T65 T66 T67 T68 T70 T72 T76 T77 T78 T79 T80 T81 T82 T83 T84 T85 T86 T88 T89 T90 T91 T92 T93 T94 T96 T97 T98 T100 T102 T103 T104 T105 T106 T107 T109 T110 T111 T112 T113 T114 T115 T116 T117 T118 T119 T120 T121 T122 T123 T124 T125 T127 T128 T129 T130 T131 T132 T133 
    search 1: last word to action 415 ms (silence waited -824, recognition 1087, action 136, ended-Search-behind0-reread2-gap379-read379), to Google's page 3187 ms (budget 500)
    search 2: last word to action 984 ms (silence waited -825, recognition 1504, action 245, ended-Search-behind280-reread2-gap607-read589), to Google's page 1316 ms (budget 500)
    rust tests failed: every_button_and_page_of_the_panel_has_words_in_english_hindi_and_hinglish window::scrivania::on_a_real_desktop_the_notch_behaves 
    notch FAILED A24: collapsing closes the list: opened again, the panel shows its tabs (opened true, list true)
    notch FAILED B18: the glass is drawn 20 times a second while it listens
    notch unseen A139: a repeated key sent by the test was taken as a new press
    notch unseen A94: no drop-down of the notch seen here
    notch unseen B9: 946 MB private (1139 MB working set) in 10 processes, 313 ms of processor in 10 s, idle
    release: notch info: start returned after 6 ms, the glass was drawn after 850 ms
    release: notch info: 20 waits on the compositor clock took 327 ms
    release: notch seen G161: on the side of the pill by a bubble it opens after Some(651) ms
    release: notch seen G161: with a row waiting under it, resting on the pill opens it after Some(667) ms
    release: notch seen B3: idle processor time in 10 s, ours 46 ms (24 frames, 0 ms with no notch), LiquidNotch 156 ms
    release: notch seen B3: pointer on the pill to the panel, ours 376 ms, LiquidNotch 392 ms
    release: thread 'window::scrivania::on_a_real_desktop_the_notch_behaves' (1972) panicked at crates\beekeeper-notch\src\scrivania.rs:647:5:
    release: notch info: start returned after 6 ms, the glass was drawn after 850 ms
    installed: installer exit 0
    installed: installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
    installed: took over the old notes
    installed: starts at sign-in
    installed: uninstalled
    cold start ms: setup 509, ready 672 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 13 | 29 | 18 | 26 | 22 | 100 |
    | listening | 109 | 95 | 42 | 52 | 51 | 300 |
    | silence waited | 227 | 183 | 193 | 203 | 173 | - |
    | recognition | 115 | 86 | 101 | 94 | 125 | - |
    | action | 41 | 13 | 5 | 7 | 7 | - |
    | last word to action | 401 | 301 | 314 | 320 | 315 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 3905 ms
    -	933	193	300	300	133	datetime	What time is it?
    -	1350	116	116	100	110	open-website	Open YouTube in Brave Browser
    -	616	-204	169	100	109	open-app	Open Notepad
    -	920	-75	300	300	127	timer	set a timer for five minutes
    -	475	181	181	100	121	volume	turn up the volume
    -	1177	177	300	300	117	weather	What's the weather today?
    -	1141	181	300	300	121	screenshot	take a screenshot
    -	965	145	145	80	105	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 121 and 133 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 4486 ms
    wake: 79 ms of audio after the phrase, then 40 ms of work
    119	-	-	-	-	348	-	
    wake: 339 ms of audio after the phrase, then 50 ms of work
    389	725	160	311	311	233	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 51 ms of work
    390	688	156	156	111	247	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 50 ms of work
    389	820	140	140	91	316	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 56 ms of work
    395	776	101	101	91	247	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 156 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 247 and 316 ms
    webview fake microphone: False
    latency: setup 509
    latency: ready 672
    latency: start hotkey
    latency: shown 13
    latency: listening 109
    latency: listening 144
    latency: heard 1408
    latency: words 1409
    latency: decoded 1518
    latency: ended-Soon-behind0-reread0-gap205-read202 1522
    latency: recognized 1523
    latency: asked 1541
    latency: zone 1550
    latency: acted 1582
    latency: start hotkey
    latency: shown 29
    latency: listening 95
    latency: listening 100
    latency: heard 1350
    latency: words 1357
    latency: decoded 1431
    latency: ended-Soon-behind0-reread0-gap164-read154 1435
    latency: recognized 1436
    latency: asked 1455
    latency: zone 1464
    latency: acted 1468
    latency: start hotkey
    latency: shown 18
    latency: listening 42
    latency: listening 67
    test no_command_that_the_app_reads_is_taken_but_open_timer ... ok
    
    failures:
    
    ---- every_button_and_page_of_the_panel_has_words_in_english_hindi_and_hinglish stdout ----
    
    thread 'every_button_and_page_of_the_panel_has_words_in_english_hindi_and_hinglish' (3440) panicked at crates\beekeeper-core\tests\panel.rs:408:5:
    [
        "गाना श\u{941}र\u{942} स\u{947} चलाओ: Some(\"song {\\\"action\\\":\\\"restart\\\"}\"), not song {\"action\":\"seek\"}",
        "gaana shuru se bajao: Some(\"song {\\\"action\\\":\\\"restart\\\"}\"), not song {\"action\":\"seek\"}",
    ]
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        every_button_and_page_of_the_panel_has_words_in_english_hindi_and_hinglish
    
    test result: FAILED. 21 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.87s
    
    error: test failed, to rerun pass `-p beekeeper-core --test panel`
         Running tests\panel_cards.rs (target\debug\build\beekeeper-core/66f2947bcb46c3ad\out\panel_cards-66f2947bcb46c3ad.exe)
    
    running 11 tests
    
    notch seen T23: forecast hours read "2 PM" on the 12-hour clock, "14:00" on the 24-hour one
    
    notch seen T23: °F in every temperature of the cards and the weather's range
    test forecast_hours_follow_the_clock ... ok
    
    notch seen T29 T30 T31 T33 T36: RAM and VRAM cards with their sizes, watts and network cards, the weather's icon and range, the date card, a low battery in orange
    
    notch seen T25 T27 T28: a chip's temperature and load share one card the first pick leads, with "Load 45%" and the watts
         Running tests\scroll_target.rs (target\debug\build\beekeeper-core/028a7fb3cd08adcf\out\scroll_target-028a7fb3cd08adcf.exe)
         Running tests\secret.rs (target\debug\build\beekeeper-core/74950204e5e48f66\out\secret-74950204e5e48f66.exe)
         Running tests\sensitive.rs (target\debug\build\beekeeper-core/15ca1c8c44b55ddc\out\sensitive-15ca1c8c44b55ddc.exe)
         Running tests\setup.rs (target\debug\build\beekeeper-core/1016f763dd1d769c\out\setup-1016f763dd1d769c.exe)
         Running tests\smart.rs (target\debug\build\beekeeper-core/f0ddcff5685cee05\out\smart-f0ddcff5685cee05.exe)
    test a_live_conversations_own_ideas_are_held_to_guardians_rules has been running for over 60 seconds
    test with_keep_questions_here_or_private_words_a_model_sends_nothing_off_this_pc ... ok
    test words_about_the_users_own_things_go_to_no_model_off_this_pc ... ok
    test with_a_monthly_spending_limit_only_a_model_on_this_pc_is_asked ... ok
    test what_is_saved_on_this_pc_goes_to_no_model_off_it ... ok
    test a_live_conversations_own_ideas_are_held_to_guardians_rules has been running for over 60 seconds
    total 68656
    drwxr-xr-x 1 runneradmin 197121        0 Dec 14  2022 .
    drwxr-xr-x 1 runneradmin 197121        0 Jan  2 12:11 ..
    -rwxr-xr-x 1 runneradmin 197121   606425 Dec 14  2022 libgcc_s_seh-1.dll
    -rwxr-xr-x 1 runneradmin 197121 26619146 Dec 14  2022 libstdc++-6.dll
    -rwxr-xr-x 1 runneradmin 197121 26447872 Dec 14  2022 libvosk.dll
    -rw-r--r-- 1 runneradmin 197121 16230308 Dec 14  2022 libvosk.lib
    -rwxr-xr-x 1 runneradmin 197121   366907 Dec 14  2022 libwinpthread-1.dll
    -rw-r--r-- 1 runneradmin 197121    12445 Dec 14  2022 vosk_api.h
- e2e flaky: Pin opens a window of its own that outlives the Studio and answers to the mouse: Error: expect(received).toBe(expected) // Object.is equality | Expected: 1 | Received: 0

Unit tests: 4 of 36924 failed, 5 failing files or specs

End to end: 153 passed, 2 failed, 1 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## e2e passed only on a retry (make these steady)
- studio.spec.ts: Pin opens a window of its own that outlives the Studio and answers to the mouse

## tests/unit/renderer/components.test.tsx (unit, 2 failing)
- Toggle stretches its knob while it is pressed on the knob, and lets it go when the press ends: AssertionError: expected 'scale(0.76) scaleX(1.28) scaleY(1.08)' to contain 'scaleX(1.12)' | Ignored nodes: comments, script, style | <html> | <head /> | <body> | <div>
- Toggle stretches its knob while it is pressed on the switch, and lets it go when the press ends: AssertionError: expected 'scale(0.76) scaleX(1.28) scaleY(1.08)' to contain 'scaleX(1.12)' | Ignored nodes: comments, script, style | <html> | <head /> | <body> | <div>

## tests/unit/renderer/settings/app.test.tsx (unit, 1 failing)
- Settings window reaches the Memory page, and its switches, with the keyboard alone: Error: expect(element).toHaveAccessibleName() | Expected element to have accessible name: | More about Remember what I ask Beekeeper to remember | Received: | More about Save conversation history | at Proxy.__VITEST_EXTEND_ASSERTION__ (file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/index.CZzC1gGg.js:2299:12)

## tests/unit/renderer/settings/memory.test.tsx (unit, 1 failing)
- Memory page: a switch that could not be saved while the user was on another page says it next to the switch that it was about, and not next to the other, when the user comes back: AssertionError: expected [ 'switch', 'switch', 'alert', …(4) ] to deeply equal [ 'switch', 'switch', 'alert', …(2) ] | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/renderer/settings/memory.test.tsx:623:25 | at async file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:20

## tests/e2e/redesign.spec.ts (e2e, 1 failing)
- switches and segments squish under a press, and the large title shrinks away on scroll: Error: locator.evaluate: Error: strict mode violation: locator('.bk-page-bar') resolved to 2 elements: | 1) <div aria-hidden="true" class="bk-page-bar pointer-events-none sticky top-0 z-10 -mb-11 flex h-11 items-center justify-center text-[14px] font-semibold text-fg">Privacy</div> aka locator('div').filter({ hasText: /^Privacy$/ }) | 2) <div aria-hidden="true" class="bk-page-bar pointer-events-none sticky top-0 z-10 -mb-11 flex h-11 items-center justify-center text-[14px] font-semibold text-fg">Voice</div> aka getByText('Voice', { exact: true }).nth(1) | Call log: | - waiting for locator('.bk-page-bar')

## tests/e2e/settings.spec.ts (e2e, 1 failing)
- changes apply instantly and persist across a restart: TimeoutError: locator.click: Timeout 30000ms exceeded. | Call log: | - waiting for getByRole('radio', { name: 'Dark' })

## verify:windows failures

No check failed.
