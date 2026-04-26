# VMP Launcher (Rust GUI MVP)

A lightweight GUI launcher for Vlad Multiplayer.

## Features

- Steam auto-detect for KSP on Windows (registry + Steam library scan)
- Manual game path selection (bypass auto-detect)
- Optional profile deploy to `GameData/VladMultiplayer`
- Optional CKAN handoff before launch
- Dry-run action for safe verification
- Status log panel for troubleshooting

## Build

```powershell
cargo build --release
```

The resulting executable is a native Windows GUI program (not a batch script):

```text
releases/vmp-launcher.exe
```

This project is configured to statically link the MSVC C runtime for better portability across Windows machines.

### Standalone release helper

You can run a one-command build script:

```powershell
powershell -ExecutionPolicy Bypass -File .\build-standalone.ps1
```

Optional clean build:

```powershell
powershell -ExecutionPolicy Bypass -File .\build-standalone.ps1 -Clean
```

The script always overwrites the same standalone binary at:

```text
releases/vmp-launcher.exe
```

## Run

Development run:

```powershell
cargo run --release
```

Direct executable:

```powershell
.\releases\vmp-launcher.exe
```

## GUI workflow

1. Set **Game Path** manually or click **Auto Detect (Steam)**.
2. Optionally set **Profile** (folder name under `profiles`).
3. Optionally enable **Run CKAN before launch**.
4. Optionally set game launch args (example: `-popupwindow`).
5. Click **Validate**, **Dry Run**, or **Launch**.

## Profile folder layout

```text
VmpLauncher/
  profiles/
    stable/
      GameData/
        VladMultiplayer/
```

When profile is set to `stable`, the launcher mirrors:

```text
profiles/stable/GameData/VladMultiplayer/
```

to:

```text
<KSP_ROOT>/GameData/VladMultiplayer/
```

## CKAN integration (MVP)

- Uses CKAN process handoff (launch CKAN, optionally wait for exit)
- Manual CKAN path supported
- Auto-find searches common Windows install paths

## Notes

- The launcher does not patch proprietary game binaries.
- Next steps can add config persistence, CKAN instance-aware CLI integration, and backup/rollback snapshots.

## Prerequisites (Windows)

- Install Rust with `rustup` (includes `cargo`)
- Install MSVC C++ Build Tools (Visual Studio Build Tools, Desktop C++ workload)
- Ensure `cargo --version` works in a new PowerShell
