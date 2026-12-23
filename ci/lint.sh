#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Syntax lint of the repository. It needs no hardware and no build.
#
#   ci/lint.sh
#
# Checks:
#   - every script with a "#!/bin/sh" or "#!/sbin/openrc-run" first line
#     passes "busybox sh -n" (the units run busybox sh: no bash syntax)
#   - every Python file compiles
#   - every JSON file parses, and rootfs/mkflows.py writes valid flows
#   - every row of the signal tables (rootfs/joinmap*.tsv) has the
#     columns of the header of its file (only the last column, offset,
#     can be left out), and docs/signals.md is current
#   - every script with a "#!" first line is executable
#   - the files name no home folder and no address of a 10.x.x.x network
#   - the JavaScript of the function nodes of the flow templates
#     (rootfs/node-red/functions) and of node-red-contrib-c3 has no syntax
#     error (when node is there), and the function nodes have no line
#     longer than 64 characters
# Needs busybox and python3, and node for the JavaScript check.
set -u
cd "$(dirname "$0")/.."
fail=0
# All files but the pictures.
files() { { git ls-files -c -o --exclude-standard 2>/dev/null || find . -type f -not -path './.git/*'; } | grep -v '\.jpg$'; }

n=0
for f in $(files); do
	[ -f "$f" ] || continue
	first=$(head -n 1 "$f" 2>/dev/null)
	case "$first" in
	'#!/bin/sh'|'#!/sbin/openrc-run')
		n=$((n + 1))
		busybox sh -n "$f" || { echo "FAIL: busybox sh -n $f"; fail=1; } ;;
	esac
	case "$first" in
	'#!'*) [ -x "$f" ] || { echo "FAIL: $f has a #! line but is not executable"; fail=1; } ;;
	esac
done
echo "== busybox sh -n: $n scripts"

for f in $(files); do
	case "$f" in
	*.py) python3 -I -m py_compile "$f" 2>&1 || { echo "FAIL: $f"; fail=1; } ;;
	*.json) python3 -I -m json.tool "$f" > /dev/null || { echo "FAIL: $f"; fail=1; } ;;
	esac
	case "$(head -n 1 "$f" 2>/dev/null)" in
	'#!/usr/bin/env python3') python3 -I -c 'import ast, sys; ast.parse(open(sys.argv[1]).read())' "$f" ||
		{ echo "FAIL: $f"; fail=1; } ;;
	esac
done
echo "== Python and JSON"

T=$(mktemp -d)
for t in start dmps3 dmps3-front-panel dmps3-ir cp3n cp3n-example; do
	python3 -I rootfs/mkflows.py "$T/$t.json" $t > /dev/null && python3 -I -m json.tool "$T/$t.json" > /dev/null ||
		{ echo "FAIL: mkflows.py $t"; fail=1; }
done
# The function nodes of the flow templates: at most 64 characters per
# line, so that the code fits the function editor of Node-RED.
awk 'length > 64 {print "FAIL: " FILENAME " line " FNR ": " length " characters, more than 64"; bad = 1} END {exit bad}' \
	rootfs/node-red/functions/*.js || fail=1
# The function nodes of the flow templates and the Node-RED nodes: the
# JavaScript syntax. A function body may return at the top level, so it
# is checked inside a function. Needs node (GitHub runners have it).
if command -v node > /dev/null; then
	for f in rootfs/node-red/functions/*.js; do
		{ echo "(async function (msg, node, context, flow, global, env, RED) {"; cat "$f"; echo "})"; } > "$T/fn.js"
		node --check "$T/fn.js" 2> "$T/err" || { echo "FAIL: JavaScript syntax: $f"; sed -n 1,5p "$T/err"; fail=1; }
	done
	node --check node-red-contrib-c3/c3.js || { echo "FAIL: JavaScript syntax: node-red-contrib-c3/c3.js"; fail=1; }
	echo "== JavaScript"
else
	echo "== JavaScript: no node, not checked"
fi
rm -rf "$T"
echo "== flows"

for f in rootfs/joinmap*.tsv; do
	awk -F '\t' '/^#/ {next} !n {n = NF; opt = ($NF == "offset"); next} NF != n && !(opt && NF == n - 1) {print "FAIL: " FILENAME " line " FNR ": " NF " columns, not " n; bad = 1} END {exit bad}' "$f" || fail=1
done
python3 -I - rootfs/joinmap*.tsv <<'EOF' || fail=1
# The content of the signal tables (v2): unique names, known kinds and
# types, enum values, numeric factors, and old names (alias) that are no
# name and no alias of another signal.
import sys
TYPES = {"bool", "bool_inv", "uint", "int", "enum", "text", "bytes", "clicks"}
KINDS = {"digital", "analog", "serial", "knob"}
CONFIDENCE = {"live", "inferred", "guess", "code"}
bad = 0
names, aliases = {}, {}
for path in sys.argv[1:]:
    rows = [l.rstrip("\n").split("\t") for l in open(path) if l.strip() and not l.startswith("#")]
    head, seen = rows[0], set()
    if "type" not in head:
        continue  # a table v1: c3hwd takes the type from the scale
    for n, f in enumerate(rows[1:], 2):
        r = dict(zip(head, f))
        err = []
        if r["name"] in seen:
            err.append("name used twice")
        seen.add(r["name"])
        if r["mcu"] in ("in", "out", "iop"):
            if r["kind"] not in KINDS:
                err.append(f"kind {r['kind']!r}")
            if r.get("type") not in TYPES:
                err.append(f"type {r.get('type')!r}")
            if r.get("type") == "enum":
                try:
                    vals = [v.split("=", 1) for v in r.get("values", "").split(",") if v]
                    assert vals and all(len(v) == 2 and int(v[0], 0) >= 0 and v[1] and not v[1].replace(".", "").isdigit() for v in vals)
                except Exception:
                    err.append(f"values {r.get('values')!r}")
            if r.get("factor"):
                try:
                    assert float(r["factor"]) > 0
                except Exception:
                    err.append(f"factor {r['factor']!r}")
            nums = {}
            for c in ("min", "max", "idle", "offset"):
                if r.get(c) and r.get("kind") != "serial":
                    try:
                        nums[c] = int(r[c], 0)
                    except ValueError:
                        err.append(f"{c} {r[c]!r}")
            if nums.get("min", 0) > nums.get("max", nums.get("min", 0)):
                err.append("min is more than max")
        # A row that lost a tab has its texts in the wrong columns.
        if r.get("confidence") not in CONFIDENCE:
            err.append(f"confidence {r.get('confidence')!r}")
        names.setdefault(r["name"], f"{path} line {n}")
        for a in (x.strip() for x in r.get("alias", "").split(",")):
            if a and "." not in a:
                err.append(f"alias {a!r} is not a signal name")
            if a and aliases.setdefault(a, r["name"]) != r["name"]:
                err.append(f"alias {a!r} is also an alias of {aliases[a]}")
        for e in err:
            print(f"FAIL: {path} line {n}: {r['name']}: {e}")
            bad = 1
for a, owner in aliases.items():
    if a in names and a != owner:
        print(f"FAIL: alias {a!r} of {owner} is the name of a signal ({names[a]})")
        bad = 1
sys.exit(bad)
EOF
# docs/signals.md is made from the tables: it must be current.
T=$(mktemp)
python3 -I tools/mksignals.py "$T" && cmp -s "$T" docs/signals.md ||
	{ echo "FAIL: docs/signals.md is not current: run tools/mksignals.py docs/signals.md"; fail=1; }
rm -f "$T"
echo "== signal tables"

if files | grep -v '^ci/lint.sh$' | xargs grep -I -l -E '/home/[a-z]|(^|[^0-9.])10\.[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}' 2>/dev/null; then
	echo "FAIL: private data in the files above"
	fail=1
fi
echo "== private data"

[ $fail -eq 0 ] && echo "== lint OK"
exit $fail
