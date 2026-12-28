//! The update check: when one is due, the worker thread and the wait after
//! a wake.

use super::*;

impl Source {
    /// Checks discover a release. Downloads go straight to the agreed tag
    /// even if a newer release has appeared since the last check.
    pub(super) fn fetch_with(
        &self,
        app: &Version,
        requested: Option<&Version>,
        mut get: impl FnMut(&str, u64) -> Result<Vec<u8>, CheckError>,
    ) -> Result<SignedRelease, CheckError> {
        if !self.enabled {
            return Err(CheckError::Release(verso_update::Error::Manifest(
                "Updates are disabled in Verso Redesign development builds.".into(),
            )));
        }
        if self.keys.is_empty() {
            return Err(CheckError::Release(verso_update::Error::NoKeys));
        }
        let channel = github::Channel::for_build(app);
        let (url, expected) = if let Some(direct) = &self.direct {
            (direct.clone(), None)
        } else {
            let version = match requested {
                Some(version) if channel.accepts(version) => version.clone(),
                Some(_) => return Err(CheckError::NoPublishedRelease),
                None => github::latest(channel, PLATFORM, &mut get)?.ok_or(CheckError::NoPublishedRelease)?,
            };
            (github::manifest_url(&version), Some(version))
        };
        let bytes = get(&url, MAX_MANIFEST_BYTES as u64)?;
        let signature = get(&format!("{url}.minisig"), MAX_SIGNATURE_BYTES as u64)?;
        let signature =
            String::from_utf8(signature).map_err(|_| CheckError::Release(verso_update::Error::BadSignatureFile))?;
        let keys: Vec<&str> = self.keys.iter().map(String::as_str).collect();
        let manifest = SignedRelease::verify(bytes, signature, &keys, PLATFORM).map_err(CheckError::Release)?;
        if let Some(version) = expected
            && manifest.manifest().version != version
        {
            return Err(CheckError::Release(verso_update::Error::Manifest(
                "The manifest does not match the selected GitHub release.".into(),
            )));
        }
        Ok(manifest)
    }
}

impl Updates {
    pub(super) fn fetch_release(
        &self,
        requested: Option<&Version>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<SignedRelease, CheckError> {
        let client = Client::new(self.timeouts.connect, self.timeouts.total, self.source.https_only());
        self.source.fetch_with(&self.app, requested, |url, limit| {
            if cancelled() {
                return Err(CheckError::Fetch(FetchError::Other("cancelled".into())));
            }
            Ok(client.get(url, limit)?)
        })
    }

    /// "Check for updates" in Settings: checks now, in the background.
    pub fn check_now(self: &Arc<Self>, waker: &Waker) {
        if self.begin(true) {
            self.spawn(waker, false);
        }
    }

    /// At startup, once the first frame is on screen: checks in the
    /// background if one is due (see `check::auto_check_due`), this isn't
    /// a development install and Wi-Fi is already connected. In Automatic
    /// Wi-Fi mode a daily check turns Wi-Fi on for itself, unless the
    /// battery is low (`battery`: the platform's reading). Quiet on
    /// failure; the error shows in Settings.
    pub fn check_on_start(self: &Arc<Self>, waker: &Waker, battery: Option<Battery>) {
        let daily = self.may_turn_on(battery);
        if self.begin(false) {
            self.spawn(waker, daily);
        }
    }

    /// Wi-Fi joined a network for something else (Automatic mode): checks
    /// over it if one is due.
    pub fn check_on_connect(self: &Arc<Self>, waker: &Waker) {
        if self.begin(false) {
            self.spawn(waker, false);
        }
    }

    /// Whether an automatic check may turn Wi-Fi on: Automatic Wi-Fi mode,
    /// and the battery charging or at [`download::MIN_BATTERY`] (unknown
    /// counts as enough, like downloads).
    pub(super) fn may_turn_on(&self, battery: Option<Battery>) -> bool {
        let charged = battery.is_none_or(|b| b.charging || b.percent >= download::MIN_BATTERY);
        charged && self.auto_wifi().is_some()
    }

    /// After the Kindle wakes: like `check_on_start`, but a due check waits
    /// a while for Wi-Fi to reconnect. Waking again restarts that wait. In
    /// Automatic Wi-Fi mode the sleep turned Wi-Fi off, so there's nothing to
    /// wait for: the same as `check_on_start`.
    pub fn check_on_wake(self: &Arc<Self>, waker: &Waker, battery: Option<Battery>) {
        if self.auto_wifi().is_some() {
            return self.check_on_start(waker, battery);
        }
        if !self.begin_wake() {
            return;
        }
        let this = self.clone();
        let waker = waker.clone();
        let spawned = std::thread::Builder::new().name("update-wake".into()).spawn(move || this.run_after_wake(&waker));
        if let Err(e) = spawned {
            log::error!("starting the update check after a wake: {e}");
            self.inner.lock_unpoisoned().wake_until = None;
        }
    }

    /// Starts or restarts the wait; true when a thread should start.
    pub(super) fn begin_wake(&self) -> bool {
        if !self.source.enabled {
            return false;
        }
        let until = Instant::now() + self.timeouts.wake_window;
        let mut inner = self.inner.lock_unpoisoned();
        inner.wake_until.replace(until).is_none()
    }

    /// The job of the thread `check_on_wake` starts. It isn't the worker
    /// while it waits, so Settings can check and downloads can start.
    pub(super) fn run_after_wake(&self, waker: &Waker) {
        loop {
            let now = (self.device.clock)();
            let until = {
                let mut inner = self.lock();
                let until = inner.wake_until.filter(|until| Instant::now() < *until);
                if until.is_none() || !inner.auto_due(now) {
                    inner.wake_until = None;
                    return;
                }
                until
            };
            // Wait first: an address kept from before the sleep may be stale.
            std::thread::sleep(self.timeouts.wake_poll);
            match self.wifi_ready() {
                Ok(()) if self.begin(false) => {
                    self.run(until, false);
                    waker.wake();
                }
                Err(CheckError::WifiOff) => {
                    self.lock().wake_until = None;
                    return;
                }
                _ => {}
            }
        }
    }

    /// Records the request; true when a worker should start.
    pub(super) fn begin(&self, manual: bool) -> bool {
        if !self.source.enabled {
            return false;
        }
        let mut inner = self.inner.lock_unpoisoned();
        if inner.downloading {
            // The download fetches the release again anyway.
            return false;
        }
        if manual {
            inner.manual = true;
            inner.problem = None;
            // Shown at once, before the worker has even started.
            inner.checking = true;
            self.bump();
        }
        !std::mem::replace(&mut inner.running, true)
    }

    fn spawn(self: &Arc<Self>, waker: &Waker, daily: bool) {
        let this = self.clone();
        let waker = waker.clone();
        let spawned = std::thread::Builder::new().name("update-check".into()).spawn(move || {
            this.run(None, daily);
            waker.wake();
        });
        if let Err(e) = spawned {
            log::error!("starting the update check: {e}");
            let mut inner = self.inner.lock_unpoisoned();
            (inner.running, inner.manual, inner.checking) = (false, false, false);
            self.bump();
        }
    }

    /// The worker's job. Returns whether a check actually ran. Every exit
    /// bumps `revision` and wakes the loop, so a waiting update download can
    /// start even when an automatic check was not due. Until `retry_until`
    /// an automatic check that got no answer isn't recorded, so the caller
    /// can try again. `daily`: an automatic check may turn Wi-Fi on if the
    /// daily one is due (see `may_turn_on`).
    pub(super) fn run(&self, retry_until: Option<Instant>, daily: bool) -> bool {
        let now = (self.device.clock)();
        let reach = {
            let mut inner = self.lock_read();
            // Checking from the default state would offer skipped versions
            // and drop the replay guard; an automatic check isn't due anyway
            // (`auto_due` reads an unknown install as a development one).
            if inner.unread() {
                inner.problem = inner.manual.then_some(CheckError::Unread);
                (inner.running, inner.manual, inner.checking) = (false, false, false);
                self.bump();
                log::info!("update check: skipped, its files couldn't be read");
                return false;
            }
            if !inner.manual && !inner.auto_due(now) {
                inner.running = false;
                self.bump();
                log::debug!("update check: not due");
                return false;
            }
            if inner.manual {
                Reach::TurnOn
            } else if daily && inner.daily_due(now) {
                // Saved first: a sleep or a crash while waiting counts too.
                inner.state.woke_wifi = Some(now);
                self.save(inner);
                Reach::TurnOn
            } else {
                Reach::Connected
            }
        };
        let started = Instant::now();
        // Kept until the check is done.
        let mut hold = self.reach(reach, "an update check", &|| false);
        let mut manual = self.inner.lock_unpoisoned().manual;
        // Settings asked meanwhile: that check turns Wi-Fi on.
        if manual && reach == Reach::Connected && hold.as_ref().is_err_and(CheckError::before_network) {
            hold = self.reach(Reach::TurnOn, "an update check", &|| false);
        }
        let result = hold.as_ref().map(|_| ()).map_err(Clone::clone);
        let result = result.and_then(|()| {
            if !manual {
                let mut inner = self.inner.lock_unpoisoned();
                inner.checking = true;
                self.bump();
            }
            let release = self.fetch_release(None, &|| false)?;
            let ready = self.app_admission_ready(&release);
            let installed = state::read_installed(&self.paths.installed()).map_err(|_| CheckError::Unread)?;
            Ok((release, ready, installed))
        });
        let mut inner = self.lock();
        manual |= inner.manual;
        let save = match result {
            Err(e)
                if e.before_network()
                    || !manual
                        && e.no_answer()
                        && retry_until.is_some_and(|t| Instant::now() + self.timeouts.wake_poll < t) =>
            {
                log::info!("update check: skipped, {e:?}");
                // Only someone who asked hears about Wi-Fi.
                inner.problem = manual.then_some(e);
                false
            }
            Err(e) => {
                log::warn!("update check failed after {:?}: {e:?}", started.elapsed());
                inner.state.record_failure(e.plain(), now);
                true
            }
            Ok((release, ready, installed)) => {
                inner.installed = Some(installed);
                let manifest = release.manifest();
                let outcome = inner.record_release(manifest, ready, &self.app, now);
                log::info!("update check: release {} after {:?}: {outcome:?}", manifest.version, started.elapsed());
                true
            }
        };
        (inner.running, inner.manual, inner.checking) = (false, false, false);
        self.bump();
        if save {
            self.save(inner);
        }
        true
    }
}

impl Updates {
    /// Read potentially large receipts outside the UI state lock.
    pub(super) fn app_admission_ready(&self, release: &SignedRelease) -> bool {
        (!cfg!(feature = "kindle") || matches_bootstrap(release.manifest()))
            && release.can_retain(&self.paths.root).is_ok()
    }
}

impl Inner {
    /// Checks and downloads must reach the same decision about a verified release.
    pub(super) fn record_release(
        &mut self,
        manifest: &Manifest,
        app_ready: bool,
        app: &Version,
        now: u64,
    ) -> Result<Outcome, Refusal> {
        let installed = self.installed.as_ref().and_then(Option::as_ref);
        let outcome = check::evaluate(manifest, installed, app, self.state.newest_seen.as_ref()).and_then(|outcome| {
            if let Outcome::Available(offer) = &outcome
                && offer.components.iter().any(|id| id == check::APP)
                && !app_ready
            {
                return Err(Refusal::ManualInstall);
            }
            Ok(outcome)
        });
        match &outcome {
            Ok(result) => {
                self.state.record_success(manifest, result.clone(), installed.map_or(app, |i| &i.version), now)
            }
            Err(reason) => {
                let text = CheckError::Refused(reason.clone()).plain();
                if matches!(reason, Refusal::Stale { .. }) {
                    self.state.record_failure(text, now);
                } else {
                    self.state.record_blocked(manifest, text, now);
                }
            }
        }
        outcome
    }
}

// This hint can only suppress an offer. The launcher independently
// authenticates the image and its signed receipt before any execution.
fn matches_bootstrap(manifest: &Manifest) -> bool {
    std::env::var("VERSO_REDESIGN_BOOTSTRAP").ok().is_some_and(|pair| {
        pair.split_once(':')
            .is_some_and(|(launcher, verifier)| admission::targets_bootstrap(manifest, launcher, verifier))
    })
}
