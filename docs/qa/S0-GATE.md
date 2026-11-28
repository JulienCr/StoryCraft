# Revue de la gate S0 (SC-010)

Revue des critères « S0 — Gate de fiabilité » de [06-DELIVERY-QUALITY.md](../spec/06-DELIVERY-QUALITY.md) §4, à la date du 2026-11-28, sur `main` au commit `b5daa08` (après les PR #65 et #68). Ce document rassemble des preuves et liste ce qu'un humain doit encore faire. Il ne déclare rien terminé : SC-010 reste `TODO` ou `REVIEW` dans `ROADMAP.md`, que l'orchestrateur met à jour.

Légende : ✅ prouvé par CI ou tests · 🟡 en attente de validation humaine · ❌ non satisfait · ⏸ hors de la gate S0 par décision humaine (macOS, décision du 2026-11-28 ; Windows d'abord, décision du 2026-11-27). La validation manuelle macOS passe à la gate S1.

Convention : ✅ signifie que la preuve automatique existe. Les vérifications manuelles que la roadmap exige en plus (dialogues natifs, redémarrage réel) sont listées en section 2 et pèsent sur le verdict, pas sur le statut de la ligne.

## 1. Critères de la gate

Le premier critère de la spec couvre deux systèmes ; il est scindé en 1a (Windows) et 1b (macOS). Cela donne 7 lignes pour 6 critères.

| # | Critère (spec §4, S0) | Preuves | Statut |
| --- | --- | --- | --- |
| 1a | « App ScriptCraft importée démarre et édite un long texte [...] Windows ; touches, presse-papiers, accents, Unicode et IME vérifiés » | Pilote automatique `scripts/qualify/qualify_desktop.py` : 30 contrôles, 0 échec ([rapport](../qualification/SC-001-windows.md), [PR #5](https://github.com/JulienCr/StoryCraft/pull/5)). Document long : `long_document_sanity_ceiling`, `layout_page_counts` (`crates/storycraft-corpus/tests/corpus.rs`). Unicode : `edits_at_every_char_boundary_undo_and_redo_exactly`, `backspace_granularity_is_per_grapheme` (`unicode_editing.rs`), fix [PR #18](https://github.com/JulienCr/StoryCraft/pull/18). Limite : le pilote injecte des événements egui, il ne passe ni par winit ni par l'OS (touches mortes, IME, presse-papiers système, dialogues natifs non exercés, cf. [checklist](../qualification/manual-checklist.md)). | 🟡 W1–W24 à faire à la main |
| 1b | Même critère sur macOS | CI macOS : compile et `cargo test --workspace` passent ([PR #5](https://github.com/JulienCr/StoryCraft/pull/5), [run 45986429764](https://github.com/JulienCr/StoryCraft/actions/runs/45986429764)). Aucune ligne M1–M20 n'a été exécutée. Hors de la gate S0 par décision humaine du 2026-11-28 : la validation manuelle macOS (M1–M20, NFC/NFD #41) passe à la gate S1. La CI macOS continue de tourner ; c'est une preuve automatique, pas une validation manuelle. | ⏸ |
| 2 | « Même scénario exporté/importé en Fountain sans disparition silencieuse de blocs non pris en charge ; rapport des éléments non conservés » | ADR-002 accepté. Écriture non destructive ([PR #17](https://github.com/JulienCr/StoryCraft/pull/17), [PR #24](https://github.com/JulienCr/StoryCraft/pull/24), [PR #43](https://github.com/JulienCr/StoryCraft/pull/43)). Tests `crates/storycraft-fountain-src/tests/` : `unmodified_fountain_is_not_rewritten`, `inline_boneyard_survives_edit_of_its_paragraph`, `a_patch_that_drops_a_boneyard_is_rejected_even_when_the_script_still_reads_back`, `losses_report_what_a_full_write_would_remove`, `native_fields_are_reported_in_loss_report`, `export_fountain_reports_what_is_not_included`, `invalid_utf8_is_never_reinterpreted_silently`, `unclosed_boneyard_warns_on_open_and_tail_survives_save`. Corpus : `source_fidelity_known_losses`, `fdx_roundtrip_fidelity` (`storycraft-corpus/tests/corpus.rs`). Interface : `a_lossy_save_asks_first_and_keeps_the_original_outside_the_rotation`, `export_shows_its_report_before_writing` (`crates/ui-egui/tests/ui_fountain.rs`). Issues #9, #10, #11, #22, #27, #40 fermées. | ✅ (dialogues natifs : § 2, B) |
| 3 | « Déplacement, duplication, split, merge et suppression de scènes avec ID et ancre corrects » | ADR-001 accepté ([PR #6](https://github.com/JulienCr/StoryCraft/pull/6)), registre branché ([PR #34](https://github.com/JulienCr/StoryCraft/pull/34), [CI](https://github.com/JulienCr/StoryCraft/actions/runs/46043458525)). Tests `crates/engine/src/tests_identity.rs` : `move_scene_keeps_all_ids_and_content_alone_follows_it`, `moving_a_scene_past_its_identical_twin_carries_the_ids_and_is_undoable`, `copy_paste_of_a_scene_gets_new_ids_even_before_the_original`, `cut_and_paste_is_a_move_that_revives_the_same_ids`, `join_keeps_the_first_block_and_tombstones_the_second_as_merged`, `split_in_the_middle_keeps_the_id_on_the_first_half`, `deleting_a_scene_tombstones_it_and_its_ids_are_never_reused`, `undo_and_redo_restore_exact_ids_without_minting`. Propriété : `random_commands_with_undo_and_redo_never_break_identity` (`tests_identity_prop.rs`). Réserve : au S0, « ancre » désigne l'identité de bloc et de scène (ARCH-011). Les ancres de sélection (DATA-023) sont « MUST S1 » et ne sont pas implémentées (SC-015 `TODO`). | ✅ |
| 4 | « Scènes similaires et édition externe → ambiguïté affichée et réparable, jamais attachement arbitraire » | Moteur : [PR #45](https://github.com/JulienCr/StoryCraft/pull/45), tests `crates/storycraft-identity/tests/reconcile.rs` : `identical_twin_scenes_reordered_are_flagged_and_never_swapped`, `deleting_one_of_two_identical_scenes_externally_is_flagged_not_guessed`, `an_explicit_correspondence_resolves_the_deletion_of_a_twin_scene`, `a_verbatim_copy_beside_an_edited_original_leaves_both_ambiguous` ; `external_edit_calibration_on_corpus` (`reconcile_random.rs`). Affichage et réparation : [PR #65](https://github.com/JulienCr/StoryCraft/pull/65) (SC-005b), fusionnée en `b5daa08` : `reconcile` remplace l'appariement préfixe/suffixe à l'ouverture, panneau « Liens à vérifier » (« Même bloc » / « Nouveau bloc »). Tests `crates/engine/src/tests_project.rs` : `an_ambiguity_that_carries_a_link_is_listed_with_its_text_and_its_links_and_assigns_no_old_id`, `an_ambiguity_that_carries_no_link_is_counted_and_not_listed`, `confirming_the_same_block_keeps_the_old_id_is_one_undo_step_and_survives_the_save`, `an_open_ambiguity_comes_back_after_a_save_and_a_reopen_and_can_still_be_confirmed`, `undoing_an_answer_after_the_save_puts_the_open_ambiguity_back`, `an_answer_is_not_revived_by_typing_the_paragraph_back_to_its_old_text`, `links_left_without_a_block_are_listed_at_every_open_not_only_the_one_that_found_them`. Interface `crates/ui-egui/tests/ui_links.rs` : `a_block_that_carries_a_link_is_listed_and_one_click_keeps_its_old_id`, `the_blocks_without_a_link_are_only_counted`, `the_links_left_without_a_block_have_their_own_section_behind_a_button`. Réserve : le panneau ne liste que les ambiguïtés qui portent un lien (décision humaine du 2026-11-27) ; les autres reçoivent un id neuf et sont comptées. Aucun écran ne crée de lien aujourd'hui (bible : SC-013), donc le cas « avec lien » n'est vu que par les tests ; validation manuelle : § 2, E. | 🟡 |
| 5 | « Sauvegarde atomique + reprise après crash simulé entre écriture Fountain et SQLite » | ADR-003 ([PR #12](https://github.com/JulienCr/StoryCraft/pull/12)), crate [PR #39](https://github.com/JulienCr/StoryCraft/pull/39), application [PR #48](https://github.com/JulienCr/StoryCraft/pull/48), correctifs #52 et #53 (issues fermées). Matrice de crash par processus tué, `crates/storycraft-project/tests/crash_matrix.rs` : `crash_c0_validated_keeps_old` à `crash_c9_committed_is_clean`, dont `crash_c3_journal_committed_rolls_forward` et `crash_c6_renamed_rolls_forward` (entre l'écriture du fichier et la base), `a_crash_during_recovery_is_recovered_by_the_next_recovery`. Écriture atomique : `a_crash_at_any_step_before_the_rename_leaves_the_original_intact` (`crates/storycraft-fs/tests/fs.rs`). Application : `an_interrupted_save_is_replayed_before_the_session_sees_the_text`, `an_autosave_survives_a_crash_and_is_offered_with_its_text`, `an_autosave_restores_native_only_data_that_a_crash_would_have_lost` (`tests_project.rs`) ; `an_autosave_left_by_a_crash_is_offered_and_restored_with_a_click` (`ui_project.rs`). Migrations : `a_process_killed_in_the_middle_of_a_migration_leaves_the_old_schema_and_the_data` (`migration.rs`). Un crash réel de l'application reste à vérifier à la main (§ 2, C). | ✅ |
| 6 | « CI `cargo test`, `cargo clippy`, format, tests de contrats et fixtures, sans régression des 96 tests du moteur importé » | Workflow `.github/workflows/storycraft-poc.yml` : `cargo fmt --all --check` et `cargo clippy --locked --workspace --all-targets -- -D warnings` (Linux, ajoutés par la [PR #68](https://github.com/JulienCr/StoryCraft/pull/68), `219cda1`, qui corrige aussi le lint de `crates/doc/src/title.rs`), `cargo build --workspace --all-targets`, `cargo xtask layers`, `cargo test --locked --workspace` sur Linux, Windows et macOS, plus quatre spikes. Run vert complet sur `219cda1` ([run 46100632958](https://github.com/JulienCr/StoryCraft/actions/runs/46100632958), 3 jobs) ; le run du head `b5daa08` ([run 46108150033](https://github.com/JulienCr/StoryCraft/actions/runs/46108150033)) était en cours à la rédaction. Corpus et contrats : crate `storycraft-corpus`. Réserves : (a) clippy et fmt ne tournent que sur Linux ; (b) les 96 tests amont ne sont pas comptés à part : ils tournent dans `--workspace` et aucun n'échoue, mais une suppression silencieuse ne serait pas vue. Je lis le critère comme « aucun test amont ne casse », ce que la CI prouve. | ✅ |

### Exigences de qualité applicables à S0 (spec §5 et §6)

Hors critères de la gate, pour situer les preuves. « Aucune preuve » signifie qu'aucun test du dépôt n'a été trouvé, pas que l'exigence est violée.

| Exigence | État |
| --- | --- |
| QA-001 | Chaque PR de code porte des tests de comportement ; non-régression amont via `cargo test --workspace`. |
| QA-002 | Build seul insuffisant : vérifications Windows manuelles en attente (§ 2). |
| QA-010, QA-014 | Couverts par les lignes 2 et 5. |
| QA-015 (0 appel réseau) | Aucune preuve : pas de test de trafic. Le spike IA est sans réseau ([PR #60](https://github.com/JulienCr/StoryCraft/pull/60)), cela ne couvre pas le lancement de l'application. |
| QA-017 (portabilité macOS/Windows) | Chemins de projet relatifs et collision de casse testés (`document_paths_are_package_relative_and_portable`, `two_paths_or_ids_differing_only_by_case_collide`). Normalisation NFC/NFD non couverte (#41). Aller-retour réel macOS ⏸ (gate S1). |
| QA-018 (pertes documentées) | Couvert par la ligne 2 ; ADR-002 inventorie les pertes. |
| QA-021 (corpus) | Corpus SC-002 (10 fixtures, FDX, document long) exécuté sur 3 OS ([PR #7](https://github.com/JulienCr/StoryCraft/pull/7)). |
| QA-011, QA-012, QA-013 (performances) | Pas de mesure p95 de saisie ni d'ouverture dans le dépôt, hors plafonds de sanité (`long_document_sanity_ceiling`) et `reconcile_perf.rs`. Ce sont des objectifs « à mesurer », pas des critères S0 de la spec. |
| QA-023 | Snapshots kittest présents ; tests manuels clavier/IME : W1–W24, macOS ⏸ (gate S1). |
| QA-025 | `cargo test --workspace` en CI sur 3 OS ; voir ligne 6 pour la réserve sur le compte des tests amont. |

## 2. À faire à la main sur Windows pour fermer la gate

Prérequis : Windows 11, `cargo run -p scriptcraft --release` (binaire `storycraft`), clavier AZERTY FR installé, Word et Bloc-notes disponibles. Chaîne de test : `Élise « entre » à l'heure… œuvre — ça`, plus `ÊTRE`, `où`, `maïs`, `NOËL`. Noter OK, KO (capture et étapes) ou N/A pour chaque case. Les étapes A à C reprennent les textes de la [checklist](../qualification/manual-checklist.md) et des PR #24 et #48.

### A. Checklist W1–W24 (critère 1a)

- [ ] **W1** Clavier FR : `^` puis `e`. Attendu : `ê`.
- [ ] **W2** `^` puis espace, `¨` puis `e`, `` ` `` puis `a`. Attendu : `^`, `ë`, `à`.
- [ ] **W3** `AltGr+É`, `AltGr+0`, `Maj+é` selon la disposition. Attendu : caractères corrects, pas de doublon.
- [ ] **W4** Dans une Parenthèse, `^` puis `e`. Attendu : `(ê)`, pas de parenthèse en trop.
- [ ] **W5** `Verr. Maj.` puis `é`. Attendu : `É`, pas de `?`.
- [ ] **W6** `Alt+0156`, `Alt+0171`, `Alt+0187`. Attendu : `œ`, `«`, `»`.
- [ ] **W7** IME japonais : `nihongo`, Espace, Entrée. Attendu : texte composé inséré une fois, sans lettres latines résiduelles.
- [ ] **W8** Fenêtre de candidats de l'IME. Attendu : à côté du curseur.
- [ ] **W9** `Win+.` puis 😀 et 👨‍👩‍👧. Attendu : insérés ; noter le rendu (anomalie connue #15 : `?` possible).
- [ ] **W10** `Ctrl+C` d'un passage accentué, coller dans Word et Bloc-notes. Attendu : accents intacts.
- [ ] **W11** Copier depuis Word (guillemets typographiques, tiret cadratin), `Ctrl+V`. Attendu : caractères intacts, aucun style Word.
- [ ] **W12** Copier plusieurs paragraphes dans l'app, coller dans l'app. Attendu : éléments conservés.
- [ ] **W13** Même copie, coller dans le Bloc-notes. Attendu : Fountain lisible.
- [ ] **W14** `Ctrl+Z`, `Ctrl+Y`, `Ctrl+Maj+Z` après une frappe longue. Attendu : annulation par groupe cohérent, rien de perdu.
- [ ] **W15** Enregistrer sous `séance-été.fountain`. Attendu : nom exact dans l'Explorateur.
- [ ] **W16** Ouvrir ce fichier, aussi par glisser-déposer. Attendu : document identique.
- [ ] **W17** Ouvrir un `.fdx` produit par Final Draft. Attendu : éléments et accents corrects.
- [ ] **W18** Affichage 150 % puis 200 %. Attendu : texte net, page stable, curseur aligné.
- [ ] **W19** Deux écrans à échelles différentes, déplacer la fenêtre. Attendu : ni flou persistant ni fenêtre mal dimensionnée.
- [ ] **W20** Imprimer vers « Microsoft Print to PDF ». Attendu : PDF correct, pagination identique à l'export PDF.
- [ ] **W21** Imprimante réelle, si disponible. Attendu : marges et nombre de pages identiques à l'export PDF.
- [ ] **W22** Export PDF, rechercher `œuvre` dans un lecteur. Attendu : texte sélectionnable et recherchable.
- [ ] **W23** Fermer avec des modifications non enregistrées. Attendu : invite de confirmation, la fenêtre se ferme sans blocage.
- [ ] **W24** Bascule en thème sombre puis relance. Attendu : préférence conservée.

### B. Dialogues de sauvegarde Fountain, PR #24 (critère 2)

- [ ] **B1** Ouvrir un `.fountain` avec boneyards et en CRLF, modifier une réplique, `Ctrl+S`. Attendu : fichier identique sauf la réplique (comparer avec un diff), aucune copie rotative dans le dossier de données.
- [ ] **B2** Ouvrir sans modifier, `Ctrl+S`. Attendu : la date de modification du fichier ne bouge pas.
- [ ] **B3** Modifier la page de titre, `Ctrl+S`. Attendu : dialogue des pertes ; Annuler n'écrit rien ; « Enregistrer quand même » écrit et `<données>/pristine/…/original.fountain` contient l'original ; refaire plusieurs fois, la copie reste la première.
- [ ] **B4** Ouvrir un fichier Latin-1. Attendu : dialogue d'encodage (Latin-1, Windows-1252, Annuler). Ajouter `€`, enregistrer : dialogue de conversion.
- [ ] **B5** Modifier le fichier dans un autre éditeur, puis enregistrer. Attendu : dialogue de changement externe ; essayer les trois boutons.
- [ ] **B6** Fichier avec `/*` non fermé. Attendu : fenêtre d'avertissement à l'ouverture.
- [ ] **B7** Script avec balises de production ou changements suivis, `Ctrl+S` sur un `.fountain`. Attendu : dialogue des données natives ; « Enregistrer en FDX… » ouvre le sélecteur.
- [ ] **B8** Fichier > Exporter > Fountain. Attendu : rapport avant écriture, case du bloc `ScriptCraft board`.
- [ ] **B9** Enregistrer pendant qu'un autre programme tient le fichier sans partage de suppression. Attendu : message « occupé », original intact.
- [ ] **B10** Fermer la fenêtre avec une sauvegarde en attente d'un dialogue. Attendu : la fenêtre ne se ferme pas.

### C. Projet `.storycraft`, 7 points de la PR #48 (critère 5)

- [ ] **C1** Fichier > Créer un projet enrichi… depuis un `.fountain` réel (boîte d'enregistrement native), puis Ouvrir un projet… (sélecteur de dossier) et la liste des récents. Attendu : le projet se crée et se rouvre ; l'original n'est pas modifié.
- [ ] **C2** Tuer le processus avec des modifications non enregistrées, relancer, ouvrir le projet. Attendu : offre d'autosave ; « Restaurer » rend le texte.
- [ ] **C3** Tenir `scripts/*.fountain` ouvert dans un outil sans partage de suppression, enregistrer. Attendu : dialogue « Réessayer », puis réussite une fois le fichier libéré.
- [ ] **C4** Modifier le script dans un autre éditeur entre deux sessions, rouvrir. Attendu : dialogue, puis avertissement avec les comptes d'ids. Avec #65 fusionnée, voir aussi E.
- [ ] **C5** Enregistrement avec perte (commentaire `/* */` plus changement de page de titre). Attendu : confirmation, puis « L'original est conservé ».
- [ ] **C6** Fichier > Collaborer… avec un projet ouvert. Attendu : refus avec message d'état.
- [ ] **C7** Quitter avec des modifications et « Ne pas enregistrer ». Attendu : l'autosave est supprimée.

### D. Comportements ajoutés depuis (PR #61, #62)

- [ ] **D1** Premier lancement avec l'ancien dossier ScriptCraft ([PR #62](https://github.com/JulienCr/StoryCraft/pull/62)). Poser un faux dossier de données `scriptcraft` de la plateforme contenant un fichier repérable (réglages, fichier récent), vérifier qu'aucun dossier `storycraft` n'existe, lancer sans `--config-dir` ni `SCRIPTCRAFT_CONFIG_DIR`. Attendu : un dossier `storycraft` apparaît avec le contenu copié, sans dossier `storycraft.migrating` résiduel.
- [ ] **D2** Après D1, comparer l'ancien dossier. Attendu : inchangé (rien déplacé ni supprimé).
- [ ] **D3** Relancer l'application. Attendu : aucune seconde copie ; un réglage modifié dans `storycraft` n'est pas écrasé.
- [ ] **D4** Profil sans langue enregistrée (dossier neuf). Attendu : l'interface démarre en français : menus, dialogues, barre d'état ; typographie française (espace avant `:` `;` `!` `?`, guillemets « »). Titre de fenêtre, À propos et menus disent « StoryCraft ».
- [ ] **D5** Choisir English dans les préférences, quitter, relancer. Attendu : le choix est respecté.
- [ ] **D6** Relire les libellés que la PR #62 demande de faire valider par un francophone : « Dépouillement », « Fiches », « Jeu », « Répliques simultanées », « Accessoires de décor », « Végétation », « Plan ». Noter ceux à corriger.
- [ ] **D7** Correcteur français ([PR #61](https://github.com/JulienCr/StoryCraft/pull/61)). Taper `L'école où j'ai appris à écrire était près de la rivière.` avec la vérification orthographique activée. Attendu : aucune faute signalée.
- [ ] **D8** Taper `Lécole` et `ecrire`. Attendu : les deux sont signalés, avec une suggestion correcte (la PR #61 le teste sur ces deux mots).
- [ ] **D9** Créer un personnage au nom inventé (cue en majuscules) et l'utiliser dans le script. Attendu : ce nom n'est pas signalé comme faute (la PR #61 le teste côté moteur).

### E. Panneau « Liens à vérifier », PR #65 (fusionnée en `b5daa08`)

Comportement final d'après la [PR #65](https://github.com/JulienCr/StoryCraft/pull/65) : une ambiguïté qui porte un lien reste ouverte, enregistrement et réouverture compris, tant que l'auteur n'a pas répondu ; une réponse « même bloc » ne vit que tant que son ambiguïté est ouverte ; les liens restés sans bloc sont listés à chaque ouverture. Les autres ambiguïtés reçoivent un id neuf et sont seulement comptées.

- [ ] **E1** Créer un projet depuis un `.fountain` de deux scènes, enregistrer, quitter. Modifier `scripts/*.fountain` dans un autre éditeur (réécrire une réplique, déplacer une scène), rouvrir. Attendu : dialogue « modifié hors de StoryCraft », puis ouverture ; pas de fenêtre « Liens à vérifier » si aucune ambiguïté ne porte de lien ; le compteur « N autres blocs ont reçu un nouvel identifiant » est affiché.
- [ ] **E2** Même scénario avec deux scènes identiques dont l'une est supprimée dans l'éditeur externe. Attendu : aucun bloc n'est rattaché au hasard (id neuf ou ambiguïté comptée, jamais l'id d'une autre scène).
- [ ] **E3** Cas avec lien. Aucun écran ne permet de créer un lien aujourd'hui (la bible n'a pas d'écran ; notes et signets sont des champs du paragraphe, hors du scan). Ce cas ne se déclenche à la main que par une ligne de table annexe qui cite l'id du bloc (commande `project.applyPatches`, table de test) ; la PR #65 ne décrit pas de procédure pas à pas. À défaut, ce point reste couvert par les tests cités en ligne 4 et se note « non vérifié à la main ».
- [ ] **E4** Si E3 est réalisable : ouvrir le panneau, cliquer « Même bloc » sur une ambiguïté, enregistrer, fermer, rouvrir. Attendu : réponse conservée, pas de nouvelle question. Sur une autre ambiguïté, enregistrer sans répondre, rouvrir : elle est encore ouverte. `Ctrl+Z` après une réponse enregistrée la remet ouverte.
- [ ] **E5** Si E3 est réalisable : supprimer dans l'éditeur externe un bloc qui porte un lien, rouvrir. Attendu : le bouton « N liens sans bloc » ou la section « Liens restés sans bloc » apparaît à chaque ouverture suivante.

**Total : 24 (A) + 10 (B) + 7 (C) + 9 (D) + 5 (E) = 55 étapes.** E3 à E5 dépendent d'un moyen de créer un lien ; sans lui, elles restent « non vérifiées à la main ».

## 3. Blocages ouverts et risques

Issues ouvertes au 2026-11-28 (`gh issue list --state open`).

| Élément | Lien avec S0 | Bloque la gate ? |
| --- | --- | --- |
| [PR #65](https://github.com/JulienCr/StoryCraft/pull/65) SC-005b | Fusionnée : le critère 4 passe de ❌ à 🟡. Reste la validation manuelle (§ 2, E), limitée par l'absence d'écran qui crée un lien. | Oui, jusqu'à la validation humaine du critère 4. |
| [PR #68](https://github.com/JulienCr/StoryCraft/pull/68) CI clippy et fmt | Fusionnée : critère 6 ✅. Clippy et fmt tournent sur Linux seulement ; le compte des 96 tests amont n'est pas suivi. | Non. |
| macOS non testé à la main | Critère 1b sorti de la gate S0 par décision humaine (2026-11-28) ; validation manuelle reportée à la gate S1. La CI macOS tourne déjà. | Non : macOS n'est plus dans la gate S0. Le texte de la spec ([06 §4](../spec/06-DELIVERY-QUALITY.md)) cite encore macOS ; l'écart est une décision humaine, pas un oubli. |
| [#15](https://github.com/JulienCr/StoryCraft/issues/15) emoji affichés `?` | Anomalie A2 de SC-001, prévue en S1 (SC-011). Le texte est conservé. Résultat de W9 à noter. | Non, à documenter dans W9. |
| [#38](https://github.com/JulienCr/StoryCraft/issues/38) mutation hors session de même longueur | Robustesse de l'identité (critère 3). Cas hors commande décrit dans l'issue. | Non, sauf mesure contraire. |
| [#41](https://github.com/JulienCr/StoryCraft/issues/41) collision de chemins NFC/NFD | Concerne macOS (HFS+, APFS), donc QA-017 et le report macOS. | Non pour Windows ; à traiter avant la validation macOS de la gate S1. |
| [#49](https://github.com/JulienCr/StoryCraft/issues/49) restaurer le texte d'un journal divergent | Le texte journalisé est gardé sous `backups/diverged/` ; « garder le fichier du disque » fonctionne. Il manque l'option de restauration. | Non (pas de perte, option manquante). |
| [#51](https://github.com/JulienCr/StoryCraft/issues/51) finitions d'interface | Le point 1 (message de statut qui se superpose dans les dialogues de perte) peut gêner la lecture pendant B3 et C5. | Non, mais relire l'issue avant B et C. |
| [#63](https://github.com/JulienCr/StoryCraft/issues/63), [#64](https://github.com/JulienCr/StoryCraft/issues/64) bible (renommage) | Relèvent de SC-013, hors critères S0. | Non. |
| #52, #53 (fermées) | Récupération de projet : « Garder le fichier du disque » et perte des données natives après crash. #53 était bloquante S0, corrigée ([PR #56](https://github.com/JulienCr/StoryCraft/pull/56)). | Non, levées. |

Risques sans issue :

- Le run CI du head `b5daa08` n'était pas terminé à la rédaction. Le dernier run complet vert est celui de `219cda1` (clippy, fmt et tests sur 3 OS) ; `b5daa08` ajoute la PR #65. Revérifier avant de conclure.
- La PR #65 a changé la réconciliation et l'enregistrement du projet : faire C4 et C5 avec un build qui la contient.
- Un seul testeur et une seule machine (Windows 11, build 10.0.26300) : IME et HiDPI multi-écrans (W7, W8, W18, W19) ne sont pas représentatifs d'autres configurations.

## 4. Verdict

La gate S0 ne peut pas être déclarée passée tant que l'humain n'a pas validé, mais plus aucun critère n'est sans preuve. Sur 7 lignes : 4 sont prouvées par CI et tests (2, 3, 5, 6), 2 attendent la validation humaine (1a, 4) et 1 est sortie de la gate par décision humaine (1b, macOS). La gate peut passer si les 55 étapes de la section 2 sont cochées sans KO ; macOS est hors de la gate S0 par décision humaine du 2026-11-28 (validation manuelle à la gate S1) et n'est plus une condition. La CI exécute déjà la compilation et `cargo test --workspace` sur macOS, mais aucun parcours manuel macOS n'a été fait : la gate S0 ne dit rien de macOS au-delà de cela. Deux limites restent : le cas « ambiguïté avec lien » du critère 4 n'est reproductible à la main que par une commande de test, faute d'écran qui crée des liens, et les 96 tests amont ne sont pas comptés individuellement. Aucun statut `DONE` n'est proposé ici.
