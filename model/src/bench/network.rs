//! Two IPv6 stacks, joined by a private pair of memory queues. This module has no
//! operating-system sockets, device files, gateway, configurable addresses or I/O adapter.
use super::Trace;
use anyhow::{bail, ensure, Context, Result};
use smoltcp::{
    iface::{Config, Interface, SocketHandle, SocketSet},
    phy::{self, Device, DeviceCapabilities, Medium},
    socket::{tcp, udp},
    time::Instant,
    wire::{EthernetAddress, IpAddress, IpCidr, Ipv6Address},
};
use std::collections::VecDeque;

#[derive(Default)]
struct Port {
    rx: VecDeque<Vec<u8>>,
    tx: VecDeque<Vec<u8>>,
}
struct Read(Vec<u8>);
struct Write<'a>(&'a mut VecDeque<Vec<u8>>);
impl phy::RxToken for Read {
    fn consume<R, F: FnOnce(&[u8]) -> R>(self, read: F) -> R {
        read(&self.0)
    }
}
impl phy::TxToken for Write<'_> {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, write: F) -> R {
        let mut frame = vec![0; len];
        let result = write(&mut frame);
        self.0.push_back(frame);
        result
    }
}
impl Device for Port {
    type RxToken<'a> = Read;
    type TxToken<'a> = Write<'a>;
    fn capabilities(&self) -> DeviceCapabilities {
        let mut caps = DeviceCapabilities::default();
        caps.medium = Medium::Ethernet;
        caps.max_transmission_unit = 1514;
        caps
    }
    fn receive(&mut self, _: Instant) -> Option<(Read, Write<'_>)> {
        Some((Read(self.rx.pop_front()?), Write(&mut self.tx)))
    }
    fn transmit(&mut self, _: Instant) -> Option<Write<'_>> {
        Some(Write(&mut self.tx))
    }
}

struct Node {
    port: Port,
    ip: Ipv6Address,
    interface: Interface,
    sockets: SocketSet<'static>,
    stream: SocketHandle,
    datagram: SocketHandle,
}
impl Node {
    fn new(mac: [u8; 6], port_num: u16) -> Result<Self> {
        let mut port = Port::default();
        let cfg = Config::new(EthernetAddress(mac).into());
        let mut interface = Interface::new(cfg, &mut port, Instant::from_millis(0));
        let ip = Ipv6Address::new(0xfe80, 0, 0, 0, 0, 0, 0, u16::from(mac[5]));
        interface.update_ip_addrs(|a| a.push(IpCidr::new(ip.into(), 64)).expect("one address"));
        let mut sockets = SocketSet::new(vec![]);
        let udp_buf = || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; 4], vec![0; 1024]);
        let mut datagram = udp::Socket::new(udp_buf(), udp_buf());
        datagram.bind(port_num).context("bind virtual UDP")?;
        let datagram = sockets.add(datagram);
        let tcp_buf = || tcp::SocketBuffer::new(vec![0; 16384]);
        let mut stream = tcp::Socket::new(tcp_buf(), tcp_buf());
        stream.set_nagle_enabled(false);
        stream.set_ack_delay(None);
        let stream = sockets.add(stream);
        Ok(Self {
            port,
            ip,
            interface,
            sockets,
            stream,
            datagram,
        })
    }
    fn tcp(&mut self) -> &mut tcp::Socket<'static> {
        self.sockets.get_mut(self.stream)
    }
    fn udp(&mut self) -> &mut udp::Socket<'static> {
        self.sockets.get_mut(self.datagram)
    }
    fn poll(&mut self, now: u64) {
        self.interface.poll(
            Instant::from_millis(now as i64),
            &mut self.port,
            &mut self.sockets,
        );
    }
}
const DISCOVERY: u16 = 15118;
const RETURN: u16 = 50000;
const SERVICE: u16 = 50001;
pub(super) struct Network {
    ev: Node,
    post: Node,
    frames: usize,
}
impl Network {
    pub fn new() -> Result<Self> {
        Ok(Self {
            ev: Node::new(super::link::CAR, RETURN)?,
            post: Node::new(super::link::POST, DISCOVERY)?,
            frames: 0,
        })
    }
    fn pump(&mut self, now: u64) -> Result<()> {
        for _ in 0..64 {
            self.ev.poll(now);
            self.post.poll(now);
            let n = self.ev.port.tx.len() + self.post.port.tx.len();
            if n == 0 {
                return Ok(());
            }
            self.frames += n;
            self.ev.port.rx.append(&mut self.post.port.tx);
            self.post.port.rx.append(&mut self.ev.port.tx);
        }
        bail!("virtual network did not quiesce")
    }
    pub fn request(&mut self, now: u64, data: &[u8]) -> Result<Vec<u8>> {
        let group = Ipv6Address::new(0xff02, 0, 0, 0, 0, 0, 0, 1);
        self.ev
            .udp()
            .send_slice(data, (IpAddress::Ipv6(group), DISCOVERY))
            .context("UDP request")?;
        self.pump(now)?;
        let (got, meta) = self
            .post
            .udp()
            .recv()
            .context("SDP multicast not received")?;
        ensure!(
            meta.endpoint.addr == IpAddress::Ipv6(self.ev.ip)
                && meta.endpoint.port == RETURN
                && got == data,
            "SDP request changed"
        );
        Ok(got.to_vec())
    }
    pub fn response(&mut self, now: u64, data: &[u8]) -> Result<Vec<u8>> {
        self.post
            .udp()
            .send_slice(data, (IpAddress::Ipv6(self.ev.ip), RETURN))
            .context("UDP response")?;
        self.pump(now)?;
        let (got, meta) = self.ev.udp().recv().context("SDP response not received")?;
        ensure!(
            meta.endpoint.addr == IpAddress::Ipv6(self.post.ip)
                && meta.endpoint.port == DISCOVERY
                && got == data,
            "SDP reply changed"
        );
        Ok(got.to_vec())
    }
    pub fn endpoint(&self) -> ([u8; 16], u16) {
        (self.post.ip.octets(), SERVICE)
    }
    pub fn open(&mut self, t: &mut Trace, address: [u8; 16], port: u16) -> Result<()> {
        ensure!(
            (address, port) == self.endpoint(),
            "discovery did not identify virtual SECC"
        );
        self.post
            .tcp()
            .listen(SERVICE)
            .context("listen inside memory")?;
        let socket = self.ev.sockets.get_mut::<tcp::Socket>(self.ev.stream);
        socket
            .connect(
                self.ev.interface.context(),
                (IpAddress::Ipv6(Ipv6Address::from(address)), port),
                RETURN + 2,
            )
            .context("connect inside memory")?;
        self.pump(t.now)?;
        ensure!(
            self.ev.tcp().state() == tcp::State::Established
                && self.post.tcp().state() == tcp::State::Established,
            "TCP handshake incomplete"
        );
        t.local(
            "TCP",
            "Established",
            "EVCC + SECC / IPv6 / in-memory Ethernet",
        );
        t.confirm(false, &[])?;
        Ok(())
    }
    pub fn transfer(
        &mut self,
        now: u64,
        from_ev: bool,
        data: &[u8],
        chunk: usize,
    ) -> Result<Vec<u8>> {
        let from = if from_ev {
            &mut self.ev
        } else {
            &mut self.post
        };
        ensure!(
            from.tcp().send_slice(data).context("virtual TCP send")? == data.len(),
            "short write"
        );
        self.pump(now)?;
        let to = if from_ev {
            &mut self.post
        } else {
            &mut self.ev
        };
        let mut received = vec![0u8; data.len()];
        for part in received.chunks_mut(chunk) {
            ensure!(
                to.tcp().recv_slice(part).context("virtual TCP read")? == part.len(),
                "short read"
            );
        }
        ensure!(
            received == data && !to.tcp().can_recv(),
            "TCP data mismatch"
        );
        Ok(received)
    }
    pub fn close(&mut self, t: &mut Trace, orderly: bool) -> Result<()> {
        if orderly {
            self.post.tcp().close();
            self.pump(t.now)?;
            ensure!(
                self.ev.tcp().state() == tcp::State::CloseWait,
                "EVCC did not receive FIN"
            );
            self.ev.tcp().close();
            self.pump(t.now)?;
            ensure!(
                self.ev.tcp().state() == tcp::State::Closed
                    && self.post.tcp().state() == tcp::State::TimeWait,
                "unexpected FIN outcome"
            );
            t.local("TCP", "FIN", "EVCC Closed / SECC TimeWait");
        } else {
            self.ev.tcp().abort();
            self.pump(t.now)?;
            ensure!(
                self.ev.tcp().state() == tcp::State::Closed
                    && self.post.tcp().state() == tcp::State::Closed,
                "failed to clear virtual connection"
            );
            t.local("TCP", "Abort", "virtual transport released");
        }
        t.confirm(true, &[])?;
        t.local(
            "IPv6",
            "NetworkSummary",
            format!("{} Ethernet frames (in memory)", self.frames),
        );
        Ok(())
    }
}
