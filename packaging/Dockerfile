# Compilation des binaires et des paquets deb et rpm de KidWarden.
# Debian 12 : glibc 2.36, donc des binaires utilisables sur toutes les
# distributions visées (comme la CI).
FROM rust:1-bookworm
RUN apt-get update -qq \
 && apt-get install -y -qq --no-install-recommends \
      libwebkit2gtk-4.1-dev libsoup-3.0-dev librsvg2-dev build-essential \
      dpkg-dev rpm file \
 && rm -rf /var/lib/apt/lists/*
