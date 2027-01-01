//! Takes place, camera and other notes out of photos. The picture itself is
//! copied byte for byte; the original stays.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

/// Larger files are not photos.
const LARGEST: u64 = 512 * 1024 * 1024;

/// The picture without its notes, and how many bytes they had.
pub fn clean(data: &[u8]) -> Result<(Vec<u8>, usize)> {
    let out = if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        jpeg(data)
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        png(data)
    } else if data.len() > 12 && data.starts_with(b"RIFF") && &data[8..12] == b"WEBP" {
        webp(data)
    } else {
        bail!("Yalnızca JPEG, PNG ve WebP temizlenebilir")
    };
    let out = out.context("Dosya bozuk ya da yarım")?;
    let gone = data.len().saturating_sub(out.len());
    Ok((out, gone))
}

fn jpeg(data: &[u8]) -> Option<Vec<u8>> {
    let mut out = data[..2].to_vec();
    let mut turned = None;
    let mut body = Vec::new();
    let mut at = 2;
    let mut scanned = false;
    loop {
        if *data.get(at)? != 0xFF {
            return None;
        }
        let kind = *data.get(at + 1)?;
        if kind == 0xFF {
            at += 1;
            continue;
        }
        // The end. Phones hang whole films and further photos behind it.
        if kind == 0xD9 {
            if !scanned {
                return None;
            }
            body.extend_from_slice(&[0xFF, 0xD9]);
            break;
        }
        let size = usize::from(u16::from_be_bytes([*data.get(at + 2)?, *data.get(at + 3)?]));
        let part = data.get(at..at + 2 + size).filter(|_| size >= 2)?;
        let content = &part[4..];
        match kind {
            // Exif: only how the camera was held stays, or the photo would lie.
            0xE1 if content.starts_with(b"Exif\0\0") => turned = turned.or(turn(&content[6..])),
            // The colours need the profile, and Adobe's mark says how they are kept.
            0xE2 if content.starts_with(b"ICC_PROFILE\0") => body.extend_from_slice(part),
            0xEE if content.starts_with(b"Adobe") => {
                body.extend_from_slice(&[0xFF, 0xEE, 0, 14]);
                body.extend_from_slice(content.get(..12)?);
            }
            0xE0 if content.starts_with(b"JFIF\0") => body.extend_from_slice(&without_thumbnail(part)?),
            // Tables and the size of the picture, where nothing else fits in.
            0xC4 | 0xCC | 0xDB => body.extend_from_slice(part),
            0xDD | 0xDC if content.len() == 2 => body.extend_from_slice(part),
            0xC0..=0xCF if kind != 0xC8 && content.len() == 6 + 3 * usize::from(*content.get(5)?) => body.extend_from_slice(part),
            0xDA if content.len() == 4 + 2 * usize::from(*content.first()?) => {
                let end = end_of_scan(data, at + 2 + size)?;
                body.extend_from_slice(&data[at..end]);
                scanned = true;
                at = end;
                continue;
            }
            // Without these there is no picture.
            0xC0..=0xCF | 0xDA | 0xDC..=0xDF => return None,
            _ => {}
        }
        at += 2 + size;
    }
    if let Some(only) = turned.and_then(only_turn) {
        out.extend_from_slice(&[0xFF, 0xE1, 0, 34]);
        out.extend_from_slice(b"Exif\0\0");
        out.extend_from_slice(&only);
    }
    out.extend_from_slice(&body);
    Some(out)
}

/// Within a scan 0xFF is followed by 0 or a restart mark.
fn end_of_scan(data: &[u8], mut at: usize) -> Option<usize> {
    loop {
        at += data.get(at..)?.iter().position(|b| *b == 0xFF)?;
        match *data.get(at + 1)? {
            0 | 0xD0..=0xD7 => at += 2,
            _ => return Some(at),
        }
    }
}

/// A JFIF head may carry a small picture of the uncut photo.
fn without_thumbnail(part: &[u8]) -> Option<Vec<u8>> {
    let mut head = part.get(..18)?.to_vec();
    head[2..4].copy_from_slice(&[0, 16]);
    head[16..18].copy_from_slice(&[0, 0]);
    Some(head)
}

/// Exif with one entry: orientation (0x0112), one short. Nothing for a photo
/// that stands upright anyway.
fn only_turn(turned: u16) -> Option<Vec<u8>> {
    let turned = u8::try_from(turned).ok().filter(|t| (2..=8).contains(t))?;
    let mut out = b"MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
    out.extend_from_slice(&[turned, 0, 0, 0, 0, 0, 0]);
    Some(out)
}

/// The same from PNG and WebP, where some writers leave JPEG's mark in front.
fn turn_of(exif: &[u8]) -> Option<u16> {
    turn(exif.strip_prefix(b"Exif\0\0").unwrap_or(exif))
}

/// The checksum behind each part of a PNG.
fn crc(data: &[u8]) -> u32 {
    !data.iter().fold(!0, |crc, b| (0..8).fold(crc ^ u32::from(*b), |c, _| (c >> 1) ^ (0xEDB8_8320 * (c & 1))))
}

/// The orientation in a block of Exif.
fn turn(tiff: &[u8]) -> Option<u16> {
    let big = match tiff.get(..4)? {
        b"MM\0\x2a" => true,
        b"II\x2a\0" => false,
        _ => return None,
    };
    let short = |at: usize| {
        let b: [u8; 2] = tiff.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if big { u16::from_be_bytes(b) } else { u16::from_le_bytes(b) })
    };
    let long = |at: usize| {
        let b: [u8; 4] = tiff.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if big { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) } as usize)
    };
    let first = long(4)?;
    (0..usize::from(short(first)?)).find_map(|i| {
        let entry = first.checked_add(2 + i * 12)?;
        (short(entry)? == 0x0112).then(|| short(entry + 8))?
    })
}

fn png(data: &[u8]) -> Option<Vec<u8>> {
    let mut out = data[..8].to_vec();
    let mut at = 8;
    let mut turned = None;
    loop {
        let size = u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize;
        let end = at.checked_add(size)?.checked_add(12)?;
        let part = data.get(at..end)?;
        // What a decoder needs, and what changes colours and movement.
        const KEEP: [&[u8; 4]; 20] = [
            b"IHDR", b"PLTE", b"IDAT", b"IEND", b"tRNS", b"cHRM", b"gAMA", b"iCCP", b"sBIT", b"sRGB", b"cICP",
            b"bKGD", b"pHYs", b"sPLT", b"hIST", b"acTL", b"fcTL", b"fdAT", b"mDCV", b"cLLI",
        ];
        let kind: &[u8; 4] = part[4..8].try_into().ok()?;
        if kind == b"eXIf" {
            turned = turned.or(turn_of(&part[8..8 + size]));
        }
        // Behind the picture is as good as before it.
        if kind == b"IEND" && let Some(only) = turned.and_then(only_turn) {
            let named = [b"eXIf".as_slice(), &only].concat();
            out.extend_from_slice(&u32::try_from(only.len()).ok()?.to_be_bytes());
            out.extend_from_slice(&named);
            out.extend_from_slice(&crc(&named).to_be_bytes());
        }
        if KEEP.contains(&kind) {
            out.extend_from_slice(part);
        }
        if kind == b"IEND" {
            return Some(out);
        }
        at = end;
    }
}

fn webp(data: &[u8]) -> Option<Vec<u8>> {
    let all = (u32::from_le_bytes(data.get(4..8)?.try_into().ok()?) as usize).checked_add(8)?;
    let mut out = data.get(..12)?.to_vec();
    out.extend(webp_parts(data.get(12..all)?, &[b"VP8X", b"VP8 ", b"VP8L", b"ALPH", b"ANIM", b"ANMF", b"ICCP"])?);
    // Only the long form of the file, which begins with VP8X, can say it.
    let turned = webp_parts(data.get(12..all)?, &[b"EXIF"])?;
    if out.get(12..16) == Some(b"VP8X") && let Some(only) = turned.get(8..).and_then(turn_of).and_then(only_turn) {
        out[20] |= 0b0000_1000;
        out.extend_from_slice(b"EXIF");
        out.extend_from_slice(&u32::try_from(only.len()).ok()?.to_le_bytes());
        out.extend_from_slice(&only);
    }
    let size = u32::try_from(out.len() - 8).ok()?;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Some(out)
}

/// The parts with these names. A frame of a film has parts of its own.
fn webp_parts(data: &[u8], keep: &[&[u8; 4]]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let size = u32::from_le_bytes(data.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        let end = at.checked_add(8)?.checked_add(size)?;
        // Odd parts have a byte more, which some writers leave out at the end.
        let mut content = data.get(at + 8..end)?.to_vec();
        let kind: &[u8; 4] = data[at..at + 4].try_into().ok()?;
        at = end + size % 2;
        if !keep.contains(&kind) {
            continue;
        }
        match kind {
            // No Exif and no XMP any more.
            b"VP8X" => *content.first_mut()? &= !0b0000_1100,
            b"ANMF" => {
                let parts = webp_parts(content.get(16..)?, &[b"VP8 ", b"VP8L", b"ALPH"])?;
                content.truncate(16);
                content.extend(parts);
            }
            _ => {}
        }
        out.extend_from_slice(kind);
        out.extend_from_slice(&u32::try_from(content.len()).ok()?.to_le_bytes());
        out.extend_from_slice(&content);
        if content.len() % 2 == 1 {
            out.push(0);
        }
    }
    Some(out)
}

/// Writes "name (temiz).jpg" beside the photo.
pub fn clean_file(path: &Path) -> Result<(PathBuf, usize)> {
    let about = fs::metadata(path)?;
    if !about.is_file() || about.len() > LARGEST {
        bail!("Bu bir fotoğraf dosyası değil");
    }
    let (out, gone) = clean(&fs::read(path)?)?;
    let stem = path.file_stem().context("Dosyanın adı yok")?;
    for n in 1..1000 {
        let mut name = stem.to_os_string();
        name.push(if n == 1 { " (temiz)".into() } else { format!(" (temiz {n})") });
        if let Some(end) = path.extension() {
            name.push(".");
            name.push(end);
        }
        let to = path.with_file_name(name);
        // Never over something that is there, not even a link to nowhere.
        match OpenOptions::new().write(true).create_new(true).mode(0o600).open(&to) {
            Ok(mut file) => {
                // Whoever could not read the photo cannot read the copy either.
                if let Err(e) = file.write_all(&out).and_then(|()| file.set_permissions(about.permissions())) {
                    let _ = fs::remove_file(&to);
                    return Err(e).context("Temiz kopya yazılamadı");
                }
                return Ok((to, gone));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e).context("Temiz kopya yazılamadı"),
        }
    }
    bail!("Bu klasörde çok fazla temiz kopya var")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn part(kind: u8, content: &[u8]) -> Vec<u8> {
        let size = (content.len() + 2) as u16;
        [&[0xFF, kind], size.to_be_bytes().as_slice(), content].concat()
    }

    fn exif(turned: u8) -> Vec<u8> {
        let mut e = b"Exif\0\0II\x2a\0\x08\0\0\0\x02\0".to_vec();
        e.extend_from_slice(&[0x10, 1, 2, 0, 1, 0, 0, 0, b'X', 0, 0, 0]);
        e.extend_from_slice(&[0x12, 1, 3, 0, 1, 0, 0, 0, turned, 0, 0, 0]);
        e.extend_from_slice(b"\0\0\0\0GPS 41.0 28.9");
        e
    }

    fn photo(turned: u8) -> Vec<u8> {
        let jfif = b"JFIF\0\x01\x01\0\0\x01\0\x01\x01\x01abc";
        let scan = [part(0xDA, &[1, 1, 0, 0, 63, 0]), vec![1, 0xFF, 0, 2, 0xFF, 0xD0, 3]].concat();
        [vec![0xFF, 0xD8], part(0xE0, jfif), part(0xE1, &exif(turned)), part(0xE1, b"http://ns.adobe.com/xap/1.0/\0GPS"),
         part(0xFE, b"GPS"), part(0xE2, b"ICC_PROFILE\0colour"), part(0xE2, b"MPF\0GPS"), part(0xDB, &[0; 65]), scan.clone(), part(0xC4, &[0; 20]), scan,
         vec![0xFF, 0xD9], b"GPS film".to_vec()].concat()
    }

    fn has(data: &[u8], what: &[u8]) -> bool {
        data.windows(what.len()).any(|w| w == what)
    }

    #[test]
    fn a_photo_keeps_picture_colour_and_direction() {
        let (out, gone) = clean(&photo(6)).unwrap();
        assert!(!has(&out, b"GPS") && gone > 60);
        assert!(has(&out, b"ICC_PROFILE\0colour") && !has(&out, b"abc"));
        assert!(out.ends_with(&[1, 0xFF, 0, 2, 0xFF, 0xD0, 3, 0xFF, 0xD9]));
        assert_eq!(turn(&out[12..]), Some(6));
        // Cleaning twice changes nothing more.
        assert_eq!(clean(&out).unwrap().0, out);
        assert!(!has(&clean(&photo(1)).unwrap().0, b"Exif"));
    }

    #[test]
    fn notes_in_odd_places_go_too() {
        let start = vec![0xFF, 0xD8];
        let scan = [part(0xDA, &[1, 1, 0, 0, 63, 0]), vec![1, 2, 3]].concat();
        let adobe = [b"Adobe\0\x64\0\0\0\0\x01".as_slice(), b"GPS"].concat();
        let odd = [start.clone(), part(0xEE, &adobe), part(0xF0, b"GPS"), part(0xDB, &[0; 65]), scan.clone(), part(0xFE, b"GPS"), part(0xE5, b"GPS"), scan.clone(), vec![0xFF, 0xD9]].concat();
        let (out, _) = clean(&odd).unwrap();
        assert!(!has(&out, b"GPS") && has(&out, &adobe[..12]));
        assert_eq!(out.windows(3).filter(|w| *w == [1, 2, 3]).count(), 2);
        // A table of two bytes with more in it, and a file without a picture.
        for bad in [part(0xDC, b"GPS 41"), part(0xC0, b"GPS 41.0082 28.9784"), vec![]] {
            assert!(clean(&[start.clone(), bad, vec![0xFF, 0xD9]].concat()).is_err());
        }
        let riff = |k: &[u8; 4], c: &[u8]| [k.as_slice(), &(c.len() as u32).to_le_bytes(), c, &vec![0; c.len() % 2]].concat();
        let body = riff(b"ANMF", &[vec![0; 16], riff(b"EXIF", b"GPS"), riff(b"VP8 ", b"pixel")].concat());
        let (out, _) = clean(&[b"RIFF".to_vec(), ((body.len() + 4) as u32).to_le_bytes().to_vec(), b"WEBP".to_vec(), body].concat()).unwrap();
        assert!(!has(&out, b"GPS") && has(&out, b"pixel"));
        assert_eq!(out[16], 16 + 8 + 6);
    }

    #[test]
    fn damaged_files_are_refused() {
        let whole = photo(6);
        for cut in 3..whole.len() - 8 {
            assert!(clean(&whole[..cut]).is_err(), "{cut}");
        }
        for bad in [&b""[..], b"GIF89a", b"\x89PNG\r\n\x1a\n", b"RIFF\xff\xff\xff\xffWEBPVP8X", b"RIFF\x04\0\0\0WEBP", b"RIFF\0\0\0\0WEBPVP8 "] {
            assert!(clean(bad).is_err() || clean(bad).unwrap().0.len() <= bad.len());
        }
        // An endless directory in Exif.
        assert_eq!(turn(b"II\x2a\0\xff\xff\xff\xff"), None);
    }

    #[test]
    fn png_and_webp_lose_their_notes() {
        let chunk = |k: &[u8; 4], c: &[u8]| [&(c.len() as u32).to_be_bytes(), k.as_slice(), c, &[0; 4]].concat();
        let png = [b"\x89PNG\r\n\x1a\n".to_vec(), chunk(b"IHDR", &[0; 13]), chunk(b"tEXt", b"GPS"), chunk(b"eXIf", b"GPS"),
                   chunk(b"IDAT", b"pixel"), chunk(b"IEND", b""), b"GPS".to_vec()].concat();
        let (out, _) = clean(&png).unwrap();
        assert!(!has(&out, b"GPS") && has(&out, b"pixel") && has(&out, b"IEND"));
        let riff = |k: &[u8; 4], c: &[u8]| [k.as_slice(), &(c.len() as u32).to_le_bytes(), c, &vec![0; c.len() % 2]].concat();
        let body = [riff(b"VP8X", &[0b0010_1100, 0, 0, 0, 0, 0, 0, 0, 0, 0]), riff(b"EXIF", b"GPS"), riff(b"VP8 ", b"pixel"), riff(b"XMP ", b"GPS!")].concat();
        let webp = [b"RIFF".to_vec(), ((body.len() + 4) as u32).to_le_bytes().to_vec(), b"WEBP".to_vec(), body].concat();
        let (out, _) = clean(&webp).unwrap();
        assert!(!has(&out, b"GPS") && has(&out, b"pixel"));
        assert_eq!((out[20], out.len()), (0b0010_0000, 8 + u32::from_le_bytes(out[4..8].try_into().unwrap()) as usize));
    }

    #[test]
    fn png_and_webp_keep_their_direction() {
        assert_eq!(crc(b"IEND"), 0xAE42_6082);
        let chunk = |k: &[u8; 4], c: &[u8]| [&(c.len() as u32).to_be_bytes(), k.as_slice(), c, &crc(&[k.as_slice(), c].concat()).to_be_bytes()].concat();
        let riff = |k: &[u8; 4], c: &[u8]| [k.as_slice(), &(c.len() as u32).to_le_bytes(), c, &vec![0; c.len() % 2]].concat();
        for (turned, stays) in [(6, true), (1, false)] {
            let notes = exif(turned);
            let png = [b"\x89PNG\r\n\x1a\n".to_vec(), chunk(b"IHDR", &[0; 13]), chunk(b"eXIf", &notes[6..]), chunk(b"IDAT", b"pixel"), chunk(b"IEND", b"")].concat();
            let body = [riff(b"VP8X", &[0b0000_1000, 0, 0, 0, 0, 0, 0, 0, 0, 0]), riff(b"VP8 ", b"pixel"), riff(b"EXIF", &notes)].concat();
            let webp = [b"RIFF".to_vec(), ((body.len() + 4) as u32).to_le_bytes().to_vec(), b"WEBP".to_vec(), body].concat();
            for photo in [png, webp] {
                let (out, _) = clean(&photo).unwrap();
                assert!(!has(&out, b"GPS"));
                let small = only_turn(6).unwrap();
                assert_eq!(has(&out, &small), stays);
                assert_eq!(clean(&out).unwrap().0, out);
            }
        }
    }

    #[test]
    fn the_original_and_other_files_stay() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("tatil.jpg");
        fs::write(&from, photo(3)).unwrap();
        fs::set_permissions(&from, fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink("/nowhere/x", dir.path().join("tatil (temiz).jpg")).unwrap();
        let (to, _) = clean_file(&from).unwrap();
        assert_eq!(to.file_name().unwrap(), "tatil (temiz 2).jpg");
        assert_eq!(fs::metadata(&to).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::read(&from).unwrap(), photo(3));
        assert!(clean_file(dir.path()).is_err());
    }
}
