#!/bin/sh
# A stand-in for the Gmail Connector in tests: it speaks MCP over stdio, one JSON-RPC message per line, with canned
# answers. It counts its starts in the file FAKE_STARTS names.
echo started >> "$FAKE_STARTS"
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/^{"id":\([0-9][0-9]*\),.*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"fake","version":"1"}}}\n' "$id" ;;
    *'"method":"notifications/initialized"'*) ;;
    *'"name":"search_messages"'*)
      case "$line" in *slow*) sleep 3 ;; esac
      printf '{"jsonrpc":"2.0","method":"notifications/message","params":{"level":"info","data":"searching"}}\n'
      printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"INV-0001 "},{"type":"text","text":"from %s"}],"isError":false}}\n' "$id" "$GMAIL_CLIENT_ID" ;;
    *'"name":"get_message"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"Gmail answered 404 for m-nope"}],"isError":true}}\n' "$id" ;;
    *'"name":"list_labels"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"home=%s"}]}}\n' "$id" "$HOME" ;;
    *'"name":"modify_labels"'*)
      exit 1 ;;
    *)
      printf '{"jsonrpc":"2.0","id":%s,"error":{"code":-32601,"message":"unknown"}}\n' "$id" ;;
  esac
done
