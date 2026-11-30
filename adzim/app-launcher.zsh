#!/bin/zsh
# VectorAI.app's main executable: opens VectorCraft's control channel (with a fresh token, for Adzim's MCP) and then
# becomes the app (exec, so the Dock, the menu bar and Quit belong to it). The Adzim panel starts the brain itself and
# it inherits this environment. Installed by adzim/make_app.sh as Contents/MacOS/VektorKraf.
CONTENTS=${0:A:h:h}
DIR="$HOME/Library/Application Support/VektorKraf/adzim"
PORT=${VEKTORKRAF_PORT:-7994}

# Apps opened from Finder or Spotlight get a bare PATH: add the places claude, codex and python3 live
path=($HOME/.local/bin /opt/homebrew/bin /usr/local/bin $HOME/.npm-global/bin $HOME/.bun/bin $path)
export PATH

mkdir -p "$DIR" "$HOME/Adzim/VectorAI"; chmod 700 "$DIR"
if nc -z 127.0.0.1 $PORT 2>/dev/null; then
  exec "$CONTENTS/MacOS/vektorkraf-engine" "$@"
fi
# A fresh start begins with an empty chat (the brain clears it when the app quits, too)
print -r -- '{"lines": [], "busy": false, "status": ""}' > "$DIR/state.json"; print -r -- '{}' > "$DIR/sessions.json"
rm -f "$DIR"/inbox/*.json(N) "$DIR/clear" "$DIR/stop"
export ADZIM_CTL_PORT=$PORT VECTORCRAFT_CONTROL_PORT=$PORT
export VECTORCRAFT_CONTROL_TOKEN=$(openssl rand -hex 32)
# what Adzim's requests may read and write: the editor's home (the person at the keyboard is never confined)
export VECTORCRAFT_AUTOMATION_READ_ROOT=$HOME VECTORCRAFT_AUTOMATION_WRITE_ROOT=$HOME
exec "$CONTENTS/MacOS/vektorkraf-engine" "$@" 2>> "$DIR/app.log"
