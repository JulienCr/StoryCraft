# Reprise de l'orchestration StoryCraft

> État au 2026-11-28 (exécution de nuit, session `main-orchestrator`). À lire avec [ROADMAP.md](../../ROADMAP.md), qui reste la source de vérité des statuts. Ce document décrit **comment** le travail est mené et **ce qui est en vol** au moment de la passation.

## 1. Protocole utilisé (fleet)

- Rôles : orchestrateur (décide, écrit les contrats, met à jour `ROADMAP.md`, seul à l'éditer) → **implementer** (`fleet-implementer`, `-high` pour le cœur) → **reviewer** interne (`fleet-reviewer`, vérifie le contrat par des contrôles observables, 2 tours max) → **integrator** (`fleet-integrator[-high]`, `gh pr ready`, skill `check-reviews`, fusion squash).
- Chaque PR porte en 1re ligne : `**Fleet** · owner: <rôle> · internal-review: pass@<sha> · returns: N · check-reviews@<hash>`. L'orchestrateur réécrit cette ligne à chaque passation.
- Un seul agent pousse sur une branche à la fois. Les contrats sont écrits en anglais, autonomes (fichiers possédés / interdits, critères d'acceptation, test discriminant qui doit échouer sur le parent, gates).
- Revue interne : donner des **contrôles qui peuvent échouer** (mutations, sondes, numstat), pas des questions à juger. C'est ce qui a trouvé la quasi-totalité des défauts réels.
- Petits correctifs (≤ 2 fichiers) : l'orchestrateur relit lui-même le diff au lieu d'un reviewer.
- Seul bot externe : `chatgpt-codex-connector` ; il relit au passage en ready et sur `@codex review`, pas au push. Il a trouvé un vrai défaut sur presque chaque PR de code.

## 2. Pièges appris (à rappeler dans chaque contrat)

- `rm`/`cp`/`mv` sont des alias interactifs qui bloquent : `\rm`, `command cp -f`.
- Worktrees d'agents sous `.claude/worktrees/` (ignorés) ; toujours indexer les fichiers explicitement, jamais `git add -A`. Nettoyer le worktree après fusion (`git worktree remove --force`, puis `git branch -D`).
- `.gitattributes` force LF : les variantes CRLF/BOM se construisent en code.
- La CI ne lance pas `cargo xtask ci` en entier : seulement build/test workspace, sonde, spikes `poc/*`, `cargo xtask layers` et un workflow séparé `cargo xtask assets` (tout `.fountain/.fdx/.png/police` ajouté exige une ligne dans `ATTRIBUTION.md`). Toute nouvelle crate doit être ajoutée à `LAYERS` dans `xtask/src/main.rs`.
- Le lint clippy préexistant `crates/doc/src/title.rs:220` échoue sous Rust 1.100 (hors périmètre, non corrigé).
- Le runner Linux manquait d'espace disque : une étape de nettoyage a été ajoutée au workflow (PR #34).
- Le dépôt `poc/scriptcraft-probe` est hors workspace : un changement de comportement de `parse`/`write` fait rougir ses tests de caractérisation (voulu).
- Le checkout principal `D:\dev\StoryCraft` porte une modification `.gitignore` non commitée de la session `storycraft-98` (SC-033) : ne pas la commiter.

## 3. Décisions humaines déjà prises (ne pas re-litiger)

Q-001 option A avec réserves (D-014) ; macOS reporté, validation Windows d'abord ; sauts de ligne durs → SC-012 ; `/*`/`[[` non fermé : avertir + préserver ; captures WordCraft retirées ; correcteur FR avec SC-011. Décisions orchestrateur : repli lossy = avertir et confirmer ; écriture atomique `std::fs::rename` sans `unsafe` ; bible durable au checkpoint ; patch des groupes d'undo = 1re PR de SC-009.

## 3b. Autorisations humaines pour l'exécution autonome (2026-11-27 au soir)

- **S1 autorisé** avant la validation manuelle de S0 : après SC-005b et la revue SC-010 (laissée `REVIEW` en attente de la validation Windows), enchaîner SC-013 (bible) et SC-011 (UI FR) — en parallèle seulement si les fichiers sont disjoints.
- **Rebranding SC-011** : nom affiché « StoryCraft » + exécutable `storycraft` ; crates `scriptcraft-*` inchangées (D-012) ; dossier de données migré par **copie**, jamais déplacement.
- **Dictionnaire FR** : Hunspell/Dicollecte sous MPL-2.0 autorisé, livré comme fichier séparé sous sa propre licence, provenance dans `ATTRIBUTION.md` ; le code reste MIT/Apache.
- **ADR-005 IA** : étude autorisée, sans appel payant. Priorité humaine : **`claude -p` par défaut et en premier**, puis compatibilité API OpenAI (compatible Ollama), puis API Claude. Statut « Proposé » ; la décision finale revient à l'humain.
- **Blocage** : passer la tâche en `BLOCKED` dans la roadmap avec la cause, préparer une feuille de décision, passer à la tâche suivante. Ne jamais improviser une décision structurante.
- Toujours interdit sans l'humain : dépense payante (fal, API), publication, changement de licence du code, migration destructive.

## 4. En vol au moment de la passation (mise à jour 2026-11-28)

| Travail | Branche / PR | Prochaine étape |
| --- | --- | --- |
| SC-005b panneau « Liens à vérifier » | [PR #65](https://github.com/JulienCr/StoryCraft/pull/65) | revue interne tour 2, puis intégration ; ajouter les clés `fr.json` (jeu prêt dans le corps de la PR) |
| SC-033 base de connaissance personnelle | `sc-033/craft-kb` (session `storycraft-98`) | PR ouverte par cette session |

Fusionnées cette nuit : #56 (#53/#52), #59 (SC-013a bible + schéma v2), #60 (ADR-005 Proposé), #61 (correcteur FR), #62 (UI FR + marque). Issues ouvertes nées de la nuit : #63, #64 (bible).

## 5. Prochaines tâches

1. **SC-005b** : terminer #65. Règle : une ambiguïté portant un lien reste ouverte (table `ambiguities`) jusqu'à la réponse de l'auteur, même après sauvegarde.
2. **SC-010 — gate S0** : revue des critères `docs/spec/06-DELIVERY-QUALITY.md` S0 ; preuves CI ; la gate exige la validation manuelle Windows (checklist W1–W24, dialogues PR #24, 7 points PR #48) ; macOS reporté. Reste `REVIEW` jusqu'à la validation humaine.
3. **SC-011 suite** : palette Ctrl+K sur `engine.commands` ; mise en page direction A (trois colonnes, inspecteur à onglets où le panneau Liens viendra se loger) ; #15 police d'icônes/emoji ; #51 ; préférence de langue du correcteur (le script d'exemple anglais est souligné tant qu'elle n'existe pas).
4. **SC-013b — UI bible** : brancher `Bible::load`/`apply`, patches vers `pending` ADR-004, renommage avec cases à cocher pour les suspects, `HumanConfirmation` seulement dans le geste « confirmer au canon ».
5. **ADR-005** : décision humaine sur ★1–★16 (notamment ★1 conditions d'utilisation de `claude -p`, ★2 premier appel réel fait par l'humain).
6. Issues ouvertes : #15, #38, #41, #49, #51, #63, #64.

## 6. Comment reprendre

Lire ce fichier, `ROADMAP.md` §2 et §8, `gh pr list --json number,isDraft,body` (la ligne Fleet donne l'état de chaque PR), `git worktree list`. Ne jamais marquer `DONE` sans PR fusionnée + CI verte + validation humaine si exigée.
