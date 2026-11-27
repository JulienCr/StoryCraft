# Fonctionnalités & inspirations

> Inventaire de conception — les fonctionnalités citées sont des **références**, pas des promesses de compatibilité ni des fonctions déjà implémentées. Priorités indicatives : **POC**, **V1**, **V2**, **V3**.

## 1. Écriture et expérience auteur — inspiration Fade In

| Fonction | Pourquoi on l’aime / comportement visé | Priorité |
| --- | --- | --- |
| Édition professionnelle WYSIWYG | Écrire sans apprendre la syntaxe ; styles adaptés aux scènes, didascalies, personnages et dialogues | POC → V1 |
| Mode source Fountain | Import/export fidèle, éditable dans n’importe quel éditeur ; extensions ou dialectes explicites | POC |
| Transitions automatiques | Entrée/Tab selon le contexte : scène → action → personnage → dialogue → didascalie | POC |
| Autocomplétion personnages, lieux et décors | Source liée à la bible, renommage centralisé et gestion des alias | V1 |
| Navigator | Plan hiérarchique des actes/scènes, navigation immédiate, couleurs et réorganisation drag-and-drop | POC → V1 |
| Index cards | Vue cartes avec synopsis, couleur, position et statut ; déplacer la carte déplace la scène réelle | V1 |
| Dialogue Tuner | Voir toutes les répliques d’un personnage en séquence, vérifier sa voix | V1 ; critique IA V2 |
| Modes cinéma, théâtre, séries TV | Documents et conventions distincts sur un modèle partagé | V1 |
| Focus mode & raccourcis | Interface épurée, excellente utilisation au clavier, commandes universelles | V1 |
| Pagination & rapports de pages | Formatage scène/dialogue, coupures propres, numéros ; test de fidélité export PDF | POC → V1 |
| Révisions colorées | Drafts, couleurs de révision, acceptation / rejet, suivi des changements | V2 |
| Scene / page locking | Numéros de scènes et de pages stables en production | V3 |
| Multi-colonnes | Scénarios AV, radio, documentaire et émissions, image/son | V3 |
| Export/import | Fountain/PDF V1 ; FDX et formats additionnels ensuite | V1 → V2 |

**Référence :** [Fade In — Features](https://www.fadeinpro.com/page.pl?content=features). Captures : [galerie](references/README.md).

## 2. Scénario = données de production — inspiration Adobe Story / Story Plus

| Fonction | Ce qu’on en reprend / améliore | Priorité |
| --- | --- | --- |
| Scene Properties | Lieu, jour/nuit, jour diégétique, durée estimée, personnage parlant/non parlant, figurants, synopsis, notes | V1 |
| Métadonnées de scènes liées au texte | Modèle sémantique stable : source unique, mais vues dédiées selon le métier | POC → V1 |
| Tagging manuel | Identifier accessoires, costumes, décors, FX, animaux, équipements, sécurité ; couleurs et ancrage dans le scénario | V1 |
| Suggestions de tags par IA | Détection avec provenance / confiance ; validation humaine avant mise au canon | V2 |
| Rapports de production | Par personnage, scène, décor, accessoire, tag, dialogues, durée et versions ; export CSV/PDF | V2 |
| Multi-location | Une scène peut comporter plusieurs espaces ou zones de plateau | V2 |
| Durée estimée / ajustable | Baseline automatique et correction manuelle ; plus tard mesure TTS et temps de jeu | V1 → V2 |
| Script → planning | Stripboard, découpage par jour, contraintes acteurs/lieux, ordre de tournage indépendant du récit | V3 |
| Détection de conflits de planning | Personnages et équipements indisponibles, répétitions incompatibles | V3 |
| Shooting / camera script | Plans, caméras, numérotation et découpage sans pollution du texte auteur | V3 |
| Versions & comparaison | Comparer modifications, préserver décisions de mise en scène et de production | V2 |
| Propagation contrôlée des changements | Analyse d’impact des révisions sur fiches, planning et répétitions | V3 |
| Collaboration par rôle | Auteur, dramaturge, mise en scène, régie, comédien, production ; permissions explicites | V3 |
| Métadonnées postproduction | Faire le lien scène ↔ plan ↔ prise ↔ transcription / rushes | Exploration future |

**Référence historique :** [Adobe Story CS6 — guide officiel (archive PDF)](https://www.basearts.com/curriculum/ADOBE/~VideoProductionSyllabus/4_Public_service_announcements/1_Research_and_screenwriting/ST_howto_adobe_story.pdf). Ne pas confondre les fonctions de Story CS6 et de Story Plus.

## 3. Infrastructure desktop — inspiration craft-libs / WordCraft

| Brique | Approche | Priorité |
| --- | --- | --- |
| `craft-ui` + `egui` | Shell natif, panneaux dockables/redimensionnables, thèmes et outils communs | POC |
| `craft-pages` | Géométrie et widgets de pages ; **ne fournit pas** le composeur de texte | POC |
| `craft-wordmodel` | Modèle de document de traitement de texte, utile pour rendu/export si compatible ; **pas** le modèle canonique du scénario | POC |
| Moteur d’édition WordCraft | Étudier la réutilisation ou extraction de sélection, mise en page, édition et pagination | POC |
| `craft-review` | Commentaires, fils, versions et panneaux de révision | V1 → V2 |
| `craft-atomic` | Sauvegardes atomiques ; préservation / récupération | V1 |
| `craft-proof` | Orthographe, typographie et vérification FR/EN, dépendant des dictionnaires/packs | V1 |
| `craft-ai-core` | Contrats typés IA, rôles, capacités, permissions ; nécessite un backend effectif | V2 |
| `craft-automation` | API de commandes/contrôle pour tests, IA, automatisations et MCP | V2 |
| `craft-shared-vec` | Undo/redo économe si le modèle d’édition en tire parti | Recherche POC |

**Dépendances :** les crates pertinentes sont à examiner à la révision Git choisie ; la release `craft-libs v0.1.0` ne contient pas tout le périmètre actuel de `main`.

## 3bis. ScriptCraft — fonctionnalités déjà développées (candidat au fork)

Après l'inventaire initial, un projet tiers a été identifié : [`NoJuanNobody/scriptcraft`](https://github.com/NoJuanNobody/scriptcraft), sous licence MIT ou Apache-2.0. Son README et son code **implémentent déjà** plusieurs fonctions listées plus haut : rédaction par éléments avec Enter/Tab, autocomplétion, pagination `(MORE)/(CONT'D)`, dialogues doubles, Navigator, index cards, beat board, FDX/Fountain, PDF, rapports, notes, révisions, tags, TTS, CLI et MCP.

**À évaluer par tests :** comportement en français, fidélité Fountain, ancrage des annotations, performances et compatibilité future avec craft-libs. Le code ne contient pas notre bible relationnelle et notre IA dramaturgique.

**Conclusion provisoire :** adopter une logique **« enrichir ScriptCraft »** plutôt que reconstruire les mêmes fonctions. Voir [l'audit détaillé](studies/03-SCRIPTCRAFT.md) et [la stratégie de POC](studies/04-STRATEGIE-POC.md).

## 4. Particularités de StoryCraft — nouvelles fonctions

| Fonction | Comportement envisagé | Priorité |
| --- | --- | --- |
| Bible structurée | Personnages, arcs, désirs, conflits, voix, relations, univers, lieux, chronologie, objets | V1 |
| Liens bible ↔ scènes | Chaque information canonique a une origine, une portée et des scènes liées | V1 |
| Notes multi-support | Notes textuelles, images, photos, croquis, moodboards, liens ; ancrage sur scène ou sélection | V1 |
| Couches séparées | Texte auteur / annotations éditoriales / mises en scène / données de production | V1 |
| Assistant de continuation | Idées pour la suite, variantes, obstacles, fins de scènes, sans écriture forcée | V2 |
| Critique sur sélection | Sous-texte, conflit, naturel des dialogues, rythme, force de la scène | V2 |
| Proposition avec diff | L’IA renvoie une modification précise, à accepter/rejeter, traçable et annulable | V2 |
| Contrôle de continuité | Détecter conflits de temps, relation, lieux, identité et faits de bible | V2 |
| Script doctor configurable | Analyse au choix par principes McKee, Save the Cat ou grilles personnalisées | V2 |
| Canon vs hypothèses | Faits validés, propositions, incertitudes et sources distinctes | V1 → V2 |
| Dialogue Tuner + IA | Suivre la voix d’un personnage entre scènes et analyser son arc linguistique | V2 |
| Knowledge base dramaturgique | Fiches originales structurées, citations bibliographiques, RAG facultatif sous réserve des droits | V2 |
| BYO LLM / modèle local | Fournisseurs compatibles via adaptateurs ; expliciter envoi de données, coûts et confidentialité | V2 |
| Analyse d’impact | « Cette révision change un personnage, un accessoire et deux notes de mise en scène » | V3 |
| Storyboard & découpage | Planification graphique et caméra par scène, illustrations, plans liés | V3 |
| Rehearsal / read-aloud | Pont avec `theatre-reader` pour TTS, lecture par rôle, répétitions et évaluation | V2 → V3 |

## 5. Contraintes non fonctionnelles

- **Local-first** : ouvrir, éditer, sauvegarder et exporter sans compte ni réseau.
- **Interopérabilité** : `.fountain` propre et fidèle ; pas de lock-in artificiel.
- **Sécurité** : aucune exécution arbitraire de code suggérée par IA ; actions typées, permissions minimales et confirmation explicite.
- **Confidentialité** : paramètres de partage et envoi LLM transparents ; secrets dans le trousseau OS, jamais dans les documents.
- **Stabilité** : autosave atomique, récupération de crash, historique robuste, tests de round-trip Fountain et tests de pagination.
- **Maintenabilité** : adapter `craft-libs` derrière interfaces locales, pins de commits, tests d’intégration Rust et politique de mise à jour.
- **UX** : vitesse de saisie, clavier, typographie soignée, accessibilité et support français dès le départ.

## 6. Définition de terminé pour le POC

- [ ] Saisir et formater deux scènes sans ralentissement ou perte de sélection.
- [ ] Sauvegarder/recharger un `.fountain` ; préserver la source avec test de round-trip.
- [ ] Glisser une carte de scène et constater la même réorganisation dans l’éditeur.
- [ ] Conserver les identifiants des scènes et l’ancrage de deux notes après le déplacement.
- [ ] Afficher une pagination fiable et générer le PDF correspondant.
- [ ] Sélectionner une réplique, recevoir une proposition simulée d’IA, visualiser le diff et ne l’appliquer qu’après validation.

## 7. Hors périmètre immédiat

Collaboration temps réel, backend cloud, gestion de casting, call sheets, contraintes de plateaux complexes, postproduction, génération vidéo et marketplace de modèles. Ces fonctionnalités ne doivent pas compliquer la saisie au POC.

---

**Méthode :** une idée référencée dans ce document doit rester indépendante de l’implémentation spécifique du logiciel qui l’inspire. On reproduit un **comportement utile**, pas son code ni son identité graphique.
