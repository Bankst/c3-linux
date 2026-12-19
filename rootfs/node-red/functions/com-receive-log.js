// The received text of a COM port, for a text widget.
// Keeps the last 2000 characters.

const MAX = 2000;

let log = context.get("log") || "";
log += String(msg.payload);
log = log.slice(-MAX);

context.set("log", log);
return { payload: log };
