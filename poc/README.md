# POC StoryCraft — base ScriptCraft importée

> **Résultat au 27 novembre 2026 :** le code ScriptCraft a été importé avec son historique et **fusionné dans `main`** via la PR #2. Les tests ont réussi dans [GitHub Actions](https://github.com/JulienCr/StoryCraft/actions/runs/45969708045). Le fonctionnement de l'interface desktop reste à vérifier manuellement.

## Reproduire

```sh
git clone git@github.com:JulienCr/StoryCraft.git
cd StoryCraft

# Launch the imported application (still branded ScriptCraft)
cargo run --release -p scriptcraft

# Upstream domain tests (96 passed in GitHub Actions)
cargo test --locked -p scriptcraft-doc -p scriptcraft-fountain -p scriptcraft-layout

# StoryCraft feasibility tests (5 passed)
cargo test --locked --manifest-path poc/scriptcraft-probe/Cargo.toml
```

**Prérequis :** Rust >= 1.95 ; macOS, Windows ou Linux. Le test automatisé a été effectué sur Linux uniquement.

## Ce qui a été importé

- `crates/`, `apps/`, `xtask/` et `Cargo.toml` / `Cargo.lock` de ScriptCraft version 0.5.0 ;
- les ressources, polices, notices et droits afférents ;
- la documentation upstream `docs/`, en conservant les documents StoryCraft ;
- [`UPSTREAM-SCRIPTCRAFT.md`](../UPSTREAM-SCRIPTCRAFT.md), pour garder le README d'origine ;
- l'historique de commit upstream `fce1d3c57a1964742d989d6488df638fc97f089d`.

Les workflows GitHub d'origine ont été rangés sous `upstream/scriptcraft/github/` pour éviter leur exécution automatique dans le dépôt privé.

## Nos expérimentations

| Test | Résultat en CI | Portée |
| --- | --- | --- |
| `loads_french_fountain_and_layout` | OK | Parsing français / pagination d'un petit scénario |
| `semantic_roundtrip` | OK | Structure des scènes et réplique conservées |
| `fountain_source_is_not_byte_for_byte_preserved` | OK | Met en évidence une perte contrôlée de commentaire Boneyard |
| `prototype_scene_anchors_follow_reordering` | OK | Un mapping exact suit deux scènes déplacées |
| `ambiguous_or_modified_scenes_do_not_rebind_silently` | OK | Refus d'ancrage en cas d'ambiguïté ou de modification |

**Important :** le rapprochement par signature exacte est volontairement **trop strict pour la production**. Nous devons développer une stratégie pérenne d'IDs, d'ancres et d'historique des modifications.

## Prochaine preuve de concept

1. Ajouter un `SceneId` stable et une fiche personnage stockée en sidecar.
2. Tester modification, scission, fusion, déplacement et suppression de scènes.
3. Ajouter un panneau de bible, puis une suggestion IA simulée affichée en diff.
4. Valider le tout sur des textes français plus longs et des documents réels.

Le premier bootstrap avec submodule est conservé sur la branche `poc/scriptcraft-foundation`, mais **n'est pas la branche de développement recommandée** : poursuivre depuis `main`.

Voir [le journal de l'import](../docs/studies/06-IMPORT-SCRIPTCRAFT.md).


La [spécification de référence StoryCraft](../docs/spec/README.md) définit les travaux à venir et les critères de qualité.
