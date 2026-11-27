# StoryCraft

> Atelier d’écriture scénaristique **local-first**, natif en **Rust**, pour le **théâtre, le cinéma et les séries TV**, avec assistance IA dramaturgique.

**Statut :** cadrage / exploration technique. Le périmètre et les choix architecturaux restent évolutifs.

## Vision

StoryCraft veut associer la simplicité d’écriture de **Fade In**, la continuité scénario → production d’**Adobe Story**, la base native **craft-libs / WordCraft**, et les fonctions d’analyse, de proposition et de cohérence d’un assistant IA.

L’objectif n’est **pas** un chatbot qui écrit à la place de l’auteur : le logiciel doit être un excellent éditeur même hors ligne, et l’IA doit agir comme un dramaturge / script doctor **sur demande**, avec propositions vérifiables, réversibles et acceptées explicitement.

## Références de conception

| Inspiration | Ce qu’on veut conserver |
| --- | --- |
| **Fade In** | Éditeur rapide, formatage automatique, Navigator, fiches/cartes de scènes, Dialogue Tuner, révisions |
| **Adobe Story / Story Plus** | Métadonnées de scène, tags de dépouillement, rapports, continuité avec la planification et la production |
| **WordCraft / craft-libs** | Rust + egui, UI native, composants de pages/révisions, architecture par commandes pilotables par agents |
| **theatre-reader** | Compatibilité Fountain, lecture comédien, TTS multi-rôles, répétitions et annotations |

**POC actif :** branche [`poc/scriptcraft-foundation`](https://github.com/JulienCr/StoryCraft/tree/poc/scriptcraft-foundation) — upstream ScriptCraft figé en submodule, tests Rust, deux fichiers Fountain et [workflow CI](https://github.com/JulienCr/StoryCraft/actions/workflows/storycraft-poc.yml). Voir [les instructions POC](poc/README.md) et [le journal de bootstrap](docs/studies/05-BOOTSTRAP-POC.md). **Il s'agit d'une préparation de POC, pas encore d'un fork du code.**

➡️ **[Études techniques (ScriptCraft, craft-libs, WordCraft)](docs/studies/README.md)** · **[Pré-cadrage Mermaid](docs/PRE-CADRAGE.md)** · **[Galerie de captures](docs/references/README.md)** · **[Inventaire des fonctionnalités](docs/FEATURES.md)**

### Orientation technique actualisée (27/11/2026)

**ScriptCraft** ([projet Rust tiers](https://github.com/NoJuanNobody/scriptcraft), MIT / Apache-2.0) fournit déjà un éditeur scénaristique avec Fountain, FDX, PDF, pagination, Navigator, index cards, notes et MCP. Nous **privilégions un POC de fork/import de ScriptCraft**, en conservant `craft-libs` comme boîte à outils complémentaire. **WordCraft devient une référence d'implémentation / solution de repli**. Les zones de développement StoryCraft : **bible structurée, identités stables, IA dramaturgique, notes visuelles et répétition**.

La décision de dériver le code reste **conditionnelle à des tests**, notamment sur les pertes de métadonnées lors de l'export Fountain et les IDs de scènes. Aucun import de code ni fork n'a encore été réalisé. Lire [l'analyse de ScriptCraft](docs/studies/03-SCRIPTCRAFT.md) et [le protocole de POC](docs/studies/04-STRATEGIE-POC.md).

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
| Shell desktop | Rust + egui / eframe + composants `craft-ui` |
| Modèle scénaristique | AST Rust dédié, scènes et blocs à IDs stables |
| Format | Fountain pour le texte, SQLite / fichiers pour bible, notes et média |
| Édition / pagination | Étudier l’extraction/adaptation du moteur WordCraft, avec `craft-pages` |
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
