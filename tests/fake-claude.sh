#!/bin/sh
# Stand-in for Claude Code in tests. akashic runs it as
#   claude -p <prompt> <flags...>
# with the knowledge base as the working directory. FAKE_MODE picks the behaviour.
printf '%s\n' "$*" >> "$FAKE_LOG"

resume=no
for arg in "$@"; do
  [ "$arg" = "--resume" ] && resume=yes
done

if [ "$resume" = no ]; then
  id=$(printf '%s\n' "$2" | sed -n 's/^Ingest source `\([^`]*\)`.*/\1/p')
  printf '%s' "$id" > "$FAKE_STATE"
else
  id=$(cat "$FAKE_STATE")
fi

write_page() {
  cat > wiki/fake-page.md <<EOF
---
title: Fake page
summary: A page written by the fake agent.
state: draft
sources: [$id]
---
A fact [src:$id]. $1
EOF
}

ingested=true
case "$FAKE_MODE" in
  ok) write_page "" ;;
  outside) write_page ""; echo stray > stray.txt ;;
  repair)
    if [ "$resume" = no ]; then write_page "See [[missing-page]]."; else write_page ""; fi ;;
  broken) write_page "See [[missing-page]]." ;;
  unreadable) ingested=false ;;
  crash) echo "boom" >&2; exit 3 ;;
esac

printf '{"type":"result","subtype":"success","is_error":false,"result":"done","session_id":"fake-session","total_cost_usd":0.01,"structured_output":{"ingested":%s,"summary":"Added a fake page."}}\n' "$ingested"
