#!/usr/bin/env bash
# What `adr-index.sh` says of an index and the ADRs beside it.
set -u
check="$(dirname "$0")/adr-index.sh"
failed=0
rows=0

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

# A directory that passes: an ADR in each state, the older ones naming the newer
# in a note under their title, one by number and one by link.
fixture() {
  dir="$tmp/$1"
  mkdir "$dir"
  printf '# One\n\n> Amended by ADR-0002.\n\nThe body.\n' > "$dir/0001-one.md"
  printf '# Two\n' > "$dir/0002-two.md"
  printf '# Three\n\n> Superseded by [the second](0002-two.md#why).\n' > "$dir/0003-three.md"
  cat > "$dir/README.md" <<'INDEX'
| ADR | What holds today | State |
| --- | --- | --- |
| [0001](0001-one.md) | One. | In part [0002](0002-two.md) §1 |
| [0002](0002-two.md) | Two. | In force |
| [0003](0003-three.md) | Three. | Superseded [0002](0002-two.md) |
INDEX
}

passes() {
  local out
  if ! out="$(bash "$check" "$dir" 2>&1)"; then
    echo "adr-index: wanted a pass for ${dir##*/}, got: $out" >&2
    failed=1
  fi
}

# Fails, and says why.
refuses() {
  local out
  if out="$(bash "$check" "$dir" 2>&1)"; then
    echo "adr-index: wanted a failure for ${dir##*/}, it passed" >&2
    failed=1
  elif [[ "$out" != *"$1"* ]]; then
    echo "adr-index: wanted '$1' for ${dir##*/}, got: $out" >&2
    failed=1
  fi
}

# Replace one row's text in the fixture's index.
edit() {
  sed -i "$1" "$dir/README.md"
}

fixture good
passes

fixture no-index
rm "$dir/README.md"
refuses "no index"

fixture missing
edit '/^| \[0002\]/d'
refuses "0002-two.md is not in the index"

fixture twice
printf '| [0002](0002-two.md) | Again. | In force |\n' >> "$dir/README.md"
refuses "0002-two.md is listed 2 times"

fixture dead-row
printf '| [0004](0004-four.md) | Gone. | In force |\n' >> "$dir/README.md"
refuses "0004-four.md, which does not exist"

fixture state
edit 's/Two\. | In force/Two. | Accepted/'
refuses "0002-two.md has no such state"

fixture in-force-and-more
edit 's/Two\. | In force/Two. | In force, mostly/'
refuses "0002-two.md has no such state"

fixture in-part-bare
edit 's/In part .*|$/In part |/'
refuses "0001-one.md names no ADR"

fixture superseded-unlinked
edit 's/Superseded .*|$/Superseded 0002 |/'
refuses "0003-three.md names no ADR"

fixture dead-state-link
edit 's/In part \[0002\](0002-two.md)/In part [0009](0009-nine.md)/'
refuses "0009-nine.md, which does not exist"

fixture unmentioned
printf '# One\n' > "$dir/0001-one.md"
refuses "0001-one.md does not mention ADR-0002"

# Every problem is named, not only the first.
fixture several
edit '/^| \[0002\]/d'
printf '# Three\n' > "$dir/0003-three.md"
refuses "0002-two.md is not in the index"
refuses "0003-three.md does not mention ADR-0002"

# The last line counts without its newline.
fixture unterminated
printf '| [0004](0004-four.md) | Gone. | In force |' >> "$dir/README.md"
refuses "0004-four.md, which does not exist"

# A table line that is not a row is named, not skipped.
for bad in \
  '| 0002 | No link. | In force |' \
  '| [0002](0002-two.md) | Two cells. |' \
  '| [0002](0002-two.md) | Four. | cells | In force |' \
  '| [0002](0002-two.md) | No last bar. | In force' \
  '| [0002](sub/0002-two.md) | A path. | In force |' \
  '| [index](README.md) | Not an ADR. | In force |' \
  '  | Indented | prose | here |'; do
  fixture "row-$((++rows))"
  printf '%s\n' "$bad" >> "$dir/README.md"
  refuses "not a row of the index: $bad"
done

fixture indented-row
edit 's/^| \[0002\]/  &/'
passes

# What another changed has to say so at the top, not somewhere below.
fixture mentioned-in-the-body
printf '# One\n\nThe body.\n\n> Amended by ADR-0002.\n' > "$dir/0001-one.md"
refuses "0001-one.md does not mention ADR-0002"

fixture mentioned-under-a-heading
printf '# One\n\n## Why\n\n> Amended by ADR-0002.\n' > "$dir/0001-one.md"
refuses "0001-one.md does not mention ADR-0002"

# A note is a quote, bold or italic, and may follow other notes.
fixture bold-and-italic-notes
printf '# One\n\n**Amended.** A long\nnote.\n\n_Again by ADR-0002._\n\nThe body.\n' \
  > "$dir/0001-one.md"
passes

fixture longer-number
printf '# One\n\n> Amended by ADR-00020.\n' > "$dir/0001-one.md"
refuses "0001-one.md does not mention ADR-0002"

fixture anchor
edit 's/In part \[0002\](0002-two.md)/In part [0002](0002-two.md#why)/'
passes

# Every link of a state is checked, not only the first.
fixture second-dead
edit 's/§1 |$/§1; [0009](0009-nine.md) |/'
refuses "0009-nine.md, which does not exist"

fixture second-unmentioned
edit 's/§1 |$/§1; [0003](0003-three.md) |/'
refuses "0001-one.md does not mention ADR-0003"

# What a pull request wrote does not reach the terminal as control codes.
fixture control
edit "s/Two\. | In force/Two. | \x1b[31mAccepted/"
refuses "0002-two.md has no such state: '[31mAccepted'"

exit "$failed"
