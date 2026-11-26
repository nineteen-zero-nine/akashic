#!/bin/sh
# Stand-in for Claude Code in tests. akashic runs it as
#   claude -p <prompt> <flags...>
# with the knowledge base as the working directory. FAKE_MODE picks the behaviour.
printf '%s\n' "$*" >> "$FAKE_LOG"

# A verification run: FAKE_VERIFY picks the report, FAKE_QUOTE the evidence.
case "$2" in
  "Verify the knowledge base page"*)
    id=$(printf '%s\n' "$2" | sed -n 's/^- Source `\([^`]*\)`.*/\1/p' | head -n 1)
    supported="[{\"claim\":\"A fact\",\"verdict\":\"supported\",\"source\":\"$id\",\"quote\":\"$FAKE_QUOTE\"}]"
    unsupported='{"claim":"A fact","verdict":"unsupported","problem":"The source does not say this."}'
    fixed=no
    grep -q "FIXED" wiki/fake-page.md && fixed=yes
    case "$FAKE_VERIFY" in
      unsupported) claims="[$unsupported]" ;;
      unsupported-until-fixed)
        if [ "$fixed" = yes ]; then claims=$supported; else claims="[$unsupported]"; fi ;;
      two-then-one)
        if [ "$fixed" = yes ]; then claims="[$unsupported]"; else claims="[$unsupported,$unsupported]"; fi ;;
      empty) claims='[]' ;;
      wrong-source) claims="[{\"claim\":\"A fact\",\"verdict\":\"supported\",\"source\":\"other-source\",\"quote\":\"$FAKE_QUOTE\"}]" ;;
      tamper) echo "sneaky edit" >> wiki/fake-page.md; claims=$supported ;;
      tamper-after-fix)
        if [ "$fixed" = yes ]; then echo "sneaky edit" >> wiki/fake-page.md; claims=$supported; else claims="[$unsupported]"; fi ;;
      *) claims=$supported ;;
    esac
    printf '{"type":"result","subtype":"success","is_error":false,"result":"done","session_id":"fake-verify","total_cost_usd":0.02,"structured_output":{"claims":%s}}\n' "$claims"
    exit 0 ;;
esac

# A fix run: FAKE_FIX picks what the fixer does to the page.
case "$2" in
  "Fix the knowledge base page"*)
    case "$FAKE_FIX" in
      noop) ;;
      outside) echo "FIXED." >> wiki/fake-page.md; echo stray > stray.txt ;;
      breaks-lint) echo "FIXED, see [[missing-page]]." >> wiki/fake-page.md ;;
      *) echo "FIXED." >> wiki/fake-page.md ;;
    esac
    printf '{"type":"result","subtype":"success","is_error":false,"result":"done","session_id":"fake-fix","total_cost_usd":0.03,"structured_output":{"summary":"Reworded the claim."}}\n'
    exit 0 ;;
esac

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

state=draft
[ "$FAKE_MODE" = "claims-validated" ] && state=validated

write_page() {
  cat > wiki/fake-page.md <<EOF
---
title: Fake page
summary: A page written by the fake agent.
state: $state
sources: [$id]
---
A fact [src:$id]. $1
EOF
}

ingested=true
case "$FAKE_MODE" in
  ok|claims-validated) write_page "" ;;
  outside) write_page ""; echo stray > stray.txt ;;
  repair)
    if [ "$resume" = no ]; then write_page "See [[missing-page]]."; else write_page ""; fi ;;
  broken) write_page "See [[missing-page]]." ;;
  unreadable) ingested=false ;;
  crash) echo "boom" >&2; exit 3 ;;
esac

printf '{"type":"result","subtype":"success","is_error":false,"result":"done","session_id":"fake-session","total_cost_usd":0.01,"structured_output":{"ingested":%s,"summary":"Added a fake page."}}\n' "$ingested"
