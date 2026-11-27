# Étude 05 — Bootstrap concret du POC ScriptCraft

> 27/11/2026 — documentation de l'intégration **sur la branche de travail** `poc/scriptcraft-foundation`. L'exécution réelle des tests dépend de la CI ou d'un poste équipé de Rust ; elle n'a **pas** été constatée dans cet environnement.

## Ce qui est intégré

Une **référence Git à la révision exacte** de ScriptCraft : `fce1d3c57a1964742d989d6488df638fc97f089d`, sous `prototype/scriptcraft`. Il s'agit d'un **submodule**, pas d'un fork GitHub ni d'une copie importée. Cela préserve l'historique original et permet de cloner/mettre à jour explicitement le code sans altérer `StoryCraft/main`.

Un mini crate indépendant `poc/scriptcraft-probe` utilise les **vraies API Rust** des crates ScriptCraft et teste :

- parsing Fountain d'un petit texte de théâtre français ;
- pagination sur ce texte ;
- conservation **sémantique** après parse / write / parse ;
- disparition d'un commentaire Boneyard — démonstration d'une perte de source ;
- réassociation d'IDs de scènes sous permutation lorsque le contenu est identique ;
- refus d'une réassociation ambiguë ou d'une scène modifiée.

Les ancres exactes par signature sont un **outil expérimental**, pas une stratégie de production. Le véritable défi reste l'édition partielle, les doublons, le rechargement externe et le suivi des spans/notes.

## Stratégie de réduction des risques

```mermaid
flowchart TD
  A["ScriptCraft upstream figé\nGit submodule"]
  B["Tests document + Fountain + pagination"]
  C{"Build et tests valides ?"}
  D["Spike IDs + notes + sidecar"]
  E{"Aucune note réassignée à tort ?"}
  F["Importer ou forker le code\navec licences et upstream"]
  G["Corriger / changer de socle"]
  A --> B --> C
  C -->|Oui| D --> E
  C -->|Non| G
  E -->|Oui| F
  E -->|Non| G
```

## Interprétation des résultats

Une CI verte **ne garantit pas** :

- le rendu correct de toute une pièce ou la qualité du français ;
- la fluidité clavier / IME et l'ergonomie ;
- la fidélité octet pour octet du format source (nous montrons précisément un cas de perte) ;
- la persistance d'identités à travers des modifications du texte ;
- l'intégration de `craft-ui` ou d'un LLM.

Une CI rouge permettra de qualifier concrètement un blocage, sans conclure que l'architecture est impossible.

## Commandes

Voir [`poc/README.md`](../../poc/README.md).

## Prochaine décision après validation

**Option favorite :** dériver le code de ScriptCraft dans StoryCraft **en conservant les avis de licence et un suivi clair de la révision upstream**, et ne migrer vers `craft-libs/egui 0.37` que si nécessaire. Le dépôt `StoryCraft` étant privé, un vrai fork GitHub public n'est pas l'unique façon d'en conserver la provenance.

**État actuel :** préparation d'un POC exécutable. **Pas de fork**, **pas de build local** et **pas d'API IA** à ce stade.
