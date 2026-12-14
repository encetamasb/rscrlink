use std::{fmt, sync::OnceLock, time::Instant};

pub fn log(message: fmt::Arguments<'_>) {
    static START: OnceLock<Instant> = OnceLock::new();
    let ms = START.get_or_init(Instant::now).elapsed().as_millis();
    eprintln!("[{ms:>7} ms] {message}");
}

// Decode only for display. Keep the original payload, even for unknown messages.
pub fn describe(bytes: &[u8]) -> String {
    match bytes {
        [_, _, 0x01, 3, 5] => "firmware request".into(),
        [_, _, 0x01, 3, 6, a, b, c, d, ..] => {
            let fw = u32::from_le_bytes([*a, *b, *c, *d]);
            let ports = if fw < 0x10000224 {
                "55/56/1/2"
            } else {
                "0/1/2/3"
            };
            format!("firmware=0x{fw:08x} ports A/B/C/D={ports}")
        }
        [_, _, 4, port, 1, kind, ..] => {
            let device = match kind {
                0x27 => "internal motor",
                0x26 => "external motor",
                0x17 => "LED",
                0x28 => "tilt sensor",
                0x25 => "color sensor",
                _ => "device",
            };
            format!("attached {device} port={port} type=0x{kind:02x}")
        }
        [_, _, 4, port, 0, ..] => format!("detached port={port}"),
        [_, _, 5, cmd, code, ..] => format!("hub error command=0x{cmd:02x} code=0x{code:02x}"),
        [_, _, 0x41, port, mode, ..] => format!("configure port={port} mode={mode}"),
        [_, _, 0x45, port, ..] => format!("value port={port}"),
        [_, _, 0x81, port, _, cmd, ..] => {
            let action = match cmd {
                1 => "motor power",
                7 => "motor speed",
                0x0b => "motor rotation",
                0x51 => "direct mode (LED)",
                _ => "output",
            };
            format!("{action} port={port} command=0x{cmd:02x}")
        }
        [_, _, 0x82, port, flags, ..] => format!("feedback port={port} flags=0x{flags:02x}"),
        [_, _, kind, ..] => format!("message type=0x{kind:02x}"),
        _ => "short packet".into(),
    }
}

#[test]
fn decode_motor_trace() {
    assert!(describe(&[15, 0, 4, 55, 1, 0x27]).contains("internal motor port=55"));
    assert!(describe(&[9, 0, 1, 3, 6, 0x23, 2, 0, 0x10]).contains("55/56/1/2"));
    assert!(describe(&[9, 0, 1, 3, 6, 0x24, 2, 0, 0x10]).contains("0/1/2/3"));
    assert!(describe(&[9, 0, 0x81, 1, 16, 7, 50, 100, 0]).contains("motor speed port=1"));
    assert_eq!(describe(&[]), "short packet");
}
