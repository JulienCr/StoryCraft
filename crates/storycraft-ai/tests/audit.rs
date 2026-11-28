mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use common::*;
use sha2::{Digest, Sha256};
use storycraft_ai::audit::{AuditEntry, AuditLog, AuditPolicy, AuditResult, Clock, SentText};
use storycraft_ai::consent::ProviderKey;
use storycraft_ai::gateway::{Gateway, GatewayError};
use storycraft_ai::pack::Scope;
use storycraft_ai::provider::{AiRequest, CancelToken, Locality, TaskKind};
use storycraft_ai::settings::AiCeiling;
use storycraft_ai::sim::SimulatedProvider;

struct TestClock(AtomicI64);

impl Clock for TestClock {
    fn now_unix_secs(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}

fn gateway(clock: &Arc<TestClock>) -> Gateway {
    let g = Gateway::new(AiCeiling::Allowed).with_clock(clock.clone());
    g.grant(ProviderKey { provider_id: "sim".into(), model: "sim-1".into(), endpoint: None }, [Scope::Selection, Scope::Scene, Scope::Bible]);
    g
}

fn send_at(g: &Gateway, clock: &TestClock, at: i64, id: &str) {
    clock.0.store(at, Ordering::SeqCst);
    let p = SimulatedProvider::new(info(Locality::Remote), |_: &AiRequest| Ok(GOOD.to_string()));
    let mut req = request(&doc(), TaskKind::Rewrite);
    req.request_id = id.into();
    g.run(&p, &req, &CancelToken::default()).expect("ran");
}

fn kept(entries: &[AuditEntry]) -> Vec<bool> {
    entries.iter().map(|e| matches!(e.sent_text, SentText::Kept(_))).collect()
}

/// The manifest of a row: everything but the sent text.
fn manifest(entry: &AuditEntry) -> AuditEntry {
    AuditEntry { sent_text: SentText::NotRecorded, ..entry.clone() }
}

#[test]
fn the_exact_sent_text_is_kept_and_matches_its_hash() {
    let clock = Arc::new(TestClock(AtomicI64::new(1_000)));
    let g = gateway(&clock);
    send_at(&g, &clock, 1_000, "r1");
    let audit = g.audit_snapshot();
    let SentText::Kept(text) = &audit[0].sent_text else { panic!("the exact text is kept by default") };
    assert_eq!(audit[0].at, 1_000);
    assert_eq!(audit[0].bytes, text.len());
    let digest: String = Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(digest, audit[0].payload_sha256, "the kept text is exactly what the hash covers");
    assert!(text.contains("Plus tendue, sans changer les faits") && text.contains("toujours en avance"));
}

#[test]
fn purge_by_range_erases_the_text_of_the_chosen_period_and_keeps_every_manifest() {
    let clock = Arc::new(TestClock(AtomicI64::new(0)));
    let g = gateway(&clock);
    for (at, id) in [(1_000, "r1"), (2_000, "r2"), (3_000, "r3")] {
        send_at(&g, &clock, at, id);
    }
    let before = g.audit_snapshot();
    assert_eq!(kept(&before), [true, true, true]);

    // A range reaching to the end of time: every row from 2_000 on.
    assert_eq!(g.purge_sent_text(2_000..), 2);
    let after = g.audit_snapshot();
    assert_eq!(kept(&after), [true, false, false]);
    assert!(matches!(after[1].sent_text, SentText::Purged));
    for (b, a) in before.iter().zip(&after) {
        assert_eq!(manifest(b), manifest(a), "purging touches the text only: ids, hashes, counts and results stay");
    }
    assert!(after.iter().all(|e| e.payload_sha256.len() == 64 && !e.spans.is_empty()));
    assert_eq!(g.purge_sent_text(2_000..), 0, "purging twice erases nothing more");
}

#[test]
fn purge_boundaries_are_exact_at_min_min_minus_one_max_and_max_plus_one() {
    let clock = Arc::new(TestClock(AtomicI64::new(0)));
    let g = gateway(&clock);
    for (at, id) in [(1_000, "r1"), (2_000, "r2"), (3_000, "r3")] {
        send_at(&g, &clock, at, id);
    }
    let purged = |range: std::ops::Range<i64>| {
        let g2 = gateway(&clock);
        for (at, id) in [(1_000, "r1"), (2_000, "r2"), (3_000, "r3")] {
            send_at(&g2, &clock, at, id);
        }
        g2.purge_sent_text(range);
        kept(&g2.audit_snapshot())
    };
    // An open start: everything before the end bound, which is exclusive.
    assert_eq!(purged(i64::MIN..1_000), [true, true, true], "the end bound is exclusive");
    assert_eq!(purged(i64::MIN..1_001), [false, true, true]);
    assert_eq!(purged(2_000..3_000), [true, false, true]);
    assert_eq!(purged(1_999..2_001), [true, false, true]);
    assert_eq!(purged(3_001..4_000), [true, true, true], "past the newest row");
    assert_eq!(purged(5..5), [true, true, true], "an empty range erases nothing");
    assert_eq!(g.purge_sent_text(..=2_000), 2, "an inclusive end bound includes the row at the bound");
    assert_eq!(g.purge_sent_text(..), 1);
}

#[test]
fn purge_older_than_keeps_a_row_exactly_n_days_old_and_erases_the_one_a_second_older() {
    const DAY: i64 = 86_400;
    let now = 100 * DAY;
    for (age_secs, erased) in [(7 * DAY + 1, true), (7 * DAY, false), (7 * DAY - 1, false), (0, false)] {
        let clock = Arc::new(TestClock(AtomicI64::new(0)));
        let g = gateway(&clock);
        send_at(&g, &clock, now - age_secs, "r1");
        assert_eq!(g.purge_older_than(7, now), usize::from(erased), "a row {age_secs}s old");
        assert_eq!(kept(&g.audit_snapshot()), [!erased]);
    }
    let mut log = AuditLog::default();
    assert_eq!(log.purge_older_than(0, now), 0, "an empty journal has nothing to erase");
    assert_eq!(storycraft_ai::audit::older_than_cutoff(u32::MAX, i64::MIN), i64::MIN, "the cutoff saturates");
}

#[test]
fn manifest_only_policy_never_records_the_sent_text() {
    let clock = Arc::new(TestClock(AtomicI64::new(5)));
    let g = gateway(&clock);
    g.set_audit_policy(AuditPolicy { keep_sent_text: false });
    send_at(&g, &clock, 5, "r1");
    let entry = &g.audit_snapshot()[0];
    assert_eq!(entry.sent_text, SentText::NotRecorded);
    assert_eq!(entry.payload_sha256.len(), 64, "the hash still tells what left");
    assert!(matches!(entry.result, AuditResult::Done { .. }));
}

#[test]
fn a_refused_request_records_no_text_because_nothing_left() {
    let g = Gateway::new(AiCeiling::Allowed);
    let p = SimulatedProvider::new(info(Locality::Remote), |_: &AiRequest| Ok(GOOD.to_string()));
    let err = g.run(&p, &request(&doc(), TaskKind::Rewrite), &CancelToken::default()).err().expect("no grant");
    assert!(matches!(err, GatewayError::ConsentRequired(_)));
    assert_eq!(g.audit_snapshot()[0].sent_text, SentText::NotRecorded);
}

#[test]
fn the_journal_round_trips_through_json_so_a_store_can_persist_it() {
    let clock = Arc::new(TestClock(AtomicI64::new(7)));
    let g = gateway(&clock);
    send_at(&g, &clock, 7, "r1");
    let entries = g.audit_snapshot();
    let json = serde_json::to_string(&entries).expect("serialises");
    let back: Vec<AuditEntry> = serde_json::from_str(&json).expect("deserialises");
    assert_eq!(back, entries);
    let mut log = AuditLog::from_entries(back);
    assert_eq!(log.purge_sent_text(..), 1);
    assert!(!serde_json::to_string(log.entries()).expect("json").contains("toujours en avance"), "a purged row holds no manuscript text");
}
