# StoryCraft — ROADMAP de développement

> **Document opérationnel vivant — dernière mise à jour : 2026-11-30.**  
> **Statut global : S0 acceptée (D-018) ; S1 / implémentation en cours — SC-011 à SC-017 et SC-034 terminées.**  
> **Chemin critique : validation humaine de la gate S1 (SC-018 en `REVIEW`, recette manuelle). CI GitHub indisponible (compte verrouillé pour facturation) : fusions sur CI locale Linux + Windows.**  
> Cette page est destinée aux agents de développement et aux humains. **Mettez-la à jour dans la même PR que le travail effectué.**
>
> **Produit de référence :** [spécification v1.0](docs/spec/README.md) · [critères de qualité](docs/spec/06-DELIVERY-QUALITY.md) · [décisions](docs/spec/07-DECISIONS.md) · [guide upstream](docs/UPSTREAM.md).  
> **Roadmap historique ScriptCraft 0.5 :** [copie archivée](upstream/scriptcraft/ROADMAP.md), **à ne pas confondre** avec celle du produit StoryCraft.

## 1. Comment utiliser ce fichier (instructions pour les agents)

**Avant de coder :**

1. Lire ce `ROADMAP.md`, le [README](README.md), la [spec](docs/spec/README.md), le module de la spec correspondant, puis les [décisions ouvertes](docs/spec/07-DECISIONS.md).
2. Regarder les **tâches actives**, les dépendances et les PR/issues existantes. Prendre **une seule tâche SC-xxx** non terminée dont les prérequis sont satisfaits ; si le travail est trop large, créer une sous-tâche traçable avec le même identifiant parent.
3. Vérifier ce qui est **déjà implémenté** dans ScriptCraft : ne pas réécrire une fonctionnalité disponible simplement parce qu'elle figure dans la spec. Les fonctions importées restent **à qualifier** tant que les critères StoryCraft ne sont pas validés.
4. Si une décision de données/architecture reste ouverte (`Q-xxx`), documenter un **ADR** ou un spike probant avant d'implémenter un contrat irréversible.
5. Travailler sur une **branche dédiée**, ouvrir une PR avec les exigences de référence et des tests, mettre à jour **cette roadmap dans la même PR**.
6. **Ne pas fusionner automatiquement** des changements structurants, des changements de licences, des migrations destructrices ou des mises à jour upstream sans revue explicite.

**À la fin de chaque session de développement :** mettre à jour l'état de la tâche, la preuve réelle (PR, commit, run CI, captures, ADR), les blocages et le journal. Si le travail est partiel, laisser `IN_PROGRESS` ou `REVIEW` ; **ne jamais marquer `DONE` par anticipation**.

### Source de vérité et priorités

- **`docs/spec/`** = **ce que le produit doit faire** et les exigences normatives ; modifier la spec et écrire un ADR si le contrat change.
- **`ROADMAP.md` (ce fichier)** = **quoi faire ensuite, dans quel ordre, et quel est l'avancement démontré**.
- **GitHub Issues/PR** = exécution détaillée et discussions ; créer une issue quand elle apporte une granularité utile, sans inventer de numéros.
- **Tests/CI et preuves utilisateur** = réalité de l'implémentation. Un statut `DONE` ne peut jamais contredire une CI rouge ou des critères d'acceptation non réalisés.
- **`upstream/scriptcraft/ROADMAP.md`** = document **historique tiers**, ne doit **pas** piloter les agents StoryCraft.

Ne pas modifier l'ordre des epics ou élargir la portée sans expliciter le motif dans le journal et, si nécessaire, l'ADR/la spec.

### États autorisés

| État | Signification | Preuve minimale |
| --- | --- | --- |
| `TODO` | Non commencé et pas attribué | Aucun développement StoryCraft revendiqué |
| `IN_PROGRESS` | Une personne / un agent travaille réellement | Propriétaire + branche/issue/PR indiquée |
| `BLOCKED` | Bloqué par une dépendance, un accès ou une décision | Motif précis + action de déblocage |
| `REVIEW` | Implémentation proposée, en attente de tests/revue/validation manuelle | PR et tests automatisés ou preuve partielle |
| `DONE` | Critères d'acceptation **entièrement** satisfaits | PR fusionnée + CI + vérification métier/UX si requise |

Le champ `Owner` représente un responsable actuel, **pas** une promesse d'agent toujours disponible. Utiliser `—` si non attribué. Ne jamais écraser une ligne `IN_PROGRESS` d'un autre agent sans vérifier sa branche/PR ou coordonner avec lui.

## 2. Situation connue (faits vérifiés)

| Élément | État réel au 2026-11-27 | Référence |
| --- | --- | --- |
| **Base Rust/egui** | ScriptCraft importé dans `main`, avec historique Git et licences préservés | [PR #2 fusionnée](https://github.com/JulienCr/StoryCraft/pull/2) |
| **Tests de faisabilité** | 96 tests du cœur ScriptCraft + 5 tests d'intégration StoryCraft **réussis en CI Linux** | [Run CI](https://github.com/JulienCr/StoryCraft/actions/runs/45970184026) |
| **Spec produit/technique** | Sept modules de référence fusionnés | [PR #3](https://github.com/JulienCr/StoryCraft/pull/3) |
| **Application native macOS/Windows** | **Non qualifiée pour StoryCraft** ; build, IME, UX, PDF et réactivité à vérifier | SC-001 / SC-002 |
| **IDs persistants, Fountain non destructif, projet enrichi, bible, IA** | **Non implémentés en tant que capacités StoryCraft** | SC-003 à SC-024 |

**Ne pas confondre « code tiers importé » et « fonctionnalité StoryCraft livrée ».** Le baseline technique est acquis ; **les gates S0 à S4 sont toutes ouvertes**.

### En cours / à prendre immédiatement

| Slot | Tâche | Responsable | Branche / PR | Prochaine action |
| --- | --- | --- | --- | --- |
| **HUMAN** | SC-001 — Validation manuelle **Windows** (macOS plus tard) | **humain** | [checklist](docs/qualification/manual-checklist.md) | W1–W24 + dialogues de sauvegarde de la PR #24 ; macOS (M1–M20) reporté par décision du 2026-11-27 |
| **ACTIVE** | #53 + #52 — Récupération projet sans perte (données natives à l'autosave, « garder le fichier » pendant une sauvegarde divergente) | agent (orchestré) | `fix/project-recovery-53-52` | Bloquant pour la gate S0 |
| **THEN** | SC-005b — Panneau « Liens à vérifier » | — | — | Brancher `reconcile` à l'ouverture d'un projet modifié à l'extérieur ; persister la `Signature` par bloc |
| **HUMAN** | SC-007 — Validation manuelle des dialogues de sauvegarde | **humain** | [PR #24](https://github.com/JulienCr/StoryCraft/pull/24) (checklist en 10 points dans la PR) | Encodage, perte confirmée, changement externe, données natives, export ; Windows et macOS |
| **THEN** | SC-004 — Registry d'IDs stables | — | — | Démarre après acceptation d'ADR-001 |

**Reprise de l'orchestration :** protocole, travaux en vol, pièges appris et prochains contrats dans [docs/orchestration/HANDOFF.md](docs/orchestration/HANDOFF.md).

**Coordination de la vague 1 :** les agents ne modifient pas ce fichier ; l'orchestrateur le met à jour à chaque transition (ouverture de PR, fusion) pour éviter les conflits sur le journal.

**Règle de prise de tâche :** remplacer `NEXT` par `ACTIVE` lorsqu'un responsable et une branche sont renseignés ; conserver un historique dans le journal. Deux tâches peuvent avancer en parallèle si leurs fichiers/contrats ne se chevauchent pas.

## 3. Dépendances et chemin critique

`E01` à `E15` sont les **epics de la spec** (pas des numéros d'issues GitHub). `SC-001` à `SC-032` sont les **unités de suivi** de cette roadmap.

```mermaid
flowchart TD
  E01["E01 / SC-001–002\nQualification native"]
  E02["E02 / SC-003–005\nIdentités durables"]
  E03["E03 / SC-006–007\nFountain sans perte"]
  E04["E04 / SC-008–010\nProjet local & recovery"]
  E05["E05 / SC-011–012\nUI FR & théâtre"]
  E06["E06 / SC-013–014\nBible et fiches"]
  E07["E07 / SC-015\nNotes et médias"]
  E08["E08 / SC-016–018\nNavigation & gate S1"]
  E09["E09 / SC-019\nFournisseurs IA"]
  E10["E10 / SC-020\nPropositions & diff"]
  E11["E11 / SC-021–022\nCanon et dramaturgie"]
  E12["E12 / SC-023–024\nSéries & gate S2"]
  E13["E13 / SC-025\nRépétitions"]
  E14["E14 / SC-026–029\nMise en scène et dépouillement"]
  E15["E15 / SC-030–032\nCollaboration & planning"]
  E01 --> E02 --> E03 --> E04
  E04 --> E05
  E04 --> E06
  E04 --> E07
  E05 --> E08
  E06 --> E08
  E06 --> E09
  E09 --> E10
  E07 --> E10
  E06 --> E11
  E09 --> E11
  E11 --> E12
  E05 --> E13
  E06 --> E13
  E07 --> E14
  E04 --> E14
  E14 --> E15
```

**Chemin de démarrage conseillé : E01 → E02 → E03 → E04**, puis E05/E06/E07 en parallèle dans la mesure où leurs contrats sont stabilisés. Aucun chantier IA S2 ne doit provoquer des compromis sur l'intégrité du document S0.

## 4. Vue d'ensemble des jalons

| Gate | Objectif livrable | Epics | État | Sortie vérifiable |
| --- | --- | --- | --- | --- |
| **S0 — Fiabilité** | Moteur fiable, scène identifiée, Fountain protégé, projet récupérable | E01–E04 | `DONE` | Tests desktop, ancres, formats, crash/recovery ; SC-010 ; acceptée par l'humain le 2026-11-29 sans dérouler la recette [S0-GATE](docs/qa/S0-GATE.md) (D-018) |
| **S1 — Studio d'écriture** | Auteur autonome FR sur théâtre et cinéma, bible et notes locales | E05–E08 | `TODO` | Scénario/pièce complète et export ; SC-018 |
| **S2 — Dramaturgie IA** | Revue, diff accepté, canon et épisodes | E09–E12 | `TODO` | Parcours IA opt-in, tests sécurité/undo ; SC-024 |
| **S3 — Répétition / production** | Lecture, versions, annotations scène et dépouillement | E13–E14 | `TODO` | theatre-reader / cues / rapports / impacts ; SC-029 |
| **S4 — Travail en équipe** | Permissions, collaboration et planning avancé | E15 | `TODO` | Conflits et autorisations testés ; SC-032 |

Une gate ne passe `DONE` que lorsque **tous les critères du jalon dans [06 — Livraison & qualité](docs/spec/06-DELIVERY-QUALITY.md)** sont satisfaits. Les tests sur Linux uniquement ne valent **pas** validation Windows/macOS.

## 5. Backlog ordonné et actionnable

Colonnes : **Depends** = tâches/epics nécessaires pour démarrer sans créer de dette irréversible ; **Preuve** = PR, test, capture ou ADR à renseigner une fois obtenu. Les **références des epics** et critères complets restent dans [la spec delivery](docs/spec/06-DELIVERY-QUALITY.md).

### S0 — Socle & intégrité (priorité immédiate)

| Tâche | Epic | Livrable/critères de succès | Depends | État | Owner | Preuve |
| --- | --- | --- | --- | --- | --- | --- |
| **SC-001** | E01 | Lancer l'app importée sur macOS et Windows ; tester saisie FR, IME, copier-coller, undo, export ; journal des anomalies | Baseline importée | `REVIEW` | humain (validation manuelle) | [PR #5 fusionnée](https://github.com/JulienCr/StoryCraft/pull/5) ; [rapport Windows](docs/qualification/SC-001-windows.md) (30 contrôles, 0 échec) ; [CI 3 OS](https://github.com/JulienCr/StoryCraft/actions/runs/45986429764) ; `BLOCKED` partiel : validation macOS et saisie réelle à faire par un humain |
| **SC-002** | E01 | Corpus FR/en, théâtre/film, scènes similaires, accents, Boneyard, FDX, pages longues ; tests/snapshots et performances initiales | SC-001 *(peut commencer en parallèle)* | `DONE` | — | [PR #7](https://github.com/JulienCr/StoryCraft/pull/7) ; corpus exécuté en [CI Linux/Windows/macOS](https://github.com/JulienCr/StoryCraft/actions/runs/45986429764) |
| **SC-003** | E02 | ADR-001 : SceneId/BlockId, événements de commandes, règles split/move/merge/duplication et réconciliation | SC-001, SC-002 | `DONE` | — | [PR #6](https://github.com/JulienCr/StoryCraft/pull/6) ; [ADR-001 accepté](docs/adr/ADR-001-document-identity.md) (option A avec réserves) ; porte [PR #20](https://github.com/JulienCr/StoryCraft/pull/20) ; D-014 |
| **SC-004** | E02 | Registry d'IDs stables branché aux commandes d'édition ; undo/redo et déplacement n'échangent jamais les liens | SC-003 | `DONE` | — | [PR #34](https://github.com/JulienCr/StoryCraft/pull/34) ; 613 tests, [CI 3 OS](https://github.com/JulienCr/StoryCraft/actions/runs/46043458525), driver SC-001 30/0 ; test aléatoire 200×60 avec undo/redo |
| **SC-005** | E02 | Réconciliation après édition externe + panneau/état orphelin/ambigu ; aucune annotation réattribuée au mauvais passage | SC-004 | `DONE` | orchestrateur | a [PR #45](https://github.com/JulienCr/StoryCraft/pull/45) moteur de réconciliation ; b [PR #65](https://github.com/JulienCr/StoryCraft/pull/65) fusionnée (panneau « Liens à vérifier », ambiguïté ouverte jusqu'à la réponse de l'auteur) ; validation manuelle : [S0-GATE](docs/qa/S0-GATE.md) §E ; validation accordée par l'humain le 2026-11-29 sans dérouler la recette (D-018) |
| **SC-006** | E03 | ADR-002 + corpus de fidélité source/sémantique, investigation des pertes du parse/write Fountain | SC-003 *(analyse en parallèle possible)* | `DONE` | — | [PR #8](https://github.com/JulienCr/StoryCraft/pull/8) ; [ADR-002 accepté](docs/adr/ADR-002-lossless-fountain.md) ; 90 tests sonde ; [CI](https://github.com/JulienCr/StoryCraft/actions/runs/45983573451) |
| **SC-007** | E03 | Écriture non destructive ou alerte/recovery explicite ; Boneyard, commentaires et éléments inconnus non perdus silencieusement | SC-005, SC-006 | `REVIEW` | humain (validation UI) | [PR #17](https://github.com/JulienCr/StoryCraft/pull/17), [#24](https://github.com/JulienCr/StoryCraft/pull/24), [#43](https://github.com/JulienCr/StoryCraft/pull/43) (revérification avant renommage) ; #9 #10 #11 #22 #27 #40 fermées |
| **SC-008** | E04 | ADR-003/004 : dossier projet, manifest, schéma SQLite, stratégie multi-fichiers et undo transversal | SC-003, SC-006 | `DONE` | — | [ADR-003](docs/adr/ADR-003-project-package.md) ([PR #12](https://github.com/JulienCr/StoryCraft/pull/12)) + [ADR-004](docs/adr/ADR-004-command-undo.md) ([PR #36](https://github.com/JulienCr/StoryCraft/pull/36)) acceptés |
| **SC-009** | E04 | Persistance, migration, autosave/checkpoint, sauvegarde atomique, crash recovery et conflit d'édition externe testés | SC-004, SC-007, SC-008 | `DONE` | orchestrateur | a [PR #44](https://github.com/JulienCr/StoryCraft/pull/44) groupes d'undo ; b [PR #39](https://github.com/JulienCr/StoryCraft/pull/39) magasin ; c [PR #48](https://github.com/JulienCr/StoryCraft/pull/48) projet dans l'app ; 724 tests, CI 3 OS ; #53 et #52 corrigés ([PR #56](https://github.com/JulienCr/StoryCraft/pull/56)) ; validation manuelle (7 points, PR #48) : validation accordée par l'humain le 2026-11-29 sans dérouler la recette (D-018) |
| **SC-010** | E04 | **Gate S0** : revue des critères de la spec + tests CI, crash, formats, UX native ; blocages explicités | SC-001–009 | `DONE` | orchestrateur | [S0-GATE](docs/qa/S0-GATE.md) ([PR #67](https://github.com/JulienCr/StoryCraft/pull/67)) : 4 critères prouvés, 2 en attente de validation Windows (55 étapes), macOS reporté ; aucun critère sans preuve ; validation accordée par l'humain le 2026-11-29 sans dérouler la recette (D-018) |

### S1 — Un studio d'écriture autonome

| Tâche | Epic | Livrable/critères de succès | Depends | État | Owner | Preuve |
| --- | --- | --- | --- | --- | --- | --- |
| **SC-011** | E05 | UI française : navigation, vocabulaire théâtre, raccourcis, correcteur FR, notifications et préférences; palette Ctrl+K ; direction UI A ([UI-DIRECTION](docs/design/UI-DIRECTION.md)) | SC-001, SC-009 | `DONE` | orchestrateur | [#62](https://github.com/JulienCr/StoryCraft/pull/62) UI FR + marque ; [#61](https://github.com/JulienCr/StoryCraft/pull/61) correcteur FR ; [#69](https://github.com/JulienCr/StoryCraft/pull/69) palette Ctrl+K ; [#78](https://github.com/JulienCr/StoryCraft/pull/78) coquille direction A ; [#85](https://github.com/JulienCr/StoryCraft/pull/85) langue du correcteur par document, #51, police du logo ; validation visuelle accordée par l'humain le 2026-11-29 sans la revue visuelle (D-018) |
| **SC-012** | E05 | Profil Théâtre FR : actes/scènes, distribution, didascalies, pagination A4, texte comédien et PDF ; **inclut la décision sur les sauts de ligne durs dans `Para` (vers, ADR-002 Q2)**; vues théâtre (ruban, distribution, « qui est en scène ? »), masquables | SC-011, SC-009 | `DONE` | orchestrateur | a [#86](https://github.com/JulienCr/StoryCraft/pull/86) vers ; b [#94](https://github.com/JulienCr/StoryCraft/pull/94) profil Théâtre FR (3 styles par document, actes, distribution sur plusieurs pages, A4, texte comédien, didascalies en italique) ; #97 réimport PDF des styles inline/stacked ; c [#102](https://github.com/JulienCr/StoryCraft/pull/102) vues théâtre masquables (ruban, distribution, « qui est en scène ? ») ; validation visuelle accordée par l'humain le 2026-11-29 sans la revue visuelle (D-018) |
| **SC-013** | E06 | Bible locale : personnages, alias, lieux, relations, références et canon/hypothèses avec provenance | SC-004, SC-009 | `DONE` | orchestrateur | a [#59](https://github.com/JulienCr/StoryCraft/pull/59) domaine + schéma v2 ; [#71](https://github.com/JulienCr/StoryCraft/pull/71) [#81](https://github.com/JulienCr/StoryCraft/pull/81) renommage, marqueur d'héritage ; b [#84](https://github.com/JulienCr/StoryCraft/pull/84) écrans bible, canon par clic seulement (commandes `human_only` refusées à MCP et au canal de contrôle) ; validation visuelle accordée par l'humain le 2026-11-29 sans la revue visuelle (D-018) |
| **SC-014** | E06 | Fiche de scène : synopsis, objectif, conflit, enjeu, tournant, personnages, chronologie et liens à la bible | SC-013 | `DONE` | orchestrateur | [PR #89](https://github.com/JulienCr/StoryCraft/pull/89) fiche de scène (table `scene_sheet`, clé = id de scène, fiche orpheline signalée dans « Liens à vérifier ») ; validation visuelle accordée par l'humain le 2026-11-29 sans la revue visuelle (D-018) ; #90 cycle de vie (suppression, duplication) |
| **SC-015** | E07 | Notes sur scène/bloc/sélection, médias locaux, révisions et réparateur d'ancres; panneau « Liens à vérifier » limité aux ambiguïtés portant un lien | SC-005, SC-009 | `DONE` | orchestrateur | a [#107](https://github.com/JulienCr/StoryCraft/pull/107) domaine et commandes (`annotation.*` human_only) ; b [#110](https://github.com/JulienCr/StoryCraft/pull/110) écrans (onglet Notes, éditeur avec historique et brouillon protégé, pastilles, réparation) ; c [#120](https://github.com/JulienCr/StoryCraft/pull/120) médias PNG/JPEG (type par les octets, limites d'en-tête : 20 Mio, 16 384 px, 64 MP, 8 par note), liens http(s) mémorisés et ouverts seulement après confirmation de l'adresse complète (caractères invisibles refusés), suggestions d'ancrage non présélectionnées, `annotation.attachMedia`/`detachMedia`/`suggestAnchors` `human_only`, médias jamais envoyés à l'IA ; issues #118, #119 ; validation visuelle accordée par l'humain le 2026-11-29 sans la revue visuelle (D-018) |
| **SC-016** | E08 | Navigator/cartes/inspecteur synchronisés avec identité et bible, drag-and-drop sans perte | SC-012, SC-014, SC-015 | `DONE` | orchestrateur | a [#127](https://github.com/JulienCr/StoryCraft/pull/127), b [#129](https://github.com/JulienCr/StoryCraft/pull/129), c [#134](https://github.com/JulienCr/StoryCraft/pull/134) tableau du plan par acte et statut de scène (#104 fermée) |
| **SC-017** | E08 | Formats/imports/exports : scénario film/TV, théâtre et PDF/FDX/Fountain, avertissements de conversion | SC-012, SC-016 | `DONE` | orchestrateur | a [#135](https://github.com/JulienCr/StoryCraft/pull/135), b [#140](https://github.com/JulienCr/StoryCraft/pull/140), c [#147](https://github.com/JulienCr/StoryCraft/pull/147) fenêtres d'export et d'import, i18n, recette `docs/qa/S1-FORMATS.md`, D-019 (d–f) |
| **SC-018** | E08 | **Gate S1** : pièce complète hors ligne avec bible/notes, PDF et restauration d'un projet | SC-011–017 | `REVIEW` | humain (recette manuelle) | [S1-GATE](docs/qa/S1-GATE.md) ([#171](https://github.com/JulienCr/StoryCraft/pull/171)) ; [#172](https://github.com/JulienCr/StoryCraft/pull/172) zip portable (D-021), [#173](https://github.com/JulienCr/StoryCraft/pull/173) restauration de la base ; reste la recette manuelle et le 🟡 clavier français |

### S2 — Écriture augmentée (IA sous contrôle)

| Tâche | Epic | Livrable/critères de succès | Depends | État | Owner | Preuve |
| --- | --- | --- | --- | --- | --- | --- |
| **SC-019** | E09 | Providers LLM local/distant, consentement, contexte borné, trousseau OS, budget et permissions | SC-009, SC-013 | `REVIEW` | orchestrateur | ADR-005 Accepté ([#80](https://github.com/JulienCr/StoryCraft/pull/80)) ; [#83](https://github.com/JulienCr/StoryCraft/pull/83) crate `storycraft-ai` ; [#91](https://github.com/JulienCr/StoryCraft/pull/91) IA dans l'app (réglages d'application, plafond par projet, consentement, diff dans la page, une étape d'annulation, provenance, audit immédiat, purge confirmée) ; restent ★1 et ★2 (humain), adaptateurs HTTP après ★15, #92 #96 |
| **SC-020** | E10 | Proposition IA ancrée sur base revision, aperçu diff, acceptation/refus et undo ; tests anti-prompt-injection; diff dans la page (sous la réplique) | SC-015, SC-019 | `TODO` | — | — |
| **SC-021** | E11 | Vérification de cohérence canon/chronologie avec citations et validation humaine | SC-013, SC-014, SC-019 | `TODO` | — | — |
| **SC-022** | E11 | Dramaturge : brainstorming, critique de scène, Dialogue Tuner IA, cartes de méthodes originales | SC-020, SC-021 | `TODO` | — | — |
| **SC-023** | E12 | Série → saisons/épisodes, bible partagée, arcs temporels et storylines | SC-013, SC-021 | `TODO` | — | — |
| **SC-024** | E12 | **Gate S2** : scénario IA opt-in, diff sur un vrai document, source/canon, permissions et secrets testés | SC-019–023 | `TODO` | — | — |

### S3 — Lecture, mise en scène et production

| Tâche | Epic | Livrable/critères de succès | Depends | État | Owner | Preuve |
| --- | --- | --- | --- | --- | --- | --- |
| **SC-025** | E13 | Contrat versionné avec theatre-reader : textes/rôles/voix/notes, répétition et export comédien | SC-012, SC-013 | `TODO` | — | — |
| **SC-026** | E14 | Mise en scène par version : blocking, zones de plateau, photos, cues lumière/son/vidéo | SC-015, SC-014 | `TODO` | — | — |
| **SC-027** | E14 | Dépouillement et tags confirmés, fiches de ressources, storyboard/découpage, rapports CSV/PDF | SC-014, SC-015 | `TODO` | — | — |
| **SC-028** | E14 | Comparaison de versions et analyse d'impact sur cues, rôles, décors, accessoires/planning | SC-026, SC-027 | `TODO` | — | — |
| **SC-029** | E14 | **Gate S3** : répétition bout-en-bout, notes liées à une version et impacts vérifiables | SC-025–028 | `TODO` | — | — |

### S4 — Collaboration et production avancée

| Tâche | Epic | Livrable/critères de succès | Depends | État | Owner | Preuve |
| --- | --- | --- | --- | --- | --- | --- |
| **SC-030** | E15 | Accès par rôle, collaboration et réconciliation sur texte **et** sidecars ; audit CLI/MCP | SC-009, SC-028 | `TODO` | — | — |
| **SC-031** | E15 | Planning/stripboard, disponibilités, conflits de ressources, call sheets et exports | SC-027, SC-030 | `TODO` | — | — |
| **SC-032** | E15 | **Gate S4** : scénario de travail d'équipe, permissions/conflits testés, mode offline maintenu | SC-030, SC-031 | `TODO` | — | — |

### Outillage personnel d'écriture (hors chemin critique)

| Tâche | Epic | Livrable/critères de succès | Depends | État | Owner | Preuve |
| --- | --- | --- | --- | --- | --- | --- |
| **SC-033** | E11 (prépa AI-050..054) | Base de connaissance d'écriture **personnelle** (McKee / Snyder) : crate `storycraft-craft-kb` (schéma de fiches + features `corpus`/`ollama`), `cargo xtask craft-kb`, skill `story-audit`, procédure de reconstruction dans `docs/craft-kb/`. **Les livres et la base restent hors dépôt** (`/docs/books/`, `/craft-kb/` ignorés) ; les fiches livrées dans le produit restent des formulations originales (D-007). Done = audit de 3 scènes d'une pièce test, noté par l'auteur | — (indépendant de S0) | `IN_PROGRESS` | session `storycraft-98` | design : `docs/superpowers/specs/2026-11-27-craft-kb-design.md` (branche à venir) |
| **SC-034** | E07 | Versions du script : comparer et restaurer des versions, trace d'origine IA (UX-032) ; amendement ADR-003 sur la conservation des anciens textes | SC-015, SC-009 | `DONE` | orchestrateur | D-017, D-019 ; a [#123](https://github.com/JulienCr/StoryCraft/pull/123) stockage (schéma v3, `versions/`), amendement 1 de l'ADR-003 accepté ; b [#151](https://github.com/JulienCr/StoryCraft/pull/151) liste et comparaison (diff de Myers borné), fusionnées ; c1 [#159](https://github.com/JulienCr/StoryCraft/pull/159) restauration d'une version (un seul pas d'annulation, version `before_restore`) ; c2 [#164](https://github.com/JulienCr/StoryCraft/pull/164) trace d'origine IA ancrée sur le texte exact du paragraphe accepté, élagage manuel avec plan et confirmation, alerte à 200 Mo |

### Maintenance continue (non bloquante pour les epics)

| ID | Sujet | Règle | État |
| --- | --- | --- | --- |
| **M-01** | Sync ScriptCraft | Compare, merge **sur branche dédiée**, tests et revue des workflows tiers ; [procédure](docs/UPSTREAM.md) | `TODO` / à déclencher selon besoin |
| **M-02** | Dépendances et licences | Revue des vulnérabilités, licences, poids binaire, fichiers NOTICE et tests multiplateformes à chaque changement significatif | `TODO` / continu |
| **M-03** | Documentation / ADR | Spec, ADR, commandes et ROADMAP cohérents dans la même PR | `TODO` / continu |
| **M-04** | Release & qualité | Refaire les gates après changement de format, moteur d'édition ou import upstream significatif | `TODO` / continu |

`TODO / continu` signifie qu'aucune exécution de maintenance n'est revendiquée, pas que le sujet est terminé ou inutile.

## 6. Definition of Done — checklist obligatoire pour passer à DONE

Une tâche `SC-xxx` n'est `DONE` que lorsque toutes les cases applicables sont réellement vérifiées :

- [ ] Les exigences `UX/DATA/AI/WF/ARCH/QA` concernées ont un lien dans l'issue/PR ; aucune contradiction non documentée avec la [spec](docs/spec/README.md).
- [ ] Les changements sont **implémentés** et testables (pas uniquement un plan, une maquette ou un POC non intégré), sauf tâche explicitement de type ADR/audit.
- [ ] Les tests couvrent le comportement normal, les erreurs, les scénarios limites et l'undo/crash/migration **lorsque pertinents**.
- [ ] Les tests du moteur ScriptCraft importé restent verts, avec preuves (run CI/commande reproductible).
- [ ] Pour l'UI/rendu natif : preuve manuelle ou visuelle sur les plateformes requises ; une CI Linux seule ne suffit pas.
- [ ] Pour les fichiers/projets : aucun écrasement silencieux, référentiels et identités conservés, sauvegarde récupérable.
- [ ] Pour l'IA/MCP : autorisations et consentement explicites, sorties non fiables, pas de changement de texte sans validation humaine.
- [ ] La PR est **fusionnée**, les tests de la version fusionnée ne révèlent pas de régression, la documentation est à jour.
- [ ] La ligne de la roadmap porte `DONE` et une **preuve cliquable**, et le [journal](#8-journal-davancement-append-only) note la modification.

Une tâche attendant un contrôle humain est `REVIEW`, **pas `DONE`**. Une tâche partiellement implémentée reste `IN_PROGRESS`. Ne pas cocher ces cases globalement : la checklist est un **modèle à appliquer à chaque tâche**.

### Commandes de vérification initiales

```bash
# Baseline du moteur importé
cargo test --locked -p scriptcraft-doc -p scriptcraft-fountain -p scriptcraft-layout

# Probes StoryCraft (Fountain, identités expérimentales)
cargo test --locked --manifest-path poc/scriptcraft-probe/Cargo.toml

# Suite large upstream lorsque les dépendances/plateformes le permettent
cargo xtask ci
```

La liste des tests doit s'enrichir avec les nouvelles crates StoryCraft. Expliquer clairement les tests non exécutés et ceux qui exigent une machine desktop, sans annoncer une validation inexistante.

## 7. Protocole de mise à jour et coordination entre agents

**Ce fichier est volontairement éditable.** Une mise à jour doit rester **petite, factuelle et atomique** avec le travail qu'elle reflète.

**Au démarrage de la tâche :**
- Inscrire `IN_PROGRESS`, un owner explicite, une branche ou issue et la date (dans le journal) **uniquement lorsque la branche/le travail existe réellement**.
- Si un autre agent intervient, ne pas réutiliser son slot ; coordonner ou prendre une tâche indépendante avec dépendances satisfaites.
- Garder les identifiants `SC-xxx` stables ; pour découper, créer `SC-004a`, `SC-004b` ou une issue liée, sans réattribuer un ID existant.

**Pendant :**
- En cas de blocage : passer `BLOCKED` avec cause précise et **action de déblocage**. Exemple : « test macOS indisponible ; requiert runner / poste macOS », et non « en attente ».
- Si une tâche change de périmètre, documenter un choix et son impact. Modifier la spec pour les changements normatifs, pas seulement la roadmap.
- Conserver les liens et résultats des autres agents ; ne pas « nettoyer » un état qu'on ne comprend pas.

**À l'ouverture de PR :**
- Lier `SC-xxx`, l'epic `E##` et les exigences précises.
- Mettre la tâche `REVIEW`, préciser ce qui a été testé, ce qui reste manuel et le lien de PR.
- Mettre à jour le **journal append-only** ci-dessous.

**Après fusion et validation :**
- Passer `DONE` avec PR + run CI + preuve UX si exigée.
- Recalculer les tâches débloquées et mettre à jour **NEXT/ACTIVE** et la gate si **tous** ses critères sont satisfaits.
- Une PR fusionnée sans validation requise n'est pas suffisante pour `DONE` : rester `REVIEW` et ouvrir le travail de qualification.

**Quand l'agent n'a pas la permission de fusionner :** il ouvre une PR, la laisse en `REVIEW` et rapporte ce qui manque. **Jamais de fausse preuve, jamais de merge spéculatif, jamais de promesse de travail en arrière-plan.**

### Modèle de compte rendu pour une PR

```markdown
Roadmap: SC-xxx / E0x / Sx
Requirements: DATA-020, ARCH-011, QA-020
Status: REVIEW
What changed: ...
Tests: commands + result / CI URL
Manual validation: done / required + platform
Data migrations: none / documented + recovery
Upstream modifications: none / files + justification
Blockers or known limitations: ...
Next: ...
```

## 8. Journal d'avancement (append-only)

Ajouter **une ligne par changement significatif de statut**, sans réécrire les entrées précédentes. Les détails techniques appartiennent aux PR/issues/ADR ; conserver ici **date, ID, transition, preuve**.

| Date (UTC ou ISO 8601) | Tâche | Transition | Résultat factuel / preuve |
| --- | --- | --- | --- |
| **2026-11-27** | BASELINE | Import ScriptCraft → intégré | [PR #2 fusionnée](https://github.com/JulienCr/StoryCraft/pull/2) ; [CI 96 + 5 tests](https://github.com/JulienCr/StoryCraft/actions/runs/45970184026). **Ne valide aucune gate S0.** |
| **2026-11-27** | SPEC | Spécification → intégrée | [PR #3 fusionnée](https://github.com/JulienCr/StoryCraft/pull/3) ; [docs/spec](docs/spec/README.md). |
| **2026-11-27** | ROADMAP | Nouvelle roadmap créée | Remplace l'ancienne roadmap amont ; copie dans [upstream/scriptcraft/ROADMAP.md](upstream/scriptcraft/ROADMAP.md). Aucune tâche `SC-xxx` annoncée comme commencée. |
| **2026-11-27** | BASELINE | Vérification locale Windows | Windows 11, Rust 1.100 : `cargo build --locked --workspace --all-targets` OK (1 min 22), `cargo test --locked --workspace` **293 tests OK**. Ne vaut pas qualification UX (SC-001). |
| **2026-11-27** | SC-001, SC-002, SC-003, SC-006 | `TODO` → `IN_PROGRESS` | Vague 1 lancée par l'orchestrateur, branches dédiées ci-dessus ; fichiers disjoints par agent. |
| **2026-11-27** | SC-008 | `TODO` → `IN_PROGRESS` | Étude ADR-003 (format de projet) lancée en parallèle sur hypothèses explicites d'ADR-001/002. |
| **2026-11-27** | SC-002 | `IN_PROGRESS` → `REVIEW` | [PR #7](https://github.com/JulienCr/StoryCraft/pull/7) fusionnée (revue interne PASS + Codex, 1 correction). Corpus : 10 fixtures + FDX + document long généré (131 p.), golden sémantiques/fidélité/layout/FDX, édition Unicode avec undo/redo exacts. Pertes découvertes → issues [#9](https://github.com/JulienCr/StoryCraft/issues/9), [#10](https://github.com/JulienCr/StoryCraft/issues/10), [#11](https://github.com/JulienCr/StoryCraft/issues/11). Reste `REVIEW` tant que la CI n'exécute pas la crate (PR #5). |
| **2026-11-27** | SC-006 | `IN_PROGRESS` → `DONE` | [PR #8](https://github.com/JulienCr/StoryCraft/pull/8) fusionnée ; ADR-002 accepté (patch minimal vérifié par relecture + repli avec copie pristine) ; alignement mesuré 40/40 sur le corpus SC-002 × 4 variantes. Conforme à la décision provisoire Q-002, donc sans arbitrage humain. |
| **2026-11-27** | SC-003 | `IN_PROGRESS` → `REVIEW` | [PR #6](https://github.com/JulienCr/StoryCraft/pull/6) : ADR-001 propose `id: Option<BlockId>` sur `Para` amont + registre StoryCraft pour tombstones/ambiguïtés. **Écart à Q-001 → arbitrage humain.** |
| **2026-11-27** | SC-007 | `TODO` → `IN_PROGRESS` | SC-007a (crate hors moteur) démarré : ne dépend pas des identités (ADR-002 §9 A1–A3). |
| **2026-11-27** | SC-008 | ADR-003 accepté | [PR #12](https://github.com/JulienCr/StoryCraft/pull/12) fusionnée : dossier `.storycraft`, SQLite mode DELETE, journal redo, 10 points de crash + X1–X9 testés (spike, Windows). Conforme à D-004/Q-003. ADR-004 reste à écrire. |
| **2026-11-27** | SC-001 | `IN_PROGRESS` → `REVIEW` | [PR #5](https://github.com/JulienCr/StoryCraft/pull/5) fusionnée : CI multi-OS (workspace, corpus, sonde, spike projet) verte sur 3 OS ; driver Windows 30/30 ; anomalies → #14 (graphèmes, PR #18), #15 (emoji), #16 (correcteur FR). Validation manuelle humaine restante. |
| **2026-11-27** | SC-007a | crate fusionnée | [PR #17](https://github.com/JulienCr/StoryCraft/pull/17) : patch minimal vérifié par relecture + garde boneyards indépendante, diff en plages disjointes, repli avec rapport de pertes, choix d'encodage explicite ; 2 défauts P1 trouvés par Codex (boneyard imbriqué, éditions distantes) corrigés avant fusion. Pas encore branché dans l'application (SC-007b). |
| **2026-11-27** | #14 | corrigé | [PR #18](https://github.com/JulienCr/StoryCraft/pull/18) : déplacement et suppression par graphème (emoji ZWJ, drapeaux, diacritiques combinants). |
| **2026-11-27** | SC-004a | preuve produite | [PR #20](https://github.com/JulienCr/StoryCraft/pull/20) (non fusionnable) : champ `id` sur `Para` compatible sur les 6 conditions d'ADR-001, avec réserves. Arbitrage humain Q-001 en attente. |
| **2026-11-27** | SC-033 | créée → `IN_PROGRESS` | Demandée par la session `storycraft-98` (approbation utilisateur déclarée par elle) ; hors chemin critique S0, ne touche ni `crates/doc`, ni `crates/engine`, ni `storycraft-fountain-src`. |
| **2026-11-27** | SC-007 | `IN_PROGRESS` → `REVIEW` | [PR #24](https://github.com/JulienCr/StoryCraft/pull/24) fusionnée : l'application ouvre/enregistre les `.fountain` par patch minimal vérifié (fichier non touché si rien ne change), écriture atomique (`storycraft-fs`), copie pristine hors rotation avant tout repli confirmé, garde « modifié sur disque » sur chaque écriture du fichier ouvert, encodage jamais réinterprété, CLI/MCP jamais destructifs sans paramètre explicite. Revue interne (2 tours) + Codex (2 passes, 4 défauts corrigés). Validation manuelle des dialogues requise. |
| **2026-11-27** | M-02 | assets | [PR #26](https://github.com/JulienCr/StoryCraft/pull/26) : `ATTRIBUTION.md` complété (24 fichiers), contrôle d'attribution sur toutes les PR + contrôle des couches en CI. 2 captures WordCraft à licence non établie (documentation seulement). |
| **2026-11-27** | #19, #27, #10 | corrigés | [PR #29](https://github.com/JulienCr/StoryCraft/pull/29) clic aligné sur les graphèmes ; [PR #30](https://github.com/JulienCr/StoryCraft/pull/30) toutes les copies conservées sont signalées (`kept`), export sur un autre fichier existant le conserve d'abord ; [PR #31](https://github.com/JulienCr/StoryCraft/pull/31) `parse` ignore un BOM initial (presse-papiers, import docx). CI 3 OS verte. |
| **2026-11-27** | DÉCISIONS | arbitrage humain | **Q-001 : option A avec réserves** (champ `id` sur `Para` + registre StoryCraft obligatoire, D-014). macOS : validation reportée, Windows d'abord. Sauts de ligne durs : reportés à SC-012. `/*`/`[[` non fermé : avertir + préserver (#9 fermée). Captures WordCraft : retirées ([PR #33](https://github.com/JulienCr/StoryCraft/pull/33)). Correcteur FR : avec SC-011 (#16). |
| **2026-11-27** | SC-003 | `REVIEW` → `DONE` | [PR #6](https://github.com/JulienCr/StoryCraft/pull/6) fusionnée : ADR-001 accepté, spec mise à jour (Q-001 tranchée, D-014, contrainte `ScriptBlock`). |
| **2026-11-27** | SC-004 | `TODO` → `IN_PROGRESS` | [PR #34](https://github.com/JulienCr/StoryCraft/pull/34), plan validé par l'orchestrateur ; [PR #20](https://github.com/JulienCr/StoryCraft/pull/20) fermée (remplacée). |
| **2026-11-27** | SC-008 | `IN_PROGRESS` → `DONE` | ADR-004 accepté ([PR #36](https://github.com/JulienCr/StoryCraft/pull/36)) : undo hybride (snapshots amont + patchs compensatoires CAS), groupes d'undo ; décisions orchestrateur : bible durable au checkpoint, patch des groupes = 1re PR de SC-009. |
| **2026-11-27** | SC-009b | fusionnée | [PR #39](https://github.com/JulienCr/StoryCraft/pull/39) : crate `storycraft-project` (paquet, SQLite v1, migrations, journal de sauvegarde, recover, patchs annexes, revive) ; revue interne : perte silencieuse entre fsync et rename démontrée puis corrigée (`atomic_write_with`) ; 8 défauts Codex corrigés. Pas encore branché dans l'app. |
| **2026-11-27** | SC-004 | `IN_PROGRESS` → `DONE` | [PR #34](https://github.com/JulienCr/StoryCraft/pull/34) fusionnée : `id` sur `Para`, crate `storycraft-identity` (tombstones, résurrection, ambiguïtés, audit), restauration d'historique de confiance, couper-coller = déplacement ; revue interne (2 tours, 3 tests discriminants ajoutés) + Codex (4 passes, 5 défauts corrigés, #38 hors périmètre). |
| **2026-11-27** | SC-009 | `IN_PROGRESS` → `REVIEW` | [PR #44](https://github.com/JulienCr/StoryCraft/pull/44) groupes d'undo (#37 corrigé), [PR #48](https://github.com/JulienCr/StoryCraft/pull/48) projets `.storycraft` dans l'app (création par copie, récupération d'abord, identités relues depuis les octets écrits, autosave, collab refusée #47). Restent #53 (perte des données natives après crash, bloquant S0) et #52. |
| **2026-11-27** | SC-005a | fusionnée | [PR #45](https://github.com/JulienCr/StoryCraft/pull/45) : réconciliation DATA-022 ; règle orchestrateur « jamais de réattribution silencieuse si l'original est présent » ; 3 tours de revue interne + 4 passes Codex (5 défauts corrigés) ; #50 fermée. |
| **2026-11-27** | DESIGN | arbitrage humain | Direction UI **A « Atelier trois colonnes »** retenue ([PR #54](https://github.com/JulienCr/StoryCraft/pull/54), [UI-DIRECTION](docs/design/UI-DIRECTION.md)) ; référence pour SC-011/SC-016. |
| **2026-11-27** | DESIGN | arbitrage humain | Greffes sur la direction A : diff IA dans la page (SC-020), palette Ctrl+K (SC-011), vues théâtre masquables dans le profil Théâtre (SC-012), « Liens à vérifier » limité aux ambiguïtés portant un lien (SC-005b/SC-015). |
| **2026-11-27** | SC-002 | `REVIEW` → `DONE` | Corpus exécuté par la CI sur Linux, Windows et macOS ([run](https://github.com/JulienCr/StoryCraft/actions/runs/45986429764)). |
| **2026-11-28** | #53, #52 | corrigés | [PR #56](https://github.com/JulienCr/StoryCraft/pull/56) : l'autosave d'un projet sérialise le script complet (données natives) ; « garder le fichier disque » conserve d'abord une copie JSON complète de la session ; replis (charge illisible, trop gros) testés. |
| **2026-11-28** | SC-013a | fusionnée | [PR #59](https://github.com/JulienCr/StoryCraft/pull/59) : crate `storycraft-bible` (personnages, alias, lieux, relations, faits ; canon seulement par confirmation humaine ; renommage avec suspects ; fusion/défusion durable), schéma projet v2 (sauvegarde `VACUUM INTO` avant migration, `block_map.signature`) ; revue interne 2 tours + 5 passes Codex (8 défauts corrigés, #63 #64 reportées). |
| **2026-11-28** | SC-019a | fusionnée | [PR #60](https://github.com/JulienCr/StoryCraft/pull/60) : ADR-005 **Proposé** (`claude -p` d'abord, puis OpenAI-compatible/Ollama, puis API Claude ; consentement, contexte borné, audit, défenses d'injection, diff dans la page) + spike sans réseau (49 tests, 36 mutations). Aucun appel réel. |
| **2026-11-28** | SC-011b | fusionnée | [PR #61](https://github.com/JulienCr/StoryCraft/pull/61) : correcteur français (lexique Grammalecte v7.7, MPL-2.0, fichier séparé, provenance vérifiée et reproductible), élisions, composés, ligatures, NFC ; #16 fermée. |
| **2026-11-28** | SC-011a | fusionnée | [PR #62](https://github.com/JulienCr/StoryCraft/pull/62) : interface française par défaut (361 libellés), nom affiché StoryCraft, exécutable `storycraft`, dossier de données copié (jamais déplacé) avec repli sûr ; crates `scriptcraft-*` inchangées. |
| **2026-11-28** | SC-005b | décision orchestrateur | Une ambiguïté portant un lien reste ouverte (table `ambiguities`) à travers les sauvegardes jusqu'à la réponse de l'auteur : application d'ADR-001 tel qu'écrit, après démonstration en revue d'une perte irréversible au Ctrl+S. |
| **2026-11-28** | CI | gates | [PR #68](https://github.com/JulienCr/StoryCraft/pull/68) : `cargo fmt --check` et `clippy -D warnings` sur Linux en CI ; lint `title.rs:220` corrigé. |
| **2026-11-28** | SC-005 | `IN_PROGRESS` → `REVIEW` | [PR #65](https://github.com/JulienCr/StoryCraft/pull/65) fusionnée après 4 retours : réconciliation `reconcile`+`stamp` à l'ouverture, signatures persistées, panneau « Liens à vérifier » (seules les ambiguïtés portant un lien), liens sans bloc listés à chaque ouverture. Règle orchestrateur : une réponse vit exactement aussi longtemps que l'ambiguïté qu'elle tranche (table `ambiguities`). 9 défauts Codex corrigés. |
| **2026-11-28** | SC-010 | `TODO` → `REVIEW` | [PR #67](https://github.com/JulienCr/StoryCraft/pull/67) : revue de gate S0 ; reste la validation manuelle Windows (55 étapes) et la confirmation que macOS sort de cette gate. |
| **2026-11-28** | SC-011c | fusionnée | [PR #69](https://github.com/JulienCr/StoryCraft/pull/69) : palette Ctrl+K (100 commandes, recherche insensible aux accents) ; un test clique chaque menu et compare la commande dispatchée ; 3 défauts Codex corrigés (focus, panneau partagé). |
| **2026-11-28** | #15, #38, #41, #49, #63, #64 | corrigés | [PR #73](https://github.com/JulienCr/StoryCraft/pull/73) émojis monochromes (Noto Emoji OFL, une case de grille) ; [PR #72](https://github.com/JulienCr/StoryCraft/pull/72) éditions hors session détectées par condensé, collisions de chemins NFC/NFD ; [PR #74](https://github.com/JulienCr/StoryCraft/pull/74) restauration du texte journalisé avec ses identifiants ; [PR #71](https://github.com/JulienCr/StoryCraft/pull/71) renommage bible multi-formes Unicode et fiches d'épisode héritées. Suivis : #75, #76. |
| **2026-11-28** | DÉCISIONS | arbitrage humain | ADR-005 **Accepté** avec les réponses ★1–★16 ([#80](https://github.com/JulienCr/StoryCraft/pull/80), D-015) ; macOS sort de la gate S0 ; D-016 ([#82](https://github.com/JulienCr/StoryCraft/pull/82)) : vers en sauts de ligne durs, 3 mises en page théâtre par document, langue du correcteur par document, fusion autonome des écrans conformes aux maquettes A, purge IA « plus de N jours ». |
| **2026-11-28** | SC-011, SC-013 | → `REVIEW` | [#78](https://github.com/JulienCr/StoryCraft/pull/78) coquille direction A ; [#85](https://github.com/JulienCr/StoryCraft/pull/85) finitions SC-011 (#51 fermée) ; [#81](https://github.com/JulienCr/StoryCraft/pull/81) marqueur « hérite du nom » ; [#84](https://github.com/JulienCr/StoryCraft/pull/84) écrans bible ; deux contournements du canon trouvés en revue (MCP, canal de contrôle) et fermés. |
| **2026-11-28** | SC-012a, SC-019b | fusionnées | [#86](https://github.com/JulienCr/StoryCraft/pull/86) vers (Maj+Entrée, Fountain sans perte, empreintes compatibles, lignes vides signalées) ; [#83](https://github.com/JulienCr/StoryCraft/pull/83) crate `storycraft-ai` (94 tests, 93 mutations tuées, 4 défauts Codex corrigés). |
| **2026-11-28** | SC-014, SC-019c | → `REVIEW` | [#89](https://github.com/JulienCr/StoryCraft/pull/89) fiche de scène ; [#91](https://github.com/JulienCr/StoryCraft/pull/91) IA dans l'app : D-006 vérifiée par mutation, classe de tables « journal » (`ai_audit`, `ai_policy`) inscrite dans ADR-004, 9 défauts Codex corrigés. |
| **2026-11-28** | SC-012b, #95 | fusionnées | [#94](https://github.com/JulienCr/StoryCraft/pull/94) profil Théâtre FR ; [#100](https://github.com/JulienCr/StoryCraft/pull/100) tous les réglages d'un document de projet persistés (`doc_settings` v1, seulement l'écart au gabarit) ; revue interne de #100 faite par l'intégrateur (écart de protocole, contexte de l'orchestrateur). |
| **2026-11-28** | SC-012c | fusionnée | [#102](https://github.com/JulienCr/StoryCraft/pull/102) vues théâtre masquables, profil Théâtre seulement : dérivation en lecture seule, préférences d'application, 16 tests, 5 mutations tuées, Codex sans remarque ; issues #103 (wasm) et #104 (puces de l'inspecteur). |
| **2026-11-28** | DÉCISIONS | arbitrage humain | **D-017** : deux sortes de notes (texte / projet), historique des notes dans SC-015 et versions du script en SC-034, médias PNG/JPEG + liens, écrans de notes hors maquettes fusionnés avec captures puis validés ; ★1 `claude -p` validé. |
| **2026-11-28** | SC-015a | fusionnée | [#107](https://github.com/JulienCr/StoryCraft/pull/107) notes du projet sans écran : table auteur `annotation`, ancres stables, états calculés, `project.confirmBlock` réservé à l'humain ; Codex : fuite du texte des notes privées par `project.identityReview` corrigée ; issues #108, #109. |
| **2026-11-28** | SC-015b | fusionnée | [#110](https://github.com/JulienCr/StoryCraft/pull/110) écrans des notes (D-017 : fusion avec captures, validation visuelle humaine après coup) ; notes privées du projet envoyées à l'IA dans la section notes privées ; issues #111, #112, #113, #115, #116. |
| **2026-11-28** | #103, #79 | fusionnée | [#114](https://github.com/JulienCr/StoryCraft/pull/114) la cible web compile et passe clippy ; étape wasm ajoutée à la CI Linux. |
| **2026-11-29** | SC-015c | fusionnée | [#120](https://github.com/JulienCr/StoryCraft/pull/120) médias PNG/JPEG par magasin adressé par contenu (octets magiques, limites d'en-tête), liens http(s) confirmés, suggestions d'ancrage non présélectionnées, `annotation.attachMedia`/`detachMedia`/`suggestAnchors` `human_only` ; issues #118, #119. |
| **2026-11-29** | SC-015 | `IN_PROGRESS` → `DONE` | Trois PR fusionnées ([#107](https://github.com/JulienCr/StoryCraft/pull/107), [#110](https://github.com/JulienCr/StoryCraft/pull/110), [#120](https://github.com/JulienCr/StoryCraft/pull/120)) ; validation visuelle accordée (D-018). |
| **2026-11-29** | SC-005, SC-009, SC-010, SC-011, SC-012, SC-013, SC-014 | `REVIEW` → `DONE` | [D-018](docs/spec/07-DECISIONS.md) : l'humain a accordé les validations en attente sans dérouler la recette ni la revue visuelle. La gate S0 ([S0-GATE](docs/qa/S0-GATE.md), 55 étapes) n'a **pas** été exécutée ; la recette reste disponible. Jalon S0 → `DONE` dans le même sens. |
| **2026-11-29** | SC-016 | `TODO` → `IN_PROGRESS` | Plan en 3 PR (a déplacements gardés, b sélection/glisser-déposer/recherche, c tableau du plan par acte et statut de scène) ; a en cours. |
| **2026-11-29** | DÉCISIONS | arbitrage humain | **D-018** : validations en attente tenues pour acceptées ; ★1 cadré à l'usage personnel ; décisions orchestrateur de SC-016 réversibles par l'humain. |
| **2026-11-29** | SC-016a, SC-016b | fusionnées | [#127](https://github.com/JulienCr/StoryCraft/pull/127) déplacements gardés et rapport des blocs libres ; [#129](https://github.com/JulienCr/StoryCraft/pull/129) sélection simple, glisser-déposer du Navigator, recherche. |
| **2026-11-29** | SC-017 | `TODO` → `IN_PROGRESS` | [#135](https://github.com/JulienCr/StoryCraft/pull/135) compte rendu de conversion typé, `dryRun` sur tous les exports, `--strict` ; [#140](https://github.com/JulienCr/StoryCraft/pull/140) rapports d'import, protection des fichiers Final Draft avant écrasement, #97 fermée. |
| **2026-11-29** | DÉCISIONS | arbitrage humain | **D-019** : versions en textes complets compressés, jamais supprimées automatiquement (élagage manuel, alerte à 200 Mo), exclues de l'archive sauf case cochée ; notes `[[ ]]` en Fountain, en FDX derrière une case cochée par défaut, jamais en PDF ; page de distribution limitée au canon ; archive ZIP en S2. |
| **2026-11-29** | SC-034 | `TODO` → `IN_PROGRESS` | [#123](https://github.com/JulienCr/StoryCraft/pull/123) stockage des versions ; amendement 1 de l'ADR-003 accepté (D-019). |
| **2026-11-29** | CI | GitHub Actions indisponible | Compte GitHub verrouillé pour facturation (les jobs ne démarrent pas, même dépôt public). Dépôt passé en public à la demande de l'humain. Fusions sur CI locale : Linux dans Docker (WSL), Windows sur la machine de dev, statuts `local-ci/*` publiés sur la PR ; macOS non exécuté. |
| **2026-11-29** | SC-016 | `IN_PROGRESS` → `DONE` | [#134](https://github.com/JulienCr/StoryCraft/pull/134) tableau du plan par acte, statut de scène, deux tableaux indépendants ; #104 fermée. |
| **2026-11-29** | SC-017 | `IN_PROGRESS` → `DONE` | [#147](https://github.com/JulienCr/StoryCraft/pull/147) fenêtres d'export et d'import unifiées, notes `[[ ]]` en FDX derrière une case, page de distribution canon, « Afficher le dossier du projet ». |
| **2026-11-29** | SC-034b | fusionnée | [#151](https://github.com/JulienCr/StoryCraft/pull/151) liste des versions et comparaison par scène ; diff de Myers borné à la place du tableau plafonné ; [#156](https://github.com/JulienCr/StoryCraft/pull/156) les identifiants de blocs survivent à un enregistrement sur un long script (#154 fermée). Suivis ouverts : [#148](https://github.com/JulienCr/StoryCraft/issues/148), [#149](https://github.com/JulienCr/StoryCraft/issues/149), [#150](https://github.com/JulienCr/StoryCraft/issues/150), [#152](https://github.com/JulienCr/StoryCraft/issues/152), [#153](https://github.com/JulienCr/StoryCraft/issues/153), [#155](https://github.com/JulienCr/StoryCraft/issues/155), [#157](https://github.com/JulienCr/StoryCraft/issues/157). |
| **2026-11-30** | DÉCISIONS | D-020 | Sections `##` des pièces : conversion proposée en en-têtes de scène, Plan affiché sans scène ; [#161](https://github.com/JulienCr/StoryCraft/pull/161) corrige le saut du Navigator en fin de document. Suivis [#160](https://github.com/JulienCr/StoryCraft/issues/160), [#162](https://github.com/JulienCr/StoryCraft/issues/162). |
| **2026-11-30** | SC-034 | `IN_PROGRESS` → `DONE` | [#159](https://github.com/JulienCr/StoryCraft/pull/159) restauration d'une version (un seul pas d'annulation, version `before_restore`) ; [#164](https://github.com/JulienCr/StoryCraft/pull/164) trace d'origine IA sur les versions, élagage manuel avec plan et confirmation, alerte à 200 Mo ([#166](https://github.com/JulienCr/StoryCraft/issues/166) fermée). |
| **2026-11-30** | Correctif, D-020 | fusionnés | [#161](https://github.com/JulienCr/StoryCraft/pull/161) le clic du Navigator ne saute plus en fin de document, actes imprimés en théâtre ; [#165](https://github.com/JulienCr/StoryCraft/pull/165) D-020 : conversion proposée des sections `##` en en-têtes de scène, Plan affiché sans scène, Navigator et Inspecteur. |
| **2026-11-30** | Suivi | issue ouverte | [#167](https://github.com/JulienCr/StoryCraft/issues/167) course entre la collecte des textes et un second écrivain sur le même projet. |
| **2026-11-30** | SC-018 | `TODO` → `REVIEW` | [#171](https://github.com/JulienCr/StoryCraft/pull/171) revue de la gate S1 ([S1-GATE](docs/qa/S1-GATE.md)) et trois tests de bout en bout ; après #172 et #173 plus aucune ligne n'est ❌. Reste la recette manuelle ([S1-GATE](docs/qa/S1-GATE.md) §2, [S1-INSTALL](docs/qa/S1-INSTALL.md) I1 à I13) et le 🟡 du critère 3 (clavier français). Gate non déclarée passée. |
| **2026-11-30** | DÉCISIONS | D-021 | Windows : archive zip portable, sans installateur ni signature ; désinstaller = supprimer le dossier. MSI et Inno Setup rejetés. |
| **2026-11-30** | SC-018 | fusionnées | [#172](https://github.com/JulienCr/StoryCraft/pull/172) zip portable, `cargo xtask dist-windows`, recette [S1-INSTALL](docs/qa/S1-INSTALL.md) (ferme [#169](https://github.com/JulienCr/StoryCraft/issues/169)) ; [#173](https://github.com/JulienCr/StoryCraft/pull/173) restauration de la base depuis `backups/db/` (ferme [#170](https://github.com/JulienCr/StoryCraft/issues/170)). |
| **2026-11-30** | Suivi | issues ouvertes | [#174](https://github.com/JulienCr/StoryCraft/issues/174) clé i18n `Changed` en double ; [#175](https://github.com/JulienCr/StoryCraft/issues/175) test manquant sur une restauration inter-projets qui échoue. |

## 9. Points de vigilance permanents

- **Priorité critique :** les scènes de ScriptCraft sont initialement repérées par des index de paragraphes ; cela ne suffit pas pour notre bible.
- **Fountain :** `parse → write` peut modifier le source et supprimer certains fragments ; avertir et préserver, ne pas masquer le problème par un test seulement sémantique.
- **Transactions :** écriture du fichier + transaction SQLite n'est pas atomique à travers les deux supports : prévoir journal/checkpoint et recovery.
- **IA :** pas de réseau ou d'édition du canon non autorisés ; les réponses de modèles restent des données non fiables.
- **Upstream :** ne pas écraser README/ROADMAP/agents/workflows StoryCraft en fusionnant ScriptCraft ; voir [docs/UPSTREAM.md](docs/UPSTREAM.md).
- **Performance et compatibilité :** garder les changements dans les crates upstream aussi petits que possible ; ne pas migrer egui 0.36 → 0.37 sans décision explicite.

---

**Définition simple du prochain pas :** prendre `SC-001`, ouvrir une branche, produire une validation desktop documentée, mettre sa ligne et le journal à jour, ouvrir une PR. Si les machines macOS/Windows ne sont pas disponibles, passer `BLOCKED` pour cette vérification précise et avancer sur `SC-002` (fixtures/tests) sans prétendre que `SC-001` est terminée.
