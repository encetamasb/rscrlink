#[cfg(all(feature = "diagnostics", any(test, target_os = "linux")))]
mod diagnostics;

#[cfg(any(test, target_os = "linux"))]
macro_rules! trace {
    ($($arg:tt)*) => {
        #[cfg(feature="diagnostics")]
        crate::diagnostics::log(format_args!($($arg)*))
    };
}

#[cfg(target_os = "linux")]
mod ble;
#[cfg(any(test, target_os = "linux"))]
mod session;

#[cfg(target_os = "linux")]
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    use anyhow::Context;
    use tokio::{
        net::TcpListener,
        time::{Duration, timeout},
    };
    let listener = TcpListener::bind("127.0.0.1:20111")
        .await
        .context("Cannot listen on port 20111. Is Scratch Link already running?")?;
    println!("Listening on ws://127.0.0.1:20111/scratch/ble");
    trace!("rscrlink diagnostics enabled. TX to hub, RX from hub");
    loop {
        let mut hub = ble::Boost::default();
        let stop = tokio::select! {
            _ = tokio::signal::ctrl_c() => true,
            result = async {
                let (stream, _) = listener.accept().await?;
                session::serve(stream, &mut hub).await
            } => {
                if let Err(error) = result { eprintln!("{error:#}"); }
                trace!("Session ended");
                false
            }
        };
        if timeout(Duration::from_secs(5), hub.disconnect())
            .await
            .is_err()
        {
            eprintln!("Disconnect timed out");
        }
        if stop {
            return Ok(());
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("rscrlink requires Linux with BlueZ.");
    std::process::exit(1);
}
