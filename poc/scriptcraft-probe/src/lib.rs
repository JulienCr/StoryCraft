//! Feasibility tests for ScriptCraft as StoryCraft's screenplay engine.
//! This module is intentionally not a production identity resolver.

#[cfg(test)]
mod tests {
    use scriptcraft_doc::{Element, Script};
    use scriptcraft_fountain::{parse, write};

    const ORIGINAL: &str = include_str!("../../fixtures/theatre-fr.fountain");
    const REORDERED: &str = include_str!("../../fixtures/reordered-fr.fountain");

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct SceneAnchor {
        id: &'static str,
        signature: String,
    }

    // A basic exact signature is sufficient for the reorder spike only.
    // A production resolver needs persisted IDs and edit-tolerant anchors.
    fn signature(script: &Script, scene_index: usize) -> Option<String> {
        let scene = script.scenes().get(scene_index)?.clone();
        let paras = script.paras.get(scene.para..scene.end)?;
        Some(
            paras
                .iter()
                .map(|p| format!("{:?}:{}\n", p.element, p.text))
                .collect::<String>(),
        )
    }

    // Avoid a false match: any ambiguity or missing signature is unresolved.
    fn resolve_unique<'a>(
        signature: &str,
        anchors: &'a [SceneAnchor],
    ) -> Option<&'a str> {
        let mut matching = anchors.iter().filter(|anchor| anchor.signature == signature);
        let first = matching.next()?;
        if matching.next().is_some() {
            return None;
        }
        Some(first.id)
    }

    #[test]
    fn loads_french_fountain_and_layout() {
        let script = parse(ORIGINAL);
        assert_eq!(script.scenes().len(), 2);
        assert!(script.paras.iter().any(|p| {
            p.element == Element::Dialogue && p.text.contains("théâtre")
        }));

        let result = scriptcraft_layout::layout(&script);
        assert!(!result.pages.is_empty());
        assert_eq!(result.para_page.len(), script.paras.len());
    }

    #[test]
    fn semantic_roundtrip() {
        let original = parse(ORIGINAL);
        let serialized = write(&original);
        let restored = parse(&serialized);

        let before = original
            .scenes()
            .iter()
            .map(|s| s.heading.clone())
            .collect::<Vec<_>>();
        let after = restored
            .scenes()
            .iter()
            .map(|s| s.heading.clone())
            .collect::<Vec<_>>();
        assert_eq!(before, after);

        assert!(restored.paras.iter().any(|p| {
            p.element == Element::Dialogue && p.text.contains("théâtre")
        }));
    }

    #[test]
    fn fountain_source_is_not_byte_for_byte_preserved() {
        assert!(ORIGINAL.contains("BONEYARD_SENTINEL"));
        let serialized = write(&parse(ORIGINAL));

        // ScriptCraft intentionally discards ordinary Fountain Boneyard comments.
        assert!(!serialized.contains("BONEYARD_SENTINEL"));
        assert_ne!(serialized.as_bytes(), ORIGINAL.as_bytes());
    }

    #[test]
    fn prototype_scene_anchors_follow_reordering() {
        let original = parse(ORIGINAL);
        let reordered = parse(REORDERED);
        let anchors = vec![
            SceneAnchor {
                id: "scene-kitchen-001",
                signature: signature(&original, 0).expect("kitchen scene"),
            },
            SceneAnchor {
                id: "scene-lounge-002",
                signature: signature(&original, 1).expect("lounge scene"),
            },
        ];

        assert_eq!(
            resolve_unique(
                &signature(&reordered, 0).expect("reordered first scene"),
                &anchors
            ),
            Some("scene-lounge-002"),
        );
        assert_eq!(
            resolve_unique(
                &signature(&reordered, 1).expect("reordered second scene"),
                &anchors
            ),
            Some("scene-kitchen-001"),
        );
    }

    #[test]
    fn ambiguous_or_modified_scenes_do_not_rebind_silently() {
        let original = parse(ORIGINAL);
        let kitchen = signature(&original, 0).expect("kitchen scene");
        let anchors = vec![
            SceneAnchor {
                id: "scene-kitchen-001",
                signature: kitchen.clone(),
            },
            SceneAnchor {
                id: "scene-kitchen-duplicate",
                signature: kitchen.clone(),
            },
        ];
        assert_eq!(resolve_unique(&kitchen, &anchors), None);

        let unique = vec![SceneAnchor {
            id: "scene-kitchen-001",
            signature: kitchen,
        }];

        let modified_text = ORIGINAL.replace(
            "Le théâtre nous attend.",
            "La répétition nous attend.",
        );
        let modified = parse(&modified_text);

        // Missing a match is acceptable; attaching an annotation to the wrong
        // scene would be a data-integrity failure.
        assert_eq!(
            resolve_unique(
                &signature(&modified, 0).expect("modified kitchen scene"),
                &unique,
            ),
            None,
        );
    }
}
