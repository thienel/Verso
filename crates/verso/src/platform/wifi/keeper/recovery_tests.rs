//! Deterministic tests of the production Core, never a second state machine.
use super::*;

fn active(now: Instant) -> (Core, u64) {
    let mut c = Core::new(true);
    c.apply((Some(true), Some(Link::Connected)), now);
    let hold = c.hold();
    (c, hold)
}
fn off(c: &mut Core, now: Instant) {
    c.apply((Some(false), Some(Link::Off)), now);
}
fn recover(c: &mut Core, now: Instant, link: Link) {
    assert_eq!(c.target(now), Some(true));
    let asked = c.begin(true);
    c.finish(true, &Ok(()), (Some(true), Some(link)), asked, now);
}

#[test]
fn one_recovery_per_incident_survives_duplicate_off_oscillation_and_overlapping_demands() {
    let t = Instant::now();
    let (mut c, old) = active(t);
    off(&mut c, t);
    for _ in 0..8 {
        off(&mut c, t);
        assert_eq!(c.target(t), Some(true));
    }
    recover(&mut c, t, Link::Connected);
    assert!(matches!(c.recovery_notice.take(), Some(RecoveryNotice::Revalidate { .. })));
    let overlap = c.hold();
    c.apply((None, None), t); // Unknown is neither Off nor an allowance reset.
    c.apply((Some(true), Some(Link::Connected)), t);
    off(&mut c, t);
    let Some(RecoveryNotice::Cleanup { operation }) = c.recovery_notice.take() else {
        panic!("cleanup required");
    };
    assert!(!c.current(old) && !c.current(overlap));
    assert_eq!(c.target(t), None);
    c.complete_recovery_cleanup(operation, None);
    for _ in 0..8 {
        off(&mut c, t);
        assert_eq!(c.target(t), None);
    }
    // Even a failed incident permits a genuinely fresh foreground activation.
    let fresh = c.hold();
    recover(&mut c, t, Link::Connected);
    off(&mut c, t);
    assert_eq!(c.target(t), None, "fresh activation does not replenish the incident allowance");
    for id in [old, overlap, fresh] {
        c.release(id, t);
    }
    c.tidy(t);
    assert!(c.recovery.is_none(), "reset requires actual demand/request quiescence");
    let next = c.hold();
    recover(&mut c, t, Link::Connected);
    off(&mut c, t);
    assert!(c.recovering());
    c.release(next, t);
}

#[test]
fn failed_recovery_invalidates_before_cleanup_and_does_not_dispatch_radio_off() {
    let t = Instant::now();
    let (mut c, hold) = active(t);
    c.operations.insert(hold, c.epoch);
    off(&mut c, t);
    let asked = c.begin(true);
    c.finish(true, &Err(anyhow::anyhow!("firmware refused")), (Some(false), Some(Link::Off)), asked, t);
    assert!(!c.current(hold));
    assert!(!c.operations.is_empty(), "cancellation requested is not socket quiescence");
    let Some(RecoveryNotice::Cleanup { operation }) = c.recovery_notice.take() else { panic!() };
    assert!(c.cleanup_only);
    assert_eq!(c.target(t), None);
    c.complete_recovery_cleanup(operation, Some("SSH cleanup unconfirmed"));
    assert!(c.shutdown_failure_fence);
    assert_eq!(c.wifi, Some(false));
    assert_eq!(c.target(t + GRACE), None);
    let fresh = c.hold();
    assert!(c.current(fresh), "explicit new requests retain normal admission");
}

#[test]
fn recovery_requires_joined_readback_and_exact_bounded_revalidation_without_radio_cycling() {
    let t = Instant::now();
    let (mut c, _) = active(t);
    off(&mut c, t);
    recover(&mut c, t, Link::Connecting);
    assert!(c.recovering());
    assert_eq!(c.target(t), None, "enabled radio is not cycled for missing IP/router");
    c.tidy(t + CONNECT_WAIT - Duration::from_millis(1));
    assert!(c.recovering());
    c.tidy(t + CONNECT_WAIT);
    assert!(!c.recovering());
    assert!(matches!(c.recovery_notice, Some(RecoveryNotice::Cleanup { .. })));
    assert_eq!(c.wifi, Some(true), "failed join never fabricates radio Off");
}

#[test]
fn recovery_admission_excludes_unknown_disconnected_passive_manual_policy_and_platform_gate() {
    let t = Instant::now();
    for auto in [false, true] {
        for eligible in [false, true] {
            let (mut c, id) = active(t);
            c.set_auto(auto, t);
            c.activating.insert(id, eligible);
            c.apply((None, None), t);
            assert!(!c.recovering());
            c.apply((Some(true), Some(Link::Connecting)), t);
            assert!(!c.recovering());
            off(&mut c, t);
            assert_eq!(c.recovering(), auto && eligible);
        }
    }
    // Effective Automatic=false is also the old-launcher/platform capability gate.
}

#[test]
fn manual_off_sleep_and_policy_cancellation_beat_pending_recovery_and_stale_reads() {
    let t = Instant::now();
    for boundary in [0, 1, 2] {
        let (mut c, hold) = active(t);
        off(&mut c, t);
        let asked = c.begin(true);
        match boundary {
            0 => {
                c.begin_shutdown().unwrap();
            }
            1 => c.sleep(t),
            _ => c.set_auto(false, t),
        }
        c.finish(true, &Ok(()), (Some(true), Some(Link::Connected)), asked, t);
        assert!(!c.recovering());
        assert!(c.recovery_notice.is_none(), "late completion cannot publish recovery success");
        if boundary != 2 {
            assert!(!c.current(hold));
        }
        if boundary == 0 {
            let id = c.shutdown.unwrap();
            c.finish_shutdown(id);
            assert_eq!(c.target(t), Some(false));
        }
        if boundary == 1 {
            assert_eq!(c.target(t), Some(false));
        }
        if boundary == 2 {
            assert_eq!(c.target(t), None);
            c.set_auto(true, t);
            off(&mut c, t);
            assert_eq!(c.target(t), None);
        }
    }
    let (mut c, _) = active(t);
    c.apply_actual((Some(false), Some(Link::Off)), t, false);
    assert!(!c.recovering(), "obsolete observation is never activation authority");
    off(&mut c, t);
    assert!(c.recovering(), "fresh confirmed Off can establish the actual incident");
}

#[test]
fn explicit_transfer_initial_activation_is_not_manual_policy_recovery_authority() {
    let t = Instant::now();
    let mut c = Core::new(false);
    off(&mut c, t);
    let id = c.hold();
    c.explicit_restore.insert(id, Some(true));
    recover(&mut c, t, Link::Connected);
    off(&mut c, t);
    assert_eq!(c.target(t), None);
    assert!(!c.recovering());
}

#[test]
fn exit_cancels_only_recovery_work_without_changing_incumbent_radio_restoration() {
    let t = Instant::now();
    let (mut c, old) = active(t);
    off(&mut c, t);
    let asked = c.begin(true);
    c.prepare_quit();
    c.finish(true, &Ok(()), (Some(true), Some(Link::Connected)), asked, t);
    assert!(!c.current(old));
    assert!(c.recovery_notice.is_none());
    assert_eq!(c.wifi, Some(true), "actual late read is retained; launcher owns final radio state");
    assert_eq!(c.target(t), None);
}
