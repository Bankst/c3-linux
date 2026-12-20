# Signals

<!-- Made by tools/mksignals.py from rootfs/joinmap*.tsv. Do not edit:
     change the tables and run the tool. -->

The named signals of c3hwd. A flow uses them with the `c3-signal` node of
Node-RED, or with the requests `get` and `set` on the c3hwd socket. The
values are in the units of this list: dB as dB, choices by name, on and
off as true and false. c3hwd refuses a value out of the range or not in
the list.

A row with `N` stands for one signal per number in the column N, for
example `input.N.h_res` with N = 1-8 for `input.1.h_res` to
`input.8.h_res`. On the DMPS3-4K-100-C, inputs 1-4 are VGA 1-4 and inputs
5-8 are HDMI 1-4. The DMPS3-4K-150-C adds inputs 9 and 10: DM 1 and DM 2.

| Access | Meaning |
|---|---|
| read | The MCU reports the value. `c3-signal` gives it at start and on each change. |
| set | c3hwd sends the value to the MCU. There is no feedback. |
| read, set | Both. |
| event | c3hwd sends an event, with no stored value (the knob). |

| Confidence | Meaning |
|---|---|
| live | Tested on a unit. |
| inferred | From the stock firmware or from a pattern, not tested. |
| code | From the code of the stock program. |
| guess | Not sure. `{"cmd":"names"}` and the picker of `c3-signal` hide these unless asked. |

On a unit, `c3hwd signals` lists the signals of its board, with the
current values. The tables and their columns: [models.md](models.md),
section "Add signals".

## joinmap-cp3.tsv (boards with crestron,cp3 in the compatible list)

### relay

| Signal | N | Type | Values | Access | Confidence | Note |
|---|---|---|---|---|---|---|
| `relay.N` | 1-8 | bool | true, false | set | live | true = closed. No feedback: the value is the last value set |

### versiport

| Signal | N | Type | Values | Access | Confidence | Note |
|---|---|---|---|---|---|---|
| `versiport.N.mode` | 1-8 | enum | din, dout, ain | set | live | din = digital in, dout = digital out, ain = analog in |
| `versiport.N.pullup` | 1-8 | bool_inv | true, false (inverted wire) | set | live | the pull-up of a digital input (the wire join is pull-up off) |
| `versiport.N.hysteresis` | 1-8 | uint |  | set | inferred | the change that an analog input reports |
| `versiport.N.output` | 1-8 | bool | true, false | set | inferred | mode dout |
| `versiport.N.digital` | 1-8 | bool | true, false | read | live | mode din: true = on (input on ground with the pull-up). Reports on a change |
| `versiport.N.analog` | 1-8 | uint |  | read | inferred | mode ain: the ADC value (scale not known yet) |

## joinmap-dmps3.tsv (boards with crestron,dmps3 in the compatible list)

### switch

| Signal | N | Type | Values | Access | Confidence | Note |
|---|---|---|---|---|---|---|
| `switch.video_source` |  | enum | none, vga_1, vga_2, vga_3, vga_4, hdmi_1, hdmi_2, hdmi_3, hdmi_4 | read, set | live |  |
| `switch.audio_source` |  | enum | none, analog_1, analog_2, analog_3, analog_4, hdmi_1, hdmi_2, hdmi_3, hdmi_4 | read, set | live |  |
| `switch.auto_mode` |  | bool | true, false | read, set | live | on=auto |

### panel

| Signal | N | Type | Values | Access | Confidence | Note |
|---|---|---|---|---|---|---|
| `panel.button.vga_1` |  | bool | true, false | read | live | true while pressed |
| `panel.button.vga_2` |  | bool | true, false | read | live | true while pressed |
| `panel.button.vga_3` |  | bool | true, false | read | live | true while pressed |
| `panel.button.vga_4` |  | bool | true, false | read | live | true while pressed |
| `panel.button.hdmi_1` |  | bool | true, false | read | live | true while pressed |
| `panel.button.hdmi_2` |  | bool | true, false | read | live | true while pressed |
| `panel.button.hdmi_3` |  | bool | true, false | read | live | true while pressed |
| `panel.button.hdmi_4` |  | bool | true, false | read | live | true while pressed |
| `panel.button.auto` |  | bool | true, false | read | live | true while pressed |
| `panel.led.vga_1` |  | enum | off, amber, green_blink, green | set | live | write only |
| `panel.led.vga_2` |  | enum | off, amber, green_blink, green | set | live | write only |
| `panel.led.vga_3` |  | enum | off, amber, green_blink, green | set | live | write only |
| `panel.led.vga_4` |  | enum | off, amber, green_blink, green | set | live | write only |
| `panel.led.hdmi_1` |  | enum | off, amber, green_blink, green | set | live | write only |
| `panel.led.hdmi_2` |  | enum | off, amber, green_blink, green | set | live | write only |
| `panel.led.hdmi_3` |  | enum | off, amber, green_blink, green | set | live | write only |
| `panel.led.hdmi_4` |  | enum | off, amber, green_blink, green | set | live | write only |
| `panel.led.auto` |  | enum | off, amber, green_blink, green | set | live | write only |
| `panel.knob` |  | clicks | whole clicks, + or - | event | live | 4 steps per click |

### input

| Signal | N | Type | Values | Access | Confidence | Note |
|---|---|---|---|---|---|---|
| `input.N.video_detected` | 1-8 | bool_inv | true, false (inverted wire) | read | code | invert (wire 1 = no video) |
| `input.N.sync_detected` | 1-8 | bool | true, false | read | code |  |
| `input.N.h_res` | 1-4 | uint | 0 to 1920 px | read | code |  |
| `input.N.v_res` | 1-4 | uint | 0 to 1200 lines | read | code |  |
| `input.N.refresh_rate` | 1-8 | uint | from 0 Hz | read | code |  |
| `input.N.aspect_ratio` | 1-8 | uint | from 0 | read | code | 16:9 = 1.77 |
| `input.N.routed` | 1-4, 6-8 | bool | true, false | read | inferred | on = this input is the video source |
| `input.N.video_type` | 1-8 | uint | from 0 | read, set | code |  |
| `input.N.audio_gain` | 1-8 | int | -10 to 10 dB | read, set | inferred |  |
| `input.N.edid` | 1-8 | bytes | bytes (hex) | read, set | live | raw EDID block (JOIN-MAP 8.3) |
| `input.N.auto_calibrate` | 1-4 | bool | true, false | read, set | code | fb = calibration in progress |
| `input.1.brightness` |  | int | -50 to 50 | read, set | live |  |
| `input.N.contrast` | 1-4 | int | -50 to 50 | read, set | code |  |
| `input.N.saturation` | 1-4 | int | -50 to 50 | read, set | code |  |
| `input.N.hue` | 1-4 | int | -50 to 50 | read, set | code |  |
| `input.N.red` | 1-4 | int | -50 to 50 | read, set | code |  |
| `input.N.green` | 1-4 | int | -50 to 50 | read, set | code |  |
| `input.N.blue` | 1-4 | int | -50 to 50 | read, set | code |  |
| `input.N.type_control` | 1-4 | enum | auto, rgb, ypbpr, s_video, composite | read, set | code |  |
| `input.N.position_x` | 1-4 | int |  | read, set | code |  |
| `input.N.position_y` | 1-4 | int |  | read, set | code |  |
| `input.N.brightness` | 2-4 | int | -50 to 50 | read, set | code |  |
| `input.N.h_res` | 5-8 | uint | 0 to 4096 px | read | code |  |
| `input.N.v_res` | 5-8 | uint | 0 to 2160 lines | read | code |  |
| `input.5.routed` |  | bool | true, false | read | live | on = this input is the video source |
| `input.N.interlaced` | 5-8 | bool | true, false | read | code |  |
| `input.N.hdcp_active` | 5-8 | bool | true, false | read | inferred |  |
| `input.5.hdcp_support` |  | bool | true, false | read, set | live | on = HDCP advertised |
| `input.N.audio_detected` | 5-8 | bool | true, false | read | code |  |
| `input.N.audio_format` | 5-8 | enum | none, pcm, lbr, hbr | read | code |  |
| `input.N.audio_channels` | 5-8 | uint | 0 to 8 channels | read | code |  |
| `input.N.3d_status` | 5-8 | enum | 2d, 3d | read | inferred |  |
| `input.N.deep_color` | 5-8 | uint | 8 to 12 bits | read | inferred |  |
| `input.5.cec_error` |  | bool | true, false | read | live |  |
| `input.5.cec_tx` |  | bytes | bytes (hex) | set | live | raw CEC frame |
| `input.N.cec_rx` | 5-8 | bytes | bytes (hex) | read | inferred | raw CEC frame |
| `input.N.hdcp_support` | 6-8 | bool | true, false | read, set | inferred | on = HDCP advertised |
| `input.N.cec_error` | 6-8 | bool | true, false | read | inferred |  |
| `input.N.cec_tx` | 6-8 | bytes | bytes (hex) | set | inferred | raw CEC frame |

### mic

| Signal | N | Type | Values | Access | Confidence | Note |
|---|---|---|---|---|---|---|
| `mic.mute` |  | bool | true, false | read, set | live | on fb = 300, off fb = 301 |
| `mic.phantom_power` |  | bool | true, false | read, set | live | on fb = 302, off fb = 303 |
| `mic.compressor` |  | bool | true, false | read, set | code | on fb = 304, off fb = 305 |
| `mic.gate` |  | bool | true, false | read, set | code | on fb = 306, off fb = 307 |
| `mic.compressor_soft_knee` |  | bool | true, false | read, set | code | on fb = 308, off fb = 309 |
| `mic.high_pass_filter` |  | bool | true, false | read, set | code | on fb = 310, off fb = 311 |
| `mic.gain` |  | int | 0 to 60 dB | read, set | code |  |
| `mic.compressor_threshold` |  | int | -80 to 0 dB | read, set | code |  |
| `mic.compressor_ratio` |  | uint | 1 to 10 | read, set | code | n:1 |
| `mic.compressor_attack` |  | uint | 1 to 250 ms | read, set | code |  |
| `mic.compressor_hold` |  | uint | 1 to 200 ms | read, set | code |  |
| `mic.compressor_release` |  | uint | 1 to 1000 ms | read, set | code |  |
| `mic.gate_threshold` |  | int | -80 to 0 dB | read, set | code |  |
| `mic.gate_depth` |  | int | -80 to 0 dB | read, set | code |  |
| `mic.gate_attack` |  | uint | 1 to 250 ms | read, set | code |  |
| `mic.gate_hold` |  | uint | 1 to 200 ms | read, set | code |  |
| `mic.gate_release` |  | uint | 1 to 1000 ms | read, set | code |  |
| `mic.eq_low_freq` |  | uint | Hz | read, set | inferred |  |
| `mic.eq_low_gain` |  | int | -12 to 12 dB | read, set | inferred |  |
| `mic.eq_lowmid_freq` |  | uint | Hz | read, set | inferred |  |
| `mic.eq_lowmid_gain` |  | int | -12 to 12 dB | read, set | inferred |  |
| `mic.eq_highmid_freq` |  | uint | Hz | read, set | inferred |  |
| `mic.eq_highmid_gain` |  | int | -12 to 12 dB | read, set | inferred |  |
| `mic.eq_high_freq` |  | uint | Hz | read, set | inferred |  |
| `mic.eq_high_gain` |  | int | -12 to 12 dB | read, set | inferred |  |
| `mic.vu` |  | uint | 0 to 8 | read | code | 0-8 |
| `mic.clipping` |  | bool | true, false | read | guess |  |
| `mic.nominal` |  | bool | true, false | read | guess | -10..-30 dBFS |
| `mic.gating` |  | bool | true, false | read | inferred |  |
| `mic.compressing` |  | bool | true, false | read | inferred |  |

### out

| Signal | N | Type | Values | Access | Confidence | Note |
|---|---|---|---|---|---|---|
| `out.analog.master_volume` |  | int | -80 to 10 dB | read, set | live |  |
| `out.analog.min_volume` |  | int | -80 to -40 dB | read, set | live |  |
| `out.analog.max_volume` |  | int | -30 to 10 dB | read, set | code |  |
| `out.analog.source_level` |  | int | -80 to 10 dB | read, set | code |  |
| `out.analog.mic_level` |  | int | -80 to 10 dB | read, set | code |  |
| `out.analog.mic_pan` |  | int | -32768 to 32767 | read, set | code |  |
| `out.analog.source_balance` |  | int | -32768 to 32767 | read, set | code |  |
| `out.analog.vu` |  | uint | 0 to 8 | read | code | 0-8 (assumed) |
| `out.analog.mute` |  | bool | true, false | read, set | live | on fb = 318, off fb = 319 |
| `out.analog.mic_mute` |  | bool | true, false | read, set | code | on fb = 326, off fb = 327 |
| `out.analog.source_mute` |  | bool | true, false | read, set | code | on fb = 328, off fb = 329 |
| `out.digital.master_volume` |  | int | -80 to 10 dB | read, set | live |  |
| `out.digital.min_volume` |  | int | -80 to -40 dB | read, set | code |  |
| `out.digital.max_volume` |  | int | -30 to 10 dB | read, set | code |  |
| `out.digital.source_level` |  | int | -80 to 10 dB | read, set | code |  |
| `out.digital.mic_level` |  | int | -80 to 10 dB | read, set | code |  |
| `out.digital.mic_pan` |  | int | -32768 to 32767 | read, set | code |  |
| `out.digital.source_balance` |  | int | -32768 to 32767 | read, set | code |  |
| `out.digital.vu` |  | uint | 0 to 8 | read | code | 0-8 (assumed) |
| `out.digital.mute` |  | bool | true, false | read, set | code | on fb = 330, off fb = 331 |
| `out.digital.mic_mute` |  | bool | true, false | read, set | code | on fb = 332, off fb = 333 |
| `out.digital.source_mute` |  | bool | true, false | read, set | live | on fb = 334, off fb = 335 |
| `out.analog.mono` |  | bool | true, false | read, set | live | on = mono |
| `out.analog.limiter` |  | bool | true, false | read, set | live | on = enabled |
| `out.analog.limiter_soft_knee` |  | bool | true, false | read, set | code |  |
| `out.analog.limiter_threshold` |  | int | -80 to 0 dB | read, set | code |  |
| `out.analog.limiter_attack` |  | uint | 1 to 250 ms | read, set | code |  |
| `out.analog.limiter_release` |  | uint | 1 to 1000 ms | read, set | code |  |
| `out.analog.limiter_ratio` |  | uint | 1 to 10 | read, set | code | n:1 |
| `out.analog.bass` |  | int | -12 to 12 dB | read, set | code |  |
| `out.analog.treble` |  | int | -12 to 12 dB | read, set | code |  |
| `out.analog.delay` |  | uint | 0 to 85 ms | read, set | code |  |
| `out.analog.geq_31` |  | int | -12 to 12 dB | read, set | inferred |  |
| `out.analog.geq_63` |  | int | -12 to 12 dB | read, set | inferred |  |
| `out.analog.geq_125` |  | int | -12 to 12 dB | read, set | inferred |  |
| `out.analog.geq_250` |  | int | -12 to 12 dB | read, set | inferred |  |
| `out.analog.geq_500` |  | int | -12 to 12 dB | read, set | inferred |  |
| `out.analog.geq_1k` |  | int | -12 to 12 dB | read, set | inferred |  |
| `out.analog.geq_2k` |  | int | -12 to 12 dB | read, set | inferred |  |
| `out.analog.geq_4k` |  | int | -12 to 12 dB | read, set | inferred |  |
| `out.analog.geq_8k` |  | int | -12 to 12 dB | read, set | inferred |  |
| `out.analog.geq_16k` |  | int | -12 to 12 dB | read, set | inferred |  |
| `out.analog.dsp_enable` |  | enum | off, on | read, set | code |  |
| `out.dm.enabled` |  | bool | true, false | read, set | live | on = output on |
| `out.dm.force_hdcp` |  | bool | true, false | read, set | live | on = HDCP forced |
| `out.dm.interlaced` |  | bool | true, false | read | code |  |
| `out.dm.disabled_by_hdcp` |  | bool | true, false | read | guess |  |
| `out.dm.cec_error` |  | bool | true, false | read | guess |  |
| `out.dm.source_3d_status` |  | enum | 2d, 3d | read | code |  |
| `out.dm.deep_color_mode` |  | uint | 8 to 12 bits | read | inferred |  |
| `out.dm.h_res` |  | uint | from 0 px | read | code |  |
| `out.dm.v_res` |  | uint | from 0 lines | read | code |  |
| `out.dm.hdcp_state` |  | uint |  | read | inferred |  |
| `out.dm.cec_rx` |  | bytes | bytes (hex) | read | inferred | raw CEC frame |
| `out.dm.cec_tx` |  | bytes | bytes (hex) | set | inferred | raw CEC frame |
| `out.hdmi.enabled` |  | bool | true, false | read, set | live | on = output on |
| `out.hdmi.force_hdcp` |  | bool | true, false | read, set | live | on = HDCP forced |
| `out.hdmi.interlaced` |  | bool | true, false | read | code |  |
| `out.hdmi.disabled_by_hdcp` |  | bool | true, false | read | guess |  |
| `out.hdmi.cec_error` |  | bool | true, false | read | live |  |
| `out.hdmi.source_3d_status` |  | enum | 2d, 3d | read | code |  |
| `out.hdmi.deep_color_mode` |  | uint | 8 to 12 bits | read | inferred |  |
| `out.hdmi.h_res` |  | uint | from 0 px | read | code |  |
| `out.hdmi.v_res` |  | uint | from 0 lines | read | code |  |
| `out.hdmi.hdcp_state` |  | uint |  | read | inferred |  |
| `out.hdmi.cec_rx` |  | bytes | bytes (hex) | read | inferred | raw CEC frame |
| `out.hdmi.cec_tx` |  | bytes | bytes (hex) | set | live | raw CEC frame |
| `out.dm.endpoint_online` |  | bool | true, false | read | inferred |  |
| `out.dm.edid_select` |  | uint | from 0 | read, set | code |  |

### sink

| Signal | N | Type | Values | Access | Confidence | Note |
|---|---|---|---|---|---|---|
| `sink.dm.manufacturer` |  | text | text | read | code | text (first byte = flags) |
| `sink.dm.name` |  | text | text | read | code | text (first byte = flags) |
| `sink.dm.pref_timing` |  | text | text | read | code | text (first byte = flags) |
| `sink.dm.serial_number` |  | text | text | read | code | text (first byte = flags) |
| `sink.dm.edid` |  | bytes | bytes (hex) | read | code | raw EDID |
| `sink.hdmi.manufacturer` |  | text | text | read | code | text (first byte = flags) |
| `sink.hdmi.name` |  | text | text | read | code | text (first byte = flags) |
| `sink.hdmi.pref_timing` |  | text | text | read | code | text (first byte = flags) |
| `sink.hdmi.serial_number` |  | text | text | read | code | text (first byte = flags) |
| `sink.hdmi.edid` |  | bytes | bytes (hex) | read | code | raw EDID |

### scaler

| Signal | N | Type | Values | Access | Confidence | Note |
|---|---|---|---|---|---|---|
| `scaler.enabled` |  | enum | off, on | read, set | guess |  |
| `scaler.underscan` |  | enum | none, 2.5pct, 5pct, 7.5pct | read, set | code |  |
| `scaler.display_mode` |  | enum | aspect, stretch, 1:1, zoom | read, set | code |  |
| `scaler.user_resolution` |  | uint | 0 to 47 | read, set | live | index, 0 = EDID preferred |
| `scaler.standby_timeout` |  | enum | on, 5s, 10s, 15s, 30s, 60s, 90s | read, set | code |  |
| `scaler.wall_mode` |  | uint | from 0 | read, set | code |  |
| `scaler.convert_3d` |  | uint | from 0 | read, set | code |  |
| `scaler.test_pattern` |  | uint | from 0 | read, set | code |  |
| `scaler.bezel` |  | uint | from 0 | read, set | code |  |
| `scaler.freeze` |  | bool | true, false | read, set | code |  |
| `scaler.out_h_res` |  | uint | from 0 px | read | inferred |  |
| `scaler.out_v_res` |  | uint | from 0 lines | read | inferred |  |

### Flow signals

Signals of the stock program that have no MCU join. A flow can do them (for example `device.front_panel_lock`: the lockout switch of the Dashboard template). c3hwd does not serve them.

| Signal | N | Type | Values | Access | Confidence | Note |
|---|---|---|---|---|---|---|
| `device.front_panel_lock` |  | bool | true, false | flow | code |  |
| `input.N.name` | 1-8 | text | text | flow | code |  |
| `output.name` |  | text | text | flow | code |  |
| `switch.auto_precedence` |  | uint |  | flow | inferred |  |
| `out.analog.master_volume_up` |  | bool | true, false | flow | code |  |
| `out.analog.master_volume_down` |  | bool | true, false | flow | code |  |
| `out.analog.mic_level_up` |  | bool | true, false | flow | code |  |
| `out.analog.mic_level_down` |  | bool | true, false | flow | code |  |
| `out.analog.source_level_up` |  | bool | true, false | flow | code |  |
| `out.analog.source_level_down` |  | bool | true, false | flow | code |  |
| `out.analog.mute_toggle` |  | bool | true, false | flow | code |  |
| `out.analog.mic_mute_toggle` |  | bool | true, false | flow | code |  |
| `out.analog.source_mute_toggle` |  | bool | true, false | flow | code |  |
| `out.analog.startup_volume` |  | uint |  | flow | code |  |
| `out.analog.preset_number` |  | uint |  | flow | code |  |
| `out.analog.save_preset` |  | bool | true, false | flow | code |  |
| `out.analog.recall_preset` |  | bool | true, false | flow | code |  |
| `out.analog.recalling_preset` |  | bool | true, false | flow | code |  |
| `out.analog.preset_ready_pulse` |  | bool | true, false | flow | code |  |
| `out.digital.master_volume_up` |  | bool | true, false | flow | code |  |
| `out.digital.master_volume_down` |  | bool | true, false | flow | code |  |
| `out.digital.mic_level_up` |  | bool | true, false | flow | code |  |
| `out.digital.mic_level_down` |  | bool | true, false | flow | code |  |
| `out.digital.source_level_up` |  | bool | true, false | flow | code |  |
| `out.digital.source_level_down` |  | bool | true, false | flow | code |  |
| `out.digital.mute_toggle` |  | bool | true, false | flow | code |  |
| `out.digital.mic_mute_toggle` |  | bool | true, false | flow | code |  |
| `out.digital.source_mute_toggle` |  | bool | true, false | flow | code |  |
| `out.digital.startup_volume` |  | uint |  | flow | code |  |
| `out.digital.preset_number` |  | uint |  | flow | code |  |
| `out.digital.save_preset` |  | bool | true, false | flow | code |  |
| `out.digital.recall_preset` |  | bool | true, false | flow | code |  |
| `out.digital.recalling_preset` |  | bool | true, false | flow | code |  |
| `out.digital.preset_ready_pulse` |  | bool | true, false | flow | code |  |
| `out.analog.bass_up` |  | bool | true, false | flow | code |  |
| `out.analog.bass_down` |  | bool | true, false | flow | code |  |
| `out.analog.treble_up` |  | bool | true, false | flow | code |  |
| `out.analog.treble_down` |  | bool | true, false | flow | code |  |
| `out.analog.tone_flat` |  | bool | true, false | flow | code |  |
| `connect_it.*` |  | text | text | flow | code |  |
| `usb_hid.*` |  | text | text | flow | code |  |
| `system.monitor.*` |  | uint |  | flow | code |  |
| `system.control.*` |  | uint |  | flow | code |  |
| `system.info.*` |  | text | text | flow | code |  |

### Not placed yet

Signals of the stock program with no join found yet. c3hwd does not load them.

| Signal | N | Type | Values | Access | Confidence | Note |
|---|---|---|---|---|---|---|
| `out.analog.mixer_bypassed` |  | bool | true, false | read | guess |  |
| `out.digital.mixer_bypassed` |  | bool | true, false | read | guess |  |
| `out.dm.display_physical_address` |  | text | text | read | guess |  |
| `out.hdmi.display_physical_address` |  | text | text | read | guess |  |
| `com.*` |  | text | text | read | guess |  |
| `ir_out.*` |  | text | text | read | guess |  |
| `ir_in.*` |  | text | text | read | guess |  |

## joinmap-dmps3-4k-150-c.tsv (boards with crestron,dmps3-4k-150-c in the compatible list)

### switch

| Signal | N | Type | Values | Access | Confidence | Note |
|---|---|---|---|---|---|---|
| `switch.video_source` |  | enum | none, vga_1, vga_2, vga_3, vga_4, hdmi_1, hdmi_2, hdmi_3, hdmi_4, dm_1, dm_2 | read, set | live | 9 = DM 1 (live), 10 = DM 2 (the MCU took it and input.10.routed came on, with no transmitter on DM 2) |
| `switch.audio_source` |  | enum | none, analog_1, analog_2, analog_3, analog_4, hdmi_1, hdmi_2, hdmi_3, hdmi_4, dm_1, dm_2 | read, set | live | 9 = DM 1 (live). 10 = DM 2: the MCU did not take it with no transmitter on DM 2 (it kept the old source), not tested with one |

### input

| Signal | N | Type | Values | Access | Confidence | Note |
|---|---|---|---|---|---|---|
| `input.N.video_detected` | 9-10 | bool_inv | true, false (inverted wire) | read | code | invert (wire 1 = no video); the join of the HDMI inputs |
| `input.9.sync_detected` |  | bool | true, false | read | live | the join of the HDMI inputs (tested on DM 1) |
| `input.9.h_res` |  | uint | 0 to 4096 px | read | live | the join of the HDMI inputs (tested on DM 1) |
| `input.9.v_res` |  | uint | 0 to 2160 lines | read | live | the join of the HDMI inputs (tested on DM 1) |
| `input.9.refresh_rate` |  | uint | from 0 Hz | read | live | the join of the HDMI inputs (tested on DM 1) |
| `input.N.aspect_ratio` | 9-10 | uint | from 0 | read | code | 16:9 = 1.77; the join of the HDMI inputs |
| `input.9.routed` |  | bool | true, false | read | live | on = this input is the video source; the join of the HDMI inputs (tested on DM 1) |
| `input.N.video_type` | 9-10 | uint | from 0 | read, set | code | the join of the HDMI inputs |
| `input.N.audio_gain` | 9-10 | int | -10 to 10 dB | read, set | inferred | the gains of the inputs follow the input number |
| `input.9.edid` |  | bytes | bytes (hex) | read, set | live | raw EDID block (JOIN-MAP 8.3); the join of the HDMI inputs (tested on DM 1) |
| `input.N.interlaced` | 9-10 | bool | true, false | read | code | the join of the HDMI inputs |
| `input.N.hdcp_active` | 9-10 | bool | true, false | read | inferred | the join of the HDMI inputs |
| `input.N.hdcp_support` | 9-10 | bool | true, false | read, set | inferred | on = HDCP advertised; the join of the HDMI inputs |
| `input.N.audio_detected` | 9-10 | bool | true, false | read | code | the join of the HDMI inputs |
| `input.N.audio_format` | 9-10 | enum | none, pcm, lbr, hbr | read | code | the join of the HDMI inputs |
| `input.N.audio_channels` | 9-10 | uint | 0 to 8 channels | read | code | the join of the HDMI inputs |
| `input.N.3d_status` | 9-10 | enum | 2d, 3d | read | inferred | the join of the HDMI inputs |
| `input.N.deep_color` | 9-10 | uint | 8 to 12 bits | read | inferred | the join of the HDMI inputs |
| `input.N.cec_error` | 9-10 | bool | true, false | read | inferred | the join of the HDMI inputs |
| `input.N.cec_tx` | 9-10 | bytes | bytes (hex) | set | inferred | raw CEC frame; the join of the HDMI inputs |
| `input.N.cec_rx` | 9-10 | bytes | bytes (hex) | read | inferred | raw CEC frame; the join of the HDMI inputs |
| `input.9.dm_link` |  | bool | true, false | read | live | on = the DM link to the transmitter is up (tested on DM 1) |
| `input.9.dm_endpoint` |  | text | text | read | live | the transmitter: "VID <v>:PID <p>:VER <firmware>:DAT <date>:" (decimal, tested on DM 1) |
| `input.N.dm_link_stats` | 9-10 | bytes | bytes (hex) | read | code | 10 bytes: link flags, the bit error history of total/video/audio/blank/control, the largest FMS error of pairs A-D |
| `input.N.dm_long_reach` | 9-10 | enum | off, crestron_endpoint, force_standard | read | code | long reach state |
| `input.N.dm_long_reach_mode` | 9-10 | uint | from 0 | read | code | long reach operation mode |
| `input.N.dm_uart_config` | 9-10 | uint | 0 to 3 | read | code | control UART configuration of the DM link |
| `input.N.dm_uart_function` | 9-10 | uint | 0 to 2 | read | code | control UART function of the DM link |
| `input.10.sync_detected` |  | bool | true, false | read | inferred | the join of the HDMI inputs (tested on DM 1) |
| `input.10.h_res` |  | uint | 0 to 4096 px | read | inferred | the join of the HDMI inputs (tested on DM 1) |
| `input.10.v_res` |  | uint | 0 to 2160 lines | read | inferred | the join of the HDMI inputs (tested on DM 1) |
| `input.10.refresh_rate` |  | uint | from 0 Hz | read | inferred | the join of the HDMI inputs (tested on DM 1) |
| `input.10.routed` |  | bool | true, false | read | live | on = this input is the video source; the join of the HDMI inputs (tested with no transmitter) |
| `input.10.edid` |  | bytes | bytes (hex) | read, set | inferred | raw EDID block (JOIN-MAP 8.3); the join of the HDMI inputs (tested on DM 1) |
| `input.10.dm_link` |  | bool | true, false | read | inferred | on = the DM link to the transmitter is up (tested on DM 1) |
| `input.10.dm_endpoint` |  | text | text | read | inferred | the transmitter: "VID <v>:PID <p>:VER <firmware>:DAT <date>:" (decimal, tested on DM 1) |

### panel

| Signal | N | Type | Values | Access | Confidence | Note |
|---|---|---|---|---|---|---|
| `panel.button.dm_1` |  | bool | true, false | read | live | true while pressed |
| `panel.button.dm_2` |  | bool | true, false | read | live | true while pressed |
| `panel.led.dm_1` |  | enum | off, amber, green_blink, green | set | live | write only |
| `panel.led.dm_2` |  | enum | off, amber, green_blink, green | set | live | write only |

### Flow signals

Signals of the stock program that have no MCU join. A flow can do them (for example `device.front_panel_lock`: the lockout switch of the Dashboard template). c3hwd does not serve them.

| Signal | N | Type | Values | Access | Confidence | Note |
|---|---|---|---|---|---|---|
| `input.N.name` | 9-10 | text | text | flow | code |  |
