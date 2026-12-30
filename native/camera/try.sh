#!/bin/bash
# camera/tests/pretend.rs with the kernel's pretend cameras (vivid). They'd need root and stay on the computer, so
# it's in a virtual machine: this computer's kernel, from its own files, in QEMU, in Docker. Takes about a minute.
set -euo pipefail
cd "$(dirname "$0")/.."
. ./env.sh
program=$(cargo test -q -p voicaw-camera --test pretend --no-run --message-format=json |
  python3 -c 'import json,sys
for line in sys.stdin:
  it = json.loads(line)
  if it.get("executable") and it["target"]["name"] == "pretend": print(it["executable"])')
room=$(mktemp -d)
trap 'rm -rf "$room"' EXIT
mkdir -p "$room"/disk/{bin,dev,proc,sys,modules,tmp}
cp /usr/bin/busybox "$room/disk/bin/"
cp "$program" "$room/disk/pretend"
# What they need, busybox too.
{ ldd "$program"; ldd /usr/bin/busybox || true; } | grep -o '/[^ ]*' | sort -u | while read -r file; do
  install -D "$file" "$room/disk$file"
done
number=100
/usr/sbin/modprobe --show-depends vivid | while read -r _ file _; do
  number=$((number + 1))
  xz -dc "$file" > "$room/disk/modules/$number-$(basename "${file%.ko.xz}").ko"
done
cat > "$room/disk/init" <<'INIT'
#!/bin/busybox sh
/bin/busybox mount -t proc proc /proc
/bin/busybox mount -t sysfs sys /sys
/bin/busybox mount -t devtmpfs dev /dev
for module in /modules/*; do
  case $module in
    *vivid*) /bin/busybox insmod "$module" n_devs=2 node_types=0x1,0x1 num_inputs=1,1 input_types=0,0 ;;
    *) /bin/busybox insmod "$module" ;;
  esac
done
RUST_BACKTRACE=1 /pretend --ignored --nocapture && echo ALL-IS-WELL
/bin/busybox poweroff -f
INIT
chmod +x "$room/disk/init"
(cd "$room/disk" && find . | cpio -o -H newc --quiet | gzip -1) > "$room/disk.gz"
cp "/boot/vmlinuz-$(uname -r)" "$room/kernel"
docker build -q -t voicaw-native-vm - > /dev/null <<'IMAGE'
FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends qemu-system-x86 && rm -rf /var/lib/apt/lists/*
IMAGE
timeout 100 docker run --rm --network none --device /dev/kvm --memory 2g --cpus 2 -v "$room:/room:ro" voicaw-native-vm \
  qemu-system-x86_64 -enable-kvm -cpu host -smp 2 -m 1024 -nographic -no-reboot -nic none \
  -kernel /room/kernel -initrd /room/disk.gz -append 'console=ttyS0 quiet panic=-1' | tee "$room/said"
grep -q ALL-IS-WELL "$room/said"
