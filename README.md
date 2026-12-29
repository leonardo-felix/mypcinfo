# mypcinfo

Records the hardware identifiers of a Linux PC and shows what changed between two records.

## Install

Download the [latest release](../../releases/latest) (x86_64), then extract it:

```sh
tar -xzf mypcinfo-linux-x86_64.tar.gz
cd mypcinfo-linux-x86_64
```

Requires `sudo`, `dmidecode` and `ethtool`. NVIDIA GPUs also need `nvidia-smi`.

## Use

```sh
./mypcinfo                           # Show an overview
./mypcinfo save old.txt              # Save the identifiers
./mypcinfo compare old.txt new.txt   # Compare two files
```

`save` asks for your `sudo` password to read the memory and motherboard serial numbers.

Saved files contain serial numbers. Do not publish them.

## Identifiers

| Part | Identifier |
|---|---|
| Disks, memory, motherboard, battery | Serial number |
| NVIDIA GPU | Unique ID |
| Network | Permanent address |
| Screen | Model, date and serial number |
| CPU, PCI and built-in USB devices | Model only |

Without an NVIDIA GPU, `save` reports the file as incomplete. The other items are still correct.

## Build

```sh
cargo build --release
```

## Release

1. Increase `version` in `Cargo.toml` and run `cargo build`.
2. Commit and push.
3. Run the **Release** workflow on GitHub, or push a matching tag such as `v0.2.0`.
