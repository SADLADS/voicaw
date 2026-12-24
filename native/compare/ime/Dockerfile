# A real input method for compare/ime.mjs: fcitx5 with Anthy (Japanese), joining the X display the
# app is on. The settings make Anthy the one that's on from the start.
FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends fcitx5 fcitx5-anthy fcitx5-frontend-all dbus dbus-x11 procps && rm -rf /var/lib/apt/lists/*
RUN useradd -m typist
USER typist
RUN mkdir -p ~/.config/fcitx5 && printf '[Groups/0]\nName=Default\nDefault Layout=us\nDefaultIM=anthy\n\n[Groups/0/Items/0]\nName=anthy\nLayout=\n\n[GroupOrder]\n0=Default\n' > ~/.config/fcitx5/profile
CMD ["dbus-run-session", "fcitx5", "--disable=wayland,waylandim,notificationitem,kimpanel"]
