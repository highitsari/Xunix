#!/usr/bin/env sh
# Reports whether the tools needed for XUNIX OS features are available.
# Safe to run on Linux and macOS. Does not install anything.

set -u

ok() { printf '[ok]      %s\n' "$1"; }
missing() { printf '[missing] %s\n' "$1"; }

if command -v python3 >/dev/null 2>&1; then
  ver=$(python3 -c 'import sys; print("%d.%d" % sys.version_info[:2])')
  major=$(python3 -c 'import sys; print(sys.version_info[0])')
  minor=$(python3 -c 'import sys; print(sys.version_info[1])')
  if [ "$major" -gt 3 ] || { [ "$major" -eq 3 ] && [ "$minor" -ge 10 ]; }; then
    ok "python3 $ver (XUNIX shell needs 3.10+)"
  else
    missing "python3 $ver is older than 3.10"
  fi
else
  missing "python3 (XUNIX shell needs 3.10+)"
fi

for tool in scrcpy adb kdeconnect-cli; do
  if command -v "$tool" >/dev/null 2>&1; then
    ok "$tool"
  else
    missing "$tool (needed for phone integration)"
  fi
done

exit 0
