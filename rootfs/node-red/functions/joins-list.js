// The list of all joins on the Joins page.
// Input: the reply of c3-command {"cmd": "joins"}, or the
// switch "Unnamed only" (topic "unnamed").
// A join is "rx" (the MCU reported it) or "tx" (c3hwd sent
// it to the MCU: the last value sent).
// Output 1: one table row per join.
// Output 2: the unnamed joins as rows for a signal table
//           (joinmap-<model>.tsv), to copy and paste.
// Output 3: the counts.

if (msg.topic === "unnamed") {
    context.set("unnamedOnly", msg.payload === true);
} else if (msg.payload && Array.isArray(msg.payload.joins)) {
    context.set("joins", msg.payload.joins);
} else {
    return null;
}

const joins = context.get("joins") || [];
const unnamedOnly = context.get("unnamedOnly") === true;
const unnamed = joins.filter((join) => !join.name);

function hex(n) {
    return "0x" + n.toString(16).padStart(2, "0");
}

function short(value) {
    return String(value).slice(0, 40);
}

// Five columns, as in the live log: they fit a phone.
function tableRow(join) {
    let name = join.name || "";
    if (join.name && join.nvalue !== undefined) {
        name = `${join.name} = ${short(join.nvalue)}`;
    }
    return {
        dir: join.dir,
        source: `${join.mcu}/${join.pipe}/${hex(join.id)}`,
        join: `${join.kind} ${join.join}`,
        value: short(join.value),
        name: name,
    };
}

// A row of a signal table: a name to replace, the join
// (feedback for rx, control for tx), a type from the kind,
// the confidence "guess" and the value seen.
const COLUMNS = [
    "name", "mcu", "pipe", "id", "kind",
    "join_ctl", "join_fb", "ctl_mode",
    "type", "unit", "factor", "values",
    "min", "max", "idle", "confidence", "note", "alias",
];
const TYPE_OF = { digital: "bool", analog: "uint" };

function signalTableRow(join) {
    const id = join.id.toString(16).padStart(2, "0");
    const letter = join.kind[0];
    // A name to replace, for example "new.in_1_0d_a319".
    const place = `${join.mcu}_${join.pipe}_${id}`;
    const row = {
        name: `new.${place}_${letter}${join.join}`,
        mcu: join.mcu,
        pipe: join.pipe,
        id: hex(join.id),
        kind: join.kind,
        type: TYPE_OF[join.kind] || "text",
        confidence: "guess",
        note: "seen " + short(join.value),
    };
    if (join.dir === "tx") {
        row.join_ctl = join.join;
    } else {
        row.join_fb = join.join;
    }
    const cells = COLUMNS.map((column) => row[column] ?? "");
    return cells.join("\t");
}

const shown = unnamedOnly ? unnamed : joins;
const rows = shown.map(tableRow);

const lines = [COLUMNS.join("\t")];
for (const join of unnamed) {
    lines.push(signalTableRow(join));
}
const tsv = lines.join("\n");

const named = joins.length - unnamed.length;
const count = `${joins.length} joins: ${named} named, ` +
    `${unnamed.length} unnamed`;

return [
    { payload: rows },
    { payload: tsv },
    { payload: count },
];
