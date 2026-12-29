#!/bin/bash
# Admin installation on hq-mac only, outside the GitHub runner.
set -euo pipefail
test "$(id -un)" = serokell-deploy
test -s "$HOME/.rr-signing/rr.ed25519"
test -s "$HOME/.rr-signing/apple.env"
./ci/sparkle.sh
root=/Library/RRDiagnostics/Signing
label=io.github.jagajaga.rr-sign
plist=/Library/LaunchDaemons/$label.plist
plutil -lint ci/signer.plist Mac/Info.plist
sudo -n install -d -o root -g wheel -m 755 "$root"
sudo -n install -d -o serokell-deploy -g rr-ci -m 730 "$root/inbox"
sudo -n install -d -o serokell-deploy -g rr-ci -m 750 "$root/outbox"
sudo -n touch "$root/signer.log"
sudo -n chown serokell-deploy:staff "$root/signer.log"
sudo -n chmod 600 "$root/signer.log"
sudo -n install -o root -g wheel -m 644 Mac/Info.plist LICENSE ci/sign_release.py "$root/"
sudo -n install -o root -g wheel -m 644 ci/signer.plist "$plist"
sudo -n install -d -o root -g wheel -m 755 "$root/spark"
sudo -n tar -xf out/Sparkle-2.11.1.tar.xz -C "$root/spark" Sparkle.framework LICENSE bin/sign_update
sudo -n chown -Rh root:wheel "$root/spark"
sudo -n chmod -R go-w "$root/spark"
if sudo -n launchctl print "system/$label" >/dev/null 2>&1; then
  sudo -n launchctl bootout "system/$label"
fi
sudo -n launchctl bootstrap system "$plist"
