#!/bin/sh
# Can a disk be unmounted on Linux while it is indexed, and is it watched again once it is back?
#
# sudo sh linux-unmount.sh <the example program `seek`> <name of a normal user>
set -u
seek=$(realpath "$1"); user=$2
dir=$(mktemp -d /var/tmp/seekore-unmount-XXXXXX)
chmod 755 "$dir"
trap 'umount "$dir/disk" 2>/dev/null; rm -rf "$dir"' EXIT INT TERM
truncate -s 100M "$dir/img"
mkfs.ext4 -q "$dir/img"
mkdir "$dir/disk"
fails=0

check() { # <what> <yes or no>
    echo "$2: $1"
    [ "$2" = yes ] || fails=$((fails + 1))
}

try() { # <title> <who> <let go after>
    echo "== $1"
    mount -o loop "$dir/img" "$dir/disk"
    chown "$user" "$dir/disk"
    su "$2" -c "touch $dir/disk/first-$2 && timeout 60 $seek watch $dir/disk 14 $3" > "$dir/log" 2>&1 &
    sleep 3
    if [ -n "$3" ]; then sleep 2; fi
    umount "$dir/disk" 2> "$dir/why" && ok=yes || ok=no
    check "it can be unmounted $(cat "$dir/why")" $ok
    [ $ok = yes ] || umount -l "$dir/disk"
    sleep 4
    mount -o loop "$dir/img" "$dir/disk"
    sleep 3
    su "$2" -c "touch $dir/disk/second-$2"
    wait
    grep -q "Away" "$dir/log" && ok=yes || ok=no; check "it was missed" $ok
    grep -q "second-$2" "$dir/log" && ok=yes || ok=no; check "it was watched again" $ok
    grep -E "let go|panicked" "$dir/log"
    umount "$dir/disk"
}

try "a normal user (inotify)" "$user" ""
try "a normal user, let go before" "$user" 4
try "root (fanotify), let go before" root 4
[ $fails = 0 ] && echo PASS || echo "FAIL: $fails"
