#!/bin/sh
# Stands in for the GitHub CLI in tests. A "created" repository is a bare git
# repository under $FAKE_GH_ROOT, so nothing ever reaches GitHub.
printf '%s\n' "$*" >> "$FAKE_GH_LOG"

if [ "$1" = "--version" ]; then
  echo "gh version 0.0.0 (fake)"
  exit 0
fi
if [ "$FAKE_GH" = "fail" ]; then
  echo "GraphQL: Name already exists on this account (createRepository)" >&2
  exit 1
fi
# repo create <owner/name> --private --source <dir> --remote origin --push
if [ "$1 $2 $4 $5 $7 $8 $9" != "repo create --private --source --remote origin --push" ]; then
  echo "fake gh: unexpected arguments: $*" >&2
  exit 2
fi
bare="$FAKE_GH_ROOT/$3.git"
mkdir -p "$bare" && git init -q --bare "$bare" &&
  git -C "$6" remote add origin "$bare" &&
  git -C "$6" push -q -u origin HEAD
