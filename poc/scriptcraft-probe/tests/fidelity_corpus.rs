//! Shared table of Fountain round-trip characterizations (SC-006).
//! Included with `#[path]` by `fidelity_inventory.rs` (one test per row) and `fidelity_spike.rs`
//! (inputs only); as its own test target it holds no test.
#![allow(unused_macros, dead_code)]

/// How `write(parse(input))` relates to `input`; a row's class is asserted by the inventory test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// Output is byte-identical to the input.
    Lossless,
    /// Bytes differ, the output reads back as the same script, and the content survives.
    Normalized,
    /// Bytes differ and the parser already changed the meaning (element, structure, case, anchor).
    SemanticLoss,
    /// Some of the input's content is absent from the output.
    Dropped,
}

/// Rows: `test_name: Class, input => expected_output, [content probes];`.
macro_rules! fidelity_rows {
    ($cb:ident) => {
        $cb! {
            // Boneyard.
            dropped_inline_boneyard_is_removed: Dropped,
                "INT. A - DAY\n\nHello /* hidden */ world.\n" => "INT. A - DAY\n\nHello  world.\n", ["hidden"];
            dropped_own_line_boneyard_block_is_removed: Dropped,
                "INT. A - DAY\n\n/* line1\nline2 */\n\nAction here.\n" => "INT. A - DAY\n\nAction here.\n", ["line1", "line2"];
            dropped_boneyard_spanning_a_blank_line_merges_two_paragraphs: Dropped,
                "INT. A - DAY\n\nFirst /* start\n\nSecond */ end.\n" => "INT. A - DAY\n\nFirst  end.\n", ["start", "Second"];
            dropped_unclosed_boneyard_swallows_the_rest_of_the_file: Dropped,
                "INT. A - DAY\n\nOne.\n\nTwo /* oops\n\nThree.\n\nFour.\n" => "INT. A - DAY\n\nOne.\n\nTwo\n", ["oops", "Three.", "Four."];
            semantic_loss_own_line_boneyard_inside_dialogue_turns_next_line_into_action: SemanticLoss,
                "INT. A\n\nBOB\nHello /* x */ there\n/* y */\nmore\n\nNext\n" => "INT. A\n\nBOB\nHello  there\n\nmore\n\nNext\n", ["more"];

            // Notes.
            lossless_note_on_its_own_line_before_action: Lossless,
                "INT. A - DAY\n\n[[own line]]\nAction.\n" => "INT. A - DAY\n\n[[own line]]\nAction.\n", ["own line"];
            dropped_unclosed_note_swallows_the_rest_of_the_file: Dropped,
                "INT. A - DAY\n\nOne.\n\nTwo [[oops\n\nThree.\n\nFour.\n" => "INT. A - DAY\n\nOne.\n\nTwo\n", ["oops", "Three.", "Four."];
            semantic_loss_inline_note_moves_before_its_paragraph: SemanticLoss,
                "INT. A - DAY\n\nHello [[a note]] world.\n" => "INT. A - DAY\n\n[[a note]]\nHello world.\n", ["a note", "Hello"];
            semantic_loss_multiline_note_is_flattened_and_moved: SemanticLoss,
                "INT. A - DAY\n\nHello [[a\nnote\n\nlong]] world.\n" => "INT. A - DAY\n\n[[a note long]]\nHello world.\n", ["long"];
            semantic_loss_nested_notes_corrupt_the_paragraph_text: SemanticLoss,
                "INT. A\n\nA [[a [[b]] c]] d\n" => "INT. A\n\n[[a [ [b]]\nA c]] d\n", ["c]] d"];
            semantic_loss_note_after_character_cue_moves_before_the_cue: SemanticLoss,
                "INT. A\n\nBOB [[who]]\nHi [[tone]] there\n\nEnd [[at end]]\n" => "INT. A\n\n[[who]]\nBOB\n[[tone]]\nHi there\n\n[[at end]]\nEnd\n", ["who", "tone", "at end"];
            normalized_color_and_tags_notes_become_separate_blocks: Normalized,
                "INT. A\n\n[[color: blue]]\n[[tags: x, y]]\n\nAction\n" => "INT. A\n\n[[color: blue]]\n\n[[tags: x, y]]\n\nAction\n", ["color: blue", "tags: x, y"];
            lossless_shot_and_general_element_notes: Lossless,
                "INT. A\n\n!CLOSE ON KEYS. [[shot]]\n\nPlain general [[general]]\n" => "INT. A\n\n!CLOSE ON KEYS. [[shot]]\n\nPlain general [[general]]\n", ["[[shot]]", "[[general]]"];

            // Sections and synopses.
            lossless_sections_acts_and_sequences: Lossless,
                "# ACT I\n\n## SEQ\n\nINT. A - DAY\n\nHi.\n\n### deep\n" => "# ACT I\n\n## SEQ\n\nINT. A - DAY\n\nHi.\n\n### deep\n", ["ACT I", "SEQ", "deep"];
            lossless_section_with_synopsis: Lossless,
                "# ACT I\n\n= the act\n\nINT. A\n\nHi\n" => "# ACT I\n\n= the act\n\nINT. A\n\nHi\n", ["the act"];
            normalized_multi_line_synopsis_is_joined: Normalized,
                "INT. A - DAY\n\n= synopsis one\n= two\n\nAction.\n" => "INT. A - DAY\n\n= synopsis one two\n\nAction.\n", ["synopsis one"];
            semantic_loss_section_line_inside_dialogue_becomes_dialogue_text: SemanticLoss,
                "INT. A\n\nBOB\nHi\n# SEC\nthere\n" => "INT. A\n\nBOB\nHi # SEC there\n", ["SEC"];

            // Title page.
            lossless_title_page_known_keys: Lossless,
                "Title: Foo\nAuthor: Bar\nDraft date: 1/1\n\nINT. A - DAY\n" => "Title: Foo\nAuthor: Bar\nDraft date: 1/1\n\nINT. A - DAY\n", ["Foo", "Bar", "1/1"];
            lossless_title_page_multi_line_value: Lossless,
                "Title:\n    _Foo_\n    Bar\nAuthor: X\n\nINT. A - DAY\n" => "Title:\n    _Foo_\n    Bar\nAuthor: X\n\nINT. A - DAY\n", ["Foo", "Bar"];
            normalized_title_key_case_is_canonicalized: Normalized,
                "TITLE: Foo\nAUTHOR: X\n\nINT. A - DAY\n" => "Title: Foo\nAuthor: X\n\nINT. A - DAY\n", ["Foo", "X"];
            normalized_title_keys_are_reordered: Normalized,
                "Author: B\nTitle: A\n\nINT. A - DAY\n" => "Title: A\nAuthor: B\n\nINT. A - DAY\n", ["A", "B"];
            normalized_repeated_title_key_is_stacked_as_multi_line: Normalized,
                "Title: A\nTitle: B\n\nINT. A - DAY\n" => "Title:\n    A\n    B\n\nINT. A - DAY\n", ["A", "B"];
            normalized_title_only_file_gains_a_blank_line: Normalized,
                "Title: A\n" => "Title: A\n\n", ["Title: A"];
            dropped_unknown_title_key_names_are_lost: Dropped,
                "Title: T\nRevision: 3\nFont: Courier\nContact:\n    Me\n    me@x.org\n\nINT. A\n"
                    => "Title: T\nContact:\n    Me\n    me@x.org\nNotes:\n    3\n    Courier\n\nINT. A\n", ["Revision", "Font"];

            // Forced and special elements.
            lossless_forced_action_bang: Lossless,
                "INT. A - DAY\n\n!SCENE FAKE\n" => "INT. A - DAY\n\n!SCENE FAKE\n", ["!SCENE FAKE"];
            semantic_loss_forced_mixed_case_character_is_uppercased: SemanticLoss,
                "INT. A - DAY\n\n@McCLANE\nYippee\n" => "INT. A - DAY\n\nMCCLANE\nYippee\n", [];
            normalized_lowercase_scene_heading_is_uppercased: Normalized,
                "int. kitchen - day\n\nAction\n" => "INT. KITCHEN - DAY\n\nAction\n", [];
            semantic_loss_centered_text_loses_centering: SemanticLoss,
                "INT. A\n\n>THE END<\n" => "INT. A\n\n!THE END\n", ["THE END"];
            semantic_loss_centered_lines_become_separate_actions: SemanticLoss,
                "INT. A\n\n> A <\n> B <\n\n>C<\n" => "INT. A\n\n!A\n\n!B\n\n!C\n", ["A", "B", "C"];
            semantic_loss_lyrics_lose_marker_and_line_breaks: SemanticLoss,
                "INT. A\n\n~Willy Wonka\n~Second\n" => "INT. A\n\nWilly Wonka Second\n", ["Willy Wonka"];
            dropped_page_break_marker: Dropped,
                "INT. A\n\nAction\n\n===\n\nMore\n" => "INT. A\n\nAction\n\nMore\n", ["==="];
            lossless_dual_dialogue_caret: Lossless,
                "INT. A\n\nBRICK\nHi\n\nSTEEL ^\nHo\n" => "INT. A\n\nBRICK\nHi\n\nSTEEL ^\nHo\n", ["STEEL ^"];
            normalized_forced_transition_space_is_trimmed: Normalized,
                "INT. A\n\nAction\n\n> FADE OUT.\n\nMore\n" => "INT. A\n\nAction\n\n>FADE OUT.\n\nMore\n", ["FADE OUT."];
            normalized_all_caps_action_gains_a_force_mark: Normalized,
                "INT. A\n\nAction\n\nCUT.\n\nFADE OUT\n\nMore\n" => "INT. A\n\nAction\n\n!CUT.\n\n!FADE OUT\n\nMore\n", ["CUT.", "FADE OUT"];
            normalized_ellipsis_action_gains_a_force_mark: Normalized,
                "INT. A\n\n...and then\n" => "INT. A\n\n!...and then\n", ["...and then"];
            lossless_scene_numbers_and_heading_variants: Lossless,
                "INT./EXT. CAR - DAY #12A#\n\nI/E BOAT\n\nEST. CITY\n\nINT CAVE\n\n.FORCED #5#\n"
                    => "INT./EXT. CAR - DAY #12A#\n\nI/E BOAT\n\nEST. CITY\n\nINT CAVE\n\n.FORCED #5#\n", ["#12A#", "#5#"];

            // Line structure: the model has no hard line break inside a paragraph.
            semantic_loss_hard_line_breaks_in_action_are_joined: SemanticLoss,
                "INT. A\n\nline one\nline two\nline three\n" => "INT. A\n\nline one line two line three\n", ["line one"];
            semantic_loss_hard_line_breaks_in_dialogue_are_joined: SemanticLoss,
                "INT. A\n\nBOB\n(beat)\nLine one\nline two\n\nNext\n" => "INT. A\n\nBOB\n(beat)\nLine one line two\n\nNext\n", ["Line one"];
            semantic_loss_two_space_blank_line_in_dialogue_ends_the_dialogue: SemanticLoss,
                "INT. A\n\nBOB\nLine one\n  \nline two\n" => "INT. A\n\nBOB\nLine one\n\nline two\n", ["line two"];
            semantic_loss_lowercase_stage_direction_in_cue_turns_dialogue_into_action: SemanticLoss,
                "INT. A\n\nCLARA, \u{e0} part\nHello\n" => "INT. A\n\nCLARA, \u{e0} part Hello\n", ["Hello"];

            // Whitespace and encoding.
            semantic_loss_leading_indentation_is_trimmed: SemanticLoss,
                "INT. A\n\n   Action indent\n\n\tTabbed\n" => "INT. A\n\nAction indent\n\nTabbed\n", ["Action indent", "Tabbed"];
            normalized_trailing_whitespace_is_trimmed: Normalized,
                "INT. A   \n\nAction   \n\nMore\t\n" => "INT. A\n\nAction\n\nMore\n", ["Action", "More"];
            normalized_blank_line_runs_collapse_to_one: Normalized,
                "INT. A\n\n\n\n\nAction\n\n\n\nMore\n" => "INT. A\n\nAction\n\nMore\n", ["Action", "More"];
            normalized_crlf_becomes_lf: Normalized,
                "INT. A\r\n\r\nAction\r\n" => "INT. A\n\nAction\n", ["Action"];
            normalized_lone_cr_becomes_lf: Normalized,
                "INT. A\r\rAction\r" => "INT. A\n\nAction\n", ["Action"];
            normalized_missing_final_newline_is_added: Normalized,
                "INT. A\n\nAction" => "INT. A\n\nAction\n", ["Action"];
            normalized_tabs_inside_text_become_spaces: Normalized,
                "INT. A\n\na\tb\t\tc\n" => "INT. A\n\na b  c\n", ["c"];
            normalized_nbsp_only_line_counts_as_blank: Normalized,
                "INT. A\n\n\u{a0}\n\nx\n" => "INT. A\n\nx\n", ["x"];
            lossless_nbsp_and_html_like_text: Lossless,
                "INT. A\n\nHello\u{a0}world\u{a0}\u{a0}x {{var}} <b>y</b>\n" => "INT. A\n\nHello\u{a0}world\u{a0}\u{a0}x {{var}} <b>y</b>\n", ["{{var}}", "<b>y</b>"];
            lossless_nfd_accent_and_emoji: Lossless,
                "INT. A\n\ncafe\u{301} caf\u{e9} \u{1F600}\n" => "INT. A\n\ncafe\u{301} caf\u{e9} \u{1F600}\n", ["cafe\u{301}"];
            dropped_private_use_and_control_characters: Dropped,
                "INT. A\n\na\u{e000}b\u{b}c\u{7f}d\n" => "INT. A\n\nabcd\n", ["\u{e000}", "\u{b}", "\u{7f}"];
            semantic_loss_leading_bom_turns_heading_into_forced_action: SemanticLoss,
                "\u{feff}INT. A\n\nAction\n" => "!\u{feff}INT. A\n\nAction\n", ["INT. A"];

            // Emphasis.
            lossless_balanced_emphasis_and_escapes: Lossless,
                "INT. A\n\nSome *it* **bo** ***bi*** _un_ \\*lit\\* text.\n" => "INT. A\n\nSome *it* **bo** ***bi*** _un_ \\*lit\\* text.\n", ["*it*", "**bo**", "\\*lit\\*"];
            normalized_unbalanced_emphasis_marker_is_escaped: Normalized,
                "INT. A\n\nx *unbal and _y\n" => "INT. A\n\nx \\*unbal and \\_y\n", ["unbal"];
            semantic_loss_space_after_opening_star_is_read_as_emphasis: SemanticLoss,
                "INT. A\n\n* not *emph* here\n" => "INT. A\n\n*not* emph\\* here\n", ["emph"];
            semantic_loss_malformed_nested_emphasis_is_escaped_as_literals: SemanticLoss,
                "INT. A\n\nsee ***x** y* now\n" => "INT. A\n\nsee \\*\\*\\*x\\*\\* y\\* now\n", ["x"];
        }
    };
}
