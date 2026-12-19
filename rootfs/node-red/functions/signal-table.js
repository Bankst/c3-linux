// The table of all named signals on the Signals page.
// Input: c3-signals, the list from {"cmd": "names"} with
// the current values.
// Output: five columns per signal (they fit a phone).

function valueText(signal) {
    if (signal.value === null || signal.value === undefined) {
        return "";
    }
    const unit = signal.unit ? " " + signal.unit : "";
    return String(signal.value) + unit;
}

function typeText(signal) {
    if (signal.values) {
        return "enum: " + signal.values.join(", ");
    }
    return signal.type;
}

function accessText(signal) {
    if (!signal.settable) {
        return "read";
    }
    return signal.readable ? "read, set" : "set";
}

const rows = msg.payload.map((signal) => ({
    name: signal.name,
    value: valueText(signal),
    type: typeText(signal),
    access: accessText(signal),
    confidence: signal.confidence,
}));

return { payload: rows };
