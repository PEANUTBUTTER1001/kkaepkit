use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
};
use serde_json::Value;
use std::{
    io::{self, Read, Write},
    path::PathBuf,
};

pub mod deck;
mod job;
mod pad;
pub mod platform;
mod profile;
pub mod state;
mod task;
pub mod tls;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
pub const PORT: u16 = 8421;
pub const VERSION: u64 = 1;
pub const MAX_CONTROL: usize = 1024 * 1024;
pub const MAX_VIDEO: usize = 4 * 1024 * 1024;
pub const PERMISSIONS: [&str; 5] = ["view", "input", "clip", "file", "cam"];

pub fn root() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA")).join("KkaepKit")
}
pub fn random() -> Result<[u8; 32]> {
    let mut n = [0; 32];
    SystemRandom::new().fill(&mut n).map_err(|_| "random")?;
    Ok(n)
}
pub fn hash(parts: &[&[u8]]) -> [u8; 32] {
    let mut h = digest::Context::new(&digest::SHA256);
    for part in parts {
        h.update(part);
    }
    h.finish().as_ref().try_into().unwrap()
}
pub fn hex(input: &[u8]) -> String {
    input.iter().map(|x| format!("{x:02x}")).collect()
}
pub fn bytes(v: &Value) -> Result<[u8; 32]> {
    let s = v.as_str().ok_or("hex")?;
    if s.len() != 64 || !s.is_ascii() {
        return Err("hex".into());
    }
    let mut data = [0; 32];
    for (i, x) in data.iter_mut().enumerate() {
        *x = u8::from_str_radix(&s[2 * i..2 * i + 2], 16)?;
    }
    Ok(data)
}
pub fn code(
    pc: &[u8; 32],
    phone: &[u8; 32],
    np: &[u8; 32],
    nh: &[u8; 32],
    commit: &[u8; 32],
) -> Result<String> {
    if &hash(&[b"KK1-commit", pc, phone, np]) != commit {
        return Err("commit mismatch".into());
    }
    let d = hash(&[b"KK1-code", pc, phone, np, nh]);
    Ok(format!(
        "{:06}",
        u32::from_be_bytes(d[..4].try_into()?) % 1_000_000
    ))
}
pub fn read(r: &mut impl Read) -> Result<Value> {
    match read_control(r, "")? {
        Control::Json(v) => Ok(v),
        Control::Pad(_) => Err("frame".into()),
    }
}
enum Control {
    Json(Value),
    Pad(pad::Packet),
}
fn read_control(r: &mut impl Read, session: &str) -> Result<Control> {
    let mut header = [0; 6];
    r.read_exact(&mut header)?;
    let size = u32::from_be_bytes(header[..4].try_into()?) as usize;
    if header[4..] == [1, 1] && size == pad::SIZE && session.len() == 64 {
        let mut data = [0; pad::SIZE];
        r.read_exact(&mut data)?;
        return Ok(Control::Pad(pad::Packet::decode(&data, session)?));
    }
    if header[4..] != [1, 0] || !(2..=MAX_CONTROL).contains(&size) {
        return Err("frame".into());
    }
    let mut data = vec![0; size];
    r.read_exact(&mut data)?;
    let v: Value = serde_json::from_slice(&data)?;
    if !v.is_object() {
        return Err("message".into());
    }
    Ok(Control::Json(v))
}
pub fn write(w: &mut impl Write, v: &Value) -> Result<()> {
    let data = serde_json::to_vec(v)?;
    if data.len() > MAX_CONTROL {
        return Err(io::Error::other("length").into());
    }
    w.write_all(&(data.len() as u32).to_be_bytes())?;
    w.write_all(&[1, 0])?;
    w.write_all(&data)?;
    w.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn control_limits() {
        for data in [
            vec![],
            vec![0, 16, 0, 1, 1, 0],
            vec![0, 0, 0, 2, 2, 0],
            vec![0, 0, 0, 2, 1, 0, 123],
        ] {
            assert!(read(&mut &data[..]).is_err());
        }
        let mut data = vec![];
        let v = serde_json::json!({"op":"hello","name":"깹키트"});
        write(&mut data, &v).unwrap();
        assert_eq!(read(&mut &data[..]).unwrap(), v);
    }
    #[test]
    fn commitment_binds_peers() {
        let (a, b, n, h) = ([1; 32], [2; 32], [3; 32], [4; 32]);
        let c = hash(&[b"KK1-commit", &a, &b, &n]);
        let value = code(&a, &b, &n, &h, &c).unwrap();
        assert_eq!(value.len(), 6);
        assert!(code(&a, &b, &h, &h, &c).is_err());
        assert!(code(&b, &a, &n, &h, &c).is_err());
        assert_ne!(value, code(&a, &b, &n, &n, &c).unwrap());
    }
}

mod capture;
mod encoder;

pub mod video;

pub mod layout;
