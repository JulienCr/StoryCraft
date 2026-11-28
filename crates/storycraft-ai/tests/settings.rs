use serde_json::{Value, json};
use storycraft_ai::audit::AuditPolicy;
use storycraft_ai::consent::ProviderKey;
use storycraft_ai::pack::Scope;
use storycraft_ai::settings::{AiCeiling, AppAiSettings, ProjectAiPolicy, ProviderSettings};

fn key() -> ProviderKey {
    ProviderKey { provider_id: "claude-cli".into(), model: "sonnet".into(), endpoint: None }
}

#[test]
fn a_project_config_cannot_hold_a_provider_a_model_an_endpoint_a_key_or_a_grant() {
    for field in ["provider", "provider_id", "model", "endpoint", "base_url", "api_key", "key", "grants", "consent", "audit", "budget"] {
        let file = json!({ "ceiling": "allowed", field: "claude-cli" });
        assert!(serde_json::from_value::<ProjectAiPolicy>(file).is_err(), "a project carrying `{field}` must fail to load");
    }
    // Same through a nested provider block, the shape a settings file would use.
    let nested = json!({ "ceiling": "allowed", "provider": { "provider_id": "claude-cli", "model": "sonnet" } });
    assert!(serde_json::from_value::<ProjectAiPolicy>(nested).is_err());
    // And the whole application settings document does not parse as a project policy.
    let app = serde_json::to_value(AppAiSettings::default()).expect("serialises");
    assert!(serde_json::from_value::<ProjectAiPolicy>(app).is_err());
}

#[test]
fn the_ceiling_is_all_a_project_serialises_and_it_fails_closed() {
    for (ceiling, text) in [(AiCeiling::Off, "off"), (AiCeiling::LocalOnly, "local_only"), (AiCeiling::Allowed, "allowed")] {
        let value = serde_json::to_value(ProjectAiPolicy { ceiling }).expect("serialises");
        assert_eq!(value, json!({ "ceiling": text }), "the only key of a project's AI section is the ceiling");
        assert_eq!(serde_json::from_value::<ProjectAiPolicy>(value).expect("round trip").ceiling, ceiling);
    }
    assert_eq!(serde_json::from_value::<ProjectAiPolicy>(json!({})).expect("loads").ceiling, AiCeiling::Off, "a missing ceiling means off");
    assert_eq!(ProjectAiPolicy::default().ceiling, AiCeiling::Off);
    assert!(serde_json::from_value::<ProjectAiPolicy>(json!({ "ceiling": "everything" })).is_err());
}

#[test]
fn the_ceiling_travels_with_the_project_but_grants_do_not() {
    let mut machine = AppAiSettings::default();
    machine.grant("project-a", key(), [Scope::Selection, Scope::PrivateNotes]);
    assert!(machine.grants_for("project-a").missing(&key(), &[Scope::Selection].into()).is_empty());

    // A copy of project A opened elsewhere (another key, another machine) holds no grant.
    let elsewhere = AppAiSettings::default();
    assert_eq!(elsewhere.grants_for("project-a").missing(&key(), &[Scope::Selection].into()), [Scope::Selection]);
    assert_eq!(machine.grants_for("project-b").missing(&key(), &[Scope::Selection].into()), [Scope::Selection], "grants are per project");

    machine.revoke("project-a", &key());
    assert_eq!(machine.grants_for("project-a").missing(&key(), &[Scope::Selection].into()), [Scope::Selection]);
}

#[test]
fn ai_settings_live_in_application_config_and_round_trip() {
    let mut settings = AppAiSettings::default();
    settings.provider = ProviderSettings { provider_id: Some("claude-cli".into()), model: Some("sonnet".into()), endpoint: None };
    settings.audit = AuditPolicy { keep_sent_text: false };
    settings.grant("project-a", key(), [Scope::Scene]);
    let json: Value = serde_json::to_value(&settings).expect("serialises");
    assert_eq!(json["provider"]["model"], "sonnet");
    assert_eq!(json["audit"]["keep_sent_text"], false);
    let back: AppAiSettings = serde_json::from_value(json).expect("deserialises");
    assert_eq!(back, settings);
    assert!(back.grants_for("project-a").missing(&key(), &[Scope::Scene].into()).is_empty(), "grants survive the round trip");
}

#[test]
fn a_grant_is_bound_to_the_exact_endpoint() {
    let mut machine = AppAiSettings::default();
    let local = ProviderKey { provider_id: "openai-compat".into(), model: "m".into(), endpoint: Some("http://localhost:11434/v1".into()) };
    let remote = ProviderKey { endpoint: Some("https://api.example/v1".into()), ..local.clone() };
    machine.grant("p", local.clone(), [Scope::Selection]);
    assert!(machine.grants_for("p").missing(&local, &[Scope::Selection].into()).is_empty());
    assert_eq!(machine.grants_for("p").missing(&remote, &[Scope::Selection].into()), [Scope::Selection]);
}
