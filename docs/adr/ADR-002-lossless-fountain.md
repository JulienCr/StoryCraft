# ADR-002 : Fountain sans perte

| | |
| --- | --- |
| **Statut** | Accepté (2026-11-27, orchestrateur) |
| **Date** | 2026-11-27 |
| **Tâche** | SC-006 (E03) |
| **Décide** | Q-002 (édition source lossless) |
| **Preuves** | `poc/scriptcraft-probe/tests/fidelity_inventory.rs`, `fidelity_spike.rs`, `fidelity_corpus.rs`, fixture `poc/fixtures/fidelity/realistic-fr.fountain` |
| **Reproduire** | `cargo test --locked --manifest-path poc/scriptcraft-probe/Cargo.toml` (71 tests d'inventaire, 14 de spike) |

## 1. Contexte

StoryCraft garde ScriptCraft comme moteur d'écriture (D-002, D-012) et veut que Fountain reste le format ouvert du texte (D-003). La spec distingue deux fidélités : sémantique (scènes, types, styles) et textuelle (source intact quand on n'y touche pas), et préfère les patchs minimaux au « parse puis serialize » (DATA-034, section 5 de `02-DOMAIN-DATA.md`).

État actuel, mesuré sur le code importé :

- **Chaque sauvegarde est une réécriture totale.** `file.save` appelle `io::write` (`crates/engine/src/cmd/file.rs:91`), qui appelle `scriptcraft_fountain::write(script)` (`crates/engine/src/io.rs:102,128`). La session ne garde que le `Script` et le chemin : le texte source n'est pas conservé (`Session::replace_script`, `crates/engine/src/session.rs:119`).
- **Écriture** : fichier `.tmp` puis `rename`, sans `fsync` ni validation (`io.rs:139`). Aucune détection de changement externe avant écrasement (DATA-032).
- **Seul filet** : `before_save` copie l'ancien fichier dans le dossier de données, rotation à 5 copies (`crates/ui-egui/src/lib.rs:454`, `persist.rs:99,267`). Il n'est appelé que par l'UI (`lib.rs:525`) : le CLI et le serveur MCP n'ont aucune copie. Après 5 sauvegardes l'original a disparu.
- **Champs natifs sans forme Fountain** : seul FDX les porte (attributs `ScriptCraft*`, `crates/fdx/src/lib.rs:32,258,686-710`). `recovery.json` (JSON complet du `Script`) ne sert qu'au crash et disparaît à la sauvegarde (`persist.rs:247`, `lib.rs:after_file`).
- **Lecture** : `io::decode` retire le BOM et retombe sur Latin-1 si le fichier n'est pas UTF-8 valide (`io.rs:74`).
- **Autres appelants de `parse`/`write`** : presse-papiers (`cmd/edit.rs:72,142`), `document.setFountain` du MCP, qui remplace tout le script (`cmd/report.rs:120`). Ils ne sauvegardent pas de fichier et ne sont pas concernés ici.

Le pipeline de `parse` (`crates/fountain/src/lib.rs:60-279`) réécrit la chaîne cinq fois avant d'analyser les lignes : troncature et normalisation des fins de ligne, extraction du bloc board, suppression des boneyards, remplacement des notes par des marqueurs, jonction des lignes d'un paragraphe. Aucun décalage d'origine ne survit à ces étapes. Ce point pèse sur l'option 4.

## 2. Inventaire des pertes

Chaque ligne est épinglée par un test nommé (préfixe = verdict : `lossless_`, `normalized_`, `semantic_loss_`, `dropped_`) dans `fidelity_inventory.rs`. Les tests décrivent le comportement **actuel** ; aucun ne dit qu'il est correct.

Verdicts : **sans perte** (octets identiques), **normalisé** (octets différents, même lecture, contenu conservé), **perte sémantique** (le texte survit mais pas son sens ou sa forme), **supprimé** (contenu absent après écriture).

Sévérité : **critique** (texte d'auteur supprimé en silence, parfois irrécupérable), **élevée** (sens ou donnée perdus, fréquent), **moyenne**, **faible** (cosmétique, voir la diff).

### 2.1 Pertes classées par sévérité

| Sév. | Cas | Verdict | Test(s) |
| --- | --- | --- | --- |
| Critique | `/*` jamais fermé : tout le reste du fichier disparaît, à la lecture et à l'écriture | supprimé | `dropped_unclosed_boneyard_swallows_the_rest_of_the_file` |
| Critique | `[[` jamais fermé : même effet | supprimé | `dropped_unclosed_note_swallows_the_rest_of_the_file` |
| Critique | Boneyard en ligne, en bloc ou à cheval sur une ligne vide : retiré à chaque sauvegarde | supprimé | `dropped_inline_boneyard_is_removed`, `dropped_own_line_boneyard_block_is_removed`, `dropped_boneyard_spanning_a_blank_line_merges_two_paragraphs`, `theatre_fixture_loses_only_its_boneyard_line` |
| Critique | Fichier non UTF-8 valide : relu entièrement en Latin-1, les `é` UTF-8 valides deviennent `Ã©` et sont réécrits tels quels (mesure hors sonde, voir 2.3) | perte sémantique | à créer en SC-007 : `invalid_utf8_is_never_reinterpreted_silently` |
| Élevée | Plus de 200 000 paragraphes : le reste est ignoré sans message | supprimé | `dropped_paragraphs_past_the_paragraph_count_limit` |
| Élevée | Paragraphe de plus de 64 Kio tronqué | supprimé | `dropped_text_past_the_paragraph_byte_limit` |
| Élevée | Champs natifs sans forme Fountain (balises de production, variantes, marques de révision, changements suivis, pages verrouillées, scène omise, réglages) | supprimé | `native_production_tags_do_not_survive_a_fountain_save`, `native_alternate_lines_keep_only_the_active_text_on_a_fountain_save`, `native_revision_marks_do_not_survive_a_fountain_save`, `native_pending_tracked_deletion_is_silently_accepted_by_a_fountain_save`, `native_locked_pages_and_omitted_scene_do_not_survive_a_fountain_save`, `native_script_settings_do_not_survive_a_fountain_save` |
| Élevée | Sauts de ligne durs dans une action ou une réplique : lignes jointes par un espace (le modèle `Para` n'a pas de saut interne : `sanitize` remplace `\n` par une espace) | perte sémantique | `semantic_loss_hard_line_breaks_in_action_are_joined`, `semantic_loss_hard_line_breaks_in_dialogue_are_joined`, `semantic_loss_lyrics_lose_marker_and_line_breaks` |
| Élevée | Noms de clés de page de titre inconnues (`Revision`, `Font`, `Tagline`...) perdus, valeurs fusionnées dans `Notes` | supprimé | `dropped_unknown_title_key_names_are_lost` |
| Élevée | Première ligne du type `Mot: texte` : la page de titre avale le titre de scène suivant | perte sémantique | `semantic_loss_first_line_with_colon_swallows_the_scene_heading_into_title_notes` |
| Élevée | Cue théâtre avec didascalie en minuscules (`CLARA, à part`) : lu comme action, réplique jointe | perte sémantique | `semantic_loss_lowercase_stage_direction_in_cue_turns_dialogue_into_action` |
| Élevée | Saut de page `===` supprimé | supprimé | `dropped_page_break_marker` |
| Élevée | Texte centré `>...<` : centrage perdu, plusieurs lignes séparées en actions | perte sémantique | `semantic_loss_centered_text_loses_centering`, `semantic_loss_centered_lines_become_separate_actions` |
| Moyenne | Notes en ligne ou multi-lignes : déplacées avant le paragraphe, ancre d'offset perdue à la relecture (6 puis 0) | perte sémantique | `semantic_loss_inline_note_moves_before_its_paragraph`, `semantic_loss_multiline_note_is_flattened_and_moved`, `semantic_loss_note_after_character_cue_moves_before_the_cue`, `semantic_loss_inline_note_anchor_offset_is_lost_on_the_second_read` |
| Moyenne | Notes imbriquées : texte du paragraphe corrompu (`c]] d`) | perte sémantique | `semantic_loss_nested_notes_corrupt_the_paragraph_text` |
| Moyenne | Boneyard seul sur une ligne dans un dialogue : la suite devient de l'action | perte sémantique | `semantic_loss_own_line_boneyard_inside_dialogue_turns_next_line_into_action` |
| Moyenne | Ligne de deux espaces dans un dialogue : le dialogue se termine | perte sémantique | `semantic_loss_two_space_blank_line_in_dialogue_ends_the_dialogue` |
| Moyenne | Casse : `@McCLANE` devient `MCCLANE` ; indentation et tabulations en tête supprimées ; `#` dans un dialogue lu comme texte | perte sémantique | `semantic_loss_forced_mixed_case_character_is_uppercased`, `semantic_loss_leading_indentation_is_trimmed`, `semantic_loss_section_line_inside_dialogue_becomes_dialogue_text` |
| Moyenne | Emphase hors norme : `* texte *` lu comme italique, `***x** y*` rendu en littéraux échappés | perte sémantique | `semantic_loss_space_after_opening_star_is_read_as_emphasis`, `semantic_loss_malformed_nested_emphasis_is_escaped_as_literals` |
| Moyenne | Caractères privés (U+E000-E003) et de contrôle supprimés | supprimé | `dropped_private_use_and_control_characters` |
| Moyenne | BOM en tête passé à `parse` : le titre de scène devient une action forcée (le moteur retire le BOM avant, voir 2.3) | perte sémantique | `semantic_loss_leading_bom_turns_heading_into_forced_action` |
| Faible | Fins de ligne CRLF et CR seul ramenées à LF, saut de ligne final ajouté, lignes vides multiples réduites à une, espaces finaux et tabulations internes supprimés, espace insécable seule = ligne vide | normalisé | `normalized_crlf_becomes_lf`, `normalized_lone_cr_becomes_lf`, `normalized_missing_final_newline_is_added`, `normalized_blank_line_runs_collapse_to_one`, `normalized_trailing_whitespace_is_trimmed`, `normalized_tabs_inside_text_become_spaces`, `normalized_nbsp_only_line_counts_as_blank` |
| Faible | Marque `!` ajoutée aux actions en capitales (`CUT.`, `...et puis`), espace après `>` retirée, titres de scène en minuscules mis en capitales | normalisé | `normalized_all_caps_action_gains_a_force_mark`, `normalized_ellipsis_action_gains_a_force_mark`, `normalized_forced_transition_space_is_trimmed`, `normalized_lowercase_scene_heading_is_uppercased` |
| Faible | Page de titre : clés en casse canonique, réordonnées, répétées empilées, ligne vide ajoutée | normalisé | `normalized_title_key_case_is_canonicalized`, `normalized_title_keys_are_reordered`, `normalized_repeated_title_key_is_stacked_as_multi_line`, `normalized_title_only_file_gains_a_blank_line` |
| Faible | Synopsis multi-lignes joint, notes `color`/`tags` séparées par une ligne vide, marqueurs d'emphase non appariés échappés | normalisé | `normalized_multi_line_synopsis_is_joined`, `normalized_color_and_tags_notes_become_separate_blocks`, `normalized_unbalanced_emphasis_marker_is_escaped` |

### 2.2 Ce qui est préservé

Sans perte aujourd'hui : sections `#`, `##`, `###` avec synopsis, titres de scène et numéros `#12A#`, action forcée `!`, double dialogue `^`, notes seules sur leur ligne, notes `[[shot]]`/`[[general]]`, clés connues et valeurs multi-lignes de la page de titre, emphase équilibrée et échappements, accents NFD, emoji, espaces insécables, `{{ }}` et HTML en texte brut (`lossless_*`). Les champs de fiche de scène (résumé, couleur, étiquettes, numéro, double dialogue, structure) survivent (`scene_card_fields_survive_a_fountain_save`). Signets et liens aux beats voyagent dans un boneyard privé en fin de fichier `/* ScriptCraft board: {...} */` (`bookmarks_and_beat_links_travel_in_a_private_trailing_boneyard_block`), qui n'est relu que s'il est du JSON valide (`board_block_is_not_re_read_when_another_app_rewrites_the_file_around_it`).

Point de méthode utile à la décision : une première écriture normalise, les suivantes ne changent plus rien (`every_inventory_input_reaches_a_fixed_point_after_one_save`). Le dégât se produit donc **à la première sauvegarde** d'un fichier venu d'ailleurs, et l'original n'est plus récupérable qu'au bout de 5 sauvegardes.

### 2.3 Mesures hors sonde

La sonde ne dépend que de `doc`, `fountain` et `layout`. Le chemin `engine::io` a été mesuré avec une caisse jetable (non commitée) qui appelle `io::parse`, `io::encode`, `io::read_noted` et `io::write` :

| Entrée | Sortie de `parse` puis `encode` |
| --- | --- |
| BOM UTF-8 en tête | BOM supprimé |
| CRLF | LF |
| `Caf\xE9` (Latin-1) | `Café` en UTF-8 : encodage d'origine perdu |
| `Ok é` (UTF-8 valide) puis un octet `\xE9` isolé | `Ok Ã© and bad é` : mojibake permanent |
| Fichier `INT. A / /* keep me */ / Action` ouvert puis écrit | `INT. A / Action` ; aucune copie voisine |

Ces cas deviennent des tests d'`engine` en SC-007 (voir 10).

## 3. Contraintes

| ID | Exigence | Effet sur le choix |
| --- | --- | --- |
| DATA-001, D-003 | Fountain porte le texte ; les métadonnées riches sont ailleurs | un `.fountain` seul ne prétend jamais embarquer la bible ni les champs natifs |
| DATA-010 | Ouvrir un `.fountain` ne crée pas de métadonnées cachées | l'index de blocs vit en mémoire, rien n'est écrit à côté |
| DATA-020 à 025 | Identités stables, ancres avec hash et contexte, réconciliation par étapes | l'index expose des blocs hachés, voir 9 |
| DATA-030 | Écriture atomique, original jamais tronqué avant succès | le patch produit le fichier complet en mémoire, puis le chemin tmp + rename existant |
| DATA-032 | Changement externe détecté avant écrasement, jamais de « last writer wins » | le patch s'applique à un texte de base dont on connaît le hash |
| DATA-034 | Pas de perte silencieuse de Boneyard, balise, variante ; copie récupérable ; « parse puis serialize » n'est pas lossless | cœur du choix |
| Section 5 | Deux tests de fidélité, patchs minimaux préférés, CST à étudier sans le supposer résolu | options 1 et 2 comparées sur preuves |
| UX-012, ARCH-030, QA-018, QA-021 | Vue source avec indicateur de transformations ; pertes affichées ; corpus Fountain hostile | l'indicateur se nourrit de l'inventaire ; tripwire de corpus |
| Critère de sortie S0 | Aucune perte silencieuse de commentaire, aucune corruption de fichier | décision de repli en 6 |
| D-012, D-013, `docs/UPSTREAM.md` | Pas de rebranding, fusion upstream par Git, modifications upstream minimales avec test | pas de nouvelle grammaire dans `crates/fountain` ; code StoryCraft dans une caisse `storycraft-*` |

## 4. Options

### Option 1 : patch minimal sur le texte source, avec un index de blocs hors upstream

Garder le texte d'origine. Au chargement, un segmenteur propre à StoryCraft découpe le texte en blocs séparés par des lignes vides, en traitant `/* */` et `[[ ]]` comme des régions qui peuvent contenir des lignes vides (même règle que l'amont). Chaque bloc est relu isolément par `parse`, et la somme des paragraphes obtenus est comparée à la lecture du fichier entier : si elles diffèrent, l'alignement est refusé. À l'enregistrement, on compare l'ancien et le nouveau `Script`, on retrouve les blocs touchés, on ne réémet que ceux-là avec `write`, et on **relit le résultat avec `parse` pour vérifier qu'il redonne le script édité**. Sinon on élargit d'un bloc, puis on se replie.

Le parseur amont reste la seule grammaire. Le segmenteur n'en connaît que trois choses : ligne vide, régions protégées, trois familles de blocs sans paragraphe (note seule et section rattachées au paragraphe suivant ; synopsis, couleur et étiquettes rattachés au précédent ; le reste jamais touché).

*Pour* : aucun octet non touché n'est réémis ; aucune modification amont ; une erreur d'heuristique se détecte (vérification) au lieu de corrompre. *Contre* : granularité du bloc (un bloc édité est normalisé en entier) ; heuristiques de rattachement à maintenir.

### Option 2 : parseur lossless auxiliaire (CST) maintenu par StoryCraft

Un second parseur complet, arbre syntaxique concret où chaque octet appartient à un nœud, à côté du parseur amont.

*Pour* : granularité fine (ligne, caractère) et sans ambiguïté de rattachement. *Contre* : duplique toute la grammaire (titres, cues, transitions, dialogues, sections, notes, page de titre, emphase) que l'amont fait déjà évoluer ; deux parseurs qui divergent produisent deux lectures du même fichier, l'éditeur et le disque ; coût élevé alors que l'option 1 atteint les mêmes garanties octet à octet sur les blocs non touchés. À garder en réserve si l option 1 plafonne (voir 12).

### Option 3 : double représentation avec avertissement et copie de récupération

Conserver le texte source à côté du `Script`, écrire toujours avec `write`, mais avertir de ce qui sera perdu et garder l'original.

*Pour* : simple, et indispensable comme filet. *Contre* : seule, elle ne tient pas DATA-034 (le fichier de l'auteur est quand même normalisé, la diff Git est bruyante, les Boneyards sont quand même retirés du fichier). Retenue comme **repli** de l'option 1.

### Option 4 : modifier le `parse` amont pour enregistrer des spans

Ajouter un champ de position source à `Para` et le faire porter par chaque étape du pipeline.

*Pour* : source de vérité unique. *Contre* : les cinq réécritures successives de la chaîne détruisent les décalages ; il faudrait une table de correspondance traversant `replace`, `board::extract`, `strip_between`, `mark_notes` et la jonction des lignes (`push_action` concatène des lignes). Cela touche les 220 lignes de `parse` (`lib.rs:60-279`), `strip_between` et `mark_notes` (`lib.rs:283-384`), `board.rs`, la structure `Para` (sérialisation, `PartialEq`, constructeur `Para::new`, FDX `crates/fdx/src/lib.rs:830`), c'est-à-dire la zone la plus exposée aux fusions amont (D-013). Rejetée tant que l'option 1 tient. Si elle échoue, ce serait un patch amont de première classe, à proposer à l'amont.

## 5. Preuve : le spike

`fidelity_spike.rs` implémente l'option 1 (segmenteur, alignement vérifié, écrivain de patch avec élargissement et vérification, repli) en 350 lignes de test, sans toucher à l'amont. Résultats :

| Propriété | Résultat | Test |
| --- | --- | --- |
| Fixture réaliste (page de titre avec clé inconnue, sections, synopsis, notes, 3 boneyards dont un à cheval sur une ligne vide, double dialogue, centré, saut de page) alignée sur les paragraphes amont | oui | `realistic_file_blocks_align_with_upstream_paragraphs` |
| Document non modifié : non réécrit (source conservée, script inchangé détecté), donc identique à l'octet près en LF, CRLF, BOM+LF, BOM+CRLF, sans saut de ligne final. L'identité d'octets vient de la conservation du source, pas d'un émetteur | oui | `unmodified_document_re_emits_byte_identical_in_every_encoding_variant` |
| Contraste : `write(parse(x))` de la même fixture perd les 3 boneyards et `Revision: 3` | oui | `full_write_of_the_realistic_file_is_not_byte_identical` |
| Éditer une réplique ne change que les octets de son bloc ; fins de ligne CRLF et BOM conservés ; les 3 boneyards et la clé inconnue survivent | oui | `editing_one_dialogue_line_changes_only_its_block_and_keeps_the_line_endings` |
| Éditer un paragraphe contenant un boneyard en ligne : le commentaire est remonté devant le paragraphe | oui | `editing_a_paragraph_with_an_inline_boneyard_hoists_the_comment_in_front_of_it` |
| Éditer un titre de scène régénère synopsis et note couleur sans doublon | oui | `editing_a_heading_regenerates_its_synopsis_and_colour_note_without_duplicating_them` |
| Insertion et suppression de paragraphes ne touchent que les blocs voisins | oui | `inserting_and_deleting_paragraphs_only_touches_the_neighbouring_units` |
| Bloc qui se lit autrement seul que dans le fichier : détecté, repli | oui | `a_block_that_reads_differently_alone_is_detected_and_forces_the_fallback` |
| Région `/*` ou `[[` non fermée : signalée à l'ouverture, queue du fichier intacte si on édite avant, refus si on édite le bloc concerné | oui | `unterminated_boneyard_is_reported_and_its_tail_survives_an_edit_before_it`, `unterminated_note_swallows_the_tail_in_the_segmenter_too` |
| Édition du titre : repli nommé (non géré dans le spike) | oui | `editing_the_title_falls_back_to_a_full_write_and_names_the_reason` |
| Sur les 56 entrées de l'inventaire (x2 avec CRLF) : alignement | 110 sur 112 ; échec : fichier réduit à une page de titre | `unmodified_save_is_byte_identical_for_every_inventory_input_even_when_misaligned` |
| 137 éditions d'un paragraphe sur ces entrées | 131 patchées et vérifiées, octets hors des blocs touchés identiques, 6 replis (2 régions non fermées, 1 notes imbriquées, 1 non aligné, 2 éditions de test qui rendent un paragraphe non idempotent) | `every_patch_on_the_inventory_inputs_is_verified_and_local_or_falls_back` |
| Coût sur 7 600 paragraphes, build debug | index 0,42 s ; patch d'un paragraphe 0,12 s (dominé par la relecture de vérification) | `index_and_patch_cost_on_a_ten_thousand_paragraph_file_is_reported` |

Limites du spike, à ne pas surestimer : l'alignement n'a été vérifié que sur ces entrées, la fixture et les 56 cas, pas sur un corpus réel (SC-002) ; l'édition de la page de titre, du board et de la queue d'outline n'est pas implémentée ; les blocs « libres » entre deux scènes (boneyard, saut de page) ne suivent pas un `move_scene` ; la détection des modifications se fait par comparaison de `Script` plutôt que par commandes.

## 6. Décision

**Option 1 est retenue, avec l'option 3 comme repli obligatoire.** Option 2 reste une réserve, option 4 est écartée.

1. StoryCraft ajoute une caisse `storycraft-fountain-src` (hors `crates/fountain`) contenant le segmenteur, l'alignement vérifié et l'écrivain de patch, dérivés du spike.
2. À l'ouverture d'un `.fountain`, le texte décodé est gardé avec son index. À l'enregistrement, on produit un patch ; la relecture par `parse` du résultat doit redonner le script édité, sinon élargissement puis repli.
3. Le repli est l'écriture complète `write`, **précédée d'une copie pristine de l'original** hors rotation et d'un avertissement qui liste les pertes calculées (voir 7.3).
4. Le fichier n'est pas réécrit si rien d'exprimable en Fountain n'a changé.
5. L'encodage d'origine n'est jamais réinterprété en silence : un fichier non UTF-8 s'ouvre avec un choix explicite (7.5).

La vérification par relecture est le point qui rend l'option sûre : une heuristique fausse ne corrompt rien, elle dégrade vers le repli. C'est aussi ce qui permet de ne pas dupliquer la grammaire.

## 7. Garanties promises à l'utilisateur

### 7.1 Octet pour octet

- Document sans modification exprimable en Fountain : le fichier n'est pas touché (hash et date inchangés).
- Document modifié : tous les blocs non touchés restent identiques à l'octet près, y compris BOM, style de fin de ligne, espaces finaux, lignes vides multiples, tabulations, boneyards, notes, syntaxe non reconnue, absence de saut de ligne final.
- Une région `/*` ou `[[` non fermée est signalée à l'ouverture (« à partir de la ligne N, l'analyseur ignore la suite ») et son texte n'est jamais supprimé.
- Un paragraphe tronqué par les limites (64 Kio, 200 000 paragraphes) reste intact tant qu'on ne le modifie pas.

### 7.2 Normalisé avec résumé

Le bloc que l'auteur modifie est réécrit par `write`, dans la fin de ligne d'origine : sauts de ligne durs joints, majuscules des titres, cues et transitions, `!` ajouté, notes en ligne déplacées avant le paragraphe, indentation retirée. Les boneyards en ligne de ce bloc sont remontés devant lui sous forme de bloc `/* */` : le texte est conservé, pas sa position. L'enregistrement affiche « N blocs réécrits » avec la liste des normalisations qui ont changé du texte (pas celles d'espacement).

### 7.3 Copie de récupération et avertissement

Déclencheurs du repli : bloc non aligné, patch non vérifié après élargissement, région non fermée dans un bloc édité, modification de la page de titre tant que l'éditeur de clés n'existe pas. Dans ces cas : copie pristine de l'original (nom stable, non soumise à la rotation de 5, supprimée seulement après confirmation ou en fin de session propre) et message listant ce qui sera perdu (nombre de boneyards, clés de titre inconnues, sauts de ligne joints, régions non fermées). L'auteur confirme ou annule.

### 7.4 Données natives sans forme Fountain

Les balises de production, variantes, marques de révision, changements suivis, pages verrouillées, scènes omises et réglages ne sont **jamais écrits en silence dans un `.fountain` seul**. À l'enregistrement d'un document qui en contient : avertissement nominatif et proposition d'enregistrer en FDX, ou de créer le projet enrichi (DATA-010, DATA-001) où ces données vivent dans `storycraft.sqlite`. Les changements suivis en attente ne sont pas acceptés par effet de bord.

### 7.5 Encodage

Un fichier qui n'est pas du UTF-8 valide s'ouvre après un choix d'encodage explicite, et l'enregistrement conserve cet encodage ou demande la conversion. Le BOM et le style de fin de ligne sont conservés dans le texte patché.

### 7.6 Ce qui n'est pas promis

Un fichier de repli n'est pas fidèle à la source. Une édition dans un bloc ne préserve pas les sauts de ligne durs de ce bloc. Aucune garantie octet pour un fichier édité par un tiers pendant que StoryCraft l'a ouvert : DATA-032 s'applique d'abord.

## 8. Politique d'export

| Commande | Comportement |
| --- | --- |
| **Enregistrer** | patch minimal du fichier ouvert (garanties 7.1 à 7.5) |
| **Enregistrer sous** un nouveau `.fountain` | on part du texte source du document ouvert avec le même patch quand il en existe un, sinon écriture normalisée |
| **Exporter Fountain** | écriture complète canonique par `write`, avec rapport avant écriture : ce qui n'est pas inclus (bible, identités, couches, champs natifs) et ce qui est normalisé ou supprimé ; option de ne pas inclure le boneyard privé `ScriptCraft board` pour les autres outils |
| **Exporter le projet complet** | archive StoryCraft (DATA-014), seule commande qui promet l'intégralité |

**État (SC-017, 2026-11).** « Exporter Fountain » est une fenêtre : options, puis le compte rendu d'un essai à blanc (ce qui est perdu, approché, gardé tel quel, et la ligne « Non inclus » : bible, notes du projet avec leur nombre privé, fiches de scène, versions du script), puis Exporter ou Annuler ; Annuler n'écrit rien. FDX et PDF ont la même fenêtre et le même compte rendu. « Exporter le projet complet » (archive) reste en S2 (DATA-014, D-019 f) : en S1 la fenêtre propose « Afficher le dossier du projet », et les notes du projet, publiques ou privées, ne sortent dans aucun format.

L'export est le moment où l'auteur consent à un reformatage total (« importer/écrire n'implique jamais un reformatage total sans consentement », section 3 de `02-DOMAIN-DATA.md`) ; l'enregistrement ne le fait jamais.

## 9. Interaction avec ADR-001 (identités)

Hypothèses seulement, ADR-001 s'écrit en parallèle et n'est pas lu ici :

- **A1.** `BlockId` est tenu par un registre parallèle à `script.paras` (Q-001), mis à jour par les commandes de l'éditeur. Le segmenteur n'écrit pas d'identifiant dans le fichier.
- **A2.** Un bloc source (unité) contient un ou plusieurs paragraphes (réplique complète, titre avec synopsis et notes) : la relation est `BlockId` n-1 vers unité. Réécrire une unité ne change ni l'ordre ni le nombre de ses paragraphes, donc ne touche pas aux `BlockId`.
- **A3.** Les spans d'octets sont des localisateurs de session, comme `Pos { para, off }` : jamais des identités, recalculés à chaque ouverture et chaque sauvegarde.
- **A4.** Le hash de chaque unité (SHA-256 de ses octets) fournit la « correspondance exacte non ambiguë » de DATA-022 (b) et le hash de passage de DATA-023 pour une réconciliation après édition externe : on compare les unités de la dernière version sauvegardée à celles du fichier relu. Les unités voisines fournissent préfixe et suffixe de contexte.
- **A5.** Question à trancher avec ADR-001 : où rattacher un bloc « libre » (boneyard, saut de page) entre deux scènes lors d'un `move_scene` ? *Tranchée pour S1 (limite connue) : voir la section 12, question 5 ; suite possible dans l'issue #122.*

## 10. Plan de tests probants pour SC-007

Tests à écrire, dans la caisse `storycraft-fountain-src` (sauf mention) et sur le corpus SC-002. Chaque nom décrit le comportement attendu.

| Test | Garantie |
| --- | --- |
| `unmodified_fountain_is_not_rewritten` | 7.1 (hash et date inchangés après ouverture, édition annulée, sauvegarde) |
| `unmodified_blocks_stay_byte_identical_after_one_edit` | 7.1 (LF, CRLF, BOM, sans saut de ligne final, corpus complet) |
| `crlf_file_stays_crlf_after_an_edit` / `bom_is_kept_after_an_edit` | 7.1 |
| `inline_boneyard_survives_edit_of_its_paragraph` | 7.2 |
| `boneyard_spanning_blank_lines_survives_edit_of_a_neighbour` | 7.1 |
| `unclosed_boneyard_warns_on_open_and_tail_survives_save` / `unclosed_note_...` | 7.1 |
| `edit_inside_unclosed_region_triggers_recovery_copy_and_warning` | 7.3 |
| `unknown_title_keys_survive_a_title_edit` | 7.1 (à réaliser : patch par clé) |
| `misaligned_document_falls_back_with_pristine_copy_and_warning` | 7.3 |
| `patch_verification_rejects_an_injected_wrong_patch` (injection de faute) | 6 |
| `pristine_copy_survives_more_than_five_saves` | 7.3 (`persist::backup`) |
| `native_fields_trigger_a_warning_and_persist_in_the_project_sidecar` | 7.4 |
| `pending_tracked_changes_are_not_accepted_by_a_fountain_save` | 7.4 |
| `invalid_utf8_is_never_reinterpreted_silently` / `latin1_file_keeps_its_encoding_or_asks` (`engine`) | 7.5 |
| `external_change_is_detected_before_overwrite` | DATA-032 |
| `crash_between_tmp_write_and_rename_leaves_the_original_intact` | DATA-030 |
| `external_edit_of_one_scene_keeps_the_other_unit_hashes` | A4 / DATA-022 |
| `export_fountain_reports_what_is_not_included` | 8, DATA-034 |
| `alignment_rate_on_the_corpus_does_not_regress` (tripwire à chaque fusion upstream) | D-013 |
| `paragraph_cap_tail_is_preserved_verbatim_when_not_edited` | 7.1 |
| `hard_line_breaks_are_preserved_in_untouched_blocks` | 7.1 |
| `set_fountain_replacement_yields_a_patch_not_a_full_rewrite` (MCP) | 7.1 |

## 11. Conséquences upstream

- `crates/fountain` et `crates/doc` : **aucune modification**. Le patch s'appuie sur `parse`, `write` et `Script::from_paras` tels quels.
- Points d'appel à toucher, tous dans des fichiers de plomberie :
  - `crates/engine/src/io.rs:74-136` : `decode` (BOM, encodage, style de fin de ligne conservés), `read_noted` (retourne aussi le texte source), `write` (écriture par patch avec repli) ;
  - `crates/engine/src/session.rs:119` : un champ `source` (texte et index), vidé par `replace_script` ;
  - `crates/engine/src/cmd/file.rs:47-98` : `open` et `write_to` branchés sur ce qui précède ;
  - `crates/ui-egui/src/lib.rs:454` : `before_save` remplacé par la copie pristine, et appel équivalent côté CLI et MCP.
- Estimation : 40 à 80 lignes upstream, hors nouvelle caisse. Risque de fusion : faible à moyen (fichiers de glue). Chaque changement upstream du parseur dégrade vers le repli au pire, jamais vers la corruption ; le test de tripwire de corpus rend cette dégradation visible.
- Les décisions de modèle (saut de ligne dur dans `Para`, ancres de notes) ne sont pas traitées ici.

## 12. Questions ouvertes et résolutions

Acceptation du 2026-11-27 (orchestrateur). Les questions non résolues sont assignées à SC-007 sauf mention contraire.

1. **Granularité.** Le bloc est l'unité de réécriture. Faut-il descendre à la ligne ou au caractère (sous-patch quand le texte d'un paragraphe change à l'intérieur d'une ligne source) pour préserver les sauts de ligne durs et les notes en ligne du bloc édité ? Gain réel pour la poésie et le théâtre en vers, coût en heuristiques à mesurer. *Ouverte (SC-007).*
2. **Sauts de ligne durs.** `Para` ne les représente pas (`sanitize`). Les accepter dans le modèle est un changement amont. *Reportée à une décision produit, ne bloque pas SC-007 : SC-007 les préserve dans les blocs non touchés uniquement (7.6).* **Résolue (D-016, SC-012a) :** une réplique reste un seul `Para` dont les vers sont des `\n` dans `text` (`sanitize_for`, réservé à `Dialogue`) ; l'action reste jointe. Le bloc édité garde ses lignes inchangées octet pour octet. Les tests de la sonde `..._hard_line_breaks_in_dialogue_...` et `..._section_line_inside_dialogue_...` passent de `semantic_loss_` à `lossless_` (noms mis à jour dans le code).
3. **Page de titre.** Édition par clé avec conservation des clés inconnues : à réaliser dans la caisse, pas dans le spike. *Ouverte (SC-007).*
4. **Board privé.** *Résolue : le boneyard `ScriptCraft board` reste dans le `.fountain` pour l'interopérabilité. À revoir quand le board passera dans le sidecar du projet (SC-008, SC-009).*
5. **Blocs libres et `move_scene`** (A5), et suivi des blocs libres lors d'une suppression de scène (DATA-025). **Tranchée pour S1 (limite connue), SC-016a, décision de l'orchestrateur : on garde le comportement.** Un déplacement de scène réécrit le tronçon concerné ; chaque commentaire (boneyard, note en ligne) garde son texte mais est replacé au début de ce tronçon, et un saut de page peut rester orphelin (mesuré sur `boneyard-notes.fountain`, tests `tests_move.rs`). Un repli avec copie pristine reste exigé si la réécriture perdait du texte. La sauvegarde annonce désormais, dans la barre d'état, combien de commentaires ou notes ont changé de place ; le résultat de `file.save` et de `project.save` porte les mêmes `normalizations`. Faire voyager les blocs libres avec la scène qui les suit (changement du patch dans `storycraft-fountain-src`) reste possible : voir l'issue #122. Le suivi lors d'une suppression de scène reste ouvert.
6. **Vérification par relecture sur un très gros document.** Elle domine le coût (0,12 s debug à 7 600 paragraphes) ; à mesurer en release avant de décider d'un chemin incrémental. *Ouverte (SC-007).*
7. **Comportement du repli.** *Résolue : avertir et confirmer, avec copie pristine.*
8. **Corpus réel.** *Résolue : mesuré par la revue interne sur les 10 fixtures du corpus SC-002 x 4 variantes (brut, CRLF, BOM, BOM+CRLF) : 40 sur 40 alignées, 40 sur 40 identiques à l'octet près sans modification, 40 sur 40 éditions de milieu de paragraphe patchées avec octets hors unité strictement identiques. Réserve : le corpus ne contient ni région non fermée ni fichier réduit à une page de titre ; SC-007 doit ajouter les deux.*
9. **Limites 64 Kio et 200 000 paragraphes** : le texte au-delà est préservé s'il n'est pas édité ; faut-il rendre ces blocs en lecture seule ? *Ouverte (SC-007).*
10. **Impact collab** (`crates/collab`) : la synchronisation travaille sur le `Script`, hors du texte source ; à vérifier. *Ouverte (SC-007).*
