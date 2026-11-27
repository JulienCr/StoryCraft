# StoryCraft

> **Atelier d'écriture scénaristique natif, local-first**, pour le théâtre, le cinéma et les séries, avec **bible vivante** et **dramaturge IA non intrusif**.

**État — 27 novembre 2026 :** base applicative Rust/egui **ScriptCraft 0.5.0 importée dans `main`**, historique amont conservé ([PR #2 fusionnée](https://github.com/JulienCr/StoryCraft/pull/2)). **Spécification de référence v1.0 établie** ; les extensions propres à StoryCraft sont à développer. Il ne s'agit pas encore d'une version produit distribuable.

## Vision

StoryCraft doit être d'abord **un excellent éditeur d'œuvres**, utilisable sans connexion ni modèle IA. L'auteur peut écrire, organiser ses scènes, construire des personnages et leur évolution, garder des notes, préparer les répétitions, puis exploiter les informations de l'œuvre en mise en scène / production.

L'IA, si l'auteur l'active, peut proposer des alternatives, faire une lecture critique, analyser les dialogues ou relever des incohérences **avec des références aux scènes**. Elle ne modifie jamais le texte sans présentation d'un diff et acceptation explicite.

**Suivi de développement : [ROADMAP.md](ROADMAP.md)** — tâches agent-ready SC-001 à SC-032, dépendances, critères Done et journal des décisions/prouves.

## La spécification de référence

**[Lire la spécification complète StoryCraft v1.0](docs/spec/README.md)**

| Module | Périmètre |
| --- | --- |
| [Produit et UX](docs/spec/01-PRODUCT-UX.md) | Écriture professionnelle, Navigator, fiches, notes, parcours |
| [Domaine et stockage](docs/spec/02-DOMAIN-DATA.md) | Fountain, identifiants stables, SQLite, canon, versions |
| [IA et dramaturgie](docs/spec/03-AI-DRAMATURGY.md) | Script Doctor, continuité, méthodes, sécurité, diff |
| [Théâtre / cinéma / séries / production](docs/spec/04-WORKFLOWS.md) | Répétitions, rôles, découpage, cues, rapports et planning |
| [Architecture](docs/spec/05-ARCHITECTURE.md) | Rust, composants ScriptCraft, commandes, MCP et intégrations |
| [Livraison et qualité](docs/spec/06-DELIVERY-QUALITY.md) | Jalons S0 à S4, critères d'acceptation, tests, risques |
| [Décisions et arbitrages](docs/spec/07-DECISIONS.md) | Décisions retenues et points ouverts |

**Autres ressources :** [pré-cadrage historique](docs/PRE-CADRAGE.md) · [inventaire des idées par logiciel](docs/FEATURES.md) · [captures commentées](docs/references/README.md) · [études techniques](docs/studies/README.md) · [maintenir à jour depuis ScriptCraft](docs/UPSTREAM.md).

## Socle existant

StoryCraft réutilise [ScriptCraft](https://github.com/NoJuanNobody/scriptcraft) : éditeur scénaristique Rust/egui, types de paragraphes, saisie Enter/Tab, pagination professionnelle, Fountain, FDX, PDF, Navigator, index cards, reports et pilotage par commandes/CLI/MCP.

L'import conserve les crates amont (`crates/doc`, `crates/engine`, `crates/fountain`, `crates/layout`, `crates/ui-egui`…), leurs licences et leur historique. **101 tests** ont été vérifiés en CI Linux sur le moteur et le POC d'interopérabilité ; les tests UX macOS/Windows et la validation de l'application complète restent à faire.

Les éléments **à construire** concernent notamment les identités persistantes de scènes, le format de projet enrichi, la bible/chronologie/canon, les notes multimédia, les propositions IA avec diff, les profils théâtre FR, l'intégration [theatre-reader](https://github.com/JulienCr/theatre-reader) et les workflows de production.

## Architecture cible

```mermaid
flowchart LR
    Editor["ScriptCraft\néditeur, Fountain, PDF, commandes"]
    Domain["StoryCraft\nidentité, bible, notes et versions"]
    AI["Dramaturge IA\nproposition + diff"]
    Work["Théâtre, séries\nrépétitions et production"]
    Storage["Projet local\nFountain + SQLite + assets"]
    Editor <--> Domain
    Domain <--> AI
    Domain <--> Work
    Domain <--> Storage
```

## Démarrer le code importé

**Prérequis :** Rust 1.95+ et les dépendances natives nécessaires à `egui/eframe` sur l'OS.

```bash
git clone git@github.com:JulienCr/StoryCraft.git
cd StoryCraft

# Application upstream importée (conserve encore le nom ScriptCraft)
cargo run --release -p scriptcraft

# Tests du cœur scénaristique
cargo test --locked -p scriptcraft-doc -p scriptcraft-fountain -p scriptcraft-layout

# Tests de faisabilité StoryCraft
cargo test --locked --manifest-path poc/scriptcraft-probe/Cargo.toml
```

**À noter :** les tests POC vérifient notamment le parsing français, la pagination et les limites de fidélité Fountain ; ils ne constituent pas un système complet d'identités persistantes. Voir [POC](poc/README.md).

## Jalons de développement

| Jalon | Objectif |
| --- | --- |
| **S0 — Socle fiable** | Tests natifs, IDs et ancres persistantes, Fountain non destructif, stockage récupérable |
| **S1 — Studio d'écriture** | UI FR, profils théâtre/cinéma, bible, notes, templates et exports |
| **S2 — Écriture augmentée** | IA, diff, diagnostics dramaturgiques, continuité, arcs et séries |
| **S3 — Répétitions / production** | theatre-reader, rôles/TTS, mise en scène, tagging, shot list, rapports |
| **S4 — Collaboration étendue** | Planning, permissions d'équipe, call sheets et intégrations |

**Ordre de travail recommandé :** stabiliser d'abord **les identifiants de scènes, la fidélité Fountain et la récupération des projets**, puis construire la bible et l'IA. Le [plan détaillé](docs/spec/06-DELIVERY-QUALITY.md) fournit des epics et les gates de validation.

## Inspirations

- **Fade In** : écriture sans friction, Navigator, cartes de scènes, Dialogue Tuner, révisions.
- **Adobe Story / Story Plus** : métadonnées de scènes, tags, dépouillement, rapports et continuité avec la production.
- **ScriptCraft** : notre base d'éditeur scénaristique et de pagination.
- **WordCraft / craft-libs** : références de composants natifs Rust, adoptés de façon ciblée.
- **theatre-reader** : lecture comédien, TTS multi-rôles, répétitions, format théâtre français.
- **Robert McKee / Blake Snyder** : idées de méthodes pour des cartes dramaturgiques **originales**, sans reproduction de textes protégés.

## Licences et attribution

L'import reprend du code [ScriptCraft](https://github.com/NoJuanNobody/scriptcraft), proposé sous MIT **ou** Apache-2.0, avec [licences](LICENSE-MIT), [NOTICE](NOTICE), [ATTRIBUTION](ATTRIBUTION.md) et les notices applicables aux ressources et polices. Le [README amont original](UPSTREAM-SCRIPTCRAFT.md) est conservé pour référence. **StoryCraft n'est affilié ni à Adobe, ni à Fade In, ni à Final Draft.** Les captures tierces de documentation ne doivent pas devenir des assets distribués avec le logiciel sans examen de leurs droits.
