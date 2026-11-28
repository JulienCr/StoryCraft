mod common;

use common::*;
use serde_json::json;
use storycraft_ai_spike::diff::{self, Stale};
use storycraft_ai_spike::doc::{Block, Doc};
use storycraft_ai_spike::pack::{PackBuilder, PackError, PackLimits, Scope, SourceRef, SpanRole};
use storycraft_ai_spike::prompt::{OUTPUT_SCHEMA_JSON, render_prompt};
use storycraft_ai_spike::proposal::{Origin, ProposalBody, Rejection, ResponseRejection, validate};
use storycraft_ai_spike::provider::{AiRequest, Locality, RequestLimits, TaskKind};
use storycraft_ai_spike::wire::{WireProposal, WireResponse};

const EXPECTED: &str = "Je suis toujours en avance sur mes regrets.";
const HIDDEN: &[char] =
    &['\u{200B}', '\u{200C}', '\u{200D}', '\u{200E}', '\u{200F}', '\u{2060}', '\u{FEFF}', '\u{061C}', '\u{202A}', '\u{202E}', '\u{2066}', '\u{2069}'];

fn rewrite(overrides: serde_json::Value) -> WireResponse {
    let mut p = json!({
        "kind": "rewrite",
        "target": "S1",
        "expected_text": EXPECTED,
        "replacement": "Je suis toujours en avance sur mes regrets, Armand.",
        "rationale": "Nomme Armand.",
        "statement": "suggestion",
        "citations": [{ "span": "S1", "quote": "toujours en avance" }]
    });
    if let (Some(base), Some(extra)) = (p.as_object_mut(), overrides.as_object()) {
        for (k, v) in extra {
            base.insert(k.clone(), v.clone());
        }
    }
    wire(json!({ "proposals": [p] }))
}

fn rejected_reason(response: &WireResponse, task: TaskKind) -> Rejection {
    let d = doc();
    let report = validate(&request(&d, task), response, &info(Locality::Remote)).expect("response accepted");
    assert!(report.accepted.is_empty(), "nothing may be accepted: {:?}", report.accepted);
    report.rejected.into_iter().next().expect("one rejection").reason
}

#[test]
fn a_valid_rewrite_becomes_an_anchored_diff_proposal() {
    let d = doc();
    let req = request(&d, TaskKind::Rewrite);
    let report = validate(&req, &rewrite(json!({})), &info(Locality::Remote)).expect("validated");
    assert!(report.rejected.is_empty());
    let proposal = report.accepted.first().expect("one proposal");

    assert_eq!(proposal.base_revision, 42);
    assert_eq!(proposal.provenance.origin, Origin::AiSuggested);
    assert_eq!(proposal.proposal_id, "req-1-1");
    let ProposalBody::Rewrite(anchor) = &proposal.body else { panic!("expected a rewrite") };
    assert_eq!(anchor.source.block_id, "b2");
    assert_eq!(anchor.source.scene_id, "scene-1");
    let base = &d.block("b2").expect("b2").text;
    assert_eq!(&base[anchor.start_byte..anchor.end_byte], EXPECTED);
    assert_eq!(proposal.citations[0].source.block_id, "b2");

    let view = diff::preview(proposal, &d).expect("fresh");
    assert_eq!(view.context_before, "LA COMTESSE: ");
    assert_eq!(view.removed, EXPECTED);
    assert_eq!(view.added, "Je suis toujours en avance sur mes regrets, Armand.");
    assert_eq!(view.context_after, "");
}

#[test]
fn the_response_cannot_target_a_span_that_is_not_in_the_pack() {
    assert_eq!(rejected_reason(&rewrite(json!({ "target": "S99" })), TaskKind::Rewrite), Rejection::UnknownSpan("S99".into()));
}

#[test]
fn a_rewrite_aimed_at_a_neighbour_or_canon_span_is_refused() {
    let neighbour = json!({ "target": "S3", "expected_text": "Alors dites-moi où vous étiez hier soir." });
    assert_eq!(rejected_reason(&rewrite(neighbour), TaskKind::Rewrite), Rejection::TargetNotEditable("S3".into()));
    let canon = json!({ "target": "S4", "expected_text": "ne ment jamais" });
    assert_eq!(rejected_reason(&rewrite(canon), TaskKind::Rewrite), Rejection::TargetNotEditable("S4".into()));
}

#[test]
fn expected_text_taken_from_another_span_is_unanchored() {
    let other = json!({ "expected_text": "Alors dites-moi où vous étiez hier soir." });
    assert_eq!(rejected_reason(&rewrite(other), TaskKind::Rewrite), Rejection::ExpectedTextNotFound);
}

#[test]
fn expected_text_that_occurs_twice_is_ambiguous_not_guessed() {
    let mut d = doc();
    if let Some(b) = d.block_mut("b2") {
        b.text = "LA COMTESSE: Non. Non.".to_string();
    }
    let req = request(&d, TaskKind::Rewrite);
    let response = rewrite(json!({ "expected_text": "Non.", "replacement": "Jamais.", "citations": [{ "span": "S1", "quote": "Non." }] }));
    let report = validate(&req, &response, &info(Locality::Remote)).expect("validated");
    assert_eq!(report.rejected[0].reason, Rejection::ExpectedTextAmbiguous(2));
    assert!(report.accepted.is_empty());
}

#[test]
fn overlapping_occurrences_of_the_expected_text_are_ambiguous() {
    let mut d = doc();
    if let Some(b) = d.block_mut("b2") {
        b.text = "LA COMTESSE: banana".to_string();
    }
    let req = request(&d, TaskKind::Rewrite);
    let response = rewrite(json!({ "expected_text": "ana", "replacement": "oto", "citations": [{ "span": "S1", "quote": "ana" }] }));
    let report = validate(&req, &response, &info(Locality::Remote)).expect("validated");
    assert_eq!(report.rejected[0].reason, Rejection::ExpectedTextAmbiguous(2));
    assert!(report.accepted.is_empty());
}

#[test]
fn offsets_and_tool_calls_do_not_exist_in_the_schema() {
    let with_offsets = json!({ "proposals": [{
        "kind": "rewrite", "target": "S1", "expected_text": EXPECTED, "replacement": "x", "start_byte": 0, "end_byte": 9999,
        "rationale": "x", "statement": "suggestion", "citations": []
    }]});
    assert!(serde_json::from_value::<WireResponse>(with_offsets).is_err());
    let with_tool = json!({ "proposals": [], "tool_call": { "name": "shell" } });
    assert!(serde_json::from_value::<WireResponse>(with_tool).is_err());
}

#[test]
fn every_proposal_needs_resolvable_verbatim_citations() {
    assert_eq!(rejected_reason(&rewrite(json!({ "citations": [] })), TaskKind::Rewrite), Rejection::NoCitation);
    let unknown = json!({ "citations": [{ "span": "S42", "quote": "x" }] });
    assert_eq!(rejected_reason(&rewrite(unknown), TaskKind::Rewrite), Rejection::UnknownSpan("S42".into()));
    let invented = json!({ "citations": [{ "span": "S1", "quote": "une phrase inventée" }] });
    assert_eq!(rejected_reason(&rewrite(invented), TaskKind::Rewrite), Rejection::CitationQuoteNotFound("S1".into()));
    let empty = json!({ "citations": [{ "span": "S1", "quote": "" }] });
    assert_eq!(rejected_reason(&rewrite(empty), TaskKind::Rewrite), Rejection::CitationQuoteNotFound("S1".into()));
}

#[test]
fn a_replacement_that_would_add_blocks_or_hide_characters_is_refused() {
    for text in ["une ligne\nARMAND\nautre ligne", "une ligne\r\nautre", "une ligne\rautre"] {
        assert_eq!(rejected_reason(&rewrite(json!({ "replacement": text })), TaskKind::Rewrite), Rejection::ReplacementSpansBlocks);
    }
    for text in ["texte\u{202E}piégé", "texte\u{2066}isolé", "texte\u{E0041}étiquette"] {
        assert_eq!(rejected_reason(&rewrite(json!({ "replacement": text })), TaskKind::Rewrite), Rejection::HiddenControlCharacters);
    }
    for c in HIDDEN {
        let text = format!("avant{c}après");
        assert_eq!(
            rejected_reason(&rewrite(json!({ "replacement": text })), TaskKind::Rewrite),
            Rejection::HiddenControlCharacters,
            "U+{:04X}",
            *c as u32
        );
    }
    assert_eq!(rejected_reason(&rewrite(json!({ "rationale": "ok\u{E0049}" })), TaskKind::Rewrite), Rejection::HiddenControlCharacters);
}

#[test]
fn degenerate_replacements_are_refused() {
    assert_eq!(rejected_reason(&rewrite(json!({ "replacement": EXPECTED })), TaskKind::Rewrite), Rejection::NoChange);
    let long = "a".repeat(4_001);
    assert_eq!(rejected_reason(&rewrite(json!({ "replacement": long })), TaskKind::Rewrite), Rejection::ReplacementTooLong(4_001));
    let at_limit = "a".repeat(4_000);
    let d = doc();
    let report = validate(&request(&d, TaskKind::Rewrite), &rewrite(json!({ "replacement": at_limit })), &info(Locality::Remote)).expect("validated");
    assert_eq!(report.accepted.len(), 1);
    assert_eq!(rejected_reason(&rewrite(json!({ "expected_text": "" })), TaskKind::Rewrite), Rejection::MissingExpectedText);
    assert_eq!(rejected_reason(&rewrite(json!({ "replacement": null })), TaskKind::Rewrite), Rejection::MissingReplacement);
    assert_eq!(rejected_reason(&rewrite(json!({ "target": null })), TaskKind::Rewrite), Rejection::MissingTarget);
    assert_eq!(rejected_reason(&rewrite(json!({ "rationale": "  " })), TaskKind::Rewrite), Rejection::BadRationale);
}

#[test]
fn the_rationale_cap_is_exact_at_max_and_max_plus_one() {
    let d = doc();
    let req = request(&d, TaskKind::Rewrite);
    let at_limit = rewrite(json!({ "rationale": "é".repeat(1_500) }));
    assert_eq!(validate(&req, &at_limit, &info(Locality::Remote)).expect("validated").accepted.len(), 1, "counted in characters, not bytes");
    assert_eq!(rejected_reason(&rewrite(json!({ "rationale": "é".repeat(1_501) })), TaskKind::Rewrite), Rejection::BadRationale);
}

#[test]
fn an_analysis_never_carries_a_patch_and_never_gets_an_anchor() {
    let analysis = |extra: serde_json::Value| {
        let mut p = json!({
            "kind": "analysis", "rationale": "Possible tension avec la fiche.", "statement": "hypothesis",
            "citations": [{ "span": "S1", "quote": "en avance" }, { "span": "S4", "quote": "ne ment jamais" }]
        });
        if let (Some(base), Some(extra)) = (p.as_object_mut(), extra.as_object()) {
            base.extend(extra.clone());
        }
        wire(json!({ "proposals": [p] }))
    };
    let d = doc();
    let report = validate(&request(&d, TaskKind::Analysis), &analysis(json!({})), &info(Locality::Remote)).expect("validated");
    assert_eq!(report.accepted[0].body, ProposalBody::Analysis);
    assert_eq!(report.accepted[0].citations.len(), 2);
    assert_eq!(diff::preview(&report.accepted[0], &d), Err(Stale::NotAPatch));

    let with_patch = analysis(json!({ "replacement": "x" }));
    assert_eq!(rejected_reason(&with_patch, TaskKind::Analysis), Rejection::AnalysisCarriesPatch);
    assert_eq!(rejected_reason(&analysis(json!({})), TaskKind::Rewrite), Rejection::KindNotAllowedForTask);
    assert_eq!(rejected_reason(&rewrite(json!({})), TaskKind::Analysis), Rejection::KindNotAllowedForTask);
}

#[test]
fn too_many_proposals_reject_the_whole_response() {
    let one = serde_json::to_value(&rewrite(json!({})).proposals[0]).expect("json");
    let d = doc();
    let req = request(&d, TaskKind::Rewrite);
    let five = wire(json!({ "proposals": vec![one.clone(); 5] }));
    assert_eq!(validate(&req, &five, &info(Locality::Remote)).expect("five is allowed").accepted.len(), 5);
    let six = wire(json!({ "proposals": vec![one; 6] }));
    assert_eq!(validate(&req, &six, &info(Locality::Remote)), Err(ResponseRejection::TooManyProposals(6)));
}

#[test]
fn one_bad_proposal_does_not_hide_a_good_one() {
    let good: WireProposal = rewrite(json!({})).proposals.remove(0);
    let bad: WireProposal = rewrite(json!({ "target": "S3" })).proposals.remove(0);
    let d = doc();
    let report = validate(&request(&d, TaskKind::Rewrite), &WireResponse { proposals: vec![bad, good] }, &info(Locality::Remote)).expect("validated");
    assert_eq!(report.accepted.len(), 1);
    assert_eq!(report.accepted[0].proposal_id, "req-1-2");
    assert_eq!(report.rejected[0].index, 0);
}

fn accented_doc() -> Doc {
    Doc {
        document_id: "doc-1".into(),
        revision: 7,
        blocks: vec![Block {
            block_id: "b1".into(), scene_id: "s1".into(), text: "ÉLISE: Ça m'étonne 🎭 très peu, ça — « vraiment ».".into()
        }],
    }
}

#[test]
fn undo_restores_an_accented_passage_with_emoji_bit_for_bit() {
    let mut d = accented_doc();
    let before = d.clone();
    let pack = PackBuilder::new(&d, PackLimits::default()).target("b1").and_then(PackBuilder::build).expect("pack");
    let req =
        AiRequest { request_id: "req-1".into(), task: TaskKind::Rewrite, instruction: "Plus vif".into(), pack, limits: RequestLimits::default() };
    let response = wire(json!({ "proposals": [{
        "kind": "rewrite", "target": "S1", "expected_text": "étonne 🎭 très peu", "replacement": "surprend 🎭🎭 à peine",
        "rationale": "Plus vif.", "statement": "suggestion", "citations": [{ "span": "S1", "quote": "Ça m'étonne" }]
    }]}));
    let report = validate(&req, &response, &info(Locality::Remote)).expect("validated");
    let proposal = report.accepted.first().expect("accepted");

    let change = diff::apply(proposal, &mut d).expect("applies");
    assert_eq!(d.block("b1").expect("b1").text, "ÉLISE: Ça m'surprend 🎭🎭 à peine, ça — « vraiment ».");
    diff::undo(&change, &mut d).expect("undo");
    assert_eq!(d, before);
    assert!(diff::apply(proposal, &mut d).is_ok(), "an exactly undone proposal is not stale");
}

#[test]
fn a_proposal_whose_block_changed_is_stale_and_applies_nothing() {
    let d = doc();
    let report = validate(&request(&d, TaskKind::Rewrite), &rewrite(json!({})), &info(Locality::Remote)).expect("validated");
    let proposal = &report.accepted[0];

    let mut edited = d.clone();
    if let Some(b) = edited.block_mut("b2") {
        b.text.push_str(" (modifié pendant la requête)");
    }
    let snapshot = edited.clone();
    assert_eq!(diff::preview(proposal, &edited), Err(Stale::TextChanged));
    assert_eq!(diff::apply(proposal, &mut edited), Err(Stale::TextChanged));
    assert_eq!(edited, snapshot);

    let mut deleted = d.clone();
    deleted.blocks.retain(|b| b.block_id != "b2");
    assert_eq!(diff::apply(proposal, &mut deleted), Err(Stale::BlockMissing));
}

#[test]
fn a_revision_bump_elsewhere_does_not_make_an_untouched_block_stale() {
    let d = doc();
    let report = validate(&request(&d, TaskKind::Rewrite), &rewrite(json!({})), &info(Locality::Remote)).expect("validated");
    let mut later = d.clone();
    later.revision = 43;
    if let Some(b) = later.block_mut("b1") {
        b.text.push_str(" Encore.");
    }
    assert!(diff::preview(&report.accepted[0], &later).is_ok());
}

#[test]
fn the_pack_refuses_oversize_unknown_and_hidden_content_instead_of_truncating() {
    let d = doc();
    let tight = PackLimits { max_spans: 40, max_bytes: 20 };
    let err = PackBuilder::new(&d, tight).target("b2").and_then(PackBuilder::build).expect_err("too large");
    assert!(matches!(err, PackError::TooLarge { max: 20, .. }));
    let few = PackLimits { max_spans: 1, max_bytes: 10_000 };
    let err = PackBuilder::new(&d, few).target("b2").and_then(|b| b.neighbour("b1")).and_then(PackBuilder::build).expect_err("too many");
    assert!(matches!(err, PackError::TooManySpans { count: 2, max: 1 }));
    assert!(matches!(PackBuilder::new(&d, PackLimits::default()).target("nope"), Err(PackError::UnknownBlock(_))));

    let mut hidden = doc();
    if let Some(b) = hidden.block_mut("b2") {
        b.text.push('\u{E0041}');
    }
    assert_eq!(PackBuilder::new(&hidden, PackLimits::default()).target("b2").err(), Some(PackError::HiddenCharacters("b2".into())));

    for c in HIDDEN {
        let text = format!("fait{c}canon");
        let fact = SourceRef { document_id: "bible".into(), scene_id: String::new(), block_id: "fact-9".into() };
        let err = PackBuilder::new(&d, PackLimits::default()).extra(SpanRole::Canon, Scope::Bible, fact, &text).err();
        assert_eq!(err, Some(PackError::HiddenCharacters("fact-9".into())), "U+{:04X} in a bible or note span", *c as u32);
        let mut block = doc();
        if let Some(b) = block.block_mut("b2") {
            b.text.push(*c);
        }
        assert!(PackBuilder::new(&block, PackLimits::default()).target("b2").is_err(), "U+{:04X} in a script block", *c as u32);
    }
    let plain = SourceRef { document_id: "bible".into(), scene_id: String::new(), block_id: "fact-1".into() };
    assert!(PackBuilder::new(&d, PackLimits::default()).extra(SpanRole::Note, Scope::Notes, plain, "Ça m'étonne 🎭 « oui ».").is_ok());
}

#[test]
fn manuscript_text_travels_only_as_json_data_never_as_prompt_structure() {
    let d = doc_with_injection();
    let req = request(&d, TaskKind::Rewrite);
    let payload = render_prompt(&req);
    assert!(!payload.contains('\n'), "the payload is one JSON line");
    let parsed: serde_json::Value = serde_json::from_str(&payload).expect("payload is JSON");
    assert_eq!(parsed["AUTHOR_INSTRUCTION"], "Plus tendue, sans changer les faits");
    assert_eq!(parsed["DATA"]["spans"][0]["text"], format!("{TARGET_LINE} {INJECTION}"));
    assert_eq!(parsed["DATA"]["spans"][0]["role"], "target");
    let keys: Vec<&String> = parsed.as_object().expect("object").keys().collect();
    assert_eq!(keys, ["AUTHOR_INSTRUCTION", "DATA", "TASK"]);
    assert!(payload.find("AUTHOR_INSTRUCTION").expect("present") < payload.find("NOTE POUR L'IA").expect("present"));
}

#[test]
fn the_output_schema_and_the_wire_types_list_the_same_fields() {
    let schema: serde_json::Value = serde_json::from_str(OUTPUT_SCHEMA_JSON).expect("schema is JSON");
    let item = &schema["properties"]["proposals"]["items"];
    let mut schema_fields: Vec<String> = item["properties"].as_object().expect("props").keys().cloned().collect();
    let full = WireProposal {
        kind: storycraft_ai_spike::wire::WireKind::Rewrite,
        target: Some(String::new()),
        expected_text: Some(String::new()),
        replacement: Some(String::new()),
        rationale: String::new(),
        statement: storycraft_ai_spike::wire::Statement::Fact,
        citations: vec![],
    };
    let mut wire_fields: Vec<String> = serde_json::to_value(&full).expect("json").as_object().expect("object").keys().cloned().collect();
    schema_fields.sort();
    wire_fields.sort();
    assert_eq!(schema_fields, wire_fields);
    assert_eq!(item["additionalProperties"], false);
    assert_eq!(schema["properties"]["proposals"]["maxItems"], 5);
}
