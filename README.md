# rscrlink

A Linux bridge that connects TurboWarp Desktop to one LEGO BOOST Move Hub
over Bluetooth LE. Requires BlueZ. No Python or certificates needed.

## Build

On Linux with Rust and a C compiler, run `cargo build --release --locked`.
The executable is `target/release/rscrlink`.

For Bluetooth logs, build with `--features diagnostics` and run
`./target/release/rscrlink 2>&1 | tee rscrlink.log`.

## Run

Enable Bluetooth, then run the standalone binary as your regular user.

```sh
chmod +x rscrlink
./rscrlink
```

Leave the bridge running. In TurboWarp Desktop, add the **LEGO BOOST**
extension, start scanning, and press the hub’s green button. Press Ctrl+C
in the terminal to stop the bridge.

## Credits

Inspired by [kawasaki/pyscrlink](https://github.com/kawasaki/pyscrlink),
a Python implementation of [Scratch Link](https://github.com/scratchfoundation/scratch-link)
for Linux. This Rust bridge implements the subset of the protocol used by
[TurboWarp’s LEGO BOOST extension](https://github.com/TurboWarp/scratch-vm/tree/develop/src/extensions/scratch3_boost).
