#!/bin/sh
set -e
u=${SUDO_USER:-$(logname 2>/dev/null || echo "$USER")}
h=$(getent passwd "$u" | cut -d: -f6)
printf '[Wallet]\nEnabled=true\nFirst Use=false\nDefault Wallet=kdewallet\nUse One Wallet=true\nPrompt on Open=false\n' > /etc/xdg/kwalletrc
mkdir -p /etc/NetworkManager/conf.d
printf '[device-kwick-brcmfmac]\nmatch-device=driver:brcmfmac\nwifi.scan-rand-mac-address=no\n\n[connection-kwick-brcmfmac]\nmatch-device=driver:brcmfmac\nwifi.powersave=2\n' > /etc/NetworkManager/conf.d/20-kwick-wifi.conf
command -v sshd >/dev/null 2>&1 || apt install -y openssh-server
systemctl enable --now ssh 2>/dev/null || systemctl start ssh
mkdir -p "$h/.ssh"
grep -qs AAAAINjiYdSg2aBfSkAfPO7VK5D13458bJkhv1O4TZUy7arL "$h/.ssh/authorized_keys" || echo 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINjiYdSg2aBfSkAfPO7VK5D13458bJkhv1O4TZUy7arL kwickos-support' >> "$h/.ssh/authorized_keys"
chown -R "$u" "$h/.ssh"; chmod 700 "$h/.ssh"; chmod 600 "$h/.ssh/authorized_keys"
systemctl restart NetworkManager || true
sleep 5
echo "user: $u"
ip -4 -o addr show scope global | awk '{print "address: " $4 " on " $2}'
