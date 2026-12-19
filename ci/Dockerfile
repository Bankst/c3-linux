# Build tools for U-Boot and the kernel (armv7 cross compiler, mkimage,
# dtc), for the card image (sfdisk, mke2fs, mkfs.vfat, mtools) and for the
# update bundle (minisign). The root file system builds in an armv7 Alpine
# container, c3hwd and c3-update in ci/Dockerfile.rust.
FROM debian:trixie
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
      gcc-arm-linux-gnueabihf binutils-arm-linux-gnueabihf build-essential \
      bc bison flex libssl-dev libelf-dev libgnutls28-dev uuid-dev cpio xz-utils zstd kmod \
      u-boot-tools device-tree-compiler python3 python3-dev python3-setuptools swig \
      git ca-certificates file rsync openssl \
      fdisk dosfstools mtools gzip e2fsprogs minisign \
    && rm -rf /var/lib/apt/lists/*
ENV ARCH=arm CROSS_COMPILE=arm-linux-gnueabihf-
WORKDIR /work
