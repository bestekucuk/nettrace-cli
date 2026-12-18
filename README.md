# nettrace-cli

A lightweight CLI tool written in Rust for basic network diagnostics on Windows.

## Commands

| Command | What it does |
|---|---|
| `nettrace interfaces` | Lists network interfaces and their IP addresses |
| `nettrace ping <host>` | Measures latency and packet loss (`-c` sets the packet count, default 4) |
| `nettrace dns <name>` | Resolves a domain name to its IP addresses |
| `nettrace ports` | Shows active connections, ports and the programs using them |
| `nettrace watch` | Shows live download and upload speed (`-s` sets the duration in seconds) |
| `nettrace check` | Checks the connection step by step and suggests fixes |

Example:

```text
> nettrace check
[OK] Network connection
[OK] Internet
[OK] DNS
No connection problems found.
```

## Install

**Download:** get `nettrace.exe` from the [latest release](https://github.com/bestekucuk/nettrace-cli/releases/latest) and run it in a terminal:

```powershell
.\nettrace.exe check
```

The file is not signed, so Windows may show an "unknown publisher" warning.

**Install with Cargo** from [crates.io](https://crates.io/crates/nettrace): you need [Rust](https://rustup.rs) and the Visual Studio C++ build tools.

```powershell
cargo install nettrace
```

## How it works

- `ping` and `ports` run the Windows `ping` and `netstat` commands and parse their output, so no administrator rights are needed.
- `interfaces` and `watch` use the [sysinfo](https://crates.io/crates/sysinfo) crate.
- `check` tests the network route, then internet access, then DNS, and stops at the first problem.

## Limitations

- Windows only for now.
- `ping` uses IPv4 only. Some networks block ping, so 100% loss does not always mean you are offline.
- `watch` shows total speed per interface. It does not capture or inspect packets.

## License

[MIT](LICENSE)
