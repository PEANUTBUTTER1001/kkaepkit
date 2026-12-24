use super::{capture::Capture, encoder::Encoder, now};
use std::{
    fs::File,
    io::{Read, Write},
    net::{Ipv4Addr, TcpStream},
    time::{Duration, Instant},
};
use windows::{
    Win32::{Foundation::*, Media::MediaFoundation::*},
    core::*,
};

fn packet(out: &mut impl Write, start: u64, sent: u64, data: &[u8]) -> std::io::Result<()> {
    out.write_all(&(data.len() as u32).to_be_bytes())?;
    out.write_all(&start.to_be_bytes())?;
    out.write_all(&sent.to_be_bytes())?;
    out.write_all(data)
}

pub fn run(activation: &IMFActivate) -> Result<()> {
    let arg = std::env::args().nth(1);
    let mut socket = if let Some(arg) = arg {
        let ip = arg
            .parse::<Ipv4Addr>()
            .ok()
            .filter(Ipv4Addr::is_private)
            .ok_or_else(|| Error::new(E_INVALIDARG, "Expected private phone IPv4 address"))?;
        let mut s = TcpStream::connect_timeout(&(ip, 8421).into(), Duration::from_secs(5))?;
        s.set_nodelay(true)?;
        s.set_write_timeout(Some(Duration::from_secs(2)))?;
        s.set_read_timeout(Some(Duration::from_secs(3)))?;
        // Answer the phone's clock probes before sending any video.
        for _ in 0..8 {
            let mut ping = [0; 4];
            s.read_exact(&mut ping)?;
            if &ping != b"KK00" {
                return Err(Error::new(E_INVALIDARG, "Invalid clock probe"));
            }
            s.write_all(&now().to_be_bytes())?;
        }
        Some(s)
    } else {
        None
    };
    let count: usize = if socket.is_none() {
        90
    } else if std::env::args().nth(2).as_deref() == Some("--warmup") {
        18_900
    } else {
        900
    };
    if let Some(s) = &mut socket {
        s.write_all(&(count as u32).to_be_bytes())?;
    }
    let root = std::path::Path::new("r0-data");
    std::fs::create_dir_all(root)?;
    let base = root.join(now().to_string());
    std::fs::create_dir(&base)?;
    println!("results={}", base.display());
    let cap = Capture::start()?;
    cap.snapshot(&cap.frame(0)?, &base.join("frame.ppm"))?;
    let enc = Encoder::new(activation, &cap.device)?;
    let mut raw = File::create(base.join("sample.h264"))?;
    let mut file = File::create(base.join("sample.kk"))?;
    let mut log = File::create(base.join("pc.csv"))?;
    writeln!(
        log,
        "id,start_us,capture_us,convert_submit_us,encoder_output_us,socket_write_us,bytes"
    )?;
    let mut times = Vec::new();
    let mut received = 0;
    let clock = Instant::now();
    loop {
        let event = enc.next()?;
        if event == METransformNeedInput && times.len() < count {
            let index = times.len() as u32;
            let due = Duration::from_secs_f64(index as f64 / 30.);
            std::thread::sleep(due.saturating_sub(clock.elapsed()));
            let start = now();
            let frame = cap.frame(index + 1)?;
            let captured = now();
            let texture = cap.convert(&frame)?;
            drop(frame);
            let converted = now();
            enc.input(&texture, index)?;
            times.push((start, captured, converted));
            if times.len() == count {
                enc.drain()?;
            }
        } else if event == METransformHaveOutput {
            let (id, data) = enc.output()?;
            let sent = now();
            if id != received {
                return Err(Error::new(
                    E_FAIL,
                    format!("Out-of-order output {id} expected {received}"),
                ));
            }
            let (start, captured, converted) = times[id];
            if let Some(s) = &mut socket {
                packet(s, start, sent, &data)?;
            }
            let written = now();
            if id < 900 {
                raw.write_all(&data)?;
                packet(&mut file, start, sent, &data)?;
            }
            writeln!(
                log,
                "{id},{start},{},{},{},{},{}",
                captured - start,
                converted - captured,
                sent - converted,
                written - sent,
                data.len()
            )?;
            received += 1;
        } else if event == METransformDrainComplete {
            break;
        }
    }
    println!(
        "encoded={received}/{count} elapsed_ms={}",
        clock.elapsed().as_millis()
    );
    if received != count {
        return Err(Error::new(E_FAIL, "Missing output frames"));
    }
    Ok(())
}

#[test]
fn packet_layout() {
    let mut bytes = Vec::new();
    packet(&mut bytes, 7, 9, &[0, 0, 1, 5]).unwrap();
    assert_eq!(
        bytes,
        [
            0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 1, 5
        ]
    );
}
