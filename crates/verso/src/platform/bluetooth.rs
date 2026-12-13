//! On-demand Bluetooth control. Amazon's `btfd` owns pairing and reconnects
//! remembered devices by itself after enabling; Verso only reads and changes
//! whether the radio is on.

use anyhow::Result;

/// Whether this platform supports the native queued shutdown/reversal contract.
/// Kobo has no native Bluetooth adapter; the desktop adapter is simulated.
pub fn reversible_shutdown() -> bool {
    !cfg!(feature = "kobo")
}

/// Fence a pending airplane-mode restoration as soon as a new user intent is
/// accepted, including an intent queued behind another Bluetooth operation.
pub fn invalidate_restore() {
    #[cfg(feature = "kindle")]
    imp::invalidate_restore();
}

/// Whether Bluetooth is on. None on a device without it, or when it can't be
/// read. One `lipc` call on the Kindle, so call it off the UI thread.
pub fn enabled() -> Option<bool> {
    imp::enabled()
}

/// Whether Bluetooth is on and not on its way off: it still reads as on while
/// the firmware has a switch off queued.
#[cfg(feature = "kindle")]
pub fn staying_on() -> bool {
    imp::staying_on()
}

/// Turns Bluetooth back on after an airplane-mode switch took it down;
/// `asked` is called once the switch on was sent or a newer intent superseded it.
#[cfg(feature = "kindle")]
pub fn bring_back(asked: &dyn Fn()) -> Result<()> {
    imp::bring_back(asked)
}

/// Turns Bluetooth on or off and waits until the device reports it, which
/// can take tens of seconds.
pub fn set_enabled(on: bool) -> Result<()> {
    imp::set_enabled(on)
}

#[cfg(any(feature = "kindle", test))]
#[derive(Default)]
struct Intent {
    generation: u64,
    turning_off: bool,
    restore: Option<u64>,
}

#[cfg(any(feature = "kindle", test))]
impl Intent {
    const fn new() -> Self {
        Self { generation: 0, turning_off: false, restore: None }
    }

    fn supersede(&mut self) -> u64 {
        self.generation += 1;
        self.restore = None;
        self.generation
    }

    fn reserve_restore(&mut self, generation: u64, confirmed_on: bool) -> bool {
        let restore = confirmed_on && !self.turning_off && generation == self.generation;
        if restore {
            self.restore = Some(generation);
        }
        restore
    }

    fn current(&self, generation: u64) -> bool {
        self.generation == generation
    }
}

#[cfg(feature = "kindle")]
mod imp {
    use super::Intent;
    use crate::lock::MutexExt;
    use anyhow::{Context, Result, ensure};
    use std::process::Command;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    const SERVICE: &str = "com.lab126.btfd";
    /// `btfd` queues switches: one sent right after turning on waits for its
    /// reconnect attempt, about 20 s with nothing paired (measured).
    const SETTLE_TIMEOUT: Duration = Duration::from_secs(30);

    /// How long to wait before reading `BTstate` again (a `lipc-get-prop`
    /// fork), `waited` into a wait: quick at first, where airplane mode takes
    /// Bluetooth down (about a second), slower through `btfd`'s long switches.
    fn settle_poll(waited: Duration) -> Duration {
        Duration::from_millis(match waited.as_secs() {
            0..2 => 250,
            2..10 => 500,
            _ => 1000,
        })
    }

    // Intent publication on the UI thread is atomic and never waits on lipc.
    // Worker dispatch is serialized; a newer accepted request fences restores
    // before dispatch and queues its hardware command after any earlier command.
    static INTENT: Mutex<Intent> = Mutex::new(Intent::new());
    static GENERATION: AtomicU64 = AtomicU64::new(0);
    static DISPATCH: Mutex<()> = Mutex::new(());

    pub fn invalidate_restore() {
        GENERATION.fetch_add(1, Ordering::SeqCst);
    }

    pub fn staying_on() -> bool {
        let generation = GENERATION.load(Ordering::SeqCst);
        let on = enabled() == Some(true);
        let mut intent = INTENT.lock_unpoisoned();
        if GENERATION.load(Ordering::SeqCst) != generation {
            return false;
        }
        intent.reserve_restore(generation, on)
    }

    pub fn enabled() -> Option<bool> {
        let output = Command::new("lipc-get-prop").args(["-i", SERVICE, "BTstate"]).output().ok()?;
        if !output.status.success() {
            return None;
        }
        // 0 is off; 1 is on (measured). Anything higher counts as on.
        let state: u32 = std::str::from_utf8(output.stdout.trim_ascii()).ok()?.parse().ok()?;
        Some(state != 0)
    }

    pub fn bring_back(asked: &dyn Fn()) -> Result<()> {
        let Some(generation) = INTENT.lock_unpoisoned().restore else {
            asked();
            return Ok(());
        };
        // Airplane mode's delayed Off must settle before requesting On, but a
        // newer independent intent invalidates this restoration immediately.
        let start = Instant::now();
        while enabled() == Some(true) && start.elapsed() < SETTLE_TIMEOUT {
            if GENERATION.load(Ordering::SeqCst) != generation {
                asked();
                return Ok(());
            }
            std::thread::sleep(settle_poll(start.elapsed()));
        }
        switch(true, generation, asked, true)
    }

    pub fn set_enabled(on: bool) -> Result<()> {
        let generation = {
            let mut intent = INTENT.lock_unpoisoned();
            let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
            intent.supersede();
            intent.generation = generation;
            intent.turning_off = !on;
            generation
        };
        let result = switch(on, generation, &|| {}, false);
        let mut intent = INTENT.lock_unpoisoned();
        if intent.current(generation) {
            intent.turning_off = false;
        }
        result
    }

    /// Dispatch under the worker-only serialization lock. Intent publication
    /// remains nonblocking; hardware settling never owns the dispatch lock.
    fn switch(on: bool, generation: u64, asked: &dyn Fn(), restoring: bool) -> Result<()> {
        {
            let _dispatch = DISPATCH.lock_unpoisoned();
            if GENERATION.load(Ordering::SeqCst) != generation {
                asked();
                return Ok(());
            }
            let value = if on { "1:1" } else { "0:1" };
            let output = Command::new("lipc-set-prop")
                .args([SERVICE, "BTenable", value])
                .output()
                .context("switching Bluetooth")?;
            ensure!(output.status.success(), "couldn't set {SERVICE} BTenable");
            asked();
        }
        let start = Instant::now();
        while enabled() != Some(on) {
            if restoring && GENERATION.load(Ordering::SeqCst) != generation {
                return Ok(());
            }
            ensure!(start.elapsed() < SETTLE_TIMEOUT, "Bluetooth didn't switch within {SETTLE_TIMEOUT:?}");
            std::thread::sleep(settle_poll(start.elapsed()));
        }
        Ok(())
    }
}

/// The simulated device has Bluetooth, off until switched.
#[cfg(not(any(feature = "kindle", feature = "kobo")))]
mod imp {
    use anyhow::Result;
    use std::sync::atomic::{AtomicBool, Ordering};

    static ENABLED: AtomicBool = AtomicBool::new(false);

    pub fn enabled() -> Option<bool> {
        Some(ENABLED.load(Ordering::Relaxed))
    }

    pub fn set_enabled(on: bool) -> Result<()> {
        ENABLED.store(on, Ordering::Relaxed);
        Ok(())
    }
}

/// No native Kobo Bluetooth driver is implemented. A failed first read on a
/// supported platform remains Unknown; this platform capability is unavailable.
#[cfg(all(feature = "kobo", not(feature = "kindle")))]
mod imp {
    pub fn enabled() -> Option<bool> {
        None
    }

    pub fn set_enabled(_on: bool) -> anyhow::Result<()> {
        anyhow::bail!("Bluetooth is unavailable on this platform")
    }
}

#[cfg(test)]
mod tests {
    use super::Intent;

    #[test]
    fn airplane_restore_is_fenced_by_new_intent_and_stale_readings() {
        let mut intent = Intent::new();
        let original = intent.generation;
        assert!(intent.reserve_restore(original, true));
        assert_eq!(intent.restore, Some(original));
        let newer = intent.supersede();
        intent.turning_off = true;
        assert!(!intent.current(original), "old restore cannot dispatch");
        assert_eq!(intent.restore, None);
        assert!(!intent.reserve_restore(newer, true), "queued Off must not be undone");
        intent.turning_off = false;
        assert!(!intent.reserve_restore(original, true), "pre-intent hardware reading is stale");
        assert!(intent.reserve_restore(newer, true), "later actual On can be preserved");
        assert!(!intent.reserve_restore(newer, false), "Off is never restored spuriously");
    }
}
