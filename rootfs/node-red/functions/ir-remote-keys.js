// Keys of a remote set the volume and the video source.
// Input: c3-ir-in, and c3-signal "out.analog.master_volume"
// (the volume now). Output: a c3-signal request.

// Your keys: press a key and copy its topic from part 2.
const KEYS = {
    "ir/29/16": { volume: +3 }, // dB
    "ir/29/17": { volume: -3 },
    "ir/29/1": { source: "hdmi_1" },
    "ir/29/2": { source: "hdmi_2" },
};
const VOLUME = "out.analog.master_volume";
const [MIN, MAX] = [-80, 10];

// The volume from the unit: keep it for the next key.
if (msg.topic === VOLUME) {
    context.set("volume", msg.payload);
    return null;
}

// Act on the press, not on the release. A held key comes
// again about every 0.5 s, so the volume keeps moving.
const action = KEYS[msg.topic];
if (!action || !msg.payload.press) {
    return null;
}

if (action.source) {
    const request = { "switch.video_source": action.source };
    return { payload: request };
}

const now = context.get("volume");
if (typeof now !== "number") {
    node.warn("The volume is not known yet");
    return null;
}
const wanted = now + action.volume;
const volume = Math.min(Math.max(wanted, MIN), MAX);
context.set("volume", volume);
return { payload: { [VOLUME]: volume } };
