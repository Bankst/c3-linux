# Build

This page tells how to build the card image and its parts from source.

## Requirements

- Linux with docker, git and zstd.
- An armv7 container runtime for the root file system. An arm64 host with
  AArch32 support runs armv7 containers natively. Another host needs
  qemu-user binfmt support (for example the `qemu-user-static` package, or
  `docker run --privileged --rm tonistiigi/binfmt --install arm`).
- About 15 GB of free disk space for the source trees and the build trees.

## Full card image

```
./build.sh --public work out
```

`--public` makes an image with the root password `root`. For your own
units, give your SSH public keys instead (or both):

```
./build.sh --keys ~/.ssh/id_ed25519.pub work out
```

`--sign <key>` also makes the update bundle `<version>.c3up`, signed with
the minisign key `<key>.key`, and the image trusts `<key>.pub`.
`--trust <file.pub>` adds more trusted keys. An image with no trusted key
accepts no update bundle ([update.md](update.md)).

```
minisign -G -W -p ~/c3/own.pub -s ~/c3/own.key
./build.sh --keys ~/.ssh/id_ed25519.pub --sign ~/c3/own work out
```

`--unit <file>` puts the EBOOT configuration block of one unit into the
image, so the image has the MAC of that unit. The file is the 4 KiB at
offset 0x80400 of a backup of the stock card:

```
dd if=stock-card.img of=unit-config.bin bs=1024 skip=$((0x80400 / 1024)) count=4
```

Never give an image with a unit block to other persons.

The image is `out/<version>.img.zst` and the bundle `out/<version>.c3up`,
each with a `.sha256` file. The version is `c3-linux-<UTC date>-<time>`
(env `VERSION`).

## Steps

`build.sh` runs these steps. Each script also runs alone.

| Step | Script | Output in `out/` |
|---|---|---|
| U-Boot | `uboot/build-uboot.sh` | `u-boot.imx`, `u-boot.env`, `u-boot.config` |
| Kernel | `kernel/build-kernel.sh` | `zImage`, `imx53-crestron-dmps3-4k-100-c.dtb`, `imx53-crestron-dmps3-4k-150-c.dtb`, `imx53-crestron-cp3n.dtb`, `kernel.config`, `kernel.release` |
| c3hwd | `c3hwd/build.sh` | `c3hwd` (static armv7 musl binary). The unit tests run first. |
| c3-update | `c3-update/build.sh` | `c3-update` (static armv7 musl binary). The unit tests run first. |
| IR controller firmware | `irc-fw/build.sh` | `irc-fw/irc-a.bin`, `irc-fw/irc-b.bin` (updates from Linux), `irc-fw/irc-swd.bin` (first load by SWD). The host tests run first. |
| Root file system | `rootfs/mkrootfs.sh` | `rootfs.tar`, `rootfs.manifest` |
| Card image | `image/mkcard.sh` (as root in the build container) | `rootfs.ext4`, `<version>.img.zst` |
| Update bundle | `build.sh` (with `--sign`) | `<version>.c3up` |

`SKIP="uboot kernel c3hwd c3-update irc-fw rootfs"` skips steps and uses the parts of an earlier run in
`out/`.

## Sources and versions

- U-Boot: the commit of `uboot/UBOOT_REV` in the fork
  github.com/tsx-mainline/u-boot, with `uboot/patches/`.
- Kernel: the commit of `kernel/KERNEL_REV` in the fork
  github.com/tsx-mainline/linux, with `kernel/patches/`.
- The tag `c3-base-1` in each fork marks the base commit, so the commit
  stays in the fork when the branch moves on.
- `tools/fetch-tree.sh` gets a base commit and applies the patches. The
  patches become commits with fixed committer data, so the commit hashes
  are the same in each build. `--src <dir>` builds another checkout
  without the fetch and the patches.
- Alpine Linux 3.24 armv7 packages, from the Alpine mirrors at build time.
- Node-RED, Dashboard 2 and their modules: the lock files in
  `rootfs/node-red/runtime/` and `rootfs/node-red/userdir/` (`npm ci`).
- c3hwd and c3-update crates: `c3hwd/Cargo.lock` and `c3-update/Cargo.lock`
  (`cargo --locked`). The Rust version is in `ci/Dockerfile.rust`.

## Build on another host

`tools/remote-build.sh` sends the repository to another host over SSH and
runs `build.sh` there:

```
BUILD_HOST=<host> tools/remote-build.sh start --public
BUILD_HOST=<host> tools/remote-build.sh status
BUILD_HOST=<host> tools/remote-build.sh fetch out
```

## Lint and CI

`ci/lint.sh` checks the shell syntax (`busybox sh -n`), the Python and
JSON files, the flows of `rootfs/mkflows.py` and the signal table.

The GitHub workflows:

- `tests.yml` (each push): the lint, the unit tests and armv7 builds of
  c3hwd and c3-update, and the tests and the build of irc-fw.
- `image.yml` (manual, or a tag `v*`): the public card image. With the
  secret `C3_UPDATE_KEY` (the minisign secret key of `keys/release.pub`,
  with no password), also the signed update bundle. The image trusts
  `keys/release.pub` in both cases. A tag also attaches the files to the
  release of the tag.

## Source of a release image

A release image contains GPL software (U-Boot, Linux, BusyBox and other
Alpine packages). Its sources are the tag of this repository, the U-Boot
and kernel base commits of `uboot/UBOOT_REV` and `kernel/KERNEL_REV`, and
the Alpine source packages of the versions in `rootfs.manifest`.
