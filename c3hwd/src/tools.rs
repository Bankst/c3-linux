// SPDX-License-Identifier: GPL-2.0-or-later
//! Command line tools on the c3hwd socket, for people who look for joins.
//!
//!   c3hwd watch [FILTER] [--all]
//!       A live log: one line per event, with the signal name and the
//!       natural value when the join has a name. c3hwd sends a join only
//!       when its value changes: a button gives a press and a release.
//!       --all also shows the fan events and the raw knob packets.
//!   c3hwd joins [FILTER] [--unnamed] [--no-update] [--tsv]
//!       Asks the IN and OUT MCUs for their full state, then lists every
//!       join that the MCUs reported. --tsv writes the unnamed joins as
//!       rows of a signal table (joinmap-<model>.tsv).
//!   c3hwd signals [PATTERN] [--all]
//!       The named signals of this board: type, values or range, access,
//!       current value, note. PATTERN is a name with "*" (for example
//!       'versiport.4.*'). --all adds the signals marked as a guess.
//!   c3hwd trace [on|off]
//!       The packet trace: every packet to and from the MCUs and every
//!       request, with the time in microseconds, in the c3hwd log.
//!   c3hwd console <in|out|iop> LINE
//!       One line to the console of an MCU, through the running daemon,
//!       and the reply. (c3hwd rcon does the same with the daemon
//!       stopped.)
//!   c3hwd irc [status|update [DIR]|rollback|reset]
//!       The c3-linux firmware of the DMPS3 IR controller (irc-fw): its
//!       version and slots, the update to the images of this system (or
//!       of DIR), the way back to the other slot, a restart.

use crate::ircfw;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SOCK: &str = "/run/c3hwd.sock";

pub const FILTER_HELP: &str = "FILTER: --mcu in|out|iop  --id N  --join N[-M]  --kind digital|analog|serial  --name GLOB (* matches any text)
  N is decimal or hex (0x14). watch: --all also shows the fan events and the raw knob packets. joins: --unnamed, --no-update, --tsv.";

#[derive(Default, Debug)]
struct Filter {
    mcu: Option<String>,
    id: Option<u8>,
    join: Option<(u16, u16)>,
    kind: Option<String>,
    name: Option<String>,
    all: bool,
    unnamed: bool,
    no_update: bool,
    tsv: bool,
}

fn num(s: &str) -> Result<u64, String> {
    let r = match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => u64::from_str_radix(h, 16),
        None => s.parse(),
    };
    r.map_err(|_| format!("not a number: {:?}", s))
}

fn parse(args: &[String]) -> Result<Filter, String> {
    let mut f = Filter::default();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let mut val = || -> Result<String, String> {
            i += 1;
            args.get(i).cloned().ok_or_else(|| format!("{} needs a value", a))
        };
        match a {
            "--mcu" => f.mcu = Some(val()?),
            "--id" => f.id = Some(u8::try_from(num(&val()?)?).map_err(|_| "id must be 0-255".to_string())?),
            "--join" => {
                let v = val()?;
                let (lo, hi) = match v.split_once('-') {
                    Some((a, b)) => (num(a)?, num(b)?),
                    None => (num(&v)?, num(&v)?),
                };
                f.join = Some((lo.min(65535) as u16, hi.min(65535) as u16));
            }
            "--kind" => f.kind = Some(val()?),
            "--name" => f.name = Some(val()?),
            "--all" => f.all = true,
            "--unnamed" => f.unnamed = true,
            "--no-update" => f.no_update = true,
            "--tsv" => f.tsv = true,
            _ => return Err(format!("unknown argument {:?}", a)),
        }
        i += 1;
    }
    Ok(f)
}

/// A simple glob: "*" matches any text, all other characters match
/// themselves.
fn glob(p: &str, s: &str) -> bool {
    let parts: Vec<&str> = p.split('*').collect();
    if parts.len() == 1 {
        return p == s;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !s.starts_with(first) || s.len() < first.len() + last.len() || !s.ends_with(last) {
        return false;
    }
    let mut rest = &s[first.len()..s.len() - last.len()];
    for mid in &parts[1..parts.len() - 1] {
        match rest.find(mid) {
            Some(k) => rest = &rest[k + mid.len()..],
            None => return false,
        }
    }
    true
}

impl Filter {
    fn join_filter(&self) -> bool {
        self.mcu.is_some() || self.id.is_some() || self.join.is_some() || self.kind.is_some() || self.name.is_some() || self.unnamed
    }

    /// Events of a join (digital, analog, serial) and the rows of "joins".
    fn matches_join(&self, e: &Value) -> bool {
        let kind = e["kind"].as_str().or_else(|| e["ev"].as_str()).unwrap_or("");
        if self.mcu.as_deref().is_some_and(|m| e["mcu"] != m) {
            return false;
        }
        if self.id.is_some_and(|id| e["id"].as_u64() != Some(id as u64)) {
            return false;
        }
        if let Some((lo, hi)) = self.join {
            match serial_join(e) {
                Some(j) if j >= lo as u64 && j <= hi as u64 => {}
                _ => return false,
            }
        }
        if self.kind.as_deref().is_some_and(|k| k != kind) {
            return false;
        }
        // A received join has its name in "name", a sent one in "signal".
        let name = e["name"].as_str().or_else(|| e["signal"].as_str());
        if self.unnamed && name.is_some() {
            return false;
        }
        if let Some(p) = &self.name {
            if !name.is_some_and(|n| glob(p, n)) {
                return false;
            }
        }
        true
    }

    fn matches_event(&self, e: &Value) -> bool {
        let is_join = e["join"].is_u64() || e["ev"] == "serial";
        if is_join {
            return self.matches_join(e);
        }
        if self.join_filter() {
            return false;
        }
        // The raw packet of the knob: the "knob" event shows the same.
        let knob_packet = e["ev"] == "packet" && e["id"] == crate::cresnet::ID_PANEL && e["type"] == crate::cresnet::T_KNOB;
        self.all || (e["ev"] != "fan" && !knob_packet)
    }
}

/// The time of day in UTC (the clock of the units is UTC).
fn now() -> String {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let s = d.as_secs() % 86400;
    format!("{:02}:{:02}:{:02}.{:03}", s / 3600, s / 60 % 60, s % 60, d.subsec_millis())
}

fn short(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "-".into(),
        v => v.to_string(),
    }
}

/// The serial join number of an event: "key" is the join as 4 hex digits.
fn serial_join(e: &Value) -> Option<u64> {
    e["join"].as_u64().or_else(|| e["key"].as_str().and_then(|k| u64::from_str_radix(k, 16).ok()))
}

fn event_line(e: &Value) -> String {
    let ev = e["ev"].as_str().unwrap_or("?");
    // rx: the MCU reported it. tx: c3hwd sent it (event "sent").
    let (dir, kind) = if ev == "sent" { ("tx", e["kind"].as_str().unwrap_or("?")) } else { ("rx", ev) };
    if matches!(kind, "digital" | "analog" | "serial") {
        let value = match kind {
            "serial" => e["text"].as_str().map(|t| format!("{:?}", t)).unwrap_or_else(|| short(&e["data"])),
            _ => short(&e["value"]),
        };
        let mut l = format!(
            "{} {} {}/{}/{:02x} {:<7} {:>5} = {:<8}",
            now(),
            dir,
            short(&e["mcu"]),
            short(&e["pipe"]),
            e["id"].as_u64().unwrap_or(0),
            kind,
            serial_join(e).map(|j| j.to_string()).unwrap_or_default(),
            value
        );
        if let Some(n) = e["name"].as_str().or_else(|| e["signal"].as_str()) {
            if e["nvalue"].is_null() {
                l.push_str(&format!(" {}", n));
            } else {
                l.push_str(&format!(" {} = {}", n, short(&e["nvalue"])));
            }
        }
        return l;
    }
    let mut rest = e.clone();
    if let Some(o) = rest.as_object_mut() {
        o.remove("ev");
        o.remove("ts");
    }
    format!("{} {:<7} {}", now(), ev, rest)
}

fn connect() -> Result<UnixStream, String> {
    UnixStream::connect(SOCK).map_err(|e| format!("c3hwd socket {}: {} (does c3hwd run?)", SOCK, e))
}

fn request(req: &Value) -> Result<Value, String> {
    let mut s = connect()?;
    writeln!(s, "{}", req).map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).map_err(|e| e.to_string())?;
    let r: Value = serde_json::from_str(&line).map_err(|e| format!("bad reply: {}", e))?;
    if r["ok"] == true {
        Ok(r)
    } else {
        Err(short(&r["error"]))
    }
}

pub fn watch(args: &[String]) -> i32 {
    let f = match parse(args) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("c3hwd watch: {}\n{}", e, FILTER_HELP);
            return 2;
        }
    };
    let mut s = match connect() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("c3hwd watch: {}", e);
            return 1;
        }
    };
    if writeln!(s, "{}", json!({"cmd": "subscribe"})).is_err() {
        return 1;
    }
    eprintln!("c3hwd watch: waiting for events (Ctrl-C ends)");
    let out = std::io::stdout();
    for line in BufReader::new(s).lines() {
        let Ok(line) = line else { break };
        let Ok(e) = serde_json::from_str::<Value>(&line) else { continue };
        if e["subscribed"] == true || !f.matches_event(&e) {
            continue;
        }
        let mut o = out.lock();
        if writeln!(o, "{}", event_line(&e)).is_err() {
            return 0; // the pipe reader went away
        }
        let _ = o.flush();
    }
    eprintln!("c3hwd watch: c3hwd closed the connection");
    1
}

fn join_key(e: &Value) -> (String, u64, u64, String, u64) {
    (short(&e["mcu"]), e["pipe"].as_u64().unwrap_or(0), e["id"].as_u64().unwrap_or(0), short(&e["kind"]), e["join"].as_u64().unwrap_or(0))
}

/// The sort key of a row of "joins": the place, then rx before tx.
fn row_key(e: &Value) -> (String, u64, u64, String, u64, String) {
    let (m, p, i, k, j) = join_key(e);
    (m, p, i, k, j, short(&e["dir"]))
}

pub const TSV_HEAD: &str = "name\tmcu\tpipe\tid\tkind\tjoin_ctl\tjoin_fb\tctl_mode\ttype\tunit\tfactor\tvalues\tmin\tmax\tidle\tconfidence\tnote\talias";

/// A row of a signal table (v2) for an unnamed join: a name to replace,
/// the join (feedback for a received join, control for a sent one), a
/// type from the kind, the confidence "guess" and the value seen.
fn tsv_row(e: &Value) -> String {
    let (mcu, pipe, id, kind, join) = join_key(e);
    let (ctl, fb) = if e["dir"] == "tx" { (join.to_string(), String::new()) } else { (String::new(), join.to_string()) };
    let k = kind.chars().next().unwrap_or('x');
    let typ = match kind.as_str() {
        "digital" => "bool",
        "analog" => "uint",
        _ => "text",
    };
    let seen = format!("{:.40}", short(&e["value"]));
    format!(
        "new.{}_{}_{:02x}_{}{}\t{}\t{}\t0x{:02x}\t{}\t{}\t{}\t\t{}\t\t\t\t\t\t\tguess\tseen {}\t",
        mcu, pipe, id, k, join, mcu, pipe, id, kind, ctl, fb, typ, seen
    )
}

pub fn joins(args: &[String]) -> i32 {
    let f = match parse(args) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("c3hwd joins: {}\n{}", e, FILTER_HELP);
            return 2;
        }
    };
    let r = match request(&json!({"cmd": "joins", "update": !f.no_update})) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("c3hwd joins: {}", e);
            return 1;
        }
    };
    let mut list: Vec<Value> = r["joins"].as_array().cloned().unwrap_or_default().into_iter().filter(|e| f.matches_join(e)).collect();
    list.sort_by_key(row_key);
    let named = list.iter().filter(|e| e["name"].is_string()).count();
    let out = std::io::stdout();
    let mut o = out.lock();
    if f.tsv {
        let _ = writeln!(o, "{}", TSV_HEAD);
        for e in list.iter().filter(|e| !e["name"].is_string()) {
            if writeln!(o, "{}", tsv_row(e)).is_err() {
                return 0;
            }
        }
        return 0;
    }
    for e in &list {
        let value = if e["kind"] == "serial" { format!("{:.40}", short(&e["value"])) } else { short(&e["value"]) };
        let name = match e["name"].as_str() {
            Some(n) => format!("{} = {}", n, short(&e["nvalue"])),
            None => "-".into(),
        };
        let (mcu, pipe, id, kind, join) = join_key(e);
        let dir = if e["dir"] == "tx" { "tx" } else { "rx" };
        if writeln!(o, "{} {}/{}/{:02x} {:<7} {:>5} = {:<8} {}", dir, mcu, pipe, id, kind, join, value, name).is_err() {
            return 0;
        }
    }
    let _ = writeln!(o, "{} joins: {} named, {} unnamed", list.len(), named, list.len() - named);
    0
}

const LOG: &str = "/var/log/c3hwd.log";

/// The access of a signal, from {"cmd":"names"}.
fn access_text(m: &Value) -> &'static str {
    if m["kind"] == "knob" {
        return "event";
    }
    match (m["settable"] == true, m["readable"] == true) {
        (true, true) => "read, set",
        (true, false) => "set",
        _ => "read",
    }
}

/// The values of a signal: the enum names, or the range with the unit.
fn values_text(m: &Value) -> String {
    if let Some(v) = m["values"].as_array() {
        return v.iter().map(short).collect::<Vec<_>>().join(", ");
    }
    let unit = m["unit"].as_str().map(|u| format!(" {}", u)).unwrap_or_default();
    let range = match (&m["min"], &m["max"]) {
        (Value::Null, Value::Null) => String::new(),
        (lo, Value::Null) => format!("from {}", short(lo)),
        (Value::Null, hi) => format!("to {}", short(hi)),
        (lo, hi) => format!("{} to {}", short(lo), short(hi)),
    };
    match m["type"].as_str().unwrap_or("") {
        "bool" | "bool_inv" => "true, false".into(),
        "text" => "text".into(),
        "bytes" => "bytes (hex)".into(),
        "clicks" => "whole clicks, + or -".into(),
        _ => format!("{}{}", range, unit).trim().to_string(),
    }
}

/// The lines of "c3hwd signals" for one signal.
fn signal_lines(m: &Value, width: usize) -> Vec<String> {
    let mut l = format!(
        "{:<w$}  {:<8} {:<9} {}",
        short(&m["name"]),
        short(&m["type"]),
        access_text(m),
        values_text(m),
        w = width
    );
    if !m["value"].is_null() {
        l.push_str(&format!("  (now {})", short(&m["value"])));
    }
    let mut out = vec![l];
    let mut more = Vec::new();
    if let Some(n) = m["note"].as_str() {
        more.push(n.to_string());
    }
    if m["confidence"] != "live" {
        more.push(format!("confidence: {}", short(&m["confidence"])));
    }
    if let Some(a) = m["alias"].as_array() {
        more.push(format!("old names: {}", a.iter().map(short).collect::<Vec<_>>().join(", ")));
    }
    if !more.is_empty() {
        out.push(format!("{:w$}  {}", "", more.join(". "), w = width));
    }
    out
}

pub fn signals(args: &[String]) -> i32 {
    let mut pattern = None;
    let mut all = false;
    for a in args {
        match a.as_str() {
            "--all" => all = true,
            p if !p.starts_with("--") && pattern.is_none() => pattern = Some(p.to_string()),
            _ => {
                eprintln!("usage: c3hwd signals [PATTERN] [--all]   (PATTERN: a name with *, for example 'versiport.4.*')");
                return 2;
            }
        }
    }
    let r = match request(&json!({"cmd": "names", "all": all})) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("c3hwd signals: {}", e);
            return 1;
        }
    };
    let list: Vec<Value> = r["names"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|m| pattern.as_deref().map_or(true, |p| m["name"].as_str().is_some_and(|n| glob(p, n))))
        .collect();
    if list.is_empty() {
        println!("no signal{}", if pattern.is_some() { " matches" } else { " on this board" });
        return 0;
    }
    let width = list.iter().map(|m| short(&m["name"]).len()).max().unwrap_or(0);
    let out = std::io::stdout();
    let mut o = out.lock();
    for m in &list {
        for l in signal_lines(m, width) {
            if writeln!(o, "{}", l.trim_end()).is_err() {
                return 0;
            }
        }
    }
    0
}

/// The request of "c3hwd trace [on|off|status]".
fn trace_request(args: &[String]) -> Result<Value, String> {
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] | ["status"] => Ok(json!({"cmd": "trace"})),
        ["on"] => Ok(json!({"cmd": "trace", "on": true})),
        ["off"] => Ok(json!({"cmd": "trace", "on": false})),
        _ => Err("c3hwd trace [on|off]".into()),
    }
}

pub fn trace(args: &[String]) -> i32 {
    let req = match trace_request(args) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("usage: {}", e);
            return 2;
        }
    };
    match request(&req) {
        Ok(r) if r["trace"] == true => {
            println!("trace on: each packet and request goes to {} as a line", LOG);
            println!("\"T <microseconds> rx|tx|req ...\". Read it with: tail -f {}", LOG);
            println!("The trace makes the log grow fast: turn it off with c3hwd trace off.");
            0
        }
        Ok(_) => {
            println!("trace off");
            0
        }
        Err(e) => {
            eprintln!("c3hwd trace: {}", e);
            1
        }
    }
}

/// The request of "c3hwd console <in|out|iop> LINE".
fn console_request(args: &[String]) -> Result<Value, String> {
    let usage = || "c3hwd console <in|out|iop> LINE (for example: c3hwd console in VER)".to_string();
    let (mcu, words) = args.split_first().ok_or_else(usage)?;
    if !["in", "out", "iop"].contains(&mcu.as_str()) || words.is_empty() {
        return Err(usage());
    }
    Ok(json!({"cmd": "rcon", "mcu": mcu, "line": words.join(" ")}))
}

pub fn console(args: &[String]) -> i32 {
    let req = match console_request(args) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("usage: {}", e);
            return 2;
        }
    };
    match request(&req) {
        Ok(r) => {
            println!("{}", r["text"].as_str().unwrap_or("").trim_end());
            0
        }
        Err(e) => {
            eprintln!("c3hwd console: {}", e);
            1
        }
    }
}

/// Sends an irc request and waits for the event with its reply.
fn irc_ask(op: &str, sub: u8) -> Result<Value, String> {
    let mut s = connect()?;
    s.set_read_timeout(Some(Duration::from_millis(1500))).map_err(|e| e.to_string())?;
    writeln!(s, "{}", json!({"cmd": "subscribe"})).map_err(|e| e.to_string())?;
    let mut r = BufReader::new(s);
    let mut line = String::new();
    // The reply to "subscribe": from here on no event is lost.
    r.read_line(&mut line).map_err(|e| e.to_string())?;
    request(&json!({"cmd": "irc", "op": op}))?;
    let end = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < end {
        line.clear();
        if !matches!(r.read_line(&mut line), Ok(n) if n > 0) {
            break;
        }
        let Ok(e) = serde_json::from_str::<Value>(&line) else { continue };
        if e["ev"] == "irc" && e["sub"] == sub {
            return Ok(e);
        }
    }
    Err("no reply: the stock IR controller firmware runs (the first load of the c3-linux firmware needs an SWD probe: irc-fw/README.md)".into())
}

/// The lines of "c3hwd irc status" for the slots of a status event.
fn irc_slot_lines(st: &Value) -> Vec<String> {
    let Some(slots) = st["slots"].as_array() else { return vec![] };
    slots
        .iter()
        .map(|s| {
            let state = if s["image_ok"] != true {
                "empty"
            } else if s["failed"] == true {
                "not used (did not start, or rolled back)"
            } else if s["confirmed"] == true {
                "good"
            } else if s["bootable"] == true {
                "on trial"
            } else {
                "not complete"
            };
            let runs = if s["slot"] == st["running"] { " (runs)" } else { "" };
            format!("slot {}:    {}{}", s["slot"].as_str().unwrap_or("?"), state, runs)
        })
        .collect()
}

fn irc_status() -> Result<(), String> {
    let info = irc_ask("info", ircfw::SUB_INFO)?;
    println!("firmware:  {}", info["text"].as_str().unwrap_or("?"));
    for l in irc_slot_lines(&irc_ask("status", ircfw::SUB_STATUS)?["status"]) {
        println!("{}", l);
    }
    let here = std::fs::read(format!("{}/irc-a.bin", ircfw::DIR)).map_err(|e| e.to_string()).and_then(|b| ircfw::image(&b));
    match here {
        Ok(i) => println!("available: {} ({})", i.version, ircfw::DIR),
        Err(_) => println!("available: no images in {}", ircfw::DIR),
    }
    Ok(())
}

/// A rollback or a reset, then the status after the restart.
fn irc_restart(op: &str, sub: u8) -> Result<(), String> {
    let r = irc_ask(op, sub)?;
    // The reply to a rollback has a status code, a reset has no data.
    let code = r["data"].as_str().and_then(|d| u8::from_str_radix(d.get(..2)?, 16).ok()).unwrap_or(ircfw::ST_OK);
    if code != ircfw::ST_OK {
        return Err(format!("{}: the other slot has no confirmed image", op));
    }
    std::thread::sleep(Duration::from_millis(1000));
    irc_status()
}

fn irc_run(args: &[&str]) -> Option<Result<(), String>> {
    Some(match args {
        [] | ["status"] => irc_status(),
        ["update"] | ["update", _] => {
            let mut req = json!({"cmd": "irc", "op": "update"});
            if let Some(dir) = args.get(1) {
                // c3hwd has another working directory.
                match std::fs::canonicalize(dir) {
                    Ok(p) => req["dir"] = json!(p),
                    Err(e) => return Some(Err(format!("{}: {}", dir, e))),
                }
            }
            request(&req).map(|r| {
                println!("slot {}: {} runs ({} bytes)", r["slot"].as_str().unwrap_or("?"), r["version"].as_str().unwrap_or("?"), r["bytes"]);
            })
        }
        ["rollback"] => irc_restart("rollback", ircfw::SUB_ROLLBACK),
        ["reset"] => irc_restart("reset", ircfw::SUB_RESET),
        _ => return None,
    })
}

pub fn irc(args: &[String]) -> i32 {
    match irc_run(&args.iter().map(String::as_str).collect::<Vec<_>>()) {
        Some(Ok(())) => 0,
        Some(Err(e)) => {
            eprintln!("c3hwd irc: {}", e);
            1
        }
        None => {
            eprintln!("usage: c3hwd irc [status|update [DIR]|rollback|reset]");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn globs() {
        assert!(glob("input.*.sync_detected", "input.5.sync_detected"));
        assert!(glob("*volume*", "out.analog.master_volume"));
        assert!(glob("switch.auto_mode", "switch.auto_mode"));
        assert!(!glob("input.*", "out.hdmi.enabled"));
        assert!(!glob("a*b*c", "abx"));
        assert!(glob("*", ""));
    }

    #[test]
    fn filters() {
        let f = parse(&args("--mcu in --id 0x14 --join 0-10")).unwrap();
        assert!(f.matches_event(&json!({"ev": "digital", "mcu": "in", "pipe": 2, "id": 20, "join": 3, "value": true})));
        assert!(!f.matches_event(&json!({"ev": "digital", "mcu": "in", "pipe": 2, "id": 20, "join": 11, "value": true})));
        assert!(!f.matches_event(&json!({"ev": "digital", "mcu": "out", "pipe": 2, "id": 20, "join": 3, "value": true})));
        // A join filter hides the other events.
        assert!(!f.matches_event(&json!({"ev": "knob", "steps": 1})));
        let none = parse(&[]).unwrap();
        assert!(none.matches_event(&json!({"ev": "knob", "steps": 1})));
        assert!(!none.matches_event(&json!({"ev": "fan", "speed": 30})));
        assert!(parse(&args("--all")).unwrap().matches_event(&json!({"ev": "fan", "speed": 30})));
        let knob = json!({"ev": "packet", "mcu": "out", "pipe": 2, "id": 20, "type": 41, "data": "00000001ffff"});
        assert!(!none.matches_event(&knob));
        assert!(parse(&args("--all")).unwrap().matches_event(&knob));
        assert!(none.matches_event(&json!({"ev": "packet", "mcu": "in", "pipe": 1, "id": 5, "type": 9, "data": "00"})));
        let n = parse(&args("--name input.*")).unwrap();
        assert!(n.matches_join(&json!({"kind": "digital", "mcu": "in", "id": 5, "join": 403, "name": "input.5.sync_detected"})));
        assert!(!n.matches_join(&json!({"kind": "digital", "mcu": "in", "id": 5, "join": 999})));
        let u = parse(&args("--unnamed")).unwrap();
        assert!(!u.matches_join(&json!({"kind": "digital", "name": "x"})));
        assert!(parse(&args("--id 300")).is_err());
        assert!(parse(&args("--bogus")).is_err());
    }

    #[test]
    fn signal_text() {
        let mode = json!({"name": "versiport.4.mode", "kind": "analog", "type": "enum", "settable": true, "readable": false,
                          "values": ["din", "dout", "ain"], "confidence": "live", "note": "din = digital in", "value": "din"});
        assert_eq!(values_text(&mode), "din, dout, ain");
        assert_eq!(access_text(&mode), "set");
        let l = signal_lines(&mode, 16);
        assert_eq!(l[0], "versiport.4.mode  enum     set       din, dout, ain  (now din)");
        assert_eq!(l[1].trim(), "din = digital in");
        let vol = json!({"name": "v", "kind": "analog", "type": "int", "unit": "dB", "min": -80.0, "max": 10.0,
                         "settable": true, "readable": true, "confidence": "inferred"});
        assert_eq!(values_text(&vol), "-80.0 to 10.0 dB");
        assert_eq!(access_text(&vol), "read, set");
        assert_eq!(signal_lines(&vol, 1)[1].trim(), "confidence: inferred");
        assert_eq!(access_text(&json!({"kind": "knob"})), "event");
    }

    #[test]
    fn trace_and_console_args() {
        assert_eq!(trace_request(&[]).unwrap(), json!({"cmd": "trace"}));
        assert_eq!(trace_request(&args("on")).unwrap(), json!({"cmd": "trace", "on": true}));
        assert_eq!(trace_request(&args("off")).unwrap(), json!({"cmd": "trace", "on": false}));
        assert!(trace_request(&args("maybe")).is_err());
        assert_eq!(console_request(&args("in VER -V")).unwrap(), json!({"cmd": "rcon", "mcu": "in", "line": "VER -V"}));
        assert!(console_request(&args("in")).is_err());
        assert!(console_request(&args("left VER")).is_err());
        assert!(console_request(&[]).is_err());
    }

    #[test]
    fn irc_slots() {
        // Slot a runs and is confirmed, slot b is empty.
        let st = ircfw::status(&[0, 0x17, 1, 0, 0, 0, 0xFF, 0xFF, 0]).unwrap();
        assert_eq!(irc_slot_lines(&st), ["slot a:    good (runs)", "slot b:    empty"]);
        // Slot b runs on trial (not confirmed yet).
        let st = ircfw::status(&[1, 0x17, 1, 0, 0, 0x13, 2, 0, 1]).unwrap();
        assert_eq!(irc_slot_lines(&st), ["slot a:    good", "slot b:    on trial (runs)"]);
        let st = ircfw::status(&[0, 0x17, 1, 0, 0, 0x0B, 2, 0, 3]).unwrap();
        assert_eq!(irc_slot_lines(&st)[1], "slot b:    not used (did not start, or rolled back)");
        assert!(irc_run(&["bogus"]).is_none());
    }

    #[test]
    fn rows() {
        let e = json!({"mcu": "in", "pipe": 1, "id": 13, "kind": "analog", "join": 319, "value": 65336});
        let tx = json!({"dir": "tx", "mcu": "in", "pipe": 2, "id": 20, "kind": "analog", "join": 3, "value": 2});
        assert!(tsv_row(&tx).starts_with("new.in_2_14_a3\tin\t2\t0x14\tanalog\t3\t\t\tuint"));
        let n = parse(&args("--name panel.led.*")).unwrap();
        assert!(n.matches_event(&json!({"ev": "sent", "kind": "analog", "mcu": "in", "pipe": 2, "id": 20, "join": 3, "value": 2, "signal": "panel.led.vga_4"})));
        let row = tsv_row(&e);
        assert_eq!(row, "new.in_1_0d_a319\tin\t1\t0x0d\tanalog\t\t319\t\tuint\t\t\t\t\t\t\tguess\tseen 65336\t");
        assert_eq!(row.split('\t').count(), TSV_HEAD.split('\t').count());
        assert_eq!(serial_join(&json!({"ev": "serial", "key": "00ce"})), Some(206));
    }
}
