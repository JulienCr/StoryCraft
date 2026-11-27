# Études techniques — novembre 2026

> Ce dossier conserve les **résultats de l'audit des sources**, les limites et le protocole proposé pour le POC. Il inclut maintenant **des résultats CI compilés**, tout en restant distinct d'un benchmark UX ou d'un test sur macOS/Windows.  
> **Découverte majeure :** [ScriptCraft](https://github.com/NoJuanNobody/scriptcraft) existe déjà comme éditeur de scénarios natif Rust, sous licence libre. **Le code a été importé avec son historique puis fusionné dans `main` (PR #2)** ; la validation ergonomique et les extensions StoryCraft restent à réaliser.

## Livrables

| Document | Objet | Conclusion |
| --- | --- | --- |
| [01 — craft-libs](01-CRAFT-LIBS.md) | Bibliothèques réutilisables, APIs, limites, versions | Très utile pour les services et l'UI, pas un éditeur scénaristique clé en main |
| [02 — WordCraft](02-WORDCRAFT.md) | Cartographie du moteur d'édition, pagination et couplages | Ressource technique, désormais solution de repli |
| [03 — ScriptCraft](03-SCRIPTCRAFT.md) | Couverture des besoins, code réel, limites Fountain, licences, architecture de fork | **Candidat principal** à l'import dans StoryCraft |
| [04 — stratégie de POC](04-STRATEGIE-POC.md) | Protocole de validation, critères de décision, matrices d'essais | Tester la base puis les IDs stables et la bible, avant spec détaillée |
| [05 — bootstrap POC](05-BOOTSTRAP-POC.md) | Submodule amont figé, tests Rust ciblés, fixture FR et CI | Branche de validation exécutable ; aucun fork/import source encore |
| [06 — import ScriptCraft](06-IMPORT-SCRIPTCRAFT.md) | Import Git avec ascendance amont, 101 tests réussis, consignes de développement | **Code modifiable fusionné dans `main` ; PR #2 validée** |

## Arbitrage actuel

```mermaid
flowchart TD
  A["Besoin : éditeur de scénarios Rust"]
  B["ScriptCraft : déjà spécialisé"]
  C["craft-libs : UI et services"]
  D["WordCraft : éditeur généraliste"]
  E["POC ScriptCraft"]
  F{"Build, UX, Fountain et ancres validés ?"}
  G["Importer avec historique dans StoryCraft\n(garder dépôt privé)"]
  H["Tester intégration ciblée / repli WordCraft"]
  I["Bible + IA + notes + theatre-reader"]
  A --> B
  A --> C
  A --> D
  B --> E
  E --> F
  F -->|Oui| G
  F -->|Non| H
  G --> I
  C -. "ajouter au besoin" .-> I
```

**La [spécification de référence v1.0](../spec/README.md) remplace ces audits comme définition du produit cible.** Les études restent des archives techniques.

**Attention aux risques principaux :**

- **Identifiants** : ScriptCraft utilise des indices de paragraphes dans ses scènes ; il faut des IDs persistants pour la bible et les annotations.
- **Fountain** : l'import-export n'est pas garanti « lossless » ; ne pas faire des tags/notes de production des informations jetables.
- **Versions** : ScriptCraft utilise egui 0.36 tandis que WordCraft et craft-libs actuels utilisent 0.37. Éviter une migration UI prématurée.
- **Intégration amont** : conserver l'historique et les notices des auteurs si on dérive du projet.
- **Tests** : les chiffres et fonctions du README amont ne remplacent pas un test de compilation et d'usage sur nos machines.

## Ce qu'on **n'a pas fait**

- Pas de création effective d'un fork, ni d'import du code ScriptCraft dans le repo privé.
- Pas de modification de code Rust ni de compilation.
- Pas de validation opérationnelle de FDX/Fountain, PDF, dictée, TTS ou collaboration.
- Pas de spécification détaillée : à écrire après le POC, en s'appuyant sur ses résultats.

Retour : [pré-cadrage](../PRE-CADRAGE.md) · [fonctionnalités](../FEATURES.md) · [galerie](../references/README.md) · [README](../../README.md).
