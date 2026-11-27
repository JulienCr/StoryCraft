# StoryCraft

> Atelier d’écriture scénaristique **local-first**, natif en **Rust**, pour le **théâtre, le cinéma et les séries TV**, avec assistance IA dramaturgique.

**Statut :** cadrage / exploration technique. Le périmètre et les choix architecturaux restent évolutifs.

## Vision

StoryCraft veut associer la simplicité d’écriture de **Fade In**, la continuité scénario → production d’**Adobe Story**, une base d'éditeur **ScriptCraft (Rust/egui)**, complétée au besoin par **craft-libs**, et les fonctions d’analyse, de proposition et de cohérence d’un assistant IA.

L’objectif n’est **pas** un chatbot qui écrit à la place de l’auteur : le logiciel doit être un excellent éditeur même hors ligne, et l’IA doit agir comme un dramaturge / script doctor **sur demande**, avec propositions vérifiables, réversibles et acceptées explicitement.

## Références de conception

| Inspiration | Ce qu’on veut conserver |
| --- | --- |
| **Fade In** | Éditeur rapide, formatage automatique, Navigator, fiches/cartes de scènes, Dialogue Tuner, révisions |
| **Adobe Story / Story Plus** | Métadonnées de scène, tags de dépouillement, rapports, continuité avec la planification et la production |
| **WordCraft / craft-libs** | Rust + egui, UI native, composants de pages/révisions, architecture par commandes pilotables par agents |
| **theatre-reader** | Compatibilité Fountain, lecture comédien, TTS multi-rôles, répétitions et annotations |

**Code Rust importé sur la branche [`bootstrap/scriptcraft-import`](https://github.com/JulienCr/StoryCraft/tree/bootstrap/scriptcraft-import)** : workspace Cargo à la racine, moteur ScriptCraft **directement modifiable**, historique Git amont préservé, licences conservées. [PR d'intégration #2](https://github.com/JulienCr/StoryCraft/pull/2) · [CI import : 101 tests réussis](https://github.com/JulienCr/StoryCraft/actions/runs/45969708045) · [instructions pour lancer](poc/README.md) · [journal d'import](docs/studies/06-IMPORT-SCRIPTCRAFT.md). **Cette branche n'est pas encore fusionnée à `main`.**

➡️ **[Études techniques (ScriptCraft, craft-libs, WordCraft)](docs/studies/README.md)** · **[Pré-cadrage Mermaid](docs/PRE-CADRAGE.md)** · **[Galerie de captures](docs/references/README.md)** · **[Inventaire des fonctionnalités](docs/FEATURES.md)**

### Orientation technique actualisée (27/11/2026)

**ScriptCraft** ([projet Rust tiers](https://github.com/NoJuanNobody/scriptcraft), MIT / Apache-2.0) fournit déjà un éditeur scénaristique avec Fountain, FDX, PDF, pagination, Navigator, index cards, notes et MCP. Nous avons **importé le code amont sur une branche de travail en préservant son historique**, sans renommer les crates pour l'instant. `craft-libs` reste une boîte à outils complémentaire. **WordCraft devient une référence d'implémentation / solution de repli**. Les zones de développement StoryCraft : **bible structurée, identités stables, IA dramaturgique, notes visuelles et répétition**.

Le **POC technique est validé en CI sur Linux** : 96 tests du moteur + 5 tests d'intégration. La décision d'en faire notre base définitive reste conditionnée à la qualité de l'UX sur desktop, aux pertes de métadonnées Fountain et aux IDs de scènes. Lire [l'analyse de ScriptCraft](docs/studies/03-SCRIPTCRAFT.md) et [le protocole de POC](docs/studies/04-STRATEGIE-POC.md).

## Principes produit

- **Fountain en premier :** format source ouvert, exportable et éditable hors de StoryCraft ; les métadonnées additionnelles sont stockées séparément.
- **Écriture sans friction :** modes visuel et source, raccourcis clavier, autoformatage, navigation par scènes, sauvegarde automatique.
- **Scénario structuré :** scènes/blocs à identifiants stables, personnages, lieux, objets, chronologie et bibles liés au texte.
- **Aide IA non intrusive :** critiques, brainstorming, alternatives, continuity checks et analyses dramaturgiques (McKee, Save the Cat, etc.) ; **aucune édition silencieuse**.
- **Local-first & confidentialité :** projets lisibles sans cloud ; envoi vers un LLM distant seulement sur action explicite et avec contexte limité.
- **Séparer œuvre, mise en scène et production :** un texte peut accueillir plusieurs productions sans que leurs notes écrasent l’œuvre.
- **Modularité :** théâtre, film et TV partagent le même cœur mais gardent leurs conventions respectives.

## Architecture pressentie (à valider par prototype)

| Couche | Direction |
| --- | --- |
| Shell desktop | Rust + egui / eframe de ScriptCraft (actuellement egui 0.36), `craft-ui` à évaluer plus tard |
| Modèle scénaristique | AST Rust dédié, scènes et blocs à IDs stables |
| Format | Fountain pour le texte, SQLite / fichiers pour bible, notes et média |
| Édition / pagination | Moteur spécialisé `scriptcraft-engine` / `scriptcraft-layout` importé ; WordCraft reste une référence technique |
| Révision | `craft-review` + propositions IA en diff explicite |
| IA | Contrats `craft-ai-core` si adaptés + adaptateurs fournisseurs propres au projet |
| Sauvegarde | `craft-atomic` + historique |
| Interopérabilité | Import/export Fountain, PDF, puis FDX ; passerelle vers `theatre-reader` |

**Attention :** `craft-libs` n’est pas à lui seul un moteur d’éditeur de texte. Plusieurs crates utiles se trouvent sur `main` et non dans la release coordonnée `v0.1.0` ; figer les commits et isoler les dépendances sera une étape du POC.

## Périmètre par jalons

| Jalon | Objectif |
| --- | --- |
| **POC** | Écrire deux scènes avec formatage, réordonner les scènes, conserver Fountain et annotations, tester pagination |
| **V1** | Éditeur solide, Navigator, cartes, bible initiale, notes/images, exports et sauvegardes |
| **V2** | IA contextuelle, critique dramaturgique, suggestions/diffs, analyse de cohérence, rapports |
| **V3** | Storyboard, blocking, dépouillement, production/planning, collaboration ciblée |

La [liste détaillée des fonctionnalités](docs/FEATURES.md) fait foi pour les idées, leurs inspirations et leur ordre de réalisation.

## Dépendances et lectures

- [craft-libs](https://github.com/storytold/craft-libs) — bibliothèques partagées Rust, en développement actif.
- [WordCraft](https://github.com/storytold/wordcraft) — moteur de traitement de texte Rust à étudier.
- [ArtCraft](https://github.com/storytold/artcraft) — écosystème graphique / média à regarder plus tard pour les storyboards.
- [Fade In — fonctionnalités](https://www.fadeinpro.com/page.pl?content=features).
- [Adobe Story CS6 — guide historique (PDF)](https://www.basearts.com/curriculum/ADOBE/~VideoProductionSyllabus/4_Public_service_announcements/1_Research_and_screenwriting/ST_howto_adobe_story.pdf).
- [theatre-reader](https://github.com/JulienCr/theatre-reader) — projet compagnon existant.

## Droits et sources

StoryCraft n’est affilié ni à Adobe ni à Fade In. Les noms, marques et captures des applications tierces restent la propriété de leurs auteurs. Les références visuelles de tiers sont utilisées pour **documenter des idées d’ergonomie**, pas comme ressources du futur produit. Voir [les sources de la galerie](docs/references/README.md).
