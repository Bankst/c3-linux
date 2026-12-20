#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Write one Node-RED flow template.

    rootfs/mkflows.py OUT.json TEMPLATE

The image ships the templates as examples of node-red-contrib-c3 (Import >
Examples in the editor). A new unit starts with the "start" template only.
The code of the function nodes is in rootfs/node-red/functions/, one
JavaScript file per function (js() reads it).
TEMPLATE:
- start: one tab "Start here" that tells the user where the templates are.
- dmps3: the DMPS3 dashboard (FlowFuse Dashboard 2, nodes of
  node-red-contrib-c3, no MQTT broker):
  - page /dashboard/system: the temperatures of the four sensors, a chart
    and the fan speed (read only: c3hwd controls the fans);
  - page /dashboard/av: video and audio source, automatic source, two audio
    levels and a mute candidate, each following the MCU feedback, output
    switches (enable, force HDCP, mutes, mono), an input status table from
    the c3hwd named signals, audio presets and the front panel lockout;
  - page /dashboard/signals: every named signal with its value;
  - page /dashboard/mcus: the state of the USB links to the IN and OUT
    MCUs and a console (a line to an MCU, the reply);
  - page /dashboard/joins: a live log of the joins with their names and
    the list of every join, named or not (both boards).
- dmps3-front-panel: the front panel logic of the stock firmware as
  function nodes (buttons route, LEDs, knob sets the master volumes by
  3 dB per click).
  c3hwd has no front panel logic, so with no such flow the panel does
  nothing. The lockout is the global context value "c3_panel_lock".
- dmps3-ir: IR examples: send codes, show the keys of a remote, use them
  for the volume and the source, learn a key. No dashboard.
- cp3n: the CP3N dashboard (unit state, temperature, COM 1-3, relays and
  versiports, joins).
- cp3n-example: a small CP3N flow by signal names: I/O 1 follows to relay
  1, a pulse on relay 2, a toggle of relay 3 by I/O 2.
"""
import json
import os
import sys

# The code of the function nodes: one readable JavaScript file each.
FUNCS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "node-red", "functions")


def js(name):
    with open(os.path.join(FUNCS, name)) as f:
        return f.read()

TAB, TAB_MCU = "c3tab", "c3tabmcu"
BASE, THEME, PAGE, PAGE_MCU = "c3base", "c3theme", "c3page", "c3pagemcu"
G_TEMP, G_FAN, G_LINK, G_CON = "c3gtemp", "c3gfan", "c3glink", "c3gcon"


def page(nid, name, path, icon, order):
    return {"id": nid, "type": "ui-page", "name": name, "ui": BASE, "path": path, "icon": icon,
            "layout": "grid", "theme": THEME, "breakpoints": [{"name": "Default", "px": "0", "cols": "3"},
            {"name": "Tablet", "px": "576", "cols": "6"}, {"name": "Desktop", "px": "1024", "cols": "12"}],
            "order": order, "className": "", "visible": "true", "disabled": "false"}


def group(nid, name, pg, width, order):
    return {"id": nid, "type": "ui-group", "name": name, "page": pg, "width": str(width), "height": "1",
            "order": order, "showTitle": True, "className": "", "visible": "true", "disabled": "false",
            "groupType": "default"}


nodes = [
    {"id": TAB, "type": "tab", "label": "System", "disabled": False,
     "info": "The temperatures and the fans (node-red-contrib-c3)."},
    {"id": TAB_MCU, "type": "tab", "label": "MCUs", "disabled": False,
     "info": "The IN and OUT MCUs through c3hwd: links, console, reported joins."},
    {"id": BASE, "type": "ui-base", "name": "DMPS3", "path": "/dashboard", "includeClientData": True,
     "acceptsClientConfig": ["ui-control", "ui-notification"], "showPathInSidebar": False,
     "navigationStyle": "default", "titleBarStyle": "default"},
    {"id": THEME, "type": "ui-theme", "name": "DMPS3",
     "colors": {"surface": "#1f2937", "primary": "#0ea5e9", "bgPage": "#eef1f5", "groupBg": "#ffffff", "groupOutline": "#d1d5db"},
     "sizes": {"density": "default", "pagePadding": "12px", "groupGap": "12px", "groupBorderRadius": "6px", "widgetGap": "12px"}},
    page(PAGE, "System", "/system", "thermometer", 1),
    page(PAGE_MCU, "MCUs", "/mcus", "chip", 2),
    group(G_TEMP, "Temperatures", PAGE, 6, 1),
    group(G_FAN, "Fans", PAGE, 6, 2),
    group(G_LINK, "USB links", PAGE_MCU, 4, 1),
    group(G_CON, "Console", PAGE_MCU, 8, 2),
]


def change(nid, z, name, rules, x, y, wires):
    return {"id": nid, "type": "change", "z": z, "name": name, "rules": rules, "x": x, "y": y, "wires": [wires]}


def setp(to, tot="msg"):
    return {"t": "set", "p": "payload", "pt": "msg", "to": to, "tot": tot}


def func(nid, z, name, code, x, y, wires, outputs=1):
    return {"id": nid, "type": "function", "z": z, "name": name, "func": code, "outputs": outputs,
            "timeout": 0, "noerr": 0, "initialize": "", "finalize": "", "libs": [], "x": x, "y": y,
            "wires": wires}


def gauge(nid, grp, order, title, units, lo, hi, segs, x, y):
    return {"id": nid, "type": "ui-gauge", "z": TAB, "name": title, "group": grp, "order": order,
            "width": 3, "height": 3, "gtype": "gauge-half", "gstyle": "needle", "title": title,
            "units": units, "icon": "", "prefix": "", "suffix": "",
            "segments": [{"from": str(a), "color": c} for a, c in segs],
            "min": lo, "max": hi, "sizeThickness": 16, "sizeGap": 4, "sizeKeyThickness": 8,
            "styleRounded": True, "styleGlow": False, "className": "", "x": x, "y": y, "wires": []}


def text(nid, z, grp, order, label, x, y, width=4):
    return {"id": nid, "type": "ui-text", "z": z, "group": grp, "order": order, "width": width, "height": 1,
            "name": label, "label": label, "format": "{{msg.payload}}", "layout": "row-spread",
            "style": False, "font": "", "fontSize": 16, "color": "#717171", "className": "", "x": x, "y": y,
            "wires": []}


# ---- System: temperatures and fans ----
TEMP_SEGS = [(0, "#22c55e"), (45, "#eab308"), (60, "#ef4444")]
SENSORS = [("board", "LM63 board"), ("remote", "LM63 remote"), ("lm77_48", "LM77 0x48"), ("lm77_49", "LM77 0x49")]
nodes += [
    {"id": "temp", "type": "c3-temperature", "z": TAB, "name": "", "topic": "temperature", "interval": 5,
     "x": 140, "y": 160, "wires": [[f"c_t{i}" for i in range(len(SENSORS))] + ["f_chart"]]},
]
for i, (key, title) in enumerate(SENSORS):
    nodes += [
        change(f"c_t{i}", TAB, key, [setp(f"payload.{key}")], 380, 60 + 40 * i, [f"g_t{i}"]),
        gauge(f"g_t{i}", G_TEMP, i + 1, title, "°C", 0, 80, TEMP_SEGS, 600, 60 + 40 * i),
    ]
nodes += [
    func("f_chart", TAB, "chart series", js("chart-series.js"), 390, 240, [["chart"]]),
    {"id": "chart", "type": "ui-chart", "z": TAB, "group": G_TEMP, "name": "Temperatures", "label": "Last hour",
     "order": 5, "chartType": "line", "category": "topic", "categoryType": "msg", "xAxisLabel": "",
     "xAxisProperty": "", "xAxisPropertyType": "timestamp", "xAxisType": "time", "xAxisFormat": "",
     "xAxisFormatType": "auto", "yAxisLabel": "°C", "yAxisProperty": "payload", "ymin": "", "ymax": "",
     "action": "append", "stackSeries": False, "pointShape": "false", "pointRadius": 4, "showLegend": True,
     "removeOlder": "1", "removeOlderUnit": "3600", "removeOlderPoints": "",
     "colors": ["#0ea5e9", "#f97316", "#22c55e", "#a855f7"],
     "textColor": ["#666666"], "textColorDefault": True, "gridColor": ["#e5e5e5"], "gridColorDefault": True,
     "width": 6, "height": 4, "className": "", "x": 620, "y": 240, "wires": [[]]},

    {"id": "fan", "type": "c3-fan", "z": TAB, "name": "", "topic": "fan",
     "x": 380, "y": 360, "wires": [["c_fs", "c_ft"]]},
    change("c_fs", TAB, "speed", [setp("payload.speed")], 580, 320, ["g_fs"]),
    change("c_ft", TAB, "status text",
           [setp("payload.fault ? payload.fault : 'normal (c3hwd controls the fans)'", "jsonata")], 590, 440, ["t_st"]),
    gauge("g_fs", G_FAN, 1, "Fan speed", "%", 0, 100, [(0, "#22c55e"), (60, "#eab308"), (85, "#ef4444")], 820, 300),
    text("t_st", TAB, G_FAN, 2, "Fan state", 820, 440, 6),
]

# ---- MCUs: links, console, joins ----
nodes += [
    {"id": "jin_all", "type": "c3-join-in", "z": TAB_MCU, "name": "links", "mcu": "", "pipe": "",
     "cid": "", "kind": "link", "join": "", "initial": False, "x": 130, "y": 80, "wires": [["f_link"]]},
    func("f_link", TAB_MCU, "link state", js("mcu-link-state.js"), 340, 60, [["t_lin"], ["t_lout"]], 2),
    text("t_lin", TAB_MCU, G_LINK, 1, "IN MCU", 560, 40),
    text("t_lout", TAB_MCU, G_LINK, 2, "OUT MCU", 560, 80),

    {"id": "con_mcu", "type": "ui-dropdown", "z": TAB_MCU, "group": G_CON, "name": "MCU", "label": "MCU",
     "tooltip": "", "order": 1, "width": 2, "height": 1, "passthru": False, "multiple": False, "chips": False,
     "clearable": False, "options": [{"label": "IN", "value": "in", "type": "str"}, {"label": "OUT", "value": "out", "type": "str"}],
     "payload": "", "topic": "mcu", "topicType": "str", "className": "", "typeIsComboBox": False,
     "msgTrigger": "onChange", "x": 140, "y": 300, "wires": [["f_con"]]},
    {"id": "con_line", "type": "ui-text-input", "z": TAB_MCU, "group": G_CON, "name": "command", "label": "Command (Enter sends)",
     "order": 2, "width": 6, "height": 1, "topic": "line", "topicType": "str", "mode": "text", "tooltip": "",
     "delay": 300, "passthru": False, "sendOnDelay": False, "sendOnBlur": False, "sendOnEnter": True,
     "className": "", "clearable": True, "sendOnClear": False, "icon": "", "iconPosition": "left",
     "iconInnerPosition": "inside", "x": 150, "y": 340, "wires": [["f_con"]]},
    func("f_con", TAB_MCU, "console request", js("mcu-console-request.js"), 340, 320, [["rcon"]]),
    {"id": "rcon", "type": "c3-rcon", "z": TAB_MCU, "name": "", "mcu": "in", "x": 530, "y": 320,
     "wires": [["con_out"]]},
    {"id": "con_out", "type": "ui-template", "z": TAB_MCU, "group": G_CON, "page": "", "ui": "", "name": "reply",
     "order": 3, "width": 8, "height": 5, "head": "",
     "format": "<pre style=\"white-space: pre-wrap; font-size: 13px; margin: 0\">{{ msg.payload }}</pre>",
     "storeOutMessages": True, "passthru": False, "resendOnRefresh": True, "templateScope": "local",
     "className": "", "x": 710, "y": 320, "wires": [[]]},
]

# The link texts: the link events, and the MCU uptime every 10 s.
nodes += [
    {"id": "inj_link", "type": "inject", "z": TAB_MCU, "name": "every 10 s", "props": [{"p": "payload"}],
     "repeat": "10", "crontab": "", "once": True, "onceDelay": "3", "topic": "", "payload": "UPTIME",
     "payloadType": "str", "x": 130, "y": 400, "wires": [["rc_in", "rc_out"]]},
    {"id": "rc_in", "type": "c3-rcon", "z": TAB_MCU, "name": "uptime in", "mcu": "in", "x": 330, "y": 380,
     "wires": [["f_up_in"]]},
    {"id": "rc_out", "type": "c3-rcon", "z": TAB_MCU, "name": "uptime out", "mcu": "out", "x": 330, "y": 420,
     "wires": [["f_up_out"]]},
    func("f_up_in", TAB_MCU, "uptime text", js("mcu-uptime-text.js"), 520, 380, [["t_lin"]]),
    func("f_up_out", TAB_MCU, "uptime text", js("mcu-uptime-text.js"), 520, 420, [["t_lout"]]),
]


# ---- AV: routing, levels, mute (joins tested on the unit) ----
TAB_AV, PAGE_AV, G_ROUTE, G_AUDIO = "c3tabav", "c3pageav", "c3groute", "c3gaudio"
# The sources by their names in the signal table. The function "source
# options" replaces them with the sources of the signal table of the unit
# (a DMPS3-4K-150-C adds DM 1 and DM 2).
SOURCES_V = [("None", "none")] + [(f"VGA {i}", f"vga_{i}") for i in range(1, 5)] + [(f"HDMI {i}", f"hdmi_{i}") for i in range(1, 5)]
SOURCES_A = [("None", "none")] + [(f"Analog in {i}", f"analog_{i}") for i in range(1, 5)] + [(f"HDMI {i}", f"hdmi_{i}") for i in range(1, 5)]
nodes += [
    {"id": TAB_AV, "type": "tab", "label": "AV", "disabled": False,
     "info": "Routing and audio through c3hwd (IN MCU: switch ID 0x00, audio ID 0x0D)."},
    page(PAGE_AV, "AV", "/av", "video-input-hdmi", 0),
    group(G_ROUTE, "Routing", PAGE_AV, 6, 1),
    group(G_AUDIO, "Audio", PAGE_AV, 6, 2),
]


def sig(nid, signal, wires, z=None):
    return {"id": nid, "type": "c3-signal", "z": z or TAB_AV, "name": "", "signal": signal, "x": 0, "y": 0,
            "wires": [wires]}


def source_dropdown(nid, label, order, sources, wires):
    return {"id": nid, "type": "ui-dropdown", "z": TAB_AV, "group": G_ROUTE, "name": label, "label": label,
            "tooltip": "", "order": order, "width": 6, "height": 1, "passthru": False, "multiple": False,
            "chips": False, "clearable": False,
            "options": [{"label": n, "value": v, "type": "str"} for n, v in sources],
            "payload": "", "topic": "", "topicType": "str", "className": "", "typeIsComboBox": False,
            "msgTrigger": "onChange", "x": 0, "y": 0, "wires": [wires]}


def level_slider(nid, label, order, wires):
    return {"id": nid, "type": "ui-slider", "z": TAB_AV, "group": G_AUDIO, "name": label, "label": label,
            "tooltip": "", "order": order, "width": 6, "height": 1, "passthru": False, "outs": "end",
            "topic": "", "topicType": "str", "thumbLabel": "always", "showTicks": "false",
            "min": -80, "max": 10, "step": 0.5, "className": "", "iconPrepend": "", "iconAppend": "",
            "color": "", "colorTrack": "", "colorThumb": "", "showTextField": True, "x": 0, "y": 0,
            "wires": [wires]}


# Each widget and its signal: the signal gives the value to the widget,
# the widget gives a new value to the signal. The values are in the units
# of the signal table (sources by name, volumes in dB).
nodes += [
    sig("s_vid", "switch.video_source", ["dd_vid"]),
    source_dropdown("dd_vid", "Video source", 1, SOURCES_V, ["s_vid"]),
    sig("s_aud", "switch.audio_source", ["dd_aud"]),
    source_dropdown("dd_aud", "Audio source", 2, SOURCES_A, ["s_aud"]),
    sig("s_auto", "switch.auto_mode", ["sw_auto"]),
    {"id": "sw_auto", "type": "ui-switch", "z": TAB_AV, "group": G_ROUTE, "name": "Auto", "label": "Automatic source",
     "tooltip": "", "order": 3, "width": 6, "height": 1, "passthru": False, "decouple": True, "topic": "",
     "topicType": "str", "style": "", "className": "", "layout": "row-spread", "clickableArea": "switch",
     "onvalue": "true", "onvalueType": "bool", "onicon": "", "oncolor": "",
     "offvalue": "false", "offvalueType": "bool", "officon": "", "offcolor": "",
     "x": 0, "y": 0, "wires": [["s_auto"]]},
    sig("s_319", "out.analog.master_volume", ["sl_319"]),
    level_slider("sl_319", "Master volume, AUDIO OUT (dB)", 1, ["s_319"]),
    sig("s_337", "out.digital.master_volume", ["sl_337"]),
    level_slider("sl_337", "Master volume, HDMI and DM OUT (dB)", 2, ["s_337"]),
]


# ---- Front panel lockout: the "dmps3-front-panel" template reads it ----
G_PANEL = "c3gpanel"
nodes += [
    group(G_PANEL, "Front panel", PAGE_AV, 6, 3),
    {"id": "sw_lock", "type": "ui-switch", "z": TAB_AV, "group": G_PANEL, "name": "Lock", "label": "Front panel locked",
     "tooltip": "The flow of the Front panel template (Import > Examples) ignores the buttons and the knob",
     "order": 1, "width": 6, "height": 1, "passthru": False, "decouple": False,
     "topic": "", "topicType": "str", "style": "", "className": "", "layout": "row-spread", "clickableArea": "switch",
     "onvalue": "true", "onvalueType": "bool", "onicon": "", "oncolor": "",
     "offvalue": "false", "offvalueType": "bool", "officon": "", "offcolor": "",
     "x": 560, "y": 520, "wires": [["set_lock"]]},
    {"id": "set_lock", "type": "change", "z": TAB_AV, "name": "c3_panel_lock",
     "rules": [{"t": "set", "p": "c3_panel_lock", "pt": "global", "to": "payload", "tot": "msg"}],
     "action": "", "property": "", "from": "", "to": "", "reg": False, "x": 760, "y": 520, "wires": [[]]},
]


# ---- Front panel logic (template "dmps3-front-panel"): the stock
# out-of-box behaviour as function nodes. c3hwd reports the buttons and the
# knob and has no panel logic of its own. ----
TAB_PANEL = "c3tabpanel"

def psig(nid, name, signal, wires):
    return {"id": nid, "type": "c3-signal", "z": TAB_PANEL, "name": name, "signal": signal, "x": 0, "y": 0,
            "wires": [wires]}


panel_nodes = [
    {"id": TAB_PANEL, "type": "tab", "label": "Front panel", "disabled": False,
     "info": "The front panel logic of the stock firmware, by signal names: an input button routes the input "
             "(DM 1 and DM 2 too on a DMPS3-4K-150-C), "
             "AUTO turns the automatic source selection on or off, the LEDs show sync and route, the knob sets "
             "both master volumes by 3 dB per click. Edit it here. c3hwd has no front panel logic: when this "
             "flow does not run, the front panel does nothing. The global context value c3_panel_lock (the "
             "switch on the AV page of the DMPS3 dashboard) locks the panel."},
    psig("fp_btn", "buttons", "panel.button.*", ["fp_buttons"]),
    func("fp_buttons", TAB_PANEL, "buttons -> route", js("panel-buttons.js"), 0, 0, [["fp_set"], ["fp_leds"]], outputs=2),
    psig("fp_sw", "switch", "switch.*", ["fp_leds"]),
    psig("fp_sync", "sync of the inputs", "input.*.sync_detected", ["fp_leds"]),
    func("fp_leds", TAB_PANEL, "LEDs", js("panel-leds.js"), 0, 0, [["fp_set"]]),
    psig("fp_knob", "knob", "panel.knob", ["fp_knobf"]),
    psig("fp_vol", "volumes and limits", "out.*_volume", ["fp_knobf"]),
    func("fp_knobf", TAB_PANEL, "knob -> volume", js("panel-knob.js"), 0, 0, [["fp_set"]]),
    psig("fp_set", "set", "", []),
]


# ---- Audio presets 1-5 per output (c3hwd keeps them) ----
G_PRESET = "c3gpreset"


def preset_buttons(nid, label, order, x, y, wires):
    return {"id": nid, "type": "ui-button-group", "z": TAB_AV, "group": G_PRESET, "name": label, "label": label,
            "order": order, "width": 6, "height": 1, "className": "", "rounded": True, "useThemeColors": True,
            "passthru": False, "options": [{"label": str(n), "value": str(n), "valueType": "num"} for n in range(1, 6)],
            "topic": "topic", "topicType": "msg", "x": x, "y": y, "wires": [wires]}


nodes += [group(G_PRESET, "Audio presets", PAGE_AV, 6, 6)]
for i, (out, name) in enumerate([("analog", "AUDIO OUT"), ("digital", "HDMI/DM OUT")]):
    y = 1100 + 120 * i
    nodes += [
        preset_buttons(f"pb_rc{i}", f"Recall {name}", 4 * i + 1, 180, y, [f"pc_rc{i}"]),
        change(f"pc_rc{i}", TAB_AV, "recall", [{"t": "set", "p": "topic", "pt": "msg", "to": "recall", "tot": "str"}], 400, y, [f"pr{i}"]),
        preset_buttons(f"pb_sv{i}", f"Save {name} to", 4 * i + 2, 180, y + 40, [f"pc_sv{i}"]),
        change(f"pc_sv{i}", TAB_AV, "save", [{"t": "set", "p": "topic", "pt": "msg", "to": "save", "tot": "str"}], 400, y + 40, [f"pr{i}"]),
        {"id": f"pr{i}", "type": "c3-preset", "z": TAB_AV, "name": "", "output": out,
         "x": 620, "y": y + 20, "wires": [[]]},
    ]


# ---- Outputs and inputs (named signals, c3hwd join map) ----
G_OUT, G_IN, PAGE_SIG, G_SIG = "c3gout", "c3gin", "c3pagesig", "c3gsig"
OUT_SWITCHES = [
    ("out.hdmi.enabled", "HDMI OUT enabled"),
    ("out.dm.enabled", "DM OUT enabled"),
    ("out.hdmi.force_hdcp", "HDMI OUT force HDCP"),
    ("out.dm.force_hdcp", "DM OUT force HDCP"),
    ("out.analog.mute", "AUDIO OUT muted"),
    ("out.digital.mute", "HDMI/DM audio muted"),
    ("out.analog.mono", "AUDIO OUT mono"),
]
nodes += [
    group(G_OUT, "Outputs", PAGE_AV, 6, 4),
    group(G_IN, "Inputs", PAGE_AV, 12, 5),
    page(PAGE_SIG, "Signals", "/signals", "format-list-bulleted", 3),
    group(G_SIG, "All named signals (c3hwd join map)", PAGE_SIG, 12, 1),
]
for i, (sig, label) in enumerate(OUT_SWITCHES):
    nodes += [
        {"id": f"os_sig{i}", "type": "c3-signal", "z": TAB_AV, "name": "", "signal": sig,
         "x": 160, "y": 600 + 40 * i, "wires": [[f"os_sw{i}"]]},
        {"id": f"os_sw{i}", "type": "ui-switch", "z": TAB_AV, "group": G_OUT, "name": label, "label": label,
         "tooltip": sig, "order": i + 1, "width": 6, "height": 1, "passthru": False, "decouple": True, "topic": "",
         "topicType": "str", "style": "", "className": "", "layout": "row-spread", "clickableArea": "switch",
         "onvalue": "true", "onvalueType": "bool", "onicon": "", "oncolor": "",
         "offvalue": "false", "offvalueType": "bool", "officon": "", "offcolor": "",
         "x": 420, "y": 600 + 40 * i, "wires": [[f"os_sig{i}"]]},
    ]
nodes += [
    {"id": "sigs", "type": "c3-signals", "z": TAB_AV, "name": "", "interval": 1000,
     "x": 140, "y": 920, "wires": [["f_inputs", "f_sigs", "f_srcopt"]]},
    func("f_srcopt", TAB_AV, "source options", js("source-options.js"), 360, 840, [["dd_vid"], ["dd_aud"]],
         outputs=2),
    func("f_inputs", TAB_AV, "input table", js("av-input-table.js"), 360, 900, [["tbl_in"]]),
    {"id": "tbl_in", "type": "ui-table", "z": TAB_AV, "group": G_IN, "name": "inputs", "label": "", "order": 1,
     "width": 12, "height": 5, "maxrows": 10, "passthru": False, "autocols": True, "showSearch": False,
     "selectionType": "none", "columns": [], "mobileBreakpoint": "sm", "mobileBreakpointType": "defaults",
     "action": "replace", "className": "", "x": 560, "y": 900, "wires": []},
    func("f_sigs", TAB_AV, "signal table", js("signal-table.js"),
         360, 960, [["tbl_sig"]]),
    {"id": "tbl_sig", "type": "ui-table", "z": TAB_AV, "group": G_SIG, "name": "signals", "label": "", "order": 1,
     "width": 12, "height": 12, "maxrows": 25, "passthru": False, "autocols": True, "showSearch": True,
     "selectionType": "none", "columns": [], "mobileBreakpoint": "sm", "mobileBreakpointType": "defaults",
     "action": "replace", "className": "", "x": 560, "y": 960, "wires": []},
]



# ---- System state (both boards): board, uptime, load, clock, addresses ----
G_SYS = "c3gsys"
SYS_TEMPLATE = ("<table style=\"font-size: 14px\">"
                "<tr><td>Board</td><td>{{ msg.payload.model }} ({{ msg.payload.hostname }})</td></tr>"
                "<tr><td>LAN</td><td>{{ msg.payload.lan || (msg.payload.addresses.eth0 || []).join(', ') }}</td></tr>"
                "<tr><td>Interfaces</td><td>{{ Object.entries(msg.payload.addresses).map(([k, v]) => k + ' ' + v.join(' ')).join(', ') }}</td></tr>"
                "<tr><td>Time (UTC)</td><td>{{ msg.payload.time.replace('T', ' ').slice(0, 19) }}</td></tr>"
                "<tr><td>Uptime</td><td>{{ Math.floor(msg.payload.uptime_s / 86400) }} d {{ new Date(msg.payload.uptime_s * 1000).toISOString().slice(11, 19) }}</td></tr>"
                "<tr><td>Load</td><td>{{ msg.payload.load.join(' ') }}</td></tr>"
                "<tr><td>Memory</td><td>{{ msg.payload.mem_used_pct }} % used</td></tr></table>")


def system_nodes(tab, pg, order):
    return [
        group(G_SYS, "Unit", pg, 6, order),
        {"id": "sys", "type": "c3-system", "z": tab, "name": "", "interval": 10, "x": 140, "y": 40,
         "wires": [["sys_t"]]},
        {"id": "sys_t", "type": "ui-template", "z": tab, "group": G_SYS, "page": "", "ui": "", "name": "unit state",
         "order": 1, "width": 6, "height": 4, "head": "", "format": SYS_TEMPLATE, "storeOutMessages": True,
         "passthru": False, "resendOnRefresh": True, "templateScope": "local", "className": "", "x": 340, "y": 40,
         "wires": [[]]},
    ]


nodes += system_nodes(TAB, PAGE, 0)


def cp3n_nodes():
    """The CP3N: unit state, the temperature of the DS3231, COM 1-3."""
    tab_c = "c3tabcom"
    page_c = "c3pagecom"
    out = [n for n in nodes if n["id"] in (BASE, THEME, TAB, PAGE)]
    for n in out:
        if n["id"] == BASE:
            n["name"] = "CP3N"
        if n["id"] == TAB:
            n["info"] = "The unit state and the temperature (node-red-contrib-c3)."
    out += system_nodes(TAB, PAGE, 0)
    out += [
        group(G_TEMP, "Temperature", PAGE, 6, 1),
        {"id": "temp", "type": "c3-temperature", "z": TAB, "name": "", "topic": "temperature", "interval": 10,
         "x": 140, "y": 200, "wires": [["c_t0", "f_chart"]]},
        change("c_t0", TAB, "ds3231", [setp("payload.ds3231_68")], 380, 180, ["g_t0"]),
        gauge("g_t0", G_TEMP, 1, "Board (DS3231)", "°C", 0, 80, TEMP_SEGS, 600, 180),
        func("f_chart", TAB, "chart series", js("chart-series.js"), 390, 240, [["chart"]]),
        dict(next(n for n in nodes if n["id"] == "chart")),
        {"id": tab_c, "type": "tab", "label": "COM", "disabled": False,
         "info": "COM 1-3: the Exar USB UARTs (c3hwd)."},
        page(page_c, "COM", "/com", "serial-port", 2),
    ]
    # I/O page: relays 1-8 and versiports 1-8 of the I/O processor.
    tab_io, page_io, g_rel, g_vp = "c3tabio", "c3pageio", "c3grel", "c3gvp"
    out += [
        {"id": tab_io, "type": "tab", "label": "I/O", "disabled": False,
         "info": "Relays and versiports of the I/O processor, by signal name (relay.N, versiport.N.*). "
                 "At start, a function sets the versiports to digital inputs with the pull-up."},
        page(page_io, "I/O", "/io", "electric-switch", 3),
        group(g_rel, "Relays", page_io, 6, 1),
        group(g_vp, "Versiports (digital in, pull-up)", page_io, 6, 2),
    ]
    # Relays and versiports by name (signal table joinmap-cp3.tsv).
    out += [
        {"id": "vp_start", "type": "inject", "z": tab_io, "name": "at start", "props": [{"p": "payload"}],
         "repeat": "", "crontab": "", "once": True, "onceDelay": "10", "topic": "", "payload": "",
         "payloadType": "date", "x": 140, "y": 40, "wires": [["vp_setup"]]},
        func("vp_setup", tab_io, "versiport setup", js("versiport-setup.js"), 340, 40, [["vp_set"]]),
        {"id": "vp_set", "type": "c3-signal", "z": tab_io, "name": "set", "signal": "", "x": 540, "y": 40,
         "wires": [[]]},
    ]
    for i in range(1, 9):
        out += [
            {"id": f"rel{i}_sw", "type": "ui-switch", "z": tab_io, "group": g_rel, "name": f"Relay {i}",
             "label": f"Relay {i}", "tooltip": f"relay.{i}", "order": i, "width": 3, "height": 1,
             "passthru": False, "decouple": True, "topic": "", "topicType": "str", "style": "", "className": "",
             "layout": "row-spread", "clickableArea": "switch", "onvalue": "true", "onvalueType": "bool",
             "onicon": "", "oncolor": "", "offvalue": "false", "offvalueType": "bool", "officon": "",
             "offcolor": "", "x": 140, "y": 40, "wires": [[f"rel{i}"]]},
            {"id": f"rel{i}", "type": "c3-signal", "z": tab_io, "name": "", "signal": f"relay.{i}",
             "x": 340, "y": 40, "wires": [[f"rel{i}_sw"]]},
            {"id": f"vp{i}", "type": "c3-signal", "z": tab_io, "name": "", "signal": f"versiport.{i}.digital",
             "x": 140, "y": 40, "wires": [[f"vp{i}_t"]]},
            text(f"vp{i}_t", tab_io, g_vp, i, f"Versiport {i}", 340, 40, 3),
        ]

    out += joins_nodes(4)
    # Signals page: every named signal of the CP3N with its value, type,
    # values and access (the same table as on the DMPS3).
    tab_s, page_s, g_s = "c3tabcpsig", "c3pagecpsig", "c3gcpsig"
    out += [
        {"id": tab_s, "type": "tab", "label": "Signals", "disabled": False,
         "info": "Every named signal of the unit (c3hwd signal table) with its value, type, values and access. "
                 "On the command line: c3hwd signals."},
        page(page_s, "Signals", "/signals", "format-list-bulleted", 5),
        group(g_s, "All named signals", page_s, 12, 1),
        {"id": "cp_sigs", "type": "c3-signals", "z": tab_s, "name": "", "interval": 1000, "x": 0, "y": 0,
         "wires": [["cp_sigf"]]},
        func("cp_sigf", tab_s, "signal table", js("signal-table.js"), 0, 0, [["cp_sigt"]]),
        ui_table("cp_sigt", tab_s, g_s, 1, "signals", 12),
    ]
    for i in (1, 2, 3):
        g = f"c3gcom{i}"
        out += [
            group(g, f"COM {i}", page_c, 4, i),
            {"id": f"com{i}_baud", "type": "ui-dropdown", "z": tab_c, "group": g, "name": f"COM {i} baud",
             "label": "Baud", "tooltip": "", "order": 1, "width": 4, "height": 1, "passthru": False,
             "multiple": False, "chips": False, "clearable": False,
             "options": [{"label": str(b), "value": b, "type": "num"} for b in (1200, 2400, 4800, 9600, 19200, 38400, 57600, 115200)],
             "payload": "", "topic": "baud", "topicType": "str", "className": "", "typeIsComboBox": False,
             "msgTrigger": "onChange", "x": 140, "y": 40, "wires": [[f"com{i}_cfg"]]},
            func(f"com{i}_cfg", tab_c, "settings", js("com-settings.js"),
                 340, 40, [[f"com{i}"]]),
            {"id": f"com{i}_tx", "type": "ui-text-input", "z": tab_c, "group": g, "name": f"COM {i} send",
             "label": "Send (Enter, adds CR)", "order": 2, "width": 4, "height": 1, "topic": "", "topicType": "str",
             "mode": "text", "tooltip": "", "delay": 300, "passthru": False, "sendOnDelay": False, "sendOnBlur": False,
             "sendOnEnter": True, "className": "", "clearable": True, "sendOnClear": False, "icon": "",
             "iconPosition": "left", "iconInnerPosition": "inside", "x": 140, "y": 80, "wires": [[f"com{i}_cr"]]},
            func(f"com{i}_cr", tab_c, "add CR", js("com-add-cr.js"),
                 340, 80, [[f"com{i}"]]),
            {"id": f"com{i}", "type": "c3-com", "z": tab_c, "name": "", "port": i, "baud": 9600,
             "parity": "none", "dataBits": 8, "stopBits": 1, "handshake": "none", "pace": 0, "x": 540, "y": 60,
             "wires": [[f"com{i}_log"]]},
            func(f"com{i}_log", tab_c, "receive log", js("com-receive-log.js"), 720, 60, [[f"com{i}_rx"]]),
            {"id": f"com{i}_rx", "type": "ui-template", "z": tab_c, "group": g, "page": "", "ui": "",
             "name": f"COM {i} received", "order": 3, "width": 4, "height": 5, "head": "",
             "format": "<pre style=\"white-space: pre-wrap; font-size: 12px; margin: 0\">{{ msg.payload }}</pre>",
             "storeOutMessages": True, "passthru": False, "resendOnRefresh": True, "templateScope": "local",
             "className": "", "x": 900, "y": 60, "wires": [[]]},
        ]
    return out


START_INFO = """This unit runs **c3-linux**. c3hwd runs the hardware and gives Node-RED
the signals of the unit. The flows are yours: this tab is only a note.
You can delete it.

### Import a ready-made flow

1. Open the menu (the three lines at the top right) and click **Import**.
2. In the import window, click **Examples** on the left.
3. Open **node-red-contrib-c3**, then the folder of your unit (**DMPS3** or
   **CP3N**), and select a flow.
4. Click **Import**. The flow comes in on tabs of its own.
5. Click **Deploy** (top right).

Import each flow once. To start again from the template, delete its tabs,
deploy, and import it again.

### The examples

**DMPS3 > Dashboard**: a dashboard at `/dashboard` with five pages:

- *System*: the unit state, the temperatures with a chart, and the fan
  speed. c3hwd controls the fans. The page shows the speed only.
- *AV*: the video and audio source, the automatic source selection, the
  audio levels and mutes, the output switches, the input status, the
  audio presets and the front panel lockout.
- *Signals*: every named signal of the unit with its value.
- *MCUs*: the USB links to the IN and OUT controllers and a console.
- *Joins*: the tools to find joins. A live log of the joins with their
  signal names (filter, pause), and the list of every join that the
  controllers report, named or not.

**DMPS3 > Front panel**: the front panel behavior of the stock firmware.
An input button routes that input, AUTO turns the automatic source
selection on or off, the LEDs show the sync and the route, and the knob
sets the volume. c3hwd has no front panel logic. With no such flow, the
buttons and the knob do nothing. The lockout switch on the AV page of
the Dashboard locks the panel.

**DMPS3 > Example - IR**: four small parts to read and change: send IR
codes, show the keys of a remote, use its keys for the volume and the
source, and learn a key.

**CP3N > Dashboard**: a dashboard at `/dashboard` with five pages:

- *System*: the unit state and the temperature with a chart.
- *COM*: COM 1 to 3, each with the baud rate, a send field and a log of
  the received text.
- *I/O*: relays 1 to 8 and versiports 1 to 8 (digital inputs).
- *Joins*: the live log and the list of the joins, as on the DMPS3.
- *Signals*: every named signal (relays, I/O channels) with its value,
  type, values and access.

**CP3N > Example - inputs and relays**: a small flow to read and
change: relay 1 follows I/O 1, an inject node pulses relay 2, and I/O 2
switches relay 3 on and off. It uses only signal names.

### Help

The help of each c3 node is in the side bar (the book icon). The help of
c3-join-in lists the joins of the DMPS3 front panel. On the command line
of the unit, `c3hwd signals` lists the named signals with their values,
`c3hwd watch` shows the joins live and `c3hwd joins` lists them all."""

START_LINES = [
    "Start here: open this comment, or the description of this tab, for the details",
    "1. Menu (three lines, top right) > Import",
    "2. Examples > node-red-contrib-c3 > DMPS3 or CP3N > select a flow > Import",
    "3. Deploy (top right)",
    "DMPS3 > Dashboard: /dashboard with temperatures, fan, routing, audio, presets, signals, MCUs, joins",
    "DMPS3 > Front panel: stock front panel behavior (buttons route, LEDs, knob sets the volume)",
    "DMPS3 > Example - IR: send codes, use the keys of a remote, learn a key",
    "CP3N > Dashboard: /dashboard with unit state, temperature, COM 1-3, relays, versiports, joins, signals",
    "CP3N > Example - inputs and relays: a small flow by signal names, to read and change",
    "You can delete this tab",
]


def start_nodes():
    tab = "c3tabstart"
    out = [{"id": tab, "type": "tab", "label": "Start here", "disabled": False, "info": START_INFO}]
    for i, line in enumerate(START_LINES):
        y = 60 + 50 * i + (30 if i >= 4 else 0) + (30 if i >= 9 else 0)
        out.append({"id": f"c3start{i}", "type": "comment", "z": tab, "name": line,
                    "info": START_INFO if i == 0 else "", "x": 60 + len(line) * 7 // 2, "y": y, "wires": []})
    return out


# ---- Joins page (both boards): the tools to find joins. A live log of the
# joins with their names (c3-join-log: filter, pause, clear), and the list
# of every join that the MCUs report, named or not, with rows for a signal
# table. Raw joins on purpose: this is where the names come from. ----
TAB_JOINS, PAGE_JOINS, G_LOG, G_ALL, G_TSV = "c3tabjoins", "c3pagejoins", "c3glog", "c3gall", "c3gtsv"

def ui_switch(nid, z, grp, order, label, topic, wires, width=3):
    return {"id": nid, "type": "ui-switch", "z": z, "group": grp, "name": label, "label": label, "tooltip": "",
            "order": order, "width": width, "height": 1, "passthru": False, "decouple": False, "topic": topic,
            "topicType": "str", "style": "", "className": "", "layout": "row-left", "clickableArea": "switch",
            "onvalue": "true", "onvalueType": "bool", "onicon": "", "oncolor": "",
            "offvalue": "false", "offvalueType": "bool", "officon": "", "offcolor": "", "x": 0, "y": 0, "wires": [wires]}


def ui_button(nid, z, grp, order, label, payload, ptype, topic, wires, width=3):
    return {"id": nid, "type": "ui-button", "z": z, "group": grp, "name": label, "label": label, "order": order,
            "width": width, "height": 1, "emulateClick": False, "tooltip": "", "color": "", "bgcolor": "",
            "className": "", "icon": "", "iconPosition": "left", "payload": payload, "payloadType": ptype,
            "topic": topic, "topicType": "str", "buttonColor": "", "textColor": "", "iconColor": "",
            "enableClick": True, "enablePointerdown": False, "pointerdownPayload": "", "pointerdownPayloadType": "str",
            "enablePointerup": False, "pointerupPayload": "", "pointerupPayloadType": "str", "x": 0, "y": 0,
            "wires": [wires]}


def ui_table(nid, z, grp, order, name, height):
    return {"id": nid, "type": "ui-table", "z": z, "group": grp, "name": name, "label": "", "order": order,
            "width": 12, "height": height, "maxrows": 20, "passthru": False, "autocols": True, "showSearch": True,
            "selectionType": "none", "columns": [], "mobileBreakpoint": "sm", "mobileBreakpointType": "defaults",
            "action": "replace", "className": "", "x": 0, "y": 0, "wires": []}


def joins_nodes(order):
    z = TAB_JOINS
    return [
        {"id": z, "type": "tab", "label": "Joins", "disabled": False,
         "info": "Tools to find joins (raw, on purpose). Live log: the joins that the MCUs report, with the "
                 "signal name when the table has one. Press a front panel button and read the newest rows. "
                 "All joins: every join that the MCUs report, named or not, and rows for a signal table "
                 "(joinmap-<model>.tsv) for the unnamed ones. The same tools on the command line: "
                 "c3hwd watch and c3hwd joins."},
        page(PAGE_JOINS, "Joins", "/joins", "magnify", order),
        group(G_LOG, "Live log", PAGE_JOINS, 12, 1),
        group(G_ALL, "All joins", PAGE_JOINS, 12, 2),
        group(G_TSV, "Rows for a signal table (unnamed joins)", PAGE_JOINS, 12, 3),
        {"id": "jl_filter", "type": "ui-text-input", "z": z, "group": G_LOG, "name": "filter", "label": "Filter (any column)",
         "order": 1, "width": 6, "height": 1, "topic": "filter", "topicType": "str", "mode": "text", "tooltip": "",
         "delay": 300, "passthru": False, "sendOnDelay": True, "sendOnBlur": True, "sendOnEnter": True,
         "className": "", "clearable": True, "sendOnClear": True, "icon": "", "iconPosition": "left",
         "iconInnerPosition": "inside", "x": 0, "y": 0, "wires": [["jlog"]]},
        ui_switch("jl_pause", z, G_LOG, 2, "Pause", "pause", ["jlog"], 3),
        ui_button("jl_clear", z, G_LOG, 3, "Clear", "", "str", "clear", ["jlog"], 3),
        {"id": "jlog", "type": "c3-join-log", "z": z, "name": "live log", "rows": 200, "interval": 500,
         "x": 0, "y": 0, "wires": [["jl_tbl"]]},
        ui_table("jl_tbl", z, G_LOG, 4, "live log", 8),
        ui_button("ja_ask", z, G_ALL, 1, "Ask the MCUs and list", '{"cmd":"joins","update":true}', "json", "",
                  ["ja_cmd"], 4),
        ui_switch("ja_unnamed", z, G_ALL, 2, "Unnamed only", "unnamed", ["ja_list"], 3),
        {"id": "ja_start", "type": "inject", "z": z, "name": "at start", "props": [{"p": "payload"}],
         "repeat": "", "crontab": "", "once": True, "onceDelay": "5", "topic": "",
         "payload": '{"cmd":"joins"}', "payloadType": "json", "x": 0, "y": 0, "wires": [["ja_cmd"]]},
        {"id": "ja_cmd", "type": "c3-command", "z": z, "name": "joins", "x": 0, "y": 0, "wires": [["ja_list"]]},
        func("ja_list", z, "rows", js("joins-list.js"), 0, 0, [["ja_tbl"], ["ja_tsv"], ["ja_count"]], 3),
        {"id": "ja_count", "type": "ui-text", "z": z, "group": G_ALL, "order": 3, "width": 5, "height": 1,
         "name": "count", "label": "", "format": "{{msg.payload}}", "layout": "row-left", "style": False, "font": "",
         "fontSize": 16, "color": "#717171", "className": "", "x": 0, "y": 0, "wires": []},
        ui_table("ja_tbl", z, G_ALL, 4, "all joins", 8),
        {"id": "ja_tsv", "type": "ui-template", "z": z, "group": G_TSV, "page": "", "ui": "", "name": "tsv rows",
         "order": 1, "width": 12, "height": 4, "head": "",
         "format": "<textarea readonly style=\"width: 100%; height: 180px; font-family: monospace; font-size: 12px\">"
                   "{{ msg.payload }}</textarea>",
         "storeOutMessages": True, "passthru": False, "resendOnRefresh": True, "templateScope": "local",
         "className": "", "x": 0, "y": 0, "wires": [[]]},
    ]


nodes += joins_nodes(4)

# ---- Example for the CP3N (template "cp3n-example"): inputs and relays
# by name, in three small parts. No dashboard, so it imports next to the
# Dashboard template. The nodes are placed by hand: a comment over each
# part. ----
EX_INFO = """A small example of a CP3N flow with signal names (no Crestron joins).

1. **Follow**: relay 1 is closed while I/O 1 is on ground (G). Two
   c3-signal nodes, wired together, no code.
2. **Pulse**: click the button of the inject node "pulse relay 2": relay 2
   closes for 1 second.
3. **Toggle**: each press on I/O 2 (to ground and back) switches relay 3
   on or off.

At start, the setup sets I/O 1 and I/O 2 as digital inputs with the
pull-up. The debug node shows each change of an input in the debug side
bar. The signals: docs/signals.md, or the picker of the c3-signal node."""


def ex_sig(nid, name, signal, x, y, wires, z="ex_tab"):
    return {"id": nid, "type": "c3-signal", "z": z, "name": name, "signal": signal, "x": x, "y": y,
            "wires": [wires]}


def ex_comment(nid, text, y, z="ex_tab"):
    return {"id": nid, "type": "comment", "z": z, "name": text, "info": "", "x": 40 + len(text) * 7 // 2,
            "y": y, "wires": []}


def example_nodes():
    z = "ex_tab"
    return [
        {"id": z, "type": "tab", "label": "Example: inputs and relays", "disabled": False, "info": EX_INFO},
        ex_comment("ex_c1", "1. Follow: relay 1 is closed while I/O 1 is on ground (G)", 40),
        ex_sig("ex_in1", "I/O 1", "versiport.1.digital", 160, 90, ["ex_rel1"]),
        ex_sig("ex_rel1", "relay 1", "relay.1", 400, 90, []),

        ex_comment("ex_c2", "2. Pulse: click the button of the inject node, relay 2 closes for 1 s", 160),
        {"id": "ex_pulse", "type": "inject", "z": z, "name": "pulse relay 2", "props": [{"p": "payload"}],
         "repeat": "", "crontab": "", "once": False, "onceDelay": 0.1, "topic": "", "payload": "true",
         "payloadType": "bool", "x": 150, "y": 210, "wires": [["ex_trig"]]},
        {"id": "ex_trig", "type": "trigger", "z": z, "name": "true, 1 s, false", "op1": "true", "op2": "false",
         "op1type": "bool", "op2type": "bool", "duration": "1", "extend": False, "overrideDelay": False,
         "units": "s", "reset": "", "bytopic": "all", "topic": "topic", "outputs": 1, "x": 360, "y": 210,
         "wires": [["ex_rel2"]]},
        ex_sig("ex_rel2", "relay 2", "relay.2", 580, 210, []),

        ex_comment("ex_c3", "3. Toggle: each press on I/O 2 switches relay 3 on or off", 280),
        ex_sig("ex_in2", "I/O 2", "versiport.2.digital", 160, 330, ["ex_toggle"]),
        func("ex_toggle", z, "toggle on press", js("example-toggle.js"), 380, 330, [["ex_rel3"]]),
        ex_sig("ex_rel3", "relay 3", "relay.3", 600, 330, []),

        ex_comment("ex_c4", "Setup: I/O 1 and I/O 2 as digital inputs with the pull-up", 400),
        {"id": "ex_start", "type": "inject", "z": z, "name": "at start", "props": [{"p": "payload"}],
         "repeat": "", "crontab": "", "once": True, "onceDelay": "5", "topic": "", "payload": "",
         "payloadType": "date", "x": 130, "y": 450, "wires": [["ex_setup"]]},
        func("ex_setup", z, "input setup", js("example-io-setup.js"), 320, 450, [["ex_set"]]),
        ex_sig("ex_set", "set", "", 500, 450, []),

        ex_comment("ex_c5", "Each change of an input, in the debug side bar", 520),
        ex_sig("ex_all", "all inputs", "versiport.*.digital", 170, 570, ["ex_debug"]),
        {"id": "ex_debug", "type": "debug", "z": z, "name": "input changes", "active": True, "tosidebar": True,
         "console": False, "tostatus": False, "complete": "payload", "targetType": "msg", "statusVal": "",
         "statusType": "auto", "x": 400, "y": 570, "wires": []},
    ]


# ---- IR examples for the DMPS3 (template "dmps3-ir"). No dashboard, so it
# imports next to the Dashboard template. Placed by hand. ----
IR_INFO = """Examples for the IR OUT jack and the front IR window of the DMPS3.
The results are in the debug side bar (the bug icon).

1. **Send**: click the button of an inject node to send its code. The
   addresses are examples that no common device uses: put in the codes of
   your device. "hold" repeats the code like a held key until "stop".
   The help of the c3-ir-out node lists the code formats.
2. **Receive**: press a key of a remote at the IR window. The debug side
   bar shows its protocol, address and command, and the topic for part 3.
3. **Use a remote**: keys change the volume of AUDIO OUT and the video
   source. Open the function node "keys" and put your topics into KEYS.
4. **Learn**: click "learn a key", then press a key of any remote within
   20 seconds. The debug side bar shows the code as Pronto. "send the
   learned key" sends it. The code is gone after a restart of Node-RED:
   copy it into an inject node to keep it.

The stock IR controller firmware receives only RC5 remotes and cannot
learn. The c3-linux IR controller firmware receives the common protocols
and learns. `c3hwd irc` on the command line shows which one runs."""


def ir_nodes():
    z = "ir_tab"

    def inject(nid, name, payload, y, wires, hold=False):
        props = [{"p": "payload"}] + ([{"p": "hold", "v": "true", "vt": "bool"}] if hold else [])
        return {"id": nid, "type": "inject", "z": z, "name": name, "props": props, "repeat": "", "crontab": "",
                "once": False, "onceDelay": 0.1, "topic": "", "payload": payload, "payloadType": "str",
                "x": 170, "y": y, "wires": [wires]}

    def ir_out(nid, y):
        return {"id": nid, "type": "c3-ir-out", "z": z, "name": "IR OUT", "port": 1, "minRepeat": 1,
                "x": 640, "y": y, "wires": []}

    def ir_in(nid, y):
        return {"id": nid, "type": "c3-ir-in", "z": z, "name": "IR window", "x": 150, "y": y}

    def debug(nid, name, x, y):
        return {"id": nid, "type": "debug", "z": z, "name": name, "active": True, "tosidebar": True,
                "console": False, "tostatus": False, "complete": "payload", "targetType": "msg", "statusVal": "",
                "statusType": "auto", "x": x, "y": y, "wires": []}

    return [
        {"id": z, "type": "tab", "label": "Example: IR", "disabled": False, "info": IR_INFO},
        ex_comment("ir_c1", "1. Send: click the button of an inject node", 40, z),
        inject("ir_nec", "NEC", "nec:0x5A,0x33", 90, ["ir_out1"]),
        inject("ir_sam", "Samsung", "samsung:0x55,0x12", 130, ["ir_out1"]),
        inject("ir_sony", "Sony", "sony:27,21", 170, ["ir_out1"]),
        inject("ir_rc5", "RC5", "rc5:29,42", 210, ["ir_out1"]),
        inject("ir_hold", "RC5, hold", "rc5:29,32", 250, ["ir_out1"], hold=True),
        inject("ir_stop", "stop", "stop", 290, ["ir_out1"]),
        ir_out("ir_out1", 190),

        ex_comment("ir_c2", "2. Receive: press a key of a remote at the front IR window", 360, z),
        {**ir_in("ir_in1", 410), "wires": [["ir_text"]]},
        func("ir_text", z, "key text", js("ir-key-text.js"), 370, 410, [["ir_dbg1"]]),
        debug("ir_dbg1", "key", 640, 410),

        ex_comment("ir_c3", "3. Use a remote: keys change the volume and the source (your keys: function node \"keys\")", 480, z),
        {**ir_in("ir_in2", 530), "wires": [["ir_keys"]]},
        ex_sig("ir_vol", "volume now", "out.analog.master_volume", 160, 570, ["ir_keys"], z),
        func("ir_keys", z, "keys", js("ir-remote-keys.js"), 370, 550, [["ir_set"]]),
        ex_sig("ir_set", "set", "", 630, 550, [], z),

        ex_comment("ir_c4", "4. Learn: click \"learn a key\", then press a key of any remote (c3-linux IR firmware only)", 640, z),
        inject("ir_go", "learn a key", "learn", 690, ["ir_learn"]),
        {**ir_in("ir_in3", 730), "wires": [["ir_learn"]]},
        func("ir_learn", z, "learn", js("ir-learn.js"), 370, 710, [["ir_raw"], ["ir_dbg2"]], 2),
        {"id": "ir_raw", "type": "c3-command", "z": z, "name": "raw mode", "x": 640, "y": 690, "wires": [[]]},
        debug("ir_dbg2", "learned code", 650, 730),
        inject("ir_again", "send the learned key", "", 790, ["ir_sendl"]),
        func("ir_sendl", z, "learned code", js("ir-send-learned.js"), 390, 790, [["ir_out2"]]),
        ir_out("ir_out2", 790),
    ]


TEMPLATE = sys.argv[2] if len(sys.argv) > 2 else ""
if TEMPLATE == "cp3n":
    nodes = cp3n_nodes()
elif TEMPLATE == "dmps3-front-panel":
    nodes = panel_nodes
elif TEMPLATE == "dmps3-ir":
    nodes = ir_nodes()
elif TEMPLATE == "start":
    nodes = start_nodes()
elif TEMPLATE == "cp3n-example":
    nodes = example_nodes()
elif TEMPLATE != "dmps3":
    sys.exit(f"unknown template {TEMPLATE!r}: start, dmps3, dmps3-front-panel, dmps3-ir, cp3n or cp3n-example")


# ---- Layout: each connected chain of a tab is placed left to right by
# depth (columns sized from the node labels), chains are stacked from top
# to bottom in the order of this file, and each chain gets a group box named
# after its first dashboard widget. ----
def label_of(n):
    for k in ("name", "label", "signal", "title"):
        v = n.get(k)
        if isinstance(v, str) and v:
            return v
    return n["type"]


def node_width(n):
    return max(120, int(len(label_of(n)) * 7.5) + 60)


def layout(nodes):
    tabs = [n["id"] for n in nodes if n["type"] == "tab"]
    byid = {n["id"]: n for n in nodes}
    order = {n["id"]: i for i, n in enumerate(nodes)}
    groups = []
    for z in tabs:
        ns = [n for n in nodes if n.get("z") == z and "x" in n]
        ids = {n["id"] for n in ns}
        out = {n["id"]: [t for w in n.get("wires", []) for t in w if t in ids] for n in ns}
        inc = {i: [] for i in ids}
        for a, ts in out.items():
            for t in ts:
                inc[t].append(a)
        # connected components, in file order
        seen, comps = set(), []
        for n in ns:
            if n["id"] in seen:
                continue
            stack, comp = [n["id"]], []
            seen.add(n["id"])
            while stack:
                c = stack.pop()
                comp.append(c)
                for nb in out[c] + inc[c]:
                    if nb not in seen:
                        seen.add(nb)
                        stack.append(nb)
            comps.append(sorted(comp, key=order.get))
        # chains that feed the same dashboard group share one box
        clusters, ckey = [], {}
        for comp in comps:
            ui = next((byid[c] for c in comp if byid[c]["type"].startswith("ui-") and byid[c].get("group")), None)
            key = ui["group"] if ui else comp[0]
            if key not in ckey:
                ckey[key] = len(clusters)
                gname = byid[key]["name"] if key in byid and byid[key]["type"] == "ui-group" else label_of(byid[comp[0]])
                clusters.append((gname, []))
            clusters[ckey[key]][1].append(comp)
        y0 = 40
        for gname, cl_comps in clusters:
            top, width, members = y0, 0, []
            y = y0 + 30
            for comp in cl_comps:
                cs = set(comp)
                depth = {}

                def visit(c, d, path):
                    if c in path or depth.get(c, -1) >= d:
                        return
                    depth[c] = d
                    for t in out[c]:
                        if t in cs:
                            visit(t, d + 1, path | {c})

                sources = [c for c in comp if not [a for a in inc[c] if a in cs]] or comp[:1]
                for c in sources:
                    visit(c, 0, frozenset())
                for c in comp:
                    depth.setdefault(c, 0)
                cols = {}
                for c in comp:
                    cols.setdefault(depth[c], []).append(c)
                x = 40
                colx = {}
                for d in sorted(cols):
                    w = max(node_width(byid[c]) for c in cols[d])
                    colx[d] = x + w // 2
                    x += w + 60
                rows = max(len(v) for v in cols.values())
                for d, cl in cols.items():
                    for i, c in enumerate(cl):
                        byid[c]["x"] = colx[d]
                        byid[c]["y"] = y + i * 50
                y += rows * 50 + 10
                width = max(width, x)
                members += comp
            gid = "grp_" + members[0]
            groups.append({"id": gid, "type": "group", "z": z, "name": gname,
                           "style": {"label": True, "stroke": "#999999", "fill": "#f5f5f5", "fill-opacity": "0.4"},
                           "nodes": members, "x": 14, "y": top - 6, "w": width - 34, "h": y - top - 4})
            for c in members:
                byid[c]["g"] = gid
            y0 = y + 40
    return nodes + groups


if TEMPLATE not in ("start", "cp3n-example", "dmps3-ir"):
    nodes = layout(nodes)

json.dump(nodes, open(sys.argv[1], "w"), indent=1)
print(f"{len(nodes)} nodes")
