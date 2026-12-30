# For compare/desktop.py, overlay.py and asked.py: a small real desktop (Xfce's panel and notifications), and Sway for
# Wayland, to try ours on.
FROM debian:trixie-slim
RUN apt-get update \
  && apt-get install -y --no-install-recommends xvfb xfwm4 xfce4-panel xfce4-notifyd xfconf dbus-x11 dbus-bin \
    xdotool x11-utils x11-xkb-utils imagemagick python3 fonts-noto-core fonts-noto-color-emoji adwaita-icon-theme \
    libxcb1 libxkbcommon0 libxkbcommon-x11-0 mesa-vulkan-drivers libasound2t64 \
    sway grim wtype swaybg pipewire wireplumber xdg-desktop-portal xdg-desktop-portal-wlr \
  && rm -rf /var/lib/apt/lists/*
# D-Bus wants whoever uses it to have a name.
RUN useradd -m -u 1000 someone
