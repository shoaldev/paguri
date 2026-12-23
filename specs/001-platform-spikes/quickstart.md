# Quickstart: Platform spikes

```sh
cd specs/001-platform-spikes/spike
cargo run --release --bin window     # US1, and the background call of FR-004
cargo run --release --bin tray       # US2
cargo run --release --bin keychain   # US3: store; run again with `read`, then `delete`
```

On Ubuntu, install first what Coris needs to build:

```sh
sudo apt-get install -y libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev \
  libx11-xcb-dev libxcb1-dev libfontconfig-dev libssl-dev cmake clang
```

Fill in `spike/results.md` for the system you are on, with its version and the display server.
