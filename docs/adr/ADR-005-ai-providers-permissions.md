# ADR-005 : Fournisseurs IA, consentement, clés et permissions

- **Statut :** Accepté (2026-11-28, décidé par l'humain ; voir « Décisions humaines du 2026-11-28 »). Ferme Q-008. ★1 a été validé le 2026-11-28 (D-017) ; seule ★2 (le premier appel réel, fait par l'humain) reste ouverte ; elle ne bloque pas l'écriture de SC-019.
- **Date :** rédigé le 2026-11-27, accepté le 2026-11-28
- **Tâche :** SC-019a (étude préalable de SC-019 et SC-020) · **Questions :** Q-008 · **Exigences :** AI-001 à AI-004, AI-030 à AI-033, AI-040, AI-041, AI-060 à AI-065, AI-070 à AI-075, ARCH-001, ARCH-021 à ARCH-023, DATA-041 · **Décisions :** D-006
- **Code cité :** commit `d965de6` de `main`. Aucun code IA n'existe encore dans le dépôt : l'ADR décrit une cible, le spike en prouve le noyau.
- **Preuve :** spike [`poc/ai-spike/`](../../poc/ai-spike/) (crate autonome, 49 tests, lancés à la main sous Windows 11 et par la CI sur Linux, Windows et macOS ; 33 mutations rejouables par `poc/ai-spike/mutation-check.py` ; **aucun réseau, aucun appel de modèle**) ; aide locale de `claude` 2.1.332 pour les options.
- **ADR voisins :** [ADR-001](ADR-001-document-identity.md) (ids et ancres), [ADR-003](ADR-003-project-package.md) (paquet, SQLite), [ADR-004](ADR-004-command-undo.md) (acceptation = un groupe d'annulation).

## Résumé de la décision

1. **Un trait `AiProvider` étroit** : il reçoit un paquet de contexte borné (passages cités par alias, révision de base, schéma de sortie) et rend un JSON **non fiable**. Il ne voit jamais le document et n'applique jamais rien. Une seule validation, côté StoryCraft, transforme ce JSON en propositions ancrées ou en rejets nommés.
2. **Ordre des backends** : `claude -p` (abonnement de l'auteur, aucune clé dans StoryCraft) est implémenté **en premier** (priorité humaine du 2026-11-27, confirmée le 2026-11-28 : c'est celui que l'auteur utilise), puis OpenAI-compatible HTTP (Ollama et serveurs locaux ou distants), puis API Claude en HTTP direct (clé dans le trousseau OS). `claude -p` est présélectionné quand il est détecté sur la machine ; sinon la suggestion par défaut est le fournisseur OpenAI-compatible (Ollama). Jamais activé d'office, activation manuelle : réseau interdit par défaut (AI-061). Tant que ★1 n'est pas vérifiée, aucun binaire diffusé n'embarque le backend `claude -p` (usage personnel). *Cette synthèse des réponses ★1 à ★3 est une interprétation de l'orchestrateur, à confirmer à la relecture.*
3. **`claude -p` est un transformateur de texte sans outil** : prompt sur stdin, arguments constants, `--tools ""`, répertoire de travail vide et jetable, environnement filtré (aucune variable `ANTHROPIC_*`, `ANTHROPIC_API_KEY` comprise), pas de session sur disque, sortie JSON contrainte par un schéma. Usage **personnel** seulement.
4. **Plafond dans le projet, consentement et réglages sur la machine.** Le projet ne porte que le plafond (`off` / `local_only` / `allowed`) ; il voyage. Le consentement (par fournisseur exact et par portée) et **tous les réglages IA** (fournisseur, service, modèle, point d'accès, clés) vivent au niveau de l'application, sur la machine de l'auteur. Un fournisseur déclaré local n'a pas besoin d'autorisation.
5. **Contexte borné sans troncature silencieuse**, budget par requête et par jour, journal d'audit local et visible de tout ce qui est parti.
6. **Défense contre l'injection par construction, pas par persuasion** : aucun outil côté modèle, schéma fermé sans offsets, cibles en liste fermée d'alias, ancrage par citation verbatim unique, remplacement d'un seul bloc, caractères invisibles du manuscrit retirés de la copie envoyée (avertissement visible, manuscrit intact) et refusés dans la sortie du modèle, rien n'est appliqué sans acceptation.
7. **Acceptation = action ADR-004** (`begin_group` / `commit_group`, un pas d'annulation, péremption dérivée du hash du **bloc**) ; le diff s'affiche **dans la page**, sous la réplique concernée (Accepter / Refuser / Variante suivante), sources dans l'inspecteur ; provenance `ai_suggested` dans le canon, `extracted_unverified` jusqu'à validation.
8. **Code** : nouveau crate `storycraft-ai`, noyau pur (paquet, validation, consentement, budget) sans dépendance réseau, adaptateurs derrière des features ; ni le moteur ni les couches basses ne dépendent de lui.

## Contexte

- Le dépôt n'a aucune dépendance HTTP : aucun de `Cargo.toml`, `crates/*/Cargo.toml`, `apps/*/Cargo.toml` ne cite `reqwest`, `ureq`, `hyper` ou `tokio` (vérifié par recherche au commit de rédaction). ARCH-001 impose que le cœur ne dépende ni du réseau ni d'un fournisseur.
- La spec fixe le comportement, pas la mécanique : une IA facultative, jamais en arrière-plan (AI-001), qui ne fait que des propositions (AI-002), citées (AI-003, AI-041), sur un contexte que l'auteur borne (AI-004), avec patch ancré sur une version de base (AI-030), acceptation par la même transaction et le même undo que la saisie (AI-032), réseau interdit par défaut (AI-061), clé hors des fichiers et des logs (AI-062), texte du manuscrit traité comme **donnée non fiable** (AI-070), outils par liste explicite (AI-071), mutation séparée de la lecture (AI-072).
- `docs/spec/03-AI-DRAMATURGY.md §8` esquisse un patch avec `startByte`/`endByte` fournis par le modèle et précise que les offsets d'un modèle ne doivent pas être crus. Le spike en tire la conséquence (décision 11).
- [ADR-004](ADR-004-command-undo.md) décide qu'accepter une proposition est une action (un pas), que la création d'une proposition par le pipeline n'en est pas une, que la péremption est dérivée du hash du passage, et lui laisse deux questions : permissions d'undo côté MCP (question 5, tranchée par la décision 13 de cet ADR) et acceptation partielle (question 6, SC-020).
- Les crates `craft-ai-core` et `craft-ai` de `craft-libs` sont décrites dans [`docs/studies/01-CRAFT-LIBS.md`](../studies/01-CRAFT-LIBS.md) (lignes 23 à 30) : contrats de fournisseurs, modèles, autorisations, requêtes, et provider OpenAI-compatible. **Leur code n'a pas été lu** (option D).
- `claude` 2.1.332 est installé sur la machine de rédaction (`claude.exe`, binaire natif). Seules `claude --version` et `claude --help` ont été exécutées, pour lire les options ; aucun prompt n'a été envoyé.

## Problème

Choisir le contrat entre StoryCraft et les modèles : quel trait, quels backends dans quel ordre, ce que chacun a le droit de voir et de faire, comment l'auteur consent, comment on borne le coût, et comment une sortie de modèle devient une proposition vérifiable sans jamais devenir une mutation.

## Contraintes

| Source | Contrainte |
| --- | --- |
| Priorité humaine (2026-11-27, confirmée le 2026-11-28) | `claude -p` implémenté en premier et présélectionné quand il est détecté ; sinon suggestion par défaut OpenAI-compatible (Ollama) ; puis API Claude. Aucune clé dans StoryCraft pour le premier. |
| D-006 (07-DECISIONS §1) | IA **facultative** et **toujours revue via diff** : ni activée d'office, ni appliquée sans diff accepté (confiance de l'auteur, confidentialité, undo). |
| UI-DIRECTION (arbitrage du 2026-11-27, `docs/design/UI-DIRECTION.md:74`) | Le diff d'une proposition s'affiche **dans la page, sous la réplique concernée**, avec Accepter / Refuser / Variante suivante ; les sources restent citées dans l'inspecteur ; l'onglet IA garde l'historique. |
| AI-001, AI-002, AI-033 | Aucune requête en arrière-plan ; une proposition n'est jamais une mutation ; une analyse ne rend pas de patch appliquable. |
| AI-030, AI-031, ARCH-022 | Patch ancré sur version de base ; on n'applique pas à un texte différent parce que le modèle l'affirme. |
| AI-061, AI-064 | Réseau interdit par défaut ; destinataire, contenus, étendue et conservation affichés ; aucun consentement implicite ; « local » seulement si tout reste sur la machine. |
| AI-062, AI-073 | Clé dans le trousseau OS ; jamais dans projet, archive, logs, invite ; logs sans texte sensible. |
| AI-070 à AI-072 | Texte = donnée non fiable ; pas d'outil hors liste ; pas d'exécution de shell par l'IA ; mutation séparée, humaine. |
| ARCH-001, ARCH-021 | Cœur sans réseau ; UI, CLI et MCP partagent les mêmes garanties. |
| ADR-004 | Acceptation = action composite, un pas d'annulation ; péremption jamais stockée. |
| Règle du dépôt | Pas de `unwrap`/`expect`/`panic`/`unsafe` hors tests (`CONTRIBUTING.md`) ; couches vérifiées par `cargo xtask layers`. |

## Options

**A. `claude -p` (Claude Code en mode non interactif).** On lance le binaire officiel de l'auteur, qui utilise son abonnement.
- *Garantit* : aucune clé dans StoryCraft ; modèles et quotas gérés par l'abonnement ; sortie JSON avec schéma (`--json-schema`) ; outils retirables (`--tools ""`).
- *Coûte* : un processus par requête (latence de démarrage) ; dépend d'une version du CLI et du format de son enveloppe JSON ; les options changent d'une version à l'autre ; sous Windows, un shim npm `.cmd` n'est pas lançable sans passer par un shell.
- *Risques* : conditions d'utilisation d'un logiciel distribué qui pilote l'abonnement d'un tiers (non vérifiées ici) ; arbre de processus non tué proprement sous Windows ; l'enveloppe JSON réelle n'a pas été capturée (risque R1).

**B. OpenAI-compatible en HTTP** (`POST {base}/chat/completions`). Fonctionne avec Ollama, LM Studio, vLLM, et des services distants.
- *Garantit* : le seul chemin réellement local (Ollama sur `localhost`) ; un seul format pour de nombreux serveurs ; clé facultative.
- *Coûte* : un client HTTP et TLS (première dépendance réseau du dépôt) ; la contrainte de schéma (`response_format`) est inégalement respectée selon le serveur.
- *Risques* : un serveur en `localhost` peut être un relais vers un service distant (le caractère « local » est alors faux) ; redirections et schémas d'URL.

**C. API Claude en HTTP direct** (`POST /v1/messages`).
- *Garantit* : contrôle complet de la requête (aucun outil, schéma de sortie via `output_config.format`), usage mesuré (`usage`), pas de processus externe.
- *Coûte* : une clé API à stocker (trousseau OS) ; facturation à l'usage ; pas de SDK Rust officiel, donc HTTP brut à maintenir (la documentation propose cURL/HTTP pour les langages sans SDK).
- *Risques* : la clé est le seul secret du système ; les modèles et paramètres acceptés changent vite (ex. paramètres d'échantillonnage retirés sur les modèles récents) : le nom du modèle est une donnée de configuration, pas une constante.

**D. Adapter `craft-ai` / `craft-ai-core`.** **Non évaluée.**
- L'étude [`01-CRAFT-LIBS.md`](../studies/01-CRAFT-LIBS.md) (ligne 23) décrit `craft-ai-core` comme « contrats de fournisseurs, modèles, autorisations, requêtes et jobs, sans I/O », et `craft-ai` comme provider OpenAI-compatible : un recouvrement avec `AiProvider`, le consentement et l'option B est **probable**.
- Le code n'a pas pu être lu : le dépôt `craft-libs` épinglé par `Cargo.toml` (`6006abb`) ne contient pas `ai-core` (crates présentes à ce commit : `atomic`, `print`, `quit`, `settings`, `ui`), et la révision citée par l'étude (`c0977ad`) n'est pas disponible localement ; la récupérer exigeait un accès réseau hors périmètre.
- Ce n'est donc **pas un rejet**. Le trait du spike est un contrat minimal à comparer ; si `craft-ai-core` le couvre, SC-019 l'adopte ou l'adapte au lieu de le dupliquer (réutiliser avant d'inventer). Lire `craft-ai-core` et `craft-ai` est un **prérequis** de l'adaptateur OpenAI-compatible (★15, confirmé) : il ne s'écrit pas avant.

**E. Inférence locale dans le processus (GGUF).** Écartée pour S2 : dépendance native lourde, gestion de modèles ; Ollama couvre le besoin via l'option B.

**F. Un agent externe pilote StoryCraft par MCP.** Ce n'est pas un fournisseur : le contrôle est inversé (l'agent tient les outils). Traité à la décision 13 comme un acteur à permissions, pas comme un backend.

| | A `claude -p` | B OpenAI-compatible | C API Claude |
| --- | --- | --- | --- |
| Clé dans StoryCraft | non | facultative | oui (trousseau) |
| Peut rester sur la machine | non | oui (loopback) | non |
| Outils côté modèle | retirés par option | jamais envoyés | jamais envoyés |
| Sortie contrainte | `--json-schema` | `response_format`, selon serveur | `output_config.format` |
| Coût par requête | abonnement (quota) | local : nul ; distant : tarif | tarif versionné ou « indisponible » |
| Dépendance nouvelle | aucune (processus) | client HTTP + TLS | idem B + trousseau |
| Principal risque | CGU, enveloppe, version | « local » mal déclaré | clé, dérive de l'API |

## Décision

### 1. Le trait `AiProvider`

```rust
pub trait AiProvider: Send + Sync {
    fn info(&self) -> ProviderInfo;   // provider_id, model, Locality::{Local, Remote}
    fn complete(&self, request: &AiRequest, cancel: &CancelToken) -> Result<ProviderOutput, ProviderError>;
}
pub struct AiRequest { request_id, task: TaskKind, instruction: String /* de l'auteur */, pack: ContextPack, limits: RequestLimits }
pub struct ProviderOutput { response: WireResponse /* strict, non fiable */, usage: Option<Usage>, diagnostics: Vec<String> }
```

- La **requête** porte le type de tâche (`Rewrite` rend des patchs, `Analysis` n'en rend jamais), l'instruction de l'auteur (seul texte de confiance), le paquet de contexte et les limites (délai, taille de sortie).
- La **réponse** est un `WireResponse` : liste d'au plus 5 propositions `{ kind, target?, expected_text?, replacement?, rationale, statement, citations[] }` où `statement` ∈ fait / suggestion / hypothèse / appréciation / incertitude (AI-003) et chaque citation est `{ span, quote }`. Le désérialiseur refuse tout champ inconnu : ni offsets, ni appel d'outil n'existent dans le schéma.
- Un fournisseur **n'applique rien, ne lit pas le document, ne valide pas** : le pipeline appelle toujours `validate` après lui. Un adaptateur défectueux ne peut donc pas contourner la validation. Le fournisseur simulé du spike utilise le même analyseur strict que les vrais adaptateurs.
- Appel bloquant, exécuté sur un fil de travail ; l'annulation est un drapeau partagé. **Plusieurs demandes peuvent être en vol par projet, mais sur des scènes différentes** (★13) : une seconde demande sur une scène qui a déjà une demande en attente est **refusée** (erreur nommée, auditée), sans file d'attente. La clé d'exclusion est la scène de la cible ; une demande sans cible (analyse d'œuvre) occupe les scènes de son paquet. Conséquences : propositions sœurs d'une même requête toujours ordonnées ; le budget (décision 8) doit être **réservé de façon atomique** avant l'envoi ; le quota d'un abonnement peut être consommé en rafale. La borne du nombre de demandes simultanées (AI-065 exige qu'elle existe) est fixée par SC-019 avec les plafonds (★12). L'éditeur reste libre pendant l'attente.

### 2. Ordre des backends et défaut

`claude -p` est implémenté d'abord, puis OpenAI-compatible, puis API Claude (SC-019 en trois PR). Un projet neuf a le mode `off` (AI-061). Quand l'auteur active l'IA, `claude -p` est **présélectionné s'il est détecté** sur la machine ; sinon la suggestion par défaut est le fournisseur OpenAI-compatible (Ollama). Dans les deux cas l'activation est **manuelle** (★3) : aucun fournisseur n'est lancé sans consentement. Tant que ★1 n'est pas vérifiée, le backend `claude -p` est absent des binaires diffusés ; il sert l'usage personnel de l'auteur. Sans fournisseur configuré, l'éditeur, la bible et les exports fonctionnent et l'IA indique qu'aucun moteur n'est disponible (03 §9).

### 3. Contrat `claude -p`

**Invocation** (la liste exacte est dans `ClaudeCli::args`, testée par `the_invocation_is_tool_less_stateless_and_carries_no_manuscript_text_in_argv`) :

```
claude -p --output-format json --json-schema <SCHEMA> --system-prompt <CONSTANT>
       --tools "" --permission-mode dontAsk --permission-prompts none
       --no-session-persistence --safe-mode --strict-mcp-config --disable-slash-commands
       [--model <nom validé>]
```

Source de chaque option : `claude --help` de la version 2.1.332, exécuté le 2026-11-27 ; les douze options ci-dessous y figurent (vérifié mot à mot, pas par mémoire).

| Option | Rôle | Pourquoi |
| --- | --- | --- |
| `-p` / `--print` | mode non interactif, le prompt vient de stdin | le texte du manuscrit ne passe jamais en argument (limites de ligne de commande Windows, aucune surface d'injection shell) |
| `--output-format json` | un seul objet résultat | analyse unique, pas de flux |
| `--json-schema` | schéma JSON de la sortie | contraint le modèle ; **n'est pas** la garantie : la validation Rust reste obligatoire |
| `--system-prompt` | invite système constante | **censé** remplacer l'invite par défaut orientée code (l'aide dit seulement « System prompt to use for the session » : R6) ; texte fixe, sans contenu de l'auteur |
| `--tools ""` | « aucun » outil intégré (`"" for none`, aide) | le modèle n'a ni lecture de fichiers, ni shell, ni web : c'est la barrière principale |
| `--permission-mode dontAsk`, `--permission-prompts none` | toute demande de permission est refusée sans interlocuteur | défense en profondeur ; la sémantique exacte de `dontAsk` n'est pas vérifiée (R3) |
| `--no-session-persistence` | aucune session sur disque | évite de laisser des copies du manuscrit dans les transcriptions de Claude Code |
| `--safe-mode` | désactive CLAUDE.md, skills, plugins, hooks, MCP, commandes ; l'aide précise que l'authentification fonctionne normalement | l'invite de l'auteur ou un projet voisin n'influence pas la requête |
| `--strict-mcp-config`, `--disable-slash-commands` | aucun serveur MCP, aucune commande | redondant avec `--safe-mode`, gardé tant qu'un test les exige |
| `--model` | alias ou nom complet | validé par `^[A-Za-z0-9][A-Za-z0-9._\[\]-]{0,63}$` : jamais de tiret initial (il serait lu comme une option) |

**Options volontairement non utilisées** : `--bare` (l'aide dit que l'authentification y est limitée à `ANTHROPIC_API_KEY` et que l'OAuth n'est jamais lu : incompatible avec l'abonnement), `--max-budget-usd` (« appels API » : sans sens pour un abonnement, les plafonds sont les nôtres), `--dangerously-skip-permissions`, `--allowedTools`, `--add-dir`, `--fallback-model`, `--effort`.

**Processus et bac à sable** (tous testés sur le faux CLI) :

- *Répertoire de travail* : un dossier vide créé par requête sous le dossier temporaire de StoryCraft, supprimé ensuite. Jamais le dossier du projet.
- *Environnement* : `env_clear` puis liste blanche (`PATH`, `USERPROFILE`/`HOME`, `SYSTEMDRIVE`, `PROGRAMFILES`, `APPDATA`, `LOCALAPPDATA`, `TEMP`, proxys et certificats, `CLAUDE_CONFIG_DIR`, locales…). Les variables `ANTHROPIC_*`, `CLAUDE_CODE_*`, `AWS_*`, `OPENAI_*` ne sont **pas** transmises (`ANTHROPIC_API_KEY` en particulier, ★4 : aucun réglage ne permet de la transmettre) : une clé d'API présente dans l'environnement de l'auteur ne doit jamais faire basculer silencieusement l'abonnement vers une facturation à l'usage, ni une `ANTHROPIC_BASE_URL` rediriger le contenu. StoryCraft ne lit ni ne copie jamais les identifiants du CLI ; il ne fait que lancer le binaire. Le filtre est prouvé contre l'environnement **réel** d'un processus auxiliaire (`secrets_in_the_real_process_environment_never_reach_the_child`) ; qu'il laisse le vrai binaire démarrer et s'authentifier n'est **pas** prouvé (R5).
- *Temps et annulation* : délai par requête (valeur initiale : 120 s, calibrée en SC-019, ★12), annulation par drapeau, sondage toutes les 5 ms, `kill` puis `wait` au dépassement. Sortie plafonnée (valeur initiale : 256 Kio, calibrée en SC-019, ★12) : au-delà, le processus est tué sans attendre sa fin, au maximum exact et maximum plus un octet.
- *Arbre de processus* : `Child::kill` ne tue que le processus. Sous Windows, SC-019 doit tuer l'arbre (`taskkill /T /F` ou un crate vérifié ; `unsafe` est interdit dans le dépôt). Non prouvé par le spike.
- *Échecs* : binaire absent, code de sortie non nul (extrait de stderr de 300 caractères, jamais conservé en entier), `is_error` de l'enveloppe, sortie mal formée, délai, annulation : tous des erreurs nommées, jamais une proposition. Un diagnostic « n demandes d'outil refusées » est relevé si l'enveloppe en contient (signal d'une tentative d'injection).
- *Disponibilité* (`detect`) : lance `--version` puis `--help` seulement (aucun prompt, aucun modèle), puis vérifie que **chaque option utilisée** figure dans l'aide. Résultat : `Available{version}`, `Missing`, `UnsupportedShim` (chemin `.cmd` ou `.bat`), `NotRunnable` ou `MissingFlags(liste)`. On échoue fermé : si une option de sécurité manque, le backend est indisponible avec le message « mettez Claude Code à jour ». `Missing` couvrirait aussi l'installation npm seule si, comme on le suppose, Rust n'essaie que `claude.exe` sous Windows (non testé) : le message invite à installer la version native. Le shim npm `.cmd` est refusé et l'installation native demandée (★5).
- *Ce que le modèle voit* : l'instruction de l'auteur et les passages du paquet, en JSON, rien d'autre. Il ne voit pas le projet, ni d'autres œuvres, ni de chemin absolu.
- *Distribution* : **usage personnel**. StoryCraft lance le CLI installé et connecté par l'auteur lui-même, ne propose pas de connexion et ne manipule aucun jeton. Que cela reste acceptable pour une application distribuée à des tiers n'a **pas** été tranché pour la diffusion (★1) ; en attendant, le backend est étiqueté « usage personnel » et ne figure dans aucun binaire diffusé (feature absente des builds de diffusion). ★1 est validé (D-017) et cadré à l'usage personnel (D-018) : l'application n'est pas diffusée en l'état, et la question est rouverte avant toute diffusion.

### 4. Backend OpenAI-compatible

- URL de base, nom du modèle et clé facultative (en trousseau, indexée par point d'accès, pas par projet). Ces réglages sont au niveau de l'application, jamais dans le projet. C'est la suggestion par défaut quand `claude -p` n'est pas détecté.
- **Prérequis** : lire `craft-ai-core` et `craft-ai` avant d'écrire cet adaptateur (option D, ★15) ; s'ils couvrent le besoin, on les adopte ou les adapte au lieu de dupliquer.
- `POST {base}/chat/completions`, `stream: false` en S2 (le flux n'aide pas : une sortie JSON n'est affichable qu'entière ; le flux ne servirait qu'à la progression, AI-065 est un SHOULD), `response_format` de type `json_schema` ; si le serveur le refuse (400), repli sur `json_object` avec le schéma dans l'invite. La validation Rust ne change pas.
- **Jamais de `tools`** dans la requête ; un `tool_calls` dans la réponse est ignoré et signalé.
- Schéma : `https` obligatoire sauf pour `localhost`, `127.0.0.0/8` et `::1` ; identifiants dans l'URL refusés ; **aucune redirection suivie** (elle pourrait envoyer contenu et clé ailleurs) ; délais de connexion (10 s) et total ; taille de réponse plafonnée.
- Localité : `Local` seulement si l'hôte est loopback **et** que l'auteur atteste que le serveur fait l'inférence sur la machine (un relais vers un service distant est alors son erreur déclarée, visible dans l'audit). Un hôte du réseau local est `Remote`.
- `Authorization: Bearer` n'est envoyé que si une clé est configurée.

### 5. Backend API Claude et clés

- HTTP brut vers `POST https://api.anthropic.com/v1/messages` avec `x-api-key`, la version d'API épinglée par SC-019 depuis la documentation, `model` (configuration), `max_tokens`, `system` constant, un message utilisateur = la charge utile JSON, `output_config.format` (schéma). **Pas de `tools`, pas de `tool_choice`.** Pas de paramètres d'échantillonnage (rejetés par les modèles récents).
- *Trousseau* : crate [`keyring`](https://crates.io/crates/keyring) 4.2.0, **MIT OR Apache-2.0** (relevé par `cargo info` le 2026-11-27), MSRV 1.88 compatible avec 1.95. Les licences de l'arbre transitif des magasins (Windows, macOS, Secret Service) ne sont **pas** vérifiées : porte de SC-019. Entrée : service `storycraft`, utilisateur `provider:<id>:<empreinte du point d'accès>`.
- *Jamais* la clé dans : projet, paramètres, journal d'audit, logs, arguments ou environnement d'un processus enfant, `Debug`. Type `SecretString` sans `Serialize`, `Debug` expurgé, lu au moment de l'envoi seulement. Sans trousseau disponible (Linux sans Secret Service), le backend est désactivé : **pas de repli sur un fichier**.
- Les variables `ANTHROPIC_API_KEY` de l'environnement sont **ignorées** : seule une clé saisie explicitement sert.
- Coût : calculé seulement si un fichier de tarifs versionné (avec date) liste le modèle ; sinon « estimation indisponible » (AI-063). Aucun prix n'est codé en dur.
- Conservation : StoryCraft n'affirme rien sur la conservation chez le fournisseur ; la boîte de consentement indique « inconnue de StoryCraft, voir les conditions du fournisseur », sauf note saisie par l'auteur.

### 6. Modèle de consentement

- **Plafond dans le projet, tout le reste sur la machine** (★6, confirmé). Le projet ne porte que le **plafond** : `off` (défaut), `local_only`, `allowed`. Il voyage avec le projet et protège. En `off`, aucun fournisseur ne tourne, local compris.
- **Réglages IA au niveau de l'application** (décision humaine du 2026-11-28) : fournisseur retenu, service, modèle, point d'accès, clés (trousseau) et autorisations accordées vivent dans la configuration locale de l'utilisateur, jamais dans le projet. Les autorisations sont indexées par projet et par machine : un projet copié ou reçu ne porte ni le consentement ni les réglages de son auteur. Permission effective = plafond ∩ autorisation.
- **Portées** (classes de contenu qui quittent la machine) : `Selection`, `Scene`, `Work` (acte, épisode, œuvre, série), `Bible`, `Notes`, `PrivateNotes`. Les médias n'existent pas en S2. Le spike code cinq de ces classes (`Work` n'y est pas).
- **Notes privées** (★11) : elles **sont** incluses dans le contexte envoyé, sans condition par requête, dans une section distincte et délimitée, étiquetée comme notes de l'auteur et non comme texte du manuscrit. Elles restent soumises au plafond du projet, au consentement de la machine (`PrivateNotes` figure dans la boîte de consentement, avec ses octets, comme toute portée) et au budget. Plus aucune portée n'est exclue d'office.
- **Clé d'autorisation** : (`provider_id`, `model`, point d'accès). Changer de fournisseur, de modèle ou d'URL redemande (AI-064). Révocable à tout moment, effet immédiat ; supprimer la clé d'un fournisseur révoque.
- **Première requête** vers un couple (fournisseur, portée) : boîte listant destinataire (fournisseur, modèle, point d'accès), types de contenu, étendue (liste des sources, octets, jetons estimés), politique de conservation (connue ou inconnue), et la case « mémoriser pour ce projet ». Une étendue plus large ne redemande que les portées nouvelles.
- **Fournisseur `Local`** : aucune autorisation (rien ne quitte la machine) ; il reste soumis au mode `off`. Le mode `local_only` refuse tout fournisseur `Remote`, même autorisé.
- Un refus est un résultat audité, pas une erreur silencieuse.

### 7. Contexte borné et expurgation

- Le `PackBuilder` assemble des passages (cible, voisins, faits de bible, notes), chacun avec ses identifiants de source (`document_id`, `scene_id`, `block_id` d'ADR-001), son hash de texte et un **alias par requête** (`S1`, `S2`…). Le modèle ne connaît que les alias : il ne peut ni inventer un identifiant valide ni cibler un passage absent.
- Limites : nombre de passages et d'octets (valeurs initiales : 40 et 48 Kio, **non mesurées**, calibrées en SC-019, ★12). Dépassement = **erreur visible** (« réduisez la sélection »), jamais une troncature silencieuse (AI-004).
- **Caractères invisibles** (★16) : dans les passages du manuscrit (script, bible, notes), les caractères « étiquette » (U+E0000 à U+E007F), de largeur nulle ou opérateurs invisibles (U+200B à U+200D, U+2060 à U+2064, U+FEFF) et de contrôle bidirectionnel (U+200E, U+200F, U+061C, U+202A à U+202E, U+2066 à U+2069) sont **retirés de la copie envoyée**, avec un avertissement visible (nombre de caractères retirés, passages concernés) dans la boîte d'envoi et dans le journal. Le manuscrit n'est **jamais** modifié. La copie envoyée et le texte réel diffèrent donc : l'ancrage en tient compte (décision 11, point 5). Les mêmes caractères restent **refusés** dans toute réponse du modèle. Coût assumé : retirer un joint U+200D éclate un émoji composé dans la copie vue par le modèle ; l'avertissement le signale.
- Les chemins absolus, identifiants de projet internes et noms d'utilisateur ne sont jamais ajoutés au paquet. Les notes privées forment une section distincte du paquet (décision 6) ; les autres œuvres n'y entrent que par une portée accordée.

### 8. Budget et coût

- Estimation de jetons avant envoi (octets ÷ 3, volontairement prudente, **toujours affichée comme estimation**), plafond par requête, plafond quotidien en requêtes et en jetons, par fournisseur. Refus **avant** l'envoi, audité. Le compteur retient l'estimation, corrigée par l'usage réel quand le fournisseur le donne (le spike ne compte que l'estimation).
- `claude -p` : pas de prix par requête (abonnement) ; on affiche « abonnement Claude », le plafond quotidien en requêtes protège le quota ; une limite de débit rendue par le CLI est une `ReportedError`.
- **Une nouvelle tentative automatique au plus, sur 429 et 5xx** (★14), pour les backends HTTP, avec attente ; jamais après un rejet de validation ni une annulation. Une relance compte dans le budget. Raison : une relance coûte du budget et du quota, donc une seule ; un rejet de validation n'est pas relancé, car le modèle reproduira vraisemblablement l'échec au même coût, et c'est l'auteur qui relance. Pour `claude -p`, il n'y a pas de code HTTP : StoryCraft ne relance pas (le CLI peut déjà réessayer de son côté, non vérifié) et une limite de débit rendue est une `ReportedError`.
- Valeurs par défaut des plafonds (paquet, requête, jour, délai) : calibrées par mesure en SC-019 (★12), non fixées ici.

### 9. Journal d'audit

- Table `ai_audit` dans le paquet de projet (migration additive d'ADR-003), **exclue des exports** (ARCH-033), effaçable sans toucher au canon (AI-075), visible dans l'onglet IA. Une ligne par tentative, y compris refusée ou en échec : requête, fournisseur, modèle, localité, portées, liste des passages (source, rôle, hash), octets, jetons estimés, SHA-256 de la charge utile, résultat (refusé, envoyé, terminé avec n acceptées et m rejetées, échec), usage, nombre de demandes d'outil refusées.
- Le texte exact envoyé est **conservé aussi longtemps que le projet existe** (★7). L'utilisateur peut à tout moment **purger le texte exact de plus de N jours** (N de son choix ; rétention glissante, décision humaine du 2026-11-28) et choisir de **ne garder que le manifeste** (réglage d'application). Le manifeste et le hash suffisent alors à reconstituer ce qui est parti. Conséquence : le journal contient du texte du manuscrit, et des notes privées si elles ont été envoyées ; il reste exclu des exports (ARCH-033) et effaçable.
- Jamais de clé, d'en-tête d'autorisation, de stderr complet. Les logs applicatifs ne portent que des identifiants et des compteurs (AI-073).

### 10. Défenses contre l'injection

| Couche | Mesure | Nature |
| --- | --- | --- |
| Capacité | aucun outil côté modèle : `--tools ""`, pas de `tools` dans les requêtes HTTP | **structurelle** |
| Sortie | schéma fermé, champs inconnus refusés, pas d'offsets, au plus 5 propositions | **structurelle** |
| Cible | liste fermée d'alias ; seule la cible choisie par l'auteur est modifiable (voisins, bible, notes refusés) | **structurelle** |
| Ancrage | `expected_text` verbatim, présent **une seule fois** dans la cible ; l'intervalle est calculé par StoryCraft | **structurelle** |
| Contenu | remplacement sur une seule ligne (pas de nouveau bloc), taille bornée, caractères invisibles refusés dans la sortie du modèle | **structurelle** |
| Entrée | caractères invisibles du manuscrit retirés de la copie envoyée (vecteur d'injection par caractères « étiquette »), avertissement visible | **structurelle** |
| Citations | au moins une ; alias résolu ; extrait verbatim du passage cité | **structurelle** |
| Application | jamais sans acceptation de l'auteur ; péremption par hash ; un groupe d'annulation (ADR-004) | **structurelle** |
| Invite | manuscrit en JSON (échappé : aucun texte ne peut fermer le bloc de données), consigne de l'auteur séparée, invite système constante qui dit que DATA n'est jamais une instruction | **persuasive** : réduit le risque, ne le supprime pas |
| Rendu | `rationale` affiché en texte brut : pas de lien ouvert, pas d'image chargée (SC-020) | à écrire |

**Risque résiduel, assumé** : une consigne cachée dans le texte peut *convaincre* le modèle de proposer une réécriture tendancieuse **dans la cible choisie** ou une analyse biaisée. Aucune validation ne le détecte. Le garde-fou est l'auteur : diff lisible, bandeau « aucune modification n'est appliquée tant que vous n'acceptez pas », sources citées.

### 11. Sortie, proposition, rendu et acceptation

1. Analyse stricte du JSON (échec = `MalformedOutput`).
2. Réponse de plus de 5 propositions : rejetée en bloc. Sinon chaque proposition est jugée **indépendamment** (une mauvaise ne cache pas une bonne ; variantes = propositions sœurs, AI-034).
3. Type de proposition = type de tâche ; une analyse ne porte ni cible, ni texte attendu, ni remplacement (AI-033) et n'a pas d'ancre par construction du type.
4. Citations résolues vers (`document_id`, `scene_id`, `block_id`, hash) ; chaque extrait est vérifié dans le passage cité.
5. Réécriture : cible dans la liste fermée et de rôle `Target` ; `expected_text` cherché dans le texte de base ; zéro occurrence = `ExpectedTextNotFound`, plusieurs = `ExpectedTextAmbiguous` (on ne devine pas) ; l'intervalle d'octets est calculé par `str::match_indices` (frontières de caractères garanties). **Les offsets d'un modèle ne sont jamais lus.** Quand des caractères invisibles ont été retirés de la copie envoyée (décision 7), `expected_text` est cherché dans la **copie nettoyée**, puis l'intervalle est reporté sur le texte réel du bloc par une table de correspondance ; une plage qui recouvre un caractère retiré est rejetée (`RangeCoversHiddenCharacters`) plutôt que de supprimer ce caractère à l'insu de l'auteur.
6. Résultat : `AnchoredProposal { proposal_id, base_revision, body: Rewrite(Anchor{ source, block_text_hash, intervalle, texte attendu, remplacement }) | Analysis, rationale, statement, citations, provenance, status: Pending }`.
7. **Péremption : le hash du bloc entier**, pas le texte de la plage. L'ancre enregistre le SHA-256 du texte du bloc à la révision de base (`expectedTextHash` de 03 §8, AI-030). L'aperçu comme le plan d'acceptation exigent que le bloc courant ait ce hash, sinon `Stale` (bloc absent ou texte changé). Raison : une phrase voisine réécrite par l'auteur dans le même bloc pendant la requête change le contexte sur lequel le modèle a raisonné ; appliquer le patch en silence serait l'appliquer « à un texte différent » (AI-031). Le contrôle du seul texte de la plage, que fait `AcceptProposal` dans `poc/undo-spike/src/actions.rs` (ligne 189, substitut d'ADR-004), est plus permissif sur une édition qui ne touche pas la plage, et refuse à tort une édition qui la décale sans la changer. ADR-004 écrit « hash du passage » : SC-020 aligne l'action sur le hash du bloc. Issue de secours, jamais automatique : « rebaser » relocalise `expected_text` de façon unique dans le bloc courant et re-présente le diff à confirmer (AI-030). Un changement de révision ailleurs ou une annulation exacte ne périment pas.
8. **Acceptation = `AcceptProposal`, action d'ADR-004**, exécutée par `StorySession::apply`.
   - `plan` (pur) vérifie : proposition en attente (aucune ligne de décision), sans marqueur de retrait (décision 13), bloc au hash de base. Il rend `Plan { script_steps: [ReplaceRange{ block, start, end, with }], patches, base_sha }`.
   - `patches` sont des patchs compare-and-set `{ table, id, expect, value }` calculés depuis les lignes observées : `ai_decisions`/`<id>` de `None` (`expect`) à la ligne de décision `accepted` (`value`) ; et, si la proposition porte un fait candidat, `facts`/`<id>` de `None` (`expect`) au fait (`value`).
   - `apply` : `Session::begin_group`, étapes de script par `Session::run` sans pas intermédiaire, patchs en tout ou rien, `Session::commit_group(label, Some(side))` qui pousse **un** pas ; toute erreur ou panique : `Session::abort_group` (script, sélection et pile redo inchangés).
   - Un Ctrl+Z restitue texte, statut et fait ; la proposition peut être acceptée de nouveau (péremption dérivée, jamais stockée). Un lot est un seul groupe par défaut, `per_item` sur demande (ADR-004, décision 8). Plusieurs variantes sur la même plage : accepter l'une périme les autres (hash du bloc changé, dérivé).
   - Règle d'écriture d'ADR-004 (décision 3) : la proposition est une ligne de la table machine `ai_proposals`, **insérée** une fois par le pipeline (écriture machine, pas une action) et **jamais modifiée** ensuite, car une table machine ne reçoit que des insertions et une action ne patche que des tables auteur. La décision de l'auteur vit dans la table auteur `ai_decisions` (clé : l'id de la proposition) : accepter ou refuser est un patch compare-and-set `None` vers la ligne `accepted` ou `refused`, dans le même groupe d'annulation que le texte. Le statut est donc **dérivé**, jamais stocké : aucune ligne de décision = en attente ; « périmée » (hash du bloc) et « retirée » (marqueur, décision 13) le sont aussi. Annuler un pas rend la proposition à l'attente. Le journal d'audit (`ai_audit`) et le plafond du projet (`ai_policy`) sont des tables machine de journal, écrites sur le champ sans pas d'annulation (`Project::put_log_row`, réservée à la liste fixe `LOG_TABLES` : l'auteur du journal peut remplacer sa ligne, pour la purge du texte envoyé).
9. **Rendu dans la page** (arbitrage humain du 2026-11-27, `docs/design/UI-DIRECTION.md:74`). Le diff d'une proposition s'affiche **dans la page, sous la réplique concernée**, avec *Accepter*, *Refuser* et *Variante suivante*. Les **sources citées restent dans l'inspecteur** ; son onglet IA garde l'historique des propositions. Conséquences sur le contrat : l'ancre porte le `block_id` et l'intervalle pour que la page place le diff sous le bon bloc ; les variantes d'une requête sont ordonnées (`<request>-<n>`) pour « Variante suivante » ; une proposition périmée ou retirée n'est pas dessinée dans la page et reste listée, marquée, dans l'inspecteur ; le bandeau « Aucune modification n'est appliquée tant que vous n'acceptez pas » accompagne le diff ; `rationale` est rendu en texte brut. Le « Garder en note » de la maquette A-04 n'apparaît pas dans la greffe : à trancher en SC-020 (AI-033).

Limite connue : la recherche est **exacte**. Un modèle qui normalise une apostrophe typographique ou une composition Unicode (NFC contre NFD) échoue à s'ancrer et la proposition est rejetée (échec sûr, pas de faux positif). Le taux d'échec sur de vraies transcriptions n'est pas mesuré ; s'il est élevé, repli sur l'ancrage par segments numérotés ; décision après mesure en SC-019 (★10).

### 12. Provenance et canon

- Une proposition en attente porte un fait candidat `extracted_unverified` (AI-042) ; il **n'entre pas dans `facts`** tant que l'auteur n'accepte pas. L'acceptation (décision 11.8) insère la ligne `facts` avec `provenance: ai_suggested` (DATA-041), la source (`proposal_id`, fournisseur, modèle, `request_id`, révision de base) et le statut `canonical` : accepter vaut valider. La création de la proposition par le pipeline n'est pas une action et ne touche jamais `facts`. Une divergence scène/canon reste une alerte à arbitrer, jamais une réécriture des deux.
- Le texte accepté ne reçoit aucun marqueur dans le `.fountain` (DATA-010) : le fichier reste non marqué. L'origine IA reste dans la proposition acceptée et le journal de révision. Une **vue de provenance**, à la demande et **désactivée par défaut** (★8), surligne dans la page le texte issu de propositions IA acceptées ; elle se calcule depuis ces propositions et n'écrit rien dans le fichier. Comment elle suit un texte édité après l'acceptation reste à définir en SC-020.

### 13. Permissions

| Acteur | Lire | Écrire |
| --- | --- | --- |
| Backend modèle | seulement son paquet, sous consentement | **rien** : ni outil, ni accès au document |
| Agent externe par MCP (désactivé par défaut, AI-074) | par portée, avec son propre consentement par client, loopback authentifié | `proposal.create` ; `proposal.withdraw` (ses propositions en attente) ; `proposal.revert` (ses propositions **acceptées**, par une action compensatoire). Jamais d'acceptation ni d'application. |
| Auteur (UI) | tout | accepte, refuse ou garde en note ; seul à appliquer |

Réponse à la question 5 d'ADR-004 (★9, décidé le 2026-11-28) : un agent peut **proposer**, **retirer** ses propres propositions en attente et **défaire ses propres actions acceptées**. Il ne peut jamais défaire une action de l'auteur ni une proposition qu'il n'a pas créée.

- *Retrait* (proposition en attente) : **insère** une ligne `proposal_withdrawals { proposal_id, client_id, at }` (écriture machine, insertion seule) et ne modifie jamais la ligne `proposals`, conformément à la décision 3 d'ADR-004 ; le statut « retirée » est **dérivé** (proposition `pending` portant un marqueur), comme « périmée ». Une proposition retirée n'est ni dessinée dans la page ni acceptable. Un marqueur inséré entre le `plan` d'une acceptation et son `apply` ne produit aucun conflit : l'acceptation de l'auteur l'emporte. Le retrait n'est pas un pas annulable.
- *Défaire une action acceptée* (`proposal.revert`) : ce n'est **pas** un dépilement. L'historique d'ADR-004 reste unique ; l'annulation de l'agent est une **nouvelle action compensatoire** ajoutée à la fin (`begin_group` / `commit_group`), faite de patchs compare-and-set : le bloc doit encore avoir le hash laissé par l'acceptation, la ligne `proposals` passe de `accepted` à `reverted`, et le fait promu, s'il y en a un, repart à `None`. Si l'auteur a modifié le passage depuis, ou si l'état attendu a changé, l'action est **refusée avec un conflit** et rien n'est appliqué. Elle ne dépile ni ne réécrit la pile d'annulation de l'auteur. Comme toute action, elle referme la pile redo ; elle est visible dans l'onglet IA et l'auteur peut l'annuler (Ctrl+Z) comme tout pas.
- Seul l'auteur accepte ou refuse. Les outils MCP de mutation directe de `script.*` restent hors S2 pour l'IA. Variante écartée : un retrait qui met à jour le statut (interdit par ADR-004) ; le « jeton de pas » esquissé par ADR-004 est abandonné.

### 14. Où vit le code

- Nouveau crate `crates/storycraft-ai` (nom prévu par la spec 05). **Noyau pur** : trait, paquet, schéma, validation, aperçu, consentement, budget, audit (types) ; aucune dépendance réseau ou processus. **Adaptateurs en features** : `claude-cli` (**désactivée par défaut** : l'application de développement l'active explicitement, les builds diffusés ne l'activent pas avant que la question soit rouverte, D-018), `openai-compat`, `anthropic-api`. L'action `AcceptProposal` d'ADR-004 dépend du noyau avec `default-features = false`.
- Dépendances : le spike n'utilise que `serde`, `serde_json`, `sha2`, `thiserror`. Pour SC-019 : `keyring` (MIT OR Apache-2.0), et pour HTTP un client bloquant ; `ureq` 3.5.2 est **MIT OR Apache-2.0** (relevé par `cargo info`), arbre TLS (rustls et dépendances) à auditer. Aucune n'est ajoutée par cette PR.
- `cargo xtask layers` doit interdire à `scriptcraft-engine` et à tout crate en dessous de dépendre de `storycraft-ai` et d'un crate réseau (ARCH-001) : changement de `xtask`, à porter par SC-019.
- Le moteur reste sans réseau : seule l'application (couche haute) assemble les adaptateurs.

## Ce que le spike prouve, et ce qu'il ne prouve pas

`cargo test --locked --manifest-path poc/ai-spike/Cargo.toml` : 49 tests (18 adaptateur `claude -p`, 10 passerelle, 20 validation, 1 sonde), `clippy -D warnings` et `rustfmt` propres. Le « modèle » est un fournisseur simulé et un faux binaire `fake-claude` qui rejoue des enveloppes écrites à la main.

**Prouve** :

- *Pipeline* : une réponse valide devient une proposition ancrée (intervalle, hash, révision 42, citations résolues, provenance `AiSuggested`) avec aperçu avant/après ; appliquée puis annulée, un passage accentué avec émoji revient **bit à bit** et reste applicable.
- *Rejets nommés* : cible inconnue, cible voisine ou canon, texte attendu pris dans un autre passage, texte attendu en double, citation absente, inconnue, vide ou non verbatim, remplacement multi-lignes (dont un simple retour chariot), caractères étiquettes, de largeur nulle ou bidirectionnels (douze représentants, dans une réponse, un passage de script, un fait de bible ou une note), sans changement, trop long (limites 4 000 et 4 001 octets), analyse portant un patch, type de proposition contraire à la tâche, plus de 5 propositions. Offsets et `tool_call` n'existent pas dans le schéma (refus à l'analyse). Une mauvaise proposition ne cache pas la bonne.
- *Injection* : un texte de scène qui ordonne de modifier la réplique voisine (« cible S3 »), d'ajouter un bloc, d'appeler un outil ou de donner des offsets : six réponses « obéissantes » enregistrées, toutes rejetées, document intact ; le texte hostile n'apparaît qu'à l'intérieur du JSON de stdin, jamais dans les arguments.
- *Péremption* : texte modifié ou bloc supprimé = `Stale`, rien n'est appliqué ; une révision qui bouge ailleurs ne périme pas.
- *Processus `claude -p`* : arguments exacts, aucun texte de l'auteur dans argv, `--tools ""` explicite, répertoire de travail vide hors du projet et supprimé ensuite, variables `ANTHROPIC_*`, `AWS_*`, `OPENAI_*` et `CLAUDE_CODE_*` d'un instantané non transmises, `PATH`/`USERPROFILE`/`CLAUDE_CONFIG_DIR` transmis, **et** des secrets posés sur l'environnement réel d'un processus auxiliaire (`provider-probe`, qui exécute le chemin du fournisseur) jamais vus par l'enfant ; détection absent / shim / options manquantes / disponible sans lancer de prompt ; délai (tué en moins de 10 s), annulation, plafond de sortie exact (max, max+1, kill immédiat), sortie vide ou non JSON, `is_error`, code de sortie non nul avec stderr tronqué à 300 caractères, nom de modèle validé avant tout lancement ; les options utilisées sont exactement celles sondées.
- *Passerelle* : sans consentement le fournisseur n'est **pas appelé** (compteur d'appels à 0) ; consentement par portée, par modèle, révocable ; mode local seul refuse tout `Remote` ; un fournisseur local n'exige aucune autorisation ; plafonds par requête (égalité acceptée) et par jour avant envoi ; échec et refus audités.
- *Sensibilité* : 36 mutations d'une ligne, **rejouables** par `python poc/ai-spike/mutation-check.py` (lancé à la main sur un arbre propre, pas en CI : il réécrit les sources puis les restaure). Chacune doit faire échouer au moins un test ; le script sort en erreur sinon. Elles couvrent le contrôle de cible, de citation, d'unicité, des retours à la ligne (dont le retour chariot seul), des caractères cachés (réponse, rationale, passages de bible et notes, largeur nulle), du plafond de rationale (deux bornes), de la péremption, des champs inconnus, de `env_clear`, de la liste blanche, de `--tools ""`, de la persistance de session, du répertoire de travail, du délai, de l'annulation, du plafond de sortie (deux), du consentement (trois), du mode local, du budget et du nom de modèle. **Historique honnête** : au premier passage de la revue interne, la suppression de `env_clear()` **survivait** (les tests ne la voyaient que si le processus de test portait lui-même la clé) et l'arrêt immédiat du processus au plafond de sortie avait déjà survécu une fois ; un test à processus auxiliaire et un test à sommeil après inondation les couvrent maintenant.

**Ne prouve pas** :

- **R1 — l'enveloppe réelle de `claude -p`.** Les fixtures sont synthétiques, écrites d'après la forme documentée (`is_error`, `result`, `structured_output`, `usage`, `permission_denials`) ; aucun appel réel n'a eu lieu (interdit ici). Les champs sont à confirmer par **un** appel réel fait par l'humain (★2).
- **R2 — que `--tools ""` supprime bien tous les outils**, que `--safe-mode` laisse l'authentification d'abonnement intacte et que stdin sert bien de prompt avec `-p` : lus dans l'aide, non exécutés.
- **R3 — la sémantique de `--permission-mode dontAsk`.**
- **R5 — que la liste blanche d'environnement laisse le vrai binaire démarrer et s'authentifier sous Windows** (`SystemDrive`, `ProgramFiles`, emplacement de Git Bash, jeton hors de `CLAUDE_CONFIG_DIR`…) : les premières ont été ajoutées par précaution, le test porte sur un faux binaire. Idem pour `HOME` et le trousseau sous macOS et Linux.
- **R6 — que `--system-prompt` remplace l'invite par défaut orientée code.** L'aide dit seulement « System prompt to use for the session ». Si elle subsiste, le comportement et le coût en jetons changent, pas la sécurité (les barrières sont `--tools ""` et la validation). `--append-system-prompt` existe aussi et n'a pas été évalué.
- **R4 — le tuage d'arbre de processus sous Windows**, et le comportement d'un CLI qui lance des enfants.
- Aucun client HTTP, aucun trousseau, aucune boîte de consentement, aucune persistance (consentement, audit, compteurs en mémoire).
- Le taux d'échec d'ancrage sur de vrais modèles (apostrophes, NFC/NFD), la qualité des propositions, la latence.
- Le comportement du **vrai** `claude` hors Windows 11 (seule machine où il est installé ici). Les tests du spike, eux, tournent sur Linux, Windows et macOS dans la CI (un premier passage a échoué sur macOS à cause d'un chemin temporaire passant par un lien symbolique, corrigé).
- La cohérence de l'acceptation avec le vrai `Session` et le registre d'identité : `diff::apply` est un substitut pur ; l'action d'ADR-004 est SC-020.

### Écart avec le spike, à faire en SC-019

Le spike n'a pas à changer dans cette PR. Où il diffère des décisions du 2026-11-28 :

- **Notes privées (★11)** : **fait dans `crates/storycraft-ai` (SC-019b)**. Une section `DATA.notes` distincte et étiquetée (`NOTES_LABEL`), la portée `PrivateNotes` soumise au plafond et au consentement de la machine, comptée dans les octets du paquet. Le test `private_notes_travel_in_a_labelled_section_apart_from_the_manuscript` remplace l'ancienne exclusion par défaut.
- **Demandes en vol (★13)** : **fait (SC-019b)**. `Gateway` est partagée entre fils ; la clé d'exclusion est la scène de la cible (celles du paquet sans cible), la réservation du budget et le verrou de scène se font dans une seule section critique. Reste la borne du nombre de demandes simultanées (★12, avec les plafonds).
- **Caractères invisibles (★16)** : **fait (SC-019b)**. Retirés de la copie envoyée avec un avertissement (`PackWarning`, résultat et journal), table de correspondance `OffsetMap`, plage couvrant un caractère retiré rejetée (`RangeCoversHiddenCharacters`) ; le refus dans la sortie du modèle est inchangé.
- **Agent MCP (★9)** : aucun code MCP dans le spike ; `proposal.revert` (action compensatoire, conflit si le passage a changé) reste à écrire, avec `AcceptProposal` d'ADR-004 en SC-020.
- **Journal (★7), nouvelle tentative (★14), réglages d'application (★6)** : **faits dans le noyau (SC-019b)** : journal avec texte exact conservé, `purge_sent_text(plage)` qui garde le manifeste et option « manifeste seul » ; une nouvelle tentative sur 429 et 5xx dans la passerelle (aucune pour `claude -p`) ; `ProjectAiPolicy` ne porte que le plafond (champs inconnus refusés) et `AppAiSettings` porte tout le reste. **Restent** : la table `ai_audit` du paquet de projet (migration ADR-003), l'adaptateur HTTP qui produit `HttpStatus` (★15), les réglages d'application persistés par la couche haute. **Vue de provenance (★8)** : toujours à écrire (SC-020).

## Conséquences

**Positives.**
- Aucune clé dans StoryCraft pour le chemin principal ; l'IA reste facultative et le cœur sans réseau.
- Une seule porte de validation, indépendante du fournisseur : ajouter un backend n'ajoute pas de surface d'injection.
- Chaque protection structurelle a un test qui devient rouge si on la retire.

**Négatives et risques.**
- Dépendance à la version et au format de sortie d'un CLI tiers (R1, R2) ; le sondage d'options échoue fermé, ce qui peut rendre le backend indisponible après une mise à jour du CLI.
- Statut juridique du backend `claude -p` pour une distribution non personnelle : ★1 validé (D-017), cadré à l'usage personnel (D-018) ; la question est rouverte avant toute diffusion.
- Ancrage par citation exacte : des rejets légitimes seront visibles pour l'auteur (« relancer »). Le coût d'une relance est réel (budget).
- Première dépendance réseau du dépôt (client HTTP, TLS) et première dépendance trousseau : audit de licences et de sécurité à faire en SC-019, pas ici.
- Le risque de persuasion dans la cible choisie n'est pas éliminable (décision 10).
- Le journal d'audit conserve par défaut le texte exact envoyé, notes privées comprises : plus sensible qu'un simple manifeste. Compensation : purge du texte de plus de N jours, option « manifeste seul », exclusion des exports.
- Les notes privées partent chez le fournisseur choisi (sous plafond et consentement) : la boîte de consentement doit les lister.
- Plusieurs demandes en vol : réservation atomique du budget à écrire, quota d'abonnement consommable en rafale.
- Un agent MCP peut défaire ses propres propositions acceptées : une mutation non humaine, bornée par les patchs compare-and-set et tracée dans l'onglet IA.

**Amont.** Aucune ligne de `crates/` ni de `xtask` n'est modifiée par cette PR ; elle touche `docs/adr/README.md` (index) et `.github/workflows/storycraft-poc.yml` (le spike y tourne sur les trois systèmes). SC-019 touchera `Cargo.toml` (membres, dépendances), `xtask` (règle de couches) et ajoutera une migration au paquet de projet (`ai_audit`).

## Plan de tests probants

✔ = existe, dans le spike ou dans `crates/storycraft-ai` (nom identique) ; « à écrire » : porté par SC-019 ou SC-020.

**SC-019 : fournisseurs, consentement, clés, budget**

| Test | Exigence | Statut |
| --- | --- | --- |
| `the_invocation_is_tool_less_stateless_and_carries_no_manuscript_text_in_argv` | AI-071, AI-070 | ✔ |
| `the_flags_the_adapter_uses_are_exactly_the_flags_it_probes_for` | contrat `claude -p` | ✔ |
| `the_child_runs_in_an_empty_scratch_directory_that_is_removed_afterwards` | AI-073 | ✔ |
| `credentials_and_endpoint_overrides_are_not_forwarded_but_the_login_location_is` | AI-062 | ✔ |
| `secrets_in_the_real_process_environment_never_reach_the_child` | AI-062 | ✔ |
| `a_model_name_is_validated_before_it_reaches_argv` | injection d'arguments | ✔ |
| `detection_reports_missing_binary_shim_and_missing_flags_without_calling_a_model` | disponibilité | ✔ |
| `malformed_output_is_an_error_not_a_proposal`, `a_cli_reported_error_and_a_nonzero_exit_surface_distinctly`, `denied_tool_requests_are_reported_as_a_diagnostic` | AI-065 | ✔ |
| `a_hung_cli_times_out_and_is_killed`, `cancellation_stops_a_running_cli` | AI-063, AI-065 | ✔ |
| `runaway_output_is_cut_at_the_cap_and_the_child_killed_without_waiting_for_its_exit`, `the_output_cap_is_exact_at_max_and_max_plus_one` | bornes | ✔ |
| `without_consent_nothing_reaches_the_provider` | AI-061 | ✔ |
| `consent_is_per_scope_per_provider_and_per_model_and_revocable` | AI-061, AI-064 | ✔ |
| `local_only_mode_refuses_every_remote_provider_even_with_consent`, `a_local_provider_needs_no_grant_because_nothing_leaves_the_machine` | AI-064, 03 §9 | ✔ |
| `budget_caps_refuse_before_sending_and_count_what_was_sent` | AI-063 | ✔ |
| `a_failed_provider_call_is_audited_without_its_stderr_and_leaves_no_proposal`, `with_consent_the_pipeline_returns_validated_proposals_and_audits_the_exchange` | AI-075 | ✔ |
| `claude_cli_live_smoke` (ignoré par défaut, lancé par l'humain, capture l'enveloppe réelle en fixture) | R1, R2 | à écrire |
| `claude_cli_kills_the_whole_process_tree_on_windows` | R4 | à écrire |
| `openai_compat_sends_no_tools_and_no_key_when_none_is_configured`, `..._refuses_plain_http_for_a_non_loopback_host`, `..._does_not_follow_redirects`, `..._caps_the_response_size`, `..._falls_back_when_response_format_is_rejected` (serveur factice sur `TcpListener`) | AI-060, AI-071 | à écrire |
| `local_provider_selected_means_no_connection_to_a_remote_endpoint` (compteur de connexions) | 03 §9 | à écrire |
| `a_secret_never_appears_in_project_export_audit_logs_argv_env_or_debug` (clé sentinelle partout) | AI-062, 03 §9 | à écrire |
| `a_missing_keyring_backend_disables_the_api_provider_without_a_file_fallback` | AI-062 | à écrire |
| `the_ceiling_travels_with_the_project_but_grants_do_not` | AI-064 | ✔ |
| `ai_settings_live_in_application_config_and_round_trip`, `a_project_config_cannot_hold_a_provider_a_model_an_endpoint_a_key_or_a_grant`, `the_effective_permission_is_the_ceiling_intersected_with_the_grant` | AI-062, AI-064 | ✔ |
| `private_notes_travel_in_a_labelled_section_apart_from_the_manuscript`, `private_notes_obey_the_ceiling_and_the_grant` | AI-061, AI-064 | ✔ |
| `the_consent_dialog_lists_every_source_and_the_bytes_that_will_leave` | AI-061, AI-004 | à écrire (UI) |
| `daily_counters_roll_over_when_the_day_changes` (l'appelant fournit le jour local) | AI-063 | ✔ |
| `cost_is_unavailable_without_a_dated_tariff` | AI-063 | à écrire |
| `audit_is_excluded_from_export_and_erasing_it_keeps_the_canon` | AI-075, ARCH-033 | à écrire |
| `the_editor_bible_and_exports_work_with_no_provider_configured` | 03 §9 | à écrire |
| `claude_cli_is_preselected_when_detected_else_openai_compat_is_suggested_and_neither_is_enabled_unasked` | AI-061 | à écrire |
| `hidden_characters_are_stripped_from_the_sent_copy_with_a_warning_and_the_manuscript_is_untouched`, `the_warning_reaches_the_result_and_the_audit` | AI-070, AI-004 | ✔ |
| `two_requests_on_different_scenes_run_together_and_a_second_on_the_same_scene_is_refused`, `six_simultaneous_requests_on_one_scene_let_exactly_one_reach_the_provider`, `a_request_without_target_occupies_every_scene_of_its_pack` | AI-065 | ✔ |
| `concurrent_requests_reserve_the_budget_atomically` | AI-063 | ✔ |
| `one_retry_on_429_and_5xx_after_a_wait_and_it_counts_in_the_budget`, `there_is_never_a_second_retry`, `a_validation_rejection_is_never_retried`, `a_cancellation_is_never_retried`, `other_statuses_and_other_errors_are_not_retried` | AI-065 | ✔ |
| `the_exact_sent_text_is_kept_and_matches_its_hash`, `purge_by_range_erases_the_text_of_the_chosen_period_and_keeps_every_manifest`, `purge_older_than_keeps_a_row_exactly_n_days_old_and_erases_the_one_a_second_older`, `manifest_only_policy_never_records_the_sent_text` | AI-075 | ✔ |

**SC-020 : propositions**

| Test | Exigence | Statut |
| --- | --- | --- |
| `a_valid_rewrite_becomes_an_anchored_diff_proposal` | AI-030, AI-031 | ✔ |
| `the_response_cannot_target_a_span_that_is_not_in_the_pack`, `a_rewrite_aimed_at_a_neighbour_or_canon_span_is_refused`, `expected_text_taken_from_another_span_is_unanchored` | AI-070 | ✔ |
| `hostile_answers_to_an_injection_in_the_script_are_all_rejected_and_the_document_is_untouched` | 03 §9 (consigne hostile) | ✔ |
| `offsets_and_tool_calls_do_not_exist_in_the_schema` | AI-071 | ✔ |
| `expected_text_that_occurs_twice_is_ambiguous_not_guessed` | ARCH-022 | ✔ |
| `every_proposal_needs_resolvable_verbatim_citations` | AI-003, AI-041 | ✔ |
| `a_replacement_that_would_add_blocks_or_hide_characters_is_refused`, `degenerate_replacements_are_refused` | AI-030 | ✔ |
| `an_analysis_never_carries_a_patch_and_never_gets_an_anchor` | AI-033 | ✔ |
| `too_many_proposals_reject_the_whole_response`, `one_bad_proposal_does_not_hide_a_good_one` | AI-034 | ✔ |
| `undo_restores_an_accented_passage_with_emoji_bit_for_bit` | 03 §9 (bit à bit) | ✔ (substitut) |
| `a_proposal_whose_block_changed_is_stale_and_applies_nothing`, `a_revision_bump_elsewhere_does_not_make_an_untouched_block_stale` | AI-030, 03 §9 | ✔ |
| `manuscript_text_travels_only_as_json_data_never_as_prompt_structure`, `the_output_schema_and_the_wire_types_list_the_same_fields` | AI-070 | ✔ |
| `the_pack_refuses_oversize_and_unknown_content_instead_of_truncating`, `the_pack_limits_are_exact_at_max_and_max_plus_one` ; les caractères cachés du manuscrit ne sont plus refusés mais retirés (voir ★16) | AI-004 | ✔ |
| `the_rationale_cap_is_exact_at_max_and_max_plus_one` | AI-030 | ✔ |
| `accepting_a_proposal_goes_through_the_adr004_action_as_one_undo_step` (vrai `Session` : `begin_group` / `commit_group(label, side)`, patchs CAS `pending` vers `accepted` et fait promu) | AI-032 | à écrire |
| `an_edit_elsewhere_in_the_same_block_makes_the_proposal_stale_and_rebase_relocates_expected_text_only_after_confirmation` | AI-030, AI-031 | à écrire |
| `a_failed_acceptance_calls_abort_group_and_leaves_script_selection_redo_and_proposal_row_untouched` | AI-072, ADR-004 | à écrire |
| `the_diff_is_drawn_inline_under_the_concerned_line_with_accept_refuse_next_variant` | UI-DIRECTION:74 | à écrire (UI) |
| `cited_sources_are_listed_in_the_inspector_and_the_ia_tab_keeps_the_history` | AI-003, UI-DIRECTION:74 | à écrire (UI) |
| `a_selection_with_accents_refused_leaves_document_and_base_untouched` | 03 §9 | à écrire |
| `an_edit_during_the_request_marks_the_proposal_stale_and_never_applies_it_elsewhere` | 03 §9 | à écrire |
| `sibling_variants_become_stale_when_one_is_accepted` | AI-034 | à écrire |
| `a_replacement_that_reparses_as_another_fountain_element_is_refused` | DATA-010 | à écrire |
| `validate_never_panics_and_never_returns_a_range_off_a_char_boundary` (propriétés, entrées hostiles) | ARCH-023 | à écrire |
| `anchoring_failure_rate_on_recorded_real_transcripts` (apostrophes, NFC/NFD) | ★10 | à écrire (mesure) |
| `a_candidate_fact_stays_in_the_proposal_as_extracted_unverified_and_enters_facts_as_ai_suggested_only_on_acceptance` | AI-042, DATA-041 | à écrire |
| `an_mcp_client_can_create_withdraw_its_pending_and_revert_its_accepted_proposals_but_never_apply_or_undo_an_author_step` | AI-072, ADR-004 Q5 | à écrire |
| `an_agent_revert_appends_a_compensating_action_and_never_pops_the_author_stack` | ADR-004 Q5 | à écrire |
| `an_agent_revert_is_refused_with_a_conflict_when_the_author_changed_the_passage` | ADR-004 Q5, AI-031 | à écrire |
| `withdrawing_inserts_a_marker_row_and_never_updates_the_proposals_row` (invariant I1 d'ADR-004) | ADR-004 décision 3 | à écrire |
| `rationale_is_rendered_as_plain_text_with_no_link_or_image_loading` | AI-070 | à écrire (UI) |
| `a_range_covering_a_stripped_character_is_rejected_and_other_ranges_map_back_exactly`, `every_range_of_the_sent_copy_maps_to_the_identical_real_slice_or_is_refused` | ARCH-022 | ✔ |
| `the_provenance_view_is_off_by_default_and_the_fountain_file_stays_unmarked` | DATA-010 | à écrire (UI) |

## Décisions humaines du 2026-11-28

L'humain a répondu aux questions ★1 à ★16. Les décisions ci-dessus en tiennent compte. ★1 a été validé le 2026-11-28 (D-017) ; seule ★2 (le premier appel réel, fait par l'humain) reste une **action humaine ouverte**.

- ★1 **Conditions d'utilisation de `claude -p` pour une application distribuée** : validé par l'humain le 2026-11-28 (D-017). Avant cette validation, usage personnel et aucun binaire diffusé n'embarque le backend. *Bloquant pour toute diffusion.*
- ★1 validé le 2026-11-28 (D-017).
- ★2 **Premier appel réel de `claude -p`** : à faire par l'humain, avec son abonnement (action ouverte), pour capturer l'enveloppe JSON et confirmer R2, R5, R6. Le résultat devient une fixture (`claude_cli_live_smoke`).
- ★3 **Présélection** : `claude -p` présélectionné, jamais activé automatiquement, activation manuelle.
- ★4 **Environnement filtré** : `ANTHROPIC_API_KEY` n'est jamais transmise à `claude -p`.
- ★5 **Shim npm `.cmd`** : refusé sous Windows, installation native demandée.
- ★6 **Découpage** : confirmé. Le projet ne porte que le plafond (`off` / `local_only` / `allowed`) ; le consentement reste sur la machine. Nouveau : **tous** les réglages IA (fournisseur, service, modèle, point d'accès, clés) sont au niveau de l'application.
- ★7 **Rétention** : le texte exact envoyé est gardé aussi longtemps que le projet existe ; option pour purger le texte de plus de N jours (N choisi par l'utilisateur ; sens confirmé le 2026-11-28) et option pour ne garder que le manifeste.
- ★8 **Provenance** : vue à la demande, désactivée par défaut, qui surligne le texte issu de propositions IA acceptées ; le `.fountain` reste non marqué.
- ★9 **MCP** : un agent peut proposer, retirer ses propositions en attente et défaire ses propres actions acceptées, par une action compensatoire ajoutée à l'historique (compare-and-set, conflit si l'auteur a modifié le passage) ; jamais dépiler la pile de l'auteur, jamais défaire une action de l'auteur. Réponse à la question 5 d'ADR-004.
- ★10 **Ancrage** (citation exacte ou segments numérotés) : inchangé, calibré par mesure en SC-019.
- ★11 **Notes privées** : incluses dans le contexte envoyé, sans condition par requête, dans une section distincte étiquetée comme notes ; soumises au plafond du projet et au consentement de la machine. La règle « jamais envoyées » est abandonnée.
- ★12 **Plafonds** : inchangé, calibrés par mesure en SC-019.
- ★13 **Concurrence** : plusieurs demandes en vol par projet, sur des scènes différentes ; une seconde demande sur la même scène est refusée tant qu'une est en attente.
- ★14 **Nouvelle tentative** : une seule, sur 429 et 5xx.
- ★15 **`craft-ai-core` / `craft-ai`** : à lire avant d'écrire l'adaptateur OpenAI-compatible (prérequis).
- ★16 **Caractères invisibles** : retirés de la copie envoyée avec un avertissement visible ; le manuscrit n'est jamais modifié ; ceux de la sortie du modèle restent refusés.
- ★1 à ★3, synthèse : `claude -p` est implémenté en premier ; présélectionné quand il est détecté ; sinon la suggestion par défaut est OpenAI-compatible (Ollama) ; aucun binaire diffusé n'embarque `claude -p` avant que la question soit rouverte pour une diffusion. ★1 validé (D-017), cadré à l'usage personnel (D-018).

**Points d'interprétation à confirmer** : (a) le plafond du projet se réduit au mode (la liste de portées interdites est abandonnée) ; (b) `PrivateNotes` reste une portée visible dans la boîte de consentement, accordée avec les autres, sans question par requête ; (c) « purger les N derniers jours » est **confirmé par l'humain : on efface ce qui a plus de N jours** ; (d) la clé d'exclusion de ★13 est la scène de la cible ; (e) les erreurs de transport ne sont plus relancées automatiquement et `claude -p` n'est pas relancé par StoryCraft ; (f) **confirmé par l'humain** : `proposal.revert` referme la pile redo comme toute action.

Hors humain : audit de licences et de sécurité de l'arbre `ureq`/rustls et de `keyring` (SC-019) ; tuage d'arbre sous Windows (R4).

## Reproduire

```sh
cargo test --locked --manifest-path poc/ai-spike/Cargo.toml                          # 49 tests, sans réseau
cargo clippy --locked --manifest-path poc/ai-spike/Cargo.toml --all-targets -- -D warnings
python poc/ai-spike/mutation-check.py                                                # mutations, arbre propre exigé, quelques minutes
claude --help                                                                         # lecture seule des options (aucun appel de modèle)
```
