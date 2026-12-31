# Show what there is.
default:
    @just --list

# Build the latest main and install it in place of the current app. With "here", this folder as it is.
[macos]
install *options:
    @scripts/install.sh {{ options }}

# Run a development version that reloads as you edit.
dev:
    bun install
    bun run tauri dev

# Run all tests.
test:
    bun install
    bunx tsc --noEmit
    bun test tests
    cargo test --manifest-path src-tauri/Cargo.toml

# Remove all development builds, to free their space.
tidy:
    cargo clean --manifest-path src-tauri/Cargo.toml --profile dev
