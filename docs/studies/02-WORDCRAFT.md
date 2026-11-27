# Étude 02 — Réutilisation du moteur WordCraft

> Audit statique du 27/11/2026 — [WordCraft `b322c3d8`](https://github.com/storytold/wordcraft/tree/b322c3d816890559f2a7e1768f70029c27056d6a). Pas de compilation ni de benchmark local réalisés.  
> [Index](README.md) · [Craft libs](01-CRAFT-LIBS.md) · [ScriptCraft](03-SCRIPTCRAFT.md)

## Verdict

**WordCraft reste une bonne référence technique, mais ce n'est plus le meilleur candidat pour constituer l'éditeur de StoryCraft.** Il faudrait adapter une suite de traitement de texte généraliste, alors que **ScriptCraft est déjà un éditeur de scénarios Rust fonctionnel** (voir étude 03).

Conserver WordCraft comme **référence de conception et solution de repli**, notamment pour la qualité du moteur typographique, l'IME, l'accessibilité et la gestion de documents longs.

## Où se trouve réellement le moteur

```mermaid
flowchart TB
  UI["wordcraft-ui-egui\ncanvas, caret, IME, interaction"]
  Engine["wordcraft-engine\nSession, commandes, undo/redo"]
  Document["wordcraft-doc\nparagraphes, Pos, édition"]
  Layout["wordcraft-layout\nshaping, pagination, hit testing"]
  Render["wordcraft-render / wordcraft-pdf"]
  Craft["craft-libs\nUI, keymap, fonts, proof, etc."]
  UI --> Engine
  UI --> Layout
  UI --> Render
  UI --> Craft
  Engine --> Document
  Engine --> Layout
  Layout --> Document
  Render --> Layout
```

| Composant | Fichier vérifié | Observations |
| --- | --- | --- |
| Modèle | [`crates/doc/src/lib.rs`](https://github.com/storytold/wordcraft/blob/b322c3d816890559f2a7e1768f70029c27056d6a/crates/doc/src/lib.rs) | `Document`, `Pos` et `Path` pointent des indices de blocs + offsets ; sémantique traitement de texte |
| Édition | [`crates/doc/src/edit.rs`](https://github.com/storytold/wordcraft/blob/b322c3d816890559f2a7e1768f70029c27056d6a/crates/doc/src/edit.rs) | Insertion, split, suppression et édition de plages |
| Session | [`crates/engine/src/session.rs`](https://github.com/storytold/wordcraft/blob/b322c3d816890559f2a7e1768f70029c27056d6a/crates/engine/src/session.rs) | Sélection, historique, état du document, IME, cache de pagination |
| Commandes | [`crates/engine/src/session/run.rs`](https://github.com/storytold/wordcraft/blob/b322c3d816890559f2a7e1768f70029c27056d6a/crates/engine/src/session/run.rs) | `Session::run`, transactions, restauration sur erreur, commandes pilotables |
| Pagination | [`crates/layout/src/lib.rs`](https://github.com/storytold/wordcraft/blob/b322c3d816890559f2a7e1768f70029c27056d6a/crates/layout/src/lib.rs) | Paragraphes → lignes, sections → pages, hit testing, caret |
| Interaction | [`crates/ui-egui/src/canvas/input.rs`](https://github.com/storytold/wordcraft/blob/b322c3d816890559f2a7e1768f70029c27056d6a/crates/ui-egui/src/canvas/input.rs) | Gestion spécifique souris, sélection et éditeur de pages |
| Performances | [`crates/engine/examples/typing_bench.rs`](https://github.com/storytold/wordcraft/blob/b322c3d816890559f2a7e1768f70029c27056d6a/crates/engine/examples/typing_bench.rs) | Benchmark existant de pagination après chaque frappe ; **résultats non mesurés ici** |

## Avantages

- Interface, modèle, moteur de commandes et pagination réellement séparés.
- Moteur de composition de texte riche (Unicode, tables, mise en page complexe, nombreuses fonctions).
- Outils existants pour tester interactions, temps de rendu et annulation.
- Réutilisation de l'écosystème Craft et du modèle de commandes, compatibles avec nos idées d'agent IA.

## Inconvénients

- Moteur largement dimensionné pour Word (tableaux, champs, sections, styles complexes, DOCX, etc.).
- Le fonctionnement scénaristique (Enter/Tab, dialogues doubles, `(MORE)`, `(CONT'D)`, verrouillage des pages de production) serait à concevoir puis à greffer.
- Réutiliser `wordcraft-ui-egui` revient à absorber une grosse partie du comportement et de l'identité de WordCraft.
- Les positions sont indexées par chemins/offsets : **pas d'ID stable de scène natif** pour une bible ou des annotations liées à la production.
- Source consultée : `egui 0.37`, `craft-libs` sur un commit précis ; cela diffère de ScriptCraft `egui 0.36`.

## Voie minimale si retenu plus tard

Ne pas forker l'application complète. Tester un adaptateur de styles scénaristiques depuis une couche `script-core` vers une représentation WordCraft, avec un mode page, sélection et édition. Rester strict sur les frontières : une proposition IA ne doit pas modifier directement le `Document` en contournant les commandes métier.

## Décision recommandée

- **Non** : démarrer StoryCraft par un fork WordCraft.
- **Oui** : réutiliser ses idées de tests de frappe, de pagination, de commandes et de gestion IME.
- **Repli possible** : exploiter ses parties spécialisées si ScriptCraft échoue sur les tests de texte complexe ou s'il est impossible de faire évoluer son rendu.
