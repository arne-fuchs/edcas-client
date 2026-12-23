<div align="center">

<img src="assets/graphics/logo/edcas_128.png" alt="EDCAS logo" width="128">

# EDCAS client

**Elite Dangerous Commander Assistant System, the desktop client**

[Website](https://edcas.de) · [Downloads](https://edcas.de/client) · [Discord](https://discord.gg/T623MPQvja) · [Issues](https://github.com/arne-fuchs/edcas-client/issues) · [Ko-fi](https://ko-fi.com/cmdrfexx)

</div>

## This repository is a mirror

The client is developed in another repository. This one is a read-only copy of the
client's source, written here automatically with every release: one commit per release,
the same files as the source code download on [edcas.de/client](https://edcas.de/client).

- **Commits made here are overwritten** by the next release, and pull requests cannot be
  merged here. Found a bug or have a change in mind? Open an
  [issue](https://github.com/arne-fuchs/edcas-client/issues) or come to the
  [Discord](https://discord.gg/T623MPQvja); a patch attached there is welcome.
- **The older branches** (`master`, `egui`, `archive/source-snapshot`) are the client as it
  was before the move and are no longer updated.

## Where to find what

| You want | Go to |
|---|---|
| A ready-to-use build (Linux, Windows, `.deb`, Arch package), each with its SHA-256 | [edcas.de/client](https://edcas.de/client) |
| The client's manual: what it does and how to set it up | [`crates/client/README.md`](crates/client/README.md) |
| The galaxy explorer (systems, bodies, stations, factions, markets) | [edcas.de](https://edcas.de) |
| Help with the install, bug reports, feature requests, news of every build | [EDCAS Discord](https://discord.gg/T623MPQvja) |
| To report a bug in writing | [Issues](https://github.com/arne-fuchs/edcas-client/issues) |
| To support the servers and the work | [Ko-fi](https://ko-fi.com/cmdrfexx) |

## What is in here

- `crates/client`: the client (`edcas-client`), a desktop application in Rust.
- `crates/common`: `edcas-common`, the types the client shares with the rest of EDCAS.
- `crates/client/shader_mods`: the visual mods the client installs into the game on
  request (HLSL shaders and a [3DMigoto](https://github.com/bo3b/3Dmigoto) ini), which the
  binary embeds.

The EDCAS server and the web site are not part of this repository.

## Build

Rust stable; `crates/client/README.md` ("Install") names the packages a Linux build needs.

    cargo build --release -p edcas-client

The binary is `target/release/edcas-client`.

## Licence

Apache-2.0, see [`LICENSE`](LICENSE).
