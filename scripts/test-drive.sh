#!/usr/bin/env bash
# The user's database around a test drive (ADR 0091). A test drive runs Pull Requests that are not merged, and their
# migrations may never come to main. So the database is copied before the first one runs, and the way back keeps the
# database only when each migration that ran is also in the version that comes next.
#
#   test-drive.sh prepare DB          before the backend starts: makes the copy, or ends the test drive
#   test-drive.sh outlook DB REF HOW  whether moving to REF puts the copy back; HOW is `stay` or `leave`.
#                                     Prints the time of the copy (epoch seconds), or nothing when the data is kept
#
# In test-drive/ beside the database: before.db is the copy, left.db the database that the last way back replaced,
# migrations each migration that ran (`number blob`), and since the time of the copy.
set -euo pipefail

command="$1" db="$2"
dir="$(dirname "$db")/test-drive"
cd "$(dirname "$0")/.."

# checkout-release.sh writes the commit it checked out for the channel. Any other commit is not a test drive.
on_test_drive() { [[ -f .test-drive ]] && [[ "$(sed -n 1p .test-drive)" == "$(git rev-parse HEAD)" ]]; }

migrations_in() { git ls-tree "$1" crates/adapters/migrations/ | sed -nE 's|^[0-9]+ blob ([0-9a-f]+)[[:space:]].*/V([0-9]+)__.*\.sql$|\2 \1|p'; }

# Leaving, a migration that the next version lacks or has with another text does not fit: nothing would notice when
# main gets another one with that number. Staying, only another text under the same number does not fit.
fits() {
  migrations_in "$1" | awk -v how="$2" '
    NR == FNR { next_version[$1] = $2; next }
    !($1 in next_version) { if (how == "leave") bad = 1; next }
    next_version[$1] != $2 { bad = 1 }
    END { exit bad }' - "$dir/migrations"
}

# A database that was not closed has its journal beside it, and is not whole without it.
each_file() {
  local act="$1" from="$2" to="$3" suffix
  for suffix in -journal -wal -shm ""; do
    rm -f "$to$suffix"
    [[ ! -e "$from$suffix" ]] || $act "$from$suffix" "$to$suffix"
  done
}

note_migrations() {
  { cat "$dir/migrations" 2>/dev/null || true; migrations_in HEAD; } | sort -u > "$dir/migrations.new"
  mv "$dir/migrations.new" "$dir/migrations"
}

put_back() {
  if [[ ! -e "$dir/before.db" ]]; then
    echo "warning: there is no copy from before the test drive, so the database stays as it is"
    return
  fi
  [[ ! -e "$db" ]] || each_file mv "$db" "$dir/left.db"
  each_file "$1" "$dir/before.db" "$db"
  echo "==> your data is back to how it was before the test drive. What you did since is in $dir/left.db"
}

prepare() {
  # The backend that runs holds the database open, and a second one will not start.
  if (exec 3<>/dev/tcp/127.0.0.1/18080) 2>/dev/null; then return; fi
  if on_test_drive; then
    if [[ ! -e "$dir/migrations" ]]; then
      mkdir -p "$dir"
      chmod 700 "$dir"
      rm -f "$dir"/left.db*
      each_file cp "$db" "$dir/before.db"
      date +%s > "$dir/since"
      echo "==> test drive: copied your data to $dir/before.db"
    elif ! fits HEAD stay; then
      echo "==> test drive: a database change of it is now another one"
      put_back cp
      rm -f "$dir/migrations"
    fi
    note_migrations
  elif [[ -e "$dir/migrations" ]]; then
    if fits HEAD leave; then
      rm -f "$dir"/before.db*
      echo "==> the test drive is over; your data stays as it is"
    else
      put_back mv
    fi
    rm -f "$dir/migrations" "$dir/since"
  fi
}

case "$command" in
  prepare) prepare ;;
  outlook) [[ ! -e "$dir/migrations" || ! -e "$dir/before.db" ]] || fits "$3" "$4" || cat "$dir/since" ;;
  *) echo "unknown command $command"; exit 2 ;;
esac
