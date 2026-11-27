# storycraft-fountain-src : source Fountain sans perte

Implémentation de l'ADR-002 (`docs/adr/ADR-002-lossless-fountain.md`, option 1). La caisse garde les octets d'origine
d'un `.fountain` à côté du `Script` que le parseur amont en tire, et n'enregistre qu'en **patchant les blocs modifiés**.
Le parseur amont (`crates/fountain`) reste la seule grammaire : la caisse ne le modifie pas et ne le duplique pas, elle
s'en sert pour **vérifier** chaque patch. Une heuristique fausse dégrade vers le repli, jamais vers un fichier corrompu.

Dépendances : `scriptcraft-doc`, `scriptcraft-fountain`, `sha2` (hash des unités). `unsafe` interdit (lints du workspace).

## API

```rust
let doc = SourceDoc::open(&bytes)?;           // ou open_with_encoding(&bytes, Encoding::Latin1)
doc.script();                                 // lecture amont du texte décodé
doc.warnings();                               // région non fermée, queue tronquée, alignement refusé...
match doc.save(&edited_script) {
    SaveOutcome::Unchanged => { /* ne pas toucher au fichier */ }
    SaveOutcome::Patched { bytes, rewritten_blocks, normalizations } => { /* écrire bytes */ }
    SaveOutcome::Fallback { bytes, losses, reason } => { /* copie pristine + confirmation, puis bytes */ }
    SaveOutcome::NeedsEncodingChoice { unrepresentable } => { /* save_as(.., Encoding::Utf8) ou corriger */ }
}
let (bytes, report) = export_fountain(&script);  // « Exporter Fountain » (ADR section 8)
```

| Élément | Rôle |
| --- | --- |
| `SourceDoc::open`, `open_with_encoding` | Décode (BOM, UTF-8 strict), détecte fins de ligne et saut final, construit l'index vérifié |
| `OpenError::InvalidUtf8 { valid_up_to, line, byte, utf16_bom }` | Fichier non UTF-8 : refus explicite, jamais de Latin-1 silencieux |
| `Encoding::{Utf8, Latin1, Windows1252}` | Choix d'encodage explicite ; `save` conserve l'encodage, `save_as` convertit |
| `SourceDoc::script`, `text`, `original_bytes` | Script amont, texte décodé (sans BOM), octets tels qu'ouverts |
| `SourceDoc::warnings` | `UnclosedRegion { kind, line }`, `TruncatedTail`, `ParagraphAtByteLimit`, `NotAligned` |
| `SourceDoc::units` | Unités source : plage d'octets du texte, paragraphes, SHA-256 (ADR A4, réconciliation) |
| `SourceDoc::save`, `save_as` | `Unchanged`, `Patched`, `Fallback`, `NeedsEncodingChoice` |
| `SourceDoc::loss_report`, `loss_report_for` | `LossReport` : boneyards, régions non fermées, clés de titre inconnues, lignes jointes, sauts de page, notes en ligne, queue tronquée, champs natifs |
| `native_fields`, `expressible_eq` | Champs sans forme Fountain (ADR 7.4), y compris signets et liens aux beats posés sur un paragraphe vide (un fichier n'a pas de paragraphe vide où les ancrer) ; égalité de deux scripts sur ce que Fountain exprime (dirty-check de l'éditeur) |
| `export_fountain`, `export_fountain_with` | Écriture canonique complète (UTF-8, LF, sans BOM) et `ExportReport` ; option `include_board: false` |

Les décalages (`Unit::text_range`, `RewrittenBlock::text_range`) sont des localisateurs de session sur `text()`, jamais
des identités (A3). Le crate ne produit que des données : les libellés (français) sont la charge de l'interface.

## Garanties (ADR section 7)

| ADR | Garantie | Où c'est tenu | Test |
| --- | --- | --- | --- |
| 7.1 | Document sans modification exprimable : fichier non touché | `Unchanged`, comparaison `expressible_eq` (ignore les champs natifs et les paragraphes vides) | `unmodified_fountain_is_not_rewritten`, `unmodified_fountain_is_not_rewritten_across_the_corpus` |
| 7.1 | Blocs non touchés identiques à l'octet, BOM, fins de ligne (LF, CRLF, CR, mixtes), saut final | patch par plage d'octets, fin de ligne du bloc remplacé | `unmodified_blocks_stay_byte_identical_after_one_edit` (corpus x 5 variantes), `crlf_file_stays_crlf_after_an_edit`, `bom_is_kept_after_an_edit`, `final_newline_and_mixed_line_endings_are_kept` |
| 7.1 | Boneyards et notes jamais supprimés ; région non fermée signalée à l'ouverture, queue intacte | `verify` compare les boneyards avant/après ; région non fermée dans un bloc édité = repli | `boneyard_spanning_blank_lines_survives_edit_of_a_neighbour`, `unclosed_boneyard_warns_on_open_and_tail_survives_save`, `unclosed_note_warns_on_open_and_tail_survives_save`, `nested_boneyard_in_a_note_survives_edit_of_its_paragraph_and_of_a_neighbour`, `two_and_three_distant_edits_keep_every_untouched_block_byte_identical`, `two_distant_edits_keep_every_byte_outside_the_rewritten_blocks`, `a_patch_that_drops_a_boneyard_is_rejected_even_when_the_script_still_reads_back` |
| 7.1 | Paragraphe ou fichier tronqué par une limite : intact tant qu'on n'y touche pas | la queue non lue n'appartient à aucune unité | `paragraph_cap_tail_is_preserved_verbatim_when_not_edited`, `a_paragraph_past_the_byte_limit_is_flagged_and_survives_edits_around_it` (64 Kio : avertissement `ParagraphAtByteLimit`, paragraphe voisin édité ou inséré), `hard_line_breaks_are_preserved_in_untouched_blocks` |
| 7.2 | Bloc modifié réécrit par `write`, boneyards remontés, normalisations résumées | `Patched.normalizations` : `BoneyardsHoisted`, `HardLinesJoined`, `InlineNotesMoved`, `PageBreaksDropped` | `inline_boneyard_survives_edit_of_its_paragraph`, `inline_notes_of_an_edited_block_are_reported_as_moved` |
| 7.3 | Repli : bloc non aligné, patch non vérifié après élargissement, région non fermée éditée, page de titre éditée | `Fallback { reason }` ; l'appelant garde `original_bytes()` comme copie pristine et demande confirmation | `edit_inside_unclosed_region_triggers_fallback`, `misaligned_document_falls_back_with_loss_report`, `patch_verification_rejects_an_injected_wrong_patch`, `title_page_edit_falls_back_and_names_the_keys_it_would_lose` |
| 7.4 | Champs natifs jamais écrits en silence | `native_fields` + `LossReport.native` ; une modification purement native donne `Unchanged` | `native_fields_are_reported_in_loss_report`, `pending_tracked_changes_are_counted_never_accepted_silently` |
| 7.5 | Encodage jamais réinterprété en silence | `OpenError::InvalidUtf8`, `NeedsEncodingChoice` | `invalid_utf8_is_never_reinterpreted_silently`, `a_chosen_legacy_encoding_keeps_untouched_bytes_and_asks_before_converting` |
| 8 | Export Fountain : rapport de ce qui n'est pas inclus | `ExportReport` | `export_fountain_reports_what_is_not_included` |
| D-013 | Un changement du parseur amont est visible | tripwire d'alignement sur tout le corpus | `alignment_rate_on_the_corpus_does_not_regress` |
| A4 | Hash d'unité pour la réconciliation | `Unit::sha256` | `external_edit_of_one_scene_keeps_the_other_unit_hashes` |

Vérification d'un patch (`save`) : `parse` du résultat doit redonner le script édité sur tout ce que Fountain exprime
(nombre de paragraphes, éléments, textes, styles, synopsis, couleurs, étiquettes, sections, notes par texte, signets,
liens aux beats), et la liste des boneyards (recherche textuelle de tous les `/* */`, y compris dans une note) doit être
inchangée. Les paragraphes modifiés sont regroupés en zones disjointes (diff de Myers borné à 400 modifications) ; chaque
zone est patchée séparément et les blocs entre deux zones sont recopiés tels quels. Sinon les zones sont élargies d'une
unité de chaque côté (deux fois), puis repli sur une écriture complète. Au-delà de 400 modifications, la zone entre la
première et la dernière modification est réécrite d'un bloc.

## Limites connues

- Granularité : le bloc édité est réécrit en entier (ADR 12 Q1). Un saut de ligne dur, une indentation, une casse de
  titre ou de réplique, un `!` implicite, un centrage `>x<` ou un couplet `~` du bloc édité sont normalisés ; seuls les
  boneyards remontés, sauts de ligne joints, notes en ligne déplacées et sauts de page supprimés sont listés.
- Édition de la page de titre et des sections après la dernière scène : repli (ADR 12 Q3, patch par clé non fait).
- Un paragraphe dont le texte ne survit pas à `write` puis `parse` (par exemple une parenthétique qui ne finit plus par
  `)`) ne peut pas être vérifié : repli.
- Un paragraphe de plus de 64 Kio est signalé à l'ouverture (`ParagraphAtByteLimit`) et reste intact tant qu'on ne l'édite pas ; l'éditer le réécrit tronqué, sans avertissement supplémentaire.
- Au-delà de 200 000 paragraphes ou 64 Mio, la queue est conservée mais non éditable ; supprimer un paragraphe de la
  partie lue fait lire un paragraphe de la queue, donc repli avec `truncated_tail` dans le rapport.
- Un `/*` ou `[[` non fermé est conservé tant qu'on n'édite pas son bloc ; l'éditer provoque un repli qui supprime la queue.
- `Windows1252` et `Latin1` sont les seuls encodages hérités ; UTF-16 est détecté (`utf16_bom`) mais pas décodé.

## Mesures

Machine : Intel Core i9-14900K, 64 Go, Windows 11 ; rustc 1.100.0, profil `release` du workspace. Document long du
corpus SC-002 (`long_doc::fountain(220)`) : 153 538 octets, 2452 paragraphes. Médiane de 9 exécutions, deux séries.

```sh
cargo run --release -p storycraft-fountain-src --example perf [exécutions] [scènes]
```

| Opération | Série 1 (ms) | Série 2 (ms) |
| --- | ---: | ---: |
| `parse` amont (référence) | 5,8 | 5,7 |
| `open` (index, alignement, hash) | 14,0 | 16,7 |
| `open`, fichier CRLF | 12,0 | 16,8 |
| `save`, un paragraphe édité au milieu | 5,4 | 5,5 |
| `save`, un paragraphe édité au début | 6,2 | 3,7 |
| `save`, rien de changé | 0,09 | 0,05 |

Le patch d'un paragraphe réécrit 1 bloc et ajoute 7 octets. Le coût de `save` est celui de la relecture de vérification
(un `parse` complet). Sur 2200 scènes (24 515 paragraphes, 1,5 Mo, une exécution de 5) : `parse` 37,8 ms, `open` 142 ms,
`save` d'un paragraphe 48,5 ms. Croissance linéaire jusqu'à cette taille, non mesurée au-delà : la
question d'un chemin de vérification incrémental (ADR 12 Q6) ne se pose pas à ces tailles.

## Tests

```sh
cargo test --locked -p storycraft-fountain-src
```

Les tests lisent les fixtures de `../storycraft-corpus/fixtures/*.fountain` (LF, CRLF, BOM, BOM+CRLF, sans saut final
construits dans le code). `patch_verification_rejects_an_injected_wrong_patch` utilise la fonctionnalité
`fault-injection` (activée par une dev-dépendance sur la caisse elle-même ; `PatchFault::ReplaceBlock`, `PatchFault::DropBoneyard`) qui corrompt le patch candidat
(bloc remplacé par du texte faux, ou boneyard supprimé) avant vérification : le résultat ne doit jamais être `Patched`.
