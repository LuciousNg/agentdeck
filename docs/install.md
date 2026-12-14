# Installation

AgentDeck is a single executable with no runtime dependencies. It supports Windows (x86_64) and Ubuntu Linux (x86_64).

## From a Release Archive

Download the archive for your platform and its `.sha256` file from the GitHub Releases page of the repository.

### Windows

1. Verify the checksum in PowerShell and compare it with the `.sha256` file:

   ```powershell
   (Get-FileHash .\agentdeck-v0.3.1-x86_64-pc-windows-msvc.zip -Algorithm SHA256).Hash.ToLower()
   ```

2. Extract the archive and move `agentdeck.exe` to a folder on your `PATH`, for example `%LOCALAPPDATA%\Programs\agentdeck`. Add that folder to the user `PATH` in System Properties if it is not there yet.
3. Open a new terminal and run `agentdeck --version`.

### Ubuntu

```bash
sha256sum -c agentdeck-v0.3.1-x86_64-unknown-linux-gnu.tar.gz.sha256
tar xzf agentdeck-v0.3.1-x86_64-unknown-linux-gnu.tar.gz
install -m 755 agentdeck-v0.3.1-x86_64-unknown-linux-gnu/agentdeck ~/.local/bin/agentdeck
agentdeck --version
```

`~/.local/bin` must be on `PATH`. The Linux build targets Ubuntu 22.04 and later.

## From Source

Requirements:
- Rust stable toolchain (`rustup`).
- Windows: Visual Studio Build Tools with the "Desktop development with C++" workload.
- Ubuntu: `build-essential`.

```bash
git clone https://github.com/LuciousNg/agentdeck.git
cd agentdeck
cargo install --path . --locked
```

`cargo install` places the binary in `~/.cargo/bin` (`%USERPROFILE%\.cargo\bin` on Windows), which `rustup` adds to `PATH`.

## After Installing

```bash
agentdeck config init
agentdeck status
```

## Uninstalling

1. Run `agentdeck data delete` to list AgentDeck's files, then `agentdeck data delete --yes` to remove them.
2. Profile directories under the data directory (`agentdeck config path` shows it) hold provider login data and are not removed by that command. Delete them yourself if you no longer need those logins.
3. Remove the executable, or run `cargo uninstall agentdeck` if you installed from source.

## Making a Release

1. Update `version` in `Cargo.toml` and move the changes in `CHANGELOG.md` under a heading `## [<version>] - <date>`.
2. Commit, then push a tag that matches the version, for example `git tag v0.3.1` and `git push origin v0.3.1`.
3. The `Release` workflow checks that the tag matches `Cargo.toml`, runs formatting, linting, and tests, builds both platforms with `--locked`, and publishes the archives with SHA-256 checksums and the changelog section as release notes.
