# 05 — Architecture cible et intégrations

> [Index](README.md) · [Données](02-DOMAIN-DATA.md) · [IA](03-AI-DRAMATURGY.md) · [Upstream](../UPSTREAM.md)

## 1. Contraintes structurantes

**ARCH-001 — MUST S0.** Application **native Rust / egui / eframe**, sans Electron, utilisable hors ligne. Le cœur métier ne dépend ni de l'UI, ni du réseau, ni d'un fournisseur LLM.

**ARCH-002 — MUST S0.** **Conserver et améliorer** la base ScriptCraft importée à partir de `NoJuanNobody/scriptcraft` (révision amont `fce1d3c57…`). Ne pas reconstruire son moteur de pagination, son éditeur, son import FDX ou sa couche MCP sans défaut concret démontré.

**ARCH-003 — MUST S0.** Préserver la capacité de récupérer les mises à jour amont en **cantonnant** les fonctionnalités StoryCraft aux modules / crates d'extension, en documentant les modifications nécessaires aux crates d'origine et en conservant l'historique Git.

**ARCH-004 — MUST S1.** Interface de commandes typées pour les opérations métier, validation des paramètres, transaction, historique et autorisation identiques entre UI, CLI et MCP.

**ARCH-005 — MUST S1.** Les crates `craft-libs` sont intégrées **par besoin validé**, jamais en masse. La version initiale de ScriptCraft utilise **egui 0.36**, tandis que les `craft-libs` étudiées et WordCraft suivent **egui 0.37**. Ne pas importer de types UI incompatibles ; une migration egui est un chantier séparé.

## 2. Architecture physique de référence

```mermaid
flowchart TB
   subgraph Desktop["Desktop StoryCraft — Rust / egui"]
      UI["UI scénario\nScriptCraft ui-egui"]
      Panels["Panneaux StoryCraft\nBible, Notes, Assistant"]
      Cmd["Command bus unifié"]
   end
   subgraph ScriptCraft["Base réutilisée de ScriptCraft"]
      Engine["scriptcraft-engine"]
      Document["scriptcraft-doc"]
      Fountain["scriptcraft-fountain / fdx"]
      Layout["scriptcraft-layout / pdf"]
      MCP["scriptcraft-mcp / CLI"]
   end
   subgraph Extensions["Extensions StoryCraft (crates candidates)"]
      Identity["storycraft-identity"]
      Core["storycraft-domain"]
      Store["storycraft-project"]
      Review["storycraft-review"]
      AI["storycraft-ai"]
      Workflows["storycraft-workflows"]
      Bridge["storycraft-theatre-bridge"]
   end
   subgraph Local["Projet local"]
      Sources["Fountain / FDX import-export"]
      Database["SQLite + manifest"]
      Media["Assets + backups"]
   end
   External["Modèles IA locaux / externes"]
   Theatre["theatre-reader (pnpm/TS)"]
   UI --> Cmd
   Panels --> Cmd
   Cmd --> Engine
   Cmd --> Core
   Engine --> Document
   Engine --> Fountain
   Engine --> Layout
   MCP --> Cmd
   Core --> Identity
   Core --> Store
   Core --> Review
   Core --> Workflows
   AI --> Core
   AI --> Store
   AI --> External
   Store --> Database
   Store --> Media
   Fountain <--> Sources
   Bridge <--> Theatre
   Bridge --> Core
```

**Note :** `storycraft-*` ci-dessus sont des **frontières de responsabilités proposées** (pas encore des crates existantes). Leur nombre et leur nom seront décidés en ADR à partir des dépendances réelles. Éviter un monorepo artificiellement sur-découpé au démarrage.

## 3. Cartographie du code importé

| Composant existant | Responsabilité | Politique |
| --- | --- | --- |
| `crates/doc` → `scriptcraft-doc` | Paragraphes typés, styles, notes, révisions, scène dérivée | Modification minimale, adapter l'identité en périphérie |
| `crates/fountain` → `scriptcraft-fountain` | Parse/serialize Fountain | Tester et compléter la préservation du source |
| `crates/fdx` | Import/export Final Draft | Ne pas casser la compatibilité, fixtures FDX |
| `crates/layout` | Pagination et hit testing | Réutiliser, étendre profils théâtre si nécessaire |
| `crates/engine` | Session et commandes, undo, reporting | Point d'intégration du command bus |
| `crates/ui-egui` | Éditeur, Navigator, cartes, panneaux existants | Ajouter nos panneaux, éviter un second moteur d'édition |
| `crates/mcp` et CLI | Pilotage agent / tests | Gating, permissions, protocoles StoryCraft additionnels |
| `crates/collab` | Synchronisation locale d'origine | Ne pas activer une collaboration StoryCraft sans étude des IDs/sidecars |
| `crates/pdf` | Export PDF | Conserver par défaut ; tester la typographie FR |
| `craft-settings` | Réglages d'application | Déjà importé en dépendance |

La base des tests Rust a été validée en CI Linux : [run](https://github.com/JulienCr/StoryCraft/actions/runs/45970184026). Cela **ne prouve pas** le rendu natif sur Windows/macOS.

## 4. Services internes et contrats

### Gestion du document

**ARCH-010 — MUST S0.** Un `DocumentSession` doit exposer `read_snapshot`, `apply_command`, `undo`, `redo`, `subscribe_changes` (ou équivalents) ; le domaine StoryCraft **ne modifie pas directement** `Vec<Para>` sans journaliser le changement.

**ARCH-011 — MUST S0.** Le service d'identité transforme les événements d'édition `move/split/join/insert/delete` en changements d'ancres et de relations. Aucune mise à jour silencieuse fondée sur les seuls indices de paragraphes.

**ARCH-012 — MUST S1.** Une transaction cross-domain inclut : révision source, patch texte, patch métadonnées, validations, journal d'origine ; voir [02 — intégrité multi-fichiers](02-DOMAIN-DATA.md). Un crash peut survenir entre plusieurs écritures : prévoir récupération explicite.

**ARCH-013 — MUST S1.** Event bus **local**, borné, sans boucle infinie entre UI et domaine ; notifications utiles : `DocumentChanged`, `SceneMoved`, `AnchorOrphaned`, `CanonChanged`, `ProposalAccepted`, `DraftPublished`.

### Commandes et automatisation

**ARCH-020 — MUST S1.** Catalogue de commandes stables (`script.*`, `scene.*`, `bible.*`, `annotation.*`, `proposal.*`), avec `id`, schema des paramètres, scope, permission, mutabilité, préconditions et résultat.

**ARCH-021 — MUST S2.** Les interfaces UI, CLI et MCP partagent la **même validation**, les mêmes garanties d'undo et les mêmes scopes. Un agent ne gagne pas de permissions supplémentaires en utilisant MCP.

**ARCH-022 — MUST S2.** Toute action proposée sur des plages de texte contient une version de base ; les conflits sont explicitement représentés plutôt qu'écrasés.

**ARCH-023 — SHOULD S2.** Définir une API d'automatisation **indépendante des widgets** pour test headless, simulation d'IA et reproductibilité de bugs. Tests de commandes hostiles / bombes d'entrées.

## 5. Formats et interopérabilité

**ARCH-030 — MUST S1.** Fountain est la représentation **ouverte du texte**, non une sérialisation complète du projet. FDX et PDF restent disponibles dans les profils où ils ont un sens ; les pertes de données de conversion sont visibles.

**ARCH-031 — MUST S1.** Contrat d'export de projet complet et version de schéma explicite. Un projet doit être migrable sans dépendance à un service SaaS.

**ARCH-032 — SHOULD S3.** Passerelle `theatre-reader` via un **format interopérable versionné** : Fountain, identifiants des scènes, distribution, configuration de rôles et informations autorisées. La liaison technique peut être fichier local ou protocole API/MCP si bénéfice démontré ; ne pas présumer qu'un endpoint existe déjà.

**ARCH-033 — SHOULD S3.** Exports de production (CSV/JSON/PDF) fondés sur des données validées ; ne pas exposer secrets, prompts ni répertoire de l'utilisateur.

**ARCH-034 — COULD S4.** Interfaces spécifiques pour QLab/OSC/MIDI et outils de production, dans des adaptateurs optionnels ; **aucun accès de l'IA à un système de scène en direct par défaut**.

## 6. Design du pipeline de changement

```mermaid
sequenceDiagram
    actor User as Auteur
    participant UI as UI
    participant Cmd as Command bus
    participant Core as StoryCraft domain
    participant Doc as ScriptCraft engine
    participant Store as Project store
    User->>UI: Modifier une scène
    UI->>Cmd: scene.update(baseRevision, patch)
    Cmd->>Core: Valider identité et contraintes
    Core->>Doc: Appliquer patch scénaristique
    Doc-->>Core: État et mutation validés
    Core->>Store: Journal + texte + liens + checkpoint
    Store-->>Cmd: Nouvelle revision
    Cmd-->>UI: Refresh panneaux et undo
```

**Invariants** : aucun changement partiel laissé comme définitif, aucune annotation au mauvais endroit, visibilité du statut de sauvegarde, reprise claire après crash.

## 7. Internationalisation et accessibilité

**ARCH-040 — MUST S1.** Français/anglais dans l'UI, textes et templates FR/EN, caractères accentués, ligatures, apostrophes typographiques et guillemets ; ne pas supposer que la police screenplay amont couvre tous les glyphes.

**ARCH-041 — MUST S1.** Entrée clavier Unicode, composition IME, sélections à cheval sur les blocs, navigation au clavier et navigation d'assistance testées sur OS cibles. Un correcteur ne doit pas altérer le texte hors commande explicite.

**ARCH-042 — SHOULD S1.** Définir un niveau d'accessibilité cible (navigation au clavier, contrastes, focus, réduction des animations), avec tests manuels réguliers.

## 8. Sécurité et fiabilité

**ARCH-050 — MUST S1.** Limites de taille pour fichiers, médias, XML FDX, archives et imports ; protéger contre zip bombs, XML externe/XXE, traversée de chemins, allocations excessives et chemins non autorisés.

**ARCH-051 — MUST S1.** Les imports sont des données non fiables ; ne jamais exécuter un script embarqué, une formule ou un outil externe sans autorisation. Vérifier les URL/fichiers de médias référencés.

**ARCH-052 — MUST S1.** Sauvegardes atomiques + checkpoint multi-fichiers + récupération testée ; contrôle d'intégrité de la base et des checksums d'assets.

**ARCH-053 — MUST S2.** Tokens et clés stockés hors projet ; logs expurgés ; opt-in réseau ; authentification de boucle locale / MCP ; sécurité vérifiée sur les actions mutantes.

**ARCH-054 — SHOULD S2.** Tests de fuzz/hostile params sur parser Fountain, FDX, import PDF, commandes et protocole MCP. Aucune confiance aux sorties LLM.

## 9. Politique de dépendances et mises à jour

- **Pas de rebaptême massif** des crates `scriptcraft-*` tant que la stratégie upstream fonctionne.
- **Pas de migration automatique egui 0.37** pendant l'ajout de la bible/identité.
- `Cargo.lock` suivi dans Git pour reproductibilité ; vérification des licences et alertes de vulnérabilités.
- Les assets sous `ATTRIBUTION.md`, `LICENSE-*`, `NOTICE` et polices sont préservés.
- Tout merge upstream passe par branche de maintenance, revue des modifications / workflows et CI. Guide détaillé : [UPSTREAM.md](../UPSTREAM.md).
- Les choix de bibliothèques tiers sont vérifiés au moment de leur ajout : licence, maintenance, poids, comportement local et sécurité.

## 10. Contrats d'évolution

| Interface | Contrat minimum | Test |
| --- | --- | --- |
| `DocumentSession` → `Identity` | Commandes textuelles et mutations structurelles | IDs stables après undo/move |
| `Identity` → `ProjectStore` | IDs, versions, événements, reprise | Crash recovery et conflits externes |
| `Core` → `AI` | Sources autorisées, faits canoniques, références vérifiables | Aucun patch non confirmé |
| `Core` → `Workflows` | Version de base et liens d'impacts | Production non écrasée |
| `Bridge` → `theatre-reader` | Contrat Fountain + distribution versionné | Répétition et import cohérents |
| `CLI/MCP` → `Command bus` | Auth, scopes, schema, transaction | Pas d'action non autorisée |

**À préciser en ADR** : exact découpage des crates, mécanisme d'undo multi-domaines, format précis de la base, stratégie de fusion des modifications externes, protocoles de portage des médias et migration egui.
