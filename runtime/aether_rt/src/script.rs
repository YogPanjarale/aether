//! Simulation scripts (`--script <file>`): what happens to the board when,
//! and what the run must show (SPEC 11.2).
//!
//! ```text
//! # Battery behind a 1:2 divider, so 1.975 V at the pin is 3.95 V.
//! at 0 s        adc1.ch0 = 1.975 V
//! at 2 s        adc1.ch0 ramp to 1.6 V over 4 s
//! at 3 s        uart1 disconnect
//! at 4 s        uart1 reconnect
//! at 5 s        adc1 stuck for 300 ms
//! at 6 s        adc1 fail for 200 ms
//! at 6 s        uart2 send SetMode op_mode=Safe
//! expect by 7 s fault PowerFault.LowBattery
//! expect by 2 s frames 2
//! expect by 1 s log "downlink"
//! expect never  deadline_miss
//! expect never  fault SensorFault
//! ```
//!
//! The board's state is a function of time worked out from the events, so
//! nothing has to be scheduled: the ADC and UARTs ask when they're used.
//! A `send` happens once: the board collects the sends that are due each
//! time it hands the ground its bytes, and the ground sends them up.
//! The run reports faults, log lines and received packets here, and the
//! expectations are checked at the end.

use std::string::{String, ToString};
use std::vec::Vec;

use crate::abi::{PacketField, PacketType, Program};

/// What an event does.
#[derive(Clone, Debug, PartialEq)]
enum Action {
    /// `adc1.chN = v V`: the voltage at the pin.
    Set { ch: u8, volts: f64 },
    /// `adc1.chN ramp to v V over d`.
    Ramp { ch: u8, volts: f64, over: i64 },
    /// `adc1 stuck for d`: reads repeat the value from the start.
    Stuck { for_ns: i64 },
    /// `adc1 fail for d`: reads return `Timeout`.
    Fail { for_ns: i64 },
    /// `uartN disconnect` and `uartN reconnect`: index 0 or 1.
    Connect { uart: usize, up: bool },
    /// `uartN send Packet field=value …`: the ground sends a packet up.
    Send {
        uart: usize,
        packet: String,
        fields: Vec<(String, String)>,
    },
}

#[derive(Clone, Debug, PartialEq)]
struct Event {
    at: i64,
    action: Action,
}

/// What an expectation watches.
#[derive(Clone, Debug, PartialEq)]
enum What {
    /// A `TimingFault`.
    DeadlineMiss,
    /// A fault whose name starts with this (empty: any).
    Fault(String),
    /// A log line containing this.
    Log(String),
    /// At least this many packets received by the ground.
    Frames(u64),
}

#[derive(Clone, Debug, PartialEq)]
struct Check {
    line: usize,
    /// `None`: never. `Some(t)`: by `t`.
    by: Option<i64>,
    what: What,
    /// When it was first seen, and what was seen.
    seen: Option<(i64, String)>,
}

#[derive(Debug, Default)]
pub struct Script {
    events: Vec<Event>,
    checks: Vec<Check>,
    frames: u64,
    /// Events before this index have been looked at for sends.
    sent: usize,
    /// The sequence count of the packets it sends.
    seq: u16,
}

/// Parses `7 min 1 s`, `500 ms`, `10s`: number-unit pairs, added up.
pub fn parse_duration(s: &str) -> Option<i64> {
    let mut total = 0i64;
    let mut rest = s.trim();
    if rest.is_empty() {
        return None;
    }
    while !rest.is_empty() {
        let end = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(rest.len());
        let v: f64 = rest[..end].parse().ok()?;
        rest = rest[end..].trim_start();
        let unit_end = rest
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        let scale = match &rest[..unit_end] {
            "ns" => 1.0,
            "us" => 1e3,
            "ms" => 1e6,
            "s" => 1e9,
            "min" => 60e9,
            "h" => 3600e9,
            _ => return None,
        };
        total += (v * scale).round() as i64;
        rest = rest[unit_end..].trim_start();
    }
    Some(total)
}

/// Parses `1.975 V` or `1975 mV`.
fn parse_volts(s: &str) -> Option<f64> {
    let s = s.trim();
    if let Some(v) = s.strip_suffix("mV") {
        return Some(v.trim().parse::<f64>().ok()? / 1000.0);
    }
    s.strip_suffix('V')?.trim().parse().ok()
}

/// `adc1.chN`.
fn parse_channel(s: &str) -> Option<u8> {
    let ch: u8 = s.strip_prefix("adc1.ch")?.parse().ok()?;
    (ch < 19).then_some(ch)
}

fn parse_uart(s: &str) -> Option<usize> {
    match s {
        "uart1" => Some(0),
        "uart2" => Some(1),
        _ => None,
    }
}

impl Script {
    /// Parses a script. An error names the line and says what's wrong.
    pub fn parse(text: &str) -> Result<Script, String> {
        let mut script = Script::default();
        for (i, raw) in text.lines().enumerate() {
            let n = i + 1;
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let err = |why: &str| std::format!("line {n}: {why}: `{line}`");
            if let Some(rest) = line.strip_prefix("at ") {
                script
                    .events
                    .push(parse_event(rest).ok_or_else(|| err("not an event"))?);
            } else if let Some(rest) = line.strip_prefix("expect ") {
                let check = parse_expect(n, rest.trim()).ok_or_else(|| err("not an expectation"))?;
                script.checks.push(check);
            } else {
                return Err(err("a line starts with `at` or `expect`"));
            }
        }
        // Later events win, so keep them in time order (stable for ties).
        script.events.sort_by_key(|e| e.at);
        Ok(script)
    }

    /// The level at ADC channel `ch` at time `t`, in volts, if the script
    /// sets it. `None` leaves the board's default.
    fn level(&self, ch: u8, t: i64) -> Option<f64> {
        let mut level: Option<f64> = None;
        // An active ramp: from, to, start, end.
        let mut ramp: Option<(f64, f64, i64, i64)> = None;
        let at = |level: Option<f64>, ramp: Option<(f64, f64, i64, i64)>, t: i64| match ramp {
            Some((from, to, t0, t1)) if t < t1 => {
                Some(from + (to - from) * (t - t0) as f64 / (t1 - t0) as f64)
            }
            Some((_, to, _, _)) => Some(to),
            None => level,
        };
        for e in self.events.iter().take_while(|e| e.at <= t) {
            match e.action {
                Action::Set { ch: c, volts } if c == ch => {
                    level = Some(volts);
                    ramp = None;
                }
                Action::Ramp { ch: c, volts, over } if c == ch => {
                    let from = at(level, ramp, e.at).unwrap_or_else(|| crate::board::default_volts(ch));
                    ramp = Some((from, volts, e.at, e.at + over.max(1)));
                }
                _ => {}
            }
        }
        at(level, ramp, t)
    }

    /// The window an `adc1 stuck` or `adc1 fail` event covers `t` with,
    /// if any: its start, and whether it fails.
    fn adc_window(&self, t: i64) -> Option<(i64, bool)> {
        self.events.iter().rev().find_map(|e| match e.action {
            Action::Stuck { for_ns } if e.at <= t && t < e.at + for_ns => Some((e.at, false)),
            Action::Fail { for_ns } if e.at <= t && t < e.at + for_ns => Some((e.at, true)),
            _ => None,
        })
    }

    fn connected(&self, uart: usize, t: i64) -> bool {
        self.events
            .iter()
            .take_while(|e| e.at <= t)
            .filter_map(|e| match e.action {
                Action::Connect { uart: u, up } if u == uart => Some(up),
                _ => None,
            })
            .last()
            .unwrap_or(true)
    }

    /// The `send`s due by `now` that haven't happened: each one's link, its
    /// time and its bytes. One that can't be encoded is reported instead.
    fn sends(&mut self, now: i64, program: &Program) -> Vec<(usize, i64, Vec<u8>)> {
        let mut out = Vec::new();
        while let Some(e) = self.events.get(self.sent).filter(|e| e.at <= now) {
            self.sent += 1;
            let Action::Send { uart, packet, fields } = &e.action else {
                continue;
            };
            let (uart, at) = (*uart, e.at);
            let encoded = packet_type(program, packet)
                .ok_or_else(|| std::format!("the program declares no packet `{packet}`"))
                .and_then(|ty| encode(ty, fields, self.seq));
            match encoded {
                Ok(bytes) => {
                    self.seq = (self.seq + 1) & 0x3FFF;
                    out.push((uart, at, bytes));
                }
                Err(why) => crate::emit(&std::format!(
                    "[{}] ground {}: can't send {packet}: {why}",
                    show(at),
                    crate::board::UARTS[uart]
                )),
            }
        }
        out
    }

    fn see(&mut self, t: i64, matches: impl Fn(&What) -> bool, detail: &str) {
        for c in &mut self.checks {
            if c.seen.is_none() && matches(&c.what) {
                c.seen = Some((t, detail.to_string()));
            }
        }
    }

    /// Each expectation's result, as lines to print, and whether all were
    /// met.
    fn results(&self) -> (Vec<String>, bool) {
        let mut all = true;
        let mut out = Vec::new();
        for c in &self.checks {
            let (met, why) = match (c.by, &c.seen) {
                (None, None) => (true, String::new()),
                (None, Some((t, d))) => (false, std::format!("{d} at {}", show(*t))),
                (Some(by), Some((t, _))) if *t <= by => (true, std::format!(" at {}", show(*t))),
                (Some(by), _) => (false, std::format!("not seen by {}", show(by))),
            };
            all &= met;
            out.push(if met {
                std::format!("expect line {}: met{why}", c.line)
            } else {
                std::format!("expect line {}: failed: {why}", c.line)
            });
        }
        (out, all)
    }
}

fn show(t: i64) -> String {
    let mut line = crate::fmt::Line::new();
    crate::fmt::duration(&mut line, t);
    line.as_str().to_string()
}

/// `<time> <what>`: the time runs up to the first word that starts an
/// action.
fn parse_event(rest: &str) -> Option<Event> {
    let words: Vec<&str> = rest.split_whitespace().collect();
    let k = words
        .iter()
        .position(|w| w.starts_with("adc1") || w.starts_with("uart"))?;
    let at = parse_duration(&words[..k].join(" "))?;
    let action = match &words[k..] {
        [target, "=", v @ ..] => Action::Set {
            ch: parse_channel(target)?,
            volts: parse_volts(&v.join(" "))?,
        },
        [target, "ramp", "to", rest @ ..] => {
            let over = rest.iter().position(|w| *w == "over")?;
            Action::Ramp {
                ch: parse_channel(target)?,
                volts: parse_volts(&rest[..over].join(" "))?,
                over: parse_duration(&rest[over + 1..].join(" "))?,
            }
        }
        ["adc1", "stuck", "for", d @ ..] => Action::Stuck {
            for_ns: parse_duration(&d.join(" "))?,
        },
        ["adc1", "fail", "for", d @ ..] => Action::Fail {
            for_ns: parse_duration(&d.join(" "))?,
        },
        [uart, "disconnect"] => Action::Connect {
            uart: parse_uart(uart)?,
            up: false,
        },
        [uart, "reconnect"] => Action::Connect {
            uart: parse_uart(uart)?,
            up: true,
        },
        [uart, "send", packet, fields @ ..] => Action::Send {
            uart: parse_uart(uart)?,
            packet: packet.to_string(),
            fields: fields
                .iter()
                .map(|f| {
                    let (name, value) = f.split_once('=')?;
                    Some((name.to_string(), value.to_string()))
                })
                .collect::<Option<_>>()?,
        },
        _ => return None,
    };
    Some(Event { at, action })
}

/// `never <what>` or `by <time> <what>`.
fn parse_expect(line: usize, rest: &str) -> Option<Check> {
    let (by, what) = if let Some(w) = rest.strip_prefix("never") {
        (None, w.trim())
    } else {
        let rest = rest.strip_prefix("by ")?;
        let words: Vec<&str> = rest.split_whitespace().collect();
        let k = words
            .iter()
            .position(|w| matches!(*w, "deadline_miss" | "fault" | "log" | "frames"))?;
        let at = parse_duration(&words[..k].join(" "))?;
        let start = rest.find(words[k])?;
        (Some(at), rest[start..].trim())
    };
    let what = if what == "deadline_miss" {
        What::DeadlineMiss
    } else if what == "fault" {
        What::Fault(String::new())
    } else if let Some(name) = what.strip_prefix("fault ") {
        What::Fault(name.trim().to_string())
    } else if let Some(text) = what.strip_prefix("log ") {
        What::Log(text.trim().strip_prefix('"')?.strip_suffix('"')?.to_string())
    } else {
        let n = what.strip_prefix("frames ")?;
        What::Frames(n.trim().parse().ok()?)
    };
    Some(Check {
        line,
        by,
        what,
        seen: None,
    })
}

/// The program's packet named `name`.
fn packet_type<'a>(program: &'a Program, name: &str) -> Option<&'a PacketType> {
    if program.packet_count == 0 {
        return None;
    }
    let types = unsafe { core::slice::from_raw_parts(program.packets, program.packet_count as usize) };
    types.iter().find(|t| t.name.as_str() == name)
}

/// Encodes a packet as the compiler's `encode` does (SPEC 3.10), from
/// `field=value` pairs: a quantity in the unit the ground prints it in, an
/// enum by its variant's name, an integer as is.
fn encode(ty: &PacketType, given: &[(String, String)], seq: u16) -> Result<Vec<u8>, String> {
    let fields: &[PacketField] = if ty.field_count == 0 {
        &[]
    } else {
        unsafe { core::slice::from_raw_parts(ty.fields, ty.field_count as usize) }
    };
    let packet = ty.name.as_str();
    if let Some((name, _)) = given
        .iter()
        .find(|(n, _)| !fields.iter().any(|f| f.name.as_str() == n))
    {
        return Err(std::format!("`{packet}` has no field `{name}`"));
    }
    let mut data = Vec::new();
    for f in fields {
        let name = f.name.as_str();
        let Some((_, v)) = given.iter().find(|(n, _)| n == name) else {
            return Err(std::format!("no value for `{name}`"));
        };
        let bad = || std::format!("`{v}` isn't a value for `{name}`");
        let raw: i128 = if f.per != 0.0 {
            let x: f64 = v.parse().map_err(|_| bad())?;
            (x / f.per).round_ties_even() as i128
        } else if f.name_count > 0 {
            let count = f.name_count as usize;
            let names = unsafe { core::slice::from_raw_parts(f.names, count) };
            let values = unsafe { core::slice::from_raw_parts(f.values, count) };
            let i = names.iter().position(|n| n.as_str() == v).ok_or_else(bad)?;
            i128::from(values[i])
        } else {
            v.parse().map_err(|_| bad())?
        };
        let bits = u32::from(f.bits);
        let (lo, hi) = if f.signed == 1 {
            (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1)
        } else {
            (0, (1i128 << bits) - 1)
        };
        if raw < lo || raw > hi {
            return Err(std::format!("`{v}` doesn't fit `{name}`"));
        }
        let bytes = (raw as u64).to_be_bytes();
        data.extend_from_slice(&bytes[8 - bits as usize / 8..]);
    }
    let apid = ty.apid as u16 & 0x07FF;
    let mut p = Vec::with_capacity(data.len() + 8);
    p.extend_from_slice(&((u16::from(ty.telecommand) << 12) | apid).to_be_bytes());
    p.extend_from_slice(&(0xC000 | (seq & 0x3FFF)).to_be_bytes());
    p.extend_from_slice(&(data.len() as u16 + 1).to_be_bytes());
    p.extend_from_slice(&data);
    let crc = crate::ccsds::crc16(&p);
    p.extend_from_slice(&crc.to_be_bytes());
    Ok(p)
}

// ---- the running script --------------------------------------------------

struct Shared(core::cell::UnsafeCell<Option<Script>>);
// Only the thread holding the scheduler's baton touches it.
unsafe impl Sync for Shared {}
static SCRIPT: Shared = Shared(core::cell::UnsafeCell::new(None));

#[allow(clippy::mut_from_ref)]
fn script() -> Option<&'static mut Script> {
    unsafe { (*SCRIPT.0.get()).as_mut() }
}

pub fn install(s: Script) {
    unsafe { *SCRIPT.0.get() = Some(s) };
}

/// The ADC channel's level at `t`, if a script sets it.
pub fn adc_level(ch: u8, t: i64) -> Option<f64> {
    script()?.level(ch, t)
}

/// An `adc1 stuck` or `adc1 fail` window covering `t`: its start, and
/// whether reads fail.
pub fn adc_window(t: i64) -> Option<(i64, bool)> {
    script()?.adc_window(t)
}

pub fn connected(uart: usize, t: i64) -> bool {
    script().is_none_or(|s| s.connected(uart, t))
}

/// The `send`s due by `now`: each one's link, time and bytes.
pub fn sends(now: i64, program: &Program) -> Vec<(usize, i64, Vec<u8>)> {
    script().map(|s| s.sends(now, program)).unwrap_or_default()
}

/// A fault, by its printed name (`TimingFault`, `SensorFault.Stuck`).
pub fn fault(t: i64, name: &str) {
    if let Some(s) = script() {
        let detail = name.to_string();
        s.see(
            t,
            |w| match w {
                What::DeadlineMiss => name == "TimingFault",
                What::Fault(prefix) => name.starts_with(prefix.as_str()),
                _ => false,
            },
            &detail,
        );
    }
}

/// A log line, as printed.
pub fn log(t: i64, line: &str) {
    if let Some(s) = script() {
        s.see(
            t,
            |w| matches!(w, What::Log(text) if line.contains(text.as_str())),
            "a log line",
        );
    }
}

/// A packet the ground side received.
pub fn frame(t: i64) {
    if let Some(s) = script() {
        s.frames += 1;
        let n = s.frames;
        s.see(t, |w| matches!(w, What::Frames(k) if n >= *k), "frames");
    }
}

/// Prints each expectation's result. Returns whether all were met.
pub fn finish() -> bool {
    let Some(s) = script() else { return true };
    let (lines, all) = s.results();
    for l in lines {
        crate::emit(&l);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_parse() {
        assert_eq!(parse_duration("7 min 1 s"), Some(421_000_000_000));
        assert_eq!(parse_duration("10s"), Some(10_000_000_000));
        assert_eq!(parse_duration("2 fortnights"), None);
        let s = Script::parse(
            "# comment\nat 2 s adc1.ch0 ramp to 1.6 V over 4 s\nat 0 s adc1.ch0 = 1975 mV\nat 1 s uart1 disconnect\nexpect by 7 min 1 s fault PowerFault.LowBattery\nexpect never deadline_miss\nexpect by 1 s log \"a b\"\n",
        )
        .unwrap();
        assert_eq!(s.events[0].action, Action::Set { ch: 0, volts: 1.975 });
        assert_eq!(s.checks.len(), 3);
        assert_eq!(s.checks[0].by, Some(421_000_000_000));
        assert_eq!(s.checks[2].what, What::Log("a b".into()));
        // Ramps start from the level at their start.
        assert_eq!(s.level(0, 0), Some(1.975));
        assert!((s.level(0, 4_000_000_000).unwrap() - (1.975 + (1.6 - 1.975) / 2.0)).abs() < 1e-9);
        assert_eq!(s.level(0, 9_000_000_000), Some(1.6));
        assert_eq!(s.level(1, 9_000_000_000), None);
        assert!(s.connected(0, 999_999_999));
        let send = Script::parse("at 3 s uart2 send SetMode op_mode=Safe count=2\n").unwrap();
        assert_eq!(
            send.events[0].action,
            Action::Send {
                uart: 1,
                packet: "SetMode".into(),
                fields: std::vec![("op_mode".into(), "Safe".into()), ("count".into(), "2".into())],
            }
        );
        assert!(Script::parse("at 3 s uart2 send SetMode Safe\n").is_err());
        assert!(!s.connected(0, 1_000_000_000));
        assert!(s.connected(1, 2_000_000_000));
        let e = Script::parse("at 1 s adc1.ch0 = lots").unwrap_err();
        assert_eq!(e, "line 1: not an event: `at 1 s adc1.ch0 = lots`");
    }

    #[test]
    fn expectations_report() {
        let mut s =
            Script::parse("expect by 1 s frames 2\nexpect never deadline_miss\nexpect by 2 s fault Power")
                .unwrap();
        s.frames = 1;
        s.see(500, |w| matches!(w, What::Frames(k) if 2 >= *k), "frames");
        s.see(3_000_000_000, |w| matches!(w, What::DeadlineMiss), "TimingFault");
        let (lines, all) = s.results();
        assert!(!all);
        assert_eq!(
            lines,
            [
                "expect line 1: met at 500 ns",
                "expect line 2: failed: TimingFault at 3 s",
                "expect line 3: failed: not seen by 2 s",
            ]
        );
    }
}
