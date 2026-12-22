#!/bin/sh
set -eu

app=$1
"$app" --register-only

# Installer replaces the bundle on disk while the old executable can remain mapped.
# Restrict the restart to this installed copy in the login user's session.
uid=$(/usr/bin/id -u)
pids=$(/usr/bin/pgrep -U "$uid" -x AxRime || :)
restart=false
for pid in $pids; do
    [ "$(/bin/ps -p "$pid" -o comm=)" = "$app" ] || continue
    /bin/kill -TERM "$pid" 2>/dev/null || continue
    restart=true
    attempts=0
    while [ "$(/bin/ps -p "$pid" -o comm=)" = "$app" ]; do
        attempts=$((attempts + 1))
        if [ "$attempts" -ge 20 ]; then
            printf '%s\n' 'The previous AxRime process is still running.' >&2
            exit 1
        fi
        /bin/sleep 0.1
    done
done

if [ "$restart" = true ]; then
    for pid in $(/usr/bin/pgrep -U "$uid" -x AxRime || :); do
        [ "$(/bin/ps -p "$pid" -o comm=)" != "$app" ] || exit 0
    done
    # LaunchServices can still reference the terminated instance after it exits.
    /usr/bin/open -g -n "${app%/Contents/MacOS/AxRime}"
    printf '%s\n' 'Relaunched AxRime in the current login session.'
fi
