# StoryCraft — Spécification de référence v1.0

> **Date :** 27 novembre 2026 · **Statut :** baseline produit et technique pour le développement · **Langue de référence :** français.  
> **Couvre le produit cible complet**, pas seulement la première release. Les décisions encore soumises à une validation d'usage sont explicitement marquées « à valider ». Ce document décrit ce que **StoryCraft doit devenir** ; il ne signifie pas que ces fonctions sont déjà implémentées.

**Suivi d'implémentation pour agents : [ROADMAP.md](../../ROADMAP.md)**. Cette spécification définit les exigences ; la roadmap assure leur exécution et leur traçabilité.

## 1. En une phrase

**StoryCraft est un studio d'écriture professionnel, natif et local-first, pour pièces de théâtre, films et séries, où le texte scénaristique, la bible narrative, les annotations, la dramaturgie assistée par IA et les besoins de mise en scène / production restent liés sans se confondre.**

Il repose sur l'éditeur Rust de [ScriptCraft](https://github.com/NoJuanNobody/scriptcraft), importé dans le dépôt avec son historique, et enrichit celui-ci plutôt que de reconstruire ce qui fonctionne déjà.

### Ce que doit ressentir l'auteur

1. **« J'écris. »** Le logiciel est immédiatement un excellent éditeur, même hors ligne, sans écran d'IA ni compte requis.
2. **« Je comprends mon histoire. »** Navigator, cartes, bible, chronologie et notes sont cohérents avec le texte.
3. **« Je peux explorer sans risque. »** L'IA critique ou propose, l'auteur choisit ; les changements sont montrés, traçables et annulables.
4. **« Mon œuvre reste à moi. »** Fountain lisible, formats standards, projet exportable, confidentialité et fonctionnement local.
5. **« Mon texte accompagne le spectacle. »** Répétitions, dossiers comédiens, mise en scène, dépouillement et production utilisent la même œuvre sans la modifier silencieusement.

## 2. Lire la spécification

| Document normatif | Contenu |
| --- | --- |
| [01 — Produit & UX](01-PRODUCT-UX.md) | Publics, modes, parcours, commandes, édition, navigation, critères UX |
| [02 — Modèle & stockage](02-DOMAIN-DATA.md) | Modèle des œuvres, identité des scènes, Fountain, fichiers, révisions et migrations |
| [03 — IA & dramaturgie](03-AI-DRAMATURGY.md) | Assistant, bible, méthodes d'analyse, prompts, permissions, diff et confidentialité |
| [04 — Théâtre, cinéma, séries & production](04-WORKFLOWS.md) | Spécificités métiers, répétition, découpage, storyboard, suivi de production |
| [05 — Architecture & intégrations](05-ARCHITECTURE.md) | Rust/egui/ScriptCraft, crates, commandes, MCP, theatre-reader, upstream |
| [06 — Livraison & qualité](06-DELIVERY-QUALITY.md) | Roadmap, priorités, critères d'acceptation, tests, performance, risques |
| [07 — Décisions, arbitrages et points ouverts](07-DECISIONS.md) | Décisions prises, ADR à créer, hypothèses à valider, procédure de changement |
| [Gestion des évolutions de ScriptCraft upstream](../UPSTREAM.md) | Guide concret de synchronisation Git et précautions |

Le [pré-cadrage](../PRE-CADRAGE.md), la [liste historique d'inspirations](../FEATURES.md), les [captures](../references/README.md) et les [études de faisabilité](../studies/README.md) restent des **sources historiques** ; en cas d'écart de périmètre, **cette spécification v1.0 fait foi pour la cible produit**.

### Convention

- **MUST / Doit :** invariant ou fonction nécessaire à la release mentionnée.
- **SHOULD / Devrait :** exigence retenue sous réserve d'un arbitrage UX ou technique documenté.
- **COULD / Pourrait :** extension envisagée, hors engagement immédiat.
- **S0** : socle de fiabilité à sécuriser. **S1** : premier produit autonome utilisable. **S2** : intelligence dramaturgique. **S3** : répétition, mise en scène et production. **S4** : coopération avancée / postproduction.
- Des identifiants `UX-xxx`, `DATA-xxx`, `AI-xxx`, `WF-xxx`, `ARCH-xxx` et `QA-xxx` permettent de suivre exigences, issues et tests.
- **Existant / À adapter / À construire** qualifie le code importé ; une fonctionnalité « existante » n'est **pas** automatiquement validée pour StoryCraft.

## 3. Périmètre du produit final

```mermaid
flowchart TB
  Core["Éditeur professionnel\nFountain, FDX, PDF, navigation"]
  Bible["Bible et continuité\npersonnages, lieux, univers, arcs"]
  AI["Dramaturge IA\ncritique, propositions, diff, canon"]
  Stage["Théâtre / répétitions\nvoix, rôles, didascalies, blocking"]
  Prod["Cinéma / séries / production\ndépouillement, plans, versions, planning"]
  Local["Projet local, interopérable et sécurisé"]
  Core <--> Bible
  Bible <--> AI
  Core <--> Stage
  Core <--> Prod
  Core --> Local
  Bible --> Local
  AI --> Local
  Stage --> Local
  Prod --> Local
```

Le texte scénaristique est un **document** ; la bible est un **modèle de faits et d'hypothèses** ; la mise en scène et la production sont des **couches liées à une version de l'œuvre**. Aucune de ces couches ne doit effacer les autres.

## 4. Contraintes non négociables

- **Offline par défaut** pour écrire, naviguer, annoter, exporter et récupérer ses projets.
- **Aucune modification de l'œuvre par IA sans acceptation explicite** ; tous les changements passent par commandes, undo/redo et historique.
- **Aucune perte silencieuse de contenu** lors de l'enregistrement, de l'import/export ou d'une mise à jour de format. Les pertes potentielles sont prévisualisées et explicitées.
- **Identifiants pérennes** pour scènes, blocs, personnages et notes : une réorganisation ne doit pas transférer une note à la mauvaise scène.
- **Pas de copie exacte de l'interface Fade In / Adobe Story** ; reprendre les principes d'ergonomie et workflows.
- **Local-first et sécurité des données** : secrets hors projet, accès réseau contrôlé, actions des agents limitées et auditées.
- **Licences et historique upstream conservés**, synchronisation révisée et testée ; éviter les modifications inutiles aux crates de base.

## 5. Ce qui existe réellement aujourd'hui

Au merge de la [PR #2](https://github.com/JulienCr/StoryCraft/pull/2), StoryCraft dispose du code ScriptCraft 0.5.0 importé dans `main` : `scriptcraft-doc`, `-fountain`, `-fdx`, `-layout`, `-engine`, `-ui-egui`, `-pdf`, `-mcp`, CLI, etc. **96 tests upstream du cœur + 5 tests de faisabilité StoryCraft** ont réussi en CI Linux. Cela ne constitue pas un audit UX complet ni la livraison des fonctionnalités StoryCraft propres à ce document.

À **construire** : identité persistante hors indices de paragraphes, bible/relations/chronologie, sidecars durables, IA dramaturgique contextuelle, suivi des révisions affectant la production, annotations multimédia et intégration aboutie avec theatre-reader.

## 6. Condition de succès

StoryCraft n'est « réussi » que si les trois situations fonctionnent **ensemble** :

- Une autrice peut écrire une pièce entière et imprimer une édition comédien **sans IA**.
- Elle peut relier deux scènes à la même fiche personnage, déplacer ces scènes, modifier les dialogues puis **retrouver toutes ses notes et la bible**.
- Elle peut demander « Est-ce que ce dialogue correspond au personnage ? », comparer des propositions et en appliquer une **sans modifier le reste du document**.

Les modules de la spec détaillent les critères et la manière de les tester. Les objectifs chiffrés sont des **cibles proposées**, non des performances constatées.

## 7. Documentation et évolution

Toute nouvelle capacité importante doit préciser son exigence (ID), son modèle de données, ses opérations d'annulation, son comportement hors ligne, ses tests et sa position dans le roadmap. Les points ouverts sont regroupés dans [07 — Décisions](07-DECISIONS.md). Les changements d'architecture significatifs feront l'objet d'un **ADR** dans `docs/adr/`.
