// SPDX-License-Identifier: GPL-2.0-or-later
//
// Node-RED nodes for the hardware of a Crestron 3-Series unit that runs
// Linux. No broker: the join nodes talk to the c3hwd daemon on its Unix
// socket (JSON lines), the temperature and fan nodes use the Linux hwmon
// drivers directly.
//   c3-join-in      joins that the MCUs report (digital, analog, serial)
//   c3-join-out     send a join to an MCU
//   c3-rcon         a console line to an MCU, the reply as the payload
//   c3-temperature  every hwmon temperature sensor (LM63, LM77)
//   c3-fan          the fan speed and the temperatures of the c3hwd fan control (read only)
//   c3-join-log     the last reported joins with their names, for a table (filter, pause)
//   c3-command      any c3hwd request, the reply as the payload (raw)
//   c3-signal       named signals (a name or a pattern): values out, new values in

"use strict";

const fs = require("fs");
const net = require("net");
const path = require("path");

const HWMON = "/sys/class/hwmon";

// ---- c3hwd client ----

/** One request on a new connection; resolves with the reply object. */
function request(sock, obj, timeoutMs = 6000) {
    return new Promise((resolve, reject) => {
        const c = net.createConnection(sock);
        let buf = "";
        const t = setTimeout(() => { c.destroy(); reject(new Error("c3hwd: timeout")); }, timeoutMs);
        c.on("connect", () => c.write(JSON.stringify(obj) + "\n"));
        c.on("data", (d) => {
            buf += d;
            const i = buf.indexOf("\n");
            if (i >= 0) {
                clearTimeout(t);
                c.end();
                try {
                    const r = JSON.parse(buf.slice(0, i));
                    if (r.ok) resolve(r); else reject(new Error(r.error || "c3hwd error"));
                } catch (e) { reject(e); }
            }
        });
        c.on("error", (e) => { clearTimeout(t); reject(e); });
    });
}

/** The events of a full state, as if each join had just changed. */
function stateEvents(state) {
    const evs = [];
    for (const [key, s] of Object.entries(state.ids || {})) {
        const [mcu, pipe, idhex] = key.split("/");
        const base = { mcu, pipe: Number(pipe), id: parseInt(idhex, 16), initial: true };
        for (const [j, v] of Object.entries(s.digital || {})) evs.push({ ...base, ev: "digital", join: Number(j), value: v });
        for (const [j, v] of Object.entries(s.analog || {})) evs.push({ ...base, ev: "analog", join: Number(j), value: v });
        for (const [k, v] of Object.entries(s.serial || {})) evs.push({ ...base, ev: "serial", key: k, data: v });
    }
    return evs;
}

function parseId(v) {
    if (v === undefined || v === null || v === "") return null;
    const s = String(v).trim();
    const n = /^0x/i.test(s) ? parseInt(s, 16) : Number(s);
    return isNaN(n) ? null : n;
}

// ---- event listeners ----

/**
 * The listeners of the c3hwd client. A listener can give "keys":
 * then it gets only the events that match one of them. The keys of one
 * listener must not overlap (an event that matches two keys arrives twice).
 *   "name:<signal>"                      the events of one named signal
 *   "named"                              every event of a named signal
 *   "join:<mcu>/<pipe>/<id>/<ev>/<join>" one join (id "*": any id)
 *   "ev:<ev>"                            one event type ("link", "fan", ...)
 * A listener without keys gets every event. A route change gives about 100
 * events, so looking up the listeners costs much less than asking each one.
 */
class Listeners {
    constructor() {
        this.all = new Set();
        this.generic = new Set();
        this.byKey = new Map();
        this.onChange = null;
    }
    add(l) {
        this.all.add(l);
        if (!Array.isArray(l.keys)) this.generic.add(l);
        else {
            for (const k of l.keys) {
                if (!this.byKey.has(k)) this.byKey.set(k, new Set());
                this.byKey.get(k).add(l);
            }
        }
        if (this.onChange) this.onChange();
    }
    delete(l) {
        this.all.delete(l);
        this.generic.delete(l);
        for (const [k, set] of this.byKey) { set.delete(l); if (!set.size) this.byKey.delete(k); }
        if (this.onChange) this.onChange();
    }
    [Symbol.iterator]() { return this.all[Symbol.iterator](); }
    emit(ev) {
        const call = (set) => { if (set) for (const l of set) { try { l.onEvent(ev); } catch (e) { /* node error */ } } };
        call(this.generic);
        if (ev.name) { call(this.byKey.get("named")); call(this.byKey.get("name:" + ev.name)); }
        if (ev.join !== undefined) {
            call(this.byKey.get(`join:${ev.mcu}/${ev.pipe}/${ev.id}/${ev.ev}/${ev.join}`));
            call(this.byKey.get(`join:${ev.mcu}/${ev.pipe}/*/${ev.ev}/${ev.join}`));
        }
        call(this.byKey.get("ev:" + ev.ev));
    }
}

/** A status function that updates the node status at most every "ms". */
function throttledStatus(node, ms = 250) {
    let last = 0, timer = null, pending = null;
    const fn = (s) => {
        const now = Date.now();
        if (!timer && now - last >= ms) { last = now; node.status(s); return; }
        pending = s;
        if (!timer) timer = setTimeout(() => { timer = null; last = Date.now(); node.status(pending); }, ms - (now - last));
    };
    fn.stop = () => { if (timer) clearTimeout(timer); timer = null; };
    return fn;
}

// ---- hwmon ----

function hwmonDirs(name) {
    const out = [];
    for (const d of fs.readdirSync(HWMON)) {
        const p = path.join(HWMON, d);
        try {
            if (!name || fs.readFileSync(path.join(p, "name"), "utf8").trim() === name) out.push(p);
        } catch (e) { /* next */ }
    }
    return out;
}

/**
 * Every temperature: {board, remote} from the LM63 (local and remote
 * diode), "lm77_48"-style keys for the other chips (name and I2C address),
 * and max.
 */
/** The temperature inputs: [{key, file}], found once (sysfs scans cost CPU). */
let sensors = null;

function findSensors() {
    const out = [];
    for (const dir of hwmonDirs()) {
        let name;
        try { name = fs.readFileSync(path.join(dir, "name"), "utf8").trim(); } catch (e) { continue; }
        // The PMIC (da9052) temperature channels are battery and an
        // uncalibrated junction reading. Leave them out.
        if (name === "da9052") continue;
        if (name === "lm63") {
            out.push({ key: "board", file: path.join(dir, "temp1_input") });
            out.push({ key: "remote", file: path.join(dir, "temp2_input") });
            continue;
        }
        let addr = "";
        try { addr = path.basename(fs.realpathSync(path.join(dir, "device"))).split("-")[1] || ""; } catch (e) { /* none */ }
        for (const f of fs.readdirSync(dir).filter((f) => /^temp\d+_input$/.test(f)).sort()) {
            const n = f.match(/\d+/)[0];
            out.push({ key: `${name}${addr ? "_" + addr.replace(/^00/, "") : ""}${n === "1" ? "" : "_" + n}`, file: path.join(dir, f) });
        }
    }
    return out;
}

/**
 * Every temperature: {board, remote} from the LM63 (local and remote
 * diode), "lm77_48"-style keys for the other chips (name and I2C address),
 * and max.
 */
function temps() {
    if (!sensors) sensors = findSensors();
    const t = {};
    for (const s of sensors) {
        try {
            t[s.key] = Number(fs.readFileSync(s.file, "utf8").trim()) / 1000;
        } catch (e) {
            sensors = null; // a sensor went away: find them again next time
        }
    }
    const v = Object.values(t);
    if (v.length) t.max = Math.max(...v);
    return t;
}

module.exports = function (RED) {
    // ---- The client of the c3hwd socket: one subscription, shared by the
    // nodes. Gives the function that closes it. ----
    function attachClient(node, sock, warn) {
        node.sock = sock;
        node.listeners = new Listeners();
        node.connected = false;
        let conn = null;
        let timer = null;
        let closing = false;

        node.emitAll = (ev) => node.listeners.emit(ev);
        node.setStatus = (up) => { node.connected = up; for (const l of node.listeners) l.onLink && l.onLink(up); };
        // Requests share one connection: c3hwd answers in order, so a FIFO
        // of pending promises matches the replies. A console line (rcon)
        // can take seconds and would hold up the others, so it uses a
        // connection of its own.
        let rq = null;
        let rbuf = "";
        const pending = [];
        function failAll(err) {
            for (const p of pending.splice(0)) { clearTimeout(p.timer); p.reject(err); }
            if (rq) { rq.destroy(); rq = null; }
            rbuf = "";
        }
        function reqConn() {
            if (rq) return rq;
            rq = net.createConnection(node.sock);
            rq.on("data", (d) => {
                rbuf += d;
                let i;
                while ((i = rbuf.indexOf("\n")) >= 0) {
                    const line = rbuf.slice(0, i);
                    rbuf = rbuf.slice(i + 1);
                    const p = pending.shift();
                    if (!p) continue;
                    clearTimeout(p.timer);
                    try {
                        const r = JSON.parse(line);
                        if (r.ok) p.resolve(r); else p.reject(new Error(r.error || "c3hwd error"));
                    } catch (e) { p.reject(e); }
                }
            });
            rq.on("error", (e) => failAll(e));
            rq.on("close", () => failAll(new Error("c3hwd: connection closed")));
            return rq;
        }
        node.request = (obj) => {
            if (obj.cmd === "rcon") return request(node.sock, obj);
            return new Promise((resolve, reject) => {
                const c = reqConn();
                const p = { resolve, reject };
                // "joins" with "update" waits 2 s for the MCUs.
                p.timer = setTimeout(() => failAll(new Error("c3hwd: timeout")), obj.cmd === "joins" ? 8000 : 3000);
                pending.push(p);
                c.write(JSON.stringify(obj) + "\n");
            });
        };

        function connect() {
            timer = null;
            let buf = "";
            conn = net.createConnection(node.sock);
            conn.on("connect", () => {
                conn.write(JSON.stringify({ cmd: "subscribe" }) + "\n");
            });
            conn.on("data", (d) => {
                buf += d;
                let i;
                while ((i = buf.indexOf("\n")) >= 0) {
                    const line = buf.slice(0, i);
                    buf = buf.slice(i + 1);
                    let ev;
                    try { ev = JSON.parse(line); } catch (e) { continue; }
                    if (ev.subscribed) {
                        node.setStatus(true);
                        node.request({ cmd: "state" }).then((r) => {
                            for (const e of stateEvents(r.state)) node.emitAll(e);
                        }).catch((e) => warn(e.message));
                        continue;
                    }
                    if (ev.ev) node.emitAll(ev);
                }
            });
            const retry = () => {
                if (node.connected) node.setStatus(false);
                conn = null;
                if (!closing && !timer) timer = setTimeout(connect, 2000);
            };
            conn.on("error", retry);
            conn.on("close", retry);
        }
        connect();

        return () => {
            closing = true;
            if (timer) clearTimeout(timer);
            if (conn) conn.destroy();
            failAll(new Error("c3hwd: node closed"));
        };
    }

    // One client of c3hwd for all nodes. It lives as long as Node-RED. The
    // environment variable C3HWD_SOCKET sets another socket (for tests).
    let shared = null;
    function hwdClient() {
        if (!shared) {
            shared = {};
            attachClient(shared, process.env.C3HWD_SOCKET || "/run/c3hwd.sock", (m) => RED.log.warn("c3hwd: " + m));
        }
        return shared;
    }

    function linkStatus(node, up) {
        node.status(up ? { fill: "green", shape: "dot", text: "connected" } : { fill: "red", shape: "ring", text: "no c3hwd" });
    }

    // ---- c3-join-in ----
    function C3JoinInNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const hwd = hwdClient();
        const f = {
            mcu: config.mcu || "",
            pipe: parseId(config.pipe),
            id: parseId(config.cid),
            kind: config.kind || "",
            join: parseId(config.join),
        };
        const initial = config.initial !== false;
        const status = throttledStatus(node);
        let keys;
        if (["fan", "msg", "link", "knob"].includes(f.kind)) keys = ["ev:" + f.kind];
        else if (f.mcu && f.pipe !== null && (f.kind === "digital" || f.kind === "analog") && f.join !== null) {
            keys = [`join:${f.mcu}/${f.pipe}/${f.id === null ? "*" : f.id}/${f.kind}/${f.join}`];
        }
        const me = {
            keys,
            onLink: (up) => linkStatus(node, up),
            onEvent: (ev) => {
                if (ev.ev === "fan" || ev.ev === "msg" || ev.ev === "knob") {
                    if (f.kind === ev.ev) node.send({ topic: ev.ev, payload: ev });
                    return;
                }
                if (ev.ev === "link") {
                    if ((!f.mcu || f.mcu === ev.mcu) && (!f.kind || f.kind === "link")) node.send({ topic: `${ev.mcu}/link`, payload: ev.state, event: ev });
                    return;
                }
                // The joins that c3hwd sends: only with the kind "sent".
                if ((ev.ev === "sent") !== (f.kind === "sent")) return;
                if (f.mcu && ev.mcu !== f.mcu) return;
                if (f.pipe !== null && ev.pipe !== f.pipe) return;
                if (f.id !== null && ev.id !== f.id) return;
                if (f.kind && f.kind !== "sent" && ev.ev !== f.kind) return;
                if (f.join !== null && ev.join !== f.join) return;
                if (ev.initial && !initial) return;
                const idhex = ev.id.toString(16).padStart(2, "0");
                const what = ev.ev === "serial" ? ev.key : ev.join;
                const payload = ev.ev === "serial" ? (ev.text !== undefined ? ev.text : ev.data) : ev.value;
                status({ fill: "green", shape: "dot", text: `${ev.mcu}/${ev.pipe}/${idhex} ${ev.ev} ${what} = ${String(payload).slice(0, 24)}` });
                node.send({ topic: `${ev.mcu}/${ev.pipe}/${idhex}/${ev.ev}/${what}`, payload, event: ev });
            },
        };
        hwd.listeners.add(me);
        linkStatus(node, hwd.connected);
        node.on("close", () => { status.stop(); hwd.listeners.delete(me); });
    }
    RED.nodes.registerType("c3-join-in", C3JoinInNode);

    // ---- c3-join-log: the last N events as table rows, sent at most once
    // per interval (a route change gives about 100 events, and a function node
    // per event costs too much CPU on a Cortex-A8). Input: topic "filter"
    // (text, case-insensitive, on the whole row), "pause" (true/false),
    // "clear". The filter works at send time, so it also applies to the
    // events before it. ----
    function C3JoinLogNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const hwd = hwdClient();
        const max = Math.max(1, Number(config.rows) || 100);
        const every = Math.max(100, Number(config.interval) || 1000);
        // The events (newest last) and their times. The rows are made at send
        // time. With a filter, older events can still match: keep more.
        let evs = [];
        let timer = null;
        let filter = "";
        let paused = false;
        const p2 = (n) => String(n).padStart(2, "0");
        // Compact rows (six columns fit a phone): time, dir (rx = the MCU
        // reported it, tx = c3hwd sent it), source, join, value, and the
        // signal name with its value when the join has a name.
        const row = ([t, e]) => {
            const d = new Date(t);
            const time = `${p2(d.getHours())}:${p2(d.getMinutes())}:${p2(d.getSeconds())}`;
            if (e.id === undefined) {
                // The events of the panel and the inputs that are not joins.
                const v = e.ev === "knob" ? `steps ${e.steps}` : e.ev === "hid" ? (e.line !== undefined ? e.line : e.state || `key ${e.code} ${["release", "press", "repeat"][e.value] || e.value}`)
                    : e.ev === "ir_in" ? (e.press === false ? "release" : e.code) : (e.name || "press");
                return { time, dir: "rx", source: e.ev === "hid" ? e.device || "usb" : "panel", join: e.ev, value: String(v).slice(0, 60), name: "" };
            }
            const sent = e.ev === "sent";
            const kind = sent ? e.kind : e.ev;
            const join = kind === "serial" && e.key ? `serial ${parseInt(e.key, 16)}` : e.join !== undefined ? `${kind} ${e.join}` : `${kind} type ${e.type}`;
            const name = sent ? e.signal : e.name;
            return {
                time, dir: sent ? "tx" : "rx", source: `${e.mcu}/${e.pipe}/0x${e.id.toString(16).padStart(2, "0")}`, join,
                value: String(kind === "serial" ? (e.text || e.data || e.value) : (e.value !== undefined ? e.value : e.data)).slice(0, 60),
                name: name ? (e.nvalue === undefined ? name : `${name} = ${String(e.nvalue).slice(0, 40)}`) : "",
            };
        };
        // Events with no ID that the log shows. The raw packet of the knob
        // is left out: the "knob" event shows the same.
        const SHOW = new Set(["knob", "button", "ir_in", "hid"]);
        const wanted = (e) => {
            if (e.initial) return false;
            if (e.id === undefined) return SHOW.has(e.ev);
            return !(e.ev === "packet" && e.id === 0x14 && e.type === 0x29);
        };
        const keep = 5 * max;
        const sendNow = () => {
            if (evs.length > keep) evs = evs.slice(-keep);
            let rows = evs.map(row);
            if (filter) rows = rows.filter((r) => Object.values(r).join(" ").toLowerCase().includes(filter));
            node.send({ payload: rows.slice(-max).reverse() });
            node.status(paused ? { fill: "yellow", shape: "ring", text: "paused" } : filter ? { fill: "blue", shape: "dot", text: `filter: ${filter}` } : {});
        };
        const later = () => {
            if (!timer && !paused) timer = setTimeout(() => { timer = null; sendNow(); }, every);
        };
        const me = {
            onLink: (up) => linkStatus(node, up),
            onEvent: (e) => {
                if (!wanted(e)) return;
                evs.push([Date.now(), e]);
                if (evs.length > 2 * keep) evs = evs.slice(-keep);
                later();
            },
        };
        hwd.listeners.add(me);
        linkStatus(node, hwd.connected);
        node.on("input", (msg, send, done) => {
            if (msg.topic === "filter") filter = String(msg.payload || "").trim().toLowerCase();
            else if (msg.topic === "pause") paused = msg.payload === true || msg.payload === "true";
            else if (msg.topic === "clear") evs = [];
            sendNow();
            done();
        });
        node.on("close", () => { hwd.listeners.delete(me); if (timer) clearTimeout(timer); });
    }
    RED.nodes.registerType("c3-join-log", C3JoinLogNode);

    // ---- c3-command: any c3hwd request (raw) ----
    // Input: payload = a request object, for example {cmd: "joins"}.
    // Output: payload = the reply of c3hwd.
    function C3CommandNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const hwd = hwdClient();
        node.on("input", (msg, send, done) => {
            const req = msg.payload;
            if (!req || typeof req !== "object" || typeof req.cmd !== "string") {
                done(new Error('payload must be a c3hwd request, for example {"cmd":"joins"}'));
                return;
            }
            if (req.cmd === "subscribe") { done(new Error("use c3-join-in for the events")); return; }
            hwd.request(req).then((r) => { msg.payload = r; send(msg); done(); }).catch((e) => done(e));
        });
    }
    RED.nodes.registerType("c3-command", C3CommandNode);

    // ---- c3-signal: named signals ----
    // The signal: a name, or a pattern with "*" (for example
    // "panel.button.*"), from the config. Output: topic = the name,
    // payload = the value in the units of the signal table (dB, enum
    // names), at start and after a reconnect (msg.initial = true), then on
    // each change. Input: payload = the new value of the configured name or
    // of msg.topic. With no name, a payload object {name: value, ...} sets
    // several signals in one request (analog values of one device go in
    // one packet).
    const globRe = (p) => new RegExp("^" + p.split("*").map((x) => x.replace(/[.+?^${}()|[\]\\]/g, "\\$&")).join(".*") + "$");
    function C3SignalNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const hwd = hwdClient();
        const spec = (config.signal || "").trim();
        const pattern = spec.includes("*") ? globRe(spec) : null;
        // The current name: an old name (alias) of the table becomes the
        // current name after the first reply of c3hwd.
        let name = pattern ? "" : spec;
        const show = (n, v) => node.status({ fill: "green", shape: "dot", text: `${n} = ${String(v).slice(0, 24)}` });
        const out = (n, v, initial) => { show(n, v); node.send(initial ? { topic: n, payload: v, initial: true } : { topic: n, payload: v }); };
        // The values at start and after a reconnect.
        const current = () => {
            if (name) {
                hwd.request({ cmd: "get", name }).then((r) => {
                    if (r.name && r.name !== name) {
                        node.warn(`${name} is an old name of ${r.name}: use the new name`);
                        hwd.listeners.delete(me);
                        name = r.name;
                        me.keys = ["name:" + name];
                        hwd.listeners.add(me);
                    }
                    if (r.value !== null && r.value !== undefined) out(name, r.value, true);
                }).catch((e) => node.status({ fill: "red", shape: "ring", text: e.message }));
            } else if (pattern) {
                hwd.request({ cmd: "names", all: true }).then((r) => {
                    let n = 0;
                    for (const x of r.names) {
                        if (pattern.test(x.name) && x.value !== null && x.value !== undefined) { out(x.name, x.value, true); n++; }
                    }
                    node.status({ fill: "green", shape: "dot", text: `${spec}: ${n} values` });
                }).catch((e) => node.status({ fill: "red", shape: "ring", text: e.message }));
            }
        };
        const me = {
            keys: name ? ["name:" + name] : pattern ? ["named"] : [],
            onLink: (up) => { if (up) current(); },
            onEvent: (ev) => {
                if (!ev.name || ev.initial) return;
                if (name ? ev.name !== name : !(pattern && pattern.test(ev.name))) return;
                out(ev.name, ev.nvalue, false);
            },
        };
        hwd.listeners.add(me);
        if (hwd.connected) current();
        node.on("input", (msg, send, done) => {
            const n = name || (typeof msg.topic === "string" && msg.topic && !msg.topic.includes("*") ? msg.topic : "");
            let req;
            if (n) req = { cmd: "set", name: n, value: msg.payload };
            else if (msg.payload && typeof msg.payload === "object" && !Array.isArray(msg.payload)) req = { cmd: "set", values: msg.payload };
            else { done(new Error("no signal name: configure one, give msg.topic, or send {name: value, ...}")); return; }
            hwd.request(req).then(() => done()).catch((e) => {
                node.status({ fill: "red", shape: "ring", text: e.message });
                done(e);
            });
        });
        node.on("close", () => hwd.listeners.delete(me));
    }
    RED.nodes.registerType("c3-signal", C3SignalNode);

    // The editor of c3-signal asks for the names (with their type, unit,
    // range and values) for its picker.
    RED.httpAdmin.get("/c3/names", RED.auth.needsPermission("c3-signal.read"), (req, res) => {
        hwdClient().request({ cmd: "names", all: req.query.all === "1" })
            .then((r) => res.json(r.names.map(({ value, ...m }) => m)))
            .catch((e) => res.status(503).json({ error: e.message }));
    });

    // ---- c3-signals: every named signal with its value, for tables ----
    // Reads the list once (and again after a reconnect or an input
    // message), then keeps the values current from the named events of
    // c3hwd. Sends at most once per interval, only after a change.
    function C3SignalsNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const hwd = hwdClient();
        const every = Math.max(250, Number(config.interval) || 1000);
        let list = [];
        let index = new Map();
        let timer = null;
        const flush = () => {
            if (timer) return;
            timer = setTimeout(() => { timer = null; node.send({ topic: "signals", payload: list.map((x) => ({ ...x })) }); }, every);
        };
        const load = () => hwd.request({ cmd: "names" }).then((r) => {
            list = r.names;
            index = new Map(list.map((x, i) => [x.name, i]));
            node.status({ fill: "green", shape: "dot", text: `${list.length} signals` });
            flush();
        }).catch((e) => node.status({ fill: "red", shape: "ring", text: e.message }));
        const me = {
            keys: ["named"],
            onLink: (up) => { if (up) load(); },
            onEvent: (ev) => {
                if (!ev.name || !index.has(ev.name)) return;
                const x = list[index.get(ev.name)];
                if (x.value !== ev.nvalue) { x.value = ev.nvalue; flush(); }
            },
        };
        hwd.listeners.add(me);
        if (hwd.connected) load();
        node.on("input", (msg, send, done) => { load(); done(); });
        node.on("close", () => { hwd.listeners.delete(me); if (timer) clearTimeout(timer); });
    }
    RED.nodes.registerType("c3-signals", C3SignalsNode);

    // ---- c3-com: the COM port ----
    // On deploy (and on msg.config) sets the port. payload (string or
    // Buffer) is sent. Received data goes out as a string (msg.hex too).
    function C3ComNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const hwd = hwdClient();
        const port = Number(config.port) || 1;
        const spec = () => ({
            cmd: "com_config", port, baud: Number(config.baud) || 9600, parity: config.parity || "none",
            data_bits: Number(config.dataBits) || 8, stop_bits: Number(config.stopBits) || 1,
            handshake: config.handshake || "none", pace: Number(config.pace) || 0,
        });
        const apply = (extra) => hwd.request({ ...spec(), ...(extra || {}) })
            .then(() => node.status({ fill: "green", shape: "dot", text: `COM ${port} ${spec().baud} ${spec().parity} ${spec().data_bits}/${spec().stop_bits}` }))
            .catch((e) => node.status({ fill: "red", shape: "ring", text: e.message }));
        const me = {
            keys: ["ev:com_rx", "ev:com_cts", "ev:com_error"],
            onLink: (up) => { if (up) apply(); },
            onEvent: (ev) => {
                if ((ev.port || 1) !== port) return;
                if (ev.ev === "com_rx") node.send({ topic: "com", payload: ev.text, hex: ev.hex, port });
                else if (ev.ev === "com_cts") node.send({ topic: "cts", payload: ev.on, port });
                else if (ev.ev === "com_error") { node.status({ fill: "red", shape: "ring", text: ev.error }); setTimeout(() => apply(), 2000); }
            },
        };
        hwd.listeners.add(me);
        if (hwd.connected) apply();
        node.on("input", (msg, send, done) => {
            if (msg.config && typeof msg.config === "object") { apply({ ...msg.config, port }).then(() => done()); return; }
            if (msg.rts !== undefined) { hwd.request({ cmd: "com_rts", port, on: !!msg.rts }).then(() => done()).catch(done); return; }
            const p = msg.payload;
            const req = Buffer.isBuffer(p) ? { cmd: "com_send", port, hex: p.toString("hex") } : { cmd: "com_send", port, text: String(p) };
            hwd.request(req).then(() => done()).catch((e) => done(e));
        });
        node.on("close", () => hwd.listeners.delete(me));
    }
    RED.nodes.registerType("c3-com", C3ComNode);

    // ---- c3-ir-out: the IR output port ----
    // payload: a short form ("nec:11EE18E7", "rc5:5,42", "sony:1,21",
    // "samsung:7,2"), a Pronto hex string, {freq, header_us, repeat_us},
    // or "stop". A code is a short press. msg.hold = true repeats it until
    // "stop" or the next code. msg.serial = true sends payload as 1-way
    // serial (msg.baud).
    function C3IrOutNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const hwd = hwdClient();
        node.on("input", (msg, send, done) => {
            const p = msg.payload;
            let req;
            if (p === "stop") req = { cmd: "ir_stop" };
            else if (msg.serial) req = { cmd: "ir_serial", baud: Number(msg.baud) || 9600, text: String(p) };
            else if (typeof p === "string" && /^[a-z0-9]+:/i.test(p)) req = { cmd: "ir_send", code: p, min_repeat: Number(config.minRepeat) || 1 };
            else if (typeof p === "string") req = { cmd: "ir_send", pronto: p, min_repeat: Number(config.minRepeat) || 1 };
            else if (p && typeof p === "object") req = { cmd: "ir_send", min_repeat: Number(config.minRepeat) || 1, ...p };
            else { done(new Error("payload: Pronto hex, {freq, header_us, repeat_us} or \"stop\"")); return; }
            if (req.cmd === "ir_send" && msg.hold === true) req.hold = true;
            req.port = Number(msg.port) || Number(config.port) || 1;
            hwd.request(req).then(() => { node.status({ fill: "green", shape: "dot", text: `${req.cmd} port ${req.port}` }); done(); })
                .catch((e) => { node.status({ fill: "red", shape: "ring", text: e.message }); done(e); });
        });
    }
    RED.nodes.registerType("c3-ir-out", C3IrOutNode);

    // ---- c3-ir-in: codes from the front IR receiver ----
    // RC5 with the stock IR controller firmware, more protocols with the
    // c3-linux one. topic: ir/<address>/<command> for RC5, else
    // ir/<protocol>/<address>/<command>.
    function C3IrInNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const hwd = hwdClient();
        let lastCode = null;
        const me = {
            keys: ["ev:ir_in", "ev:ir_learn"],
            onLink: () => {},
            onEvent: (ev) => {
                if (ev.ev === "ir_learn") {
                    // raw mode of the c3-linux IR controller firmware
                    node.status({ fill: "blue", shape: "dot", text: "learned" });
                    node.send({ topic: "ir/learn", payload: ev });
                    return;
                }
                if (ev.ev !== "ir_in") return;
                if (ev.press) lastCode = ev;
                const e = ev.press ? ev : { ...(lastCode || {}), press: false };
                const proto = e.protocol || "rc5";
                const where = `${e.address}/${e.command}`;
                const text = ev.press ? `${proto} ${where}` : "released";
                node.status({ fill: ev.press ? "green" : "grey", shape: "dot", text });
                const topic = proto === "rc5" ? `ir/${where}` : `ir/${proto}/${where}`;
                node.send({ topic, payload: e });
            },
        };
        hwd.listeners.add(me);
        node.on("close", () => hwd.listeners.delete(me));
    }
    RED.nodes.registerType("c3-ir-in", C3IrInNode);

    // ---- c3-join-out ----
    function C3JoinOutNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const hwd = hwdClient();
        node.on("input", (msg, send, done) => {
            const kind = msg.kind || config.kind || "digital";
            const req = {
                cmd: kind,
                mcu: msg.mcu || config.mcu || "in",
                pipe: parseId(msg.pipe !== undefined ? msg.pipe : config.pipe) || 1,
            };
            const id = parseId(msg.id !== undefined ? msg.id : config.cid);
            if (id !== null) req.id = id;
            if (kind === "raw") {
                req.type = parseId(msg.type !== undefined ? msg.type : config.ptype);
                req.data = String(msg.payload || "").replace(/[^0-9a-fA-F]/g, "");
            } else {
                req.join = parseId(msg.join !== undefined ? msg.join : config.join);
                if (kind === "digital") {
                    const p = msg.payload;
                    req.value = p === true || p === 1 || p === "1" || p === "on" || p === "true";
                } else if (Array.isArray(msg.payload)) {
                    // Several joins in one packet: [[join, value], ...] or [{join, value}, ...].
                    delete req.join;
                    req.values = msg.payload.map((x) => Array.isArray(x) ? [Number(x[0]), Math.round(Number(x[1]))] : [Number(x.join), Math.round(Number(x.value !== undefined ? x.value : x.payload))]);
                    if (!req.values.length) { done(); return; }
                    if (req.values.some(([j, v]) => isNaN(j) || isNaN(v))) { done(new Error("analog array: [join, value] numbers")); return; }
                } else {
                    req.value = Math.max(-32768, Math.min(65535, Math.round(Number(msg.payload))));
                    if (isNaN(req.value)) { done(new Error("analog payload must be a number")); return; }
                }
            }
            hwd.request(req).then((r) => {
                node.status({ fill: "green", shape: "dot", text: `sent ${r.sent || ""}` });
                msg.sent = r.sent;
                send(msg);
                done();
            }).catch((e) => {
                node.status({ fill: "red", shape: "ring", text: e.message });
                done(e);
            });
        });
    }
    RED.nodes.registerType("c3-join-out", C3JoinOutNode);

    // ---- c3-rcon ----
    function C3RconNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const hwd = hwdClient();
        node.on("input", (msg, send, done) => {
            const mcu = msg.mcu || config.mcu || "in";
            hwd.request({ cmd: "rcon", mcu, line: String(msg.payload) }).then((r) => {
                msg.topic = `${mcu}/rcon`;
                // c3hwd gives the reply with "\n" line ends.
                msg.payload = r.text || "";
                node.status({ fill: "green", shape: "dot", text: mcu });
                send(msg);
                done();
            }).catch((e) => {
                node.status({ fill: "red", shape: "ring", text: e.message });
                done(e);
            });
        });
    }
    RED.nodes.registerType("c3-rcon", C3RconNode);

    // ---- c3-temperature ----
    function C3TemperatureNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const interval = Math.max(1, Number(config.interval) || 5) * 1000;

        function poll(msg) {
            try {
                const t = temps();
                node.status({ fill: "green", shape: "dot", text: `max ${t.max !== undefined ? t.max.toFixed(1) : "?"} °C` });
                const out = msg || {};
                out.topic = config.topic || "temperature";
                out.payload = t;
                node.send(out);
            } catch (e) {
                node.status({ fill: "red", shape: "ring", text: e.message });
                node.error(e.message, msg || {});
            }
        }

        const timer = setInterval(() => poll(), interval);
        setTimeout(() => poll(), 500);
        node.on("input", (msg, send, done) => { poll(msg); done(); });
        node.on("close", () => clearInterval(timer));
    }
    RED.nodes.registerType("c3-temperature", C3TemperatureNode);

    // ---- c3-fan: the fan control of c3hwd (read only) ----
    // Output payload {speed, temps, max, fault}. c3hwd sets the fan speed
    // from the hottest sensor. A flow cannot change it.
    function C3FanNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const hwd = hwdClient();
        const toMsg = (st) => ({
            topic: config.topic || "fan",
            payload: { speed: st.speed, temps: st.temps, max: st.max, fault: st.fault },
        });
        const show = (st) => node.status({
            fill: st.fault ? "red" : "green", shape: "dot",
            text: `${st.speed} % (max ${st.max} °C)${st.fault ? " " + st.fault : ""}`,
        });
        const me = {
            onLink: () => {},
            keys: ["ev:fan"],
            onEvent: (ev) => { if (ev.ev === "fan") { show(ev); node.send(toMsg(ev)); } },
        };
        hwd.listeners.add(me);
        hwd.request({ cmd: "fan" }).then((r) => { if (r.fan) { show(r.fan); node.send(toMsg(r.fan)); } }).catch(() => {});
        node.on("close", () => hwd.listeners.delete(me));
    }
    RED.nodes.registerType("c3-fan", C3FanNode);

    // ---- c3-cec: CEC on one HDMI input or output ----
    // port: "hdmi-out", "dm-out" or "input-5".."input-8" (HDMI 1-4).
    // Input: payload = a CEC frame as a hex string ("40 04") or a Buffer,
    // header byte first. Output: received frames (payload Buffer, msg.hex)
    // and topic "error" (true when a frame got no ACK).
    function C3CecNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const hwd = hwdClient();
        const port = config.port || "hdmi-out";
        const prefix = port === "hdmi-out" ? "out.hdmi" : port === "dm-out" ? "out.dm" : "input." + port.replace("input-", "");
        const me = {
            keys: ["name:" + prefix + ".cec_rx", "name:" + prefix + ".cec_error"],
            onLink: () => {},
            onEvent: (ev) => {
                if (ev.initial) return;
                if (ev.name === prefix + ".cec_rx" && ev.nvalue) {
                    node.status({ fill: "green", shape: "dot", text: "rx " + ev.nvalue.slice(0, 20) });
                    node.send({ topic: "cec", payload: Buffer.from(ev.nvalue, "hex"), hex: ev.nvalue });
                } else if (ev.name === prefix + ".cec_error") {
                    if (ev.nvalue) node.status({ fill: "yellow", shape: "ring", text: "no ACK" });
                    node.send({ topic: "error", payload: !!ev.nvalue });
                }
            },
        };
        hwd.listeners.add(me);
        node.on("input", (msg, send, done) => {
            const p = msg.payload;
            const hex = Buffer.isBuffer(p) ? p.toString("hex") : Array.isArray(p) ? Buffer.from(p).toString("hex") : String(p).replace(/[^0-9a-fA-F]/g, "");
            if (hex.length < 2 || hex.length % 2) { done(new Error("payload: a CEC frame as hex or a Buffer")); return; }
            hwd.request({ cmd: "set", name: prefix + ".cec_tx", value: hex })
                .then(() => { node.status({ fill: "green", shape: "dot", text: "tx " + hex }); done(); })
                .catch((e) => { node.status({ fill: "red", shape: "ring", text: e.message }); done(e); });
        });
        node.on("close", () => hwd.listeners.delete(me));
    }
    RED.nodes.registerType("c3-cec", C3CecNode);

    // ---- c3-preset: audio presets and start-up volume of one output ----
    // output: "analog" (AUDIO OUT) or "digital" (HDMI and DM OUT).
    // Input: payload 1-5 = recall, or msg.topic "save" / "recall" / "clear"
    // with payload 1-5, or topic "startup" with payload -80.0..10.0 (dB)
    // or null (off). Output: the reply of c3hwd.
    function C3PresetNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const hwd = hwdClient();
        const output = config.output || "analog";
        node.on("input", (msg, send, done) => {
            const topic = String(msg.topic || "recall").toLowerCase();
            let req;
            if (topic === "startup") req = { cmd: "startup_volume", output, value: msg.payload === null || msg.payload === "" ? null : Number(msg.payload) };
            else if (["save", "recall", "clear"].includes(topic)) req = { cmd: "preset_" + topic, output, preset: Number(msg.payload) };
            else { done(new Error("topic: save, recall, clear or startup")); return; }
            hwd.request(req).then((r) => {
                delete r.ok;
                node.status({ fill: "green", shape: "dot", text: topic === "startup" ? "startup " + JSON.stringify(r.startup_volume[output] ?? "off") : `${topic} ${req.preset}` });
                send({ topic, payload: r });
                done();
            }).catch((e) => { node.status({ fill: "red", shape: "ring", text: e.message }); done(e); });
        });
    }
    RED.nodes.registerType("c3-preset", C3PresetNode);

    // ---- c3-hid: USB keyboards, scanners and keypads on the rear USB ports ----
    // mode "lines": one message per line typed up to Enter (scanners).
    // mode "keys": one message per key press (payload = Linux key code,
    // msg.value 1 press / 2 repeat / 0 release). Attach and detach are
    // reported in both modes (topic "attached" / "detached").
    function C3HidNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const hwd = hwdClient();
        const mode = config.mode || "lines";
        const filter = (config.device || "").trim().toLowerCase();
        const me = {
            keys: ["ev:hid"],
            onLink: () => {},
            onEvent: (ev) => {
                if (ev.ev !== "hid") return;
                if (filter && !String(ev.device).toLowerCase().includes(filter)) return;
                const base = { device: ev.device, port: ev.port };
                if (ev.state) {
                    node.status({ fill: ev.state === "attached" ? "green" : "grey", shape: "dot", text: `${ev.state}: ${ev.device}` });
                    node.send({ topic: ev.state, payload: ev.device, ...base });
                } else if (ev.line !== undefined && mode === "lines") {
                    node.send({ topic: "line", payload: ev.line, ...base });
                } else if (ev.code !== undefined && mode === "keys") {
                    node.send({ topic: "key", payload: ev.code, value: ev.value, ...base });
                }
            },
        };
        hwd.listeners.add(me);
        node.on("close", () => hwd.listeners.delete(me));
    }
    RED.nodes.registerType("c3-hid", C3HidNode);

    // ---- c3-edid: the EDID of one input ----
    // Input: payload "hdmi-out" / "dm-out" = copy that display's EDID to the
    // input, a hex string or Buffer = that EDID, "get" (or empty) = read.
    // msg.name = the EDID name. Output: {edid, version, errors, edid_name}
    // read about 2 s after a write (the MCU result).
    function C3EdidNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const hwd = hwdClient();
        const input = Number(config.input) || 5;
        const get = (send, done) => hwd.request({ cmd: "edid_get", input }).then((r) => {
            delete r.ok;
            node.status(r.errors.length ? { fill: "yellow", shape: "ring", text: r.errors[0] } : { fill: "green", shape: "dot", text: r.edid_name || "EDID ok" });
            send({ topic: `edid/${input}`, payload: r });
            done();
        }).catch((e) => { node.status({ fill: "red", shape: "ring", text: e.message }); done(e); });
        node.on("input", (msg, send, done) => {
            const p = msg.payload;
            if (p === undefined || p === "" || p === "get") { get(send, done); return; }
            const req = { cmd: "edid_set", input, edid_name: String(msg.name || "") };
            if (p === "hdmi-out" || p === "dm-out") req.from = p;
            else if (Buffer.isBuffer(p)) req.hex = p.toString("hex");
            else req.hex = String(p).replace(/[^0-9a-fA-F]/g, "");
            hwd.request(req).then(() => setTimeout(() => get(send, done), 2000))
                .catch((e) => { node.status({ fill: "red", shape: "ring", text: e.message }); done(e); });
        });
    }
    RED.nodes.registerType("c3-edid", C3EdidNode);

    // ---- c3-system: board, uptime, load, memory, clock and addresses ----
    // Output every interval (and on an input message): payload = {board,
    // model, hostname, uptime_s, load, mem_used_pct, time, addresses
    // {iface: [ipv4]}, lan (the router LAN address on a CP3N, or null)}.
    function C3SystemNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const os = require("os");
        const interval = Math.max(2, Number(config.interval) || 10) * 1000;
        const rd = (f) => { try { return fs.readFileSync(f, "utf8").replace(/\0/g, "").trim(); } catch (e) { return null; } };
        function poll(msg) {
            const addresses = {};
            for (const [k, v] of Object.entries(os.networkInterfaces())) {
                const a = v.filter((x) => x.family === "IPv4" && !x.internal).map((x) => x.address);
                if (a.length) addresses[k] = a;
            }
            const p = {
                board: rd("/run/c3-board"), model_id: rd("/run/c3-model"), new_board: rd("/run/c3-new"),
                model: rd("/proc/device-tree/model"), hostname: os.hostname(),
                uptime_s: Math.round(os.uptime()), load: os.loadavg().map((x) => Math.round(x * 100) / 100),
                mem_used_pct: Math.round(100 * (1 - os.freemem() / os.totalmem())),
                time: new Date().toISOString(), addresses, lan: rd("/run/c3-router.lan"),
            };
            node.status({ fill: "green", shape: "dot", text: `${p.hostname} ${p.lan || (addresses.eth0 || [""])[0]}` });
            const out = msg || {};
            out.topic = "system";
            out.payload = p;
            node.send(out);
        }
        const timer = setInterval(() => poll(), interval);
        setTimeout(() => poll(), 500);
        node.on("input", (msg, send, done) => { poll(msg); done(); });
        node.on("close", () => clearInterval(timer));
    }
    RED.nodes.registerType("c3-system", C3SystemNode);

    // ---- c3-relay: a relay of the I/O processor (CP3 family) ----
    // Input: payload true/false (closed/open), or msg.n to pick the relay.
    // Output on each change: payload = closed (the IOP has no feedback, this
    // is the commanded state).
    function C3RelayNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const hwd = hwdClient();
        const n = Number(config.relay) || 1;
        const show = (on) => node.status({ fill: on ? "green" : "grey", shape: "dot", text: `relay ${n} ${on ? "closed" : "open"}` });
        const me = {
            onLink: (up) => { if (up) hwd.request({ cmd: "relays" }).then((r) => { show(r.relays[n - 1]); node.send({ topic: `relay/${n}`, payload: r.relays[n - 1] }); }).catch(() => {}); },
            keys: ["ev:relay"],
            onEvent: (ev) => { if (ev.ev === "relay" && ev.n === n) { show(ev.on); node.send({ topic: `relay/${n}`, payload: ev.on }); } },
        };
        hwd.listeners.add(me);
        node.on("input", (msg, send, done) => {
            const on = msg.payload === true || msg.payload === 1 || msg.payload === "on" || msg.payload === "true";
            hwd.request({ cmd: "relay", n: Number(msg.n) || n, on }).then(() => done())
                .catch((e) => { node.status({ fill: "red", shape: "ring", text: e.message }); done(e); });
        });
        node.on("close", () => hwd.listeners.delete(me));
    }
    RED.nodes.registerType("c3-relay", C3RelayNode);

    // ---- c3-versiport: a versiport of the I/O processor (CP3 family) ----
    // The node sets the mode on deploy and when the IOP is ready: din
    // (digital in), dout (digital out) or ain (analog in, 0-65535).
    // Output: the reported value. Input (dout): payload true/false.
    function C3VersiportNode(config) {
        RED.nodes.createNode(this, config);
        const node = this;
        const hwd = hwdClient();
        const n = Number(config.port) || 1;
        const mode = config.mode || "din";
        const setup = () => hwd.request({ cmd: "versiport_mode", n, mode })
            .then(() => hwd.request({ cmd: "versiport_pullup", n, on: !!config.pullup }))
            .then(() => node.status({ fill: "green", shape: "dot", text: `versiport ${n} ${mode}` }))
            .catch((e) => node.status({ fill: "red", shape: "ring", text: e.message }));
        const me = {
            keys: ["ev:iop", "ev:versiport"],
            onLink: () => {},
            onEvent: (ev) => {
                if (ev.ev === "iop" && ev.state === "ready") setup();
                if (ev.ev !== "versiport" || ev.n !== n) return;
                node.status({ fill: "green", shape: "dot", text: `versiport ${n} = ${ev.value}` });
                node.send({ topic: `versiport/${n}`, payload: ev.value, kind: ev.kind });
            },
        };
        hwd.listeners.add(me);
        if (hwd.connected) setup();
        node.on("input", (msg, send, done) => {
            if (mode !== "dout") { done(new Error("versiport is not an output (mode dout)")); return; }
            hwd.request({ cmd: "versiport_set", n, on: !!msg.payload }).then(() => done()).catch((e) => done(e));
        });
        node.on("close", () => hwd.listeners.delete(me));
    }
    RED.nodes.registerType("c3-versiport", C3VersiportNode);
};
