#!/bin/zsh
# VectorAI.app's main executable: opens VectorCraft's control channel (with a fresh token, for Adzim's MCP) and then
# becomes the app (exec, so the Dock, the menu bar and Quit belong to it). The Adzim panel starts the brain itself and
# it inherits this environment. Installed by adzim/make_app.sh as Contents/MacOS/VectorAI.
CONTENTS=${0:A:h:h}
NAME="VectorAI"
DIR="$HOME/Library/Application Support/VektorKraf/adzim"
PORT=${VEKTORKRAF_PORT:-7994}
OUTDIR="$HOME/Adzim/VectorAI"
# AiClient (make_app.sh --client fills CLIENT_NAME in): its own data folder and port, ChatGPT only
CLIENT_NAME=""
if [[ -n $CLIENT_NAME ]]; then
  NAME=$CLIENT_NAME
  export ADZIM_CLIENT=1 VECTORCRAFT_CONFIG_DIR="$HOME/Library/Application Support/$CLIENT_NAME"
  DIR="$VECTORCRAFT_CONFIG_DIR/adzim"; PORT=${VEKTORKRAF_PORT:-7996}
fi
export ADZIM_DIR="$DIR"

# Apps opened from Finder or Spotlight get a bare PATH: add the places claude, codex and python3 live
path=($HOME/.local/bin /opt/homebrew/bin /usr/local/bin $HOME/.npm-global/bin $HOME/.bun/bin $path)
export PATH

mkdir -p "$DIR" "$OUTDIR"; chmod 700 "$DIR"
if nc -z 127.0.0.1 $PORT 2>/dev/null; then
  exec "$CONTENTS/MacOS/vektorkraf-engine" "$@"
fi
# this app's own brain left from a crash (its pid file, written by the panel; another VectorAI's brain is not touched)
if [[ -s "$DIR/brain.pid" ]]; then
  BPID=$(<"$DIR/brain.pid")
  [[ $BPID == <-> ]] && ps -p $BPID -o command= 2>/dev/null | grep -q kraf_otak.py && kill $BPID 2>/dev/null
  rm -f "$DIR/brain.pid"
fi
# A fresh start begins with an empty chat (the brain clears it when the app quits, too)
print -r -- '{"lines": [], "busy": false, "status": ""}' > "$DIR/state.json"; print -r -- '{}' > "$DIR/sessions.json"
rm -f "$DIR"/inbox/*.json(N) "$DIR"/{clear,stop,login,login_cancel,logout,login.json}
export ADZIM_CTL_PORT=$PORT VECTORCRAFT_CONTROL_PORT=$PORT
export VECTORCRAFT_CONTROL_TOKEN=$(openssl rand -hex 32)
# what Adzim's requests may read and write: the editor's home (the person at the keyboard is never confined)
export VECTORCRAFT_AUTOMATION_READ_ROOT=$HOME VECTORCRAFT_AUTOMATION_WRITE_ROOT=$HOME
exec "$CONTENTS/MacOS/vektorkraf-engine" "$@" 2>> "$DIR/app.log"
