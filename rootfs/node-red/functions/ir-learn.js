// Learns one key of any remote as a Pronto code.
// Input: the inject node "learn a key" (payload "learn"), and
// c3-ir-in (topic "ir/learn": one received frame).
// Output 1: c3hwd requests that turn the raw mode on and off.
// Output 2: the learned code, or a text when no key came.

const WAIT_SECONDS = 20;
// A shorter frame is noise or only a repeat mark.
const MIN_TIMES = 10;

const rawMode = (on) => {
    return { payload: { cmd: "irc", op: "raw", value: on } };
};
const stop = () => {
    clearTimeout(context.get("timer"));
    context.set("learning", false);
};

if (msg.payload === "learn") {
    stop();
    context.set("learning", true);
    const timer = setTimeout(() => {
        context.set("learning", false);
        node.status({ text: "no key" });
        node.send([rawMode(false), { payload: "No key came" }]);
    }, WAIT_SECONDS * 1000);
    context.set("timer", timer);
    node.status({ fill: "blue", text: "press a key now" });
    return [rawMode(true), null];
}

if (msg.topic !== "ir/learn" || !context.get("learning")) {
    return null;
}
if (msg.payload.times_us.length < MIN_TIMES) {
    return null;
}

stop();
flow.set("learnedCode", msg.payload.pronto);
node.status({ fill: "green", text: "learned" });
return [rawMode(false), { payload: msg.payload.pronto }];
