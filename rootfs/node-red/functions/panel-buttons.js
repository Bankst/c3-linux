// A front panel button was pressed or released.
//   msg.topic:   the button, for example "panel.button.hdmi_1"
//   msg.payload: true = pressed, false = released
// Output 1: the new route, as one c3-signal request.
// Output 2: a note to the LED function.

// Act only when a button is pressed.
if (msg.initial || msg.payload !== true) {
    return null;
}

// The switch on the AV page can lock the front panel.
if (global.get("c3_panel_lock")) {
    return null;
}

const button = msg.topic.replace("panel.button.", "");
const autoIsOn = flow.get("auto") === true;

// AUTO turns the automatic source selection on or off.
if (button === "auto") {
    const request = { "switch.auto_mode": !autoIsOn };
    return [{ payload: request }, null];
}

// An input button routes the video and the audio of that
// input. The audio of VGA 1 to 4 comes from analog in 1 to 4.
// DM 1 and DM 2: the DMPS3-4K-150-C only.
const AUDIO_OF = {
    vga_1: "analog_1",
    vga_2: "analog_2",
    vga_3: "analog_3",
    vga_4: "analog_4",
    hdmi_1: "hdmi_1",
    hdmi_2: "hdmi_2",
    hdmi_3: "hdmi_3",
    hdmi_4: "hdmi_4",
    dm_1: "dm_1",
    dm_2: "dm_2",
};
if (!(button in AUDIO_OF)) {
    return null;
}

const request = {
    "switch.video_source": button,
    "switch.audio_source": AUDIO_OF[button],
};

// A route by hand turns the automatic selection off.
if (autoIsOn) {
    request["switch.auto_mode"] = false;
}

// The LED of the new input lights at once, before the
// feedback of the route comes back.
flow.set("pending", { input: button, time: Date.now() });

return [{ payload: request }, { topic: "pending" }];
