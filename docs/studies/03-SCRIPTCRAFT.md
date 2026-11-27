# Étude 03 — ScriptCraft : une base existante pour StoryCraft ?

> **27 novembre 2026 — audit statique** de [`NoJuanNobody/scriptcraft`](https://github.com/NoJuanNobody/scriptcraft), révision [`fce1d3c5`](https://github.com/NoJuanNobody/scriptcraft/tree/fce1d3c57a1964742d989d6488df638fc97f089d) (README : version 0.5.0). Les fonctions annoncées ont été recoupées avec les fichiers source principaux ; **aucun test runtime/compilation utilisateur n'a encore été réalisé**.  
> [Index](README.md) · [WordCraft](02-WORDCRAFT.md) · [POC](04-STRATEGIE-POC.md)

## Découverte déterminante

Il existe déjà **un éditeur de scénarios entièrement écrit en Rust**, partageant notre approche d'architecture « tout est une commande » et notre intérêt pour Fountain, egui, PDF, révisions, agents et production.

**Avis actuel : privilégier l'évaluation d'un fork de ScriptCraft, non la reconstruction du cœur de l'éditeur.** Le travail spécifique à StoryCraft se concentre alors sur : bible, ID stables, notes visuelles, dramaturgie augmentée par IA, théâtre et interopérabilité `theatre-reader`.

Ne pas confondre :

- **ScriptCraft** = logiciel tiers de [NoJuanNobody](https://github.com/NoJuanNobody/scriptcraft), « Craft app *in the style* of ArtCraft », pas nécessairement un produit maintenu par `storytold`.
- **StoryCraft** = notre projet, dans [`JulienCr/StoryCraft`](https://github.com/JulienCr/StoryCraft).
- **craft-libs** = composants partagés que nous souhaitons utiliser de façon ciblée.

## Couverture du périmètre initial

Légende : ✅ présent **dans le code / la documentation**, ⚠️ partiel, ❌ absent de l'audit ; « présent » n'est **pas une validation de qualité UX ou de fidélité**.

| Besoin StoryCraft | ScriptCraft v0.5.0 | Constat |
| --- | --- | --- |
| Application native Rust/egui | ✅ | Workspace Rust, interface `scriptcraft-ui-egui`, desktop + Web |
| Édition par éléments et Enter/Tab | ✅ | Huit types de paragraphes, Autoformat, SmartType, clavier |
| Fountain | ✅ ⚠️ | Parseur/serializer natifs ; certaines formes **ne survivent pas** à l'export |
| FDX | ✅ ⚠️ | Import/export, plusieurs extensions / cas de compatibilité encore non confirmés |
| PDF et pagination | ✅ | Moteur spécialisé, `(MORE)`/`(CONT'D)`, double dialogue, pages verrouillées |
| Navigator / index cards | ✅ | Réorganisation, synopsis, couleur, actes/séquences |
| Beat board, story map, outline | ✅ | Fonctionnalités mentionnées avec implémentations UI séparées |
| Notes / commentaires | ✅ ⚠️ | Notes textuelles ancrées aux paragraphes ; pas nos médias ni couches de production |
| Tags / dépouillement | ✅ ⚠️ | Tags et rapports, sans notre modèle évolué de ressources/continuité |
| Révisions / variantes | ✅ | Alternates, suivi des modifications, comparaison, révisions colorées |
| TTS / dictée | ✅ ⚠️ | Fonction existante, pas l'expérience de répétition de `theatre-reader` |
| Multi-support (film / TV / théâtre) | ✅ ⚠️ | Templates, mais pas démonstration d'une UX métier théâtre aboutie |
| Collaboration | ✅ ⚠️ | Réseau local, host central ; pas collaboration cloud/offline-first en continu |
| CLI / MCP / agents | ✅ | Commandes typées et contrôle à distance, extensibles |
| Bible relationnelle | ❌ | Pas de modèle durable personnages/relations/faits/scènes de notre niveau |
| Assistant IA contextuel et diff | ❌ | MCP permet de piloter des commandes, **pas** une interface Script Doctor intégrée |
| Connaissances McKee / Save the Cat | ❌ | À construire, bibliographie et permissions incluses |
| Notes graphiques, photos, croquis | ❌ | À construire dans le projet |
| Analyse d'impact script → production | ❌ | À construire |
| Storyboard / mise en scène scénique avancée | ❌ | À construire ou brancher sur autre outil |

### Architecture examinée

```mermaid
flowchart TB
   UI["scriptcraft-ui-egui\néditeur, cartes, notes, rapports"]
   Engine["scriptcraft-engine\ncommandes, Session, undo, SMARTTYPE"]
   Doc["scriptcraft-doc\nScript, Vec<Para>, Element"]
   Fountain["scriptcraft-fountain"]
   FDX["scriptcraft-fdx"]
   Layout["scriptcraft-layout\npagination de scénario"]
   PDF["scriptcraft-pdf"]
   Tools["scriptcraft-cli / mcp"]
   Shared["craft-settings (uniquement)"]
   UI --> Engine
   Engine --> Doc
   Engine --> Layout
   Engine --> Fountain
   Engine --> FDX
   Layout --> Doc
   PDF --> Layout
   Tools --> Engine
   UI --> Shared
```

Sources : [Cargo workspace](https://github.com/NoJuanNobody/scriptcraft/blob/fce1d3c57a1964742d989d6488df638fc97f089d/Cargo.toml), [`doc`](https://github.com/NoJuanNobody/scriptcraft/blob/fce1d3c57a1964742d989d6488df638fc97f089d/crates/doc/src/lib.rs), [`engine`](https://github.com/NoJuanNobody/scriptcraft/blob/fce1d3c57a1964742d989d6488df638fc97f089d/crates/engine/src/lib.rs), [`layout`](https://github.com/NoJuanNobody/scriptcraft/blob/fce1d3c57a1964742d989d6488df638fc97f089d/crates/layout/src/lib.rs), [`ui-egui`](https://github.com/NoJuanNobody/scriptcraft/blob/fce1d3c57a1964742d989d6488df638fc97f089d/crates/ui-egui/src/lib.rs).

### Un vrai moteur scénaristique, pas Word adapté

Le modèle `scriptcraft-doc` utilise `Script { paras: Vec<Para>, ... }` et `Para { element, text, ... }`. Les `Element` couvrent scène, action, personnage, parenthèse, dialogue, transition, plan, général. Les paragraphes portent déjà des **styles**, **notes sur plages de texte**, **tags de production**, **alternatives**, **révisions** et **résumés de scènes**.

Le moteur de pagination possède ses règles propres (réplique coupée = `(MORE)` + cue `(CONT'D)`, conservation d'une amorce de dialogue avec le personnage, séparations des scènes, pages verrouillées). Ce travail aurait été long à reconstruire dans WordCraft.

Sources : [`crates/doc/src/lib.rs`](https://github.com/NoJuanNobody/scriptcraft/blob/fce1d3c57a1964742d989d6488df638fc97f089d/crates/doc/src/lib.rs), [`crates/layout/src/lib.rs`](https://github.com/NoJuanNobody/scriptcraft/blob/fce1d3c57a1964742d989d6488df638fc97f089d/crates/layout/src/lib.rs), [`docs/typing-parity.md`](https://github.com/NoJuanNobody/scriptcraft/blob/fce1d3c57a1964742d989d6488df638fc97f089d/docs/typing-parity.md).

## Quatre obstacles techniques à anticiper avant le fork

### 1. Identifiants de scène et de bloc **non stables**

`ScriptCraft::Scene` a un `index` et des `para` / `end` fondés sur les indices du `Vec<Para>`. La sélection `Pos` est un couple `(para: usize, off: usize)`. **Les structures consultées n'ont pas d'UUID persistants de scène ou de paragraphe.** Elles ne suffisent pas pour une bible et des annotations qui survivent aux déplacements ou aux modifications dans un éditeur externe.

**Design proposé :** ne pas modifier brutalement tous les `Pos` existants. Ajouter un registre d'identités stables `SceneId` / `BlockId`, des règles de réassociation (indices + contexte + hashes), et des tests de move / split / merge / suppression / rechargement. Rester prudent avec les opérations d'annulation, diff et collaboration ; un ID ajouté dans `Para` aura des effets sur sérialisation, merge et FDX.

### 2. « Support Fountain » ≠ round-trip octet pour octet

Le parseur [`crates/fountain/src/lib.rs`](https://github.com/NoJuanNobody/scriptcraft/blob/fce1d3c57a1964742d989d6488df638fc97f089d/crates/fountain/src/lib.rs) normalise les fins de lignes, retire les blocs Boneyard génériques, ignore les marqueurs `===` et représente `Shot`/`General` par des conventions privées. Sa documentation dit que les tags de production et les lignes alternatives ne disposent pas d'une représentation Fountain propre et ne sont pas exportés comme tels. L'entrée est plafonnée à 64 Mio et peut être tronquée.

**Conséquence :** pour StoryCraft, le fichier `.fountain` est ouvert, mais ne doit pas devenir le seul emplacement des données enrichies. Ajouter un **sidecar structuré**, des tests de non-perte et un mécanisme d'alerte avant export destructif.

**Piste tierce à tester** : [`fountain-syntax` (Rust)](https://docs.rs/fountain-syntax/latest/fountain_syntax/) expose un parseur et writer qui promettent de **conserver la source octet pour octet** (v0.1.0). À évaluer comme *vue source* ou outil de diagnostics, plutôt que substituer immédiatement sa représentation au moteur ScriptCraft. Les deux parseurs risquent d'interpréter différemment certains éléments.

### 3. Écart entre ScriptCraft et craft-libs actuels

`ScriptCraft` dépend de **egui 0.36** et d'une version précise de `craft-settings` (`6006abb7...`). `craft-libs main` et `WordCraft` utilisent **egui 0.37**, avec un ensemble de dépendances plus large. Un fork ScriptCraft + toutes les crates `craft-ui` risque donc une migration importante.

**Stratégie :** conserver le moteur et l'UI ScriptCraft existants durant le premier POC, sans forcer immédiatement la migration de l'interface vers `craft-ui`. Introduire ensuite les crates Craft par besoin, vérifier `cargo tree -d`, puis décider une migration cohérente egui 0.37.

### 4. Qualité du logiciel annoncée ≠ validée pour StoryCraft

Le README du projet annonce 291 tests, 63/68 fonctionnalités du catalogue Final Draft 13, des binaires et une version 0.5.0. Il fournit aussi une CI, un test contre paramètres hostiles et une liste de limites FDX. **Ce sont des affirmations du dépôt, pas une validation indépendante**.

La [matrice FDX](https://github.com/NoJuanNobody/scriptcraft/blob/fce1d3c57a1964742d989d6488df638fc97f089d/docs/fdx-format.md) reconnaît des conventions non confirmées par le logiciel Final Draft. Le [parcours de frappe](https://github.com/NoJuanNobody/scriptcraft/blob/fce1d3c57a1964742d989d6488df638fc97f089d/docs/typing-parity.md) a été rédigé selon les conventions documentées sans vérification sur une installation Final Draft 13. Prévoir un essai utilisateur réel sous macOS et Windows avec des scénarios en français.

## Fork : oui, mais sous quelle forme ?

**Licence :** le [LICENSE-MIT](https://github.com/NoJuanNobody/scriptcraft/blob/fce1d3c57a1964742d989d6488df638fc97f089d/LICENSE-MIT) autorise explicitement la modification et la redistribution, et une licence Apache-2.0 est proposée en alternative. Préserver les avis de copyright, [NOTICE](https://github.com/NoJuanNobody/scriptcraft/blob/fce1d3c57a1964742d989d6488df638fc97f089d/NOTICE), les notices sur les polices OFL et les ressources de [ATTRIBUTION.md](https://github.com/NoJuanNobody/scriptcraft/blob/fce1d3c57a1964742d989d6488df638fc97f089d/ATTRIBUTION.md). Évaluer les autres dépendances et la distribution au moment de publier.

**Dépôt StoryCraft actuel : privé.** GitHub distingue un vrai fork (relié au *fork network*, dont la visibilité suit la source publique) et un import/copie Git dans un dépôt privé indépendant. Pour garder `StoryCraft` privé : **préférer un import Git conservant l'historique et un remote `upstream`**, pas un fork public GitHub. Référence : [GitHub Docs — forks](https://docs.github.com/en/pull-requests/reference/forks). **Aucune opération de fork/import n'a encore été faite.**

Deux options techniques :

| Option | Atouts | Coûts / contraintes | Verdict |
| --- | --- | --- | --- |
| **Importer ScriptCraft dans StoryCraft avec son historique** | UX complète immédiatement ; une seule application à développer | Suivi des mises à jour upstream ; conflit avec docs initiales ; conserver notices | **Favorite après test** |
| Créer une application StoryCraft séparée utilisant certaines crates ScriptCraft | Architecture plus modulaire et meilleur isolement | Réutiliser `engine` implique interfaces à adapter et deux UI à maintenir | Possible si seule une partie convient |
| Repartir de `craft-libs` + WordCraft | Liberté maximale sur l'architecture | Recréer les interactions scénaristiques et la pagination | **Dernier recours** |

## Ce que l'on construirait **au-dessus** de ScriptCraft

```mermaid
flowchart TB
    subgraph Upstream["Base ScriptCraft sous licence libre"]
      Core["scriptcraft-doc / engine"]
      Fountain["fountain / fdx"]
      UI["ui-egui / navigator / cards"]
      Layout["layout / pdf"]
      MCP["CLI / MCP"]
    end
    subgraph Custom["Extensions StoryCraft"]
      Stable["Identités persistantes + ancres"]
      Bible["Bible structurée / SQLite"]
      Notes["Notes images / production / mise en scène"]
      AI["Script Doctor, suggestions, cohérence"]
      Knowledge["Fiches dramaturgiques"]
      Reader["Adaptateur theatre-reader"]
    end
    Core --> Stable
    Stable --> Bible
    Stable --> Notes
    MCP --> AI
    AI --> Core
    AI --> Bible
    AI --> Knowledge
    Core --> Reader
    UI --> Notes
    UI --> AI
```

**Priorité** : (1) validation UX de la base ; (2) identifiants stables et sidecars ; (3) bible + notes ; (4) assistant IA avec diffs ; (5) interopération lecture/répétition ; (6) production.

## Décision proposée

**Adopter ScriptCraft comme candidat n°1 et tenter un POC sur une copie isolée.** Ne pas renommer / remplacer le dépôt existant sans valider d'abord : build des versions verrouillées, qualité de saisie FR, round-trips, gestion des notes, IDs et compatibilité du modèle avec une bible.

**L'utilisateur doit encore décider s'il veut un dépôt qui reste privé et reçoit les mises à jour upstream, ou un fork public GitHub.** Notre dépôt privé actuel suggère la première option, mais nous ne changeons pas sa structure lors de cette étude.

> Cette étude est une photographie des sources datées, et pas une revue de sécurité ni un benchmark runtime.
