# Windows test of hive-all f7c798e: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/53278626166

- install: success
- typecheck: success
- lint: failure
- unit: failure
- windows: success
- installer: success
- e2e: success

## native (Rust app)
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 3562 ms
-	956	216	300	300	156	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1363	141	141	100	123	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	632	197	197	100	137	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	945	-76	300	300	145	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	507	196	196	100	136	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1204	204	300	300	144	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1182	222	300	300	162	screenshot	Take a screenshot	D:\a\_temp\bench\said\16.wav
-	1009	189	189	80	149	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 300 ms; of it, silence waited for 300 and 300 ms; longest decode 145 and 162 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 4009 ms
wake: 79 ms of audio after the phrase, then 39 ms of work
118	-	-	-	-	409	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 47 ms of work
386	759	176	311	311	261	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 49 ms of work
388	724	177	177	111	270	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 50 ms of work
389	821	159	159	91	321	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 50 ms of work
389	808	102	102	91	262	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 177 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 270 and 321 ms
installer exit 0
installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
took over the old notes
starts at sign-in
uninstalled
cold start ms: setup 613, ready 812 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 30 | 33 | 40 | 32 | 35 | 100 |
| listening | 130 | 88 | 67 | 58 | 70 | 300 |
| silence waited | 223 | 255 | 220 | 234 | 258 | - |
| recognition | 102 | 68 | 82 | 69 | 109 | - |
| action | 52 | 18 | 9 | 9 | 11 | - |
| last word to action | 407 | 363 | 330 | 329 | 397 | 150 |
- Linux: present=yes pages=success contract=success clippy=failure test=failure build=success photo=skipped vosk=success sherpa=success bundle=skipped notch=skipped original=skipped installed=skipped latency=skipped listenbench=skipped
    notch rows seen: A170 T1 T4 T5 T6 T7 T8 T9 T10 T11 T13 T14 T15 T19 T22 T23 T25 T27 T28 T29 T30 T31 T32 T33 T34 T35 T36 T52 T60 T72 T80 T83 T84 T85 T86 T88 T89 T92 T94 T95 T97 T99 T103 T104 T105 T109 T113 T114 T115 T118 T120 T122 T123 T125 T127 T128 T129 T130 T131 
    rust tests failed: a_spoken_search_acts_almost_as_soon_as_the_speaker_stops an_unread_request_is_searched_only_when_typed commands::notch::tests::the_notch_is_asked_in_english_and_hindi every_button_and_page_of_the_panel_has_words_in_english_hindi_and_hinglish the_header_shows_both_temperatures_or_what_stands_in_for_them 
    error: method `next` can be confused for the standard trait method `std::iter::Iterator::next`
      --> crates/beekeeper-platform/src/live.rs:65:5
       |
    65 | /     pub fn next(&mut self) -> Result<Option<String>, FetchError> {
    66 | |         if let Err(error) = self.0.flush()
    67 | |             && !waits(&error)
    ...  |
    88 | |     }
       | |_____^
    --
    error: could not compile `beekeeper-platform` (lib) due to 1 previous error
    warning: build failed, waiting for other jobs to finish...
    test commands::this_pc::tests::words_are_kept_as_the_app_keeps_them ... ok
    
    failures:
    
    ---- commands::notch::tests::the_notch_is_asked_in_english_and_hindi stdout ----
    
    thread 'commands::notch::tests::the_notch_is_asked_in_english_and_hindi' (7280) panicked at crates/beekeeper-core/src/commands/notch.rs:753:13:
    assertion `left == right` failed: शेल्फ़ की पहली फ़ाइल खोलो
      left: Some(("open-app", Object {"query": String("shelf pahli fail")}))
     right: Some(("notch-open-file", Object {"number": Number(1)}))
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        commands::notch::tests::the_notch_is_asked_in_english_and_hindi
    
    test result: FAILED. 211 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.75s
    
    error: test failed, to rerun pass `-p beekeeper-core --lib`
         Running tests/actions.rs (target/debug/build/beekeeper-core/e802bcef5bca630f/out/actions-e802bcef5bca630f)
    
    running 126 tests
    test a_capture_cancelled_while_it_waits_for_the_clipboard_is_not_copied ... ok
    test a_close_that_was_stopped_leaves_no_question_behind ... ok
    test a_buttons_app_name_is_never_split_into_commands ... ok
    test a_cancel_after_a_second_yes_stops_the_countdown_that_is_waited_out ... ok
    test a_copy_that_read_only_mode_held_back_leaves_nothing_of_the_picture ... ok
    test a_deleted_row_takes_its_turn_and_its_answer_with_it ... ok
    test a_change_that_is_not_on_the_disk_is_not_called_done ... ok
    test a_file_named_from_the_root_of_a_drive_is_never_searched ... ok
    test a_conversation_forgotten_while_a_request_is_read_keeps_none_of_it ... ok
    --
    test a_stop_while_a_meeting_command_waits_writes_nothing ... ok
    
    failures:
    
    ---- an_unread_request_is_searched_only_when_typed stdout ----
    
    thread 'an_unread_request_is_searched_only_when_typed' (7556) panicked at crates/beekeeper-core/tests/actions.rs:4888:5:
    assertion `left == right` failed
      left: String("https://www.google.com/search?q=the%20weather%20was%20nice")
     right: "https://www.bing.com/search?q=the%20weather%20was%20nice"
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        an_unread_request_is_searched_only_when_typed
    
    test result: FAILED. 125 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 2.05s
    
    error: test failed, to rerun pass `-p beekeeper-core --test actions`
         Running tests/actions_schedule.rs (target/debug/build/beekeeper-core/f95ab3ee8
- macOS: present=yes pages=success contract=skipped clippy=failure test=failure build=success photo=success vosk=success sherpa=success bundle=skipped notch=skipped original=skipped installed=skipped latency=skipped listenbench=skipped
    notch rows seen: A170 T1 T4 T5 T6 T7 T8 T9 T10 T11 T13 T14 T15 T19 T22 T23 T25 T27 T28 T29 T30 T31 T32 T33 T34 T35 T36 T52 T60 T72 T80 T83 T84 T85 T86 T88 T89 T92 T94 T95 T97 T99 T103 T104 T105 T109 T113 T114 T115 T118 T120 T122 T123 T125 T127 T128 T129 T130 T131 
    rust tests failed: a_spoken_search_acts_almost_as_soon_as_the_speaker_stops an_unread_request_is_searched_only_when_typed commands::notch::tests::the_notch_is_asked_in_english_and_hindi every_button_and_page_of_the_panel_has_words_in_english_hindi_and_hinglish the_header_shows_both_temperatures_or_what_stands_in_for_them 
    error: method `next` can be confused for the standard trait method `std::iter::Iterator::next`
      --> crates/beekeeper-platform/src/live.rs:65:5
       |
    65 | /     pub fn next(&mut self) -> Result<Option<String>, FetchError> {
    66 | |         if let Err(error) = self.0.flush()
    67 | |             && !waits(&error)
    ...  |
    88 | |     }
       | |_____^
    --
    error: could not compile `beekeeper-platform` (lib) due to 1 previous error
    warning: build failed, waiting for other jobs to finish...
    test commands::this_pc::tests::words_are_kept_as_the_app_keeps_them ... ok
    
    failures:
    
    ---- commands::notch::tests::the_notch_is_asked_in_english_and_hindi stdout ----
    
    thread 'commands::notch::tests::the_notch_is_asked_in_english_and_hindi' (22430) panicked at crates/beekeeper-core/src/commands/notch.rs:753:13:
    assertion `left == right` failed: शेल्फ़ की पहली फ़ाइल खोलो
      left: Some(("open-app", Object {"query": String("shelf pahli fail")}))
     right: Some(("notch-open-file", Object {"number": Number(1)}))
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        commands::notch::tests::the_notch_is_asked_in_english_and_hindi
    
    test result: FAILED. 211 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.45s
    
    error: test failed, to rerun pass `-p beekeeper-core --lib`
         Running tests/actions.rs (target/debug/build/beekeeper-core/087fb9b421dfa0c5/out/actions-087fb9b421dfa0c5)
    
    running 126 tests
    test a_capture_cancelled_while_it_waits_for_the_clipboard_is_not_copied ... ok
    test a_cancel_after_a_second_yes_stops_the_countdown_that_is_waited_out ... ok
    test a_buttons_app_name_is_never_split_into_commands ... ok
    test a_close_that_was_stopped_leaves_no_question_behind ... ok
    test a_copy_that_read_only_mode_held_back_leaves_nothing_of_the_picture ... ok
    test a_change_that_is_not_on_the_disk_is_not_called_done ... ok
    test a_deleted_row_takes_its_turn_and_its_answer_with_it ... ok
    test a_file_named_from_the_root_of_a_drive_is_never_searched ... ok
    test a_conversation_forgotten_while_a_request_is_read_keeps_none_of_it ... ok
    --
    test natural_follow_ups_and_several_steps_do_what_was_meant ... ok
    
    failures:
    
    ---- an_unread_request_is_searched_only_when_typed stdout ----
    
    thread 'an_unread_request_is_searched_only_when_typed' (22877) panicked at crates/beekeeper-core/tests/actions.rs:4888:5:
    assertion `left == right` failed
      left: String("https://www.google.com/search?q=the%20weather%20was%20nice")
     right: "https://www.bing.com/search?q=the%20weather%20was%20nice"
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        an_unread_request_is_searched_only_when_typed
    
    test result: FAILED. 125 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.20s
    
    error: test failed, to rerun pass `-p beekeeper-core --test actions`
         Running tests/actions_schedule.rs (target/debug/build/beekeeper-core/1dd4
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
notch idle: 62.5ms of processor time in 4 s (debug)
notch seen G96 A46: a lens pops in the kind's colour: violet [34, 29, 35], green [22, 38, 21], red [46, 20, 11], orange [46, 34, 13], ice [26, 31, 35], grey [24, 23, 17]
notch seen G97 A46: the title slides in from the right (10 DIP at 0.12 s), the subtitle follows [0, 2004]
notch seen G96 A47: two rings spread for audio, pad, microphone and camera: [1017, 1017, 1042, 1024], drive 0
notch seen G96 A47: refusals and warnings shake: turned [0.19999999, 0.19999999, 0.08, 0.12, 0.12, 0.12, 0.19999999] rad, the others [0.04, 0.04, 0.0]
notch seen G96 A47: a drive drops in and one goes up, caps lock and an update bounce: [-5.153351, 4.200218, 2.1876888, -0.79678726, -3.9517384]
notch seen G96 A47: the thermometer throbs ([646, 496] pixels)
notch seen G96: a cover flips like a card [4, 152], a download's ring closes into a tick [0, 3544], a screenshot flashes [227, 105]
notch seen G95 A11 A12 A13: the icon pops (6577), title then body slide in [1947, 0, 2968], a count (931) and a cross on hover (844)
notch seen G94: the finished timer's icon pulses ([333, 256] pixels)
notch seen G102: the bubbles rest 26 and 69 DIP out, 36 wide: [(25.75, 36.5), (68.75, 36.5)]
notch seen G103: a budding bubble hangs by a neck, then snaps off ([true, false], [[(175.5, 549.0), (563.0, 599.5)], [(175.5, 512.5), (520.0, 556.5), (563.0, 599.5)]])
notch seen G106: halfway out only the nearer bubble shows its logo [0, 302], later both [508, 568]
notch seen G107 G108: the download and the working agent spin, the waiting one breathes: [567, 1055, 584, 0]
notch seen G111: the pill tells the pointed bubble [0, 700], and nothing of them otherwise [0, 0]
notch seen G31: a falling drop's neck reaches the edge, then lets go ([true, false, false])
notch seen G43: the cover's colours glow left and right [-14, -87] and drift (5809 pixels)
notch seen G44: they are the means of its top left and bottom right quarters Some(([255, 0, 0], [0, 0, 255]))
notch seen G79: at 70% of its width the panel's words are 0.70 as far from the middle
notch seen G49: content is cut by the shape as it changes (77986 pixels inside, 0 out)
notch seen G129 G50: the pill fades, blurs and grows out as the panel opens [(2898, 492, 228), (4291, 466, 87), (0, 0, 0)]
notch seen G130: pill to alert: [pill, alert] pixels at 0.3 [3117, 0], at 0.8 [0, 5102]
notch seen G117 G118: closed tabs [25.5, 25.5, 25.5, 25.5, 25.5, 25.5], the open one 69.92383; with Media and Timer off [29.0, 29.0, 29.0, 29.0]; the middle at 343.5 and 343.5; the Agents tab without and with data [false, true]
notch seen G119: the tab's pill slides 313.5, 328.0, 339.0 and stretches by 8 DIP at speed
notch seen G119: a tab's icon grows under the pointer and shrinks pressed [249, 284, 193]
notch seen G120: the gear turns 0.56 rad under the pointer, and the pin lights when on [0, 446]
notch seen G120: GPU over CPU temperature, each in its heat's tint (red and blue pixels above (0, 318), below (359, 0))
notch seen G121 A25: the notifications light the bell and no tab [16, 31], the page lifts 1.5 DIP and the list rises 4 DIP; halfway the pages differ by 0, before 51224
notch seen G125: a round button grows under the pointer and shrinks pressed (top at [370, 368, 372] px)
notch seen G126: early on only the first tiles are in, and the later ones follow [38816, 0, 38824]
notch seen G132: a tile lit fills (48), the moon turns 0.48, the bell wiggles 0.24, the eye blinks [10.0, 14.5], the microphone pops [25.5, 21.5], the snip shrinks pressed [551, 313]
notch seen G131: sub-pages slide and fade across: the mixer 11 143715, programs 112690
notch seen G133: paused the cover shrinks [308, 336], play and pause cross-fade [1797, 0, 2383], skip nudges 3.1 DIP
notch seen G134: 12 dots only while stopped [48, 0], and a bad time shakes the field 4.3 DIP
notch seen G136: held files turn the dashes blue and march them [0, 1868, 1322], the zone grows (top at 53) and its icon bounces 2744
notch seen G127: the panel comes in from the top: halfway [0.6125606
notch seen G96 A46: a lens pops in the kind's colour: violet [34, 29, 35], green [22, 38, 21], red [46, 20, 11], orange [46, 34, 13], ice [26, 31, 35], grey [24, 23, 17]
notch seen G97 A46: the title slides in from the right (10 DIP at 0.12 s), the subtitle follows [0, 2004]
notch seen G96 A47: two rings spread for audio, pad, microphone and camera: [1017, 1017, 1042, 1024], drive 0
notch seen G96 A47: refusals and warnings shake: turned [0.19999999, 0.19999999, 0.08, 0.12, 0.12, 0.12, 0.19999999] rad, the others [0.04, 0.04, 0.0]
notch seen G96 A47: a drive drops in and one goes up, caps lock and an update bounce: [-5.153351, 4.200218, 2.1876888, -0.79678726, -3.9517384]
notch seen G96 A47: the thermometer throbs ([646, 496] pixels)
notch seen G96: a cover flips like a card [4, 152], a download's ring closes into a tick [0, 3544], a screenshot flashes [227, 105]
notch seen G95 A11 A12 A13: the icon pops (6577), title then body slide in [1947, 0, 2968], a count (931) and a cross on hover (844)
notch seen G94: the finished timer's icon pulses ([333, 256] pixels)
notch seen G102: the bubbles rest 26 and 69 DIP out, 36 wide: [(25.75, 36.5), (68.75, 36.5)]
notch seen G103: a budding bubble hangs by a neck, then snaps off ([true, false], [[(175.5, 549.0), (563.0, 599.5)], [(175.5, 512.5), (520.0, 556.5), (563.0, 599.5)]])
notch seen G106: halfway out only the nearer bubble shows its logo [0, 302], later both [508, 568]
notch seen G107 G108: the download and the working agent spin, the waiting one breathes: [567, 1055, 584, 0]
notch seen G111: the pill tells the pointed bubble [0, 700], and nothing of them otherwise [0, 0]
notch seen G31: a falling drop's neck reaches the edge, then lets go ([true, false, false])
notch seen G43: the cover's colours glow left and right [-14, -87] and drift (5809 pixels)
notch seen G44: they are the means of its top left and bottom right quarters Some(([255, 0, 0], [0, 0, 255]))
notch seen G79: at 70% of its width the panel's words are 0.70 as far from the middle
notch seen G49: content is cut by the shape as it changes (77986 pixels inside, 0 out)
notch seen G129 G50: the pill fades, blurs and grows out as the panel opens [(2898, 492, 228), (4291, 466, 87), (0, 0, 0)]
notch seen G130: pill to alert: [pill, alert] pixels at 0.3 [3117, 0], at 0.8 [0, 5102]
notch seen G117 G118: closed tabs [25.5, 25.5, 25.5, 25.5, 25.5, 25.5], the open one 69.92383; with Media and Timer off [29.0, 29.0, 29.0, 29.0]; the middle at 343.5 and 343.5; the Agents tab without and with data [false, true]
notch seen G119: the tab's pill slides 313.5, 328.0, 339.0 and stretches by 8 DIP at speed
notch seen G119: a tab's icon grows under the pointer and shrinks pressed [249, 284, 193]
notch seen G120: the gear turns 0.56 rad under the pointer, and the pin lights when on [0, 446]
notch seen G120: GPU over CPU temperature, each in its heat's tint (red and blue pixels above (0, 318), below (359, 0))
notch seen G121 A25: the notifications light the bell and no tab [16, 31], the page lifts 1.5 DIP and the list rises 4 DIP; halfway the pages differ by 0, before 51224
notch seen G125: a round button grows under the pointer and shrinks pressed (top at [370, 368, 372] px)
notch seen G126: early on only the first tiles are in, and the later ones follow [38816, 0, 38824]
notch seen G132: a tile lit fills (48), the moon turns 0.48, the bell wiggles 0.24, the eye blinks [10.0, 14.5], the microphone pops [25.5, 21.5], the snip shrinks pressed [551, 313]
notch seen G131: sub-pages slide and fade across: the mixer 11 143715, programs 112690
notch seen G133: paused the cover shrinks [308, 336], play and pause cross-fade [1797, 0, 2383], skip nudges 3.1 DIP
notch seen G134: 12 dots only while stopped [48, 0], and a bad time shakes the field 4.3 DIP
notch seen G136: held files turn the dashes blue and march them [0, 1868, 1322], the zone grows (top at 53) and its icon bounces 2744
notch seen G127: the panel comes in from the top: halfway [0.6125606
Compiling beekeeper-core v0.1.0 (D:\a\beekeeper-ci\beekeeper-ci\native\crates\beekeeper-core)
   Compiling beekeeper-notch v0.1.0 (D:\a\beekeeper-ci\beekeeper-ci\native\crates\beekeeper-notch)
    Finished `release` profile [optimized] target(s) in 2m 23s
     Running unittests src\lib.rs (target\release\build\beekeeper-notch/3f005982fb04e5d3\out\beekeeper_notch-3f005982fb04e5d3.exe)

running 136 tests
test agenti::tests::rimasto_come_in_t3 ... ok
test agenti::tests::settimana_finita_vince_sulla_sessione ... ok
test animation::tests::a_risparmio_circa_sessanta_al_secondo ... ok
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
notch seen T76: playing again, the cover springs back to full size
test animation::tests::gli_interruttori_e_la_ruota_rimbalzano_e_il_mouse_accende_quel_che_tocca ... ok
test animation::tests::i_programmi_scivolano_dentro_e_la_copertina_rimbalza ... ok
test animation::tests::dal_bordo_cade_solo_cio_che_si_collega_o_arriva ... ok
test animation::tests::i_puntini_di_microfono_e_camera_saltano_fuori ... ok
test animation::tests::il_timer_finito_fa_dondolare_la_sua_icona ... ok
test animation::tests::in_coda_ne_restano_tre_e_di_un_argomento_l_ultimo ... ok
test animation::tests::il_vetro_prende_il_colore_di_chi_parla ... ok
notch seen T107: one turn of the ring is 60 minutes, in the drum's steps, stopping at both ends
test animation::tests::l_anello_si_gira_come_una_manopola ... ok
notch seen T80: the seek bar eases a quarter of the way a frame, and jumps when off by over 18%
test animation::tests::l_anello_del_timer_scivola_al_suo_posto ... ok
notch seen T106: the timer's ring drains with the time left, else shows the minutes, springing there
test animation::tests::la_barra_del_brano_scivola_e_l_anello_del_timer_si_svuota ... ok
test animation::tests::il_bordo_resta_acceso_finche_non_si_risponde ... ok
test animation::tests::in_gioco_scende_solo_per_gli_avvisi ... ok
test animation::tests::la_larghezza_precede_l_altezza_e_chiudendo_non_rimbalza ... ok
test animation::tests::la_forma_di_ogni_stato_e_quella_dell_originale ... ok
test animation::tests::le_bolle_scelgono_cosa_mostrare ... ok
test animation::tests::le_bolle_escono_rimbalzando_e_cambiano_lato_passando_da_dentro ... ok
test animation::tests::le_barre_la_luce_e_il_colore_scivolano ... ok
test animation::tests::le_richieste_ci_stanno_sempre_nel_vetro ... ok
test animation::tests::le_piccole_cose_durano_quanto_nell_originale ... ok
test animation::tests::la_notifica_di_t3_non_copre_l_avviso ... ok
test animation::tests::le_bolle_stanno_sempre_dentro_lo_spazio ... ok
notch seen T17: the microphone's dot pops out with a bounce and goes back
test animation::tests::le_spie_di_microfono_e_webcam_saltano_fuori_e_rientrano ... ok
test animation::tests::le_tessere_entrano_una_dopo_l_altra_e_copiato_dura_poco ... ok
test animation::tests::motion_state_settles_at_idle ... ok
test animation::tests::le_viste_entrano_con_un_rimbalzo_ed_escono_senza ... ok
test animation::tests::ogni_monitor_si_muove_uguale ... ok
notch seen T110: the drum runs 1 to 30 minutes, then in 5-minute steps to 180
test animation::tests::selettore_dei_minuti ... ok
test animation::tests::si_richiude_senza_rimbalzo ... ok
test anim
notch info: start returned after 6 ms, the glass was drawn after 985 ms
notch info: 20 waits on the compositor clock took 309 ms
notch seen G1: the app does not wait for the glass to start
notch seen G1 G2: an input window and a glass window: layered, click-through, topmost, tool, never active
notch seen G4: the glass takes its pixels from UpdateLayeredWindow, not from a swap chain
notch seen G3: the pill is centred at the top edge of the screen
notch seen G8: it did not take the focus
notch seen G3: the canvas is 688x300 at the screen's scale (688x300 at 1)
notch seen G7: a window put on top of it soon finds it above again
notch seen G8: Alt+F4 (WM_CLOSE) does not close it
notch seen G58: the glass is left out of screen captures
notch seen G160: the first time, the pointer on the pill is seen after 1 ms, the panel is told to open after 217 ms, its first frame is on screen after 238 ms (at most 900) and it has grown after 416 ms; 10 frames of 22.5 ms, 46 ms at most (debug)
notch seen G165: leaving closes it
notch seen G160: again, the pointer on the pill is seen after 4 ms, the panel is told to open after 199 ms, its first frame is on screen after 210 ms (at most 900) and it has grown after 428 ms; 15 frames of 26.4 ms, 57 ms at most (debug)
notch seen G6: it takes the open shape at once (Some((572, 0.12268139)), then 574 wide of 572)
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
notch seen G156: a drop-down leaves after its time (2 s, gone after 1898 ms; 10 looks, 0.0 s left, inside false)
notch seen G157: a volume bar passes in front of a drop-down, which then comes back (passed true, back true)
notch seen G97: a click on it at the screen's top edge is its own
notch seen G169: a click just after it went still counts
notch seen G162: right after a drop-down goes, resting there does not open the panel
notch seen G100: a working agent has its bubble
notch seen G161: on the side of the pill by a bubble it opens after Some(653) ms
notch seen G162: resting on a bubble does not open the panel
notch seen G113: a click on a working agent's bubble opens it
notch seen G112: a click at the s
search 1: last word to action 1889 ms, to Google's page 4392 ms (budget 500)
search 2: last word to action 1215 ms, to Google's page 1679 ms (budget 500)
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=failure test=failure build=success photo=success vosk=success sherpa=success bundle=success notch=failure original=success installed=success latency=success listenbench=success
    notch rows seen: A1 A2 A3 A4 A5 A6 A7 A8 A9 A10 A11 A12 A13 A14 A15 A16 A17 A20 A21 A22 A23 A24 A25 A26 A27 A28 A29 A30 A31 A32 A33 A34 A35 A36 A37 A38 A39 A40 A41 A42 A44 A46 A47 A48 A49 A50 A53 A55 A56 A57 A58 A59 A60 A61 A64 A65 A68 A69 A70 A71 A72 A73 A74 A75 A76 A77 A78 A79 A80 A81 A82 A83 A84 A85 A87 A88 A89 A90 A91 A92 A93 A94 A95 A96 A97 A98 A99 A100 A101 A102 A103 A104 A105 A106 A107 A108 A109 A110 A111 A112 A114 A116 A118 A119 A120 A121 A126 A127 A128 A129 A130 A131 A132 A134 A135 A136 A137 A138 A139 A140 A141 A142 A143 A144 A145 A146 A147 A148 A149 A152 A153 A154 A155 A163 A170 B1 B3 B8 B10 B11 B18 G1 G2 G3 G4 G5 G6 G7 G8 G10 G11 G14 G16 G17 G18 G19 G20 G21 G22 G23 G24 G26 G31 G32 G38 G39 G40 G41 G42 G43 G44 G45 G46 G47 G48 G49 G50 G53 G54 G56 G57 G58 G59 G60 G63 G64 G68 G69 G71 G76 G77 G78 G79 G94 G95 G96 G97 G98 G99 G100 G102 G103 G106 G107 G108 G111 G112 G113 G114 G115 G117 G118 G119 G120 G121 G123 G124 G125 G126 G127 G128 G129 G130 G131 G132 G133 G134 G136 G151 G155 G156 G157 G159 G160 G161 G162 G163 G164 G165 G166 G167 G168 G169 G170 G171 G176 G186 G187 G189 G205 T1 T3 T4 T5 T6 T7 T8 T9 T10 T11 T12 T13 T14 T15 T16 T17 T18 T19 T20 T21 T22 T23 T24 T25 T26 T27 T28 T29 T30 T31 T32 T33 T34 T35 T36 T37 T38 T39 T40 T41 T42 T43 T44 T46 T47 T48 T49 T50 T51 T52 T53 T54 T55 T56 T57 T58 T59 T60 T61 T62 T63 T64 T65 T66 T67 T68 T70 T71 T72 T73 T74 T76 T77 T78 T79 T80 T81 T82 T83 T84 T85 T86 T88 T89 T90 T91 T92 T93 T94 T95 T96 T97 T98 T99 T100 T101 T102 T103 T104 T105 T106 T107 T109 T110 T111 T112 T113 T114 T115 T116 T117 T118 T119 T120 T121 T122 T123 T124 T125 T127 T128 T129 T130 T131 T132 T133 
    search 1: last word to action 1889 ms, to Google's page 4392 ms (budget 500)
    search 2: last word to action 1215 ms, to Google's page 1679 ms (budget 500)
    rust tests failed: a_spoken_search_acts_almost_as_soon_as_the_speaker_stops an_unread_request_is_searched_only_when_typed banco::moto::the_glass_moves_as_it_should commands::notch::tests::the_notch_is_asked_in_english_and_hindi every_button_and_page_of_the_panel_has_words_in_english_hindi_and_hinglish the_header_shows_both_temperatures_or_what_stands_in_for_them the_other_wake_words_wake_and_what_sounds_like_them_does_not 
    notch FAILED A10: a new toast glows under it, strongest where its wave passes (left and right [112964, 153146])
    notch FAILED B16: woke Hey Jarvis 6/6, Hey Bee 6/6, Wake up 6/6, Hey Beekeeper 6/6, Bee 6/6, I wake up early every day 1/6, When did you wake up 0/6, Make up your mind 0/6, The bee
    notch FAILED B19: once the answer is said the glass is the pill again (356 wide, 355 while the panel was open) and shows it still listens with a small wave (438 pixels moving with 
    notch FAILED T37: with System and Agents off, their cards are no buttons
    notch unseen A139: a repeated key sent by the test was taken as a new press
    notch unseen A94: no drop-down of the notch seen here
    notch unseen T15 T36: this machine has no battery
    notch unseen T44 T48 T51 T52 T54 T56 T59: no sound output: reading fails safely, and notch.log says ["2027-01-02 09:57:38 sound: Windows names no default output device"]
    notch unseen T49 T50: no DDC/CI on this screen; Windows' panel brightness: Ok(None)
    notch unseen T63 T116: on CI the Snipping Tool would only show a 'no app' box, and no sound can be heard
    release: thread 'banco::moto::the_glass_moves_as_it_should' (9876) panicked at crates\beekeeper-notch\src\banco_moto.rs:1698:5:
    release: notch info: start returned after 6 ms, the glass was drawn after 956 ms
    release: notch info: 20 waits on the compositor clock took 357 ms
    release: notch seen G161: on the side of the pill by a bubble it opens after Some(666) ms
    release: notch seen G161: wit

Unit tests: 1 of 36904 failed, 1 failing files or specs

End to end: 153 passed, 0 failed, 0 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## tests/unit/renderer/assistant/nativeVoice.test.ts (unit, 1 failing)
- listening in the Rust app closes the bar that the wake word opened for nothing: AssertionError: expected "vi.fn()" to be called 1 times, but got 0 times | at D:/a/beekeeper-ci/beekeeper-ci/tests/unit/renderer/assistant/nativeVoice.test.ts:218:25 | at async file:///D:/a/beekeeper-ci/beekeeper-ci/node_modules/vitest/dist/chunks/run.CjdgFZiW.js:2801:20

## verify:windows failures

No check failed.
