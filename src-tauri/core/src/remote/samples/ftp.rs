use super::{certified, seconds, serve, set_time, Ways};
use crate::remote::listed::utc_text;
use encoding_rs::EUC_KR;
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    net::{Shutdown, TcpListener, TcpStream},
    sync::{atomic::Ordering, Arc},
};

trait Stream: Read + Write {}
impl<T: Read + Write> Stream for T {}

fn wrap(stream: TcpStream, tls: Option<&Arc<ServerConfig>>) -> Option<Box<dyn Stream>> {
    let Some(config) = tls else { return Some(Box::new(stream)) };
    let mut stream = StreamOwned::new(ServerConnection::new(config.clone()).ok()?, stream);
    while stream.conn.is_handshaking() {
        stream.conn.complete_io(&mut stream.sock).ok()?;
    }
    Some(Box::new(stream))
}

pub fn start(ways: Arc<Ways>, is_safe: bool, is_old: bool) -> u16 {
    let tls = is_safe.then(certified);
    serve(ways, move |stream, ways| {
        let _ = talk(stream, &ways, tls.as_ref(), is_old);
    })
}

fn say(wire: &mut BufReader<Box<dyn Stream>>, text: &[u8]) -> Option<()> {
    let wire = wire.get_mut();
    wire.write_all(text).ok()?;
    wire.write_all(b"\r\n").ok()?;
    wire.flush().ok()
}

fn talk(stream: TcpStream, ways: &Ways, tls: Option<&Arc<ServerConfig>>, is_old: bool) -> Option<()> {
    let raw = stream.try_clone().ok()?;
    let mut wire = BufReader::new(wrap(stream, None)?);
    let encode = |text: &str| if is_old { EUC_KR.encode(text).0.into_owned() } else { text.as_bytes().to_vec() };
    let (mut user, mut is_in, mut here) = (String::new(), false, "/".to_string());
    let (mut door, mut from, mut moving, mut is_shut): (Option<TcpListener>, u64, _, _) = (None, 0, None, false);
    say(&mut wire, b"220-hello\r\n220 ready")?;
    loop {
        let mut line = Vec::new();
        if wire.read_until(b'\n', &mut line).ok()? == 0 || !ways.spend(0) {
            let _ = raw.shutdown(Shutdown::Both);
            return None;
        }
        // 비밀번호는 오래된 서버에도 UTF-8로 보낸다.
        let line = String::from_utf8(line)
            .or_else(|line| if is_old { Ok(EUC_KR.decode(line.as_bytes()).0.into_owned()) } else { Err(line) })
            .ok()?;
        let line = line.trim_end_matches(['\r', '\n']);
        let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
        let path =
            if rest.starts_with('/') { rest.to_string() } else { format!("{}/{rest}", here.trim_end_matches('/')) };
        let real = ways.real(&path);
        let answer = |done: std::io::Result<()>, good: &str| match done {
            Ok(()) => good.to_string(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => "550 No such file or directory".into(),
            Err(_) => "550 Failure".into(),
        };
        let reply = match verb {
            "AUTH" if tls.is_some() => {
                say(&mut wire, b"234 go on")?;
                wire = BufReader::new(wrap(raw.try_clone().ok()?, tls)?);
                continue;
            }
            "USER" => {
                user = rest.to_string();
                "331 password please".into()
            }
            "PASS" => {
                is_in = ways.is_welcome(&user, rest);
                ways.joined.fetch_add(usize::from(is_in), Ordering::Relaxed);
                if is_in { "230-welcome\r\n 230 is not the end\r\n230 in" } else { "530 Login incorrect" }.to_string()
            }
            _ if !is_in => "530 Please login".into(),
            "PROT" => {
                is_shut = rest == "P";
                "200 ok".into()
            }
            "FEAT" if !is_old => {
                "211-Features:\r\n UTF8\r\n MLST type*;size*;modify*;\r\n MFMT\r\n REST STREAM\r\n211 End".into()
            }
            "PBSZ" | "NOOP" | "TYPE" | "OPTS" => "200 ok".into(),
            "PWD" => format!("257 \"{here}\" is current"),
            "CWD" if real.is_dir() => {
                here = path;
                "250 ok".into()
            }
            "CWD" => "550 Failed to change directory".into(),
            "EPSV" if !is_old => {
                let listener = TcpListener::bind("127.0.0.1:0").ok()?;
                let port = listener.local_addr().ok()?.port();
                door = Some(listener);
                format!("229 Entering (|||{port}|)")
            }
            "PASV" => {
                let listener = TcpListener::bind("127.0.0.1:0").ok()?;
                let port = listener.local_addr().ok()?.port();
                door = Some(listener);
                // 밖에서 닿지 않는 주소를 알려 주는 서버
                format!("227 Entering Passive Mode (10,0,0,1,{},{})", port / 256, port % 256)
            }
            "REST" | "APPE" if ways.starts_over.load(Ordering::Relaxed) => "451 Append/Restart not permitted".into(),
            "STOR" if ways.starts_over.load(Ordering::Relaxed) && real.exists() => {
                "550 Overwrite permission denied".into()
            }
            "REST" => {
                from = rest.parse().ok()?;
                "350 ok".into()
            }
            "MLST" if !is_old => match fs::metadata(&real) {
                Ok(about) => {
                    let kind = if about.is_dir() { "dir" } else { "file" };
                    let at = utc_text(seconds(&real) * 1000);
                    format!("250-Listing\r\n type={kind};size={};modify={at}; {path}\r\n250 End", about.len())
                }
                Err(error) => answer(Err(error), ""),
            },
            "MFMT" if !is_old => {
                let (at, path) = rest.split_once(' ')?;
                let line = format!("type=file;modify={at}; x");
                let (item, _) = crate::remote::listed::facts(line.as_bytes())?;
                set_time(&ways.real(path), item.modified as u64 / 1000);
                "213 ok".into()
            }
            "SIZE" | "MDTM" if !ways.knows_little.load(Ordering::Relaxed) => match fs::metadata(&real) {
                Ok(about) if about.is_file() && verb == "SIZE" => format!("213 {}", about.len()),
                Ok(about) if about.is_file() => format!("213 {}", utc_text(seconds(&real) * 1000)),
                _ => "550 Could not get file size.".into(),
            },
            "MLSD" | "LIST" if verb == "LIST" || !is_old => {
                ways.listed.fetch_add(1, Ordering::Relaxed);
                let mut text = Vec::new();
                for entry in fs::read_dir(ways.real(&here)).ok()?.flatten() {
                    let (about, name) = (entry.metadata().ok()?, entry.file_name().to_string_lossy().into_owned());
                    // 점으로 시작하는 것은 `ls`처럼 빼고 적는 서버가 많다.
                    if verb == "LIST" && name.starts_with('.') {
                        continue;
                    }
                    let line = if verb == "MLSD" {
                        let kind = if about.is_dir() { "dir" } else { "file" };
                        format!(
                            "type={kind};size={};modify={}; {name}",
                            about.len(),
                            utc_text(seconds(&entry.path()) * 1000)
                        )
                    } else {
                        let kind = if about.is_dir() { 'd' } else { '-' };
                        format!("{kind}rw-r--r--   1 ftp ftp {:>12} Mar  5  2021 {name}", about.len())
                    };
                    text.extend(encode(&line));
                    text.extend(b"\r\n");
                }
                for name in ways.odd_names(&here) {
                    let line = if verb == "MLSD" { "type=file;size=1;" } else { "-rw-r--r-- 1 ftp ftp 1 Mar  5  2021" };
                    text.extend(encode(&format!("{line} {name}\r\n")));
                }
                say(&mut wire, b"150 here it comes")?;
                let mut data = wrap(door.take()?.accept().ok()?.0, tls.filter(|_| is_shut))?;
                data.write_all(&text).and_then(|()| data.flush()).ok()?;
                drop(data);
                "226 done".into()
            }
            "RETR" => match fs::File::open(&real) {
                Err(error) => answer(Err(error), ""),
                Ok(mut file) => {
                    file.seek(SeekFrom::Start(std::mem::take(&mut from))).ok()?;
                    say(&mut wire, b"150 here it comes")?;
                    let mut data = wrap(door.take()?.accept().ok()?.0, tls.filter(|_| is_shut))?;
                    let mut block = [0; 16 << 10];
                    loop {
                        let size = file.read(&mut block).ok()?;
                        if size == 0 {
                            break;
                        }
                        if !ways.spend(size) {
                            let _ = raw.shutdown(Shutdown::Both);
                            return None;
                        }
                        data.write_all(&block[..size]).ok()?;
                    }
                    data.flush().ok()?;
                    drop(data);
                    "226 done".into()
                }
            },
            "STOR" | "APPE" => {
                let is_new = verb == "STOR";
                let file = fs::File::options().create(true).append(!is_new).write(true).truncate(is_new).open(&real);
                match file {
                    Err(error) => answer(Err(error), ""),
                    Ok(mut file) => {
                        say(&mut wire, b"150 send it")?;
                        let mut data = wrap(door.take()?.accept().ok()?.0, tls.filter(|_| is_shut))?;
                        let mut block = [0; 16 << 10];
                        let mut is_full = false;
                        while let Ok(size @ 1..) = data.read(&mut block) {
                            if !ways.spend(size) {
                                let _ = raw.shutdown(Shutdown::Both);
                                return None;
                            }
                            is_full = ways.is_full.load(Ordering::Relaxed);
                            if is_full {
                                break;
                            }
                            file.write_all(&block[..size]).ok()?;
                        }
                        drop(data);
                        if is_full { "452 Insufficient storage" } else { "226 done" }.into()
                    }
                }
            }
            "MKD" => answer(fs::create_dir(&real), "257 made"),
            "DELE" => answer(fs::remove_file(&real), "250 ok"),
            "RMD" => answer(fs::remove_dir(&real), "250 ok"),
            "RNFR" => {
                moving = Some(real.clone());
                answer(fs::metadata(&real).map(drop), "350 go on")
            }
            "RNTO" => answer(fs::rename(moving.take()?, &real), "250 ok"),
            "QUIT" => return Some(()),
            _ => "500 Unknown command".into(),
        };
        say(&mut wire, &encode(&reply))?;
    }
}
