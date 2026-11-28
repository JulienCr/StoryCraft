mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use common::*;
use storycraft_ai::audit::AuditResult;
use storycraft_ai::budget::{Budget, BudgetError};
use storycraft_ai::consent::ProviderKey;
use storycraft_ai::gateway::{Gateway, GatewayError};
use storycraft_ai::pack::{Scope, estimate_tokens};
use storycraft_ai::prompt::render_prompt;
use storycraft_ai::provider::{
    AiProvider, AiRequest, CancelToken, Locality, ProviderError, ProviderInfo, ProviderOutput, TaskKind, Usage, is_retryable_status,
};
use storycraft_ai::settings::AiCeiling;
use storycraft_ai::sim::SimulatedProvider;
use storycraft_ai::wire::WireResponse;

fn provider(locality: Locality, answer: &'static str) -> SimulatedProvider {
    SimulatedProvider::new(info(locality), move |_: &AiRequest| Ok(answer.to_string()))
}

fn key() -> ProviderKey {
    ProviderKey { provider_id: "sim".into(), model: "sim-1".into(), endpoint: None }
}

fn all_scopes() -> [Scope; 3] {
    [Scope::Selection, Scope::Scene, Scope::Bible]
}

fn gateway_with_consent() -> Gateway {
    let g = Gateway::new(AiCeiling::Allowed);
    g.grant(key(), all_scopes());
    g
}

fn run(g: &Gateway, p: &dyn AiProvider, req: &AiRequest) -> Result<storycraft_ai::gateway::Outcome, GatewayError> {
    g.run(p, req, &CancelToken::default())
}

#[test]
fn with_consent_the_pipeline_returns_validated_proposals_and_audits_the_exchange() {
    let g = gateway_with_consent();
    let p = provider(Locality::Remote, GOOD);
    let outcome = run(&g, &p, &request(&doc(), TaskKind::Rewrite)).expect("ran");
    assert_eq!(outcome.report.accepted.len(), 1);

    let audit = g.audit_snapshot();
    let entry = &audit[0];
    assert_eq!(entry.result, AuditResult::Done { accepted: 1, rejected: 0 });
    assert_eq!(entry.spans.len(), 4);
    assert_eq!(entry.scopes.len(), 3);
    assert_eq!(entry.payload_sha256.len(), 64);
    assert!(entry.bytes > 0 && entry.estimated_tokens > 0);
}

#[test]
fn without_consent_nothing_reaches_the_provider() {
    let g = Gateway::new(AiCeiling::Allowed);
    let p = provider(Locality::Remote, GOOD);
    let err = run(&g, &p, &request(&doc(), TaskKind::Rewrite)).err().expect("refused");
    assert!(matches!(err, GatewayError::ConsentRequired(ref m) if m.len() == 3));
    assert_eq!(p.calls(), 0);
    assert!(matches!(g.audit_snapshot()[0].result, AuditResult::Refused(_)), "a refusal is audited too");
}

#[test]
fn consent_is_per_scope_per_provider_and_per_model_and_revocable() {
    let g = Gateway::new(AiCeiling::Allowed);
    g.grant(key(), [Scope::Selection, Scope::Scene]);
    let p = provider(Locality::Remote, GOOD);
    let req = request(&doc(), TaskKind::Rewrite);
    let err = run(&g, &p, &req).err().expect("bible scope not granted");
    assert!(matches!(err, GatewayError::ConsentRequired(ref m) if m == &[Scope::Bible]));

    g.grant(key(), [Scope::Bible]);
    let other_model = SimulatedProvider::new(ProviderInfo { model: "sim-2".into(), ..info(Locality::Remote) }, |_: &AiRequest| Ok(GOOD.to_string()));
    assert!(matches!(run(&g, &other_model, &req), Err(GatewayError::ConsentRequired(_))), "another model needs its own consent");
    assert_eq!(other_model.calls(), 0);

    assert!(run(&g, &p, &req).is_ok());
    g.revoke(&key());
    assert!(matches!(run(&g, &p, &req), Err(GatewayError::ConsentRequired(_))));
    assert_eq!(p.calls(), 1);
}

#[test]
fn a_grant_for_one_endpoint_does_not_cover_another() {
    let g = gateway_with_consent();
    let elsewhere = ProviderInfo { endpoint: Some("https://elsewhere.example/v1".into()), ..info(Locality::Remote) };
    let p = SimulatedProvider::new(elsewhere, |_: &AiRequest| Ok(GOOD.to_string()));
    assert!(matches!(run(&g, &p, &request(&doc(), TaskKind::Rewrite)), Err(GatewayError::ConsentRequired(_))));
    assert_eq!(p.calls(), 0);
}

#[test]
fn local_only_mode_refuses_every_remote_provider_even_with_consent() {
    let g = gateway_with_consent();
    g.set_ceiling(AiCeiling::LocalOnly);
    let remote = provider(Locality::Remote, GOOD);
    let req = request(&doc(), TaskKind::Rewrite);
    assert!(matches!(run(&g, &remote, &req), Err(GatewayError::LocalOnly(_))));
    assert_eq!(remote.calls(), 0);
    assert!(run(&g, &provider(Locality::Local, GOOD), &req).is_ok());
}

#[test]
fn the_effective_permission_is_the_ceiling_intersected_with_the_grant() {
    let req = request(&doc(), TaskKind::Rewrite);
    let remote = provider(Locality::Remote, GOOD);
    let local = provider(Locality::Local, GOOD);

    let off = gateway_with_consent();
    off.set_ceiling(AiCeiling::Off);
    assert!(matches!(run(&off, &remote, &req), Err(GatewayError::AiOff)), "a grant does not lift an off ceiling");
    assert!(matches!(run(&off, &local, &req), Err(GatewayError::AiOff)), "off stops local providers too");
    assert_eq!(remote.calls() + local.calls(), 0);

    let local_only = gateway_with_consent();
    local_only.set_ceiling(AiCeiling::LocalOnly);
    assert!(matches!(run(&local_only, &remote, &req), Err(GatewayError::LocalOnly(_))), "a grant does not lift local_only");
    assert!(run(&local_only, &local, &req).is_ok());
    assert_eq!(remote.calls(), 0);

    let allowed_without_grant = Gateway::new(AiCeiling::Allowed);
    assert!(matches!(run(&allowed_without_grant, &remote, &req), Err(GatewayError::ConsentRequired(_))));
}

#[test]
fn a_local_provider_needs_no_grant_because_nothing_leaves_the_machine() {
    let g = Gateway::new(AiCeiling::Allowed);
    let local = provider(Locality::Local, GOOD);
    assert!(run(&g, &local, &request(&doc(), TaskKind::Rewrite)).is_ok());
    assert_eq!(g.audit_snapshot()[0].locality, Locality::Local);
}

#[test]
fn budget_caps_refuse_before_sending_and_count_what_was_sent() {
    let req = request(&doc(), TaskKind::Rewrite);
    let estimate = estimate_tokens(render_prompt(&req).len());
    let p = provider(Locality::Remote, GOOD);

    let g = gateway_with_consent();
    g.set_budget(Some(Budget::new(estimate - 1, 10, 10_000)));
    assert!(matches!(run(&g, &p, &req), Err(GatewayError::Budget(BudgetError::RequestTooLarge { .. }))));
    g.set_budget(Some(Budget::new(estimate, 10, 10_000)));
    assert!(run(&g, &p, &req).is_ok(), "exactly at the per-request cap is allowed");

    let g = gateway_with_consent();
    g.set_budget(Some(Budget::new(estimate, 1, 10_000)));
    assert!(run(&g, &p, &req).is_ok());
    assert!(matches!(run(&g, &p, &req), Err(GatewayError::Budget(BudgetError::DailyRequests { max: 1 }))));
    assert_eq!(g.budget_snapshot().map(|b| b.used_requests()), Some(1));

    let g = gateway_with_consent();
    g.set_budget(Some(Budget::new(estimate, 10, estimate + estimate - 1)));
    assert!(run(&g, &p, &req).is_ok());
    assert!(matches!(run(&g, &p, &req), Err(GatewayError::Budget(BudgetError::DailyTokens { .. }))));

    let g = gateway_with_consent();
    g.set_budget(Some(Budget::new(estimate, 10, estimate + estimate)));
    assert!(run(&g, &p, &req).is_ok());
    assert!(run(&g, &p, &req).is_ok(), "exactly at the daily token cap is allowed");
    assert!(matches!(run(&g, &p, &req), Err(GatewayError::Budget(BudgetError::DailyTokens { .. }))));
    assert_eq!(p.calls(), 5, "refused requests never called the provider");
}

#[test]
fn the_author_instruction_counts_against_the_request_cap() {
    let mut req = request(&doc(), TaskKind::Rewrite);
    let pack_only = req.pack.estimated_tokens();
    req.instruction = "x".repeat(3_000);
    let p = provider(Locality::Remote, GOOD);
    let g = gateway_with_consent();
    g.set_budget(Some(Budget::new(pack_only + 10, 10, 100_000)));
    assert!(matches!(run(&g, &p, &req), Err(GatewayError::Budget(BudgetError::RequestTooLarge { .. }))));
    assert_eq!(p.calls(), 0);
}

#[test]
fn the_real_usage_replaces_the_estimate_when_the_provider_reports_it() {
    let info = info(Locality::Remote);
    let reporting = ReportingUsage(info.clone(), Usage { input_tokens: Some(1_000), output_tokens: Some(200) });
    let partial = ReportingUsage(info, Usage { input_tokens: Some(1_000), output_tokens: None });
    let req = request(&doc(), TaskKind::Rewrite);
    let estimate = estimate_tokens(render_prompt(&req).len());

    let g = gateway_with_consent();
    g.set_budget(Some(Budget::new(10_000, 10, 100_000)));
    run(&g, &reporting, &req).expect("answered");
    assert_eq!(g.budget_snapshot().map(|b| b.used_tokens()), Some(1_200));

    let g = gateway_with_consent();
    g.set_budget(Some(Budget::new(10_000, 10, 100_000)));
    run(&g, &partial, &req).expect("answered");
    assert_eq!(g.budget_snapshot().map(|b| b.used_tokens()), Some(estimate), "an incomplete report keeps the estimate");
}

struct ReportingUsage(ProviderInfo, Usage);

impl AiProvider for ReportingUsage {
    fn info(&self) -> ProviderInfo {
        self.0.clone()
    }

    fn complete(&self, _: &AiRequest, _: &CancelToken) -> Result<ProviderOutput, ProviderError> {
        Ok(ProviderOutput { response: WireResponse::parse(GOOD)?, usage: Some(self.1.clone()), diagnostics: vec![], denied_tool_requests: 0 })
    }
}

#[test]
fn daily_counters_roll_over_when_the_day_changes() {
    let req = request(&doc(), TaskKind::Rewrite);
    let p = provider(Locality::Remote, GOOD);
    let g = gateway_with_consent();
    g.set_budget(Some(Budget::new(10_000, 1, 100_000)));
    g.roll_day(20_000);
    assert!(run(&g, &p, &req).is_ok());
    g.roll_day(20_000);
    assert!(matches!(run(&g, &p, &req), Err(GatewayError::Budget(BudgetError::DailyRequests { .. }))), "same day, same counters");
    g.roll_day(20_001);
    assert!(run(&g, &p, &req).is_ok(), "a new day starts from zero");
}

/// Rolls the day while its own request is in flight, then reports `usage`.
struct RollingDay<'a>(&'a Gateway, Usage);

impl AiProvider for RollingDay<'_> {
    fn info(&self) -> ProviderInfo {
        info(Locality::Remote)
    }

    fn complete(&self, _: &AiRequest, _: &CancelToken) -> Result<ProviderOutput, ProviderError> {
        self.0.roll_day(20_001);
        Ok(ProviderOutput { response: WireResponse::parse(GOOD)?, usage: Some(self.1.clone()), diagnostics: vec![], denied_tool_requests: 0 })
    }
}

/// Replaces the budget with none, then with a fresh one, while its own request is in flight.
struct ReplacingBudget<'a>(&'a Gateway, Usage);

impl AiProvider for ReplacingBudget<'_> {
    fn info(&self) -> ProviderInfo {
        info(Locality::Remote)
    }

    fn complete(&self, _: &AiRequest, _: &CancelToken) -> Result<ProviderOutput, ProviderError> {
        self.0.set_budget(None);
        self.0.set_budget(Some(Budget::new(10_000, 10, 100_000)));
        Ok(ProviderOutput { response: WireResponse::parse(GOOD)?, usage: Some(self.1.clone()), diagnostics: vec![], denied_tool_requests: 0 })
    }
}

#[test]
fn a_request_settling_after_the_budget_was_removed_and_recreated_leaves_the_new_budget_alone() {
    let g = gateway_with_consent();
    g.set_budget(Some(Budget::new(10_000, 10, 100_000)));
    let usage = Usage { input_tokens: Some(7), output_tokens: Some(3) };
    run(&g, &ReplacingBudget(&g, usage), &request(&doc(), TaskKind::Rewrite)).expect("answered");
    let after = g.budget_snapshot().expect("budget");
    assert_eq!((after.used_requests(), after.used_tokens()), (0, 0));
}

#[test]
fn a_request_settling_after_a_day_rollover_leaves_the_new_days_counters_alone() {
    let g = gateway_with_consent();
    g.set_budget(Some(Budget::new(10_000, 10, 100_000)));
    g.roll_day(20_000);
    let usage = Usage { input_tokens: Some(7), output_tokens: Some(3) };
    run(&g, &RollingDay(&g, usage), &request(&doc(), TaskKind::Rewrite)).expect("answered");
    let after = g.budget_snapshot().expect("budget");
    assert_eq!((after.used_requests(), after.used_tokens()), (0, 0), "the old day's request is not counted on the new day");
}

struct Denying;

impl AiProvider for Denying {
    fn info(&self) -> ProviderInfo {
        info(Locality::Remote)
    }

    fn complete(&self, _: &AiRequest, _: &CancelToken) -> Result<ProviderOutput, ProviderError> {
        Ok(ProviderOutput {
            response: WireResponse::parse(GOOD).expect("wire"),
            usage: None,
            diagnostics: vec!["one aggregated message".into(), "an unrelated note".into()],
            denied_tool_requests: 3,
        })
    }
}

#[test]
fn the_audit_records_the_denied_tool_count_not_the_number_of_diagnostics() {
    let g = gateway_with_consent();
    run(&g, &Denying, &request(&doc(), TaskKind::Rewrite)).expect("answered");
    assert_eq!(g.audit_snapshot()[0].denied_tool_requests, 3);
}

#[test]
fn a_failed_provider_call_is_audited_without_its_stderr_and_leaves_no_proposal() {
    let g = gateway_with_consent();
    let p = SimulatedProvider::new(info(Locality::Remote), |_: &AiRequest| {
        Err(ProviderError::CliFailed { code: Some(3), stderr_excerpt: "SECRET-STDERR".into() })
    });
    let err = run(&g, &p, &request(&doc(), TaskKind::Rewrite)).err().expect("failed");
    assert!(matches!(err, GatewayError::Provider(ProviderError::CliFailed { .. })));
    let audit = g.audit_snapshot();
    assert!(matches!(&audit[0].result, AuditResult::Failed(m) if !m.contains("SECRET-STDERR")), "stderr is never journaled");
}

#[test]
fn a_response_with_too_many_proposals_is_rejected_whole_and_audited() {
    let one = r#"{"kind":"analysis","rationale":"r","statement":"hypothesis","citations":[{"span":"S1","quote":"toujours"}]}"#;
    let six: &'static str = Box::leak(format!(r#"{{"proposals":[{}]}}"#, [one; 6].join(",")).into_boxed_str());
    let g = gateway_with_consent();
    let p = provider(Locality::Remote, six);
    let err = run(&g, &p, &request(&doc(), TaskKind::Analysis)).err().expect("rejected");
    assert!(matches!(err, GatewayError::Response(_)));
    assert!(matches!(g.audit_snapshot()[0].result, AuditResult::Failed(_)));
}

// ---- star 13: several requests in flight, never two on the same scene ----

fn wait_entered(rx: &mpsc::Receiver<String>) -> String {
    rx.recv_timeout(Duration::from_secs(5)).expect("a request should have reached the provider")
}

#[test]
fn two_requests_on_different_scenes_run_together_and_a_second_on_the_same_scene_is_refused() {
    let g = Gateway::new(AiCeiling::Allowed);
    g.grant(key(), [Scope::Selection]);
    let latch = Latch::default();
    let (p, entered) = Blocking::new(&latch, GOOD);
    let cancel = CancelToken::default();

    std::thread::scope(|s| {
        let first = s.spawn(|| g.run(&p, &request_in_scene("scene-A", "a1"), &cancel));
        assert_eq!(wait_entered(&entered), "a1");

        let same_scene = g.run(&p, &request_in_scene("scene-A", "a2"), &cancel);
        assert!(matches!(same_scene, Err(GatewayError::SceneBusy(ref scene)) if scene == "scene-A"), "refused while a1 is in flight");

        let other = s.spawn(|| g.run(&p, &request_in_scene("scene-B", "b1"), &cancel));
        assert_eq!(wait_entered(&entered), "b1", "scene-B reaches the provider while scene-A is still in flight");

        latch.open();
        assert!(first.join().expect("a1 thread").is_ok());
        assert!(other.join().expect("b1 thread").is_ok());
    });

    let third = g.run(&p, &request_in_scene("scene-A", "a3"), &cancel);
    assert!(third.is_ok(), "the scene is free again once its request finished");
    let audit = g.audit_snapshot();
    let refused = audit.iter().find(|e| e.request_id == "a2").expect("the refusal is audited");
    assert!(matches!(refused.result, AuditResult::Refused(_)));
    assert_eq!(audit.iter().filter(|e| matches!(e.result, AuditResult::Done { .. })).count(), 3);
}

#[test]
fn six_simultaneous_requests_on_one_scene_let_exactly_one_reach_the_provider() {
    const THREADS: usize = 6;
    let g = Gateway::new(AiCeiling::Allowed);
    g.grant(key(), [Scope::Selection]);
    let latch = Latch::default();
    let (p, entered) = Blocking::new(&latch, GOOD);
    let (done_tx, done_rx) = mpsc::channel();
    let cancel = CancelToken::default();
    let start = std::sync::Barrier::new(THREADS);

    std::thread::scope(|s| {
        let _release = OpenOnDrop(latch.clone());
        for i in 0..THREADS {
            let (g, p, cancel, start, done_tx) = (&g, &p, &cancel, &start, done_tx.clone());
            s.spawn(move || {
                start.wait();
                let outcome = g.run(p, &request_in_scene("scene-A", &format!("r{i}")), cancel);
                let _ = done_tx.send(outcome.err().map(|e| matches!(e, GatewayError::SceneBusy(_))));
            });
        }
        for _ in 0..THREADS - 1 {
            let refused = done_rx.recv_timeout(Duration::from_secs(5)).expect("the losers are refused without waiting");
            assert_eq!(refused, Some(true), "refused because the scene is busy");
        }
        wait_entered(&entered);
        assert!(entered.try_recv().is_err(), "exactly one request reached the provider");
        latch.open();
    });
    drop(done_tx);
    assert_eq!(done_rx.iter().filter(Option::is_none).count(), 1, "the winner completed");
}

#[test]
fn a_failed_request_frees_its_scene() {
    let g = Gateway::new(AiCeiling::Allowed);
    g.grant(key(), [Scope::Selection]);
    let failing = SimulatedProvider::new(info(Locality::Remote), |_: &AiRequest| Err(ProviderError::Timeout));
    assert!(matches!(run(&g, &failing, &request_in_scene("scene-A", "a1")), Err(GatewayError::Provider(ProviderError::Timeout))));
    assert!(run(&g, &provider(Locality::Remote, GOOD), &request_in_scene("scene-A", "a2")).is_ok());
}

#[test]
fn a_rewrite_occupies_the_scene_of_its_target_not_the_scenes_of_its_neighbours() {
    use storycraft_ai::doc::{Block, Doc};
    use storycraft_ai::pack::{PackBuilder, PackLimits};

    let d = Doc {
        document_id: "doc-1".into(),
        revision: 1,
        blocks: vec![
            Block { block_id: "b1".into(), scene_id: "scene-B".into(), text: "ARMAND: Vous avez menti.".into() },
            Block { block_id: "b2".into(), scene_id: "scene-A".into(), text: TARGET_LINE.into() },
        ],
    };
    let pack = PackBuilder::new(&d, PackLimits::default()).target("b2").and_then(|b| b.neighbour("b1")).and_then(PackBuilder::build).expect("pack");
    let rewrite = AiRequest { request_id: "a".into(), task: TaskKind::Rewrite, instruction: "Plus tendue".into(), pack, limits: Default::default() };
    let g = Gateway::new(AiCeiling::Allowed);
    g.grant(key(), [Scope::Selection, Scope::Scene]);
    let latch = Latch::default();
    let (p, entered) = Blocking::new(&latch, GOOD);
    let cancel = CancelToken::default();

    std::thread::scope(|s| {
        let _release = OpenOnDrop(latch.clone());
        let first = s.spawn(|| g.run(&p, &rewrite, &cancel));
        assert_eq!(wait_entered(&entered), "a");
        assert!(matches!(g.run(&p, &request_in_scene("scene-A", "same"), &cancel), Err(GatewayError::SceneBusy(_))));
        let neighbour_scene = s.spawn(|| g.run(&p, &request_in_scene("scene-B", "b"), &cancel));
        assert_eq!(wait_entered(&entered), "b", "the neighbour's scene is not occupied by a rewrite that only reads it");
        latch.open();
        assert!(first.join().expect("a").is_ok() && neighbour_scene.join().expect("b").is_ok());
    });
}

#[test]
fn a_request_without_target_occupies_every_scene_of_its_pack() {
    use storycraft_ai::doc::{Block, Doc};
    use storycraft_ai::pack::{PackBuilder, PackLimits};

    let d = Doc {
        document_id: "doc-1".into(),
        revision: 1,
        blocks: vec![
            Block { block_id: "b1".into(), scene_id: "scene-A".into(), text: "ARMAND: Vous avez menti.".into() },
            Block { block_id: "b2".into(), scene_id: "scene-B".into(), text: TARGET_LINE.into() },
        ],
    };
    let pack =
        PackBuilder::new(&d, PackLimits::default()).neighbour("b1").and_then(|b| b.neighbour("b2")).and_then(PackBuilder::build).expect("pack");
    let analysis =
        AiRequest { request_id: "work".into(), task: TaskKind::Analysis, instruction: "Continuité".into(), pack, limits: Default::default() };
    let g = Gateway::new(AiCeiling::Allowed);
    g.grant(key(), [Scope::Selection, Scope::Scene]);
    let latch = Latch::default();
    let (p, entered) = Blocking::new(&latch, r#"{"proposals":[]}"#);
    let cancel = CancelToken::default();

    std::thread::scope(|s| {
        let work = s.spawn(|| g.run(&p, &analysis, &cancel));
        assert_eq!(wait_entered(&entered), "work");
        for scene in ["scene-A", "scene-B"] {
            let rewrite = g.run(&p, &request_in_scene(scene, "r"), &cancel);
            assert!(matches!(rewrite, Err(GatewayError::SceneBusy(_))), "{scene} is occupied by the work-level request");
        }
        assert!(run_unblocked(&g, "scene-C"), "an unrelated scene stays free");
        latch.open();
        assert!(work.join().expect("work thread").is_ok());
    });
}

fn run_unblocked(g: &Gateway, scene: &str) -> bool {
    let quick = provider(Locality::Remote, GOOD);
    run(g, &quick, &request_in_scene(scene, "c")).is_ok()
}

#[test]
fn concurrent_requests_reserve_the_budget_atomically() {
    const THREADS: usize = 8;
    const DAILY_REQUESTS: u32 = 3;
    let g = Gateway::new(AiCeiling::Allowed);
    g.grant(key(), [Scope::Selection]);
    g.set_budget(Some(Budget::new(10_000, DAILY_REQUESTS, 1_000_000)));
    let latch = Latch::default();
    let (p, entered) = Blocking::new(&latch, GOOD);
    let (done_tx, done_rx) = mpsc::channel();
    let cancel = CancelToken::default();

    std::thread::scope(|s| {
        let _release_on_failure = OpenOnDrop(latch.clone());
        for i in 0..THREADS {
            let (g, p, cancel, done_tx) = (&g, &p, &cancel, done_tx.clone());
            s.spawn(move || {
                let outcome = g.run(p, &request_in_scene(&format!("scene-{i}"), &format!("r{i}")), cancel);
                let _ = done_tx.send(outcome.err().map(|e| e.to_string()));
            });
        }
        // The refused threads return at once; the admitted ones stay blocked in the provider.
        for _ in 0..THREADS - DAILY_REQUESTS as usize {
            let refusal = done_rx.recv_timeout(Duration::from_secs(5)).expect("a request over the cap must be refused without waiting");
            assert!(refusal.is_some_and(|m| m.contains("daily request cap")), "refused for the budget");
        }
        for _ in 0..DAILY_REQUESTS {
            wait_entered(&entered);
        }
        assert!(entered.try_recv().is_err(), "no more requests than the cap reached the provider");
        assert_eq!(g.budget_snapshot().map(|b| b.used_requests()), Some(DAILY_REQUESTS));
        latch.open();
    });
    drop(done_tx);
    assert_eq!(done_rx.iter().filter(Option::is_none).count(), DAILY_REQUESTS as usize, "the admitted requests all completed");
}

/// Opens the latch when dropped, so a failed assertion cannot leave provider threads blocked.
struct OpenOnDrop(Latch);

impl Drop for OpenOnDrop {
    fn drop(&mut self) {
        self.0.open();
    }
}

// ---- star 14: one retry on 429 and 5xx, never otherwise ----

#[test]
fn only_429_and_5xx_are_retryable() {
    for status in [429, 500, 502, 503, 599] {
        assert!(is_retryable_status(status), "{status}");
    }
    for status in [200, 400, 401, 403, 404, 408, 428, 430, 499, 600] {
        assert!(!is_retryable_status(status), "{status}");
    }
}

/// Answers each call with the next HTTP status of the script, then with a valid answer.
fn scripted(statuses: &[u16]) -> SimulatedProvider {
    let script = statuses.to_vec();
    let calls = AtomicUsize::new(0);
    SimulatedProvider::new(info(Locality::Remote), move |_: &AiRequest| match script.get(calls.fetch_add(1, Ordering::SeqCst)) {
        Some(status) => Err(ProviderError::HttpStatus(*status)),
        None => Ok(GOOD.to_string()),
    })
}

fn retrying_gateway(delay: Duration) -> Gateway {
    let g = gateway_with_consent();
    g.set_retry_delay(delay);
    g.set_budget(Some(Budget::new(10_000, 10, 1_000_000)));
    g
}

#[test]
fn one_retry_on_429_and_5xx_after_a_wait_and_it_counts_in_the_budget() {
    for status in [429, 500, 503] {
        let g = retrying_gateway(Duration::from_millis(100));
        let p = scripted(&[status]);
        let started = Instant::now();
        let outcome = run(&g, &p, &request(&doc(), TaskKind::Rewrite));
        assert!(outcome.is_ok(), "{status}: the retry succeeds");
        assert!(started.elapsed() >= Duration::from_millis(100), "{status}: the retry waits");
        assert_eq!(p.calls(), 2);
        assert_eq!(g.budget_snapshot().map(|b| b.used_requests()), Some(2), "a retry counts in the budget");
        let audit = g.audit_snapshot();
        assert_eq!((audit[0].attempt, audit[1].attempt), (1, 2), "one row per attempt");
        assert!(matches!(audit[0].result, AuditResult::Failed(_)));
        assert!(matches!(audit[1].result, AuditResult::Done { .. }));
    }
}

#[test]
fn there_is_never_a_second_retry() {
    let g = retrying_gateway(Duration::ZERO);
    let p = scripted(&[500, 500, 500]);
    let err = run(&g, &p, &request(&doc(), TaskKind::Rewrite)).err().expect("fails");
    assert!(matches!(err, GatewayError::Provider(ProviderError::HttpStatus(500))));
    assert_eq!(p.calls(), 2, "one attempt and one retry");
}

#[test]
fn other_statuses_and_other_errors_are_not_retried() {
    for status in [400, 401, 404, 428, 430, 499, 600] {
        let g = retrying_gateway(Duration::ZERO);
        let p = scripted(&[status, status]);
        assert!(run(&g, &p, &request(&doc(), TaskKind::Rewrite)).is_err());
        assert_eq!(p.calls(), 1, "{status} is not retried");
    }
    // A rate limit reported by `claude -p` is a ReportedError: StoryCraft never retries a process provider.
    for error in [ProviderError::ReportedError("rate limit".into()), ProviderError::Timeout, ProviderError::MalformedOutput("x".into())] {
        let g = retrying_gateway(Duration::ZERO);
        let e = error.clone();
        let p = SimulatedProvider::new(info(Locality::Remote), move |_: &AiRequest| Err(e.clone()));
        assert!(run(&g, &p, &request(&doc(), TaskKind::Rewrite)).is_err());
        assert_eq!(p.calls(), 1, "{error:?} is not retried");
    }
}

#[test]
fn a_validation_rejection_is_never_retried() {
    let bad = r#"{"proposals":[{"kind":"rewrite","target":"S3","expected_text":"x","replacement":"y","rationale":"r","statement":"fact","citations":[{"span":"S1","quote":"toujours"}]}]}"#;
    let g = retrying_gateway(Duration::ZERO);
    let p = provider(Locality::Remote, bad);
    let outcome = run(&g, &p, &request(&doc(), TaskKind::Rewrite)).expect("answered");
    assert_eq!(outcome.report.rejected.len(), 1);
    assert_eq!(p.calls(), 1);

    let too_many = r#"{"proposals":[{},{},{},{},{},{}]}"#;
    let malformed = provider(Locality::Remote, too_many);
    assert!(run(&g, &malformed, &request(&doc(), TaskKind::Rewrite)).is_err());
    assert_eq!(malformed.calls(), 1);
}

#[test]
fn a_cancellation_is_never_retried() {
    // With no delay the wait loop never runs: the cancellation is caught by the final check alone.
    for delay in [Duration::ZERO, Duration::from_secs(30)] {
        let g = retrying_gateway(delay);
        let cancel = CancelToken::default();
        let trigger = cancel.clone();
        let p = SimulatedProvider::new(info(Locality::Remote), move |_: &AiRequest| {
            trigger.cancel();
            Err(ProviderError::HttpStatus(429))
        });
        let started = Instant::now();
        let err = g.run(&p, &request(&doc(), TaskKind::Rewrite), &cancel).err().expect("cancelled");
        assert!(matches!(err, GatewayError::Provider(ProviderError::Cancelled)), "{delay:?}");
        assert_eq!(p.calls(), 1, "{delay:?}");
        assert!(started.elapsed() < Duration::from_secs(5), "the wait stops as soon as the author cancels");
    }
}

#[test]
fn a_retry_the_budget_cannot_afford_is_refused_and_the_original_error_is_returned() {
    let g = gateway_with_consent();
    g.set_retry_delay(Duration::ZERO);
    g.set_budget(Some(Budget::new(10_000, 1, 1_000_000)));
    let p = scripted(&[503, 503]);
    let err = run(&g, &p, &request(&doc(), TaskKind::Rewrite)).err().expect("fails");
    assert!(matches!(err, GatewayError::Provider(ProviderError::HttpStatus(503))), "{err}");
    assert_eq!(p.calls(), 1);
    let audit = g.audit_snapshot();
    assert_eq!(audit.len(), 2);
    assert!(matches!(audit[1].result, AuditResult::Refused(_)), "the refused retry is audited");
}
