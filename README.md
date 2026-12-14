# rscrlink

A small Linux bridge for the built-in LEGO BOOST extension in TurboWarp Desktop.
It handles one Move Hub at a time through BlueZ on the system D-Bus.

## Run on a ThinkPad T430

Copy only `dist/rscrlink` to the laptop. In the directory containing the copy, run

```sh
chmod +x rscrlink
./rscrlink
```

Enable Bluetooth and leave the terminal open. In TurboWarp Desktop, add LEGO BOOST,
start scanning and press the hub's green button. TurboWarp picks the first matching
hub. Keep other Move Hubs switched off. No Python, certificate setup or root access
is expected.

To check the connection, change the hub light with a block, then watch a tilt
reporter as you tilt the hub. Leave it connected for at least 15 seconds to
exercise the periodic connection check. Disconnect in TurboWarp and try connecting
again. Ctrl+C stops the bridge.

## Troubleshooting

- If Bluetooth is unavailable, check `systemctl status bluetooth` and
  `bluetoothctl show`. The default adapter must be powered on and support BLE.
- If scanning times out, disconnect the hub from any other app, move it closer
  and retry the scan. The scan window is 15 seconds.
- If TurboWarp cannot see Scratch Link, check the terminal for a port conflict
  or a rejected WebSocket origin. The bridge listens only on
  `ws://127.0.0.1:20111/scratch/ble`. It accepts the Desktop editor origin
  and local clients without an Origin header. Run it only while needed.

## Build from source

On Linux with Rust and a C toolchain, run `cargo test --locked` and
`cargo build --release --locked`. The output is `target/release/rscrlink`.
The D-Bus client library builds from source. For a static x86-64 build from
a Mac or Linux host with Docker, run from the project root

```sh
mkdir -p dist
docker run --rm --platform linux/amd64 -v "$PWD:/work" -w /work rust:alpine \
  sh -ec 'apk add --no-cache musl-dev
          export CARGO_TARGET_DIR=/tmp/target
          cargo test --release --locked
          cargo build --release --locked
          cp /tmp/target/release/rscrlink dist/rscrlink'
```

Tests use a simulated hub. A real Bluetooth adapter and Move Hub are required
to check discovery, GATT behavior and the installed Desktop version.

## Diagnose a motor that does not respond

Stop the regular bridge first. Copy `dist/rscrlink-debug` to the laptop and run

```sh
chmod +x rscrlink-debug
./rscrlink-debug 2>&1 | tee rscrlink.log
```

Connect from TurboWarp, wait a couple of seconds, change the LED, then try motor
A and motor B separately for one second each with the wheels clear. Stop with
Ctrl+C. Keep the beginning of the log, which contains device announcements and
the firmware reply if received. TX shows requests to the hub. A completed write
means BlueZ accepted the write. RX shows notifications received by the bridge.
Missing RX entries alone cannot distinguish packets the hub never sent from
packets lost before the bridge received them.

To rebuild, add `--features diagnostics` to the Cargo build and test commands
and change the copy destination to `dist/rscrlink-debug`.
