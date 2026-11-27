# 06 — Plan de livraison, validation, qualité et risques

> [Index](README.md) · [Produit](01-PRODUCT-UX.md) · [Architecture](05-ARCHITECTURE.md)

## 1. Politique de livraison

Le périmètre de **StoryCraft final** est défini par l'ensemble de la spec. Nous ne tentons pas de construire tout d'un coup. Chaque jalon doit produire une **tranche verticale fonctionnelle**, testée et récupérable, avec un utilisateur réel comme juge final de l'ergonomie.

**QA-001 — MUST.** Tout code livré a au minimum un test de comportement, une vérification des formats concernés et des preuves de non-régression du code amont ScriptCraft. Une fonctionnalité IA porte également son contrat de permissions et d'annulation.

**QA-002 — MUST.** Une release ne peut pas être dite « prête » sur la seule base d'un build Rust : les workflows clavier, mise en page, exports, récupération et données sont vérifiés sur les OS cibles.

## 2. Jalons et dépendances

```mermaid
flowchart LR
  S0["S0 — Fiabilisation\nFountain, identité, stockage"]
  S1["S1 — Studio d'écriture\nUI FR, bible, notes, PDF"]
  S2["S2 — Dramaturge IA\ndiff, canon, série, rapports"]
  S3["S3 — Répétition / production\ntheatre-reader, mise en scène"]
  S4["S4 — Collaboration étendue\nplanning, outils externes"]
  S0 --> S1 --> S2 --> S3 --> S4
```

| Stade | Objectif utilisable | Bloqueur majeur | Livrables |
| --- | --- | --- | --- |
| **S0** | Socle ScriptCraft fiable, formats et références stables | IDs persistants, fidélité Fountain, cohérence multi-fichiers | Protocole d'ancres + tests, tests UX natifs, ADR projet |
| **S1** | **Écrire une pièce ou un scénario complet** avec bible et notes hors ligne | UX française, template théâtre, stockage, export, historique | App native installable, bible, scène, médias, profils, docs |
| **S2** | **Améliorer son histoire avec une IA contrôlée** et travailler sur un univers/une série | Contexte borné, provenance, diff, sécurité fournisseurs | Script Doctor, cartes de méthodes, continuité, analyse des dialogues, séries |
| **S3** | **Passer du texte aux répétitions et à la préparation** | Identité/versionnement partagé avec lecteurs et production | theatre-reader, voix/rôles, tagging, blocking, plans/rapports |
| **S4** | **Faire collaborer et organiser une production** | Contrôles d'accès, merge, modèles de planning | Collaboration étendue, stripboard, call sheets, intégrations |

Le stockage des événements et des couches anticipera S3/S4 sans développer dès S1 un serveur ni un système de comptes.

## 3. Backlog de référence à créer sous forme d'issues

Les identifiants ci-dessous ne sont **pas** des numéros d'issues GitHub existants. Ils constituent le premier découpage proposé pour implémenter la spec.

| Epic | Dépendance | Résultat démontrable | Stade |
| --- | --- | --- | --- |
| **E01 — Baseline desktop** | Import ScriptCraft existant | Lancer et modifier une pièce FR sur macOS et Windows, screenshots/diagnostics | S0 |
| **E02 — Identités** | E01 | Déplacer/diviser scènes, annotations suivent ou passent en ambiguïté | S0 |
| **E03 — Fountain lossless / import** | E02 | Modifications externes et Boneyard non détruits | S0 |
| **E04 — Projet local** | E02/E03 | Dossier portable, SQLite, assets, migrations, récupération crash | S0 → S1 |
| **E05 — Profils théâtre et UI FR** | E01/E04 | Actes, didascalies, rendu A4, menus FR, export comédien | S1 |
| **E06 — Bible liée au texte** | E02/E04 | Fiches personnages/lieux/alias, références et faits | S1 |
| **E07 — Notes / revue / médias** | E02/E04 | Notes sur scène et texte, images locales, réparations d'ancres | S1 |
| **E08 — UX de structure** | E05/E06 | Navigator, cartes, fiche de scène, vue chronologique simple | S1 |
| **E09 — Connecteur IA et consentement** | E04/E06 | Choisir modèle, configurer secrets, approuver contexte et réseau | S2 |
| **E10 — Proposition IA avec diff** | E02/E07/E09 | Réécriture ciblée appliquée par commande undoable | S2 |
| **E11 — Continuité, méthodes, dialogue tuner** | E06/E09 | Analyse sourcée, canon distinct des hypothèses | S2 |
| **E12 — Séries et arcs** | E06/E11 | Saison/épisodes, bible commune, temporalité | S2 |
| **E13 — Rehearsal bridge** | E05/E06 | Échange avec theatre-reader, voix multi-rôles, export comédien | S3 |
| **E14 — Mise en scène et dépouillement** | E02/E04/E07 | Cues, blocking, tags, rapports / impact | S3 |
| **E15 — Collaboration et planning** | E14 + permissions | Conflits de versions, disponibilité, plan de travail | S4 |

### Première tranche prioritaire après la spec

**Exécuter E01 → E02 → E03 → E04**, avant d'implémenter des panneaux IA ou une UI sophistiquée. Raison : une bible ou une suggestion dramaturgique n'a aucune valeur si ses liens aux scènes deviennent faux après réorganisation ou import externe.

## 4. Critères de passage des jalons

### S0 — Gate de fiabilité

- [ ] App ScriptCraft importée démarre et édite un long texte sur macOS et Windows ; touches, presse-papiers, accents, Unicode et IME vérifiés.
- [ ] Même scénario exporté/importé en Fountain sans disparition silencieuse de blocs non pris en charge ; rapport des éléments non conservés.
- [ ] Déplacement, duplication, split, merge et suppression de scènes avec ID et ancre corrects.
- [ ] Scènes similaires et édition externe → ambiguïté affichée et réparable, jamais attachement arbitraire.
- [ ] Sauvegarde atomique + reprise après crash simulé entre écriture Fountain et SQLite.
- [ ] CI `cargo test`, `cargo clippy`, format, tests de contrats et fixtures, sans régression des 96 tests du moteur importé.

### S1 — Gate « auteur autonome »

- [ ] Créer une pièce avec actes/scènes, distribution, personnages, didascalies et notes sans réseau.
- [ ] Déplacer des scènes depuis Navigator et retrouver fiches, notes, médias et liens.
- [ ] Rédiger/relire sur un clavier français ; menus et messages principaux disponibles en français.
- [ ] Export PDF théâtre A4 et scénario cinéma Letter, avec rendu testé.
- [ ] Ouvrir un simple Fountain, puis le convertir explicitement en projet enrichi.
- [ ] Restaurer un projet depuis une sauvegarde, y compris après migration de schéma.
- [ ] Installer et désinstaller sans perdre les fichiers de projet de l'utilisateur.

### S2 — Gate « écriture augmentée »

- [ ] Mode offline / sans clé API : l'éditeur et la bible restent complets.
- [ ] Demande IA sur sélection, choix explicite du modèle/contexte, résultat sourcé.
- [ ] Diff et acceptation contrôlée ; undo restaure le document et les références.
- [ ] Changement concurrent → proposition périmée et bloquée.
- [ ] Tests de prompt injection / appels outils / exfiltration réussis.
- [ ] Contrôle de continuité révèle des contradictions testées et admet les cas ambigus.
- [ ] Série avec deux épisodes et canon partagé fonctionnelle.

### S3 — Gate « répétition et préparation »

- [ ] Exporter une version comédien et démarrer la répétition des rôles depuis theatre-reader ou via contrat validé.
- [ ] Les notes de mise en scène et cues restent attachés à la version qui les a créés.
- [ ] Une nouvelle révision du scénario déclenche une liste d'impacts **non appliqués**.
- [ ] Rapports de dépouillement reproductibles depuis les tags confirmés.

### S4 — Gate « travail d'équipe »

- [ ] Permissions couvrent lecture, commentaire, édition, publication et outils automatisés.
- [ ] Édition concurrente et réconciliations testées sur annotations et bibles, pas seulement `Vec<Para>`.
- [ ] Planning ne programme pas la même ressource sur deux événements incompatibles sans alerte.
- [ ] Toutes les intégrations restent optionnelles et ne compromettent pas l'écriture hors ligne.

## 5. Niveaux de qualité non fonctionnels

**Les nombres suivants sont des objectifs initiaux à mesurer et ajuster**, non des performances déjà observées.

| Exigence | Cible proposée | Validation |
| --- | --- | --- |
| **QA-010 — Fiabilité** | Zéro perte silencieuse détectable dans tests de modifications, crash et import/export | Tests automatisés, crash injection |
| **QA-011 — Réactivité saisie** | Latence p95 de l'action clavier jusqu'à mise à jour visible inférieure à **50 ms** sur un projet de test représentatif | Mesure hors CI headless, machines de référence |
| **QA-012 — Navigation** | Aller à une scène et afficher la page en moins de **200 ms p95** sur une œuvre longue du corpus | Profilage UI, warm cache identifié |
| **QA-013 — Ouverture** | Projet test d'une pièce complète affiché en moins de **3 s** sur machine de référence SSD | Benchmark cold/warm séparés |
| **QA-014 — Résilience** | Reprise d'un état cohérent après interruption ciblée, sans corruption de l'original | Simulations d'arrêt, récupération |
| **QA-015 — Confidentialité** | **0 appel réseau** au lancement d'un projet sans intégration explicitement autorisée | Tests de trafic et mock réseau |
| **QA-016 — Sécurité** | Imports/cmd externes bornés ; aucune action shell arbitraire exposée à IA/MCP | Fuzz, tests hostiles, revue |
| **QA-017 — Portabilité** | Projet transférable entre macOS et Windows sans adaptation manuelle | Test aller-retour projet |
| **QA-018 — Formats** | Les pertes de compatibilité connues sont documentées et affichées à l'utilisateur | Corpus de référence FDX/Fountain/PDF |
| **QA-019 — Accessibilité** | Navigation complète des parcours critiques au clavier, focus visible et contraste suffisant | Revue manuelle et tests UI |

Les performances ne sont pas un critère « magique » : documenter le type de machine, la taille de projet, le profil (cold/warm), la fréquence de mesure et les écarts.

## 6. Stratégie de test

```mermaid
flowchart TB
  Domain["Unitaires Rust\nIDs, scènes, bible, faits"]
  Property["Property/fuzz\nFountain, formats, hostile input"]
  Integr["Intégration\nSQLite + fichiers + commandes + migrations"]
  UI["UI natives\nclavier, IME, navigation, screenshots"]
  Formats["Rendu\nPDF, FDX, templates théâtre"]
  AI["IA contrôlée\nfixtures, modèle mock, outils, diff"]
  Security["Sécurité\nréseau, secrets, MCP, médias"]
  Domain --> Integr
  Property --> Integr
  Integr --> UI
  Integr --> Formats
  Integr --> AI
  AI --> Security
```

**QA-020 — MUST.** Tests unitaires Rust sur le domaine sans egui. Toute commande modifiant un document dispose de tests acceptation/undo/redo/conflit.

**QA-021 — MUST.** Corpus Fountain **français / anglais / cinéma / théâtre / série**, incluant sections, notes, Boneyard, styles, scènes semblables, Unicode, documents hostiles et fichiers modifiés de l'extérieur.

**QA-022 — MUST.** Comparaison PDF écran/export : pagination, césures, dialogues multiples, scènes longues, page française A4, tableaux de distribution. Toute différence intentionnelle est documentée.

**QA-023 — MUST.** Snapshot UI sur les écrans clés et tests manuels clavier/IME sous macOS et Windows ; reproduire les bugs avec un fixture et une commande scriptable.

**QA-024 — MUST.** Tests d'IA **sans service payant** via mock déterministe ; vérifier consentement, absence de mutation sans autorisation, expiration d'un patch et traçabilité.

**QA-025 — MUST.** Contrôle de non-régression upstream à chaque mise à jour : `cargo test --workspace` ou subset documenté si dépendances OS, lint, imports/exports et commande CLI/MCP.

## 7. Definition of Done d'une issue

Une issue n'est terminée que si elle fournit :

1. Comportement défini et ID d'exigence lié à la spec.
2. API/commande/format documenté si l'issue touche le domaine.
3. Tests des cas normaux, erreurs, annulation et crash pertinents.
4. Aucun changement incompatible non justifié de format de projet ou de l'historique.
5. Permission, confidentialité et gestion d'erreur traitées si données/média/IA.
6. Documentation utilisateur et technique mise à jour si nécessaire.
7. CI verte et, pour UI / rendu, preuve visuelle ou checklist de vérification manuelle.
8. Changement de comportement explicite dans le changelog de release.

## 8. Risques majeurs et réponses

| Risque | Impact | Mesure |
| --- | --- | --- |
| Références fondées sur indices de paragraphes | Notes ou canon liés aux mauvaises scènes | E02 avant la bible |
| Sérialisation Fountain destructive | Perte de commentaires / métadonnées | E03, source patches, export averti |
| Double stockage non transactionnel | Projet corrompu après crash | Journal corrélé et récupération E04 |
| Dépendance excessive à l'amont | Merge difficile à chaque évolution | Adapter, maintenir des patches ciblés et tests |
| Compatibilité egui/craft-libs | Build cassé ou types UI doublés | Conserver egui 0.36 au départ |
| IA convaincante mais erronée | Canon incohérent et fausse certitude | Sources, statut hypothèse et validation |
| Fonctionnalités producteur trop tôt | Produit lourd et écriture secondaire | S1 centré auteur, S3/S4 ensuite |
| Licences/contenus de livres | Risque juridique | Attributions et fiches de méthode originales |
| Intégration TTS fragile / payante | Répétition indisponible | Adaptateur optionnel + cache + choix fournisseur |

## 9. Mesurer le succès produit

Les indicateurs sont locaux et opt-in ; **aucune télémétrie de contenu**.

- **Qualité de l'écriture** : capacité à produire un document complet sans intervention technique ou perte de format.
- **Confiance** : nombre d'incidents de perte / mauvais ancrage = zéro toléré.
- **Utilité IA** : taux d'acceptation volontaire des propositions (mesure seulement si l'auteur l'active), explications compréhensibles.
- **Adoption métier** : une pièce réelle passe de l'écriture à un texte comédien/répétition sans réimport destructeur.
- **Maintenabilité** : temps/effort de merge upstream, nombre de fichiers amont modifiés et taux de régression.

## 10. Remise de la spécification aux développeurs

**Ordre recommandé de tickets :** E01 validation native → E02 identités → E03 préservation Fountain → E04 projet local → E05 profil théâtre FR → E06 bible → E07 notes → E09–E11 IA.

Les choix d'algorithmes et schémas détaillés seront pris en ADR après des expériences ciblées. Cette spec est **suffisamment précise pour créer les epics, les tests et les interfaces**, sans feindre que les incertitudes du moteur d'édition sont déjà résolues.
