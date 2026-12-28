#!/usr/bin/env bash
# Check the index of the ADRs: `adr-index.sh [directory]`, `docs/adr` by
# default. Every ADR is listed once, in one of three states, and an ADR that
# another changed or replaced names it. Every problem is printed.
#
# `scripts/ci.sh` runs its own copy of this over a pull request's ADRs, so it
# only reads what it is given.
set -u

dir="${1:-docs/adr}"
index="$dir/README.md"
failed=0

problem() {
  echo "adr-index: $*" >&2
  failed=1
}

if [[ ! -f "$index" ]]; then
  problem "no index at $index"
  exit 1
fi

declare -A listed=()

# Kept in variables: bash reads these brackets wrongly when written in `[[ ]]`.
row='^\|[[:space:]]*\[[^]]*\]\(([^)]*)\)'
link='\]\(([^)]*)\)(.*)'

# An index row is a table line that starts with a link to its ADR; its last cell
# is the state.
while IFS= read -r line; do
  [[ "$line" =~ $row ]] || continue
  file="${BASH_REMATCH[1]}"
  if [[ -z "$file" || ! -f "$dir/$file" ]]; then
    problem "the index links to $file, which does not exist"
    continue
  fi
  listed[$file]=$((${listed[$file]:-0} + 1))

  state="${line%"${line##*[![:space:]]}"}"
  state="${state%|}"
  state="${state##*|}"
  state="${state#"${state%%[![:space:]]*}"}"
  state="${state%"${state##*[![:space:]]}"}"
  case "$state" in
    "In force") continue ;;
    "In part" | "In part "* | "Superseded" | "Superseded "*) ;;
    *)
      problem "$file has no such state: '$state' (In force, In part, Superseded)"
      continue
      ;;
  esac

  named=0
  rest="$state"
  while [[ "$rest" =~ $link ]]; do
    other="${BASH_REMATCH[1]%%#*}"
    rest="${BASH_REMATCH[2]}"
    named=$((named + 1))
    number="${other%%-*}"
    if [[ -z "$other" || ! -f "$dir/$other" ]]; then
      problem "$file's state links to $other, which does not exist"
    elif ! grep -qE "ADR-$number([^0-9]|\$)" "$dir/$file" &&
      ! grep -qF -e "]($other)" -e "]($other#" "$dir/$file"; then
      problem "$file does not mention ADR-$number, which its state names"
    fi
  done
  if ((named == 0)); then
    problem "$file names no ADR in its state: '$state'"
  fi
done <"$index"

for path in "$dir"/[0-9][0-9][0-9][0-9]-*.md; do
  [[ -f "$path" ]] || continue
  file="${path##*/}"
  case "${listed[$file]:-0}" in
    1) ;;
    0) problem "$file is not in the index" ;;
    *) problem "$file is listed ${listed[$file]} times" ;;
  esac
done

exit "$failed"
