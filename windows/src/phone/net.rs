use super::*;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};

fn tail(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => matches!(a.octets(), [100, 64..=127, ..]),
        IpAddr::V6(a) => matches!(a.segments(), [0xfd7a, 0x115c, 0xa1e0, ..]),
    }
}

// Other networks also use the IPv4 range. Require both on the same adapter.
fn adapter(out: &mut Vec<IpAddr>, ips: &[IpAddr]) {
    let valid = |v4| ips.iter().any(|a| a.is_ipv4() == v4 && tail(*a));
    if valid(true) && valid(false) {
        out.extend(ips.iter().copied().filter(|a| tail(*a)));
    }
}

#[cfg(unix)]
fn tails(out: &mut Vec<IpAddr>) {
    use std::{collections::HashMap, ffi::CStr};
    unsafe {
        let mut head = std::ptr::null_mut();
        if libc::getifaddrs(&mut head) != 0 {
            return;
        }
        let mut map = HashMap::<_, Vec<IpAddr>>::new();
        let mut p = head;
        while let Some(i) = p.as_ref() {
            p = i.ifa_next;
            if i.ifa_flags & libc::IFF_UP as u32 == 0 || i.ifa_addr.is_null() {
                continue;
            }
            let a = match (*i.ifa_addr).sa_family as i32 {
                libc::AF_INET => (*i.ifa_addr.cast::<libc::sockaddr_in>()).sin_addr.s_addr.to_ne_bytes().into(),
                libc::AF_INET6 => (*i.ifa_addr.cast::<libc::sockaddr_in6>()).sin6_addr.s6_addr.into(),
                _ => continue,
            };
            map.entry(CStr::from_ptr(i.ifa_name)).or_default().push(a);
        }
        for ips in map.values() {
            adapter(out, ips);
        }
        libc::freeifaddrs(head);
    }
}

#[cfg(windows)]
fn tails(out: &mut Vec<IpAddr>) {
    use windows::Win32::{
        Foundation::ERROR_BUFFER_OVERFLOW,
        NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
        Networking::WinSock::*,
    };
    let mut size = 16_384;
    for _ in 0..3 {
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let mut p = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        unsafe {
            let rc = GetAdaptersAddresses(0, GAA_FLAG_SKIP_DNS_SERVER, None, Some(p), &mut size);
            if rc == ERROR_BUFFER_OVERFLOW.0 {
                continue;
            }
            if rc != 0 {
                return;
            }
            while let Some(i) = p.as_ref() {
                p = i.Next;
                if i.OperStatus != IfOperStatusUp {
                    continue;
                }
                let mut ips = Vec::new();
                let mut q = i.FirstUnicastAddress;
                while let Some(u) = q.as_ref() {
                    q = u.Next;
                    let s = u.Address.lpSockaddr;
                    if s.is_null() {
                        continue;
                    }
                    ips.push(match (*s).sa_family {
                        AF_INET => (*s.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr.to_ne_bytes().into(),
                        AF_INET6 => (*s.cast::<SOCKADDR_IN6>()).sin6_addr.u.Byte.into(),
                        _ => continue,
                    });
                }
                adapter(out, &ips);
            }
        }
        break;
    }
}

type List = Vec<(SocketAddr, TcpListener)>;
fn bind(p: &Phone, list: &mut List, port: u16) -> io::Result<()> {
    let mut ips = vec![];
    if port != 0 {
        tails(&mut ips);
    }
    ips.sort();
    ips.push(Ipv4Addr::LOCALHOST.into());
    list.retain(|(a, _)| ips.contains(&a.ip()));
    let mut error = None;
    for ip in ips {
        if list.iter().any(|(a, _)| a.ip() == ip) {
            continue;
        }
        match TcpListener::bind((ip, port)) {
            Ok(l) => {
                l.set_nonblocking(true)?;
                list.push((l.local_addr()?, l));
            }
            Err(e) => error = Some(e),
        }
    }
    if let Some(e) = error.filter(|_| list.is_empty()) {
        return Err(e);
    }
    let mut s = lock(&p.state);
    s.addresses = list.iter().map(|(a, _)| *a).collect();
    s.addresses.sort_by_key(|a| (a.ip().is_loopback(), a.is_ipv6()));
    for line in &s.lines {
        if !s.addresses.contains(&line.at) {
            line.close();
        }
    }
    p.signal.notify_all();
    Ok(())
}

#[cfg(unix)]
fn wait(list: &List, wake: &UdpSocket, ms: i32) -> i32 {
    use std::os::fd::AsRawFd;
    let mut fds: Vec<_> = list
        .iter()
        .map(|(_, l)| l.as_raw_fd())
        .chain([wake.as_raw_fd()])
        .map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 })
        .collect();
    unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, ms) }
}
#[cfg(windows)]
fn wait(list: &List, wake: &UdpSocket, ms: i32) -> i32 {
    use std::os::windows::io::AsRawSocket;
    use windows::Win32::Networking::WinSock::*;
    let mut fds: Vec<_> = list
        .iter()
        .map(|(_, l)| l.as_raw_socket())
        .chain([wake.as_raw_socket()])
        .map(|fd| WSAPOLLFD { fd: SOCKET(fd as _), events: POLLRDNORM, ..Default::default() })
        .collect();
    unsafe { WSAPoll(fds.as_mut_ptr(), fds.len() as _, ms) }
}

pub(super) fn start(p: Arc<Phone>, port: u16) -> io::Result<thread::JoinHandle<()>> {
    let mut list = vec![];
    bind(&p, &mut list, port)?;
    let wake = p.wake.try_clone()?;
    worker().spawn(move || {
        let mut next = Instant::now() + Duration::from_secs(60);
        while !lock(&p.state).stopped {
            if Instant::now() >= next {
                let _ = bind(&p, &mut list, port);
                next = Instant::now() + Duration::from_secs(60);
            }
            let ms = next.saturating_duration_since(Instant::now()).as_millis() as i32;
            match wait(&list, &wake, ms + 1) {
                -1 => {
                    thread::sleep(Duration::from_secs(1));
                    continue;
                }
                0 => continue,
                _ => (),
            }
            for (at, l) in &list {
                if let Ok((c, peer)) = l.accept() {
                    if (if at.ip().is_loopback() { peer.ip().is_loopback() } else { tail(peer.ip()) }) && c.set_nonblocking(false).is_ok() {
                        p.take(c, *at);
                    }
                }
            }
        }
    })
}

#[cfg(test)]
#[test]
fn same_adapter() {
    let mut out = vec![];
    let four = [100, 64, 0, 1].into();
    let six = "fd7a:115c:a1e0::1".parse().unwrap();
    adapter(&mut out, &[four]);
    adapter(&mut out, &[six, [100, 128, 0, 1].into()]);
    assert!(out.is_empty());
    adapter(&mut out, &[four, six, [100, 63, 0, 1].into()]);
    assert_eq!(out, [four, six]);
}
