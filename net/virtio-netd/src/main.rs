mod ipv6;
mod scheme;

use std::fs::File;
use std::io::{Read, Write};
use std::mem;
use std::net::Ipv6Addr;

use driver_network::NetworkScheme;
use pcid_interface::PciFunctionHandle;
use serde::Deserialize;

use scheme::VirtioNet;

pub const VIRTIO_NET_F_MAC: u32 = 5;

#[derive(Debug)]
#[repr(C)]
pub struct VirtHeader {
    pub flags: u8,
    pub gso_type: u8,
    pub hdr_len: u16,
    pub gso_size: u16,
    pub csum_start: u16,
    pub csum_offset: u16,
    pub num_buffers: u16,
}

static_assertions::const_assert_eq!(core::mem::size_of::<VirtHeader>(), 12);

const MAX_BUFFER_LEN: usize = 65535;

#[derive(Deserialize)]
struct Config {
    global_ipv6: Option<String>,
    unique_local_ipv6: Option<String>,
}

fn deamon(daemon: redox_daemon::Daemon) -> Result<(), Box<dyn std::error::Error>> {
    let mut pcid_handle = PciFunctionHandle::connect_default();

    // Double check that we have the right device.
    //
    // 0x1000 - virtio-net
    let pci_config = pcid_handle.config();

    assert_eq!(pci_config.func.full_device_id.device_id, 0x1000);
    log::info!("virtio-net: initiating startup sequence :^)");

    let device = virtio_core::probe_device(&mut pcid_handle)?;
    let device_space = device.device_space;

    // Negotiate device features:
    let mac_address = if device.transport.check_device_feature(VIRTIO_NET_F_MAC) {
        let mac = unsafe {
            [
                core::ptr::read_volatile(device_space.add(0)),
                core::ptr::read_volatile(device_space.add(1)),
                core::ptr::read_volatile(device_space.add(2)),
                core::ptr::read_volatile(device_space.add(3)),
                core::ptr::read_volatile(device_space.add(4)),
                core::ptr::read_volatile(device_space.add(5)),
            ]
        };

        log::info!(
            "virtio-net: device MAC is {:>02X}:{:>02X}:{:>02X}:{:>02X}:{:>02X}:{:>02X}",
            mac[0],
            mac[1],
            mac[2],
            mac[3],
            mac[4],
            mac[5]
        );

        device.transport.ack_driver_feature(VIRTIO_NET_F_MAC);
        mac
    } else {
        // Fallback to a locally administered unicast MAC address if not provided by device
        let fallback_mac = [0x52, 0x54, 0x00, 0x12, 0x34, 0x56];
        log::warn!(
            "virtio-net: VIRTIO_NET_F_MAC not provided, using fallback MAC {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
            fallback_mac[0],
            fallback_mac[1],
            fallback_mac[2],
            fallback_mac[3],
            fallback_mac[4],
            fallback_mac[5]
        );
        fallback_mac
    };

    device.transport.finalize_features();

    // Allocate the recieve and transmit queues:
    //
    // > Empty buffers are placed in one virtqueue for receiving
    // > packets, and outgoing packets are enqueued into another
    // > for transmission in that order.
    //
    // TODO(andypython): Should we use the same IRQ vector for both?
    let rx_queue = device
        .transport
        .setup_queue(virtio_core::MSIX_PRIMARY_VECTOR, &device.irq_handle)?;

    let tx_queue = device
        .transport
        .setup_queue(virtio_core::MSIX_PRIMARY_VECTOR, &device.irq_handle)?;

    device.transport.run_device();

    let mut name = pci_config.func.name();
    name.push_str("_virtio_net");

<<<<<<< HEAD
    let mut config_data = String::new();
    if let Ok(mut config_file) = File::open("config.toml") {
        config_file.read_to_string(&mut config_data)?;
    }
    let config: Config = toml::from_str(&config_data)?;

    let global_ipv6 = config
        .global_ipv6
        .and_then(|s| s.parse::<Ipv6Addr>().ok())
        .map(|ip| ip.octets())
        .unwrap_or([0; 16]);

    let unique_local_ipv6 = config
        .unique_local_ipv6
        .and_then(|s| s.parse::<Ipv6Addr>().ok())
        .map(|ip| ip.octets())
        .unwrap_or([0; 16]);

    // Create the VirtioNet device with BBRv3 congestion control
    // The NetworkScheme now automatically creates a BBRv3 instance
    let device = VirtioNet::new(
        mac_address,
        rx_queue,
        tx_queue,
        global_ipv6,
        unique_local_ipv6,
    );
    let mut scheme = NetworkScheme::new(device, format!("network.{name}"));
=======
    let device = VirtioNet::new(mac_address, rx_queue, tx_queue);
    let mut scheme = NetworkScheme::new(
        move || {
            //TODO: do device init in this function to prevent hangs
            device
        },
        daemon,
        format!("network.{name}"),
    );
>>>>>>> upstream/master

    log::info!("virtio-net: BBRv3 congestion control enabled");
    log::info!("virtio-net: Monitoring available at network.{name}:bbr and network.{name}:bbr_raw");

    let mut event_queue = File::open("/scheme/event")?;
    event_queue.write(&syscall::Event {
        id: scheme.event_handle().raw(),
        flags: syscall::EVENT_READ,
        data: 0,
    })?;

    libredox::call::setrens(0, 0).expect("virtio-netd: failed to enter null namespace");

    scheme.tick()?;

    loop {
        event_queue.read(&mut [0; mem::size_of::<syscall::Event>()])?; // Wait for event
        scheme.tick()?;
    }
}

fn daemon_runner(redox_daemon: redox_daemon::Daemon) -> ! {
    deamon(redox_daemon).unwrap();
    unreachable!();
}

pub fn main() {
    common::setup_logging(
        "net",
        "pci",
        "virtio-netd",
        common::output_level(),
        common::file_level(),
    );
    redox_daemon::Daemon::new(daemon_runner).expect("virtio-core: failed to daemonize");
}
