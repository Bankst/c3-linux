// The front panel knob sets both master volumes.
// Input: c3-signal "panel.knob" (whole clicks: +1, -1, or
// more on a fast turn), and the volumes and their limits
// (c3-signal "out.*_volume").
// Output: the new volumes, as one c3-signal request.

const DB_PER_CLICK = 3.0;

// "analog" is AUDIO OUT, "digital" is HDMI and DM OUT.
const OUTPUTS = ["analog", "digital"];

// A volume or a limit: keep it for the next click.
if (msg.topic !== "panel.knob") {
    const volumes = flow.get("volumes") || {};
    volumes[msg.topic] = msg.payload;
    flow.set("volumes", volumes);
    return null;
}

// The switch on the AV page can lock the front panel.
if (msg.initial || global.get("c3_panel_lock")) {
    return null;
}

const volumes = flow.get("volumes") || {};
const clicks = msg.payload;
const now = Date.now();

// The feedback of the MCU lags behind a fast turn. During a
// turn, count on from the last target, not the feedback.
const turning = now - (context.get("lastClick") || 0) < 800;
const target = turning ? context.get("target") || {} : {};

const request = {};
for (const output of OUTPUTS) {
    const name = `out.${output}.master_volume`;
    const min = volumes[`out.${output}.min_volume`] ?? -80;
    const max = volumes[`out.${output}.max_volume`] ?? 10;
    const from = target[name] ?? volumes[name] ?? 0;

    let volume = from + clicks * DB_PER_CLICK;
    volume = Math.min(Math.max(volume, min), max);
    volume = Math.round(volume * 10) / 10; // 0.1 dB steps

    target[name] = volume;
    request[name] = volume;
}

context.set("target", target);
context.set("lastClick", now);
return { payload: request };
