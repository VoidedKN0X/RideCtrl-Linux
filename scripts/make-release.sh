#!/bin/sh
# Builds the phone release tarball: RideCtrl-Linux-<version>-aarch64-alpine.tar.gz
# (ridectrl, icon, desktop entry, install.sh).
set -eu
cd "$(dirname "$0")/.."
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
sh scripts/build-phone.sh --release
R=target/release-pkg/RideCtrl-Linux-$V-aarch64-alpine
rm -rf "$R"; mkdir -p "$R"
cp target/aarch64-unknown-linux-musl/release/ridectrl "$R/"
cp data/com.vknxworks.RideCtrl.desktop data/com.vknxworks.RideCtrl.metainfo.xml data/icons/com.vknxworks.RideCtrl.png LICENSE "$R/"
cat > "$R/install.sh" <<'INST'
#!/bin/sh
# Installs RideCtrl for the current user (no root). Run on the phone:  sh install.sh
# Needs: gtk4.0 libadwaita gnome-keyring gstreamer gst-plugins-base
#   sudo apk add gtk4.0 libadwaita gnome-keyring gstreamer gst-plugins-base
set -eu
cd "$(dirname "$0")"
mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons/hicolor/256x256/apps
install -m 755 ridectrl ~/.local/bin/
sed "s#^Exec=ridectrl#Exec=$HOME/.local/bin/ridectrl#" com.vknxworks.RideCtrl.desktop > ~/.local/share/applications/com.vknxworks.RideCtrl.desktop
install -m 644 com.vknxworks.RideCtrl.png ~/.local/share/icons/hicolor/256x256/apps/
pkill -x ridectrl 2>/dev/null || true
echo "RideCtrl installed. Open it from the app grid."
INST
chmod +x "$R/install.sh"
tar -czf "$R.tar.gz" -C target/release-pkg "$(basename "$R")"
sha256sum "$R.tar.gz" | sed 's# .*/#  #' > "$R.tar.gz.sha256"
echo "$R.tar.gz"
