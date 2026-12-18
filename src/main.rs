use std::{
    error::Error,
    io,
    net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket},
    process::Command as Process,
    thread::sleep,
    time::Duration,
};

use clap::{Parser, Subcommand};
use sysinfo::{Networks, Pid, System};

/// Basit ağ teşhis aracı
#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Ağ arayüzlerini ve IP adreslerini listeler
    Interfaces,
    /// Gecikmeyi ve paket kaybını ölçer
    Ping {
        host: String,
        /// Gönderilecek paket sayısı
        #[arg(short, long, default_value_t = 4, value_parser = clap::value_parser!(u32).range(1..))]
        count: u32,
    },
    /// Bir alan adının IP adreslerini bulur
    Dns { name: String },
    /// Aktif bağlantıları ve portları gösterir
    Ports,
    /// Trafik hızını canlı gösterir (durdurmak için Ctrl+C)
    Watch {
        /// Kaç saniye izleneceği (verilmezse sürekli)
        #[arg(short, long)]
        seconds: Option<u64>,
    },
    /// Bağlantıyı adım adım kontrol eder ve öneri sunar
    Check,
}

fn main() -> Result<(), Box<dyn Error>> {
    match Cli::parse().command {
        Command::Interfaces => interfaces()?,
        Command::Ping { host, count } => ping(&host, count)?,
        Command::Dns { name } => {
            for ip in resolve(&name)? {
                println!("{ip}");
            }
        }
        Command::Ports => ports()?,
        Command::Watch { seconds } => watch(seconds)?,
        Command::Check => check(),
    }
    Ok(())
}

fn interfaces() -> Result<(), Box<dyn Error>> {
    for (name, network) in &Networks::new_with_refreshed_list()? {
        println!("{}", name.display());
        for ip in network.ip_networks() {
            println!("    {}", ip.addr);
        }
    }
    Ok(())
}

// İşletim sisteminin DNS ayarlarını kullanarak adı IP adreslerine çevirir.
fn resolve(name: &str) -> io::Result<Vec<IpAddr>> {
    let mut ips: Vec<IpAddr> = (name, 0).to_socket_addrs()?.map(|a| a.ip()).collect();
    ips.sort();
    ips.dedup();
    Ok(ips)
}

// Ham ICMP paketi yönetici izni isteyebildiği için Windows'un ping komutunu kullanır.
fn ping(host: &str, count: u32) -> Result<(), Box<dyn Error>> {
    let ip = resolve(host)?
        .into_iter()
        .find(IpAddr::is_ipv4)
        .ok_or("IPv4 adresi bulunamadı")?;
    println!("{host} ({ip})");

    let mut times = Vec::new();
    for i in 1..=count {
        let output = Process::new("ping")
            .args(["-n", "1", "-w", "1000", &ip.to_string()])
            .output()?;

        match parse_ping(&String::from_utf8_lossy(&output.stdout)) {
            Some(ms) => {
                println!("  {i}: {ms} ms");
                times.push(ms);
            }
            None => println!("  {i}: yanıt yok"),
        }
        if i < count {
            sleep(Duration::from_millis(500));
        }
    }

    let lost = count - times.len() as u32;
    println!("Paket kaybı: %{:.0}", lost as f64 * 100.0 / count as f64);
    if times.is_empty() {
        println!("Not: Bazı ağlar ping'i engeller. İnternet için `nettrace check` dene.");
    } else {
        let average = times.iter().sum::<u32>() as f64 / times.len() as f64;
        println!("Ortalama: {average:.0} ms");
    }
    Ok(())
}

// "... time=12ms TTL=117" satırından 12'yi alır. Yalnızca "TTL=" ve "ms"
// arandığı için Windows'un dili fark etmez. "<1ms" 1 olarak okunur.
fn parse_ping(output: &str) -> Option<u32> {
    let line = output.lines().find(|line| line.contains("TTL="))?;
    let before_ms = line.split("ms").next()?.trim_end();
    let digits_start = before_ms.rfind(|c: char| !c.is_ascii_digit())? + 1;
    before_ms[digits_start..].parse().ok()
}

fn ports() -> Result<(), Box<dyn Error>> {
    let output = Process::new("netstat").arg("-ano").output()?;
    let system = System::new_all()?;

    println!("{:<5} {:<30} {:<30} {:<12} PROGRAM", "TÜR", "YEREL", "UZAK", "DURUM");
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let columns: Vec<&str> = line.split_whitespace().collect();

        // UDP bağlantısız olduğu için netstat onda durum sütunu göstermez.
        let (kind, local, remote, state, pid) = match columns[..] {
            ["TCP", local, remote, state, pid] => ("TCP", local, remote, state, pid),
            ["UDP", local, remote, pid] => ("UDP", local, remote, "-", pid),
            _ => continue,
        };
        let program = pid
            .parse()
            .ok()
            .and_then(|pid| system.process(Pid::from_u32(pid)))
            .map(|process| process.name().to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("PID {pid}"));

        println!("{kind:<5} {local:<30} {remote:<30} {state:<12} {program}");
    }
    Ok(())
}

fn watch(seconds: Option<u64>) -> Result<(), Box<dyn Error>> {
    let mut networks = Networks::new_with_refreshed_list()?;
    let mut elapsed = 0;

    while seconds.is_none_or(|limit| elapsed < limit) {
        sleep(Duration::from_secs(1));
        networks.refresh(true);
        elapsed += 1;

        println!("--- {elapsed}. saniye");
        for (name, network) in &networks {
            // received/transmitted: son yenilemeden beri geçen bayt sayısı.
            let (down, up) = (network.received(), network.transmitted());
            if down + up > 0 {
                println!(
                    "{}: indirme {:.1} KB/s, yükleme {:.1} KB/s",
                    name.display(),
                    down as f64 / 1024.0,
                    up as f64 / 1024.0
                );
            }
        }
    }
    Ok(())
}

fn check() {
    // İnternete giden bir yol var mı? UDP'de connect paket göndermez, yalnızca
    // yol seçer. IP listesine bakmak yetmez: WSL gibi sanal ağların hep IP'si olur.
    let has_route = UdpSocket::bind("0.0.0.0:0")
        .and_then(|socket| socket.connect("1.1.1.1:443"))
        .is_ok();
    if !report("Ağ bağlantısı", has_route, "Wi-Fi'ın açık veya kablonun takılı olduğunu kontrol et.") {
        return;
    }

    // Ada değil doğrudan IP'ye bağlanır; böylece DNS sorunu bu adımı etkilemez.
    let servers = [([1, 1, 1, 1], 443), ([8, 8, 8, 8], 443)];
    let online = servers.into_iter().any(|server| {
        TcpStream::connect_timeout(&SocketAddr::from(server), Duration::from_secs(3)).is_ok()
    });
    if !report("İnternet", online, "Modemi yeniden başlat; VPN veya güvenlik duvarını kontrol et.") {
        return;
    }

    let dns = resolve("example.com").is_ok();
    if report("DNS", dns, "DNS sunucunu 1.1.1.1 veya 8.8.8.8 yapmayı dene.") {
        println!("Bağlantında sorun görünmüyor.");
    }
}

fn report(step: &str, ok: bool, advice: &str) -> bool {
    if ok {
        println!("[TAMAM] {step}");
    } else {
        println!("[SORUN] {step}\n        Öneri: {advice}");
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::parse_ping;

    #[test]
    fn reads_ping_time_in_any_language() {
        assert_eq!(parse_ping("Reply from 1.1.1.1: bytes=32 time=12ms TTL=57"), Some(12));
        assert_eq!(parse_ping("1.1.1.1 cevabı: bayt=32 süre=8ms TTL=57"), Some(8));
        assert_eq!(parse_ping("Reply from 127.0.0.1: bytes=32 time<1ms TTL=128"), Some(1));
        assert_eq!(parse_ping("Request timed out."), None);
    }
}
