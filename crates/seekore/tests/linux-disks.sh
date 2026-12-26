#!/bin/sh
# Runs the live tests on Linux on several kinds of disks, which it makes as images in files and takes away again: as a
# normal user (inotify), with only few watches, and as root (fanotify).
#
# sudo sh linux-disks.sh <the live test program> <name of a normal user> [ext4 btrfs xfs f2fs exfat vfat ntfs3]
set -u
live=$(realpath "$1"); user=$2; shift 2
kinds=${*:-btrfs xfs f2fs exfat vfat}
dir=$(mktemp -d /var/tmp/seekore-disks-XXXXXX)
chmod 755 "$dir"
watches=$(cat /proc/sys/fs/inotify/max_user_watches)

end() {
    echo "$watches" > /proc/sys/fs/inotify/max_user_watches
    for k in $kinds few; do umount "$dir/$k" 2>/dev/null; done
    rm -rf "$dir"
}
trap end EXIT INT TERM

make() { # <kind> <folder>
    truncate -s 600M "$dir/$2.img"
    own="uid=$(id -u "$user"),gid=$(id -g "$user")"
    case $1 in
        exfat | vfat) mkfs.$1 "$dir/$2.img" > /dev/null; how="-o loop,$own" ;;
        btrfs | xfs | f2fs) mkfs.$1 -q -f "$dir/$2.img" > /dev/null 2>&1 || mkfs.$1 -f "$dir/$2.img" > /dev/null; how="-o loop" ;;
        ntfs3) mkfs.ntfs -q -F "$dir/$2.img" > /dev/null; how="-o loop,$own" ;;
        *) mkfs.$1 -q "$dir/$2.img" > /dev/null; how="-o loop" ;;
    esac
    mkdir "$dir/$2"
    mount -t "$1" $how "$dir/$2.img" "$dir/$2" || return 1
    mkdir "$dir/$2/user" "$dir/$2/root"
    chown "$user" "$dir/$2/user" 2>/dev/null
    true
}

say() { # <title> <file>
    echo "== $1"
    grep -E "up to date|panicked|FAILED|test result|missed|back after" "$2" | sed -E 's|^[^ ]*/seekore-live-[0-9]+-||' | cut -c1-200
}

for k in $kinds; do
    make "$k" "$k" || { echo "== $k can't be made here"; continue; }
    (su "$user" -c "LIVE_DIR=$dir/$k/user MORE=${MORE:-1} timeout 250 $live --nocapture" > "$dir/$k-user.log" 2>&1) &
    (LIVE_DIR=$dir/$k/root MORE=${MORE:-1} timeout 250 "$live" --nocapture > "$dir/$k-root.log" 2>&1) &
done
wait
for k in $kinds; do
    [ -f "$dir/$k-user.log" ] && say "$k, a normal user" "$dir/$k-user.log" && say "$k, root" "$dir/$k-root.log"
done

# Only a few watches: most folders have to be looked at again and again.
make ext4 few
echo 40 > /proc/sys/fs/inotify/max_user_watches
su "$user" -c "SEEKORE_LOOK=100 LIVE_DIR=$dir/few/user MORE=${MORE:-1} timeout 250 $live --nocapture" > "$dir/few.log" 2>&1
echo "$watches" > /proc/sys/fs/inotify/max_user_watches
say "ext4, a normal user with 40 watches" "$dir/few.log"
