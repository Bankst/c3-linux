// One line of text for each key press of a remote.
// Input: c3-ir-in. Output: the text, for the debug node.

// Learned codes are for part 4 of this example.
if (msg.topic === "ir/learn" || !msg.payload.press) {
    return null;
}

const key = msg.payload;
const protocol = key.protocol || "rc5";
const code = `address ${key.address}, command ${key.command}`;

return { payload: `${protocol}: ${code} (topic ${msg.topic})` };
