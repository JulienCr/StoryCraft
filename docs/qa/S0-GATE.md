# Revue de la gate S0 (SC-010)

Revue des critères « S0 — Gate de fiabilité » de [06-DELIVERY-QUALITY.md](../spec/06-DELIVERY-QUALITY.md) §4, à la date du 2026-11-28, sur `main` au commit `6b25c0b`. Ce document rassemble des preuves et liste ce qu'un humain doit encore faire. Il ne déclare rien terminé : SC-010 reste `TODO` ou `REVIEW` dans `ROADMAP.md`, que l'orchestrateur met à jour.

Légende : ✅ prouvé par CI ou tests · 🟡 en attente de validation humaine · ❌ non satisfait · ⏸ reporté par décision humaine (macOS : Windows d'abord, décision du 2026-11-27).

Convention : ✅ signifie que la preuve automatique existe. Les vérifications manuelles que la roadmap exige en plus (dialogues natifs, redémarrage réel) sont listées en section 2 et pèsent sur le verdict, pas sur le statut de la ligne.

## 1. Critères de la gate

Le premier critère de la spec couvre deux systèmes ; il est scindé en 1a (Windows) et 1b (macOS). Cela donne 7 lignes pour 6 critères.

| # | Critère (spec §4, S0) | Preuves | Statut |
| --- | --- | --- | --- |
| 1a | « App ScriptCraft importée démarre et édite un long texte [...] Windows ; touches, presse-papiers, accents, Unicode et IME vérifiés » | Pilote automatique `scripts/qualify/qualify_desktop.py` : 30 contrôles, 0 échec ([rapport](../qualification/SC-001-windows.md), [PR #5](https://github.com/JulienCr/StoryCraft/pull/5)). Document long : `long_document_sanity_ceiling`, `layout_page_counts` (`crates/storycraft-corpus/tests/corpus.rs`). Unicode : `edits_at_every_char_boundary_undo_and_redo_exactly`, `backspace_granularity_is_per_grapheme` (`unicode_editing.rs`), fix [PR #18](https://github.com/JulienCr/StoryCraft/pull/18). Limite : le pilote injecte des événements egui, il ne passe ni par winit ni par l'OS (touches mortes, IME, presse-papiers système, dialogues natifs non exercés, cf. [checklist](../qualification/manual-checklist.md)). | 🟡 W1–W24 à faire à la main |
| 1b | Même critère sur macOS | CI macOS : compile et `cargo test --workspace` passent ([PR #5](https://github.com/JulienCr/StoryCraft/pull/5), [run 45986429764](https://github.com/JulienCr/StoryCraft/actions/runs/45986429764)). Aucune ligne M1–M20 n'a été exécutée. | ⏸ |
| 2 | « Même scénario exporté/importé en Fountain sans disparition silencieuse de blocs non pris en charge ; rapport des éléments non conservés » | ADR-002 accepté. Écriture non destructive ([PR #17](https://github.com/JulienCr/StoryCraft/pull/17), [PR #24](https://github.com/JulienCr/StoryCraft/pull/24), [PR #43](https://github.com/JulienCr/StoryCraft/pull/43)). Tests `crates/storycraft-fountain-src/tests/` : `unmodified_fountain_is_not_rewritten`, `inline_boneyard_survives_edit_of_its_paragraph`, `a_patch_that_drops_a_boneyard_is_rejected_even_when_the_script_still_reads_back`, `losses_report_what_a_full_write_would_remove`, `native_fields_are_reported_in_loss_report`, `export_fountain_reports_what_is_not_included`, `invalid_utf8_is_never_reinterpreted_silently`, `unclosed_boneyard_warns_on_open_and_tail_survives_save`. Corpus : `source_fidelity_known_losses`, `fdx_roundtrip_fidelity` (`storycraft-corpus/tests/corpus.rs`). Interface : `a_lossy_save_asks_first_and_keeps_the_original_outside_the_rotation`, `export_shows_its_report_before_writing` (`crates/ui-egui/tests/ui_fountain.rs`). Issues #9, #10, #11, #22, #27, #40 fermées. | ✅ (dialogues natifs : § 2, B) |
| 3 | « Déplacement, duplication, split, merge et suppression de scènes avec ID et ancre corrects » | ADR-001 accepté ([PR #6](https://github.com/JulienCr/StoryCraft/pull/6)), registre branché ([PR #34](https://github.com/JulienCr/StoryCraft/pull/34), [CI](https://github.com/JulienCr/StoryCraft/actions/runs/46043458525)). Tests `crates/engine/src/tests_identity.rs` : `move_scene_keeps_all_ids_and_content_alone_follows_it`, `moving_a_scene_past_its_identical_twin_carries_the_ids_and_is_undoable`, `copy_paste_of_a_scene_gets_new_ids_even_before_the_original`, `cut_and_paste_is_a_move_that_revives_the_same_ids`, `join_keeps_the_first_block_and_tombstones_the_second_as_merged`, `split_in_the_middle_keeps_the_id_on_the_first_half`, `deleting_a_scene_tombstones_it_and_its_ids_are_never_reused`, `undo_and_redo_restore_exact_ids_without_minting`. Propriété : `random_commands_with_undo_and_redo_never_break_identity` (`tests_identity_prop.rs`). Réserve : au S0, « ancre » désigne l'identité de bloc et de scène (ARCH-011). Les ancres de sélection (DATA-023) sont « MUST S1 » et ne sont pas implémentées (SC-015 `TODO`). | ✅ |
| 4 | « Scènes similaires et édition externe → ambiguïté affichée et réparable, jamais attachement arbitraire » | Moteur : [PR #45](https://github.com/JulienCr/StoryCraft/pull/45), tests `crates/storycraft-identity/tests/reconcile.rs` : `identical_twin_scenes_reordered_are_flagged_and_never_swapped`, `deleting_one_of_two_identical_scenes_externally_is_flagged_not_guessed`, `an_explicit_correspondence_resolves_the_deletion_of_a_twin_scene`, `a_verbatim_copy_beside_an_edited_original_leaves_both_ambiguous` ; `external_edit_calibration_on_corpus` (`reconcile_random.rs`, 0 réattribution hors règle sur 5000 graines selon la PR). Application : `an_external_edit_between_sessions_asks_first_and_never_reassigns_an_id` (`tests_project.rs`). **Manque sur `main` : l'affichage et la réparation.** Le panneau « Liens à vérifier » et le remplacement de l'appariement préfixe/suffixe par `reconcile` sont dans la [PR #65](https://github.com/JulienCr/StoryCraft/pull/65), non fusionnée (brouillon, revue interne en attente). Sur `main`, une ambiguïté n'est pas présentée à l'auteur. | ❌ passe à 🟡 si #65 est fusionnée |
| 5 | « Sauvegarde atomique + reprise après crash simulé entre écriture Fountain et SQLite » | ADR-003 ([PR #12](https://github.com/JulienCr/StoryCraft/pull/12)), crate [PR #39](https://github.com/JulienCr/StoryCraft/pull/39), application [PR #48](https://github.com/JulienCr/StoryCraft/pull/48), correctifs #52 et #53 (issues fermées). Matrice de crash par processus tué, `crates/storycraft-project/tests/crash_matrix.rs` : `crash_c0_validated_keeps_old` à `crash_c9_committed_is_clean`, dont `crash_c3_journal_committed_rolls_forward` et `crash_c6_renamed_rolls_forward` (entre l'écriture du fichier et la base), `a_crash_during_recovery_is_recovered_by_the_next_recovery`. Écriture atomique : `a_crash_at_any_step_before_the_rename_leaves_the_original_intact` (`crates/storycraft-fs/tests/fs.rs`). Application : `an_interrupted_save_is_replayed_before_the_session_sees_the_text`, `an_autosave_survives_a_crash_and_is_offered_with_its_text`, `an_autosave_restores_native_only_data_that_a_crash_would_have_lost` (`tests_project.rs`) ; `an_autosave_left_by_a_crash_is_offered_and_restored_with_a_click` (`ui_project.rs`). Migrations : `a_process_killed_in_the_middle_of_a_migration_leaves_the_old_schema_and_the_data` (`migration.rs`). Un crash réel de l'application reste à vérifier à la main (§ 2, C). | ✅ |
| 6 | « CI `cargo test`, `cargo clippy`, format, tests de contrats et fixtures, sans régression des 96 tests du moteur importé » | Workflow `.github/workflows/storycraft-poc.yml` : `cargo build`, `cargo xtask layers`, `cargo test --locked --workspace`, quatre spikes, sur Linux, Windows et macOS ; vert sur `67b4289` ([run 46090795095](https://github.com/JulienCr/StoryCraft/actions/runs/46090795095), 3 jobs). Le run du head courant `6b25c0b` ([run 46096778304](https://github.com/JulienCr/StoryCraft/actions/runs/46096778304)) était en cours à la rédaction (job macOS vert) ; l'attribution des assets est verte ([run 46096778259](https://github.com/JulienCr/StoryCraft/actions/runs/46096778259)). Corpus et contrats : crate `storycraft-corpus`. **Écarts :** (a) le workflow n'exécute ni `cargo clippy` ni `cargo fmt --check` (ils sont dans `cargo xtask ci`, lancé en local seulement) ; (b) le lint `crates/doc/src/title.rs:220` échoue sous Rust 1.100 (noté dans [HANDOFF](../orchestration/HANDOFF.md), non remesuré ici) ; (c) aucun compte des 96 tests amont n'est suivi : ils tournent dans `--workspace`, mais rien ne prouve que le total n'a pas baissé. `cargo fmt --all --check` passe en local. | ❌ |

### Exigences de qualité applicables à S0 (spec §5 et §6)

Hors critères de la gate, pour situer les preuves. « Aucune preuve » signifie qu'aucun test du dépôt n'a été trouvé, pas que l'exigence est violée.

| Exigence | État |
| --- | --- |
| QA-001 | Chaque PR de code porte des tests de comportement ; non-régression amont via `cargo test --workspace`. |
| QA-002 | Build seul insuffisant : vérifications Windows manuelles en attente (§ 2). |
| QA-010, QA-014 | Couverts par les lignes 2 et 5. |
| QA-015 (0 appel réseau) | Aucune preuve : pas de test de trafic. Le spike IA est sans réseau ([PR #60](https://github.com/JulienCr/StoryCraft/pull/60)), cela ne couvre pas le lancement de l'application. |
| QA-017 (portabilité macOS/Windows) | Chemins de projet relatifs et collision de casse testés (`document_paths_are_package_relative_and_portable`, `two_paths_or_ids_differing_only_by_case_collide`). Normalisation NFC/NFD non couverte (#41). Aller-retour réel macOS ⏸. |
| QA-018 (pertes documentées) | Couvert par la ligne 2 ; ADR-002 inventorie les pertes. |
| QA-021 (corpus) | Corpus SC-002 (10 fixtures, FDX, document long) exécuté sur 3 OS ([PR #7](https://github.com/JulienCr/StoryCraft/pull/7)). |
| QA-011, QA-012, QA-013 (performances) | Pas de mesure p95 de saisie ni d'ouverture dans le dépôt, hors plafonds de sanité (`long_document_sanity_ceiling`) et `reconcile_perf.rs`. Ce sont des objectifs « à mesurer », pas des critères S0 de la spec. |
| QA-023 | Snapshots kittest présents ; tests manuels clavier/IME : W1–W24, macOS ⏸. |
| QA-025 | Voir ligne 6, écarts (a) à (c). |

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

### E. Panneau « Liens à vérifier », PR #65 (en revue, non fusionnée)

À faire seulement après la fusion de la [PR #65](https://github.com/JulienCr/StoryCraft/pull/65). Elle est en brouillon, revue interne « pending ». Ses CI (3 OS, assets) sont vertes.

- [ ] **E1** Créer un projet depuis un `.fountain` de deux scènes, enregistrer, quitter. Modifier `scripts/*.fountain` dans un autre éditeur (réécrire une réplique, déplacer une scène), rouvrir. Attendu : dialogue « modifié hors de StoryCraft », puis ouverture ; la barre d'état donne un nombre de liens à vérifier et le compteur « N autres blocs ont reçu un nouvel identifiant ».
- [ ] **E2** Même scénario avec deux scènes identiques dont l'une est supprimée dans l'éditeur externe. Attendu : aucun bloc n'est rattaché au hasard ; l'ambiguïté est comptée ou listée.
- [ ] **E3** Cas avec lien : le panneau ne liste que les ambiguïtés qui portent un lien. Aujourd'hui l'interface ne permet pas de créer un tel lien (la bible n'a pas d'écran, SC-013 ; notes et signets sont des champs du paragraphe, exclus du scan). Ce cas n'est vérifiable à la main que par la commande de test `project.applyPatches` ou par la procédure décrite dans la PR #65. Sans procédure documentée, ce point ne repose que sur les tests de la PR.
- [ ] **E4** Si un lien est présent : « Même bloc » puis « Nouveau bloc » dans le panneau ; enregistrer, fermer, rouvrir. Attendu : une ambiguïté non répondue reste ouverte après réouverture ; une réponse donnée n'est pas redemandée ; `Ctrl+Z` après réponse restaure l'état précédent.

**Total : 24 (A) + 10 (B) + 7 (C) + 9 (D) + 4 (E) = 54 étapes.** E3 et E4 dépendent d'un moyen de créer un lien.

## 3. Blocages ouverts et risques

Issues ouvertes au 2026-11-28 (`gh issue list --state open`).

| Élément | Lien avec S0 | Bloque la gate ? |
| --- | --- | --- |
| [PR #65](https://github.com/JulienCr/StoryCraft/pull/65) SC-005b | Seul moyen de rendre le critère 4 satisfait (affichage et réparation). Brouillon, revue interne en attente. | **Oui** tant qu'elle n'est pas fusionnée et validée. |
| CI sans clippy ni fmt (critère 6) | Pas d'issue ouverte pour cet écart. Ajouter ces étapes au workflow ; régler d'abord le lint `crates/doc/src/title.rs:220`. | **Oui** au sens strict de la spec, sauf arbitrage humain qui assouplit le critère. |
| Compte des 96 tests amont | Aucun suivi ; seul « workspace vert » est prouvé. | Oui avec le critère 6, ou à assouplir par décision. |
| macOS non testé | Critère 1b ⏸ par décision humaine. | Non pour la validation Windows ; oui pour une gate « macOS et Windows » au sens littéral. |
| [#15](https://github.com/JulienCr/StoryCraft/issues/15) emoji affichés `?` | Anomalie A2 de SC-001, prévue en S1 (SC-011). Le texte est conservé. Résultat de W9 à noter. | Non, à documenter dans W9. |
| [#38](https://github.com/JulienCr/StoryCraft/issues/38) mutation hors session de même longueur | Robustesse de l'identité (critère 3). Cas hors commande décrit dans l'issue. | Non, sauf mesure contraire. |
| [#41](https://github.com/JulienCr/StoryCraft/issues/41) collision de chemins NFC/NFD | Concerne macOS (HFS+, APFS), donc QA-017 et le report macOS. | Non pour Windows ; à traiter avant la validation macOS. |
| [#49](https://github.com/JulienCr/StoryCraft/issues/49) restaurer le texte d'un journal divergent | Le texte journalisé est gardé sous `backups/diverged/` ; « garder le fichier du disque » fonctionne. Il manque l'option de restauration. | Non (pas de perte, option manquante). |
| [#51](https://github.com/JulienCr/StoryCraft/issues/51) finitions d'interface | Le point 1 (message de statut qui se superpose dans les dialogues de perte) peut gêner la lecture pendant B3 et C5. | Non, mais relire l'issue avant B et C. |
| [#63](https://github.com/JulienCr/StoryCraft/issues/63), [#64](https://github.com/JulienCr/StoryCraft/issues/64) bible (renommage) | Relèvent de SC-013, hors critères S0. | Non. |
| #52, #53 (fermées) | Récupération de projet : « Garder le fichier du disque » et perte des données natives après crash. #53 était bloquante S0, corrigée ([PR #56](https://github.com/JulienCr/StoryCraft/pull/56)). | Non, levées. |

Risques sans issue :

- Le run CI du head `6b25c0b` n'était pas terminé à la rédaction. Le dernier run complet vert est celui de `67b4289`, dont `6b25c0b` ne diffère que par l'interface française et le renommage ([PR #62](https://github.com/JulienCr/StoryCraft/pull/62), ses propres checks sont verts). Revérifier avant de conclure.
- La PR #65 modifie la réconciliation et l'enregistrement du projet. Les étapes C4 et C5 doivent être refaites après sa fusion, car elles changent de comportement.
- Un seul testeur et une seule machine (Windows 11, build 10.0.26300) : IME et HiDPI multi-écrans (W7, W8, W18, W19) ne sont pas représentatifs d'autres configurations.

## 4. Verdict

La gate S0 ne peut pas passer à l'état actuel de `main`. Deux critères ne sont pas satisfaits : le critère 4 (l'ambiguïté d'une édition externe n'est ni affichée ni réparable avant la fusion de la PR #65) et le critère 6 (la CI n'exécute ni clippy ni le contrôle de format, et le total des tests amont n'est pas suivi). Trois critères (2, 3, 5) sont prouvés par des tests, sous réserve des vérifications manuelles ; le critère 1 attend la validation humaine sous Windows et son volet macOS est reporté par décision. La gate peut passer si, ensemble : la PR #65 est fusionnée et son comportement validé (section 2, E) ; la CI ajoute clippy et fmt (après correction du lint de `title.rs`) ou l'humain assouplit explicitement ce critère ; les 54 étapes de la section 2 sont cochées sans KO ; l'humain confirme que macOS reste hors de cette gate. Aucun statut `DONE` n'est proposé ici.
