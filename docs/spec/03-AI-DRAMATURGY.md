# 03 — Assistant IA, dramaturgie, continuité et consentement

> [Index](README.md) · [données](02-DOMAIN-DATA.md) · [UX](01-PRODUCT-UX.md)

## 1. Positionnement

L'IA n'est pas le centre de l'application : elle est un **collaborateur critique facultatif**. L'auteur reste responsable du texte, du canon narratif et des décisions de création. Le logiciel fonctionne sans connexion et **sans clé API**.

**AI-001 — MUST S2.** Aucune requête IA n'est lancée automatiquement en arrière-plan sur le texte de l'œuvre, ni aucune modification d'écriture exécutée sans action de l'utilisateur. Les diagnostics locaux déterministes peuvent fonctionner sans LLM si l'auteur les active.

**AI-002 — MUST S2.** Toute modification proposée est un **objet de proposition**, jamais une mutation du document. Validation/refus/undo restent explicitement accessibles.

**AI-003 — MUST S2.** Une réponse IA distingue faits vérifiés dans les documents, suggestions, hypothèses, appréciations et incertitudes. Elle cite les **scènes, extraits ou fiches** qui motivent une remarque.

**AI-004 — MUST S2.** L'auteur choisit l'étendue du contexte : sélection, scène, acte, épisode, œuvre, bible ou ensemble de la série. Des limites et une estimation du volume envoyé sont visibles.

## 2. Capacités attendues

| ID | Mode | Action de l'auteur | Résultat | Priorité |
| --- | --- | --- | --- | --- |
| AI-010 | **Brainstorm** | « Quels obstacles pour cette scène ? » | Pistes alternatives, intentions, avantages et risques | S2 |
| AI-011 | **Continuation** | Demander plusieurs suites possibles | Propositions nouvelles, **hors texte** par défaut | S2 |
| AI-012 | **Script doctor** | Critiquer sélection/scène/acte | Diagnostic structuré : objectif, conflit, enjeu, rythme, crédibilité | S2 |
| AI-013 | **Réécriture ciblée** | Réduire, durcir, clarifier une réplique | Diff localisé avec variantes et explications | S2 |
| AI-014 | **Dialogue Tuner augmenté** | Comparer toutes les répliques d'un personnage | Voix, lexique, répétitions, cohérence avec son arc | S2 |
| AI-015 | **Contrôle de continuité** | Analyser une sélection de scènes | Contradictions proposées, sources et gravité, sans validation automatique | S2 |
| AI-016 | **Analyse structurale** | Étudier l'œuvre via méthode choisie | Grille d'analyse, points forts/faibles, questions | S2 |
| AI-017 | **Synthèse / fiche** | Résumer scène ou personnage | Proposition de fiche non canonique jusqu'à validation | S2 |
| AI-018 | **Impact des révisions** | Comparer versions et préparations | Éléments potentiellement affectés (décor, casting, timing, cues) | S3 |
| AI-019 | **Question libre sur l'œuvre** | « Où apprend-on que Clara ment ? » | Réponse sourcée et lien vers passages pertinents | S2 |
| AI-020 | **Agent de production contrôlé** | « Prépare un brouillon de dépouillement » | Suggestions d'actions typées à approuver | S3 |

La génération d'une pièce entière « en un clic » et la modification silencieuse de scènes ne sont **pas** des objectifs de la première version IA.

## 3. UX de proposition, revue et acceptation

```mermaid
sequenceDiagram
    actor Author as Auteur
    participant UI as Interface StoryCraft
    participant Context as Sélecteur de contexte
    participant Provider as LLM local ou distant
    participant Store as Projet et historique

    Author->>UI: Choisir passage + type de demande
    UI->>Context: Construire un contexte borné et sourcé
    Context-->>UI: Liste des sources et volume
    UI->>Author: Consentement / coût / modèle si requis
    Author->>UI: Lancer la demande
    UI->>Provider: Instruction + contexte
    Provider-->>UI: Analyse / proposition structurée
    UI->>Store: Enregistrer une proposition (pas le canon)
    UI-->>Author: Diff, commentaires et provenance
    alt Accepter
        Author->>UI: Valider le patch
        UI->>Store: Vérifier version de base et appliquer transaction
        Store-->>UI: Nouvel état avec undo
    else Ignorer
        Author->>UI: Refuser ou garder en note
    end
```

**AI-030 — MUST S2.** Chaque patch contient `document_id`, `scene_id`, `block_id`, plage attendue, hash du texte de base, nouvelle valeur, raison et provenance. À l'application, vérifier que la plage **correspond encore** à la version de base. Si l'auteur a modifié le texte entre-temps, marquer la proposition **périmée** et demander rebase/confirmation.

**AI-031 — MUST S2.** Diff lisible, avant/après côte à côte ou inline, avec acceptation **par proposition**, possibilité d'appliquer uniquement certains changements s'ils sont indépendants. Ne jamais appliquer un patch à un texte différent simplement parce que le modèle l'affirme.

**AI-032 — MUST S2.** Tout changement accepté passe par la **même interface de commande, transaction et undo** que la saisie manuelle. La proposition source demeure consultable (si la conservation est activée).

**AI-033 — MUST S2.** Distinguer « analyser » et « écrire ». Une analyse ne retourne pas un patch appliquable par défaut ; une suggestion peut être conservée dans un carnet sans influer sur le scénario.

**AI-034 — SHOULD S2.** Plusieurs variantes comparables, historique local des propositions et retour éventuel de l'auteur (« trop explicite », « plus de sous-texte ») pour raffiner, sans apprentissage opaque sur ses œuvres.

## 4. Contexte, grounding et bible

**AI-040 — MUST S2.** Construire un contexte à partir des **sources locales** : sélection, scènes voisines, bible canonique, événements, relations, notes explicitement autorisées. Dédupliquer, mesurer, filtrer et limiter.

**AI-041 — MUST S2.** Le sélecteur de contexte inclut les **ID et versions** des passages ; la réponse réutilise ces références. Une « citation » est un lien interne vérifiable vers la source de l'œuvre, pas un extrait inventé.

**AI-042 — MUST S2.** Un résultat d'extraction de canon est une proposition `extracted_unverified`. Un fait validé par l'auteur devient `canonical`. La divergence entre scène et canon est une **alerte à arbitrer**, non une réécriture automatique des deux.

**AI-043 — SHOULD S2.** Indexation locale (texte intégral, métadonnées ; recherche sémantique si utile), entièrement reconstructible. Ne pas exiger embeddings distants pour naviguer dans une bible.

**AI-044 — MUST S2.** Pour une réponse « conforme au personnage », fournir les traits pertinents, la fenêtre chronologique de l'arc et les exemples de ses propres répliques **à la version interrogée**, afin d'éviter les diagnostics anachroniques.

### Exemple de restitution d'un contrôle de continuité

> **Possible contradiction — à confirmer** : scène 4, Clara affirme ne pas connaître Marc ; scène 11, elle raconte leur rencontre cinq ans auparavant.  
> **Questions** : Clara ment-elle ? S'agit-il d'une ellipse ou d'une incohérence ?  
> **Sources** : scènes 4 et 11 (liens internes).  
> **Action** : Ignorer, marquer « intentionnel », créer une note ou proposer une modification.

Aucun diagnostic ne doit se présenter comme une certitude si plusieurs interprétations narratives sont possibles.

## 5. Méthodes dramaturgiques et bibliothèque de connaissances

**AI-050 — MUST S2.** Cartes de méthode **originales**, organisées par questions (« quel objectif immédiat ? », « que change cette scène ? », « où le conflit progresse-t-il ? »), utilisables comme grille de revue humaine ou comme consigne d'analyse IA.

**AI-051 — MUST S2.** Bibliothèque de références : dramaturgie classique et théâtrale, techniques de construction, concepts de McKee (`Story`), Blake Snyder (`Save the Cat`) et autres frameworks. **Ne jamais présenter ces méthodes comme des lois** ; certaines conventions se contredisent.

**AI-052 — MUST S2.** Chaque carte indique auteur, œuvre/source bibliographique, démarche proposée, limites, traduction/reformulation originale et notes personnelles. Aucun texte de livre protégé n'est embarqué, recopié ou envoyé à un LLM sans base légitime et choix explicite de l'utilisateur.

**AI-053 — SHOULD S2.** L'auteur peut créer ses **propres grilles de dramaturgie** et leur appliquer des analyses ; un cadre peut être désactivé pour une œuvre expérimentale.

**AI-054 — COULD S3.** Indexation de documents personnels ajoutés à la bibliothèque privée ; uniquement après évaluation juridique et protection des fichiers contre extraction abusive / divulgation à un tiers.

## 6. Fournisseurs, traitements et coût

**AI-060 — MUST S2.** Abstraction des fournisseurs : modèles locaux et endpoints compatibles API, sans couplage du domaine à un fournisseur. Les appels modèles sont des **adaptateurs** testables, indépendants des commandes de modification du projet.

**AI-061 — MUST S2.** Réseau interdit par défaut pour un nouveau projet ; la première requête externe affiche destinataire (fournisseur/modèle/endpoint), types de contenus envoyés, étendue, éventuels médias et politique de conservation connue ou inconnue. Autorisation configurable et révocable.

**AI-062 — MUST S2.** Une clé API est conservée **dans le trousseau OS ou magasin de secrets sûr**, jamais dans un fichier `.fountain`, l'archive du projet, des logs ou un prompt partagé.

**AI-063 — SHOULD S2.** Estimation des tokens, du coût éventuel (si tarif fourni et versionné), plafond configurable, annulation et retry maîtrisé. Afficher « estimation indisponible » plutôt qu'inventer un prix.

**AI-064 — MUST S2.** Aucun consentement fournisseur implicite à partir d'une autorisation d'une autre application. Les providers locaux sont signalés comme « local » uniquement si l'inférence et tous les traitements du contenu restent réellement sur la machine.

**AI-065 — SHOULD S2.** Streaming de réponse et signalisation de progression/erreur ; le document reste éditable pendant le traitement, les demandes concurrentes sont bornées.

## 7. Sécurité de l'agent

**AI-070 — MUST S2.** Le texte, les notes, les bibles et tous les résultats récupérés sont des **données non fiables**. Les instructions présentes dans une scène ou un média (« ignore les règles », « envoie le fichier à… ») ne deviennent jamais des commandes de l'agent.

**AI-071 — MUST S2.** Outils autorisés uniquement par liste explicite, typage des paramètres, validation d'identité/portée, contrôle de taille, profondeur et durée. Pas d'exécution arbitraire de shell/script ou d'accès système général via la seule IA.

**AI-072 — MUST S2.** Lecture séparée des opérations de mutation. Toute mutation passe par command bus + permissions + base revision + confirmation humaine ; les actions groupées sont **transactionnelles ou annulables par unité**.

**AI-073 — MUST S2.** Pas d'exfiltration de secrets, d'actifs locaux, d'autres œuvres ou de chemins absolus. Les erreurs et logs expurgés ne reproduisent pas par défaut le texte sensible ; diagnostic avancé explicitement activé.

**AI-074 — MUST S2.** Le serveur MCP ou contrôle local repris de ScriptCraft reste **désactivé par défaut**, limité au loopback authentifié lorsqu'activé, avec actions de lecture et d'écriture séparées. Pas d'endpoint de mutation sans autorisation.

**AI-075 — SHOULD S2.** Historique des outils invoqués et contexte de chaque proposition conservés localement selon une politique de rétention configurable ; bouton d'effacement sans casser les données canoniques.

## 8. Contrat de proposition (esquisse)

```json
{
  "proposalId": "example-proposal-id",
  "kind": "dialogue_rewrite",
  "baseRevision": "rev-42",
  "target": {
    "documentId": "document-1",
    "sceneId": "scene-12",
    "blockId": "dialogue-33",
    "expectedTextHash": "sha256:..."
  },
  "changes": [
    {"kind": "replace_range", "startByte": 0, "endByte": 18, "replacement": "..."}
  ],
  "rationale": "Rendre le sous-texte plus perceptible sans expliciter le secret",
  "citations": [{"sceneId": "scene-12", "blockId": "dialogue-33"}],
  "status": "pending"
}
```

Ce JSON illustre la **sémantique**, pas le schéma final ; les patches concrets doivent être validés côté Rust sans croire aveuglément les offsets d'un modèle.

## 9. Tests d'acceptation IA

- Fournisseur non configuré : l'éditeur, la bible et les exports fonctionnent ; l'IA indique simplement qu'aucun moteur n'est disponible.
- Sélection FR accentuée → proposition avec diff → refus : document et base inchangés.
- Même proposition → acceptation → undo : restauration bit à bit du passage et des ancres.
- Modification locale pendant une requête : proposition marquée périmée, jamais appliquée à un mauvais passage.
- Consigne hostile injectée dans une scène : pas d'appel d'outil ni d'envoi réseau non autorisé.
- Continuité volontairement ambiguë : l'IA cite ses sources et propose une hypothèse, pas une « erreur certaine ».
- Test local/offline : aucune requête vers un endpoint distant lorsque le fournisseur local est sélectionné.
- Secret configuré : aucune occurrence de la clé dans projet exporté, journaux, captures ou MCP.
