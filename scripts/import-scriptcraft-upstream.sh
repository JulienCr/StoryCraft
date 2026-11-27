#!/usr/bin/env bash
set -euo pipefail

# Import the exact upstream revision and preserve its Git ancestry.
# This script runs only on the dedicated bootstrap branch.
EXPECTED_BRANCH="bootstrap/scriptcraft-import"
UPSTREAM_REPO="https://github.com/NoJuanNobody/scriptcraft.git"
UPSTREAM_SHA="fce1d3c57a1964742d989d6488df638fc97f089d"

current_branch="$(git branch --show-current)"
if [[ "$current_branch" != "$EXPECTED_BRANCH" ]]; then
  echo "Refusing import on unexpected branch: $current_branch" >&2
  exit 2
fi

if git merge-base --is-ancestor "$UPSTREAM_SHA" HEAD 2>/dev/null; then
  echo "Upstream already merged into this branch; nothing to import."
  exit 0
fi

git config user.name "github-actions[bot]"
git config user.email "41898282+github-actions[bot]@users.noreply.github.com"

git remote add scriptcraft-upstream "$UPSTREAM_REPO"
git fetch --no-tags scriptcraft-upstream main
actual="$(git rev-parse FETCH_HEAD)"
if [[ "$actual" != "$UPSTREAM_SHA" ]]; then
  echo "Upstream main has changed: expected $UPSTREAM_SHA, got $actual" >&2
  exit 3
fi

# The merge joins both Git histories while initially retaining StoryCraft files.
git merge --allow-unrelated-histories --no-ff -s ours \
  -m "chore: record ScriptCraft upstream ancestry (fce1d3c57a19)" \
  "$UPSTREAM_SHA"

source_dir="$(mktemp -d)"
trap 'rm -rf "$source_dir"' EXIT
git archive "$UPSTREAM_SHA" | tar -xf - -C "$source_dir"

# Preserve StoryCraft's README and active GitHub workflows.
mv "$source_dir/README.md" "$source_dir/UPSTREAM-SCRIPTCRAFT.md"
mkdir -p "$source_dir/upstream/scriptcraft"
for name in AGENTS.md CLAUDE.md; do
  if [[ -f "$source_dir/$name" ]]; then
    mv "$source_dir/$name" "$source_dir/upstream/scriptcraft/$name"
  fi
done
if [[ -d "$source_dir/.github" ]]; then
  mv "$source_dir/.github" "$source_dir/upstream/scriptcraft/github"
fi
if [[ -d "$source_dir/.claude" ]]; then
  mv "$source_dir/.claude" "$source_dir/upstream/scriptcraft/claude"
fi

# Known overlapping paths: README.md and .gitignore.
if [[ -f "$source_dir/.gitignore" ]]; then
  cat "$source_dir/.gitignore" >> .gitignore
  rm "$source_dir/.gitignore"
fi

# Refuse any other collision with current StoryCraft paths.
while IFS= read -r -d '' path; do
  relative="$(realpath --relative-to="$source_dir" "$path")"
  if [[ -f "$relative" || -L "$relative" ]]; then
    echo "Unexpected path collision: $relative" >&2
    exit 4
  fi
done < <(find "$source_dir" -type f -print0)

cp -a "$source_dir"/. .

# Replace the temporary submodule with editable source code.
git rm -f -- prototype/scriptcraft
git rm -f -- .gitmodules

# Point the POC's path dependencies at the imported Rust crates.
sed -i 's#../../prototype/scriptcraft/crates/#../../crates/#g' \
  poc/scriptcraft-probe/Cargo.toml

# Keep this standalone probe outside the imported root Cargo workspace.
# Without an explicit workspace root, Cargo rejects an unlisted nested package.
printf '\n[workspace]\n' >> poc/scriptcraft-probe/Cargo.toml

# The POC workflow no longer needs the submodule pin check.
sed -i '/      - name: Verify upstream pin/,+2d' .github/workflows/storycraft-poc.yml
sed -i 's#prototype/scriptcraft/Cargo.toml#Cargo.toml#g' \
  .github/workflows/storycraft-poc.yml

printf '\n/.target/\n/poc/scriptcraft-probe/target/\n' >> .gitignore

echo "Source imported at $(git rev-parse --short "$UPSTREAM_SHA")"
git status --short | sed -n '1,45p'

# Only push a tested import to the dedicated branch.
cargo test --locked -p scriptcraft-doc -p scriptcraft-fountain -p scriptcraft-layout
cargo test --manifest-path poc/scriptcraft-probe/Cargo.toml

git add -A
git commit -m "chore: import editable ScriptCraft source and preserve upstream licenses" \
  -m "Upstream: https://github.com/NoJuanNobody/scriptcraft/commit/$UPSTREAM_SHA"
git push origin HEAD:"$EXPECTED_BRANCH"
