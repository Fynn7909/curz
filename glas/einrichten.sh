#!/bin/bash
# Richtet Liquid Glass und Blur ein: holt die Bauwerkzeuge, baut den KWin-Zusatz und meldet ihn bei Plasma an.
# Curz öffnet das in einem Terminal, es geht aber auch von Hand.
set -euo pipefail
hier=$(cd "$(dirname "$0")" && pwd)
ende() { [ ! -t 0 ] || read -rp "Enter schließt das Fenster. " _; }
trap 'echo; echo "Das hat nicht geklappt. Oft hilft es, das System zu aktualisieren, neu zu starten und es noch einmal zu versuchen."; ende' ERR
. /etc/os-release
if [ "$ID" != fedora ] || [ -e /run/ostree-booted ]; then
    echo "Das Glas gibt es bisher nur für das normale Fedora mit KDE Plasma."; ende; exit 1
fi
fehlt=()
for p in cmake gcc-c++ cpio qt6-qtbase-devel qt6-qtdeclarative-devel kf6-kconfig-devel kf6-kcoreaddons-devel kf6-kwindowsystem-devel libepoxy-devel libdrm-devel wayland-devel; do
    rpm -q "$p" >/dev/null || fehlt+=("$p")
done
if [ ${#fehlt[@]} -gt 0 ]; then
    echo "Zum Bauen fehlen noch ein paar Werkzeuge von Fedora. Dafür braucht es dein Passwort (beim Tippen sieht man nichts)."
    sudo dnf install -y "${fehlt[@]}"
fi
echo "Der Zusatz wird gebaut, das dauert etwa eine Minute."
"$hier/bauen.sh"
# In diesem Ordner sucht Plasma sonst nicht, es liest ihn beim Anmelden.
mkdir -p ~/.config/plasma-workspace/env
echo 'export QT_PLUGIN_PATH="$HOME/.local/lib64/qt6/plugins${QT_PLUGIN_PATH:+:$QT_PLUGIN_PATH}"' > ~/.config/plasma-workspace/env/curz.sh
rm -f ~/.config/zeiger-ohne-glas
echo
if dbus-send --session --print-reply --dest=org.kde.KWin /Effects org.freedesktop.DBus.Properties.Get string:org.kde.kwin.Effects string:loadedEffects 2>/dev/null | grep -q zeigerglas; then
    echo "Fertig, das Glas läuft schon."
else
    echo "Fertig. Jetzt einmal ab- und wieder anmelden, dann läuft das Glas."
fi
ende
