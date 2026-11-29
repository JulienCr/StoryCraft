# Architecture Decision Records (ADR)

> [Index de la spec](../spec/README.md) · [Décisions et hypothèses](../spec/07-DECISIONS.md) · [Roadmap](../../ROADMAP.md)

Un ADR fige **un** choix d'architecture à fort impact, avec ses options écartées, ses compromis et les tests qui le prouvent. La liste initiale vient de [07-DECISIONS.md §3](../spec/07-DECISIONS.md) ; ce dossier ne contient que les ADR **réellement écrits**.

## Index

| ADR | Sujet | Statut | Tâche |
| --- | --- | --- | --- |
| [ADR-001](ADR-001-document-identity.md) | Identité stable des scènes et des blocs, réconciliation | Accepté (2026-11-27) | SC-003 |
| [ADR-002](ADR-002-lossless-fountain.md) | Fountain sans perte, politique d'export | Accepté | SC-006 |
| [ADR-003](ADR-003-project-package.md) | Paquet de projet local, SQLite, sauvegarde atomique et recovery | Accepté ; amendement 1 (versions du script) Proposé, en attente de H1–H3 | SC-008a, SC-034 |
| [ADR-004](ADR-004-command-undo.md) | Annulation transversale (texte, identité, bible, notes, propositions IA) | Accepté | SC-008b |
| [ADR-005](ADR-005-ai-providers-permissions.md) | Fournisseurs IA (`claude -p`, OpenAI-compatible, API Claude), consentement, clés, permissions, pipeline de propositions | Accepté | SC-019a |

ADR-006 à ADR-008 : voir la liste de [07-DECISIONS.md](../spec/07-DECISIONS.md) ; aucun n'est commencé.

## Statuts

| Statut | Signification |
| --- | --- |
| `Proposé` | Rédigé et appuyé par une preuve ; en attente de revue explicite. N'engage pas encore le code. |
| `Accepté` | Revu et validé par un humain ; les tâches d'implémentation peuvent s'y référer. |
| `Remplacé` | Supplanté par un ADR plus récent (le lien est indiqué en tête). |
| `Rejeté` | Examiné et écarté ; conservé pour mémoire. |

Un ADR `Proposé` ne ferme pas la question `Q-xxx` correspondante dans [07-DECISIONS.md](../spec/07-DECISIONS.md) : seule son acceptation le fait.

## Gabarit

```markdown
# ADR-NNN — Titre court

- **Statut :** Proposé | Accepté | Remplacé par ADR-XXX | Rejeté
- **Date :** AAAA-MM-JJ
- **Tâche :** SC-xxx · **Questions :** Q-xxx · **Exigences :** DATA-xxx, ARCH-xxx

## Contexte
Ce qui existe (références `fichier:ligne`), ce que la spec impose.

## Problème
La question à trancher, en une ou deux phrases.

## Contraintes
Exigences normatives (IDs de la spec) et contraintes upstream.

## Options
Pour chaque option : principe, ce qu'elle garantit, ce qu'elle coûte, risques.

## Décision
Le choix, sans ambiguïté, et ce qu'il écarte.

## Conséquences
Positives, négatives, taille du diff upstream et risque de merge, dette acceptée.

## Plan de tests probants
Cas nommés, chacun relié à une exigence.

## Questions ouvertes
Ce qui reste à arbitrer ou à mesurer, et qui peut le faire.
```

## Règles

- Un ADR s'écrit **avant** le contrat irréversible qu'il décrit, et s'appuie sur un spike ou une mesure quand c'est possible (dossier `poc/`).
- Les références au code upstream citent `fichier:ligne` au commit de rédaction ; ces lignes dérivent avec les merges upstream, le commit de référence est donc indiqué.
- Un changement de décision crée un nouvel ADR qui **remplace** l'ancien ; on ne réécrit pas un ADR accepté.
- Langue : français pour le texte, anglais pour les identifiants, le code et les noms de tests.
