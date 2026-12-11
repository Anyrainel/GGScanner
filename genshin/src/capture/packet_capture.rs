/// UDP packet capture for Genshin Impact traffic.
///
/// Based on irminsul's capture backends. Filters UDP on ports 22101–22102.
///
/// Windows uses pktmon; Linux uses libpcap. Other platforms compile the same
/// public API but `PacketCapture::new` fails with a clear error so callers
/// and the monitor logic stay portable.
use std::fmt::{Debug, Display};

use anyhow::Error;
#[cfg(target_os = "windows")]
use futures::stream::FusedStream;
#[cfg(target_os = "windows")]
use futures::StreamExt;
#[cfg(target_os = "windows")]
use pktmon::filter::{PktMonFilter, TransportProtocol};
#[cfg(target_os = "windows")]
use pktmon::{Capture, Packet};
#[cfg(target_os = "linux")]
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
#[cfg(target_os = "linux")]
use std::thread::JoinHandle;
#[cfg(target_os = "linux")]
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
#[cfg(target_os = "linux")]
use yas::log_warn;

pub const PORT_RANGE: (u16, u16) = (22101, 22102);

#[derive(Debug)]
#[allow(dead_code)]
pub enum CaptureError {
    Filter(Error),
    Capture { has_captured: bool, error: Error },
    CaptureClosed,
}

impl Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CaptureError::Filter(e) => write!(f, "Filter error: {e:#}"),
            CaptureError::Capture {
                has_captured,
                error,
            } => write!(
                f,
                "Capture error (has_captured = {has_captured}): {error:#}"
            ),
            CaptureError::CaptureClosed => write!(f, "Capture closed"),
        }
    }
}

pub type Result<T> = std::result::Result<T, CaptureError>;

#[cfg(target_os = "windows")]
pub struct PacketCapture {
    stream: Box<dyn FusedStream<Item = Packet> + Unpin + Send>,
}

#[cfg(target_os = "windows")]
impl PacketCapture {
    pub fn new() -> Result<Self> {
        let mut capture = Capture::new().map_err(|e| CaptureError::Capture {
            has_captured: false,
            error: yas::utils::packet_capture::initialization_error(e),
        })?;

        let filter1 = PktMonFilter {
            name: "UDP Filter".to_string(),
            transport_protocol: Some(TransportProtocol::UDP),
            port: PORT_RANGE.0.into(),
            ..PktMonFilter::default()
        };
        capture
            .add_filter(filter1)
            .map_err(|e| CaptureError::Filter(e.into()))?;

        let filter2 = PktMonFilter {
            name: "UDP Filter".to_string(),
            transport_protocol: Some(TransportProtocol::UDP),
            port: PORT_RANGE.1.into(),
            ..PktMonFilter::default()
        };
        capture
            .add_filter(filter2)
            .map_err(|e| CaptureError::Filter(e.into()))?;

        let stream = capture.stream().map_err(|error| CaptureError::Capture {
            has_captured: false,
            error: Error::from(error).context("pktmon packet stream could not be started"),
        })?;

        Ok(Self {
            stream: Box::new(stream.boxed().fuse()),
        })
    }

    pub async fn next_packet(&mut self) -> Result<Vec<u8>> {
        futures::select! {
            packet = self.stream.select_next_some() => {
                Ok(packet.payload.to_vec().clone())
            },
            complete => Err(CaptureError::CaptureClosed),
        }
    }
}

#[cfg(target_os = "linux")]
pub struct PacketCapture {
    packet_rx: UnboundedReceiver<Result<Vec<u8>>>,
    stop: Arc<AtomicBool>,
    workers: Vec<(pcap::BreakLoop, JoinHandle<()>)>,
}

#[cfg(target_os = "linux")]
impl PacketCapture {
    pub fn new() -> Result<Self> {
        let devices = pcap::Device::list().map_err(|error| CaptureError::Capture {
            has_captured: false,
            error: Error::from(error).context("libpcap could not list network interfaces"),
        })?;
        let mut captures = Vec::new();
        let mut failures = Vec::new();

        for device in devices
            .into_iter()
            .filter(|device| interface_eligible(&device.flags))
        {
            let name = device.name.clone();
            match open_capture(device) {
                Ok(capture) => captures.push((name, capture)),
                Err(error) => failures.push(format!("{name}: {error}")),
            }
        }

        if captures.is_empty() {
            return Err(CaptureError::Capture {
                has_captured: false,
                error: Error::msg(format!(
                    "No usable libpcap interface was found: {}. Linux packet capture requires CAP_NET_RAW.",
                    failures.join("; ")
                )),
            });
        }
        if !failures.is_empty() {
            log_warn!(
                "抓包已跳过无法使用的网卡：{}",
                "Packet capture skipped unusable interfaces: {}",
                failures.join("; ")
            );
        }

        let (packet_tx, packet_rx) = mpsc::unbounded_channel();
        let mut backend = Self {
            packet_rx,
            stop: Arc::new(AtomicBool::new(false)),
            workers: Vec::with_capacity(captures.len()),
        };
        for (name, mut capture) in captures {
            let wake = capture.breakloop_handle();
            let worker_stop = backend.stop.clone();
            let worker_tx = packet_tx.clone();
            let worker = std::thread::Builder::new()
                .name(format!("pcap-{name}"))
                .spawn(move || packet_loop(capture, worker_tx, worker_stop, name))
                .map_err(|error| CaptureError::Capture {
                    has_captured: false,
                    error: Error::from(error).context("could not start a libpcap reader thread"),
                })?;
            backend.workers.push((wake, worker));
        }
        Ok(backend)
    }

    pub async fn next_packet(&mut self) -> Result<Vec<u8>> {
        self.packet_rx
            .recv()
            .await
            .unwrap_or(Err(CaptureError::CaptureClosed))
    }
}

#[cfg(target_os = "linux")]
fn pcap_filter() -> String {
    format!("udp and portrange {}-{}", PORT_RANGE.0, PORT_RANGE.1)
}

#[cfg(target_os = "linux")]
fn interface_eligible(flags: &pcap::DeviceFlags) -> bool {
    flags.is_up()
        && !flags.is_loopback()
        && flags.connection_status != pcap::ConnectionStatus::Disconnected
}

#[cfg(target_os = "linux")]
fn open_capture(device: pcap::Device) -> Result<pcap::Capture<pcap::Active>> {
    let name = device.name.clone();
    let mut capture = pcap::Capture::from_device(device)
        .and_then(|capture| {
            capture
                .immediate_mode(true)
                // Immediate mode uses fixed-size ring slots; leave room for login bursts.
                .buffer_size(8 << 20)
                .open()
        })
        .map_err(|error| CaptureError::Capture {
            has_captured: false,
            error: Error::from(error).context(format!(
                "could not open libpcap interface '{name}' (Linux capture requires CAP_NET_RAW)"
            )),
        })?;
    capture
        .filter(&pcap_filter(), true)
        .map_err(|error| CaptureError::Filter(Error::from(error)))?;
    if capture.get_datalink() != pcap::Linktype::ETHERNET {
        return Err(CaptureError::Capture {
            has_captured: false,
            error: Error::msg(format!(
                "Interface '{name}' uses unsupported link type {:?}; Ethernet frames are required by the packet decoder.",
                capture.get_datalink()
            )),
        });
    }
    Ok(capture)
}

#[cfg(target_os = "linux")]
fn packet_loop(
    mut capture: pcap::Capture<pcap::Active>,
    packet_tx: UnboundedSender<Result<Vec<u8>>>,
    stop: Arc<AtomicBool>,
    interface_name: String,
) {
    while !stop.load(Ordering::Acquire) {
        match capture.next_packet() {
            Ok(packet) => {
                if packet_tx.send(Ok(packet.data.to_vec())).is_err() {
                    break;
                }
            },
            Err(pcap::Error::TimeoutExpired) => continue,
            Err(pcap::Error::NoMorePackets) if stop.load(Ordering::Acquire) => break,
            Err(error) => {
                let _ = packet_tx.send(Err(CaptureError::Capture {
                    has_captured: false,
                    error: Error::from(error).context(format!(
                        "packet read failed on interface '{interface_name}'"
                    )),
                }));
                break;
            },
        }
    }
    if let Ok(stats) = capture.stats() {
        if stats.dropped > 0 {
            log_warn!(
                "网卡 '{}' 丢弃了 {} 个抓包帧，本次登录数据可能不完整。",
                "Interface '{}' dropped {} captured frames; this login's data may be incomplete.",
                interface_name,
                stats.dropped
            );
        }
    }
}

#[cfg(target_os = "linux")]
impl Drop for PacketCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        // A libpcap read timeout need not return control on an idle interface.
        for (wake, _) in &self.workers {
            wake.breakloop();
        }
        for (_, worker) in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
pub struct PacketCapture {
    _platform: (),
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
impl PacketCapture {
    pub fn new() -> Result<Self> {
        Err(CaptureError::Capture {
            has_captured: false,
            error: Error::msg("Packet capture is not supported on this platform."),
        })
    }

    pub async fn next_packet(&mut self) -> Result<Vec<u8>> {
        Err(CaptureError::CaptureClosed)
    }
}

#[cfg(all(target_os = "linux", test))]
mod tests {
    use super::*;

    fn flags(up: bool, loopback: bool, status: pcap::ConnectionStatus) -> pcap::DeviceFlags {
        let mut if_flags = pcap::IfFlags::empty();
        if up {
            if_flags |= pcap::IfFlags::UP;
        }
        if loopback {
            if_flags |= pcap::IfFlags::LOOPBACK;
        }
        pcap::DeviceFlags {
            if_flags,
            connection_status: status,
        }
    }

    #[test]
    fn filter_matches_genshin_udp_port_range() {
        assert_eq!(pcap_filter(), "udp and portrange 22101-22102");
    }

    #[test]
    fn eligible_interfaces_are_up_non_loopback_and_not_disconnected() {
        assert!(interface_eligible(&flags(
            true,
            false,
            pcap::ConnectionStatus::Connected
        )));
        assert!(interface_eligible(&flags(
            true,
            false,
            pcap::ConnectionStatus::Unknown
        )));
        assert!(!interface_eligible(&flags(
            true,
            false,
            pcap::ConnectionStatus::Disconnected
        )));
        assert!(!interface_eligible(&flags(
            false,
            false,
            pcap::ConnectionStatus::Connected
        )));
        assert!(!interface_eligible(&flags(
            true,
            true,
            pcap::ConnectionStatus::Connected
        )));
    }

    #[test]
    #[ignore = "run with CAP_NET_RAW in a private network namespace with an idle Ethernet device"]
    fn idle_reader_exits_on_drop() {
        use std::time::Duration;

        let capture = PacketCapture::new().expect("open idle Ethernet capture");
        std::thread::sleep(Duration::from_millis(100));
        let (done, result) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            drop(capture);
            let _ = done.send(());
        });
        result
            .recv_timeout(Duration::from_secs(2))
            .expect("dropping the capture must join every reader thread");
    }
}
