use crate::session::{CHARACTERISTIC, Hub, SERVICE};
use anyhow::{Context, Result, bail, ensure};
use bluer::{
    AdapterEvent, Device, Session, Uuid,
    gatt::{
        CharacteristicFlags, WriteOp,
        remote::{Characteristic, CharacteristicWriteRequest},
    },
};
use futures_util::{StreamExt, stream::BoxStream};

#[derive(Default)]
pub struct Boost {
    device: Option<Device>,
    connecting: bool,
    channel: Option<(Characteristic, CharacteristicFlags)>,
}

impl Boost {
    fn channel(&self) -> Result<&(Characteristic, CharacteristicFlags)> {
        self.channel.as_ref().context("No BOOST characteristic")
    }

    pub async fn disconnect(&mut self) {
        if self.connecting
            && let Some(device) = &self.device
        {
            if let Err(err) = device.disconnect().await {
                eprintln!("Disconnect failed: {err}");
            }
        }
    }
}

fn boost_model(data: &[u8]) -> bool {
    // The first byte changes with button state. Byte two identifies the Move Hub.
    data.get(1) == Some(&0x40)
}

impl Hub for Boost {
    async fn discover(&mut self) -> Result<(String, i16)> {
        let session = Session::new()
            .await
            .context("Cannot reach BlueZ on the system bus")?;
        let adapter = session
            .default_adapter()
            .await
            .context("No Bluetooth adapter found")?;
        ensure!(adapter.is_powered().await?, "Turn Bluetooth on and retry");
        let service = SERVICE.parse::<Uuid>()?;
        let mut scan = adapter.discover_devices_with_changes().await?;
        while let Some(event) = scan.next().await {
            let AdapterEvent::DeviceAdded(addr) = event else {
                continue;
            };
            let device = adapter.device(addr)?;
            // BlueZ also reports cached devices and partially populated advertisements.
            let Ok(Some(rssi)) = device.rssi().await else {
                continue;
            };
            let Ok(Some(data)) = device.manufacturer_data().await else {
                continue;
            };
            if !data.get(&0x0397).is_some_and(|bytes| boost_model(bytes)) {
                continue;
            }
            let Ok(Some(services)) = device.uuids().await else {
                continue;
            };
            if !services.contains(&service) || device.is_connected().await? {
                continue;
            }
            let name = device
                .name()
                .await?
                .unwrap_or_else(|| "LEGO Move Hub".into());
            self.device = Some(device);
            return Ok((name, rssi));
        }
        bail!("Bluetooth scan stopped")
    }

    async fn connect(&mut self) -> Result<()> {
        let device = self.device.as_ref().context("Scan first")?;
        self.connecting = true;
        device.connect().await.context("Cannot connect to BOOST")?;
        for service in device.services().await? {
            if service.uuid().await? != SERVICE.parse::<Uuid>()? {
                continue;
            }
            for c in service.characteristics().await? {
                if c.uuid().await? == CHARACTERISTIC.parse::<Uuid>()? {
                    let flags = c.flags().await?;
                    trace!("Characteristic flags {flags:?}");
                    self.channel = Some((c, flags));
                    return Ok(());
                }
            }
        }
        bail!("BOOST characteristic missing")
    }

    async fn notifications(&self) -> Result<BoxStream<'static, Vec<u8>>> {
        Ok(self.channel()?.0.notify().await?.boxed())
    }

    async fn read(&self) -> Result<Vec<u8>> {
        let (c, flags) = self.channel()?;
        if flags.read {
            return Ok(c.read().await?);
        }
        // TurboWarp uses this as a heartbeat and ignores the payload.
        ensure!(
            self.device
                .as_ref()
                .context("No hub")?
                .is_connected()
                .await?,
            "Hub disconnected"
        );
        Ok(vec![])
    }

    async fn write(&self, bytes: &[u8], response: Option<bool>) -> Result<()> {
        let (c, flags) = self.channel()?;
        let op_type = if response.unwrap_or(!flags.write_without_response) {
            WriteOp::Request
        } else {
            WriteOp::Command
        };
        trace!("BlueZ write {op_type:?}");
        c.write_ext(
            bytes,
            &CharacteristicWriteRequest {
                op_type,
                ..Default::default()
            },
        )
        .await?;
        Ok(())
    }
}

#[test]
fn match_move_hub_only() {
    assert!(boost_model(&[1, 0x40]));
    assert!(!boost_model(&[0, 0x41]));
    assert!(!boost_model(&[]));
}
