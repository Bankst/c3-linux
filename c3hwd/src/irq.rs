// SPDX-License-Identifier: GPL-2.0-or-later
//! The queue of an IR output port.
//!
//! A port plays a code until it gets the stop packet, like a held key, and
//! a new code that starts before the old one ends cuts it (the receiver
//! can then read a wrong code). So each port has a worker thread that
//! plays one code at a time:
//!
//! - press: play, stop, then wait until the shortest press has ended
//!   (the header and `min_repeat` repeats).
//! - hold: play and keep it playing until the next stop or code. The next
//!   code first stops the held one and waits for its end.
//!
//! The requests return at once. The worker logs a send error.

use crate::link::Link;
use crate::ports::{self, IrCode, IrTarget};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// Time after the computed end of a code, for the port and the receiver.
const MARGIN: Duration = Duration::from_millis(50);

pub enum Job {
    Play { code: IrCode, hold: bool },
    Stop,
}

/// Starts the worker of one port and gives the sender of its queue.
pub fn start(link: Arc<Link>, target: IrTarget) -> Sender<Job> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || worker(link, target, rx));
    tx
}

/// A held code: the earliest end of its shortest press, and one frame.
struct Held {
    min_end: Instant,
    frame: Duration,
}

fn worker(link: Arc<Link>, target: IrTarget, rx: Receiver<Job>) {
    let mut held: Option<Held> = None;
    for job in rx {
        let result = match job {
            Job::Play { code, hold } => {
                play(&link, target, &mut held, code, hold)
            }
            Job::Stop => stop(&link, target, &mut held),
        };
        if let Err(e) = result {
            eprintln!("c3hwd: IR port {}: {}", target.port + 1, e);
        }
    }
}

fn play(
    link: &Link,
    target: IrTarget,
    held: &mut Option<Held>,
    code: IrCode,
    hold: bool,
) -> Result<(), String> {
    if held.is_some() {
        stop(link, target, held)?;
    }
    link.send(ports::PIPE, &code.packet)?;
    let started = Instant::now();
    if hold {
        *held = Some(Held {
            min_end: started + code.min_time,
            frame: code.frame,
        });
        return Ok(());
    }
    link.send(ports::PIPE, &ports::ir_stop(target))?;
    sleep_until(started + code.min_time + MARGIN);
    Ok(())
}

/// Stops a held code and waits until the port has ended it: the current
/// frame, and at least the shortest press.
fn stop(link: &Link, target: IrTarget, held: &mut Option<Held>) -> Result<(), String> {
    let Some(h) = held.take() else {
        // Nothing held: a stop does no harm (for example after a restart).
        return link.send(ports::PIPE, &ports::ir_stop(target));
    };
    link.send(ports::PIPE, &ports::ir_stop(target))?;
    let frame_end = Instant::now() + h.frame;
    sleep_until(h.min_end.max(frame_end) + MARGIN);
    Ok(())
}

fn sleep_until(t: Instant) {
    let now = Instant::now();
    if t > now {
        thread::sleep(t - now);
    }
}
