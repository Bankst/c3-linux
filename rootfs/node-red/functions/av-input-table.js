// The input table of the AV page: one row per input.
// Input: c3-signals, the list of all named signals with
// their values.

// The values by signal name.
const value = {};
for (const signal of msg.payload) {
    value[signal.name] = signal.value;
}

const INPUTS = [
    { label: "VGA 1", source: "vga_1" },
    { label: "VGA 2", source: "vga_2" },
    { label: "VGA 3", source: "vga_3" },
    { label: "VGA 4", source: "vga_4" },
    { label: "HDMI 1", source: "hdmi_1" },
    { label: "HDMI 2", source: "hdmi_2" },
    { label: "HDMI 3", source: "hdmi_3" },
    { label: "HDMI 4", source: "hdmi_4" },
    // The DMPS3-4K-150-C only: inputs 9 and 10
    { label: "DM 1", source: "dm_1" },
    { label: "DM 2", source: "dm_2" },
];

function yesNo(flag) {
    return flag ? "yes" : "no";
}

const rows = INPUTS.map((input, i) => {
    // The signals of input 1 are "input.1.<something>".
    const of = (name) => value[`input.${i + 1}.${name}`];

    let resolution = "";
    if (of("h_res")) {
        resolution = `${of("h_res")}x${of("v_res")}`;
        resolution += `@${of("refresh_rate")}`;
    }

    let hdcp = "";
    if (of("hdcp_support") !== undefined) {
        hdcp = of("hdcp_support") ? "on" : "off";
    }

    const video = value["switch.video_source"];
    const routed = video === input.source;

    return {
        input: input.label,
        sync: yesNo(of("sync_detected")),
        video: yesNo(of("video_detected")),
        resolution: resolution,
        routed: routed ? "video" : "",
        hdcp: hdcp,
    };
});

// Show only the inputs of this unit: the ones with a sync
// signal in its signal table.
function isOnThisUnit(row, i) {
    return `input.${i + 1}.sync_detected` in value;
}
return { payload: rows.filter(isOnThisUnit) };
