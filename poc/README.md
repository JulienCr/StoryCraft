# ScriptCraft foundation POC

> **Status: prepared; not compiled or run in this environment.** This POC is deliberately isolated from StoryCraft's existing design documents.

## What's here

- `prototype/scriptcraft`: Git **submodule** pinned to upstream ScriptCraft commit `fce1d3c57a1964742d989d6488df638fc97f089d`. This references upstream source and its history without copying code into StoryCraft or pretending that a fork already exists.
- `poc/scriptcraft-probe`: small independent Rust test crate using ScriptCraft's **real** `doc`, `fountain` and `layout` crates through local path dependencies.
- `poc/fixtures`: two illustrative French scripts for scene ordering, accents, Fountain serialization and the identity problem.
- `.github/workflows/storycraft-poc.yml`: builds these tests on Ubuntu. Tests are **not verified locally** yet.
- [Decision and next steps](../docs/studies/05-BOOTSTRAP-POC.md).

## Run

```sh
git clone --recurse-submodules --branch poc/scriptcraft-foundation git@github.com:JulienCr/StoryCraft.git
cd StoryCraft
git submodule update --init --recursive

# Run upstream ScriptCraft unchanged
cargo run --release --manifest-path prototype/scriptcraft/Cargo.toml -p scriptcraft

# Run focused integration tests
cargo test --manifest-path poc/scriptcraft-probe/Cargo.toml

# Optional: test the upstream core
cargo test --manifest-path prototype/scriptcraft/Cargo.toml \
  -p scriptcraft-doc -p scriptcraft-fountain -p scriptcraft-layout
```

Rust 1.95+ required. For a reliable baseline, leave `prototype/scriptcraft` at its pinned commit. It is **not** a development fork: changes to that submodule would need an actual derivative repository or a different Git integration strategy.

## Tests and expected discoveries

| Test | Purpose |
| --- | --- |
| `loads_french_fountain_and_layout` | Can the upstream parser and pagination handle a small French script? |
| `semantic_roundtrip` | Does Fountain retain scene structure and a dialogue after serialization? |
| `fountain_source_is_not_byte_for_byte_preserved` | Demonstrates that a generic Boneyard comment disappears, so a naïve save alters source |
| `prototype_scene_anchors_follow_reordering` | External identity registry follows **identical** scenes reordered |
| `ambiguous_or_modified_scenes_do_not_rebind_silently` | Duplicate or modified scene signature must **not** be assigned to the wrong ID |

The identity experiment is **intentionally minimal**: exact scene signatures are not a production design. It demonstrates the boundary and lays groundwork for durable IDs, text ranges and controlled re-association.

## Exit criteria

After this initial baseline passes, add a StoryCraft character bible sidecar keyed by a stable scene ID, then a **mock AI diff** applied via an undoable ScriptCraft command. Only after validating UX and data integrity should we import the source into a maintainable private derivative or create a public GitHub fork.

Upstream code and fonts remain licensed by their respective authors. No upstream code is copied into this repository by this bootstrap step.
