// The choices of the video source and the audio source
// dropdowns of the AV page, from the signal table of the
// unit: a DMPS3-4K-150-C has DM 1 and DM 2 too.
// Input: c3-signals, the list of all named signals.
// Output 1: the options of the video source dropdown.
// Output 2: the options of the audio source dropdown.

const LABEL = {
    none: "None",
    vga: "VGA",
    hdmi: "HDMI",
    analog: "Analog in",
    dm: "DM",
};

// "hdmi_2" -> "HDMI 2"
function labelOf(value) {
    const [kind, number] = value.split("_");
    const name = LABEL[kind] || kind;
    return number ? `${name} ${number}` : name;
}

function optionsOf(signal) {
    if (!signal || !Array.isArray(signal.values)) {
        return null;
    }
    return signal.values.map((v) => ({
        label: labelOf(v),
        value: v,
    }));
}

// The message for one dropdown, or null when its options
// did not change. Remembers the options that it returns.
// The payload selects the present source again: a dropdown
// that got "dm_1" before it had the option ignored it.
function changedOptionsMessage(name) {
    const signal = msg.payload.find((s) => s.name === name);
    const options = optionsOf(signal);
    const text = JSON.stringify(options);
    if (!options || context.get(name) === text) {
        return null;
    }
    context.set(name, text);
    if (signal.value === null || signal.value === undefined) {
        return { options: options };
    }
    return { options: options, payload: signal.value };
}

const SOURCE_SIGNALS = [
    "switch.video_source",
    "switch.audio_source",
];
return SOURCE_SIGNALS.map(changedOptionsMessage);
