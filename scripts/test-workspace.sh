#!/usr/bin/env bash
set -euo pipefail

excludes=$(cargo metadata --no-deps --locked --format-version 1 | jq -r '
    [.packages[] | {name, needs: [.dependencies[].name]}] as $all
    | def users: . as $of | [$all[] | select(any(.needs[]; IN($of[]))).name];
    ["wgpu"] | until(users - . == []; . + users | unique)
    | . - ["wgpu"] | map("--exclude=" + .) | join(" ")')

read -ra excludes <<< "$excludes"
exec cargo nextest run --workspace --locked "${excludes[@]}" "$@"
