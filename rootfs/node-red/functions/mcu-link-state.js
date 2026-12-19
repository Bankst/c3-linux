// The state of the USB links to the MCUs.
// Input: c3-join-in with kind "link":
//   topic "in/link" or "out/link", payload "up" or "down"
// Output 1: the IN MCU. Output 2: the OUT MCU.

if (!msg.topic.endsWith("/link")) {
    return [null, null];
}

const state = { payload: msg.payload };

if (msg.topic.startsWith("in/")) {
    return [state, null];
}
return [null, state];
