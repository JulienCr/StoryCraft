mod common;

use common::*;
use serde_json::{Value, json};
use storycraft_ai::consent::ProviderKey;
use storycraft_ai::diff;
use storycraft_ai::doc::{Block, Doc, text_hash};
use storycraft_ai::gateway::{Gateway, GatewayError};
use storycraft_ai::pack::{OffsetMap, PackBuilder, PackError, PackLimits, Scope, SpanRole, has_hidden_controls, strip_hidden};
use storycraft_ai::prompt::{NOTES_LABEL, render_prompt};
use storycraft_ai::proposal::{ProposalBody, Rejection, validate};
use storycraft_ai::provider::{AiRequest, Locality, RequestLimits, TaskKind};
use storycraft_ai::settings::AiCeiling;
use storycraft_ai::sim::SimulatedProvider;

const HIDDEN: &[char] =
    &['\u{200B}', '\u{200C}', '\u{200D}', '\u{200E}', '\u{200F}', '\u{2060}', '\u{FEFF}', '\u{061C}', '\u{202A}', '\u{202E}', '\u{2066}', '\u{2069}'];

fn request_from(doc: &Doc, pack_of: impl FnOnce(PackBuilder<'_>) -> PackBuilder<'_>) -> AiRequest {
    let builder = pack_of(PackBuilder::new(doc, PackLimits::default()));
    AiRequest {
        request_id: "req-1".into(),
        task: TaskKind::Rewrite,
        instruction: "Plus vif".into(),
        pack: builder.build().expect("pack"),
        limits: RequestLimits::default(),
    }
}

fn single_block_doc(text: &str) -> Doc {
    Doc { document_id: "doc-1".into(), revision: 9, blocks: vec![Block { block_id: "b1".into(), scene_id: "s1".into(), text: text.into() }] }
}

fn rewrite_of(expected: &str, replacement: &str, quote: &str) -> storycraft_ai::wire::WireResponse {
    wire(json!({ "proposals": [{
        "kind": "rewrite", "target": "S1", "expected_text": expected, "replacement": replacement,
        "rationale": "Test.", "statement": "suggestion", "citations": [{ "span": "S1", "quote": quote }]
    }]}))
}

#[test]
fn the_pack_limits_are_exact_at_max_and_max_plus_one() {
    let d = single_block_doc("0123456789");
    let at = |max_bytes| PackBuilder::new(&d, PackLimits { max_spans: 1, max_bytes }).target("b1").and_then(PackBuilder::build);
    assert!(at(10).is_ok());
    assert_eq!(at(9).err(), Some(PackError::TooLarge { bytes: 10, max: 9 }));
    let spans = |max_spans| {
        PackBuilder::new(&d, PackLimits { max_spans, max_bytes: 1_000 }).target("b1").and_then(|b| b.neighbour("b1")).and_then(PackBuilder::build)
    };
    assert!(spans(2).is_ok());
    assert_eq!(spans(1).err(), Some(PackError::TooManySpans { count: 2, max: 1 }));
    assert_eq!(spans(0).err(), Some(PackError::TooManySpans { count: 2, max: 0 }));
}

// ---- star 11: private notes travel in a delimited section ----

fn note_request(d: &Doc) -> AiRequest {
    request_from(d, |b| {
        let b = b.target("b2").and_then(|b| b.neighbour("b1")).expect("blocks");
        b.note(fact_source("note-1"), "Rappel : la scène 4 est un flashback.")
            .private_note(fact_source("note-2"), "SECRET : Armand est le fils de la Comtesse.")
    })
}

#[test]
fn private_notes_travel_in_a_labelled_section_apart_from_the_manuscript() {
    let req = note_request(&doc());
    let payload: Value = serde_json::from_str(&render_prompt(&req)).expect("payload is JSON");

    let manuscript: Vec<&str> = payload["DATA"]["spans"].as_array().expect("spans").iter().filter_map(|s| s["text"].as_str()).collect();
    assert_eq!(manuscript.len(), 2, "only the script passages stay in the manuscript list");
    assert!(manuscript.iter().all(|t| !t.contains("SECRET") && !t.contains("flashback")));

    let notes = &payload["DATA"]["notes"];
    assert_eq!(notes["label"], NOTES_LABEL);
    let spans = notes["spans"].as_array().expect("notes spans");
    assert_eq!(spans.len(), 2);
    assert_eq!((spans[0]["id"].as_str(), spans[0]["private"].as_bool()), (Some("S3"), Some(false)));
    assert_eq!((spans[1]["id"].as_str(), spans[1]["private"].as_bool()), (Some("S4"), Some(true)));
    assert!(spans[1]["text"].as_str().is_some_and(|t| t.contains("SECRET : Armand est le fils")), "the private note is sent");
    assert!(spans.iter().all(|s| s["role"] == "note"));
    assert!(req.pack.scopes().contains(&Scope::PrivateNotes));
}

#[test]
fn a_pack_without_notes_has_no_notes_section() {
    let payload: Value = serde_json::from_str(&render_prompt(&request(&doc(), TaskKind::Rewrite))).expect("JSON");
    assert!(payload["DATA"].get("notes").is_none());
}

#[test]
fn private_notes_obey_the_ceiling_and_the_grant() {
    let d = doc();
    let req = note_request(&d);
    let key = ProviderKey { provider_id: "sim".into(), model: "sim-1".into(), endpoint: None };
    let remote = SimulatedProvider::new(info(Locality::Remote), |_: &AiRequest| Ok(GOOD.to_string()));
    let run = |g: &Gateway| g.run(&remote, &req, &Default::default());

    let g = Gateway::new(AiCeiling::Allowed);
    g.grant(key.clone(), [Scope::Selection, Scope::Scene, Scope::Notes]);
    assert!(
        matches!(run(&g), Err(GatewayError::ConsentRequired(ref m)) if m == &[Scope::PrivateNotes]),
        "the private-notes scope is asked for on its own"
    );
    assert_eq!(remote.calls(), 0);

    g.grant(key.clone(), [Scope::PrivateNotes]);
    assert!(run(&g).is_ok());
    assert_eq!(remote.calls(), 1);
    let audit = g.audit_snapshot();
    assert!(audit[0].scopes.contains(&Scope::PrivateNotes));
    assert!(audit[0].spans.iter().any(|s| s.role == SpanRole::Note), "the notes are in the manifest");

    g.set_ceiling(AiCeiling::Off);
    assert!(matches!(run(&g), Err(GatewayError::AiOff)));
    g.set_ceiling(AiCeiling::LocalOnly);
    assert!(matches!(run(&g), Err(GatewayError::LocalOnly(_))));
    assert_eq!(remote.calls(), 1, "neither a lower ceiling nor a missing grant sends the notes");
}

#[test]
fn a_note_is_never_an_editable_target_and_its_bytes_count_against_the_pack_cap() {
    let d = doc();
    let req = note_request(&d);
    let response = rewrite_of("SECRET : Armand", "x", "SECRET");
    let mut wrong_target = response.clone();
    wrong_target.proposals[0].target = Some("S4".into());
    wrong_target.proposals[0].citations[0].span = "S4".into();
    let report = validate(&req, &wrong_target, &info(Locality::Remote)).expect("validated");
    assert_eq!(report.rejected[0].reason, Rejection::TargetNotEditable("S4".into()));

    let without = request_from(&d, |b| b.target("b2").expect("b2")).pack.total_bytes();
    assert!(req.pack.total_bytes() > without + "SECRET : Armand est le fils de la Comtesse.".len());
}

// ---- star 16: hidden characters are stripped from the sent copy, the manuscript is untouched ----

#[test]
fn hidden_characters_are_stripped_from_the_sent_copy_with_a_warning_and_the_manuscript_is_untouched() {
    for c in HIDDEN.iter().copied().chain(['\u{E0041}', '\u{E007F}']) {
        let text = format!("LA COMTESSE: Je suis{c} toujours{c}{c} en avance.");
        let d = single_block_doc(&text);
        let before = d.clone();
        let req = request_from(&d, |b| b.target("b1").expect("b1"));

        assert_eq!(req.pack.spans[0].text, "LA COMTESSE: Je suis toujours en avance.", "U+{:04X}", c as u32);
        assert_eq!(req.pack.warnings.len(), 1);
        assert_eq!(req.pack.warnings[0].stripped_chars, 3, "counted in characters");
        assert_eq!(req.pack.warnings[0].alias, "S1");
        assert_eq!(req.pack.warnings[0].source.block_id, "b1");
        assert!(!has_hidden_controls(&render_prompt(&req)), "nothing hidden reaches the wire: U+{:04X}", c as u32);
        assert_eq!(d, before, "the manuscript is never modified");
        assert_eq!(req.pack.spans[0].text_hash, text_hash(&text), "staleness is judged on the real text");
    }
}

#[test]
fn bible_and_note_passages_are_stripped_too_and_clean_text_raises_no_warning() {
    let d = single_block_doc("Texte propre.");
    let req = request_from(&d, |b| {
        b.target("b1")
            .expect("b1")
            .bible_fact(fact_source("fact"), "fait\u{200B}canon")
            .note(fact_source("n1"), "note\u{202E}piégée")
            .private_note(fact_source("n2"), "privée\u{E0041}")
    });
    let texts: Vec<&str> = req.pack.spans.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(texts, ["Texte propre.", "faitcanon", "notepiégée", "privée"]);
    let warned: Vec<&str> = req.pack.warnings.iter().map(|w| w.alias.as_str()).collect();
    assert_eq!(warned, ["S2", "S3", "S4"], "the clean span has no warning");
}

#[test]
fn the_warning_reaches_the_result_and_the_audit() {
    let d = single_block_doc("LA COMTESSE: Je suis toujours\u{200B} en avance sur mes regrets.");
    let req = request_from(&d, |b| b.target("b1").expect("b1"));
    let g = Gateway::new(AiCeiling::Allowed);
    g.grant(ProviderKey { provider_id: "sim".into(), model: "sim-1".into(), endpoint: None }, [Scope::Selection]);
    let provider = SimulatedProvider::new(info(Locality::Remote), |_: &AiRequest| Ok(r#"{"proposals":[]}"#.to_string()));
    let outcome = g.run(&provider, &req, &Default::default()).expect("ran");
    assert_eq!(outcome.warnings.len(), 1);
    assert_eq!(outcome.warnings[0].stripped_chars, 1);
    assert_eq!(g.audit_snapshot()[0].warnings, outcome.warnings, "the journal carries the same warning");
}

/// Real text with hidden characters between kept ones: the sent copy is "ABCDEFGH".
fn hidden_between() -> String {
    "AB\u{200B}CD\u{E0041}\u{E0042}EF\u{200D}GH".to_string()
}

#[test]
fn a_range_in_the_sent_copy_maps_back_to_the_exact_real_text() {
    let real = hidden_between();
    let d = single_block_doc(&real);
    let req = request_from(&d, |b| b.target("b1").expect("b1"));
    assert_eq!(req.pack.spans[0].text, "ABCDEFGH");

    for (expected, real_start) in [("AB", 0), ("CD", 5), ("EF", 15), ("GH", 20), ("A", 0), ("H", 21), ("D", 6), ("E", 15)] {
        let report = validate(&req, &rewrite_of(expected, "xy", expected), &info(Locality::Remote)).expect("validated");
        let ProposalBody::Rewrite(anchor) = &report.accepted.first().unwrap_or_else(|| panic!("{expected} rejected: {:?}", report.rejected)).body
        else {
            panic!("a rewrite");
        };
        assert_eq!((anchor.start_byte, anchor.end_byte), (real_start, real_start + expected.len()), "{expected}");
        assert_eq!(&real[anchor.start_byte..anchor.end_byte], expected, "the real slice is exactly the quote");
        assert_eq!(anchor.block_text_hash, text_hash(&real));
    }
}

#[test]
fn a_range_covering_a_stripped_character_is_rejected_and_other_ranges_map_back_exactly() {
    let real = hidden_between();
    let d = single_block_doc(&real);
    let req = request_from(&d, |b| b.target("b1").expect("b1"));
    for covering in ["BC", "ABCD", "DE", "CDEF", "FG", "ABCDEFGH"] {
        let report = validate(&req, &rewrite_of(covering, "xy", covering), &info(Locality::Remote)).expect("validated");
        assert!(report.accepted.is_empty(), "{covering} spans a hidden character");
        assert_eq!(report.rejected[0].reason, Rejection::RangeCoversHiddenCharacters, "{covering}");
    }
}

#[test]
fn applying_a_mapped_proposal_keeps_the_hidden_characters_that_were_not_covered() {
    let real = hidden_between();
    let mut d = single_block_doc(&real);
    let req = request_from(&d, |b| b.target("b1").expect("b1"));
    let report = validate(&req, &rewrite_of("CD", "cd", "CD"), &info(Locality::Remote)).expect("validated");
    let proposal = &report.accepted[0];
    let before = d.clone();

    let change = diff::apply(proposal, &mut d).expect("fresh against the real text");
    assert_eq!(d.block("b1").map(|b| b.text.as_str()), Some("AB\u{200B}cd\u{E0041}\u{E0042}EF\u{200D}GH"));
    diff::undo(&change, &mut d).expect("undo");
    assert_eq!(d, before);
}

#[test]
fn an_anchor_whose_range_does_not_hold_the_expected_text_is_refused_not_applied() {
    let d = single_block_doc("LA COMTESSE: Je suis là 🎭.");
    let req = request_from(&d, |b| b.target("b1").expect("b1"));
    let report = validate(&req, &rewrite_of("Je suis là", "Je reste là", "Je suis"), &info(Locality::Remote)).expect("validated");
    let mut proposal = report.accepted[0].clone();
    let emoji = d.block("b1").map(|b| b.text.find('🎭')).flatten().expect("emoji");
    for (start, end) in [(emoji + 1, emoji + 2), (0, 5), (1_000, 1_010)] {
        if let ProposalBody::Rewrite(anchor) = &mut proposal.body {
            (anchor.start_byte, anchor.end_byte) = (start, end);
        }
        let mut target = d.clone();
        assert_eq!(diff::apply(&proposal, &mut target), Err(diff::Stale::TextChanged), "{start}..{end}");
        assert_eq!(target, d, "nothing is written");
    }
}

#[test]
fn removing_a_joiner_splits_a_zwj_emoji_and_a_quote_across_it_is_rejected() {
    let d = single_block_doc("ELLE: 👨\u{200D}👩 arrivent.");
    let req = request_from(&d, |b| b.target("b1").expect("b1"));
    assert_eq!(req.pack.spans[0].text, "ELLE: 👨👩 arrivent.");
    let report = validate(&req, &rewrite_of("👨👩", "🙂", "ELLE"), &info(Locality::Remote)).expect("validated");
    assert_eq!(report.rejected[0].reason, Rejection::RangeCoversHiddenCharacters);
    let ok = validate(&req, &rewrite_of("arrivent.", "partent.", "ELLE"), &info(Locality::Remote)).expect("validated");
    assert_eq!(ok.accepted.len(), 1, "the text after the emoji still anchors");
}

/// Oracle: every char-aligned range of the sent copy either maps to the identical real slice, or covers a removal.
#[test]
fn every_range_of_the_sent_copy_maps_to_the_identical_real_slice_or_is_refused() {
    let real = "\u{FEFF}A\u{200B}\u{200C}é🎭\u{E0041}B\u{202E}\u{202E}C 🙂D\u{2060}";
    let (sent, map, count) = strip_hidden(real);
    assert_eq!(sent, "Aé🎭BC 🙂D");
    assert_eq!(count, 7);
    let bounds: Vec<usize> = sent.char_indices().map(|(i, _)| i).chain([sent.len()]).collect();
    let mut mapped = 0;
    for (n, &start) in bounds.iter().enumerate() {
        for &end in &bounds[n + 1..] {
            let slice = &sent[start..end];
            // Hidden characters sat between these neighbours in the real text.
            let covers = ["Aé", "🎭B", "BC"].iter().any(|pair| slice.contains(pair));
            match map.to_real(start, end) {
                Some((rs, re)) => {
                    assert!(!covers, "{start}..{end} ({slice:?}) covers a removal but was mapped");
                    assert_eq!(real.get(rs..re), Some(slice), "{start}..{end}");
                    mapped += 1;
                }
                None => assert!(covers, "{start}..{end} ({slice:?}) was refused but covers nothing hidden"),
            }
        }
    }
    assert!(mapped > 10, "the oracle exercised real mappings");
}

#[test]
fn an_unmodified_text_maps_to_itself_and_an_empty_range_is_refused() {
    let (sent, map, count) = strip_hidden("Rien à retirer 🎭.");
    assert_eq!((sent.as_str(), count, map.is_empty()), ("Rien à retirer 🎭.", 0, true));
    assert_eq!(map.to_real(2, 9), Some((2, 9)));
    assert_eq!(map.to_real(4, 4), None);
    assert_eq!(map.to_real(5, 4), None);
    assert_eq!(OffsetMap::default().to_real(0, 1), Some((0, 1)));
}

#[test]
fn hidden_characters_in_the_model_output_are_still_refused() {
    let d = single_block_doc("LA COMTESSE: Je suis toujours en avance.");
    let req = request_from(&d, |b| b.target("b1").expect("b1"));
    for c in HIDDEN {
        let replacement = format!("Je suis{c} en retard.");
        let report =
            validate(&req, &rewrite_of("Je suis toujours en avance.", &replacement, "toujours"), &info(Locality::Remote)).expect("validated");
        assert_eq!(report.rejected[0].reason, Rejection::HiddenControlCharacters, "U+{:04X}", *c as u32);
    }
}
