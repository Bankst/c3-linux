// The uptime of an MCU, from the reply of its console
// command UPTIME. The reply ends, for example, with
//   "or 0 days 00:47:33.286"

const found = /(\d+ days \d+:\d+:\d+)/.exec(msg.payload);

if (!found) {
    return { payload: "no answer" };
}
return { payload: "up " + found[1] };
