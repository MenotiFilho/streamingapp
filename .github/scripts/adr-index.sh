#!/usr/bin/env bash
# Check the index of the ADRs: `adr-index.sh [directory]`, `docs/adr` by
# default. Every ADR is listed once, in one of three states, and an ADR that
# another changed or replaced names it in a note under its title. Every problem
# is printed.
#
# `scripts/ci.sh` runs its own copy of this over a pull request's ADRs, so it
# only reads what it is given.
set -u

dir="${1:-docs/adr}"
index="$dir/README.md"
failed=0

problem() {
  local said="$*"
  echo "adr-index: ${said//[[:cntrl:]]/}" >&2
  failed=1
}

# The notes under an ADR's title: the paragraphs that open with a quote, bold or
# italics, up to the first that does not.
notes() {
  local line number=0 inside=0
  while IFS= read -r line || [[ -n "$line" ]]; do
    number=$((number + 1))
    ((number == 1)) && continue
    if [[ -z "${line//[[:space:]]/}" ]]; then
      inside=0
      continue
    fi
    if ((!inside)); then
      case "$line" in
        '>'* | '**'* | '_'*) inside=1 ;;
        *) return ;;
      esac
    fi
    printf '%s\n' "$line"
  done <"$1"
}

if [[ ! -f "$index" ]]; then
  problem "no index at $index"
  exit 1
fi

declare -A listed=()

# Kept in variables: bash reads these brackets wrongly when written in `[[ ]]`.
row='^[[:space:]]*\|[[:space:]]*\[[0-9]{4}\]\(([0-9]{4}-[^/)]*\.md)\)[[:space:]]*\|[^|]*\|([^|]*)\|[[:space:]]*$'
header='^[[:space:]]*\|[[:space:]]*ADR[[:space:]]*\|[[:space:]]*What holds today[[:space:]]*\|[[:space:]]*State[[:space:]]*\|[[:space:]]*$'
separator='^[[:space:]]*\|([[:space:]]*:?-+:?[[:space:]]*\|)+[[:space:]]*$'
link='\]\(([^)]*)\)(.*)'

# An index row has three cells: a link to its ADR, a line and the state. Any
# other table line but the heading is a mistake, not prose.
while IFS= read -r line || [[ -n "$line" ]]; do
  [[ "$line" =~ ^[[:space:]]*\| ]] || continue
  [[ "$line" =~ $header || "$line" =~ $separator ]] && continue
  if [[ ! "$line" =~ $row ]]; then
    problem "not a row of the index: $line"
    continue
  fi
  file="${BASH_REMATCH[1]}"
  state="${BASH_REMATCH[2]}"
  if [[ ! -f "$dir/$file" ]]; then
    problem "the index links to $file, which does not exist"
    continue
  fi
  listed[$file]=$((${listed[$file]:-0} + 1))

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
    else
      head="$(notes "$dir/$file")"
      if ! grep -qE "ADR-$number([^0-9]|\$)" <<<"$head" &&
        ! grep -qF -e "]($other)" -e "]($other#" <<<"$head"; then
        problem "$file does not mention ADR-$number in its notes, which its state names"
      fi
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
