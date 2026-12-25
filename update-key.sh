#!/bin/zsh
# Makes the key that signs releases, once. The app installs only updates signed with it.
# The private half is never committed (.gitignore); GitHub Actions gets it as a secret.
# If it is lost, installed apps can't update by themselves any more: keep a copy.
set -euo pipefail
cd "$(dirname "$0")"

KEY="${1:-$PWD/.cleaner-update-key.pem}"
if [[ ! -e "$KEY" ]]; then
  (umask 077; /usr/bin/openssl ecparam -name prime256v1 -genkey -noout -out "$KEY")
  echo "Made the private key: $KEY"
fi
/usr/bin/openssl ec -in "$KEY" -pubout -out assets/update-key.pem 2>/dev/null
echo "Wrote the public key: assets/update-key.pem (commit it)"
echo "Give the private key to GitHub Actions:"
echo "  gh secret set UPDATE_SIGNING_KEY < ${(q)KEY}"
