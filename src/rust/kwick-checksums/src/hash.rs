use std::fs::File;
use std::io::{self, ErrorKind, Read};
use std::os::unix::io::AsRawFd;
use std::path::Path;
use std::sync::mpsc::sync_channel;
use std::sync::Arc;
use std::thread;

use sha2::digest::DynDigest;

use crate::sums::{Hashes, ALGOS};

pub const CHUNK: usize = 1 << 20;
const PARALLEL_MIN: usize = 65536;

type Hasher = Box<dyn DynDigest + Send>;

fn new_hasher(a: &str) -> Hasher {
    match a {
        "md5" => Box::new(md5::Md5::default()),
        "sha1" => Box::new(sha1::Sha1::default()),
        "sha256" => Box::new(sha2::Sha256::default()),
        "sha512" => Box::new(sha2::Sha512::default()),
        "sha3_256" => Box::new(sha3::Sha3_256::default()),
        "sha3_512" => Box::new(sha3::Sha3_512::default()),
        _ => Box::new(blake2::Blake2b512::default()),
    }
}

pub fn hex(b: &[u8]) -> String {
    const D: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(b.len() * 2);
    for &x in b {
        s.push(D[(x >> 4) as usize] as char);
        s.push(D[(x & 15) as usize] as char);
    }
    s
}

fn fill(r: &mut dyn Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

fn take_buffer(pool: &mut Vec<Arc<Vec<u8>>>) -> Arc<Vec<u8>> {
    match pool.iter().position(|b| Arc::strong_count(b) == 1) {
        Some(i) => pool.swap_remove(i),
        None => Arc::new(vec![0u8; CHUNK]),
    }
}

pub fn hash_stream(r: &mut dyn Read, algos: Option<&[&'static str]>, progress: &mut dyn FnMut(u64), cancelled: &dyn Fn() -> bool) -> io::Result<Option<Hashes>> {
    let names: Vec<&'static str> = match algos {
        Some(a) => a.to_vec(),
        None => ALGOS.iter().map(|(a, _)| *a).collect(),
    };
    let hashers: Vec<Hasher> = names.iter().map(|a| new_hasher(a)).collect();
    let result = thread::scope(|s| -> io::Result<Option<Vec<Hasher>>> {
        let mut local = hashers;
        let mut workers = Vec::new();
        let mut pool: Vec<Arc<Vec<u8>>> = Vec::new();
        let mut done: u64 = 0;
        loop {
            if cancelled() {
                return Ok(None);
            }
            let mut slot = take_buffer(&mut pool);
            let n = fill(r, Arc::get_mut(&mut slot).expect("free buffer"))?;
            if n == 0 {
                break;
            }
            if workers.is_empty() && (n < PARALLEL_MIN || local.len() < 2) {
                for h in local.iter_mut() {
                    h.update(&slot[..n]);
                }
            } else {
                if workers.is_empty() {
                    for mut h in local.drain(..) {
                        let (tx, rx) = sync_channel::<(Arc<Vec<u8>>, usize)>(2);
                        let jh = s.spawn(move || {
                            for (b, n) in rx {
                                h.update(&b[..n]);
                            }
                            h
                        });
                        workers.push((tx, jh));
                    }
                }
                for (tx, _) in &workers {
                    let _ = tx.send((slot.clone(), n));
                }
            }
            pool.push(slot);
            done += n as u64;
            progress(done);
        }
        if workers.is_empty() {
            return Ok(Some(local));
        }
        Ok(Some(workers.into_iter().map(|(tx, jh)| {
            drop(tx);
            jh.join().expect("hasher thread")
        }).collect()))
    })?;
    Ok(result.map(|hs| names.into_iter().zip(hs).map(|(n, h)| (n, hex(&h.finalize()))).collect()))
}

pub fn hash_file(path: &Path, progress: &mut dyn FnMut(u64), cancelled: &dyn Fn() -> bool) -> io::Result<Option<Hashes>> {
    let mut f = File::open(path)?;
    unsafe {
        libc::posix_fadvise(f.as_raw_fd(), 0, 0, libc::POSIX_FADV_SEQUENTIAL);
    }
    hash_stream(&mut f, None, progress, cancelled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::io::Cursor;

    pub fn sample() -> Vec<u8> {
        b"KwickOS checksum test\n".repeat(100000)
    }

    #[test]
    fn known_vectors() {
        let got = hash_stream(&mut Cursor::new(b"abc".to_vec()), None, &mut |_| {}, &|| false).unwrap().unwrap();
        let want = [
            ("md5", "900150983cd24fb0d6963f7d28e17f72"),
            ("sha1", "a9993e364706816aba3e25717850c26c9cd0d89d"),
            ("sha256", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
            ("sha512", "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"),
            ("sha3_256", "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532"),
            ("sha3_512", "b751850b1a57168a5693cd924b6b096e08f621827444f70d884f5d0240d2712e10e116e9192af3c91a7ec57647e3934057340b4cf408d5a56592f8274eec53f0"),
            ("blake2b", "ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d17d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923"),
        ];
        assert_eq!(got, want.iter().map(|(a, h)| (*a, h.to_string())).collect::<Hashes>());
    }

    #[test]
    fn parallel_matches_sequential() {
        let data = sample();
        let mut seen = Vec::new();
        let par = hash_stream(&mut Cursor::new(data.clone()), None, &mut |n| seen.push(n), &|| false).unwrap().unwrap();
        assert_eq!(*seen.last().unwrap(), data.len() as u64);
        assert!(seen.len() > 1);
        assert!(seen.windows(2).all(|w| w[0] < w[1]));
        for (i, (a, h)) in par.iter().enumerate() {
            let mut one = Cursor::new(data.clone());
            let mut seq = new_hasher(a);
            let mut buf = Vec::new();
            one.read_to_end(&mut buf).unwrap();
            seq.update(&buf);
            assert_eq!(&hex(&seq.finalize()), h, "{}", i);
        }
    }

    #[test]
    fn empty_input() {
        let got = hash_stream(&mut Cursor::new(Vec::new()), Some(&["md5", "sha256"]), &mut |_| {}, &|| false).unwrap().unwrap();
        assert_eq!(got[0], ("md5", "d41d8cd98f00b204e9800998ecf8427e".to_string()));
        assert_eq!(got[1].1, "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    }

    #[test]
    fn cancel_stops_reading() {
        let calls = Cell::new(0);
        let got = hash_stream(&mut Cursor::new(sample()), None, &mut |_| {}, &|| {
            calls.set(calls.get() + 1);
            calls.get() > 1
        });
        assert!(got.unwrap().is_none());
        assert_eq!(calls.get(), 2);
    }
}
