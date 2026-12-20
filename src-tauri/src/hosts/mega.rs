//! Mega share links. Files on Mega are encrypted (AES-128); the key is the
//! part of the link after `#`, which browsers never send to Mega. The app
//! reads file names and download addresses from Mega's public API, downloads
//! the encrypted bytes and decrypts them on this computer.

use std::io::{Read, Write};
use std::path::Path;

use aes::cipher::{BlockDecrypt, BlockDecryptMut, BlockEncrypt, KeyInit, KeyIvInit, StreamCipher};
use aes::Aes128;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use super::{HostError, HostFile};

const API: &str = "https://g.api.mega.co.nz/cs";

/// What a Mega link points at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MegaLink {
    File {
        id: String,
        key: String,
    },
    Folder {
        id: String,
        key: String,
        file: Option<String>,
    },
}

/// Key and nonce to decrypt one file, and the file's MAC to check it with
/// (hex, so it can be saved with a job).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileKey {
    pub key: String,
    pub iv: String,
    /// The 8-byte "meta-MAC" that ends every Mega file key: what the
    /// decrypted file must hash to. Absent in keys saved by older versions.
    #[serde(default)]
    pub mac: Option<String>,
}

impl FileKey {
    fn new(key: [u8; 16], iv: [u8; 16], mac: [u8; 8]) -> Self {
        Self {
            key: hex::encode(key),
            iv: hex::encode(iv),
            mac: Some(hex::encode(mac)),
        }
    }
}

/// Reads `mega.nz/file/ID#KEY`, `mega.nz/folder/ID#KEY[/file/ID]` and the
/// old `#!ID!KEY` / `#F!ID!KEY` forms.
pub fn parse_link(link: &str) -> Option<MegaLink> {
    let url = url::Url::parse(link).ok()?;
    let fragment = url.fragment().unwrap_or("");
    let parts: Vec<&str> = url.path().split('/').filter(|p| !p.is_empty()).collect();
    match parts.as_slice() {
        ["file", id] if !fragment.is_empty() => {
            return Some(MegaLink::File {
                id: id.to_string(),
                key: fragment.to_string(),
            })
        }
        ["folder", id] if !fragment.is_empty() => {
            let (key, file) = match fragment.split_once("/file/") {
                Some((k, f)) => (k.to_string(), Some(f.to_string())),
                None => (fragment.split('/').next().unwrap_or("").to_string(), None),
            };
            return Some(MegaLink::Folder {
                id: id.to_string(),
                key,
                file,
            });
        }
        _ => {}
    }
    // Old style: #!id!key and #F!id!key.
    let mut old = fragment.split('!');
    match (old.next(), old.next(), old.next()) {
        (Some(""), Some(id), Some(key)) => Some(MegaLink::File {
            id: id.into(),
            key: key.into(),
        }),
        (Some("F"), Some(id), Some(key)) => Some(MegaLink::Folder {
            id: id.into(),
            key: key.into(),
            file: None,
        }),
        _ => None,
    }
}

fn b64(s: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD
        .decode(
            s.trim()
                .trim_end_matches('=')
                .replace('+', "-")
                .replace('/', "_"),
        )
        .ok()
}

fn words(bytes: &[u8]) -> Vec<u32> {
    bytes
        .chunks(4)
        .map(|c| {
            let mut b = [0u8; 4];
            b[..c.len()].copy_from_slice(c);
            u32::from_be_bytes(b)
        })
        .collect()
}

fn bytes_of(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_be_bytes()).collect()
}

/// A 32-byte file key folds into the AES key and the CTR nonce; its last
/// eight bytes are the file's meta-MAC.
fn file_key(raw: &[u8]) -> Option<([u8; 16], [u8; 16], [u8; 8])> {
    if raw.len() != 32 {
        return None;
    }
    let a = words(raw);
    let key = bytes_of(&[a[0] ^ a[4], a[1] ^ a[5], a[2] ^ a[6], a[3] ^ a[7]]);
    let iv = bytes_of(&[a[4], a[5], 0, 0]);
    let mac = bytes_of(&[a[6], a[7]]);
    Some((
        key.try_into().ok()?,
        iv.try_into().ok()?,
        mac.try_into().ok()?,
    ))
}

/// The keys a node in a shared folder carries: `handle:key` pairs separated
/// by `/`, one for each share the node is in (the owner's own, every shared
/// folder above it). Only the one of the shared folder the link opens can be
/// decrypted with the link's key; it comes first here, the others after it.
fn node_keys<'a>(k: &'a str, root: &str) -> Vec<&'a str> {
    let mut pairs: Vec<(&str, &str)> = k
        .split('/')
        .filter_map(|pair| pair.split_once(':'))
        .collect();
    pairs.sort_by_key(|(handle, _)| *handle != root);
    pairs.into_iter().map(|(_, key)| key).collect()
}

/// Node keys in a shared folder are encrypted with the folder key (AES-ECB).
fn decrypt_node_key(encrypted: &[u8], folder_key: &[u8; 16]) -> Vec<u8> {
    let cipher = Aes128::new(folder_key.into());
    let mut out = encrypted.to_vec();
    for block in out.as_chunks_mut::<16>().0 {
        cipher.decrypt_block(block.as_mut_slice().into());
    }
    out
}

/// File names are stored as `MEGA{"n":"name"}`, AES-CBC encrypted with a zero IV.
fn decrypt_name(attributes: &str, key: &[u8; 16]) -> Option<String> {
    let mut data = b64(attributes)?;
    if data.is_empty() || data.len() % 16 != 0 {
        return None;
    }
    let decryptor = cbc::Decryptor::<Aes128>::new(key.into(), &[0u8; 16].into());
    let plain = decryptor
        .decrypt_padded_mut::<aes::cipher::block_padding::NoPadding>(&mut data)
        .ok()?;
    let text = std::str::from_utf8(plain).ok()?.trim_end_matches('\0');
    let json = text.strip_prefix("MEGA")?;
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    value["n"].as_str().map(str::to_string)
}

struct FolderFile {
    handle: String,
    name: String,
    size: Option<u64>,
    key: FileKey,
}

type FolderListing = (
    std::collections::HashMap<String, String>,
    std::collections::HashMap<String, String>,
    Vec<FolderFile>,
    usize,
);

/// Reads a shared folder's listing: folder names and parents (to rebuild
/// paths), the files with their names and keys, and how many files no key
/// could open. A node's key is the one its name decrypts with: a wrong key
/// turns the name into noise, so it can never be taken by mistake.
fn read_folder(nodes: &[serde_json::Value], folder_key: &[u8; 16]) -> FolderListing {
    let handles: std::collections::HashSet<&str> =
        nodes.iter().filter_map(|n| n["h"].as_str()).collect();
    // The shared folder itself: the folder whose parent is not in the listing.
    let root = nodes
        .iter()
        .find(|n| n["t"].as_i64() == Some(1) && !handles.contains(n["p"].as_str().unwrap_or("")))
        .and_then(|n| n["h"].as_str())
        .unwrap_or("");
    let mut names = std::collections::HashMap::new();
    let mut parents = std::collections::HashMap::new();
    let mut files = Vec::new();
    let mut unreadable = 0;
    for n in nodes {
        let handle = n["h"].as_str().unwrap_or_default().to_string();
        parents.insert(
            handle.clone(),
            n["p"].as_str().unwrap_or_default().to_string(),
        );
        let (Some(k), Some(at)) = (n["k"].as_str(), n["a"].as_str()) else {
            if n["t"].as_i64() == Some(0) {
                unreadable += 1;
            }
            continue;
        };
        let mut candidates = node_keys(k, root)
            .into_iter()
            .filter_map(b64)
            .map(|enc| decrypt_node_key(&enc, folder_key));
        match n["t"].as_i64() {
            Some(1) => {
                let found = candidates.find_map(|key| {
                    let key: [u8; 16] = key.get(..16)?.try_into().ok()?;
                    decrypt_name(at, &key)
                });
                if let Some(name) = found {
                    names.insert(handle, name);
                }
            }
            Some(0) => {
                let found = candidates.find_map(|key| {
                    let (aes_key, iv, mac) = file_key(&key)?;
                    Some((decrypt_name(at, &aes_key)?, FileKey::new(aes_key, iv, mac)))
                });
                match found {
                    Some((name, key)) => files.push(FolderFile {
                        handle,
                        name,
                        size: n["s"].as_u64(),
                        key,
                    }),
                    None => unreadable += 1,
                }
            }
            _ => {}
        }
    }
    (names, parents, files, unreadable)
}

async fn call(
    http: &reqwest::Client,
    folder: Option<&str>,
    body: serde_json::Value,
    cancel: &CancellationToken,
) -> Result<serde_json::Value, HostError> {
    let seq: u32 = rand::random();
    let mut url = format!("{API}?id={seq}");
    if let Some(f) = folder {
        url.push_str("&n=");
        url.push_str(&crate::pawchive::urls::enc(f));
    }
    let request = http
        .post(url)
        .header("Content-Type", "application/json")
        .body(serde_json::Value::Array(vec![body]).to_string());
    let value = super::json(request, cancel).await?;
    // Errors come back as negative numbers, alone or in the array.
    let first = match &value {
        serde_json::Value::Array(items) => items.first().cloned().unwrap_or_default(),
        other => other.clone(),
    };
    if let Some(code) = first.as_i64() {
        return Err(match code {
            -9 | -2 => HostError::NotFound,
            -11 | -16 | -17 => HostError::Refused("access denied".into()),
            -3 | -4 | -6 => HostError::Refused("Mega is busy, try later".into()),
            other => HostError::Refused(format!("Mega error {other}")),
        });
    }
    Ok(first)
}

pub async fn resolve(
    http: &reqwest::Client,
    link: &str,
    cancel: &CancellationToken,
) -> Result<Vec<HostFile>, HostError> {
    match parse_link(link).ok_or(HostError::Unsupported)? {
        MegaLink::File { id, key } => {
            let raw = b64(&key).ok_or(HostError::Unsupported)?;
            let (aes_key, iv, mac) = file_key(&raw).ok_or(HostError::Unsupported)?;
            let info = call(
                http,
                None,
                serde_json::json!({"a": "g", "g": 1, "p": id}),
                cancel,
            )
            .await?;
            let url = info["g"].as_str().ok_or(HostError::NotFound)?.to_string();
            // The name only decrypts with the right key: when it does not,
            // the file would not either, so nothing is downloaded.
            let name = info["at"]
                .as_str()
                .and_then(|at| decrypt_name(at, &aes_key))
                .ok_or(HostError::WrongKey)?;
            Ok(vec![HostFile {
                name,
                url,
                size: info["s"].as_u64(),
                folder: String::new(),
                headers: vec![],
                mega: Some(FileKey::new(aes_key, iv, mac)),
                guessed_name: false,
            }])
        }
        MegaLink::Folder { id, key, file } => {
            let folder_key: [u8; 16] = b64(&key)
                .and_then(|k| k.try_into().ok())
                .ok_or(HostError::Unsupported)?;
            let listing = call(
                http,
                Some(&id),
                serde_json::json!({"a": "f", "c": 1, "r": 1, "ca": 1}),
                cancel,
            )
            .await?;
            let nodes = listing["f"].as_array().cloned().unwrap_or_default();
            let (names, parents, files, unreadable) = read_folder(&nodes, &folder_key);
            if files.is_empty() && unreadable > 0 {
                return Err(HostError::WrongKey);
            }
            let path_of = |handle: &str| {
                let mut parts = Vec::new();
                let mut current = parents.get(handle).cloned().unwrap_or_default();
                let mut guard = 0;
                while let Some(name) = names.get(&current) {
                    parts.push(name.clone());
                    current = parents.get(&current).cloned().unwrap_or_default();
                    guard += 1;
                    if guard > 32 {
                        break;
                    }
                }
                // The shared folder's own name is the top; keep what is below it.
                parts.pop();
                parts.reverse();
                parts.join("/")
            };
            let mut out = Vec::new();
            for FolderFile {
                handle,
                name,
                size,
                key,
            } in files
            {
                if file.as_ref().is_some_and(|f| *f != handle) {
                    continue;
                }
                let info = call(
                    http,
                    Some(&id),
                    serde_json::json!({"a": "g", "g": 1, "n": handle}),
                    cancel,
                )
                .await?;
                let Some(url) = info["g"].as_str() else {
                    continue;
                };
                out.push(HostFile {
                    folder: path_of(&handle),
                    name,
                    url: url.to_string(),
                    size,
                    headers: vec![],
                    mega: Some(key),
                    guessed_name: false,
                });
                if out.len() >= 2000 {
                    break;
                }
            }
            Ok(out)
        }
    }
}

/// The chunks Mega computes a file's MAC over: 128 KiB, 256 KiB and so on
/// up to 1 MiB, then 1 MiB each.
fn mac_chunks(size: u64) -> impl Iterator<Item = u64> {
    let mut pos = 0u64;
    let mut step = 0x20000u64;
    std::iter::from_fn(move || {
        if pos >= size {
            return None;
        }
        let len = step.min(size - pos);
        pos += len;
        if step < 0x100000 {
            step += 0x20000;
        }
        Some(len)
    })
}

/// Why a Mega file could not be decrypted.
#[derive(Debug, thiserror::Error)]
pub enum DecryptError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("bad Mega key")]
    BadKey,
    /// The decrypted file does not match the MAC in its key: the download
    /// is damaged (or the key wrong). Nothing is kept.
    #[error("the file from Mega is damaged (its check does not match)")]
    Mismatch,
}

/// Decrypts a downloaded Mega file (AES-128-CTR) from `src` into `dest`,
/// checking it against the file's MAC on the way. The encrypted download is
/// left untouched, so an interrupted decryption is simply done again; on any
/// error `dest` is removed.
pub fn decrypt_file(src: &Path, dest: &Path, key: &FileKey) -> Result<(), DecryptError> {
    let hex16 = |s: &str| -> Result<[u8; 16], DecryptError> {
        hex::decode(s)
            .ok()
            .and_then(|v| v.try_into().ok())
            .ok_or(DecryptError::BadKey)
    };
    let k = hex16(&key.key)?;
    let iv = hex16(&key.iv)?;
    let expected: Option<[u8; 8]> = match &key.mac {
        Some(m) => Some(
            hex::decode(m)
                .ok()
                .and_then(|v| v.try_into().ok())
                .ok_or(DecryptError::BadKey)?,
        ),
        None => None,
    };
    let mut cipher = ctr::Ctr128BE::<Aes128>::new(&k.into(), &iv.into());
    let aes = Aes128::new(&k.into());
    // Each chunk's MAC starts from the nonce twice; the file's MAC chains
    // the chunk MACs (CBC with a zero IV).
    let mut chunk_iv = [0u8; 16];
    chunk_iv[..8].copy_from_slice(&iv[..8]);
    chunk_iv[8..].copy_from_slice(&iv[..8]);
    let mut file_mac = [0u8; 16];

    let mut input = std::io::BufReader::with_capacity(1 << 20, std::fs::File::open(src)?);
    let size = input.get_ref().metadata()?.len();
    let mut output = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(dest)?);
    let mut buf = vec![0u8; 0x100000];
    let mut run = || -> Result<(), DecryptError> {
        for len in mac_chunks(size) {
            let chunk = &mut buf[..len as usize];
            input.read_exact(chunk)?;
            cipher.apply_keystream(chunk);
            if expected.is_some() {
                let mut mac = chunk_iv;
                for block in chunk.chunks(16) {
                    for (m, b) in mac.iter_mut().zip(block) {
                        *m ^= b;
                    }
                    aes.encrypt_block((&mut mac).into());
                }
                for (f, m) in file_mac.iter_mut().zip(mac) {
                    *f ^= m;
                }
                aes.encrypt_block((&mut file_mac).into());
            }
            output.write_all(chunk)?;
        }
        output.flush()?;
        output.get_ref().sync_all()?;
        // An empty file has no MAC to compare.
        if let Some(expected) = expected.filter(|_| size > 0) {
            let w = words(&file_mac);
            if bytes_of(&[w[0] ^ w[1], w[2] ^ w[3]]) != expected {
                return Err(DecryptError::Mismatch);
            }
        }
        Ok(())
    };
    let result = run();
    if result.is_err() {
        drop(output);
        let _ = std::fs::remove_file(dest);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes::cipher::{BlockEncrypt, BlockEncryptMut};

    #[test]
    fn parses_new_and_old_links() {
        assert_eq!(
            parse_link("https://mega.nz/file/AbCd#KeY"),
            Some(MegaLink::File {
                id: "AbCd".into(),
                key: "KeY".into()
            })
        );
        assert_eq!(
            parse_link("https://mega.nz/folder/F1#FK/file/X9"),
            Some(MegaLink::Folder {
                id: "F1".into(),
                key: "FK".into(),
                file: Some("X9".into())
            })
        );
        assert_eq!(
            parse_link("https://mega.nz/#!AbCd!KeY"),
            Some(MegaLink::File {
                id: "AbCd".into(),
                key: "KeY".into()
            })
        );
        assert_eq!(
            parse_link("https://mega.co.nz/#F!F1!FK"),
            Some(MegaLink::Folder {
                id: "F1".into(),
                key: "FK".into(),
                file: None
            })
        );
        assert_eq!(parse_link("https://mega.nz/file/AbCd"), None);
    }

    /// Encrypts like Mega does, so the decrypting side is checked against
    /// the real scheme rather than against itself.
    fn mega_name(name: &str, key: &[u8; 16]) -> String {
        let mut plain = format!("MEGA{{\"n\":\"{name}\"}}").into_bytes();
        while plain.len() % 16 != 0 {
            plain.push(0);
        }
        let len = plain.len();
        let enc = cbc::Encryptor::<Aes128>::new(key.into(), &[0u8; 16].into());
        let out = enc
            .encrypt_padded_mut::<aes::cipher::block_padding::NoPadding>(&mut plain, len)
            .unwrap()
            .to_vec();
        URL_SAFE_NO_PAD.encode(out)
    }

    #[test]
    fn derives_keys_and_reads_names() {
        let raw: Vec<u8> = (0u8..32).collect();
        let (key, iv, mac) = file_key(&raw).unwrap();
        assert_eq!(&mac[..], &raw[24..]);
        let a = words(&raw);
        assert_eq!(&key[..4], &(a[0] ^ a[4]).to_be_bytes());
        assert_eq!(&iv[..8], &raw[16..24]);
        assert_eq!(&iv[8..], &[0u8; 8]);
        assert_eq!(
            decrypt_name(&mega_name("Set 1.zip", &key), &key).as_deref(),
            Some("Set 1.zip")
        );
        assert_eq!(decrypt_name(&mega_name("x", &key), &[9u8; 16]), None);
        // Folder node keys come back with the folder key.
        let folder_key = [7u8; 16];
        let cipher = Aes128::new(&folder_key.into());
        let mut enc = raw.clone();
        for block in enc.as_chunks_mut::<16>().0 {
            cipher.encrypt_block(block.as_mut_slice().into());
        }
        assert_eq!(decrypt_node_key(&enc, &folder_key), raw);
    }

    /// Mega's MAC as its own clients compute it (mega.py): CBC-MAC of each
    /// chunk from the nonce, zero padded, chained with a zero IV. Written
    /// separately from `decrypt_file` so each checks the other.
    fn reference_mac(plain: &[u8], key: &[u8; 16], iv: &[u8; 16]) -> [u8; 8] {
        let mut chunks = Vec::new();
        let (mut p, mut s) = (0usize, 0x20000usize);
        while p + s < plain.len() {
            chunks.push((p, s));
            p += s;
            if s < 0x100000 {
                s += 0x20000;
            }
        }
        chunks.push((p, plain.len() - p));
        let mut chunk_iv = [0u8; 16];
        chunk_iv[..8].copy_from_slice(&iv[..8]);
        chunk_iv[8..].copy_from_slice(&iv[..8]);
        let mut macs = Vec::new();
        for (start, len) in chunks {
            let mut data = plain[start..start + len].to_vec();
            while !data.len().is_multiple_of(16) {
                data.push(0);
            }
            let n = data.len();
            let out = cbc::Encryptor::<Aes128>::new(key.into(), &chunk_iv.into())
                .encrypt_padded_mut::<aes::cipher::block_padding::NoPadding>(&mut data, n)
                .unwrap();
            macs.extend_from_slice(&out[n - 16..]);
        }
        let n = macs.len();
        let out = cbc::Encryptor::<Aes128>::new(key.into(), &[0u8; 16].into())
            .encrypt_padded_mut::<aes::cipher::block_padding::NoPadding>(&mut macs, n)
            .unwrap();
        let w = words(&out[n - 16..]);
        bytes_of(&[w[0] ^ w[1], w[2] ^ w[3]]).try_into().unwrap()
    }

    #[test]
    fn decrypts_into_a_new_file_and_checks_the_mac() {
        let dir = tempfile::tempdir().unwrap();
        let k = [3u8; 16];
        let iv = [5u8, 6, 7, 8, 9, 10, 11, 12, 0, 0, 0, 0, 0, 0, 0, 0];
        // Sizes around every chunk and block edge, up to several 1 MiB chunks.
        for size in [
            1usize, 15, 16, 17, 0x20000, 0x20001, 0x60000, 3_000_000, 5_242_881,
        ] {
            let plain: Vec<u8> = (0..size as u32).map(|i| (i % 251) as u8).collect();
            let mut enc = plain.clone();
            ctr::Ctr128BE::<Aes128>::new(&k.into(), &iv.into()).apply_keystream(&mut enc);
            let src = dir.path().join("f.part");
            let dest = dir.path().join("f.bin");
            std::fs::write(&src, &enc).unwrap();
            let key = FileKey::new(k, iv, reference_mac(&plain, &k, &iv));
            decrypt_file(&src, &dest, &key).unwrap();
            assert_eq!(std::fs::read(&dest).unwrap(), plain, "size {size}");
            // The encrypted download is left as it was.
            assert_eq!(std::fs::read(&src).unwrap(), enc);
            // One changed byte anywhere: refused, and nothing is kept.
            let mut damaged = enc.clone();
            damaged[size / 2] ^= 1;
            std::fs::write(&src, &damaged).unwrap();
            assert!(
                matches!(decrypt_file(&src, &dest, &key), Err(DecryptError::Mismatch)),
                "size {size}"
            );
            assert!(!dest.exists());
        }
        // Decrypting twice gives the same file (an interrupted run is redone).
        let plain = vec![7u8; 100_000];
        let mut enc = plain.clone();
        ctr::Ctr128BE::<Aes128>::new(&k.into(), &iv.into()).apply_keystream(&mut enc);
        let (src, dest) = (dir.path().join("g.part"), dir.path().join("g.bin"));
        std::fs::write(&src, &enc).unwrap();
        let key = FileKey::new(k, iv, reference_mac(&plain, &k, &iv));
        std::fs::write(&dest, b"half written by a run that was cut short").unwrap();
        decrypt_file(&src, &dest, &key).unwrap();
        decrypt_file(&src, &dest, &key).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), plain);
        // Keys saved by older versions have no MAC: decrypted without a check.
        let old = FileKey {
            mac: None,
            ..key.clone()
        };
        decrypt_file(&src, &dest, &old).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), plain);
        // An empty file decrypts to an empty file.
        std::fs::write(&src, b"").unwrap();
        decrypt_file(&src, &dest, &key).unwrap();
        assert!(std::fs::read(&dest).unwrap().is_empty());
    }

    /// Encrypts a node key with a folder key, as the owner's client does.
    fn wrap(key: &[u8], folder_key: &[u8; 16]) -> String {
        let cipher = Aes128::new(folder_key.into());
        let mut out = key.to_vec();
        for block in out.as_chunks_mut::<16>().0 {
            cipher.encrypt_block(block.as_mut_slice().into());
        }
        URL_SAFE_NO_PAD.encode(out)
    }

    #[test]
    fn takes_the_key_of_the_shared_folder_among_several() {
        // A folder shared inside other shared folders: every node carries a
        // key for each share, and the one this link opens is not first
        // (issue #27: the files came out named by their handle, scrambled).
        let folder_key = [7u8; 16];
        let other = [9u8; 16];
        let raw: Vec<u8> = (100u8..132).collect();
        let (aes_key, iv, mac) = file_key(&raw).unwrap();
        let sub_key = [4u8; 16];
        let root_key = [6u8; 16];
        let nodes = vec![
            serde_json::json!({"h": "ROOT", "p": "OUTER", "t": 1,
                "k": format!("USER:{}/OUTER:{}/ROOT:{}", wrap(&root_key, &other), wrap(&root_key, &other), wrap(&root_key, &folder_key)),
                "a": mega_name("Shared", &root_key)}),
            serde_json::json!({"h": "SUB", "p": "ROOT", "t": 1,
                "k": format!("USER:{}/ROOT:{}", wrap(&sub_key, &other), wrap(&sub_key, &folder_key)),
                "a": mega_name("Videos", &sub_key)}),
            serde_json::json!({"h": "FILE", "p": "SUB", "t": 0, "s": 936044983u64,
                "k": format!("USER:{}/OUTER:{}/ROOT:{}", wrap(&raw, &other), wrap(&raw, &other), wrap(&raw, &folder_key)),
                "a": mega_name("movie.mp4", &aes_key)}),
            // A file whose keys all belong to other shares: not readable.
            serde_json::json!({"h": "LOST", "p": "SUB", "t": 0, "s": 5u64,
                "k": format!("USER:{}", wrap(&raw, &other)),
                "a": mega_name("x.png", &aes_key)}),
        ];
        let (names, parents, files, unreadable) = read_folder(&nodes, &folder_key);
        assert_eq!(names.get("ROOT").map(String::as_str), Some("Shared"));
        assert_eq!(names.get("SUB").map(String::as_str), Some("Videos"));
        assert_eq!(parents.get("FILE").map(String::as_str), Some("SUB"));
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].name, "movie.mp4");
        assert_eq!(files[0].size, Some(936044983));
        assert_eq!(files[0].key, FileKey::new(aes_key, iv, mac));
        assert_eq!(unreadable, 1);
        // The shared folder's key is tried first, whatever its place.
        assert_eq!(node_keys("A:1/B:2/R:3", "R"), ["3", "1", "2"]);
        assert_eq!(node_keys("R:3", "R"), ["3"]);
        assert!(node_keys("", "R").is_empty());
    }
}
