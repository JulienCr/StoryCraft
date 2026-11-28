mod common;

use common::*;
use storycraft_ai_spike::gateway::{AuditResult, Budget, BudgetError, Gateway, GatewayError, ProviderKey};
use storycraft_ai_spike::pack::{Scope, estimate_tokens};
use storycraft_ai_spike::prompt::render_prompt;
use storycraft_ai_spike::provider::{AiProvider, AiRequest, CancelToken, Locality, ProviderError, ProviderInfo, ProviderOutput, TaskKind};
use storycraft_ai_spike::sim::SimulatedProvider;
use storycraft_ai_spike::wire::WireResponse;

const GOOD: &str = r#"{"proposals":[{"kind":"rewrite","target":"S1","expected_text":"Je suis toujours en avance sur mes regrets.","replacement":"Je suis toujours en avance sur mes regrets, Armand.","rationale":"Nomme Armand.","statement":"suggestion","citations":[{"span":"S1","quote":"toujours en avance"}]}]}"#;

fn provider(locality: Locality, answer: &'static str) -> SimulatedProvider {
    let info = ProviderInfo { provider_id: "sim".into(), model: "sim-1".into(), locality };
    SimulatedProvider::new(info, move |_: &AiRequest| Ok(answer.to_string()))
}

fn key() -> ProviderKey {
    ProviderKey { provider_id: "sim".into(), model: "sim-1".into() }
}

fn all_scopes() -> [Scope; 3] {
    [Scope::Selection, Scope::Scene, Scope::Bible]
}

fn gateway_with_consent() -> Gateway {
    let mut g = Gateway::default();
    g.consent.grant(key(), all_scopes());
    g
}

#[test]
fn with_consent_the_pipeline_returns_validated_proposals_and_audits_the_exchange() {
    let mut g = gateway_with_consent();
    let p = provider(Locality::Remote, GOOD);
    let req = request(&doc(), TaskKind::Rewrite);
    let outcome = g.run(&p, &req, &CancelToken::default()).expect("ran");
    assert_eq!(outcome.report.accepted.len(), 1);

    let entry = &g.audit[0];
    assert_eq!(entry.result, AuditResult::Done { accepted: 1, rejected: 0 });
    assert_eq!(entry.spans.len(), 4);
    assert_eq!(entry.scopes.len(), 3);
    assert_eq!(entry.payload_sha256.len(), 64);
    assert!(entry.bytes > 0 && entry.estimated_tokens > 0);
}

#[test]
fn without_consent_nothing_reaches_the_provider() {
    let mut g = Gateway::default();
    let p = provider(Locality::Remote, GOOD);
    let err = g.run(&p, &request(&doc(), TaskKind::Rewrite), &CancelToken::default()).err().expect("refused");
    assert!(matches!(err, GatewayError::ConsentRequired(ref m) if m.len() == 3));
    assert_eq!(p.calls(), 0);
    assert!(matches!(g.audit[0].result, AuditResult::Refused(_)), "a refusal is audited too");
}

#[test]
fn consent_is_per_scope_per_provider_and_per_model_and_revocable() {
    let mut g = Gateway::default();
    g.consent.grant(key(), [Scope::Selection, Scope::Scene]);
    let p = provider(Locality::Remote, GOOD);
    let req = request(&doc(), TaskKind::Rewrite);
    let err = g.run(&p, &req, &CancelToken::default()).err().expect("bible scope not granted");
    assert!(matches!(err, GatewayError::ConsentRequired(ref m) if m == &[Scope::Bible]));

    g.consent.grant(key(), [Scope::Bible]);
    let other_model =
        SimulatedProvider::new(ProviderInfo { provider_id: "sim".into(), model: "sim-2".into(), locality: Locality::Remote }, |_: &AiRequest| {
            Ok(GOOD.to_string())
        });
    assert!(
        matches!(g.run(&other_model, &req, &CancelToken::default()), Err(GatewayError::ConsentRequired(_))),
        "another model needs its own consent"
    );
    assert_eq!(other_model.calls(), 0);

    assert!(g.run(&p, &req, &CancelToken::default()).is_ok());
    g.consent.revoke(&key());
    assert!(matches!(g.run(&p, &req, &CancelToken::default()), Err(GatewayError::ConsentRequired(_))));
    assert_eq!(p.calls(), 1);
}

#[test]
fn local_only_mode_refuses_every_remote_provider_even_with_consent() {
    let mut g = gateway_with_consent();
    g.consent.local_only = true;
    let remote = provider(Locality::Remote, GOOD);
    let req = request(&doc(), TaskKind::Rewrite);
    assert!(matches!(g.run(&remote, &req, &CancelToken::default()), Err(GatewayError::LocalOnly(_))));
    assert_eq!(remote.calls(), 0);
    let local = provider(Locality::Local, GOOD);
    assert!(g.run(&local, &req, &CancelToken::default()).is_ok());
}

#[test]
fn a_local_provider_needs_no_grant_because_nothing_leaves_the_machine() {
    let mut g = Gateway::default();
    let local = provider(Locality::Local, GOOD);
    assert!(g.run(&local, &request(&doc(), TaskKind::Rewrite), &CancelToken::default()).is_ok());
    assert_eq!(g.audit[0].locality, Locality::Local);
}

#[test]
fn budget_caps_refuse_before_sending_and_count_what_was_sent() {
    let req = request(&doc(), TaskKind::Rewrite);
    let estimate = estimate_tokens(render_prompt(&req).len());
    let p = provider(Locality::Remote, GOOD);

    let mut g = gateway_with_consent();
    g.budget = Some(Budget::new(estimate - 1, 10, 10_000));
    assert!(matches!(g.run(&p, &req, &CancelToken::default()), Err(GatewayError::Budget(BudgetError::RequestTooLarge { .. }))));
    g.budget = Some(Budget::new(estimate, 10, 10_000));
    assert!(g.run(&p, &req, &CancelToken::default()).is_ok(), "exactly at the per-request cap is allowed");

    let mut g = gateway_with_consent();
    g.budget = Some(Budget::new(estimate, 1, 10_000));
    assert!(g.run(&p, &req, &CancelToken::default()).is_ok());
    assert!(matches!(g.run(&p, &req, &CancelToken::default()), Err(GatewayError::Budget(BudgetError::DailyRequests { max: 1 }))));
    assert_eq!(g.budget.as_ref().map(Budget::used_requests), Some(1));

    let mut g = gateway_with_consent();
    g.budget = Some(Budget::new(estimate, 10, estimate + estimate - 1));
    assert!(g.run(&p, &req, &CancelToken::default()).is_ok());
    assert!(matches!(g.run(&p, &req, &CancelToken::default()), Err(GatewayError::Budget(BudgetError::DailyTokens { .. }))));
    assert_eq!(p.calls(), 3, "refused requests never called the provider");
}

#[test]
fn the_author_instruction_counts_against_the_request_cap() {
    let mut req = request(&doc(), TaskKind::Rewrite);
    let pack_only = req.pack.estimated_tokens();
    req.instruction = "x".repeat(3_000);
    let p = provider(Locality::Remote, GOOD);
    let mut g = gateway_with_consent();
    g.budget = Some(Budget::new(pack_only + 10, 10, 100_000));
    assert!(matches!(g.run(&p, &req, &CancelToken::default()), Err(GatewayError::Budget(BudgetError::RequestTooLarge { .. }))));
    assert_eq!(p.calls(), 0);
}

struct Denying;

impl AiProvider for Denying {
    fn info(&self) -> ProviderInfo {
        ProviderInfo { provider_id: "sim".into(), model: "sim-1".into(), locality: Locality::Remote }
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
    let mut g = gateway_with_consent();
    g.run(&Denying, &request(&doc(), TaskKind::Rewrite), &CancelToken::default()).expect("answered");
    assert_eq!(g.audit[0].denied_tool_requests, 3);
}

#[test]
fn a_failed_provider_call_is_audited_and_leaves_no_proposal() {
    let mut g = gateway_with_consent();
    let info = ProviderInfo { provider_id: "sim".into(), model: "sim-1".into(), locality: Locality::Remote };
    let p = SimulatedProvider::new(info, |_: &AiRequest| Err(ProviderError::Timeout));
    let err = g.run(&p, &request(&doc(), TaskKind::Rewrite), &CancelToken::default()).err().expect("failed");
    assert!(matches!(err, GatewayError::Provider(ProviderError::Timeout)));
    assert!(matches!(g.audit[0].result, AuditResult::Failed(_)));
}

#[test]
fn a_response_with_too_many_proposals_is_rejected_whole_and_audited() {
    let one = r#"{"kind":"analysis","rationale":"r","statement":"hypothesis","citations":[{"span":"S1","quote":"toujours"}]}"#;
    let six: &'static str = Box::leak(format!(r#"{{"proposals":[{}]}}"#, [one; 6].join(",")).into_boxed_str());
    let mut g = gateway_with_consent();
    let p = provider(Locality::Remote, six);
    let err = g.run(&p, &request(&doc(), TaskKind::Analysis), &CancelToken::default()).err().expect("rejected");
    assert!(matches!(err, GatewayError::Response(_)));
    assert!(matches!(g.audit[0].result, AuditResult::Failed(_)));
}
