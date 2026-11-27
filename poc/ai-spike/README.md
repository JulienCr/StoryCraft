# poc/ai-spike — preuve de l'ADR-005

Crate autonome (son propre `[workspace]` et son `Cargo.lock`), hors de l'espace de travail racine. **Aucun réseau, aucun appel de modèle** : le seul processus lancé est `fake-claude`, un binaire de test qui rejoue des scénarios.

```sh
cargo test --locked --manifest-path poc/ai-spike/Cargo.toml
cargo clippy --locked --manifest-path poc/ai-spike/Cargo.toml --all-targets -- -D warnings
```

| Module | Rôle |
| --- | --- |
| `provider` | Le trait `AiProvider`, la requête bornée, les erreurs, l'annulation |
| `pack` | Paquet de contexte : alias `S1..Sn`, rôle, portée de consentement, limites sans troncature |
| `prompt` | Charge utile stdin (JSON), invite système constante, schéma de sortie |
| `wire` | Réponse du modèle, stricte (`deny_unknown_fields`), sans offsets ni appels d'outil |
| `proposal` | Validation : réponse non fiable vers propositions ancrées, ou rejets nommés |
| `diff` | Aperçu, péremption dérivée du hash, application et annulation exacte |
| `gateway` | Mode local seul, consentement, budget, journal d'audit, puis validation |
| `claude_cli` | Adaptateur `claude -p` : détection, arguments, environnement, processus borné |
| `sim` | Fournisseur simulé |
| `bin/fake_claude` | Faux CLI : `--version`, `--help`, scénarios (sortie enregistrée, sommeil, inondation, code de sortie) |
| `bin/provider_probe` | Assistant de test : exécute le chemin du fournisseur dans un processus dont l'environnement réel contient des secrets |

`mutation-check.py` rejoue des mutations d'une ligne et vérifie que chacune fait échouer un test (à la main, arbre propre, pas en CI).

Les enveloppes de `tests/fixtures/` sont **synthétiques** : écrites d'après la forme documentée du JSON de `claude -p`, pas capturées lors d'un appel réel (voir ADR-005, risque R1).
