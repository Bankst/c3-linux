// The MCU console of the dashboard.
// Input: the dropdown selects the MCU (topic "mcu",
// payload "in" or "out"), or the text field gives a
// command line (any other topic).
// Output: the command line for c3-rcon.

if (msg.topic === "mcu") {
    context.set("mcu", msg.payload);
    return null;
}

if (!msg.payload) {
    return null; // an empty line
}

const mcu = context.get("mcu") || "in";
return { mcu: mcu, payload: msg.payload };
