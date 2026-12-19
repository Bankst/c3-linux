// Each press on the input switches the relay on or off.
// Input: c3-signal "versiport.2.digital"
//   payload true  = the input is on ground (pressed)
//   payload false = the input is open (released)
// Output: the new relay state, for c3-signal "relay.3".

// The value at start is no press.
if (msg.initial) {
    return null;
}

// Act only on the press, not on the release.
if (msg.payload !== true) {
    return null;
}

const relayIsOn = context.get("relayIsOn") === true;
context.set("relayIsOn", !relayIsOn);

return { payload: !relayIsOn };
