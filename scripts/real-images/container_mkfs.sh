#!/bin/sh
# Runs inside a distribution container: installs its dosfstools, prints the version
# and formats empty images into /w named TAG_*.img (the host fills and reads them).
TAG=$1
if command -v dnf >/dev/null; then dnf -y -q install dosfstools >/dev/null 2>&1 || dnf -y install dosfstools >/dev/null 2>&1
elif command -v apt-get >/dev/null; then apt-get update -qq >/dev/null 2>&1; DEBIAN_FRONTEND=noninteractive apt-get install -y -qq dosfstools >/dev/null 2>&1
elif command -v zypper >/dev/null; then zypper -n -q install dosfstools >/dev/null 2>&1
elif command -v pacman >/dev/null; then pacman -Sy --noconfirm dosfstools >/dev/null 2>&1
elif command -v apk >/dev/null; then apk add -q dosfstools >/dev/null 2>&1; fi
export PATH=$PATH:/usr/sbin:/sbin
{ cat /etc/os-release | grep -E '^(PRETTY_NAME)='; mkfs.fat 2>&1 | head -1
  (rpm -q dosfstools 2>/dev/null || dpkg-query -W dosfstools 2>/dev/null || pacman -Q dosfstools 2>/dev/null || apk info -e dosfstools 2>/dev/null || true); } > /w/$TAG.version
mk() { n=$1; sz=$2; shift 2; rm -f /w/${TAG}_$n.img; truncate -s $sz /w/${TAG}_$n.img; mkfs.fat "$@" /w/${TAG}_$n.img > /w/${TAG}_$n.mkfs 2>&1 || rm -f /w/${TAG}_$n.img; }
mk f12 16M -F 12
mk f16 64M -F 16
mk f32 160M -F 32
mk f32_4k 260M -F 32 -S 4096 -s 1
mk f32_s8 100M -F 32 -s 8
mk f32_f1 100M -F 32 -f 1
mk f32_R64 100M -F 32 -R 64
mk f16_r128 64M -F 16 -r 128
mk f12_S2k 16M -F 12 -S 2048
