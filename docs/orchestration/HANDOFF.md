# Reprise de l'orchestration StoryCraft

> État au 2026-11-27 (fin de session `main-orchestrator`). À lire avec [ROADMAP.md](../../ROADMAP.md), qui reste la source de vérité des statuts. Ce document décrit **comment** le travail est mené et **ce qui est en vol** au moment de la passation.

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

## 4. En vol au moment de la passation

| Travail | Branche / PR | Prochaine étape |
| --- | --- | --- |
| SC-009a groupes d'undo (moteur) | PR #44, revue interne PASS @7d700b1 | intégrateur en cours ; à la fusion, `Closes #37` |
| SC-005a moteur de réconciliation (DATA-022) | `sc-005/reconcile` (crate `storycraft-identity`) | attendre le rapport, puis revue interne (vérifier : 0 réattribution silencieuse sur le test aléatoire, seuils conservateurs nommés, décision de normalisation) |
| SC-033 base de connaissance personnelle | `sc-033/craft-kb` (session `storycraft-98`) | PR ouverte par cette session après notation de l'auteur ; ne mettre à jour que sa ligne |

## 5. Prochaines tâches (contrats à écrire)

1. **SC-009c — projet `.storycraft` dans l'application** (après fusion de #44, propriétaire de `session.rs`). Adapter `storycraft_identity::Mapping` → `storycraft_project::IdentityRows` (fingerprints `v1:…`, ne passer que les tombstones déjà présents dans `block_map`, `Revived` seulement si le tombstone existe en base) ; `recover()` avant toute création de `Session` et signalement de `Diverged` / changement externe / `TargetBusy` ; autosave (`set_autosave_dir`, `write_autosave`, `read_autosave` avec drapeau `stale`) ; `keep_pristine` forcé sur un repli lossy, `discard_pristine` après confirmation, `close(&BackupPolicy, now)` à la fermeture propre ; commande « Créer un projet enrichi » qui **copie** le `.fountain` (DATA-010) ; ouverture/sauvegarde d'un dossier `.storycraft` dans l'UI, CLI et MCP ; side effects ADR-004 branchés sur `Session.side_effects`. Liste complète dans le rapport de la PR #39 et ADR-003 §16 / ADR-004 « exigences SC-009 ».
2. **SC-005b — panneau « Liens à vérifier »** (après SC-005a et SC-009c) : réconciliation à la réouverture après édition externe, ids orphelins/ambigus visibles et réparables (DATA-024), jamais réattribués automatiquement.
3. **SC-010 — gate S0** : revue des critères de `docs/spec/06-DELIVERY-QUALITY.md` S0, preuves CI, tests de panne, formats ; la gate exige la validation manuelle Windows (checklist `docs/qualification/manual-checklist.md` W1–W24 + dialogues de la PR #24) ; macOS reporté par décision humaine.
4. Issues ouvertes utiles : #15 (emoji `?` — police de repli), #16 (correcteur FR, avec SC-011), #38 (écriture directe de `Session::script` hors commande), #41 (normalisation NFC/NFD des chemins).

## 6. Comment reprendre

Lire ce fichier, `ROADMAP.md` §2 et §8, `gh pr list --json number,isDraft,body` (la ligne Fleet donne l'état de chaque PR), `git worktree list`. Ne jamais marquer `DONE` sans PR fusionnée + CI verte + validation humaine si exigée.
