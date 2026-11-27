# Étude 04 — Stratégie de POC et décision de fork

> **27/11/2026 · Proposition de protocole d'évaluation, pas résultat de tests.**  
> [Index](README.md) · [Audit ScriptCraft](03-SCRIPTCRAFT.md) · [Pré-cadrage](../PRE-CADRAGE.md)

## Nouvelle hypothèse prioritaire

**Partir d'un fork/import de ScriptCraft pour l'éditeur, et développer StoryCraft comme une couche de narration et d'assistance IA au-dessus.**

Le résultat attendu n'est plus de prouver que Rust permet de créer un éditeur de scénarios : ScriptCraft en constitue déjà une implémentation. Il faut démontrer que **son architecture accepte nos extensions sans rendre le projet fragile**.

## Options retenues

| Alternative | Éditeur existant | Fountain/FDX/PDF | Complexité propre à notre projet | Décision |
| --- | --- | --- | --- | --- |
| **A — import/fork ScriptCraft** | Spécialisé scénario | Oui, à tester pour la fidélité | IDs stables, sidecars, bible, IA, théâtre | **À tester en premier** |
| B — StoryCraft + crates ScriptCraft sélectionnées | Moteur disponible, UI à réassembler | Oui | Intégration UI + maintien de deux modèles | **Repli** |
| C — craft-libs + extraction WordCraft | Moteur de traitement de texte | Scénario à développer | Beaucoup de règles métiers à recréer | **Repli ultime** |

### Décision sous forme d'arbre

```mermaid
flowchart TD
    A["Tester ScriptCraft v0.5.0 isolément"]
    B{"Éditeur utilisable, build reproductible et UX convaincante ?"}
    C["POC fork / import privé"]
    D["Tester moteur WordCraft ou extraction ciblée"]
    E{"IDs stables + Bible + retour Fountain sans perte critique ?"}
    F["Conserver ScriptCraft comme socle StoryCraft"]
    G["Étudier adaptation sans fork ou autre modèle"]
    H["Planifier l'évolution IA"]
    A --> B
    B -->|Oui| C
    B -->|Non| D
    C --> E
    E -->|Oui| F
    E -->|Non| G
    F --> H
```

## Préparation du terrain

**État des dépôts au cadrage :**

- `JulienCr/StoryCraft` : **privé**, contient pour l'instant uniquement la documentation et les captures de référence.
- `NoJuanNobody/scriptcraft` : **public**, licence MIT / Apache-2.0, code Rust et exemples.
- L'expression « fork » désigne ici **une dérivation de code**, pas nécessairement le bouton Fork de GitHub ; ce dernier conserve la visibilité publique du dépôt source, et un fork ne change pas librement de visibilité. Voir [documentation GitHub](https://docs.github.com/en/pull-requests/reference/forks).

**Approche recommandée pour garder StoryCraft privé :** essayer ScriptCraft dans un clone local indépendant, puis importer une révision identifiée **avec son historique et ses notices**, en conservant un remote `upstream`. Choisir un processus d'import compatible avec le README et les docs déjà écrits dans StoryCraft. Éviter de remplacer d'emblée le contenu du dépôt privé.

Avant tout import :

- Vérifier que les dépendances et actifs tiers sont redistribuables.
- Conserver `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`, `ATTRIBUTION.md` et les notices de polices.
- Conserver le SHA exact du code importé et les instructions de synchronisation upstream.
- Ne pas encore renommer tous les crates `scriptcraft-*` : ce refactoring multiplie les risques sans valider l'intérêt.

## Protocole de validation par étapes

### P0 — Qualité de la base telle quelle

**Action :** cloner la révision sélectionnée dans un environnement de test, conserver `Cargo.lock`.

**Commandes indicatives :**

```sh
git clone https://github.com/NoJuanNobody/scriptcraft.git
cd scriptcraft
git checkout fce1d3c57a1964742d989d6488df638fc97f089d
cargo xtask ci
cargo run --release -p scriptcraft
cargo run -p scriptcraft-ui-egui --example ui_shot
```

Le binaire `ui_shot` attend éventuellement un fichier de scénarios de test ; suivre sa documentation pour une invocation complète. **Ces commandes n'ont pas été exécutées pendant l'étude.**

**Cas d'essai réels :**

1. Scène de théâtre en **français** : accents, apostrophes, tirets et typographie.
2. Scénario cinéma : scènes INT./EXT., dialogues doubles et longues répliques.
3. Série : actes/séquences, multiples scènes, synopsis et personnages.
4. Document long : vitesse de frappe, défilement, insertion au milieu, pagination.
5. Undo/redo sur sélection multi-paragraphes, presse-papiers et fermeture non sauvegardée.
6. Export PDF comparé à l'écran ; vérification manuelle des ruptures `(MORE)` / `(CONT'D)`.
7. CLI/MCP : lire la scène, retrouver une sélection, appliquer une commande à un document de test.

**Critère d'arrêt :** si la saisie n'est pas fluide ou si le moteur nécessite une refonte fondamentale des sélections/IME, ne pas engager le fork avant d'évaluer les replis.

### P1 — Identifiants et ancres pérennes

Conserver le modèle `Script + Vec<Para>` au début, mais créer une preuve de concept pour **attacher un identifiant stable** à une scène et une annotation à une sélection.

**Tests impératifs :**

- Déplacer la scène 2 avant la scène 1 : l'identifiant et la note suivent la scène.
- Ajouter un paragraphe avant la réplique annotée : la note reste sur le bon passage.
- Modifier la réplique : l'ancre se réassocie ou devient **explicitement ambiguë**, jamais silencieusement mal placée.
- Supprimer la scène : l'annotation devient orpheline récupérable ou est supprimée après confirmation.
- Éditer le `.fountain` dans un autre éditeur et recharger : pas de doublon d'ID arbitraire.
- Annuler/refaire un déplacement et synchroniser : les IDs restent cohérents.

**Architecture à éprouver :** registre `scene_id/block_id` dans un sidecar + empreintes de source + contexte voisin. Réévaluer les ajouts de champs à `Para` en prenant en compte le diff de collaboration.

### P2 — Fountain : fidélité et sidecars

Créer un corpus minimal représentatif :

| Document | Particularité testée |
| --- | --- |
| `theatre-fr.fountain` | Titre, scènes théâtrales, personnages et accents |
| `movie-dual.fountain` | Deux dialogues simultanés et parenthèses |
| `sections-notes.fountain` | Sections, synopsis, notes `[[…]]` et boneyard `/* … */` |
| `formatting.fountain` | Gras, italique, souligné, texte centré, caractères échappés |
| `production-metadata.fountain` | Numéros de scènes, tags, variantes et fichiers sidecars |
| `external-edit.fountain` | Changement d'ordre et reformattage externe |

Mesurer séparément :

- **Round-trip sémantique** : `parse(write(parse(source)))` conserve les éléments scénaristiques.
- **Round-trip textuel** : le fichier source ne change pas sans demande explicite.
- **Persistance enrichie** : les tags, annotations, IDs et données de bible sont conservés après import/export.
- **Transparence** : un export qui exclut des propriétés l'annonce et permet une archive complète du projet.

**Piste d'étude complémentaire :** confronter [`fountain-syntax 0.1.0`](https://docs.rs/fountain-syntax/latest/fountain_syntax/) au parseur ScriptCraft, en vue de préserver la syntaxe d'origine. Ne pas présumer une interchangeabilité de leurs AST.

### P3 — La plus petite extension StoryCraft

```mermaid
sequenceDiagram
    actor Writer as Auteur
    participant UI as UI ScriptCraft
    participant S as Session/Commandes
    participant B as Bible StoryCraft
    participant AI as IA simulée

    Writer->>UI: Sélectionner dialogue
    UI->>S: Inspecter sélection et scene_id
    S-->>UI: Texte + références stables
    UI->>B: Charger le personnage et sa voix
    B-->>UI: Contexte validé
    UI->>AI: Proposer variante (fixture locale)
    AI-->>UI: Proposition structurée
    UI-->>Writer: Diff : garder / appliquer
    Writer->>UI: Appliquer
    UI->>S: Édition transactionnelle
    S-->>UI: Nouveau document + undo
```

**POC sans appel réseau :** une IA simulée renvoie une suggestion prédéfinie. Cela teste le contrat de commandes, l'intégration au modèle et l'UX diff sans confondre faisabilité technique et qualité des modèles.

### P4 — Compatibilité craft-libs

- Garder **egui 0.36** de ScriptCraft pour les premiers tests.
- Tester les crates `craft-libs` indépendantes de l'UI (`craft-atomic`, `craft-ai-core`, etc.).
- **Ne migrer vers egui 0.37 qu'après P0–P3** ; considérer cette migration comme un chantier distinct, avec benchmarks et tests visuels.
- Comparer outils natifs ScriptCraft (notes, revisions, clavier) aux équivalents `craft-libs` avant d'introduire une seconde abstraction.

## Grille d'acceptation avant décision

| Critère | Évaluation | Seuil de décision |
| --- | --- | --- |
| Build/release reproductible | `cargo xtask ci` + démarrage macOS/Windows | Obligatoire |
| Fluidité d'écriture | Scénario court et long, clavier + IME | Pas de dysfonctionnement bloquant |
| Fidélité Fountain | Corpus de P2 | Aucune perte **silencieuse** de données utilisateurs |
| IDs/annotations | Scénarios P1 | Aucune note déplacée vers une scène erronée |
| Extension en commandes | P3 | Aucune modification IA hors validation |
| Dette upstream | Diff de fork + dépendances Cargo | Modifications confinables, processus de mise à jour réaliste |
| Compatibilité licences | Notices, dépendances, polices | Obligatoire |

## Préconisation en sortie d'étude

**Go conditionnel pour une dérivation de ScriptCraft** : les preuves statiques sont suffisamment positives pour justifier un POC prioritaire. Elles sont **insuffisantes pour garantir** l'ergonomie, la stabilité d'un build ou la conservation des données.

Ne pas lancer la « spec complète » tant que P0–P3 ne sont pas passés. Une fois le POC réalisé, formaliser les décisions retenues dans des ADR séparés : modèle documentaire, format de projet, structure de bible, sécurité IA et stratégie upstream.
