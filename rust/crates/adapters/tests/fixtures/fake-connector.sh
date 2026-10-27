#!/bin/sh
# A stand-in Connector for the process faults the real one cannot be made to show: it speaks MCP over stdio, one
# JSON-RPC message per line, echoes its HOME for list_labels and dies on modify_labels. It counts its starts in the
# file FAKE_STARTS names.
echo started >> "$FAKE_STARTS"
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/^{"id":\([0-9][0-9]*\),.*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"fake","version":"1"}}}\n' "$id" ;;
    *'"method":"notifications/initialized"'*) ;;
    *'"name":"list_labels"'*)
      printf '{"jsonrpc":"2.0","method":"notifications/message","params":{"level":"info","data":"listing"}}\n'
      printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"home="},{"type":"text","text":"%s"}]}}\n' "$id" "$HOME" ;;
    *'"name":"modify_labels"'*)
      exit 1 ;;
    *)
      printf '{"jsonrpc":"2.0","id":%s,"error":{"code":-32601,"message":"unknown"}}\n' "$id" ;;
  esac
done
