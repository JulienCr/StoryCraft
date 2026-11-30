# Reprise de l'orchestration StoryCraft

> État au 2026-11-30 (session `main-orchestrator`). À lire avec [ROADMAP.md](../../ROADMAP.md), qui reste la source de vérité des statuts. Ce document décrit **comment** le travail est mené et **ce qui est en vol** au moment de la passation.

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

Q-001 option A avec réserves (D-014) ; macOS reporté, validation Windows d'abord ; sauts de ligne durs → SC-012 ; `/*`/`[[` non fermé : avertir + préserver ; captures WordCraft retirées ; correcteur FR avec SC-011. Décisions orchestrateur : repli lossy = avertir et confirmer ; écriture atomique `std::fs::rename` sans `unsafe` ; bible durable au checkpoint ; patch des groupes d'undo = 1re PR de SC-009. D-017 (notes : deux sortes, historique des notes, PNG/JPEG + liens, écrans hors maquettes fusionnés avec captures ; ★1 validé, ★2 reste à l'humain). D-018 (2026-11-29 : validations en attente tenues pour acceptées sans dérouler la recette ; ★1 cadré à l'usage personnel ; décisions SC-016 réversibles).

## 3b. Autorisations humaines pour l'exécution autonome (2026-11-27 au soir)

- **S1 autorisé** avant la validation manuelle de S0 : après SC-005b et la revue SC-010 (laissée `REVIEW` en attente de la validation Windows), enchaîner SC-013 (bible) et SC-011 (UI FR) — en parallèle seulement si les fichiers sont disjoints.
- **Rebranding SC-011** : nom affiché « StoryCraft » + exécutable `storycraft` ; crates `scriptcraft-*` inchangées (D-012) ; dossier de données migré par **copie**, jamais déplacement.
- **Dictionnaire FR** : Hunspell/Dicollecte sous MPL-2.0 autorisé, livré comme fichier séparé sous sa propre licence, provenance dans `ATTRIBUTION.md` ; le code reste MIT/Apache.
- **ADR-005 IA** : étude autorisée, sans appel payant. Priorité humaine : **`claude -p` par défaut et en premier**, puis compatibilité API OpenAI (compatible Ollama), puis API Claude. Statut « Proposé » ; la décision finale revient à l'humain.
- **Blocage** : passer la tâche en `BLOCKED` dans la roadmap avec la cause, préparer une feuille de décision, passer à la tâche suivante. Ne jamais improviser une décision structurante.
- Toujours interdit sans l'humain : dépense payante (fal, API), publication, changement de licence du code, migration destructive.

## 4. En vol (mise à jour 2026-11-29)

Fusionnées : [#102](https://github.com/JulienCr/StoryCraft/pull/102), [#107](https://github.com/JulienCr/StoryCraft/pull/107), [#110](https://github.com/JulienCr/StoryCraft/pull/110), [#114](https://github.com/JulienCr/StoryCraft/pull/114), [#117](https://github.com/JulienCr/StoryCraft/pull/117), [#120](https://github.com/JulienCr/StoryCraft/pull/120), [#127](https://github.com/JulienCr/StoryCraft/pull/127), [#129](https://github.com/JulienCr/StoryCraft/pull/129), [#135](https://github.com/JulienCr/StoryCraft/pull/135), [#140](https://github.com/JulienCr/StoryCraft/pull/140), [#123](https://github.com/JulienCr/StoryCraft/pull/123), [#134](https://github.com/JulienCr/StoryCraft/pull/134), [#146](https://github.com/JulienCr/StoryCraft/pull/146), [#147](https://github.com/JulienCr/StoryCraft/pull/147), [#151](https://github.com/JulienCr/StoryCraft/pull/151), [#156](https://github.com/JulienCr/StoryCraft/pull/156), [#159](https://github.com/JulienCr/StoryCraft/pull/159), [#161](https://github.com/JulienCr/StoryCraft/pull/161), [#164](https://github.com/JulienCr/StoryCraft/pull/164), [#165](https://github.com/JulienCr/StoryCraft/pull/165), [#171](https://github.com/JulienCr/StoryCraft/pull/171), [#172](https://github.com/JulienCr/StoryCraft/pull/172), [#173](https://github.com/JulienCr/StoryCraft/pull/173).

CI : GitHub Actions ne démarre plus (compte verrouillé pour facturation, à régler par l'humain). La CI locale (`ci.sh`, Linux Docker + Windows, statuts `local-ci/*`) sert de porte de fusion ; lancer les deux jambes l'une après l'autre, une seule exécution à la fois (mémoire). Un répertoire `target` cargo par worktree (un répertoire partagé a mélangé les crates entre worktrees). Lancer la jambe Windows avant la jambe Linux (WSL garde sa mémoire).

| Travail | PR | Prochaine étape |
| --- | --- | --- |
| SC-033 base de connaissance | `sc-033/craft-kb` (session `storycraft-98`) | PR par cette session |

## 5. Prochaines tâches

1. **Humain** : recette S1 ([`docs/qa/S1-GATE.md`](../qa/S1-GATE.md) §2, [`docs/qa/S1-INSTALL.md`](../qa/S1-INSTALL.md)) et validation de la gate (SC-018 en `REVIEW`).
2. Issues : #75, #76, #87, #90, #92, #96, #104, #108, #109, #111, #112, #113, #115, #116, #118, #119 (et celle du réimport PDF théâtre), [#148](https://github.com/JulienCr/StoryCraft/issues/148), [#149](https://github.com/JulienCr/StoryCraft/issues/149), [#150](https://github.com/JulienCr/StoryCraft/issues/150), [#152](https://github.com/JulienCr/StoryCraft/issues/152), [#153](https://github.com/JulienCr/StoryCraft/issues/153), [#155](https://github.com/JulienCr/StoryCraft/issues/155), [#157](https://github.com/JulienCr/StoryCraft/issues/157), [#160](https://github.com/JulienCr/StoryCraft/issues/160), [#162](https://github.com/JulienCr/StoryCraft/issues/162), [#167](https://github.com/JulienCr/StoryCraft/issues/167), [#174](https://github.com/JulienCr/StoryCraft/issues/174), [#175](https://github.com/JulienCr/StoryCraft/issues/175).
3. Humain : ★2 pour `claude -p` (premier appel réel ; compiler avec la feature `claude-cli` de `apps/scriptcraft`). Les validations de S0 et les validations visuelles sont accordées (D-018) ; la recette `docs/qa/S0-GATE.md` reste disponible.

## 6. Comment reprendre

Lire ce fichier, `ROADMAP.md` §2 et §8, `gh pr list --json number,isDraft,body` (la ligne Fleet donne l'état de chaque PR), `git worktree list`. Ne jamais marquer `DONE` sans PR fusionnée + CI verte + validation humaine si exigée.
