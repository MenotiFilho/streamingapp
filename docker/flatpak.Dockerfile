# flatpak-builder, for `scripts/linux/flatpak.sh`. The runtimes are not in the
# image: they are downloaded once into a named volume.
FROM fedora:43
RUN dnf -y --setopt=install_weak_deps=False install \
      flatpak flatpak-builder git-core patch elfutils unzip bzip2 xz ostree appstream \
      appstream-compose librsvg2 gdk-pixbuf2 \
 && dnf clean all
