use crate::state::{Pending, Shared};
use crate::*;
use rustls::{
    client::danger::HandshakeSignatureValid,
    crypto::{ring::default_provider, verify_tls13_signature},
    pki_types::{CertificateDer, PrivatePkcs8KeyDer, UnixTime},
    server::danger::{ClientCertVerified, ClientCertVerifier},
    *,
};
use serde_json::json;
use std::{
    net::{TcpListener, TcpStream},
    sync::Arc,
    time::{Duration, Instant},
};

struct Check(Shared);
impl std::fmt::Debug for Check {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("KkaepKit")
    }
}
impl ClientCertVerifier for Check {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }
    fn verify_client_cert(
        &self,
        leaf: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: UnixTime,
    ) -> std::result::Result<ClientCertVerified, Error> {
        let s = self.0.lock().unwrap();
        // Unknown identities can only start the temporary numeric comparison.
        if s.device(&hex(&hash(&[leaf.as_ref()]))).is_some() || s.open() {
            Ok(ClientCertVerified::assertion())
        } else {
            Err(Error::InvalidCertificate(CertificateError::UnknownIssuer))
        }
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, Error> {
        Err(Error::General("TLS 1.3 required".into()))
    }
    fn verify_tls13_signature(
        &self,
        msg: &[u8],
        cert: &CertificateDer<'_>,
        sig: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(
            msg,
            cert,
            sig,
            &default_provider().signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}
struct Timed {
    stream: TcpStream,
    deadline: Instant,
}
impl Read for Timed {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        self.stream.read(b)
    }
}
impl Write for Timed {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.stream.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}
type Channel = StreamOwned<ServerConnection, Timed>;
fn message(c: &mut Channel) -> Result<Value> {
    c.sock.deadline = Instant::now() + Duration::from_secs(3);
    read(c)
}

pub fn identity() -> Result<(Vec<u8>, Vec<u8>)> {
    let file = root().join("identity.dpapi");
    if !file.try_exists()? {
        if root().join("devices.json").try_exists()? {
            return Err("Missing identity".into());
        }
        let pair = rcgen::generate_simple_self_signed(vec!["kkaepkit.local".into()])?;
        let value =
            serde_json::to_vec(&(pair.cert.der().as_ref(), pair.signing_key.serialize_der()))?;
        platform::save(&file, &platform::protect(&value, true)?)?;
    }
    Ok(serde_json::from_slice(&platform::protect(
        &std::fs::read(file)?,
        false,
    )?)?)
}
pub fn configure(state: Shared) -> Result<(Arc<ServerConfig>, [u8; 32])> {
    let (cert, key) = identity()?;
    configure_identity(state, cert, key)
}
fn configure_identity(
    state: Shared,
    cert: Vec<u8>,
    key: Vec<u8>,
) -> Result<(Arc<ServerConfig>, [u8; 32])> {
    let pc = hash(&[&cert]);
    let mut config = ServerConfig::builder_with_provider(Arc::new(default_provider()))
        .with_protocol_versions(&[&version::TLS13])?
        .with_client_cert_verifier(Arc::new(Check(state)))
        .with_single_cert(vec![cert.into()], PrivatePkcs8KeyDer::from(key).into())?;
    config.send_tls13_tickets = 0;
    Ok((Arc::new(config), pc))
}
fn expect(c: &mut Channel, op: &str) -> Result<Value> {
    let v = message(c)?;
    if v["op"] != op {
        return Err("unexpected message".into());
    }
    Ok(v)
}
fn pair(
    c: &mut Channel,
    s: &Shared,
    id: &str,
    pc: &[u8; 32],
    phone: &[u8; 32],
    hello: &Value,
) -> Result<()> {
    let commit = bytes(&hello["commit"])?;
    let nh = random()?;
    write(c, &json!({"op":"challenge","nonce":hex(&nh)}))?;
    let np = bytes(&expect(c, "reveal")?["nonce"])?;
    let digits = code(pc, phone, &np, &nh, &commit)?;
    let name = hello["name"]
        .as_str()
        .unwrap_or("")
        .chars()
        .filter(|ch| ch.is_alphanumeric() || " -_".contains(*ch))
        .take(40)
        .collect::<String>();
    {
        let mut state = s.lock().unwrap();
        if !state.open() || state.pending.is_some() {
            return Err("closed".into());
        }
        state.pending = Some(Pending {
            id: id.into(),
            fingerprint: hex(phone),
            name: if name.is_empty() {
                "Android".into()
            } else {
                name
            },
            code: digits,
            confirmed: false,
            approved: None,
        });
    }
    write(c, &json!({"op":"compare"}))?;
    loop {
        let v = message(c)?;
        let allowed = {
            let mut state = s.lock().unwrap();
            if !state.open() {
                return Err("expired".into());
            }
            let p = state
                .pending
                .as_mut()
                .filter(|p| p.id == id)
                .ok_or("rejected")?;
            match v["op"].as_str() {
                Some("confirm") => p.confirmed = true,
                Some("poll") => (),
                _ => return Err("cancel".into()),
            }
            p.confirmed && p.approved.is_some()
        };
        if allowed {
            write(c, &json!({"op":"accept"}))?;
            expect(c, "ack")?;
            s.lock().unwrap().finish(id)?;
            return Ok(());
        }
        write(c, &json!({"op":"waiting"}))?;
    }
}
fn session(
    c: &mut Channel,
    s: &Shared,
    pc: &[u8; 32],
    control: &std::sync::Mutex<()>,
) -> Result<()> {
    while c.conn.is_handshaking() {
        c.conn.complete_io(&mut c.sock)?;
    }
    let leaf = c
        .conn
        .peer_certificates()
        .and_then(|certs| certs.first())
        .ok_or("certificate")?;
    let phone = hash(&[leaf.as_ref()]);
    let fp = hex(&phone);
    let hello = expect(c, "hello")?;
    if hello["v"] == VERSION && hello["channel"] == "video" {
        let sock = c.sock.stream.try_clone()?;
        return video::stream(c, &sock, s, &fp, &hello);
    }
    let _single = control.try_lock().map_err(|_| "busy")?;
    struct Cleanup<'a>(&'a Shared);
    impl Drop for Cleanup<'_> {
        fn drop(&mut self) {
            let mut st = self.0.lock().unwrap();
            st.online = None;
            st.video.session.clear();
            st.video.stop();
        }
    }
    let _cleanup = Cleanup(s);
    if hello["v"] != VERSION || hello["channel"] != "control" {
        write(c, &json!({"op":"version","v":VERSION}))?;
        return Err("version".into());
    }
    let known = s.lock().unwrap().device(&fp).is_some();
    if !known && hello["recover"] == true {
        write(c, &json!({"op":"reset"}))?;
        return Err("revoked".into());
    }
    if !known {
        let id = hex(&random()?);
        let result = pair(c, s, &id, pc, &phone, &hello);
        if result.is_err() {
            let mut state = s.lock().unwrap();
            if state.pending.as_ref().is_some_and(|p| p.id == id) {
                state.pending = None;
                state.fail();
            } else if state.open() && hello.get("commit").is_some() && state.pending.is_none() {
                state.fail();
            }
            drop(state);
            let _ = write(c, &json!({"op":"denied"}));
        }
        result?;
    } else if hello["registered"] != true {
        write(c, &json!({"op":"reset"}))?;
        return Err("missing peer pin".into());
    }
    let session = hex(&random()?);
    let mut previous = Instant::now();
    let mut first = true;
    let mut history = deck::History::default();
    let mut result = Value::Null;
    loop {
        let (mask, video, ratio, task, buttons, locked, reconnect) = {
            let mut state = s.lock().unwrap();
            let mask = state.device(&fp).ok_or("revoked")?.mask;
            if first {
                state.video.session = session.clone();
                state.online = Some((fp.clone(), c.sock.stream.try_clone()?));
            }
            let video = state.video.remote(mask);
            let locked = video["status"] == "locked" || !video::unlocked();
            (
                mask,
                video,
                state.profile.ratio(),
                if mask & 2 != 0 && !locked {
                    state.task.snapshot(false)
                } else {
                    Value::Null
                },
                if mask & 2 != 0 && !locked {
                    state.deck.snapshot(false)
                } else {
                    Value::Null
                },
                locked,
                state.reconnect(),
            )
        };
        write(
            c,
            &json!({"op":"snapshot","locked":locked,"reconnect":reconnect,"pad":true,"v":VERSION,"session":session,"mask":mask,"task":task,"deck":buttons,"ratio":ratio,"result":result,"video":video,"clock":capture::now()}),
        )?;
        first = false;
        c.sock.deadline = Instant::now() + Duration::from_secs(3);
        let ping = match read_control(c, &session)? {
            Control::Json(v) => v,
            Control::Pad(packet) => {
                if previous.elapsed() > Duration::from_secs(3) {
                    return Err("heartbeat".into());
                }
                let st = s.lock().unwrap();
                let allowed = st.device(&fp).ok_or("revoked")?.permits("input");
                let (status, message) = packet.apply(allowed, &mut history);
                result = json!({"seq":packet.seq,"status":status,"message":message,"clock":capture::now()});
                previous = Instant::now();
                continue;
            }
        };
        if ping["session"] != session || previous.elapsed() > Duration::from_secs(3) {
            return Err("heartbeat".into());
        }
        result = Value::Null;
        if ping["op"] == "ratio" {
            let mut state = s.lock().unwrap();
            let allowed = state.device(&fp).ok_or("revoked")?.permits("view") && video::unlocked();
            let applied = allowed
                && ping["epoch"] == state.video.epoch()
                && ping["previous"] == state.profile.ratio()
                && {
                    let crate::state::State {
                        profile,
                        video,
                        deck,
                        ..
                    } = &mut *state;
                    profile.change(
                        &root().join("layouts.dat"),
                        video,
                        deck,
                        &json!({"op":"ratio","mask":ping["ratio"]}),
                    )
                };
            result = json!({"applied":applied});
        } else if matches!(ping["op"].as_str(), Some("task.run" | "task.stop")) {
            let mut st = s.lock().unwrap();
            let allowed = st.device(&fp).ok_or("revoked")?.permits("input");
            let message = st.task.remote(&ping, allowed, &mut history);
            result = json!({"seq":ping["seq"].as_u64(),"status":"task","message":message,"clock":capture::now()});
        } else if ping["op"] == "command" {
            let st = s.lock().unwrap();
            let allowed = st.device(&fp).ok_or("revoked")?.permits("input");
            let (status, message) = st.deck.run(&ping, allowed, &mut history);
            result = json!({"seq":ping["seq"].as_u64(),"status":status,"message":message,"clock":capture::now()});
        } else if ping["op"] != "ping" {
            let reason = s
                .lock()
                .unwrap()
                .device(&fp)
                .ok_or("revoked")?
                .check_operation(ping["op"].as_str().unwrap_or_default());
            write(c, &json!({"op":"result","status":reason}))?;
            return Err("not a heartbeat".into());
        }
        s.lock().unwrap().video.report(&ping);
        previous = Instant::now();
    }
}
pub fn listen(listener: TcpListener, state: Shared, config: Arc<ServerConfig>, pc: [u8; 32]) {
    // One active phone for R1. A second connection may never displace it.
    let control = Arc::new(std::sync::Mutex::new(()));
    for sock in listener.incoming().flatten() {
        let Ok(addr) = sock.peer_addr() else { continue };
        if !matches!(addr.ip(),std::net::IpAddr::V4(ip) if ip.is_private()||ip.is_loopback()) {
            continue;
        }
        let timeout = Some(Duration::from_secs(3));
        if sock.set_read_timeout(timeout).is_err() || sock.set_write_timeout(timeout).is_err() {
            continue;
        }
        let _ = sock.set_nodelay(true);
        let Ok(conn) = ServerConnection::new(config.clone()) else {
            continue;
        };
        let mut c = StreamOwned::new(
            conn,
            Timed {
                stream: sock,
                deadline: Instant::now() + Duration::from_secs(3),
            },
        );
        if Arc::strong_count(&control) > 6 {
            continue;
        }
        let state = state.clone();
        let control = control.clone();
        std::thread::spawn(move || {
            let _ = session(&mut c, &state, &pc, &control);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn ten_reconnections_require_fresh_sessions_and_current_permissions() -> Result<()> {
        let host = rcgen::generate_simple_self_signed(vec!["localhost".into()])?;
        let phone = rcgen::generate_simple_self_signed(vec!["probe.local".into()])?;
        let mut roots = RootCertStore::empty();
        roots.add(host.cert.der().clone())?;
        let fp = hex(&hash(&[phone.cert.der().as_ref()]));
        let client = Arc::new(
            ClientConfig::builder_with_provider(Arc::new(default_provider()))
                .with_protocol_versions(&[&version::TLS13])?
                .with_root_certificates(roots)
                .with_client_auth_cert(
                    vec![phone.cert.der().clone()],
                    PrivatePkcs8KeyDer::from(phone.signing_key.serialize_der()).into(),
                )?,
        );
        let mut state = state::tests::empty();
        let file = std::env::temp_dir().join(format!("kkaep-session-{}.json", hex(&random()?)));
        state.test_device(file.clone(), &fp)?;
        let shared = Arc::new(Mutex::new(state));
        let (server, pc) = configure_identity(
            shared.clone(),
            host.cert.der().to_vec(),
            host.signing_key.serialize_der(),
        )?;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let mut ids = std::collections::HashSet::new();
        let mut old = String::new();
        for n in 0..=12 {
            let mask = if n % 2 == 0 { 3 } else { 1 };
            {
                let mut st = shared.lock().unwrap();
                if n == 11 {
                    st.command(&json!({"v":1,"op":"revoke","id":fp}));
                } else if n == 12 {
                    st.command(&json!({"v":1,"op":"open"}));
                } else {
                    st.command(&json!({"v":1,"op":"set","id":fp,"mask":mask}));
                }
            }
            let sock = TcpStream::connect(listener.local_addr()?)?;
            sock.set_read_timeout(Some(Duration::from_secs(4)))?;
            let (stream, _) = listener.accept()?;
            let mut c = StreamOwned::new(
                ServerConnection::new(server.clone())?,
                Timed {
                    stream,
                    deadline: Instant::now() + Duration::from_secs(3),
                },
            );
            let s = shared.clone();
            let worker = std::thread::spawn(move || session(&mut c, &s, &pc, &Mutex::new(())));
            let mut phone = StreamOwned::new(
                ClientConnection::new(client.clone(), "localhost".try_into()?)?,
                sock,
            );
            let response = write(
                &mut phone,
                &json!({"op":"hello","v":1,"channel":"control","registered":true,"recover":n>0}),
            )
            .and_then(|_| read(&mut phone));
            if n == 11 {
                assert!(response.is_err());
            } else if n == 12 {
                assert_eq!(response?["op"], "reset");
            } else {
                let snap = response?;
                assert_eq!(snap["op"], "snapshot");
                assert_eq!(snap["mask"], mask);
                assert_eq!(snap["reconnect"], true);
                assert!(snap["locked"].is_boolean() && snap["ratio"].is_number());
                assert!(snap["result"].is_null());
                if mask == 1 || snap["locked"] == true {
                    assert!(snap["deck"].is_null() && snap["task"].is_null());
                }
                let id = snap["session"].as_str().unwrap().to_string();
                assert!(ids.insert(id.clone()));
                if n > 0 {
                    write(
                        &mut phone,
                        &json!({"op":"command","session":old,"seq":1,"index":0}),
                    )?;
                    assert!(read(&mut phone).is_err());
                }
                old = id;
            }
            drop(phone);
            assert!(worker.join().unwrap().is_err());
            let st = shared.lock().unwrap();
            assert!(st.video.session.is_empty() && st.online.is_none() && st.pending.is_none());
        }
        std::fs::remove_file(file)?;
        Ok(())
    }
}
