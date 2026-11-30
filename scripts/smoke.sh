#!/usr/bin/env bash
# Smoke-test a real hitokage through hitokagec: start, status, reload N times, status, stop.
#
# The bar runs as its own instance (HITOKAGE_INSTANCE, default "smoke"), so it never reaches
# your daily bar's control pipe or komorebi events. It still shares the screen, the reserved
# work area and komorebi with every other bar, so the script first takes the machine's single
# test slot, a lock directory holding the Windows PID of the script that owns it.
#
# usage: scripts/smoke.sh [reloads] [example...]
#   reloads  reloads per example (default 3)
#   example  config directories under examples/ (default: minimal testbench)
# env: HITOKAGE_INSTANCE (default smoke), BIN (directory holding hitokagec.exe, default target/debug)
#
# Needs Git Bash or MSYS2 bash on Windows. Build first; `mise run smoke` does both.
set -u

# The Windows paths (pwd -W) and Windows PIDs (/proc/$$/winpid) below exist only in MSYS bash.
[ -r /proc/$$/winpid ] || {
  echo "smoke: needs Git Bash or MSYS2 bash (this bash has no /proc/\$\$/winpid); try: mise run smoke" >&2
  exit 2
}

usage() {
  echo "usage: scripts/smoke.sh [reloads] [example...]" >&2
  exit 2
}

reloads=${1:-3}
[[ $reloads =~ ^[0-9]+$ ]] || usage
[ $# -gt 0 ] && shift
examples=("$@")
[ ${#examples[@]} -gt 0 ] || examples=(minimal testbench)

# Windows-form paths: hitokage.exe is a native program and does not read /c/... paths.
repo=$(cd "$(dirname "$0")/.." && pwd -W)
hitokagec="${BIN:-$repo/target/debug}/hitokagec.exe"
export HITOKAGE_INSTANCE=${HITOKAGE_INSTANCE:-smoke}
slot="${LOCALAPPDATA:-/tmp}/hitokage/test-slot.lock"
logs="$repo/target/smoke"
my_pid=$(cat /proc/$$/winpid)
holding_slot=""
started=""

for example in "${examples[@]}"; do
  [ -f "$repo/examples/$example/init.lua" ] && continue
  available=()
  for init in "$repo"/examples/*/init.lua; do
    init=${init%/init.lua}
    available+=("${init##*/}")
  done
  echo "smoke: no example '$example' (no examples/$example/init.lua); available: ${available[*]}" >&2
  exit 2
done

[ -x "$hitokagec" ] || {
  echo "no $hitokagec; build first: cargo build -p hitokage -p hitokagec" >&2
  exit 2
}

windows_pid_alive() {
  tasklist //FI "PID eq $1" //NH 2>/dev/null | grep -q " $1 "
}

slot_busy() {
  echo "smoke: the test slot is $1 ($slot)." >&2
  echo "smoke: wait for that run, or delete the directory if that process is gone." >&2
  exit 2
}

lost_race() {
  echo "smoke: the test slot changed while this run was taking it; try again" >&2
  exit 2
}

take_slot() {
  mkdir -p "$(dirname "$slot")"
  if mkdir "$slot" 2>/dev/null; then
    echo "$my_pid" >"$slot/pid"
  else
    reclaim_slot
  fi
  holding_slot=1
}

# Take over a slot whose holder is gone: its pid is dead, or it has had no pid file for 60s (a
# run killed between mkdir and writing its pid). The slot directory stays in place throughout, so
# no other run can mkdir it meanwhile. The pid file is claimed by an atomic rename or an O_EXCL
# create (set -C), so of two runs reclaiming the same slot only one wins.
reclaim_slot() {
  local holder mtime age
  holder=$(cat "$slot/pid" 2>/dev/null)
  if [ -n "$holder" ]; then
    windows_pid_alive "$holder" && slot_busy "held by pid $holder"
    # Another run may have reclaimed the slot since we read it: move the pid file aside and check
    # it still names the dead pid; if not, put it back.
    mv "$slot/pid" "$slot/pid.$my_pid" 2>/dev/null || lost_race
    if [ "$(cat "$slot/pid.$my_pid" 2>/dev/null)" != "$holder" ]; then
      mv "$slot/pid.$my_pid" "$slot/pid" 2>/dev/null
      lost_race
    fi
    rm "$slot/pid.$my_pid"
    echo "smoke: reclaiming the test slot from dead pid $holder"
  else
    mtime=$(stat -c %Y "$slot" 2>/dev/null) || lost_race
    age=$(($(date +%s) - mtime))
    [ "$age" -ge 60 ] || slot_busy "being taken by another run that has not written its pid yet"
    echo "smoke: reclaiming the test slot: no pid file for ${age}s (a run was killed before writing it)"
  fi
  (set -C && echo "$my_pid" >"$slot/pid") 2>/dev/null || lost_race
}

# Wait up to 10s for our instance's control pipe to close.
wait_gone() {
  local i
  for i in $(seq 1 20); do
    if ! "$hitokagec" ping >/dev/null 2>&1; then
      started=""
      return 0
    fi
    sleep 0.5
  done
  return 1
}

# Stop the instance this script started, and only that one.
stop_ours() {
  [ -n "$started" ] || return 0
  "$hitokagec" stop >/dev/null 2>&1
  wait_gone
}

cleanup() {
  stop_ours
  if [ -n "$holding_slot" ] && [ "$(cat "$slot/pid" 2>/dev/null)" = "$my_pid" ]; then
    rm -rf "$slot"
  fi
}
trap cleanup EXIT
trap 'exit 130' INT TERM

# Report a failed check with the end of the bar's output and log. Uses $example and $barlog.
fail() {
  echo "FAIL: $example: $*"
  echo "---- last bar output ($barlog)"
  tail -n 20 "$barlog"
  echo "---- hitokagec log"
  "$hitokagec" log --once 2>/dev/null | tail -n 20
  echo "----"
}

run_example() {
  example=$1
  barlog="$logs/$example.log"
  export HITOKAGE_CONFIG_HOME="$repo/examples/$example"
  echo "== $example (instance $HITOKAGE_INSTANCE, $reloads reloads)"

  if "$hitokagec" ping >/dev/null 2>&1; then
    echo "FAIL: $example: instance $HITOKAGE_INSTANCE is already running and this script did not start it"
    return 1
  fi

  # --verbose keeps the bar attached, so its stdout and stderr land in $barlog. A panic on a
  # worker thread reaches only stderr, not hitokagec log.
  "$hitokagec" --verbose start >"$barlog" 2>&1 || {
    fail "start exited non-zero"
    return 1
  }
  started=1
  sleep 3

  local status
  status=$("$hitokagec" status) || {
    fail "status after start"
    return 1
  }
  echo "$status"
  grep -Eq '^bar_count: *[1-9]' <<<"$status" || {
    fail "no bars after start"
    return 1
  }

  local i
  for i in $(seq 1 "$reloads"); do
    "$hitokagec" reload || {
      fail "reload $i exited non-zero"
      return 1
    }
    sleep 3
    "$hitokagec" status >/dev/null || {
      fail "status after reload $i (instance died?)"
      return 1
    }
  done
  echo "ok: $reloads reloads, still answering"

  if "$hitokagec" log --once 2>/dev/null | grep -Eq 'panic|fatal'; then
    fail "panic or fatal in hitokagec log"
    return 1
  fi
  if grep -q 'panicked at' "$barlog"; then
    fail "panic in the bar's stderr"
    return 1
  fi
  echo "ok: no panic in hitokagec log or the bar's stderr"

  "$hitokagec" stop || {
    fail "stop exited non-zero"
    return 1
  }
  wait_gone || {
    fail "still answering 10s after stop"
    return 1
  }
  echo "ok: stopped"
}

take_slot
mkdir -p "$logs"
echo "smoke: test slot taken ($slot); bar output goes to $logs"

passed=()
failed=()
for example in "${examples[@]}"; do
  if run_example "$example"; then
    passed+=("$example")
  else
    failed+=("$example")
  fi
  stop_ours
done

echo "== summary: passed: ${passed[*]:-none}; failed: ${failed[*]:-none}; logs: $logs"
[ ${#failed[@]} -eq 0 ]
