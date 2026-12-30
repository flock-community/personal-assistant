#!/bin/sh
here=$(dirname "$0")
echo "$*" >> "$here/args"
sent=$(/bin/cat)
echo "$sent" >> "$here/input"
case "$sent" in *Bearer*) if [ -e "$here/refuse" ]; then
  echo "curl: (22) The requested URL returned error: 401" >&2; exit 22
fi;; esac
while [ $# -gt 1 ]; do [ "$1" = -o ] && out=$2; shift; done
echo "$1" >> "$here/log"
case "$1" in *'?blobs=true') exec /bin/cp "$here/list.json" "$out";; esac
if [ -e "$here/cut" ]; then printf abc >> "$out"; echo "curl: (18) transfer closed" >&2; exit 18; fi
at=$(/usr/bin/wc -c < "$out")
printf abcdef | /usr/bin/tail -c +$((at + 1)) >> "$out"
