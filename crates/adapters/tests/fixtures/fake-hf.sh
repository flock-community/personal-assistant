#!/bin/sh
here=$(dirname "$0")
case "$*" in
  "auth token") [ -e "$here/renewed" ] && exec /bin/cat "$here/renewed"; /bin/cat "$here/token" ;;
  "auth login --format agent")
    if [ -e "$here/old" ]; then echo "No such option: --format" >&2; exit 2; fi
    echo "Ask the user to open https://hf.co/oauth/device in a browser and enter the code ABCD-1234. Waiting..."
    while [ ! -e "$here/approved" ] && [ ! -e "$here/expired" ]; do /bin/sleep 0.05; done
    [ -e "$here/approved" ] || exit 1
    echo hf_new > "$here/token"
    echo "Login successful" ;;
esac
