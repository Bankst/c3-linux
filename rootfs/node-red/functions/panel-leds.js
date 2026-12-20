// The LEDs of the front panel buttons.
// Input: the sync of each input, the video source and the
// auto mode (c3-signal), and "pending" from the buttons.
// Output: the LEDs that change, as one c3-signal request.
//
//   Input LED  green        routed, with sync
//              amber        not routed, with sync
//              green_blink  routed, no sync
//              off          not routed, no sync
//   AUTO LED   green while the automatic selection is on

// Input n is INPUTS[n - 1]. DM 1 and DM 2 (inputs 9 and 10)
// are on the DMPS3-4K-150-C only: their LEDs get a value
// only when the unit reports a sync signal for the input.
const INPUTS = [
    "vga_1", "vga_2", "vga_3", "vga_4",
    "hdmi_1", "hdmi_2", "hdmi_3", "hdmi_4",
    "dm_1", "dm_2",
];
const DM_INPUTS = ["dm_1", "dm_2"];

// The state of the unit, kept from message to message.
const state = flow.get("state") || {
    sync: {},
    video: "none",
    auto: false,
};
const topic = msg.topic || "";

if (topic === "switch.video_source") {
    state.video = msg.payload;
} else if (topic === "switch.auto_mode") {
    state.auto = msg.payload === true;
    flow.set("auto", state.auto); // the buttons need it
} else if (topic.endsWith(".sync_detected")) {
    // "input.5.sync_detected" is input 5, that is "hdmi_1".
    const number = Number(topic.split(".")[1]);
    state.sync[INPUTS[number - 1]] = msg.payload === true;
}
flow.set("state", state);

// After a button press, show the new input at once, until
// the feedback of the route comes (at most 1.5 s).
let routed = state.video;
const pending = flow.get("pending");
if (pending) {
    const arrived = pending.input === state.video;
    const tooOld = Date.now() - pending.time > 1500;
    if (arrived || tooOld) {
        flow.set("pending", null);
    } else {
        routed = pending.input;
    }
}

function ledOf(input) {
    const sync = state.sync[input] === true;
    const isRouted = input === routed;
    if (sync && isRouted) {
        return "green";
    }
    if (sync) {
        return "amber";
    }
    if (isRouted) {
        return "green_blink";
    }
    return "off";
}

const leds = {};
for (const input of INPUTS) {
    if (DM_INPUTS.includes(input) && !(input in state.sync)) {
        continue; // a DMPS3-4K-100-C has no DM inputs
    }
    leds[input] = ledOf(input);
}
leds.auto = state.auto ? "green" : "off";

// The LEDs as the front panel shows them now. At start and
// after a reconnect, send all of them again (once in 2 s).
let shown = context.get("shown") || {};
const now = Date.now();
if (msg.initial && now - (context.get("resetAt") || 0) > 2000) {
    shown = {};
    context.set("resetAt", now);
}

// Send only the LEDs that change.
const request = {};
for (const [led, value] of Object.entries(leds)) {
    if (shown[led] !== value) {
        request["panel.led." + led] = value;
        shown[led] = value;
    }
}
context.set("shown", shown);

if (Object.keys(request).length === 0) {
    return null;
}
return { payload: request };
