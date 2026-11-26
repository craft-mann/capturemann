//! One heavy audio step at a time (A1): a transcript piece or a speaker window is run while holding
//! this gate, so the two jobs of a recording never run at full size together. Jobs take turns, one
//! step each in the order they ask (first come, first served), so neither waits for the whole of the
//! other; each step holds at most one window of samples. A job that waits can be cancelled, and
//! while it waits its progress callback is called about every 200 ms with the thread's
//! [`is_waiting`] set, so the job can say so.
//!
//! `CM_AUDIO_JOBS=N` (default 1) lets N steps run together, for measuring the cost of the gate.

use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

use cm_core::CmError;

struct State {
    running: usize,
    next: u64,
    queue: VecDeque<u64>,
}

struct Gate {
    state: Mutex<State>,
    turn: Condvar,
    limit: usize,
}

fn gate() -> &'static Gate {
    static GATE: OnceLock<Gate> = OnceLock::new();
    GATE.get_or_init(|| Gate {
        state: Mutex::new(State {
            running: 0,
            next: 0,
            queue: VecDeque::new(),
        }),
        turn: Condvar::new(),
        limit: std::env::var("CM_AUDIO_JOBS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|n| *n >= 1)
            .unwrap_or(1),
    })
}

thread_local! {
    static WAITING: Cell<bool> = const { Cell::new(false) };
}

/// Whether the progress call just made on this thread came from waiting for the other job's step.
pub fn is_waiting() -> bool {
    WAITING.with(Cell::get)
}

/// Holds the gate until dropped.
pub struct Step(());

impl Drop for Step {
    fn drop(&mut self) {
        let g = gate();
        let mut s = g.state.lock().unwrap_or_else(|e| e.into_inner());
        s.running -= 1;
        g.turn.notify_all();
    }
}

/// Waits for a turn. `keep_going` is called while waiting (about every 200 ms); `false` gives up
/// with the cancelled error.
pub fn step(keep_going: &mut dyn FnMut() -> bool) -> Result<Step, CmError> {
    let g = gate();
    let mut s = g.state.lock().unwrap_or_else(|e| e.into_inner());
    let ticket = s.next;
    s.next += 1;
    s.queue.push_back(ticket);
    loop {
        if s.running < g.limit && s.queue.front() == Some(&ticket) {
            s.queue.pop_front();
            s.running += 1;
            WAITING.with(|w| w.set(false));
            g.turn.notify_all();
            return Ok(Step(()));
        }
        let (guard, _) = g
            .turn
            .wait_timeout(s, Duration::from_millis(200))
            .unwrap_or_else(|e| e.into_inner());
        s = guard;
        if s.running < g.limit && s.queue.front() == Some(&ticket) {
            continue;
        }
        drop(s);
        WAITING.with(|w| w.set(true));
        let go = keep_going();
        s = g.state.lock().unwrap_or_else(|e| e.into_inner());
        if !go {
            s.queue.retain(|t| *t != ticket);
            WAITING.with(|w| w.set(false));
            g.turn.notify_all();
            return Err(crate::transcribe::cancelled());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    /// With the default limit of one, steps of two threads never overlap and both finish.
    #[test]
    fn steps_never_overlap_and_take_turns() {
        if gate().limit != 1 {
            return;
        }
        let inside = Arc::new(AtomicUsize::new(0));
        let order = Arc::new(Mutex::new(Vec::new()));
        let mut hs = Vec::new();
        for who in 0..2usize {
            let (inside, order) = (inside.clone(), order.clone());
            hs.push(std::thread::spawn(move || {
                for _ in 0..4 {
                    let _s = step(&mut || true).unwrap();
                    assert_eq!(
                        inside.fetch_add(1, Ordering::SeqCst),
                        0,
                        "two steps at once"
                    );
                    order.lock().unwrap().push(who);
                    std::thread::sleep(Duration::from_millis(30));
                    inside.fetch_sub(1, Ordering::SeqCst);
                }
            }));
        }
        for h in hs {
            h.join().unwrap();
        }
        let o = order.lock().unwrap().clone();
        assert_eq!(o.len(), 8);
        // Neither thread ran all its steps before the other started.
        assert!(o[..4].contains(&0) && o[..4].contains(&1), "{o:?}");
    }

    /// A waiting job can be cancelled and the gate is left usable.
    #[test]
    fn a_waiter_can_be_cancelled() {
        if gate().limit != 1 {
            return;
        }
        let held = step(&mut || true).unwrap();
        let h = std::thread::spawn(|| {
            let mut calls = 0;
            let r = step(&mut || {
                calls += 1;
                assert!(is_waiting());
                calls < 3
            });
            assert!(crate::transcribe::is_cancelled(&r.err().unwrap()));
            assert!(!is_waiting());
        });
        h.join().unwrap();
        drop(held);
        drop(step(&mut || true).unwrap());
    }
}
