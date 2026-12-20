//! The Library's `pdl-media` answers for big files, through the same
//! function the protocol calls. The files are sparse (`set_len`), so a
//! "100 MB video" costs no disk and is quick to make.

use std::path::{Path, PathBuf};

use pawchive_downloader_lib::gallery::{serve_file, Served};

const MIB: u64 = 1024 * 1024;
/// One answer of a video when it is read in parts (gallery::CHUNK).
const CHUNK: u64 = 4 * MIB;

fn sparse(dir: &Path, name: &str, len: u64) -> PathBuf {
    let path = dir.join(name);
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(len).unwrap();
    path
}

fn header<'a>(served: &'a Served, name: &str) -> Option<&'a str> {
    served
        .headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

/// An image is answered whole: `<img>` never asks for a range, so a part
/// or a refusal would leave a broken picture.
#[test]
fn big_images_are_answered_whole() {
    let dir = tempfile::tempdir().unwrap();
    for len in [64 * MIB - 1, 64 * MIB, 64 * MIB + 1, 150 * MIB] {
        let gif = sparse(dir.path(), &format!("big-{len}.gif"), len);
        let served = serve_file(&gif, None);
        assert_eq!(served.status, 200, "{len} bytes");
        assert_eq!(served.body.len() as u64, len, "{len} bytes");
        assert_eq!(header(&served, "Content-Type"), Some("image/gif"));
        assert_eq!(header(&served, "Content-Range"), None);
    }
}

/// A video without a range gets its start (as a partial answer the player
/// follows with ranges), never the whole file in memory, once it is bigger
/// than a few chunks; a short one is answered whole.
#[test]
fn big_videos_without_a_range_get_their_start() {
    let dir = tempfile::tempdir().unwrap();
    for len in [CHUNK * 4 - 1, CHUNK * 4] {
        let small = sparse(dir.path(), &format!("s-{len}.mp4"), len);
        let served = serve_file(&small, None);
        assert_eq!((served.status, served.body.len() as u64), (200, len));
    }
    for len in [CHUNK * 4 + 1, 20 * MIB, 64 * MIB, 64 * MIB + 1, 300 * MIB] {
        let video = sparse(dir.path(), &format!("v-{len}.mp4"), len);
        let served = serve_file(&video, None);
        assert_eq!(served.status, 206, "{len} bytes");
        assert_eq!(served.body.len() as u64, CHUNK, "{len} bytes");
        let range = format!("bytes 0-{}/{len}", CHUNK - 1);
        assert_eq!(header(&served, "Content-Range"), Some(range.as_str()));
        assert_eq!(header(&served, "Accept-Ranges"), Some("bytes"));
    }
}

/// Ranges of a big video: a chunk at a time wherever they point.
#[test]
fn ranges_of_big_videos() {
    let dir = tempfile::tempdir().unwrap();
    let len = 300 * MIB + 7;
    let video = sparse(dir.path(), "long.webm", len);
    let open = serve_file(&video, Some("bytes=0-"));
    assert_eq!((open.status, open.body.len() as u64), (206, CHUNK));
    let end = serve_file(&video, Some(&format!("bytes={}-", len - 10)));
    assert_eq!((end.status, end.body.len()), (206, 10));
    let tail = serve_file(&video, Some(&format!("bytes=-{len}")));
    assert_eq!(tail.body.len() as u64, CHUNK);
    let last = format!("bytes {}-{}/{len}", len - CHUNK, len - 1);
    assert_eq!(header(&tail, "Content-Range"), Some(last.as_str()));
    let whole_asked = serve_file(&video, Some(&format!("bytes=0-{}", len - 1)));
    assert_eq!(whole_asked.body.len() as u64, CHUNK);
    let one = serve_file(&video, Some("bytes=5-5"));
    assert_eq!((one.status, one.body.len()), (206, 1));
    // Past the end: nothing to send, and the length to ask again with.
    let past = serve_file(&video, Some(&format!("bytes={len}-")));
    assert_eq!(past.status, 416);
    let star = format!("bytes */{len}");
    assert_eq!(header(&past, "Content-Range"), Some(star.as_str()));
    assert_eq!(serve_file(&video, Some("bytes=-0")).status, 416);
}

/// A Range header the server cannot read is ignored (RFC 9110 14.2), so the
/// answer is the one without a range: never an error, and never the whole of
/// a big video.
#[test]
fn unreadable_ranges_are_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let video = sparse(dir.path(), "v.mp4", 100 * MIB);
    let image = sparse(dir.path(), "i.png", 70 * MIB);
    for bad in [
        "bytes=abc-",
        "bytes=5-2",
        "items=0-5",
        "bytes=",
        "bytes=-",
        "bytes=-x",
        "garbage",
        "bytes=99999999999999999999999-",
        "bytes=-99999999999999999999999",
    ] {
        let v = serve_file(&video, Some(bad));
        assert_eq!((v.status, v.body.len() as u64), (206, CHUNK), "{bad}");
        let i = serve_file(&image, Some(bad));
        assert_eq!((i.status, i.body.len() as u64), (200, 70 * MIB), "{bad}");
    }
    // A last byte too big to be a number still means "to the end".
    let far = serve_file(&video, Some("bytes=0-99999999999999999999999"));
    assert_eq!((far.status, far.body.len() as u64), (206, CHUNK));
}

/// Something no window could show (or a file that only claims to be an
/// image) is refused rather than read into memory.
#[test]
fn absurd_files_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let huge = sparse(dir.path(), "huge.png", 1024 * MIB + 1);
    let refused = serve_file(&huge, None);
    assert_eq!(refused.status, 413);
    assert!(refused.body.is_empty());
    // Its parts can still be read.
    let part = serve_file(&huge, Some("bytes=0-99"));
    assert_eq!((part.status, part.body.len()), (206, 100));
    let video = sparse(dir.path(), "huge.mkv", 8 * 1024 * MIB);
    let start = serve_file(&video, None);
    assert_eq!((start.status, start.body.len() as u64), (206, CHUNK));
}

/// The bytes are the file's, at the right offsets, for a file with content.
#[test]
fn parts_hold_the_right_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let len = (CHUNK * 5 + 123) as usize;
    let bytes: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
    let video = dir.path().join("real.mp4");
    std::fs::write(&video, &bytes).unwrap();
    let start = serve_file(&video, None);
    assert!(start.body == bytes[..CHUNK as usize], "the first chunk");
    let mut at = 0usize;
    let mut joined = Vec::new();
    while at < len {
        let part = serve_file(&video, Some(&format!("bytes={at}-")));
        assert_eq!(part.status, 206);
        assert!(!part.body.is_empty());
        at += part.body.len();
        joined.extend_from_slice(&part.body);
    }
    assert!(joined == bytes, "the parts make up the file");
    let image = dir.path().join("real.png");
    std::fs::write(&image, &bytes).unwrap();
    assert!(serve_file(&image, None).body == bytes, "the whole image");
}

/// Many big answers at once all complete and hold the whole file.
#[test]
fn big_answers_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let image = sparse(dir.path(), "big.webp", 80 * MIB);
    let video = sparse(dir.path(), "big.mov", 200 * MIB);
    let handles: Vec<_> = (0..8)
        .map(|i| {
            let (image, video) = (image.clone(), video.clone());
            std::thread::spawn(move || {
                if i % 2 == 0 {
                    let s = serve_file(&image, None);
                    (s.status, s.body.len() as u64)
                } else {
                    let s = serve_file(&video, Some(&format!("bytes={}-", i * CHUNK)));
                    (s.status, s.body.len() as u64)
                }
            })
        })
        .collect();
    for (i, h) in handles.into_iter().enumerate() {
        let got = h.join().unwrap();
        let want = if i % 2 == 0 {
            (200, 80 * MIB)
        } else {
            (206, CHUNK)
        };
        assert_eq!(got, want, "request {i}");
    }
}

/// A file that is gone, or that shrank after it was measured, is an error,
/// never a short body under headers that promise more.
#[test]
fn missing_or_shrinking_files_fail_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(serve_file(&dir.path().join("gone.png"), None).status, 404);
    assert_eq!(
        serve_file(&dir.path().join("gone.mp4"), Some("bytes=0-")).status,
        404
    );
    let empty = sparse(dir.path(), "empty.png", 0);
    let served = serve_file(&empty, None);
    assert_eq!((served.status, served.body.len()), (200, 0));
    assert_eq!(serve_file(&empty, Some("bytes=0-")).status, 416);
    assert_eq!(serve_file(&empty, Some("bytes=-5")).status, 416);
}

/// Peak memory while the Library serves big files, as a long video and big
/// pictures are opened, seeked and scrolled past. Not a test (Linux only):
/// `cargo test --test media memory -- --ignored --nocapture`.
#[test]
#[ignore]
fn memory_while_serving_big_files() {
    fn peak_mib() -> u64 {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let line = status.lines().find(|l| l.starts_with("VmHWM:")).unwrap();
        line.split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<u64>()
            .unwrap()
            / 1024
    }
    let dir = tempfile::tempdir().unwrap();
    let start = peak_mib();
    let video = sparse(dir.path(), "film.mp4", 2048 * MIB);
    let mid = sparse(dir.path(), "clip.mp4", 40 * MIB);
    for _ in 0..20 {
        assert_eq!(serve_file(&video, None).status, 206);
        assert_eq!(serve_file(&mid, None).status, 206);
    }
    let mut at = 0;
    while at < 2048 * MIB {
        let part = serve_file(&video, Some(&format!("bytes={at}-")));
        at += part.body.len() as u64;
    }
    println!(
        "video, start and every part: peak +{} MiB",
        peak_mib() - start
    );
    let before = peak_mib();
    let picture = sparse(dir.path(), "big.gif", 200 * MIB);
    let handles: Vec<_> = (0..6)
        .map(|_| {
            let p = picture.clone();
            std::thread::spawn(move || serve_file(&p, None).body.len())
        })
        .collect();
    for h in handles {
        assert_eq!(h.join().unwrap() as u64, 200 * MIB);
    }
    println!(
        "six 200 MiB pictures at once: peak +{} MiB",
        peak_mib() - before
    );
}
