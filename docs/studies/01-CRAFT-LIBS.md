# Étude 01 — Audit de `craft-libs`

> **27/11/2026 · Audit statique**. Sources inspectées à la révision [`c0977ad6`](https://github.com/storytold/craft-libs/tree/c0977ad6125f1b88ee717b9c23a6340f41b0a8dd). Aucun build ni test d'intégration StoryCraft exécuté à ce stade.  
> [Index des études](README.md) · [Pré-cadrage](../PRE-CADRAGE.md)

## Synthèse

**Avis : favorable comme socle UI / services communs, pas comme éditeur clé en main.** Les APIs de `craft-libs` couvrent déjà beaucoup de besoins périphériques (panneaux, pages, révisions, raccourcis, sauvegarde, orthographe, contrats IA). La **gestion de la saisie de paragraphes, de la sélection, du caret, du reflow et des règles scénaristiques** nécessite néanmoins une application spécialisée.

### Cartographie d'adoption

| Crate | Constat vérifié dans le code ou README | Usage StoryCraft | Décision provisoire |
| --- | --- | --- | --- |
| [`craft-ui`](https://github.com/storytold/craft-libs/blob/c0977ad6125f1b88ee717b9c23a6340f41b0a8dd/crates/ui/src/lib.rs) | Façade de crates widgets, panels, canvas, patterns, shell, dont NavigatorPanel | Shell, docking, panneaux, thèmes | **Essayer dès le POC** |
| [`craft-pages`](https://github.com/storytold/craft-libs/blob/c0977ad6125f1b88ee717b9c23a6340f41b0a8dd/crates/pages/README.md) | `PageView`, `TextSelectionLayer`, géométrie, vignettes, page setup | Affichage des pages | **Essayer** ; pas de moteur de composition |
| [`craft-wordmodel`](https://github.com/storytold/craft-libs/blob/c0977ad6125f1b88ee717b9c23a6340f41b0a8dd/crates/wordmodel/src/lib.rs) | Modèle de document, paragraphes, styles et **module public `edit`** | Évaluation pour manipulation/rendu intermédiaire | **Spike**, sans en faire le modèle canonique |
| [`craft-review`](https://github.com/storytold/craft-libs/blob/c0977ad6125f1b88ee717b9c23a6340f41b0a8dd/crates/review/README.md) | Commentaires, threads, annotations, versions, diffs, widgets UI | Notes et révisions | **Adopter avec adaptateur d'ancres** |
| [`craft-keymap`](https://github.com/storytold/craft-libs/blob/c0977ad6125f1b88ee717b9c23a6340f41b0a8dd/crates/keymap/README.md) | Chords, scopes, conflits, personnalisations | Clavier, command palette | **Adopter** |
| [`craft-atomic`](https://github.com/storytold/craft-libs/blob/c0977ad6125f1b88ee717b9c23a6340f41b0a8dd/crates/atomic/README.md) | Écritures temporaires puis remplacement, synchronisation disque, injection de fautes | Autosave / sauvegardes | **Adopter** |
| [`craft-settings`](https://github.com/storytold/craft-libs/blob/c0977ad6125f1b88ee717b9c23a6340f41b0a8dd/crates/settings/README.md) | Configuration utilisateur, migration, backup, recovery | Préférences non liées au projet | **Adopter** |
| [`craft-proof`](https://github.com/storytold/craft-libs/blob/c0977ad6125f1b88ee717b9c23a6340f41b0a8dd/crates/proof/README.md) | Orthographe/typo dont français via pack ou Hunspell ; grammaire française limitée | Correcteur FR/EN | **Essayer avec vrais textes français** |
| [`craft-automation`](https://github.com/storytold/craft-libs/blob/c0977ad6125f1b88ee717b9c23a6340f41b0a8dd/crates/automation/README.md) | Actions, contrôle authentifié, tests, screenshots, agents | Interface commandes/MCP | **Réserver l'interface**, intégrer progressivement |
| [`craft-ai-core`](https://github.com/storytold/craft-libs/blob/c0977ad6125f1b88ee717b9c23a6340f41b0a8dd/crates/ai-core/src/lib.rs) | Contrats de fournisseurs, modèles, autorisations, requêtes et jobs, sans I/O | Modèles et consentement | **Adapter**, ne pas confondre avec runtime |
| [`craft-ai`](https://github.com/storytold/craft-libs/blob/c0977ad6125f1b88ee717b9c23a6340f41b0a8dd/crates/ai/src/lib.rs) | Code de provider OpenAI-compatible, téléchargement et backend CPU GGUF `local` facultatif | Fournisseur IA candidat | **Étudier**, tests et sécurité requis |
| [`craft-shared-vec`](https://github.com/storytold/craft-libs/blob/c0977ad6125f1b88ee717b9c23a6340f41b0a8dd/crates/shared-vec/README.md) | Structure persistante pour arbres et undo | Historique si besoin | **Optionnel**, après mesure |

### Deux incohérences documentaires à connaître

1. Le README de `craft-wordmodel` affirme que l'édition de plages reste dans l'application. **Mais la source actuelle expose `pub mod edit`** et [`src/edit.rs`](https://github.com/storytold/craft-libs/blob/c0977ad6125f1b88ee717b9c23a6340f41b0a8dd/crates/wordmodel/src/edit.rs) implémente insertions, splits et suppressions. **Cela ne constitue toujours pas une session complète** avec sélection, IME, undo et affichage. Pour l'audit, l'implémentation prime sur le README.
2. Le README `craft-ai` l'annonce encore comme « spec ». Le [code actuel](https://github.com/storytold/craft-libs/blob/c0977ad6125f1b88ee717b9c23a6340f41b0a8dd/crates/ai/src/provider.rs) fournit effectivement un provider, et [`local.rs`](https://github.com/storytold/craft-libs/blob/c0977ad6125f1b88ee717b9c23a6340f41b0a8dd/crates/ai/src/local.rs) un backend CPU ; cela **ne prouve pas** un parcours complet, testé et adapté à nos besoins (streaming, tool calls, contexte structuré, coût, annulation, confidentialité).

## Compatibilité des versions : le principal risque d'intégration

Les trois projets n'ont **pas** actuellement une base de dépendances unifiée :

| Projet | Révision étudiée | egui | Relation à craft-libs |
| --- | --- | --- | --- |
| `craft-libs` | `c0977ad6` | 0.37, patch/fork présent dans le workspace | Contient les crates |
| `WordCraft` | `b322c3d8` | 0.37 avec dépendances ArtCraft | Dépendance `craft-libs` figée à `0b8bbaf4…` |
| `ScriptCraft` (tiers) | `fce1d3c5` | 0.36 | Seulement `craft-settings` figé à `6006abb7…` |

Voir [Cargo.toml craft-libs](https://github.com/storytold/craft-libs/blob/c0977ad6125f1b88ee717b9c23a6340f41b0a8dd/Cargo.toml), [WordCraft](https://github.com/storytold/wordcraft/blob/b322c3d816890559f2a7e1768f70029c27056d6a/Cargo.toml) et [ScriptCraft](https://github.com/NoJuanNobody/scriptcraft/blob/fce1d3c57a1964742d989d6488df638fc97f089d/Cargo.toml).

**Conséquence :** ne pas empiler des crates UI en egui 0.36 et 0.37 au hasard ; ces types ne sont pas nécessairement interchangeables. Choisir **une seule ligne egui** lors du POC. `cargo tree -d`, `cargo tree -i egui` et `cargo build --locked` seront des vérifications obligatoires.

Le README de `craft-libs` décrit la release coordonnée **v0.1.0 (12/10/2026)**, limitée initialement à cinq crates, tandis que le dépôt `main` expose beaucoup d'autres fonctionnalités. Ne pas supposer qu'une API de `main` est garantie par la politique de la release.

## Frontières proposées

```mermaid
flowchart LR
    App["StoryCraft : logique métier et états"]
    Shell["craft-ui / pages / keymap"]
    Document["Modèle scénario StoryCraft"]
    Review["craft-review"]
    Save["craft-atomic + settings"]
    AI["craft-ai-core / fournisseur"]

    App --> Shell
    App --> Document
    Document --> Review
    Document --> Save
    App --> AI
```

Règles :

- **Couche anticorruption** `storycraft-craft-adapter` ou module équivalent pour isoler les types instables des crates Craft.
- Ne pas faire dépendre `script-core` de `egui`, de `craft-pages` ni de `craft-ui`.
- Les **commandes métier** restent chez StoryCraft ; `craft-automation` ne dicte ni le schéma ni les permissions d'écriture.
- Une note est ancrée sur un **ID StoryCraft stable**, jamais uniquement sur un index de paragraphe ou une coordonnée à l'écran.
- Installer uniquement les features Cargo nécessaires ; évaluer le coût de compilation et la taille binaire.

## Vérifications à réaliser au POC

- [ ] Construire un binaire minimal Rust 1.95+ / egui avec `craft-ui` et un `craft-pages::PageView`.
- [ ] Faire fonctionner docking, navigation et thème clair/sombre sur **Windows et macOS**.
- [ ] Tester un correcteur français et ses dépendances de dictionnaire.
- [ ] Ouvrir un fil de commentaire et afficher une proposition d'édition en diff.
- [ ] Exercer une sauvegarde atomique, y compris simulation d'une interruption.
- [ ] Vérifier la résolution transitive du Git pin et la reproduction du build `--locked`.
- [ ] Comparer le runtime IA fourni à notre contrat de génération / tool calling avant de l'adopter.

**Verdict :** retenir `craft-libs` comme **infrastructure**, mais différer la sélection du moteur d'édition jusqu'aux essais comparatifs WordCraft / ScriptCraft.
