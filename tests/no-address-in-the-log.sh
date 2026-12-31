#!/usr/bin/env bash
# An address somebody asks the door for can hold a secret. None stands in what the image $1 writes,
# nor in any file its container or its state keeps: while it guards nothing, while the media server
# is gone, answers and hangs up half-way, and where the path is refused.
set -euo pipefail
image="$1"
network=door-log-check
work="$(mktemp -d)"
trap 'docker rm -f door-log-check media >/dev/null 2>&1; docker network rm "$network" >/dev/null 2>&1' EXIT
docker network create "$network" >/dev/null
mkdir "$work/config" "$work/state"
at=http://127.0.0.1:18096

media() {
  local program="$1"
  docker rm -f media >/dev/null 2>&1 || true
  [[ -n "$program" ]] || return 0
  docker run -d --name media --network "$network" docker.io/library/python:3.13-alpine python3 -u -c "$program" >/dev/null
  for _ in $(seq 1 30); do
    docker exec media python3 -c 'import socket; socket.create_connection(("127.0.0.1", 80), 1)' 2>/dev/null && return 0
    sleep 1
  done
  echo "::error::the media server did not start"
  exit 1
}

answers='
import http.server
class Answer(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(302)
        self.send_header("Location", self.path)
        self.send_header("Content-Length", "0")
        self.end_headers()
    do_POST = do_GET
http.server.HTTPServer(("", 80), Answer).serve_forever()'
hangs_up='
import socket
listening = socket.create_server(("", 80))
while True:
    asked, _ = listening.accept()
    asked.recv(10)
    asked.close()'

stands() {
  local secret="$1"
  [[ "$({ docker logs door-log-check 2>&1; docker export door-log-check; cat "$work"/*/*; } | grep -acF "$secret")" -gt 0 ]]
}

kept_out() {
  local secret="$1" expected="$2" status
  for path in "/invitation/$secret" "/invitation/$secret?key=$secret"; do
    status="$(curl -s -m 20 -o /dev/null -w '%{http_code}' -e "$at$path" "$at$path")"
    [[ "$status" = "$expected" ]] || { echo "::error::$secret answered $status, not $expected"; exit 1; }
  done
  curl -s -m 20 -o /dev/null -d "secret=$secret" "$at/invitation/$secret" || true
  sleep 1
  if stands "$secret"; then
    echo "::error::an address stands in what the door writes or keeps"
    exit 1
  fi
}

starts() {
  local status
  docker rm -f door-log-check >/dev/null 2>&1 || true
  docker run -d --name door-log-check --network "$network" --user "$(id -u):$(id -g)" --read-only \
    --cap-drop ALL --security-opt no-new-privileges -p 127.0.0.1:18096:8096 \
    -v "$work/config:/config:ro" -v "$work/state:/state" "$image" >/dev/null
  for _ in $(seq 1 30); do
    status="$(curl -s -m 2 -o /dev/null -w '%{http_code}' "$at/invitation/refused-")" || true
    [[ "$status" = 503 || "$status" = 403 ]] && return 0
    sleep 1
  done
  docker logs door-log-check
  echo "::error::the door did not start: it answered $status"
  exit 1
}

touch "$work/config/none"
starts
kept_out "unguarded-4f9a1c" 503

cp tests/guard.json "$work/state/guard.json"
chmod 600 "$work/state/guard.json"
starts
kept_out "gone-4f9a1c" 502
docker logs door-log-check 2>&1 | grep -cF "media is not reached" >/dev/null \
  || { echo "::error::the door never said the media server is gone, so this proves nothing"; exit 1; }
kept_out "refused-4f9a1c" 403
media "$answers"
kept_out "answered-4f9a1c" 302
media "$hangs_up"
kept_out "hung-up-4f9a1c" 502
echo "no address in what the door writes or keeps"
