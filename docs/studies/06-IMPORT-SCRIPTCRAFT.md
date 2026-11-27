# Étude 06 — Import de ScriptCraft dans StoryCraft : résultat

> **27/11/2026 — import technique accompli sur `bootstrap/scriptcraft-import` ; validation CI Linux positive, revue UX non réalisée.**
>
> [PR d'import #2](https://github.com/JulienCr/StoryCraft/pull/2) · [CI réussie](https://github.com/JulienCr/StoryCraft/actions/runs/45969708045) · [POC / lancement](../../poc/README.md)

## Résultat concret

**ScriptCraft 0.5.0 est maintenant directement modifiable** dans la branche de développement privée StoryCraft. Il ne s'agit plus d'un submodule : les crates Rust sont sous `crates/`, les applications sous `apps/`, avec les manifests Cargo et les ressources.

### Historique Git conservé

Le merge `d6b4edcd773ab019e8462848e418da9d7523645e` possède **deux parents** :

- Historique StoryCraft (pré-cadrage, screenshots, études, POC).
- Commit amont ScriptCraft `fce1d3c57a1964742d989d6488df638fc97f089d`.

Le commit `1d17377089cadfbe67440ede840b983722286b25` ajoute ensuite les sources dans notre arbre. **Aucun réécriture ni renommage systématique des crates n'a été effectué.** Il reste possible d'ajouter `https://github.com/NoJuanNobody/scriptcraft.git` comme remote amont pour retrouver son histoire et étudier les mises à jour.

```mermaid
flowchart LR
   H1["StoryCraft docs + études"] --> M["Merge des historiques"]
   H2["ScriptCraft upstream fce1d3c"] --> M
   M --> I["Source Rust importée\nCargo à la racine"]
   I --> T["101 tests CI réussis"]
   T --> N["Suite : identité stable\nBible / AI diff"]
```

### Choix de conservation et licences

- Le README du projet StoryCraft est **conservé**.
- Le README de ScriptCraft est recopié dans [`UPSTREAM-SCRIPTCRAFT.md`](../../UPSTREAM-SCRIPTCRAFT.md).
- Licences MIT et Apache 2.0, `NOTICE`, `ATTRIBUTION.md`, mentions de police OFL préservées.
- Les anciens workflows de ScriptCraft ont été rangés dans `upstream/scriptcraft/github/` ; ils ne sont **pas exécutés par défaut**.
- Les autres documents amont sont présents dans `docs/` sans effacer nos études ni nos images de référence.
- Les noms `scriptcraft-*` sont conservés pour ne pas mêler rebranding et preuve de faisabilité.

### Tests observés

La [CI d'import réussie](https://github.com/JulienCr/StoryCraft/actions/runs/45969708045) a confirmé :

| Périmètre | Tests réussis |
| --- | ---: |
| `scriptcraft-doc` | 50 |
| `scriptcraft-fountain` | 20 |
| `scriptcraft-layout` | 26 |
| `storycraft-scriptcraft-probe` | 5 |
| **Total** | **101** |

Ils valident la construction du cœur documentaire et les scénarios du POC. **Ils ne valident pas** l'application complète, l'UX, la prise en charge des accents via les polices, les performances sur un long texte, ni les tests d'interopérabilité FDX/PDF.

### Détail de l'intégration

Un premier import a échoué parce que la crate de probe est devenue implicitement incluse dans le workspace Cargo. Résolu par `[workspace]` dans son manifest. Une seconde tentative a passé tous les tests mais le jeton CI n'avait pas la permission de modifier les workflows GitHub. L'import final n'a plus touché aux workflows et a été publié avec succès.

## Décisions révisées

| Sujet | Décision actuelle |
| --- | --- |
| Base applicative | **Code ScriptCraft importé**, avant tout autre développement |
| Domaine | Commencer par `Script` / `Vec<Para>` existants, puis ajouter une couche d'identité stable et de bible |
| Crates Craft | Adopter **sélectivement** ; ne pas migrer tout de suite egui 0.36 → 0.37 |
| Fountain | Préserver explicitement les données additionnelles en sidecar ; éviter les pertes de Boneyard / tags silencieuses |
| Licences et origine | Conserver les crédits et la traçabilité amont |
| Lecture / répétition | Intégration future avec `theatre-reader`, sans réécrire son moteur |
| Workflow | PR privée en brouillon ; **pas de merge vers main** avant revue UX |

## Prochain sprint expérimental (non implémenté)

### A. Identités persistantes

Prototype d'un `SceneId` durable et d'un `BlockId` compatible avec les opérations d'édition. Maintenir les anciens index pour la position dans le document, mais les considérer comme **localisateurs transitoires**. Tests de permutation, insertion, édition, duplication et conflits externes.

### B. Premier sidecar

Modéliser une fiche personnage et des notes liées à des IDs stables, y compris sérialisation et réouverture. Conserver les données « œuvre », « mise en scène » et « production » séparément.

### C. Première suggestion IA

Une commande `scriptdoctor.propose` sur une réplique renvoie une **proposition de diff** prédéfinie ; l'application doit permettre de l'accepter/rejeter et l'annulation doit rester possible. **Aucun appel LLM nécessaire** pour ce test.

## Limites à ne pas oublier

- Le parseur Fountain actuel ne préserve pas toujours la représentation d'origine et des métadonnées avancées.
- Le modèle des scènes ne possède pas d'ID stable utilisable tel quel par une bible.
- La collaboration amont et l'édition IA simultanée nécessiteront des tests spécifiques sur l'historique et les ancres.
- Les mises à jour futures de ScriptCraft demanderont une politique de synchronisation des commits upstream.
- Code importé dans **une branche** ; pas encore fusionné avec la branche principale.

Voir [étude ScriptCraft](03-SCRIPTCRAFT.md) et [stratégie de POC](04-STRATEGIE-POC.md).


## Addendum — fusion dans `main`

La [PR #2](https://github.com/JulienCr/StoryCraft/pull/2) a été **fusionnée le 27 novembre 2026** par commit `f6043f76147d88b28f3cd03847b2b295fdd87400`. Les vérifications GitHub Actions de la branche importée étaient vertes. Le texte historique de cette étude parle de la branche avant fusion : **l'état courant est celui de `main`**.

La [spécification StoryCraft v1.0](../spec/README.md) est désormais la référence fonctionnelle et technique ; les notes de cette étude restent des constats d'import, pas un plan produit mis à jour.
