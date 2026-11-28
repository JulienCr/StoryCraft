# ADR-004 : Annulation transversale (texte, identité, bible, notes, propositions IA)

- **Statut :** Accepté (2026-11-27, orchestrateur)
- **Date :** 2026-11-27
- **Tâche :** SC-008b · **Questions :** Q-004 · **Exigences :** UX-014, ARCH-010, ARCH-012, ARCH-021, AI-032, AI-072, DATA-003, DATA-007, DATA-021, DATA-024, DATA-025, DATA-031, QA-010, QA-020
- **Code cité :** commit `f5dc34b` de `main` (`fichier:ligne` dérivent avec les merges upstream).
- **Preuve :** spike [`poc/undo-spike/`](../../poc/undo-spike/) (crate autonome, 27 tests, Windows 11 seulement) et patch validé [`poc/undo-spike/upstream/engine-undo-groups.patch`](../../poc/undo-spike/upstream/engine-undo-groups.patch).
- **ADR voisins :** [ADR-001](ADR-001-document-identity.md) (identité, accepté), [ADR-002](ADR-002-lossless-fountain.md) (Fountain sans perte), [ADR-003](ADR-003-project-package.md) (paquet de projet, §16 « exigences sur ADR-004 »).

## Contexte

Ce que le code importé fait aujourd'hui (ScriptCraft 0.5.0, `crates/engine/src/session.rs`) :

- L'historique est une pile d'**instantanés complets de `Script`** (`Snapshot { script, sel, label }`, `:38`), plafonnée à `UNDO_LIMIT = 500` (`:15`). `Session::run` clone le script avant toute commande mutante et pousse l'ancien état si le script a changé (`:293-320`). La frappe consécutive est un seul pas (`typing_open`, `:279-282`) ; toute autre commande, même sans effet (un déplacement de curseur), referme la série.
- `undo` et `redo` échangent le script courant avec l'instantané (`:242-258`). La commande `edit.undo` appelle `Session::undo` (`cmd/edit.rs:36`), et la dictée appelle `edit.undo` par `run` (`cmd/speech.rs:177`) : il n'existe aucun chemin d'annulation à contourner, tout passe par ces deux méthodes.
- Deux primitives de regroupement existent, `squash_history(from)` et `rollback_history(from)` (`:223`, `:233`), **`pub(crate)`** et fondées sur des **indices dans la pile**. Seule la dictée les utilise (`cmd/speech.rs:136-148`).
- `replace_script` vide les deux piles (`:128`). `rebase_history` réécrit tous les instantanés pour la collaboration (`:204`).
- Rien dans l'amont ne sait qu'un projet a d'autres supports que le script : pas de bible, pas de notes, pas de base.

Ce que la spec impose : UX-014 (undo cohérent pour frappe, déplacement de scènes, **changements de bible** et **acceptation d'une proposition IA**), AI-032 (une proposition acceptée passe par la même transaction et le même undo que la saisie), AI-072 (actions groupées transactionnelles ou annulables par unité), DATA-007 (renommer un personnage : aperçu des occurrences, fusions réversibles), DATA-025 (suppression de scène récupérable), QA-020 (toute commande qui modifie un document a ses tests acceptation, undo, redo, conflit). Q-004 est provisoire : « commandes avec patch compensatoire ; tester scénario + bible dans la même action ».

Ce que les ADR voisins fixent déjà :

- **ADR-001 (accepté)** : l'identité vivante voyage dans `Para` (`id`), donc dans chaque instantané. Le registre (tombstones, événements) est tenu par StoryCraft, **ajout seul**, et suit le script par un observateur appelé depuis `Session::run`. « Rien à synchroniser avec l'historique d'annulation. » Après `undo`, les ids qui reviennent sont revivés si l'empreinte est identique. La collaboration est refusée sur un projet enrichi (S1).
- **ADR-003 §16 (accepté)** : l'unité de durabilité est le **checkpoint de sauvegarde**, pas la commande ; l'historique d'undo n'est pas persisté. Tout effet base qui doit être cohérent avec une version du texte est un **patch sérialisable idempotent**, appliqué dans la transaction B gardée par `revision = base`. Défaire au-delà d'une sauvegarde produit une **nouvelle révision**. Une commande sur **deux documents** n'est pas atomique avec ce protocole. Aucune commande ne s'exécute avant que `recover` ait rendu la main.
- **ADR-002** : l'enregistrement est un patch minimal du source d'origine ; un texte identique à l'octet près n'est pas réécrit (ADR-003 X9 : la révision et les identités avancent quand même).

## Problème

Une intention de l'auteur touche plusieurs supports, et l'auteur attend **un** Ctrl+Z qui les défait tous, exactement, dans l'ordre chronologique de ses gestes, y compris au milieu de la frappe.

| Intention | Script | Identité | Bible, notes, propositions |
| --- | --- | --- | --- |
| Renommer un personnage (DATA-007) | cues et mentions dans N scènes | aucune | nom et alias de la fiche ; ancres des notes posées dans les paragraphes touchés |
| Accepter une proposition IA (AI-032) | remplacement d'une plage | aucune | fait canon promu ; statut de la proposition `pending` → `accepted` |
| Supprimer une scène (DATA-025) | paragraphes retirés | tombstones des blocs | fiche de scène retirée ; notes ancrées devenues orphelines (DATA-024) |

Trois difficultés, dans l'ordre où le spike les a rencontrées :

1. **Les supports annexes ont des écrivains qui ne sont pas sur la pile.** Le pipeline IA ajoute des propositions pendant que l'auteur écrit ; un import d'asset ajoute un média. Restaurer un instantané des stores à l'annulation effacerait ces ajouts.
2. **L'atomicité.** Un échec au milieu d'une action (étape de script, patch refusé, panique) ne doit laisser aucun support à moitié modifié, ni le script, ni la pile.
3. **La durabilité n'est pas celle de la pile.** Après une sauvegarde, défaire une action doit produire une révision nouvelle cohérente, sans réécrire la précédente (ADR-003 §16).

## Contraintes

| Source | Contrainte |
| --- | --- |
| UX-014, QA-011 | Un seul historique chronologique ; la frappe reste fluide (p95 < 50 ms) : le chemin de frappe ne paie rien pour l'annulation transversale. |
| DATA-003 | Aucune référence rattachée en silence ; une annulation restaure des liens exacts, pas des liens « à peu près ». |
| ARCH-003, D-012, D-013 | Diff upstream minimal, visible à la compilation, additif. |
| ARCH-012, ADR-003 §16 | Checkpoint par document ; effets base = patchs idempotents appliqués par la transaction B ; pas de commande avant `recover`. |
| ADR-001 | Registre ajout seul, jamais annulé ; revive à l'annulation ; collaboration refusée sur projet enrichi. |
| AI-072, ARCH-021 | UI, CLI et MCP partagent les mêmes garanties d'undo ; un lot d'actions est transactionnel ou annulable par unité. |
| Mémoire | Le plafond amont (500 pas × script entier) ne doit pas être multiplié par la taille de la bible. |

## Options

Quatre options, plus une variante de la troisième. « Amont » compte les lignes de `crates/engine` à modifier.

**1. Étendre le modèle d'instantanés.** Chaque `Snapshot` porte aussi une copie des stores (bible, notes, propositions). Undo = tout restaurer.
- *Garantit* : exactitude triviale, aucune logique de compensation.
- *Coûte* : la mémoire croît avec la **taille des stores**, pas avec ce que l'action a touché (500 copies d'une bible). Surtout : l'instantané **efface les ajouts des écrivains hors pile** (propositions IA arrivées entre-temps, médias importés). Un undo qui supprime une proposition que l'IA vient de produire est une perte silencieuse (DATA-003, QA-010).
- *Amont* : ≈ 20 lignes (`Snapshot`, `undo`, `redo`, `run`, `squash`, `rollback`).

**2. Journal de commandes avec patch compensatoire pour tout, script compris.** Remplacer les instantanés amont par un journal de commandes inversibles.
- *Garantit* : un seul modèle, mémoire minimale.
- *Coûte* : il faut un inverse exact pour une centaine de commandes mutantes (ADR-001 en compte ≈ 100, dont une vingtaine structurelles), et chaque commande amont future. C'est refaire l'historique amont : fusions upstream douloureuses, risque de régression sur la frappe (QA-020). **Écartée** : aucune exigence de la spec n'impose cette réécriture.

**3. Transaction composite enveloppant la commande et les patchs des stores comme un seul pas.** Deux réalisations :
- **3a. Pile parallèle côté StoryCraft**, alignée sur celle de `Session` (une entrée par pas amont), le serveur d'actions routant `edit.undo`. Zéro ligne amont, mais l'alignement par index est exactement le piège que l'amont n'évite pas lui-même : **mesuré** sur le vrai moteur, une dictée prend 4 pas d'annulation au lieu de 1 quand l'historique est plein, parce que `squash_history` lit une longueur que l'élagage fait stagner ([issue #37](https://github.com/JulienCr/StoryCraft/issues/37) ; preuve rejouable : `poc/undo-spike/tests/upstream_issue_37.rs`). Une pile parallèle hériterait du même défaut à chaque élagage, `replace_script` ou `rebase_history` qu'elle ne verrait pas.
- **3b. Un seul pas porte les patchs** : voir l'option 4, qui en est la forme retenue.

**4. Hybride : instantanés pour le script (amont conservé), patchs pour les stores StoryCraft, dans la même entrée.** Chaque pas de la pile amont peut porter un **effet latéral** : une paire de patchs `{ forward, inverse }`. Les actions composites sont des groupes : un seul pas, tout ou rien.
- *Garantit* : un historique unique et chronologique ; exactitude (inverse dérivé des lignes observées) ; mémoire proportionnelle aux lignes touchées ; les ajouts hors pile survivent ; aucun chemin d'annulation à contourner (le pas porte son effet).
- *Coûte* : ≈ 95 lignes amont ajoutées et 6 retirées, additives (mesuré par `git apply --numstat`, § Conséquences) ; une discipline sur les écrivains (règle d'appartenance des tables, § Décision 3) ; une garde sur les lignes modifiées ailleurs (conflit d'undo).

| | 1 Instantanés | 2 Journal total | 3a Pile parallèle | **4 Hybride** |
| --- | --- | --- | --- | --- |
| Un seul historique chronologique | oui | oui | non (deux, à aligner) | **oui** |
| Poids d'un pas | taille des stores | lignes touchées | lignes touchées | **lignes touchées** (1 761 octets pour un renommage, contre 1,79 Mo de stores : mesuré) |
| Ajouts hors pile conservés | **non** | oui | oui | **oui** |
| Amont | ≈ 20 | refonte | 0 | **≈ 95 (+6 retirées), additif** |
| Défaut propre | efface les ajouts IA | coût et régressions | désalignement | conflit d'undo (détecté, pas silencieux) |

## Décision

**Option 4.** Une seule pile, celle de `Session`. Chaque entrée garde son instantané `Script` ; elle peut en plus porter un effet latéral. Les stores StoryCraft ne sont jamais copiés.

1. **Un effet latéral est un journal de patchs compare-and-set.** Un patch porte la ligne attendue et la ligne produite : `{ table, id, expect: Option<Value>, value: Option<Value> }` (`None` = absente). L'inverse est exact par échange des deux champs, et l'inverse d'une liste se joue **à l'envers**. Les patchs sont calculés à la planification depuis les lignes **observées**, pas recalculés depuis la commande. Rejouer un patch dont le résultat est déjà là est sans effet (rejeu idempotent) ; l'appliquer sur une ligne qui n'est ni l'avant ni l'après est un **conflit**.

2. **Une action composite est une transaction en mémoire, en deux temps.**
   - `plan` est pur : il lit le script et les stores, et renvoie l'aperçu (impacts, faux positifs, DATA-007), les étapes de script et les patchs, avec le hash du script de base. Rien n'est écrit.
   - `apply` : refuse si le script a changé depuis le plan (`StalePlan`) ; `begin_group` (la série de frappe en cours est refermée) ; étapes de script par `Session::run`, **sans pas intermédiaire** ; patchs appliqués en tout ou rien ; `commit_group` pousse **un** pas portant l'effet. Toute erreur ou panique : `abort_group` restaure script, sélection, drapeau `dirty` et **laisse la pile redo intacte** ; les patchs déjà appliqués sont annulés. Un groupe sans changement de script est quand même un pas (modification de bible seule).
   - Le registre d'identité n'est **pas appelé pendant** le groupe : une seule fois au commit, avec l'état d'avant et l'état final. Un groupe annulé ne laisse donc ni tombstone ni événement (ADR-001).

3. **Qui écrit quoi.** Ce découpage conditionne l'exactitude de l'annulation :

   | Famille | Exemples | Dans un patch et dans la pile ? |
   | --- | --- | --- |
   | **Écrit par l'auteur** | nom et alias, fiches, texte des notes, statut d'une proposition (accepter, refuser), fait promu au canon | **oui**, uniquement par une action |
   | **Dérivé** | statut d'ancre (`resolved`, `orphaned`), empreintes, `block_map`, index de recherche, « proposition périmée » | **non** : recalculé depuis le script et le registre après chaque commande et chaque saut d'historique, puis écrit au checkpoint (décision 5) |
   | **Ajouté par la machine** | création d'une proposition IA, import d'asset, enregistrement de révision, caches | **non** : jamais annulé, jamais modifié par un undo |

   Invariants (tests I1 à I3 du plan) : une écriture machine ne modifie jamais une ligne que des patchs d'action peuvent viser (elle en insère de nouvelles) ; « périmée » n'est jamais stocké ; un patch d'action ne touche jamais une table « ajoutée par la machine ». Seule exemption à l'insertion seule : les **tables de journal** de la liste fixe `LOG_TABLES` de `storycraft-project` (`ai_audit`, `ai_policy`), dont le propriétaire remplace ou supprime une ligne par `put_log_row` et `remove_log_row` (ADR-005, ★7 : purge du texte envoyé) ; toute autre table machine, `ai_proposals` comprise, reste insérée seulement. Le **transport d'une ancre par une commande connue** (offsets, citation, ex. un renommage) est un patch, parce qu'il est couplé au texte que l'action vient d'écrire ; pour la frappe ordinaire, le transport est dérivé (événements d'identité d'ADR-001, réparateur SC-015) et n'entre pas dans la pile.

4. **Undo et redo.** L'effet latéral est appliqué **d'abord** (seule étape faillible), puis le script est échangé, puis l'observateur d'identité suit. Si l'effet est refusé (conflit : une ligne a été modifiée ailleurs), **rien ne bouge** : la pile et le script restent, `Session.status` porte la raison. Le pas n'est pas détruit. Un pas qui porte un effet alors qu'aucun crochet n'est installé (projet fermé) est refusé de la même façon : déplacer le script seul laisserait les stores en arrière.

5. **Durabilité : le checkpoint, et lui seul.** La pile n'est pas persistée. Pour chaque ligne touchée depuis le dernier checkpoint, le store retient sa valeur **à ce checkpoint** ; l'ensemble `pending` est le diff net (une ligne revenue à sa valeur d'origine par un undo ne produit aucun patch). À l'enregistrement :
   - le texte, `pending` et les données dérivées (ci-dessous) entrent dans la ligne de journal d'ADR-003 (colonne **`side_json`**, à ajouter) ;
   - la transaction B applique les patchs (rejeu idempotent, garde `revision = base`) et écrit l'enregistrement de révision avec ces patchs ;
   - le journal suffit au rejeu après un crash : la mémoire est perdue, les patchs sont dans la ligne.
   - les **données dérivées stockées** (statut d'ancre `resolved`, `ambiguous`, `orphaned`, empreintes, `block_map`) ne sont jamais des patchs d'annulation : elles sont **recalculées au moment de la sauvegarde** depuis le script et le registre, puis écrites dans la même charge utile (`side_json.derived` : lignes finales, sans garde `expect`, écrasées en bloc) et rejouées par B comme les patchs. Le calcul a lieu avant la ligne de journal, qui contient donc les valeurs finales : la recovery ne recalcule rien (le registre en mémoire est perdu). À l'ouverture, ces lignes sont un cache : la réconciliation les recalcule (ADR-001, DATA-022). `side_json` vaut donc `{ patches, derived }`.
   Défaire après une sauvegarde ne réécrit rien : le diff net contre le dernier checkpoint est l'inverse de la révision précédente, et c'est une **révision N+1** (le numéro n'est jamais réutilisé). Aucun effet d'action n'est validé hors checkpoint en S1. L'autosave (ADR-003 §13) embarque `pending` en plus du texte et des lignes d'identité. L'indicateur « modifié » couvre les stores : texte différent du checkpoint **ou** `pending` non vide.

6. **Un seul document par action en S1.** Une action dont les étapes de script visent plusieurs documents est refusée (`CrossDocument`). L'extension est le journal multi-documents d'ADR-003 (question 7), reportée à S2 (séries).

7. **Collaboration.** Refusée sur un projet enrichi (ADR-001). `rebase_history` porte une assertion de débogage : aucun pas de la pile ne porte d'effet latéral.

8. **Propositions IA et actions groupées (AI-072).** Accepter ou refuser une proposition est une action (un pas, annulable). La création d'une proposition par le pipeline n'en est pas une. Un lot (MCP, CLI, acceptation de plusieurs propositions) s'exécute **par défaut comme un seul groupe** (tout ou rien, un pas) ; l'appelant peut demander `per_item` (un pas par élément, un échec n'annule que son élément). Le MCP et la CLI appellent le même `apply` que l'interface (ARCH-021).

9. **Bornes mémoire.** `UNDO_LIMIT = 500` inchangé. Une action est refusée au-delà de `MAX_PATCHES_PER_ACTION` et la pile est élaguée au-delà de `MAX_SIDE_BYTES` (le plus ancien pas part en entier). **Valeurs non mesurées** : proposées à 10 000 patchs et 32 Mio, à calibrer sur un projet réel avec SC-013.

## Décisions de l'orchestrateur (2026-11-27)

- **Édition de bible seule** : durable au checkpoint de sauvegarde uniquement. L'autosave et la recovery couvrent les crashes ; il n'existe pas de chemin de commit immédiat pour un effet annulable en S1.
- **Patch amont** : il est la **première PR de SC-009**, après la fusion de SC-004. Un seul propriétaire de `session.rs` à la fois.
- Les autres questions restent ouvertes, chacune avec son propriétaire (voir Questions ouvertes).

## Composition avec les autres décisions

**ADR-001 (identité).** Le registre est un **suiveur** : il n'est pas instantané, pas annulé, pas compensé. Il compare le script avant et après (commande, groupe validé, undo, redo) : ids disparus tombstonés, ids tombstonés revenus revivés si l'empreinte est identique, sinon conflit journalisé. Le spike le vérifie sur la suppression d'une scène : tombstones à la suppression, revive à l'undo (deux événements `Revived`), re-tombstone au redo, journal qui ne fait que croître, aucun id à la fois vivant et tombstoné. Exigences sur SC-004 : l'observateur est **différé pendant un groupe** et appelé une fois au commit ; il est appelé après chaque saut d'historique ; il est infaillible (l'undo n'a qu'une étape faillible). Le revive **après sauvegarde** est l'événement `revived` accepté par le store (ADR-001, question 9, SC-009).

**ADR-003 (paquet de projet).** Chaque exigence du §16 est reprise : checkpoint comme unité de durabilité (décision 5), patchs idempotents dans la transaction B, nouvelle révision après undo, deux documents interdits en S1 (décision 6), `recover` avant toute action (l'`apply` est refusé tant qu'un journal est en attente). Amendement demandé à SC-009 : `save_journal.side_json` (additif, migration de version, `user_version` + 1). Le texte identique n'étant pas réécrit (ADR-002 §7.1, ADR-003 X9), une sauvegarde dont seuls les stores ont changé avance la révision sans toucher au fichier.

**ADR-002 (Fountain sans perte).** Aucune interaction : la pile ne persiste pas ; le patch minimal du source se calcule au checkpoint depuis le script courant, quel que soit le chemin d'undo qui y a mené.

**Collaboration.** `rebase_history` suppose des pas sans effet latéral ; la garde d'ADR-001 (refus sur projet enrichi) suffit, l'assertion la rend vérifiable.

**Propositions IA.** Le spike accepte une proposition (remplacement de plage, fait canon, statut), refuse une proposition dont le passage a changé (`stale`, aucun état modifié), et vérifie qu'après un undo exact la proposition **n'est pas périmée** : elle peut être acceptée de nouveau (la péremption est dérivée du texte, jamais stockée).

## Esquisse de l'API

Nom provisoire `StoryCraftAction`, dans un futur crate StoryCraft (pas dans l'amont). Les signatures sont celles du spike, simplifiées.

```rust
/// One user intention across several stores. Planning is pure.
pub trait StoryCraftAction {
    fn label(&self) -> &'static str;
    fn plan(&self, script: &Script, state: &StoryState) -> Result<Plan, ActionError>;
}

pub struct Plan {
    pub script_steps: Vec<ScriptStep>,   // in production: (command id, params) run through Session::run
    pub patches: Vec<Patch>,             // CAS rows, built from the rows observed at plan time
    pub impacts: Vec<String>,            // shown before confirming (rename preview, delete-scene impact list)
    pub base_sha: String,                // the plan only applies to this script
}

pub enum ActionError { StalePlan, Conflict(Conflict), CrossDocument, Invalid(String), Step(String), Panicked }

impl StorySession {
    pub fn preview(&self, a: &dyn StoryCraftAction) -> Result<Plan, ActionError>;
    pub fn apply(&mut self, a: &dyn StoryCraftAction) -> Result<Applied, ActionError>;   // one undo step or nothing
    pub fn apply_plan(&mut self, plan: Plan, label: &'static str) -> Result<Applied, ActionError>;
    pub fn needs_save(&self) -> bool;                                                    // script or stores differ from the checkpoint
}
```

Ce que l'amont reçoit (patch validé, `engine-undo-groups.patch`) :

```rust
pub type SideEffect = Arc<dyn Any + Send + Sync>;
pub trait SideEffects: Send {
    fn revert(&mut self, effect: &SideEffect) -> Result<(), String>;
    fn reapply(&mut self, effect: &SideEffect) -> Result<(), String>;
}
impl Session {
    pub side_effects: Option<Box<dyn SideEffects>>;              // set while a project is open
    pub fn begin_group(&mut self);                               // ends the typing run; no step until commit
    pub fn commit_group(&mut self, label: &'static str, side: Option<SideEffect>);
    pub fn abort_group(&mut self);                               // script, selection, dirty, redo as found
}
```

`run`, `undo` et `redo` changent d'une condition chacun (`self.group.is_none()`, appel de l'effet). Sans projet ouvert, `side_effects` vaut `None` et le comportement amont est inchangé.

Pourquoi `begin_group` ne réutilise pas `squash_history` et `rollback_history` : ces fonctions lisent des indices dans la pile, qui se décalent quand l'élagage retire le plus ancien pas (issue #37), et `rollback_history` ne rend pas la pile redo. Le groupe ne pousse aucun pas intermédiaire : il garde l'état de départ, ce qui rend l'annulation et le plafond exacts. Les deux fonctions existantes restent pour la dictée.

## Ce que le spike prouve, et ce qu'il ne prouve pas

`poc/undo-spike/` : `cargo test --locked --manifest-path poc/undo-spike/Cargo.toml` (27 tests). Le modèle d'historique est un **port** de `Session` (instantanés `Script` réels, coalescence de la frappe, plafond de 500, redo) auquel s'ajoutent l'effet latéral et le groupe. Raison du port : les groupes et les effets exigent un champ dans `Snapshot`, que le spike ne peut pas modifier dans `crates/engine` ; un test différentiel établit que le port se comporte comme le vrai `Session`.

**Prouve** :

- *Fidélité du port* : 200 séquences aléatoires de 60 opérations (frappe, remplacement global, déplacement de curseur, undo, redo) comparées au vrai `Session` (script, `can_undo`, `can_redo`, `undo_label` à chaque pas, puis déroulé complet), et le plafond de 500 pas.
- *Renommage composite* (script + alias de la bible + ancres de notes) : un seul pas ; undo, redo, undo, redo répétés restituent script et stores exacts, `StoryState` compris ; une note coupée par une occurrence passe à `ambiguous`, rien n'est revendiqué.
- *Entrelacement avec la frappe* : frappe, action, frappe, puis trois undo puis trois redo, état par état ; une frappe qui suit un groupe ne s'y fond pas ; un groupe qui commence par de la frappe n'avale pas le pas de frappe précédent ; un échec laisse le pas de frappe entier.
- *Échec en cours d'action* : erreur et panique injectées après chaque étape de script, avant et après l'application des patchs : script, stores, `pending`, pile, redo et registre sont inchangés. Une ligne modifiée entre l'aperçu et l'application est un `Conflict` ; un script modifié est un `StalePlan`.
- *Conflit d'undo* : une ligne modifiée ailleurs refuse l'undo sans rien déplacer ; l'undo repasse une fois la ligne restituée.
- *Ajouts hors pile* : une ligne ajoutée par une écriture machine après l'action survit à l'undo ; une restauration d'instantané l'aurait perdue (c'est l'argument contre l'option 1, démontré).
- *Poids d'un pas* : 1 761 octets (patchs et inverses, JSON) pour le renommage, dans un store de 10 000 lignes qui pèse 1 788 275 octets.
- *Plafond* : 505 actions sans script ; 500 pas, les cinq plus anciens perdent leur effet, les 500 autres se défont et se refont exactement.
- *Checkpoint* : défaire après une sauvegarde produit la révision 2 (parent 1, patchs = inverse net de la révision 1, texte du hash d'origine), la révision 1 reste intacte, le redo suivi d'une sauvegarde produit la 3. Un renommage défait avant toute sauvegarde ne laisse rien à enregistrer. Un crash après le commit du journal, après l'écriture du fichier ou dans la transaction B est rejoué **depuis le journal seul**, les patchs des stores suivent le texte, le second `recover` ne fait rien. Une base de départ périmée n'écrit rien.
- *Scène supprimée* et *proposition IA* : voir plus haut.
- *Sensibilité des tests* : 13 mutations du code du spike (inverse non appliqué, série de frappe laissée ouverte, redo vidé par une étape de groupe, inverse non renversé, journal sans patchs, registre qui ne suit pas l'undo, plafond à 499, frappe sans coalescence…) font toutes échouer au moins un test. Le test de l'échec en cours d'action a révélé un vrai défaut de la première version (le redo était vidé par une étape de groupe, puis perdu à l'abandon).
- *Patch amont* : appliqué sur une copie de `crates/engine`, il compile ; les 121 tests existants passent, plus 7 tests de groupe (un pas, pas sans changement de script, abandon, undo refusé, frappe de part et d'autre d'un groupe, groupe au plafond, pas qui porte un effet sans crochet pour l'exécuter : refusé, le script ne bouge pas). Clippy et rustfmt propres sur les fichiers touchés. Taille (`git apply --numstat`) : `session.rs` +92 −5, `lib.rs` +3 −1, soit +95 −6 hors tests ; `tests_group.rs` +171.
- *Défaut de la dictée pleine* : `tests/upstream_issue_37.rs` mesure sur le vrai moteur 1 pas d'annulation sous le plafond et 4 au plafond. Ce test échoue exprès le jour où l'amont corrige l'issue #37.

**Ne prouve pas** :

- Les tests de composition tournent sur le **port**, pas sur le `Session` patché (seul le patch est validé sur le vrai moteur, avec ses sept tests). SC-009 et SC-013 rejouent les tests du spike sur le vrai `Session`.
- Le registre est un **substitut** (identifiant dans `Para::bookmark`, comme la sonde d'ADR-001). Le vrai `id` et l'observateur sont SC-004.
- SQLite est en mémoire et le `.fountain` est une chaîne : l'atomicité du fichier et les `fsync` sont le spike d'ADR-003. Windows seulement.
- Le renommage cherche des sous-chaînes (pas de limites de mot) : l'aperçu des faux positifs de DATA-007 n'est pas traité.
- La latence de frappe (QA-011) n'est pas mesurée : le chemin de frappe ajoute une condition (`group.is_none()`) et un champ `Option` par instantané.
- La persistance des données dérivées (statut d'ancre écrit au checkpoint) n'est pas dans le spike : le statut y est recalculé dans les tests, jamais stocké.
- Aucune mesure sur de vraies bibles ou de vrais scénarios ; les bornes mémoire de la décision 9 sont des propositions.

## Conséquences

**Positives.**
- Un seul Ctrl+Z défait script, bible, notes et statut de proposition, dans l'ordre chronologique des gestes ; la frappe ordinaire ne change pas.
- Le poids d'un pas suit ce que l'action a touché, pas la taille des stores.
- Une écriture machine (proposition IA, asset) ne disparaît jamais à cause d'un undo.
- Le registre d'identité reste monotone, ce qui garde ADR-001 simple.
- Le journal d'ADR-003 suffit à rejouer les effets des stores après un crash.

**Négatives et risques.**
- **≈ 95 lignes amont ajoutées, 6 retirées** dans `session.rs` et `lib.rs`. Le risque de merge est localisé (cinq fonctions du même fichier) et visible à la compilation. SC-004 modifie les mêmes fonctions pour l'observateur (≈ +25 lignes) : **un seul PR doit toucher `session.rs` à la fois**. Décision : le patch d'effets et de groupes est la première PR de SC-009, après la fusion de SC-004.
- **Discipline d'écriture.** L'exactitude suppose que toute écriture sur une ligne « écrite par l'auteur » passe par une action. Une violation devient un conflit d'undo détecté, jamais une corruption silencieuse, mais l'auteur se retrouve avec un pas qu'il ne peut plus défaire (voir question 2).
- **Un pas sans changement de script clone le script** (le pas porte un instantané). Acceptable (l'amont clone déjà à chaque commande), optimisable par un `Arc`.
- **Mutations de bible non durables avant l'enregistrement.** Conséquence de la décision 5 : fermer sans enregistrer perd aussi une édition de bible seule. L'indicateur « modifié » et l'autosave doivent le couvrir.
- **Dette** : le défaut de la dictée pleine (#37) subsiste tant qu'il n'est pas corrigé dans l'amont.

## Plan de tests probants

✔ = existe dans le spike (nom identique) ; SC-009 et SC-013 les reportent sur le vrai `Session`. « à écrire » : propriétaire nommé.

**SC-009 : persistance, checkpoint, recovery**

| Test | Exigence | Statut |
| --- | --- | --- |
| `undo_across_a_save_creates_a_new_revision_and_never_rewrites_the_old_one` | ADR-003 §16, DATA-031 | ✔ |
| `an_action_undone_before_any_save_leaves_nothing_to_save` | DATA-031 | ✔ |
| `derived_anchor_status_is_recomputed_at_save_written_with_the_checkpoint_and_replayed_from_the_journal` | ADR-003 §16, DATA-023 | à écrire |
| `anchor_status_after_undo_is_recomputed_never_restored_from_a_patch` | décision 3 | à écrire (SC-013 puis SC-015) |
| `a_crash_after_the_journal_commit_is_replayed_with_the_store_patches` (3 points sur 10) | DATA-031, QA-014 | ✔ ; étendre à `crash_c0` à `crash_c9`, 3 variantes chacun, y compris l'`abort()` en processus fils |
| `a_save_from_a_stale_base_writes_nothing` | ADR-003 X7 | ✔ |
| `replaying_a_patch_that_already_ran_is_a_no_op_and_a_foreign_row_is_a_conflict` | idempotence du §16 | ✔ |
| `autosave_carries_the_pending_store_patches_and_a_crash_before_save_loses_nothing` | DATA-033 | à écrire |
| `a_save_whose_text_is_identical_still_applies_the_store_patches` (X9 + effets) | ADR-002 §7.1 | à écrire |
| `revive_after_save_is_accepted_by_storage_when_fingerprint_matches` | ADR-001 Q9 | à écrire |
| `no_action_runs_before_recover_returns` | ADR-003 §16 | à écrire |
| `closing_without_saving_warns_when_only_a_bible_row_changed` | QA-010 | à écrire |
| `an_action_on_two_documents_is_refused` | décision 6 | à écrire |
| `side_json_over_the_size_cap_is_refused_before_the_journal_is_written` | question 3 | à écrire |

**SC-013 : bible, alias, personnages**

| Test | Exigence | Statut |
| --- | --- | --- |
| `rename_is_one_step_across_script_bible_and_notes_and_undo_redo_are_exact` | UX-014, DATA-007 | ✔ ; à rejouer avec la vraie commande `edit.replaceAll` |
| `undo_steps_interleave_with_plain_typing_in_one_chronological_stack` | UX-014 | ✔ |
| `a_failure_at_any_point_rolls_back_every_store` (8 cas : 4 points, erreur et panique) | QA-020 | ✔ |
| `undo_does_not_erase_what_a_machine_writer_appended_meanwhile` | décision 3 | ✔ |
| `an_undo_whose_rows_were_changed_elsewhere_is_refused_and_moves_nothing` | QA-020 (conflit) | ✔ |
| `a_row_changed_between_preview_and_apply_is_a_conflict_and_changes_nothing`, `a_script_edited_between_preview_and_apply_makes_the_plan_stale` | ARCH-022 | ✔ |
| `a_side_only_action_is_an_undo_step_and_the_cap_trims_the_oldest_with_their_effects` (alias sans occurrence) | UX-014 | ✔ |
| `deleting_a_scene_then_undoing_revives_the_ids_and_the_card_and_never_untombstones_by_hand`, `an_aborted_scene_deletion_leaves_no_tombstone_behind` | DATA-025, ADR-001 | ✔ (substitut du registre) ; à rejouer avec le vrai registre |
| `rename_preview_lists_false_positives_and_apply_honors_the_selection` | DATA-007 | à écrire |
| `merge_characters_is_reversible_and_keeps_every_reference_and_note` | DATA-007 | à écrire |
| `a_row_written_only_by_actions_is_never_written_by_a_machine_path` (invariants I1 à I3 sur le catalogue des tables) | décision 3 | à écrire |
| `an_anchor_moved_by_a_known_action_returns_exactly_after_undo` (offsets, citation, statut) | DATA-023 | à écrire avec SC-015 |

**SC-020 : propositions IA**

| Test | Exigence | Statut |
| --- | --- | --- |
| `accepting_a_proposal_is_one_step_and_its_undo_restores_text_fact_and_status` (inclut : la proposition peut être acceptée de nouveau) | AI-032, 03 §9 | ✔ |
| `a_proposal_whose_passage_changed_is_refused_and_nothing_moves` | AI-030, ARCH-022 | ✔ |
| `undo_restores_the_passage_bit_for_bit_with_accents_emoji_and_anchors` | 03 §9 (« bit à bit ») | à écrire |
| `a_batch_of_proposals_is_all_or_nothing_in_one_step` et `a_per_item_batch_gives_one_step_each_and_a_failure_only_drops_its_item` | AI-072 | à écrire |
| `a_proposal_appended_by_the_pipeline_is_not_undoable_and_survives_unrelated_undos` | décision 3 | à écrire |
| `rejecting_a_proposal_is_an_undoable_status_change` | AI-002 | à écrire |
| `an_mcp_mutation_goes_through_apply_and_the_user_can_undo_it` | ARCH-021 | à écrire (permissions d'undo : question 5, tranchée par ADR-005) |

**SC-004 et moteur** (la partie qui conditionne le reste)

| Test | Exigence | Statut |
| --- | --- | --- |
| sept tests de groupe du patch (`tests_group.rs`) | décisions 2 et 4 | ✔ sur une copie du moteur |
| `observer_is_deferred_inside_a_group_and_called_once_at_commit` | ADR-001, décision 2 | à écrire |
| `registry_follows_undo_redo_and_groups_without_a_tombstoned_live_id` | ADR-001 | à écrire (substitut ✔) |
| `random_commands_with_groups_and_undo_keep_the_registry_consistent` (le test 150 × 40 d'ADR-001 avec des groupes mélangés) | critère S0 | à écrire |
| `dictation_is_one_undo_step_when_the_history_is_full` | issue #37 | à écrire (corrige l'amont) ; la mesure existe : `upstream_issue_37_dictation_takes_several_undo_steps_when_the_history_is_full` ✔ (échoue exprès après correction) |

## Exigences placées sur les autres tâches

- **SC-004** : observateur différé en groupe, appelé après chaque saut d'historique, infaillible ; un seul PR sur `session.rs` (voir Conséquences) ; `Session::run` appelle l'observateur avec l'état d'avant et l'état final du groupe.
- **SC-009** : `save_journal.side_json` (`{ patches, derived }`, les valeurs dérivées calculées avant la ligne de journal) ; `pending` (valeur au checkpoint de chaque ligne touchée) dans la charge utile de `save` et de l'autosave ; indicateur « modifié » qui couvre les stores ; refus d'`apply` tant que `recover` n'a pas rendu la main ; événement `revived` accepté par le store ; plafonds de `side_json` ; étendre la matrice de crash.
- **SC-013** : toute table de la bible se déclare « écrite par l'auteur » ou « ajoutée par la machine » ; une ligne supprimée par une action reste récupérable après sauvegarde (suppression logique avec `retired_at_revision`), sinon l'undo dans une session ultérieure est impossible (DATA-025, rétention) ; premières actions : renommer, fusionner, alias.
- **SC-015** : le transport d'ancre d'une commande connue est un patch de l'action ; celui de la frappe est dérivé et hors pile.
- **SC-020** : acceptation, refus et lot sont des actions ; la péremption est dérivée du hash du passage, jamais stockée.

## Questions ouvertes

Les questions 1 et 4 sont tranchées (voir § Décisions de l'orchestrateur). Les autres restent ouvertes, avec le propriétaire qui les ferme.

1. **Résolue.** Édition de bible seule : durable au checkpoint seulement, l'autosave couvre les crashes (§ Décisions de l'orchestrateur).
2. **Politique d'un conflit d'undo.** Aujourd'hui l'undo est refusé et le pas reste. Il faut sans doute un geste « oublier ce pas et les plus anciens » pour ne pas bloquer l'auteur ; non conçu. Propriétaire : SC-013 (première action réelle).
3. **Bornes** `MAX_PATCHES_PER_ACTION` et `MAX_SIDE_BYTES` : non mesurées. À calibrer sur un projet réel. Propriétaire : SC-013.
4. **Résolue.** Le patch amont est la première PR de SC-009, après SC-004 (§ Décisions de l'orchestrateur).
5. **Qui peut défaire par le MCP.** Tranchée par ADR-005 (décision 13, ★9, 2026-11-28). Un agent peut défaire ses propres actions **acceptées** par une **nouvelle action compensatoire** ajoutée à l'historique unique (patchs compare-and-set, refusée avec un conflit si l'auteur a modifié le passage depuis). Il ne dépile ni ne réécrit jamais la pile de l'auteur et ne peut jamais défaire une action de l'auteur ; le « jeton de pas » esquissé ici est abandonné. Propriétaire : SC-019 (permissions MCP).
6. **Acceptation partielle d'une proposition (AI-031)** : une action avec le sous-ensemble choisi, ou une action par changement indépendant ? Proposition : un sous-ensemble par clic. Propriétaire : SC-020.
7. **`replace_script` après une modification externe** (DATA-032) : l'historique est vidé ; que devient `pending` (garder le texte local garde les patchs, importer les jette) ? À décrire avec SC-009. Propriétaire : SC-009.
8. **Patchs non rattachés à un document** (fiche de bible partagée entre épisodes) : dans quelle transaction B montent-ils quand plusieurs documents sont sales ? S2 (séries). Propriétaire : SC-023.
9. **Pas sans changement de script** : partager l'instantané (`Arc`) plutôt que le cloner. Propriétaire : première PR de SC-009, si une mesure le justifie.
10. **Défaut de la dictée pleine** (#37) : à corriger dans l'amont, indépendamment de cet ADR. Propriétaire : à assigner par l'orchestrateur.
11. **`Send`** : `SideEffects` est `Send` ; l'état StoryCraft partagé entre le crochet et la façade passe par un `Arc<Mutex<…>>` ou équivalent. À vérifier avec les threads du serveur MCP. Propriétaire : première PR de SC-009.

## Reproduire

```sh
cargo test --locked --manifest-path poc/undo-spike/Cargo.toml                    # 27 tests, dont le différentiel avec le vrai Session
git apply --check poc/undo-spike/upstream/engine-undo-groups.patch               # le patch amont, sans l'appliquer
```

Pour exécuter le patch : l'appliquer sur une copie de l'espace de travail puis `cargo test -p scriptcraft-engine` (128 tests : les 121 existants et les 7 de groupe).
