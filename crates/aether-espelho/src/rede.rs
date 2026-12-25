//! Em que endereço este computador aparece para o celular.

use std::net::{IpAddr, Ipv4Addr, UdpSocket};

/// Roteadores comuns de casa e de escritório, e um endereço de fora por último.
const ROTAS: [&str; 7] = [
    "192.168.0.1",
    "192.168.1.1",
    "192.168.15.1",
    "192.168.100.1",
    "10.0.0.1",
    "172.16.0.1",
    "8.8.8.8",
];

/// Os IPv4 desta máquina, o da rede local primeiro. `connect` em UDP não manda pacote:
/// só pergunta ao sistema por qual interface sairia.
pub fn enderecos_locais() -> Vec<Ipv4Addr> {
    let mut achados: Vec<Ipv4Addr> = Vec::new();
    for rota in ROTAS {
        let ip = UdpSocket::bind("0.0.0.0:0")
            .and_then(|s| {
                s.connect((rota, 9))?;
                s.local_addr()
            })
            .map(|a| a.ip());
        if let Ok(IpAddr::V4(ip)) = ip
            && !ip.is_loopback()
            && !ip.is_unspecified()
            && !achados.contains(&ip)
        {
            achados.push(ip);
        }
    }
    achados.sort_by_key(|ip| match ip.octets() {
        [192, 168, ..] => 0,
        [10, ..] => 1,
        [172, 16..=31, ..] => 2,
        _ => 3,
    });
    achados
}
