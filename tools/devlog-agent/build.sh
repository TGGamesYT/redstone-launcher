#!/bin/sh
# Builds the dev-logging Java agent (see src/dev/redstone/devlog/Agent.java)
# for Java 8 and up, and puts the jar where both editions ship it from:
#   crates/redstone-core/assets/devlog-agent.jar  (Rust: included in the binary)
#   backend/assets/devlog-agent.jar               (Electron, on the main branch)
# Needs a JDK 9 or newer (for --release 8).
set -e
here=$(cd "$(dirname "$0")" && pwd)
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
javac --release 8 -nowarn -d "$out/classes" "$here"/src/dev/redstone/devlog/*.java
printf 'Premain-Class: dev.redstone.devlog.Agent\nAgent-Class: dev.redstone.devlog.Agent\n' > "$out/manifest.txt"
jar --create --file "$out/devlog-agent.jar" --manifest "$out/manifest.txt" -C "$out/classes" .
root=$(cd "$here/../.." && pwd)
for dest in "$root/crates/redstone-core/assets" "$root/backend/assets"; do
  [ -d "$(dirname "$dest")" ] || continue
  mkdir -p "$dest"
  cp "$out/devlog-agent.jar" "$dest/devlog-agent.jar"
  echo "wrote $dest/devlog-agent.jar"
done
