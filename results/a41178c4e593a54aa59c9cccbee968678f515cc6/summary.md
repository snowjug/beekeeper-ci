# Windows test of hive-all 2883aaf: FAIL

https://github.com/snowjug/beekeeper-ci/actions/runs/53303300978

- install: success
- typecheck: success
- lint: failure
- unit: success
- windows: success
- installer: success
- e2e: success

## lint
```
> beekeeper@1.1.1 lint
> node --max-old-space-size=8192 node_modules/eslint/bin/eslint.js . --max-warnings=0 && prettier --check .


D:\a\beekeeper-ci\beekeeper-ci\.ci\report.mjs
  23:16  error  Unexpected control character(s) in regular expression: \x1b  no-control-regex
  77:55  error  Unexpected control character(s) in regular expression: \x1b  no-control-regex

D:\a\beekeeper-ci\beekeeper-ci\src\renderer\settings\sections\appearance\AppearancePreview.tsx
  17:10  error  This assertion is unnecessary since the receiver accepts the original type of the expression  @typescript-eslint/no-unnecessary-type-assertion

D:\a\beekeeper-ci\beekeeper-ci\tests\unit\renderer\settings\redesign.test.tsx
  90:10  error  This assertion is unnecessary since it does not change the type of the expression  @typescript-eslint/no-unnecessary-type-assertion

✖ 4 problems (4 errors, 0 warnings)
  2 errors and 0 warnings potentially fixable with the `--fix` option.
```

## native (Rust app)
failed: no recordings: D:\a\sherpa-onnx\sherpa-onnx\sherpa-onnx/csrc/offline-tts-vits-impl.h:Generate:114 Failed to convert 'search for Taj Mahal' to token IDs
Traceback (most recent call last):
  File "D:\a\_temp\accents\say.py", line 20, in <module>
    at = np.arange(0, len(samples), said.sample_rate / 16000)
         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
ZeroDivisionError: float division by zero
== said
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 4323 ms
-	1010	270	300	300	210	datetime	What time is it?	D:\a\_temp\bench\said\10.wav
-	1466	188	188	100	226	open-website	Open YouTube in Brave Browser	D:\a\_temp\bench\said\11.wav
-	657	-163	296	100	236	open-app	Open Notepad	D:\a\_temp\bench\said\12.wav
-	1058	-18	300	300	258	timer	set a timer for five minutes	D:\a\_temp\bench\said\13.wav
-	530	228	228	100	168	volume	turn up the volume	D:\a\_temp\bench\said\14.wav
-	1258	258	300	300	198	weather	What's the weather today?	D:\a\_temp\bench\said\15.wav
-	1262	302	302	300	242	screenshot	take a screenshot	D:\a\_temp\bench\said\16.wav
-	1083	263	263	80	223	volume	Mute the volume	D:\a\_temp\bench\said\17.wav
8 commands, median and p90: last word to decision 300 and 302 ms; of it, silence waited for 300 and 300 ms; longest decode 226 and 258 ms
== woken
wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words	file
loaded in 4532 ms
wake: 79 ms of audio after the phrase, then 30 ms of work
109	-	-	-	-	428	-		D:\a\_temp\bench\woken\10.wav
wake: 339 ms of audio after the phrase, then 46 ms of work
385	724	215	311	311	234	datetime	What time is it?	D:\a\_temp\bench\woken\11.wav
wake: 339 ms of audio after the phrase, then 42 ms of work
381	725	259	259	111	245	open-app	Open notepad	D:\a\_temp\bench\woken\12.wav
wake: 339 ms of audio after the phrase, then 43 ms of work
382	793	196	196	91	291	volume	mute the volume	D:\a\_temp\bench\woken\13.wav
wake: 339 ms of audio after the phrase, then 55 ms of work
394	764	159	159	91	238	open-website	Open youtube in Brave Browser	D:\a\_temp\bench\woken\14.wav
4 commands, median and p90: last word to decision 259 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 245 and 291 ms
installer exit 0
installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
took over the old notes
starts at sign-in
uninstalled
cold start ms: setup 627, ready 822 (budget 1000)

| ms | first | after idle | warm | typed | typed app | budget |
|---|---|---|---|---|---|---|
| bar shown | 20 | 31 | 34 | 27 | 30 | 100 |
| listening | 129 | 82 | 58 | 53 | 60 | 300 |
| silence waited | 244 | 268 | 262 | 262 | 241 | - |
| recognition | 96 | 90 | 41 | 38 | 64 | - |
| action | 54 | 17 | 8 | 7 | 9 | - |
| last word to action | 431 | 403 | 336 | 327 | 333 | 150 |
- Linux: present=yes pages=success contract=success clippy=failure test=success build=success photo=skipped vosk=success sherpa=success bundle=skipped notch=skipped original=skipped installed=skipped latency=skipped listenbench=skipped
    notch rows seen: A170 B2 T1 T3 T4 T5 T6 T7 T8 T9 T10 T11 T13 T14 T15 T18 T19 T22 T23 T25 T27 T28 T29 T30 T31 T32 T33 T34 T35 T36 T52 T60 T72 T80 T83 T84 T85 T86 T88 T89 T92 T94 T95 T97 T99 T103 T104 T105 T109 T113 T114 T115 T118 T120 T122 T123 T125 T127 T128 T129 T130 T131 
    error: very complex type used. Consider factoring parts into `type` definitions
       --> crates/beekeeper-core/tests/smart.rs:264:11
        |
    264 |     told: Option<Arc<Mutex<Vec<(String, String)>>>>,
        |           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
        |
        = help: for further information visit https://clippy.rust-lang.org/rust-1.101.0/index.html#type_complexity
        = note: `-D clippy::type-complexity` implied by `-D warnings`
        = help: to override `-D warnings` add `#[allow(clippy::type_complexity)]`
    --
    error: could not compile `beekeeper-core` (test "smart") due to 1 previous error
    warning: build failed, waiting for other jobs to finish...
- macOS: present=yes pages=success contract=skipped clippy=failure test=success build=success photo=success vosk=success sherpa=success bundle=skipped notch=skipped original=skipped installed=skipped latency=skipped listenbench=skipped
    notch rows seen: A170 B2 T1 T3 T4 T5 T6 T7 T8 T9 T10 T11 T13 T14 T15 T18 T19 T22 T23 T25 T27 T28 T29 T30 T31 T32 T33 T34 T35 T36 T52 T60 T72 T80 T83 T84 T85 T86 T88 T89 T92 T94 T95 T97 T99 T103 T104 T105 T109 T113 T114 T115 T118 T120 T122 T123 T125 T127 T128 T129 T130 T131 
    error: very complex type used. Consider factoring parts into `type` definitions
       --> crates/beekeeper-core/tests/smart.rs:264:11
        |
    264 |     told: Option<Arc<Mutex<Vec<(String, String)>>>>,
        |           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
        |
        = help: for further information visit https://clippy.rust-lang.org/rust-1.101.0/index.html#type_complexity
        = note: `-D clippy::type-complexity` implied by `-D warnings`
        = help: to override `-D warnings` add `#[allow(clippy::type_complexity)]`
    --
    error: could not compile `beekeeper-core` (test "smart") due to 1 previous error
    warning: build failed, waiting for other jobs to finish...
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
notch idle: 0ns of processor time in 4 s (release)
notch idle: 171.875ms of processor time in 4 s (debug)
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
    Finished `release` profile [optimized] target(s) in 2m 17s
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
test animation::tests::dal_bordo_cade_solo_cio_che_si_collega_o_arriva ... ok
notch seen T110: the drum springs to the new minutes
notch seen T26 T81 T107: what the pointer is on lights up and lifts, and lets go
test animation::tests::gli_interruttori_e_la_ruota_rimbalzano_e_il_mouse_accende_quel_che_tocca ... ok
notch seen T93: Programs slides in without a bounce, the CPU/RAM thumb with a small one
test animation::tests::i_puntini_di_microfono_e_camera_saltano_fuori ... ok
notch seen T76: playing again, the cover springs back to full size
test animation::tests::i_programmi_scivolano_dentro_e_la_copertina_rimbalza ... ok
test animation::tests::in_coda_ne_restano_tre_e_di_un_argomento_l_ultimo ... ok
test animation::tests::il_timer_finito_fa_dondolare_la_sua_icona ... ok
test animation::tests::il_vetro_prende_il_colore_di_chi_parla ... ok
notch seen T107: one turn of the ring is 60 minutes, in the drum's steps, stopping at both ends
test animation::tests::l_anello_si_gira_come_una_manopola ... ok
notch seen T80: the seek bar eases a quarter of the way a frame, and jumps when off by over 18%
notch seen T106: the timer's ring drains with the time left, else shows the minutes, springing there
test animation::tests::la_barra_del_brano_scivola_e_l_anello_del_timer_si_svuota ... ok
test animation::tests::l_anello_del_timer_scivola_al_suo_posto ... ok
test animation::tests::il_bordo_resta_acceso_finche_non_si_risponde ... ok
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
test animation::tests::motion_state_settles_at_idle ... ok
notch seen T110: the drum runs 1 to 30 minutes, then in 5-minute steps to 180
test animation::tests::ogni_monitor_si_muove_uguale ... ok
test animation::tests::selettore_dei_minuti ... ok
test animation::tests::si_richiude_senza_rimbalzo ... ok
test animation::tests::senza_animazioni_tutto_e_subito_al_suo_posto ... ok
test animation::tests::si_risponde_a_una_richiesta_alla_volta ... ok
test animation::tests::ogni_agente_che_aspetta_ha_la_sua_riga ... ok
test animation::tests::un_avviso_arrivato_prima_del_primo_fotogramma_si_vede ... ok
test animation::tests::un_avviso_scaduto_si_ritira_anche_con_tutto_fermo ... ok
test animation::tests::un_agente_finito_resta_fermo_dove_era ... ok
test appunti::tests::anteprima_pulita ... ok
test animation::tests::ogni_avviso_resta_il_suo_tempo_e_rimbalza_solo_entrando ... ok
test backdrop::tests::blur_spreads_a_bright_stripe ... ok
test backdrop::tests::clipped_region_clamps_to_edge ... ok
test backdrop::tests::da_chiusi_si_rifa_solo_la_parte_in_vista ... ok
test backdrop::tests::dwm_blackbox_detector_catches_solid_black_cliff_without_false_positives ... ok
notch seen T70 T122: a finished download shows 4.5 s, who uses the microphone 2.4 s
test animation::tests::un_file_arrivato_e_chi_usa_il_microfono_restano_il_loro_tempo ... ok
test backdrop::tests::il_vetro_non_mostra_se_stesso ... ok
test backdrop::tests::it_looks_less_often_when_closed_and_when_saving ... ok
test backdrop::tests::live_backdrop_latency ... ignored
test backdrop::tests::l_impronta_vede_un_pixel_solo_e_ignora_il_margine ... ok
test backdrop::tests::saturation_boost_increases_chroma ... ok
test backdrop::tests::solid_region_stays_solid_and_opaque ... ok
test animation::tests::una_notifica_dura_quanto_scelto_e_a_pannello_aperto_non_scende ... ok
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
notch info: start returned after 6 ms, the glass was drawn after 989 ms
notch info: 20 waits on the compositor clock took 364 ms
notch seen G1: the app does not wait for the glass to start
notch seen G1 G2: an input window and a glass window: layered, click-through, topmost, tool, never active
notch seen G4: the glass takes its pixels from UpdateLayeredWindow, not from a swap chain
notch seen G3: the pill is centred at the top edge of the screen
notch seen G8: it did not take the focus
notch seen G3: the canvas is 688x300 at the screen's scale (688x300 at 1)
not
notch info: start returned after 5 ms, the glass was drawn after 1014 ms
notch info: 20 waits on the compositor clock took 348 ms
notch seen G1: the app does not wait for the glass to start
notch seen G1 G2: an input window and a glass window: layered, click-through, topmost, tool, never active
notch seen G4: the glass takes its pixels from UpdateLayeredWindow, not from a swap chain
notch seen G3: the pill is centred at the top edge of the screen
notch seen G8: it did not take the focus
notch seen G3: the canvas is 688x300 at the screen's scale (688x300 at 1)
notch seen G7: a window put on top of it soon finds it above again
notch seen G8: Alt+F4 (WM_CLOSE) does not close it
notch seen G58: the glass is left out of screen captures
notch seen G160: the first time, the pointer on the pill is seen after 0 ms, the panel is told to open after 197 ms, its first frame is on screen after 231 ms (at most 900) and it has grown after 445 ms; 13 frames of 28.9 ms, 72 ms at most (debug)
notch seen G165: leaving closes it
notch seen G160: again, the pointer on the pill is seen after 0 ms, the panel is told to open after 214 ms, its first frame is on screen after 229 ms (at most 900) and it has grown after 461 ms; 17 frames of 22.8 ms, 57 ms at most (debug)
notch seen G6: it takes the open shape at once (Some((572, 0.25783333)), then 574 wide of 572)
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
notch seen G156: a drop-down leaves after its time (2 s, gone after 2064 ms; 11 looks, 0.0 s left, inside false)
notch seen G157: a volume bar passes in front of a drop-down, which then comes back (passed true, back true)
notch seen G97: a click on it at the screen's top edge is its own
notch seen G169: a click just after it went still counts
notch seen G162: right after a drop-down goes, resting there does not open the panel
notch seen G100: a working agent has its bubble
notch seen G161: on the side of the pill by a bubble it opens after Some(678) ms
notch seen G162: resting on a bubble does not open the panel
notch seen G113: a click on a working agent's bubble opens it
notch seen G112: a click at the screen's top edge above a bubble opens it
notch seen G113: the timer's, the shelf's, the notifications' and the +N bubbles go to them (wrong: [])
notch seen G171: the wheel scrolls notifications by 48 DIP, the shelf and the clipboard by one tile
notch seen A24: one that arrives while the list shows is read at once, and the app hears of it
notch seen G170: a notification card acts when let go
notch seen A24: collapsing closes the list: opened again, the panel shows its tabs (opened true, list false)
notch seen G10 G11 G16: at 150% panel size, drawn anew, a click lands on its button
notch seen G98 G99: a waiting agent's card drops down with its buttons
notch seen G98: Allow on the card answers that agent's question
notch seen G113: a waiting agent's bubble brings its card back (came true, left true)
notch seen G161: with a row waiting under it, resting on the pill opens it after Some(661) ms
notch seen G115: a click on the clock and date opens the notifications
notch seen G78: a new panel size shows the panel for a moment
notch seen G187: a working bubble alone is drawn 18 times in 2 s, music 108 times
notch seen G7: while it draws, its input window is moved only for a new shape (0 times)
notch seen G189: the same data again draws nothing (484 frames before, 484 after)
notch seen G168: dragged away again, the tab from before comes back
notch seen G168: a file dragged over it opens the Shelf
notch seen G168: let go, the app hears of it, with a ripple, and it stays a while though the pointer leaves
notch seen G168: with the Shelf page off, a dragged file is not taken
notch seen G17 G18: a full screen window hides it
notch seen G21: over a game, a push at the top edge does not bring it
notch seen G18: an alert slides it down from above
notch seen G21: an alert over a game shows, its clicks go to the game and no live picture is taken
notch seen G21: over a video it can be clicked
notch seen G18: the alert gone, it slides back up and hides
notch seen G19: the pointer pushed against the top edge brings it over a full screen window
notch seen G19: left unused, it goes back
notch seen G20: the panel's shortcut opens it over a full screen window
notch seen G20: and again sends it back
notch seen G19: Esc sends it back at once
notch seen G17: it comes back after the full screen window
notch seen G22: shown again, it is still left out of captures
notch seen G205: a maximized window makes it step aside
notch seen G205: an alert still drops down over the window
notch seen G205: a click there does not call it
notch seen G205: the pointer held at the top centre calls it
notch seen G205: the window gone, it comes back
notch seen G205: with 'desktop only', any window makes it step aside
notch seen G205: always visible again, it shows
notch seen G17: a maximized window with its title bar does not hide it
notch seen B10: over a dark editor maximised over the whole screen the resting pill shows in a screenshot (295 bright pixels, hidden false)
notch seen B18: the screen's sides turn to glass 43 ms after it is asked (covers true, clicks pass true, keyboard kept true, left out of captures true)
notch seen B18: the glass is drawn 28 times a second while it listens, 58 times in 57 frames (by the processor: true)
notch seen B18: the glass there shows what is behind it, live (red true, then green true)
notch seen B18: it stays while the answer is spoken (true) and fades away once it is said (true)
notch seen G57 G59: the glass shows what is behind it, live (red behind: Some([166, 36, 38]), green: Some([35, 166, 38]))
notch seen G60 G63: a still screen brings no new picture (Some(100), Some(100)), a change does (true)
notch seen G40 G68: with live glass off it is flat whatever is behind (Some([59, 50, 65]))
notch seen G24: a right click opens its menu, and Esc closes it
notch seen G23 G24: the menu has Settings, Keep open, Hide and Quit: ["Settings", "Keep open", "Hide", "Restart Beekeeper", "Quit"]
notch seen G14: after a display change it still opens, and is still left out of captures
notch seen G186: closed with nothing moving, it draws no frames
notch info: a screen copy without CAPTUREBLT differs by 0 a byte from one with it
notch seen G114: a request opens the panel at its page, over the desktop
notch seen T24: four picks make four cards of one width, 10 DIP apart (130.0 DIP a step)
notch seen T37: a click on the date card does nothing
notch seen T37: a click on a stats card opens System
notch seen T37: a click on the AI card opens Agents
notch seen T37 T100: a click on the weather card opens the forecast
notch seen T37: after the forecast, a stats card opens System, not the forecast again
notch seen T25: the GPU's temperature and load make one card (174.0 DIP a step)
notch seen T37: a click on the battery card does nothing
notch seen T24 T39: with a song the cards are 106 DIP tall, not 166 (middle 30.0 higher)
notch seen T39 T81: the song strip's buttons ask for previous, next and play
notch seen T39: a click on the strip's song opens Media
notch seen T32: offline, the weather card is no button
notch seen T32 T105: "Choose a city" takes a typed city and asks the app to save it
notch seen T38: with no picks the star tile asks for the notch's settings, and the panel closes
notch seen T37: with System off, the stats and weather cards are no buttons
notch seen T24: closed and opened again, the panel starts from Home
notch seen T41: volume, microphone and output 59 DIP apart on the left, the six tiles in two columns on the right
notch seen T42 T59: the Mic tile asks to toggle the microphone
notch seen T42 T60: the Night light tile asks it on, then off
notch seen T42 T61: the Quiet tile asks for Do not disturb
notch seen T42 T62: the Stay awake tile asks to stay awake
notch seen T51: each click on the output tile asks for the next device, and round again
notch seen T44: the left of the volume slider asks to mute
notch seen T44: a click on the slider's middle sets it to 50
notch seen T44 T47: dragged past its ends it sets 100 and 0 while held, outside the window too
notch seen T46 T47: past its end it stretches; when the mouse capture is lost it springs back and stops following
notch seen T48: the second slider sets the microphone's level, and its left end mutes nothing
notch seen T63: the Snip tile asks for a screenshot, and the panel closes
notch seen T63 T68: closed, the pill says "Screen capture"
notch seen T64: the Programs tile opens the list of programs
notch seen T64 T93: the list's top right button asks for Task Manager
notch seen T49: chosen, the brightness slider takes the microphone's place: a click sets it, the wheel steps it by 4%
notch seen T50: a level that was not read is not written, by click or wheel
notch seen T61: under Quiet no banner, no alert and no waiting light, but the microphone's alert still drops
notch seen T61: the notifications list has the Quiet button too, which turns it off
notch seen T53: the button on the output tile swaps Controls for the mixer
notch seen T54: a click on a device of the mixer asks for it
notch seen T54: the wheel over the devices reaches all five of them
notch seen T56: an app's icon asks to mute it, and its bar sets its volume
notch seen T56: the wheel over the apps reaches the others
notch seen T55: the mixer's microphone slider sets its level, and its left mutes it
notch seen T53: the mixer stays after the panel closes, until its X
notch seen T57: an app's name in the mixer asks for its window, and the panel closes
notch seen T65: the wheel over the closed pill steps the volume by 4%, a touchpad's quarter by 1%, and shows its bar
notch seen T65: on Home, Controls and Media the wheel steps the volume too
notch seen T65: on the Shelf the wheel scrolls, not the volume
notch seen T65: the wheel on the pill holds the hover-open off until the pointer moves
notch seen T81: previous, play and next ask for just that
notch seen T79: dragging the seek bar only previews; letting go seeks there
notch seen T46 T82: the Media volume mutes, sets the volume and stretches past its end
notch seen T82: the output's name there asks for the next device
notch seen T78: a click on the title or the cover asks for the player, and the panel closes
notch seen T79: a session that cannot seek has no seek target
notch seen T77: with nothing playing there is no player to open and nothing to seek
notch seen T85: the music pill widens by 84 DIP while a lyric shows, and not in a gap
notch seen T16: a song takes the music pill; paused, or with "My picks", the pill keeps the picks
notch seen T90: the card names the busiest unprotected program, and a click opens Programs
notch seen T93: Programs has its way back to System
notch seen T91 T100: the small weather card opens the forecast, which has its way back and "Change city"
notch seen T100 T105: "Change city" takes a typed city: Esc cancels, Enter asks to save it
notch seen T91: with no city, System's weather card says "Choose a city" and opens it
notch seen T91: offline, System's weather card says "No weather" and is no button
notch seen T94 T96 T97 T98: four rows: a name to click where there is a window, no button while closing or for Windows
notch seen T97: Close asks to close; one that stayed open shows Force, which asks to end it
notch seen T93 T96 T98: the RAM switch sorts by memory, Beekeeper has no button, and a name asks for its window
notch seen T93: closed and opened again, System shows, not Programs
notch seen T96: a row's name asks for its window, and the panel closes
notch seen T109: play starts, pause pauses, play goes on with what is left, reset resets
notch seen T109: the presets choose 5, 15 and 25 minutes, which play starts, and wait while it counts; +1 min asks for a minute, or makes a timer not started longer
notch seen T110: the drum's halves step the minutes, by 5 past 30, and it is locked while running
notch seen T111: the wheel anywhere on Timer turns the minutes, not the volume
notch seen T110: the minutes go from 1 to 180
notch seen T107: the ring turns the minutes, which play then starts, and stops at 60 and 1
notch seen T107: a countdown that ended can be set again
notch seen T107: a paused countdown is not changed by the ring
notch seen T112: the field takes the keyboard on a click and gives it back after
notch seen T113 T114: "10 minute chai" and "१० मिनट चाय" typed with Enter ask for those timers
notch seen T114: a line with no time stays, shakes and asks for nothing
notch seen T114: Ctrl+Backspace takes a word, and Esc cancels
notch seen T114: the field takes 60 characters
notch seen T114: leaving the tab cancels the field
notch seen T112: with the pointer away the panel stays open while typing
notch seen T114: a click outside cancels the field
notch seen T112: after typing with the pointer away it closes a moment later
notch seen T117: a running timer has its bubble, and a click opens Timer
notch seen T119 T121: a download has its bubble, and a click asks to show its file
notch seen T66: a volume changed outside drops a 300x42 DIP bar for 1.85 s
notch seen T68: the app's notice is said in the closed pill for 2.1 s
notch seen T116: a finished timer drops down for 3.5 s, 7 s with a name
notch seen T54: a clicked output alert opens the mixer
notch seen T64: a clicked temperature alert opens the list of programs
notch seen T123: the Agents tab shows only with limits, up to three cards across
notch seen T124: more agents make two rows of three, six at most
notch seen T125: a card's click pins its agent in the pill, and again goes back to automatic
notch seen T14: on automatic the pill shows up to three agents in use, else the most used
notch seen G1: quit closes the windows
search 1: last word to action 983 ms (silence waited -760, recognition 1466, action 185, ended-Search-behind40-reread2-gap421-read421), to Google's page 3273 ms (budget 500)
search 2: last word to action 2002 ms (silence waited -662, recognition 2400, action 115, ended-Search-behind1020-reread2-gap1184-read1183), to Google's page 2618 ms (budget 500)
webview fake microphone: False
- Windows: present=yes pages=success contract=skipped clippy=failure test=failure build=success photo=success vosk=success sherpa=success bundle=success notch=success original=success installed=success latency=success listenbench=success
    notch rows seen: A1 A2 A3 A4 A5 A6 A7 A8 A9 A10 A11 A12 A13 A14 A15 A16 A17 A20 A21 A22 A23 A24 A25 A26 A27 A28 A29 A30 A31 A32 A33 A34 A35 A36 A37 A38 A39 A40 A41 A42 A44 A46 A47 A48 A49 A50 A53 A55 A56 A57 A58 A59 A60 A61 A64 A65 A68 A69 A70 A71 A72 A73 A74 A75 A76 A77 A78 A79 A80 A81 A82 A83 A84 A85 A87 A88 A89 A90 A91 A92 A93 A94 A95 A96 A97 A98 A99 A100 A101 A102 A103 A104 A105 A106 A107 A108 A109 A110 A111 A112 A114 A116 A118 A119 A120 A121 A126 A127 A128 A129 A130 A131 A132 A134 A135 A136 A137 A138 A139 A140 A141 A142 A143 A144 A145 A146 A147 A148 A149 A152 A153 A154 A155 A163 A170 B1 B2 B3 B10 B11 B16 B18 B19 G1 G2 G3 G4 G5 G6 G7 G8 G10 G11 G14 G16 G17 G18 G19 G20 G21 G22 G23 G24 G26 G31 G32 G38 G39 G40 G41 G42 G43 G44 G45 G46 G47 G48 G49 G50 G53 G54 G56 G57 G58 G59 G60 G63 G64 G68 G69 G71 G76 G77 G78 G79 G94 G95 G96 G97 G98 G99 G100 G102 G103 G106 G107 G108 G111 G112 G113 G114 G115 G117 G118 G119 G120 G121 G123 G124 G125 G126 G127 G128 G129 G130 G131 G132 G133 G134 G136 G151 G155 G156 G157 G159 G160 G161 G162 G163 G164 G165 G166 G167 G168 G169 G170 G171 G176 G186 G187 G189 G205 T1 T3 T4 T5 T6 T7 T8 T9 T10 T11 T12 T13 T14 T15 T16 T17 T18 T19 T20 T21 T22 T23 T24 T25 T26 T27 T28 T29 T30 T31 T32 T33 T34 T35 T36 T37 T38 T39 T40 T41 T42 T43 T44 T46 T47 T48 T49 T50 T51 T52 T53 T54 T55 T56 T57 T58 T59 T60 T61 T62 T63 T64 T65 T66 T67 T68 T70 T71 T72 T73 T74 T76 T77 T78 T79 T80 T81 T82 T83 T84 T85 T86 T88 T89 T90 T91 T92 T93 T94 T95 T96 T97 T98 T99 T100 T101 T102 T103 T104 T105 T106 T107 T109 T110 T111 T112 T113 T114 T115 T116 T117 T118 T119 T120 T121 T122 T123 T124 T125 T127 T128 T129 T130 T131 T132 T133 
    search 1: last word to action 983 ms (silence waited -760, recognition 1466, action 185, ended-Search-behind40-reread2-gap421-read421), to Google's page 3273 ms (budget 500)
    search 2: last word to action 2002 ms (silence waited -662, recognition 2400, action 115, ended-Search-behind1020-reread2-gap1184-read1183), to Google's page 2618 ms (budget 500)
    rust tests failed: live_alerts_drop_from_the_glass_and_a_click_opens_the_thing the_notchs_shortcuts_tray_menus_and_settings_work_in_the_app 
    notch FAILED A146: Quit ends the app, its notch and its settings window
    notch FAILED A53: 'Caps Lock on' drops from the glass
    notch unseen A139: a repeated key sent by the test was taken as a new press
    notch unseen A94: no drop-down of the notch seen here
    notch unseen T15 T36: this machine has no battery
    notch unseen T44 T48 T51 T52 T54 T56 T59: no sound output: reading fails safely, and notch.log says ["2027-01-02 13:50:54 sound: Windows names no default output device"]
    notch unseen T49 T50: no DDC/CI on this screen; Windows' panel brightness: Ok(None)
    notch unseen T63 T116: on CI the Snipping Tool would only show a 'no app' box, and no sound can be heard
    release: notch info: start returned after 6 ms, the glass was drawn after 989 ms
    release: notch info: 20 waits on the compositor clock took 364 ms
    release: notch seen G161: on the side of the pill by a bubble it opens after Some(654) ms
    release: notch seen G161: with a row waiting under it, resting on the pill opens it after Some(668) ms
    release: notch seen B3: idle processor time in 10 s, ours 94 ms (0 frames, 0 ms with no notch), LiquidNotch 110 ms
    release: notch seen B3: pointer on the pill to the panel, ours 378 ms, LiquidNotch 379 ms
    release: test result: ok. 135 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 661.63s
    release: test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 7.01s
    installed: installer exit 0
    installed: installed beekeeper.exe into C:\Users\runneradmin\AppData\Local\Beekeeper Rust Preview
    installed: took over the old notes
    installed: starts at sign-in
    installed: uninstalled
    cold start ms: setup 627, ready 822 (budget 1000)
    
    | ms | first | after idle | warm | typed | typed app | budget |
    |---|---|---|---|---|---|---|
    | bar shown | 20 | 31 | 34 | 27 | 30 | 100 |
    | listening | 129 | 82 | 58 | 53 | 60 | 300 |
    | silence waited | 244 | 268 | 262 | 262 | 241 | - |
    | recognition | 96 | 90 | 41 | 38 | 64 | - |
    | action | 54 | 17 | 8 | 7 | 9 | - |
    | last word to action | 431 | 403 | 336 | 327 | 333 | 150 |
    == said
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 4323 ms
    -	1010	270	300	300	210	datetime	What time is it?
    -	1466	188	188	100	226	open-website	Open YouTube in Brave Browser
    -	657	-163	296	100	236	open-app	Open Notepad
    -	1058	-18	300	300	258	timer	set a timer for five minutes
    -	530	228	228	100	168	volume	turn up the volume
    -	1258	258	300	300	198	weather	What's the weather today?
    -	1262	302	302	300	242	screenshot	take a screenshot
    -	1083	263	263	80	223	volume	Mute the volume
    8 commands, median and p90: last word to decision 300 and 302 ms; of it, silence waited for 300 and 300 ms; longest decode 226 and 258 ms
    == woken
    wake_ms	partial_ms	likely_ms	end_ms	wait_ms	decode_ms	command	words
    loaded in 4532 ms
    wake: 79 ms of audio after the phrase, then 30 ms of work
    109	-	-	-	-	428	-	
    wake: 339 ms of audio after the phrase, then 46 ms of work
    385	724	215	311	311	234	datetime	What time is it?
    wake: 339 ms of audio after the phrase, then 42 ms of work
    381	725	259	259	111	245	open-app	Open notepad
    wake: 339 ms of audio after the phrase, then 43 ms of work
    382	793	196	196	91	291	volume	mute the volume
    wake: 339 ms of audio after the phrase, then 55 ms of work
    394	764	159	159	91	238	open-website	Open youtube in Brave Browser
    4 commands, median and p90: last word to decision 259 and 311 ms; of it, silence waited for 111 and 311 ms; longest decode 245 and 291 ms
    accents: failed: no recordings: D:\a\sherpa-onnx\sherpa-onnx\sherpa-onnx/csrc/offline-tts-vits-impl.h:Generate:114 Failed to convert 'search for Taj Mahal' to token IDs
    accents: Traceback (most recent call last):
    accents:   File "D:\a\_temp\accents\say.py", line 20, in <module>
    accents:     at = np.arange(0, len(samples), said.sample_rate / 16000)
    accents:          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    accents: ZeroDivisionError: float division by zero
    accents: 
    webview fake microphone: False
    latency: setup 627
    latency: ready 822
    latency: start hotkey
    latency: shown 20
    latency: listening 129
    latency: listening 166
    latency: heard 1445
    latency: words 1448
    latency: decoded 1535
    latency: ended-Soon-behind0-reread0-gap219-read214 1540
    latency: recognized 1541
    latency: asked 1578
    latency: zone 1588
    latency: acted 1632
    latency: start hotkey
    latency: shown 31
    latency: listening 82
    latency: listening 86
    latency: heard 1422
    latency: words 1425
    latency: decoded 1494
    latency: ended-Soon-behind0-reread0-gap245-read239 1511
    latency: recognized 1512
    latency: asked 1540
    latency: zone 1552
    latency: acted 1557
    latency: start hotkey
    latency: shown 34
    latency: listening 58
    latency: listening 81
    error: very complex type used. Consider factoring parts into `type` definitions
       --> crates\beekeeper-core\tests\smart.rs:264:11
        |
    264 |     told: Option<Arc<Mutex<Vec<(String, String)>>>>,
        |           ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
        |
        = help: for further information visit https://clippy.rust-lang.org/rust-1.101.0/index.html#type_complexity
        = note: `-D clippy::type-complexity` implied by `-D warnings`
        = help: to override `-D warnings` add `#[allow(clippy::type_complexity)]`
    --
    error: could not compile `beekeeper-core` (test "smart") due to 1 previous error
    warning: build failed, waiting for other jobs to finish...
    test live_alerts_drop_from_the_glass_and_a_click_opens_the_thing ... FAILED
    
    failures:
    
    ---- live_alerts_drop_from_the_glass_and_a_click_opens_the_thing stdout ----
    
    thread 'live_alerts_drop_from_the_glass_and_a_click_opens_the_thing' (1364) panicked at app\tests\windows_notch.rs:836:5:
    notch FAILED A53: 'Caps Lock on' drops from the glass
    the app said:
    PostMessage failed ; is the messages queue full? Error code 0x80070578 - Invalid window handle.
    PostMessage failed ; is the messages queue full? Error code 0x80070578 - Invalid window handle.
    PostMessage failed ; is the messages queue full? Error code 0x80070578 - Invalid window handle.
    PostMessage failed ; is the messages queue full? Error code 0x80070578 - Invalid window handle.
    PostMessage failed ; is the messages queue full? Error code 0x80070578 - Invalid window handle.
    PostMessage failed ; is the messages queue full? Error code 0x80070578 - Invalid window handle.
    PostMessage failed ; is the messages queue full? Error code 0x80070578 - Invalid window handle.
    PostMessage failed ; is the messages queue full? Error code 0x80070578 - Invalid window handle.
    PostMessage failed ; is the messages queue full? Error code 0x80070578 - Invalid window handle.
    PostMessage failed ; is the messages queue full? Error code 0x80070578 - Invalid window handle.
    --
    
    
    failures:
        live_alerts_drop_from_the_glass_and_a_click_opens_the_thing
    
    test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 42.23s
    
    error: test failed, to rerun pass `-p beekeeper-app --test windows_notch`
         Running tests\windows_notch_shell.rs (target\debug\build\beekeeper-app/ea8e4e4d712c8f78\out\windows_notch_shell-ea8e4e4d712c8f78.exe)
    
    running 1 test
    notch seen A140: Win+Alt+A, held by another program first, is said to be used by another program (notch.log, toast)
    notch seen A139: the panel's, notifications', copy text's and microphone's Ctrl+Alt+N, M, T and V are registered
    notch seen A139: a combination not chosen is left free
    notch seen A141: Ctrl+Alt+N opens the panel and closes it again
    notch unseen A139: a repeated key sent by the test was taken as a new press
    notch seen A141: Esc closes a panel that its shortcut opened
    notch seen A145: the header's pin keeps the panel open, saved
    notch seen A145: a panel kept open stays with the pointer away
    notch seen A141: Ctrl+Alt+M opens the list on a panel kept open, and closes only the list
    --
    test the_notchs_shortcuts_tray_menus_and_settings_work_in_the_app ... FAILED
    
    failures:
    
    ---- the_notchs_shortcuts_tray_menus_and_settings_work_in_the_app stdout ----
    
    thread 'the_notchs_shortcuts_tray_menus_and_settings_work_in_the_app' (5756) panicked at app\tests\windows_notch_shell.rs:1260:5:
    [
        "notch FAILED A146: Quit ends the app, its notch and its settings window",
    ]
    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
    
    
    failures:
        the_notchs_shortcuts_tray_menus_and_settings_work_in_the_app
    
    test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 86.79s
    
    error: test failed, to rerun pass `-p beekeeper-app --test windows_notch_shell`
         Running tests\hub.rs (target\debug\build\beekeeper-speech/d973f85eddabf53d\out\hub-d973f85eddabf53d.exe)
         Running tests\model.rs (target\debug\build\beekeeper-speech/e321c6dc25a24492\out\model-e321c6dc25a24492.exe)
         Running tests\online.rs (target\debug\build\beekeeper-speech/4f68be332f55839b\out\online-4f68be332f55839b.exe)
         Running tests\sherpa.rs (target\debug\build\beekeeper-speech/37645cd849ef6a49\out\sherpa-37645cd849ef6a49.exe)
         Running tests\vosk.rs (target\debug\build\beekeeper-speech/7bd274899a847abe\out\vosk-7bd274899a847abe.exe)
         Running tests\wake_words.rs (target\debug\build\beekeeper-speech/bc7503159a1fa990\out\wake_words-bc7503159a1fa990.exe)
    test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
    
    error: 2 targets failed:
        `-p beekeeper-app --test windows_notch`
        `-p beekeeper-app --test windows_notch_shell`
    total 68656
    drwxr-xr-x 1 runneradmin 197121        0 Dec 14  2022 .
    drwxr-xr-x 1 runneradmin 197121        0 Jan  2 13:26 ..
    -rwxr-xr-x 1 runneradmin 197121   606425 Dec 14  2022 libgcc_s_seh-1.dll
    -rwxr-xr-x 1 runneradmin 197121 26619146 Dec 14  2022 libstdc++-6.dll
    -rwxr-xr-x 1 runneradmin 197121 26447872 Dec 14  2022 libvosk.dll
    -rw-r--r-- 1 runneradmin 197121 16230308 Dec 14  2022 libvosk.lib
    -rwxr-xr-x 1 runneradmin 197121   366907 Dec 14  2022 libwinpthread-1.dll
    -rw-r--r-- 1 runneradmin 197121    12445 Dec 14  2022 vosk_api.h
- e2e flaky: takes the whole of a web page with a sticky header and a fixed footer: Error: expect(locator).toBeVisible() failed | Locator: getByTestId('studio-tall') | Expected: visible | Error: Target page, context or browser has been closed | Call log:

Unit tests: 0 of 36926 failed, 0 failing files or specs

End to end: 155 passed, 0 failed, 1 flaky, 4 skipped

## e2e skipped
- basics.spec.ts: sets, raises, mutes and unmutes the volume (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: sets the brightness (This screen has no software brightness)
- basics.spec.ts: "set volume to thirty" sets it (No sound device on this machine: No audio output device is available.)
- basics.spec.ts: "set brightness to forty" sets it (This screen has no software brightness)

## e2e passed only on a retry (make these steady)
- scroll-capture.spec.ts: takes the whole of a web page with a sticky header and a fixed footer

## verify:windows failures

No check failed.
