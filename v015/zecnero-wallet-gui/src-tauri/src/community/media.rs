//! Public images and separately sealed private attachments. Keep Kubo's
//! administrative API outside the WebView. Each object is one verified block.

mod sealed;

use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use super::ipfs::Backend;
use base64::{engine::general_purpose::STANDARD, Engine};
use data_encoding::BASE32_NOPAD;
use image::codecs::gif::{GifDecoder, GifEncoder, Repeat};
use image::codecs::jpeg::JpegEncoder;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use ring::digest::{digest, SHA256};
use url::{Host, Url};
use zsocial::{validate_cid, Media};

const INPUT_MAX: usize = 10 << 20;
const BLOCK_MAX: usize = 1 << 20;
const PIXELS_MAX: u64 = 24_000_000;
const SIDE_MAX: u32 = 6000;
const INVALID: &str = "Expected a valid JPG, PNG, WebP or GIF within the image limits.";
const TOO_LARGE: &str = "Image exceeds the size or animation limits.";
const ENDPOINT: &str = "Use a loopback Kubo origin and an HTTPS or loopback gateway origin.";

// Bound aggregate decoder memory when a feed requests many images at once.
static DECODER: Mutex<()> = Mutex::new(());
static CACHE: Mutex<()> = Mutex::new(());

fn origin(input: &str, admin: bool) -> Result<String, String> {
    if input.len() > 512 || input.contains(['@', '\\']) || input.chars().any(char::is_whitespace) {
        return Err(ENDPOINT.into());
    }
    let mut u = Url::parse(input).map_err(|_| ENDPOINT)?;
    let local = match u.host().ok_or(ENDPOINT)? {
        Host::Ipv4(ip) => ip.is_loopback(),
        Host::Ipv6(ip) => ip.is_loopback(),
        Host::Domain("localhost") => {
            // Never depend on DNS to keep RPC on loopback.
            u.set_host(Some("127.0.0.1")).map_err(|_| ENDPOINT)?;
            true
        }
        Host::Domain(_) => false,
    };
    if (admin && !local)
        || !(u.scheme() == "https" || (u.scheme() == "http" && local))
        || u.path() != "/"
        || u.query().is_some()
        || u.fragment().is_some()
        || u.port() == Some(0)
    {
        return Err(ENDPOINT.into());
    }
    Ok(u.origin().ascii_serialization())
}

pub fn validate_endpoints(kubo: &str, gateway: &str) -> Result<(), String> {
    origin(kubo, true)?;
    origin(gateway, false)?;
    Ok(())
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .try_proxy_from_env(false)
        .redirects(0)
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(25))
        .build()
}

fn read_limited(reader: impl Read, max: usize) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    reader
        .take(max as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|_| "Incomplete media response.")?;
    if buf.len() > max || buf.is_empty() {
        return Err("Invalid media response length.".into());
    }
    Ok(buf)
}

fn response(r: Result<ureq::Response, ureq::Error>, max: usize) -> Result<Vec<u8>, String> {
    let r = r.map_err(|_| "IPFS request failed. Check the configured node or gateway.")?;
    if r.status() != 200 {
        return Err("IPFS request failed. Redirects are disabled.".into());
    }
    read_limited(r.into_reader(), max)
}

fn raw_cid(bytes: &[u8]) -> String {
    let mut binary = [0u8; 36];
    binary[..4].copy_from_slice(&[1, 0x55, 0x12, 32]); // CIDv1, raw, sha2-256
    binary[4..].copy_from_slice(digest(&SHA256, bytes).as_ref());
    format!("b{}", BASE32_NOPAD.encode(&binary).to_ascii_lowercase())
}

/// Only the managed node receives a runtime credential, on loopback RPC.
impl Backend {
    fn rpc(&self, path: &str) -> Result<ureq::Request, String> {
        let endpoint = origin(&self.kubo, true)?;
        let req = agent().post(&format!("{endpoint}/api/v0/{path}"));
        Ok(self.authorize(req))
    }

    fn put(&self, bytes: &[u8], pin: bool) -> Result<String, String> {
        let cid = raw_cid(bytes);
        let boundary = format!("zecmail-{:032x}", rand::random::<u128>());
        let mut body = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"block\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        ).into_bytes();
        body.extend_from_slice(bytes);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let req = self
            .rpc(&format!("block/put?cid-codec=raw&mhtype=sha2-256&pin={pin}"))?
            .set(
                "Content-Type",
                &format!("multipart/form-data; boundary={boundary}"),
            )
            .send_bytes(&body);
        let reply: serde_json::Value = serde_json::from_slice(&response(req, 4096)?)
            .map_err(|_| "Invalid Kubo pin response.")?;
        if reply["Key"] != cid || reply["Size"].as_u64() != Some(bytes.len() as u64) {
            return Err("Kubo returned an unexpected CID or length.".into());
        }
        Ok(cid)
    }

    fn pin(&self, bytes: &[u8]) -> Result<String, String> {
        let cid = self.put(bytes, true)?;
        let check = self
            .rpc(&format!("pin/ls?arg={cid}&type=recursive"))?
            .call();
        let pins: serde_json::Value =
            serde_json::from_slice(&response(check, 4096)?).map_err(|_| "Invalid pin status.")?;
        if pins["Keys"][&cid]["Type"] != "recursive" {
            return Err("Kubo did not confirm a recursive pin.".into());
        }
        Ok(cid)
    }
}

// A public image is one signed CIDv1 raw block, never a URL or a private
// attachment reference. Use the same gateway policy as the HTML reader.
pub(super) fn load_public(
    backend: Option<&Backend>,
    cache: &Path,
    cid: &str,
) -> Result<String, String> {
    if !validate_cid(cid) {
        return Err("Invalid media CID.".into());
    }
    let read = |b: &Backend| b.display_image(cache, cid, Duration::from_secs(8));
    if let Some(local) = backend {
        if !cfg!(target_os = "android") {
            if let Ok(image) = read(local) {
                return Ok(image);
            }
        }
    }
    for gateway in ["https://ipfs.filebase.io", "https://gateway.pinata.cloud"] {
        // Never forward the local daemon's authorization to a web gateway.
        if let Ok(image) = read(&Backend::manual("", gateway)) {
            return Ok(image);
        }
    }
    Err("IPFS image is unavailable. The sender or another provider may be offline.".into())
}

struct Encoded {
    bytes: Vec<u8>,
    mime: &'static str,
    width: u32,
    height: u32,
}

struct Pictures {
    full: Encoded,
    preview: Encoded,
}

fn still(mut image: DynamicImage, mut edge: u32) -> Result<Encoded, String> {
    // Re-encode from pixels. Copy no camera, location, profile or text chunks.
    loop {
        if image.width().max(image.height()) > edge {
            image = image.thumbnail(edge, edge);
        }
        let mut bytes = Vec::new();
        let mime = if image.color().has_alpha() {
            DynamicImage::ImageRgba8(image.to_rgba8())
                .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
                .map_err(|_| INVALID)?;
            "image/png"
        } else {
            JpegEncoder::new_with_quality(&mut bytes, 85)
                .encode_image(&image.to_rgb8())
                .map_err(|_| INVALID)?;
            "image/jpeg"
        };
        if bytes.len() <= BLOCK_MAX {
            return Ok(Encoded {
                bytes,
                mime,
                width: image.width(),
                height: image.height(),
            });
        }
        if edge <= 320 {
            return Err(TOO_LARGE.into());
        }
        edge = edge * 3 / 4;
    }
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(SIDE_MAX);
    limits.max_image_height = Some(SIDE_MAX);
    limits.max_alloc = Some(128 << 20);
    limits
}

fn pixels((width, height): (u32, u32)) -> Result<u64, String> {
    let n = u64::from(width) * u64::from(height);
    if n == 0 || n > PIXELS_MAX || width.max(height) > SIDE_MAX {
        return Err(TOO_LARGE.into());
    }
    Ok(n)
}

fn gif(bytes: &[u8]) -> Result<Pictures, String> {
    let mut decoder = GifDecoder::new(Cursor::new(bytes)).map_err(|_| INVALID)?;
    decoder.set_limits(limits()).map_err(|_| TOO_LARGE)?;
    let (width, height) = decoder.dimensions();
    let frame_pixels = pixels((width, height))?;
    let mut preview = None;
    // Leave one extra byte to detect a trailer that crosses the limit.
    let mut output = Cursor::new(vec![0; BLOCK_MAX + 1].into_boxed_slice());
    {
        let mut encoder = GifEncoder::new_with_speed(&mut output, 20);
        let repeat = match decoder.loop_count() {
            image::metadata::LoopCount::Finite(n) => Repeat::Finite(n.get() as u16),
            image::metadata::LoopCount::Infinite => Repeat::Infinite,
        };
        encoder.set_repeat(repeat).map_err(|_| INVALID)?;
        // Decode one frame at a time, including the composited logical screen.
        for (i, frame) in decoder.into_frames().enumerate() {
            if i >= 80 || frame_pixels * (i as u64 + 1) > PIXELS_MAX {
                return Err(TOO_LARGE.into());
            }
            let frame = frame.map_err(|_| INVALID)?;
            if i == 0 {
                preview = Some(still(
                    DynamicImage::ImageRgba8(frame.buffer().clone()),
                    320,
                )?);
            }
            encoder.encode_frame(frame).map_err(|_| TOO_LARGE)?;
        }
    }
    let len = output.position() as usize;
    if len > BLOCK_MAX {
        return Err("Animated GIF exceeds 1 MiB after processing.".into());
    }
    Ok(Pictures {
        full: Encoded {
            bytes: output.into_inner()[..len].to_vec(),
            mime: "image/gif",
            width,
            height,
        },
        preview: preview.ok_or(INVALID)?,
    })
}

fn sanitize(bytes: &[u8]) -> Result<Pictures, String> {
    let _lock = DECODER.lock().map_err(|_| INVALID)?;
    if bytes.len() > INPUT_MAX {
        return Err(TOO_LARGE.into());
    }
    let format = match image::guess_format(bytes) {
        Ok(ImageFormat::Gif) => return gif(bytes),
        Ok(fmt @ (ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)) => fmt,
        _ => return Err(INVALID.into()),
    };
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(|_| INVALID)?;
    pixels(decoder.dimensions())?;
    if decoder.total_bytes() > (128 << 20) {
        return Err(TOO_LARGE.into());
    }
    let orientation = decoder.orientation().map_err(|_| INVALID)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| INVALID)?;
    image.apply_orientation(orientation);
    let preview = if image.width().max(image.height()) > 320 {
        image.thumbnail(320, 320)
    } else {
        image.clone()
    };
    Ok(Pictures {
        full: still(image, 2048)?,
        preview: still(preview, 320)?,
    })
}

impl Backend {
    fn announce_public(&self, cid: &str) -> Result<(), String> {
        // Kubo 0.43's on-demand provide queue announces new pins without
        // waiting for the periodic reprovide cycle. Older manual nodes manage
        // their own routing. Never call this for private attachments.
        if self.gateway.is_some() {
            return Ok(());
        }
        let response = self
            .rpc(&format!("provide/once?arg={cid}"))?
            .timeout(Duration::from_secs(5))
            .call()
            .map_err(|_| {
                "Image pinned locally but the IPFS announcement failed. Retry before posting."
            })?;
        if response.status() != 200 {
            return Err(
                "Image pinned locally but the IPFS announcement failed. Retry before posting."
                    .into(),
            );
        }
        Ok(())
    }

    pub fn upload(&self, data: &str) -> Result<Media, String> {
        origin(&self.kubo, true)?;
        if data.len() > INPUT_MAX.div_ceil(3) * 4 {
            return Err(TOO_LARGE.into());
        }
        let pictures = sanitize(&STANDARD.decode(data).map_err(|_| INVALID)?)?;
        let full = pictures.full;
        let cid = self.pin(&full.bytes)?;
        let thumb = if full.bytes == pictures.preview.bytes {
            cid.clone()
        } else {
            self.pin(&pictures.preview.bytes)?
        };
        self.announce_public(&cid)?;
        if thumb != cid {
            self.announce_public(&thumb)?;
        }
        Ok(Media {
            cid,
            thumb,
            width: full.width,
            height: full.height,
        })
    }
}

fn cached(dir: &Path, cid: &str) -> Option<Vec<u8>> {
    let _lock = CACHE.lock().ok()?;
    let path = dir.join(cid);
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let bytes = read_limited(fs::File::open(&path).ok()?, BLOCK_MAX);
    match bytes {
        Ok(bytes) if raw_cid(&bytes) == cid => Some(bytes),
        _ => {
            // Allow the next successful fetch to repair a partial or stale file.
            let _ = fs::remove_file(path);
            None
        }
    }
}

// The cache is optional. Never overwrite a file or prune unrelated entries.
fn remember(dir: &Path, cid: &str, bytes: &[u8]) -> std::io::Result<()> {
    let _lock = CACHE
        .lock()
        .map_err(|_| std::io::Error::other("cache busy"))?;
    fs::create_dir_all(dir)?;
    let mut files = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file() && validate_cid(&entry.file_name().to_string_lossy()) {
            files.push((entry.metadata()?.modified()?, entry.path()));
        }
    }
    files.sort_unstable();
    for (_, path) in files.iter().take(files.len().saturating_sub(63)) {
        fs::remove_file(path)?;
    }
    fs::File::create_new(dir.join(cid))?.write_all(bytes)
}

impl Backend {
    /// Return both the authenticated raw block and a separate, re-encoded image
    /// for display. Only the original bytes can be pinned under the requested CID.
    fn verified_block(
        &self,
        cache: &Path,
        cid: &str,
        timeout: Duration,
    ) -> Result<(Vec<u8>, Encoded), String> {
        if !validate_cid(cid) {
            return Err("Invalid media CID.".into());
        }
        if let Some(bytes) = cached(cache, cid) {
            let picture = sanitize(&bytes)?.full;
            return Ok((bytes, picture));
        }
        let bytes = self.fetch_with_timeout(cid, timeout)?;
        let picture = sanitize(&bytes)?.full;
        let _ = remember(cache, cid, &bytes);
        Ok((bytes, picture))
    }

    // Private attachments use the same checked transport, never the public
    // disk cache. Pass only the CID to the configured network endpoint.
    fn fetch_raw(&self, cid: &str) -> Result<Vec<u8>, String> {
        self.fetch_with_timeout(cid, Duration::from_secs(25))
    }

    fn fetch_with_timeout(&self, cid: &str, timeout: Duration) -> Result<Vec<u8>, String> {
        if !validate_cid(cid) {
            return Err("Invalid media CID.".into());
        }
        let req = if let Some(url) = &self.gateway {
            let gateway = origin(url, false)?;
            agent()
                .get(&format!("{gateway}/ipfs/{cid}?format=raw"))
                .set("Accept", "application/vnd.ipld.raw")
        } else {
            self.rpc(&format!("block/get?arg={cid}"))?
        };
        let bytes = response(req.timeout(timeout).call(), BLOCK_MAX)?;
        if raw_cid(&bytes) != cid {
            return Err("Gateway content does not match the CID.".into());
        }
        Ok(bytes)
    }

    pub fn load(&self, cache: &Path, cid: &str) -> Result<String, String> {
        self.display_image(cache, cid, Duration::from_secs(25))
    }

    fn display_image(&self, cache: &Path, cid: &str, timeout: Duration) -> Result<String, String> {
        let (_, picture) = self.verified_block(cache, cid, timeout)?;
        Ok(format!(
            "data:{};base64,{}",
            picture.mime,
            STANDARD.encode(picture.bytes)
        ))
    }

    fn verified_media(&self, cache: &Path, media: &Media) -> Result<Vec<Vec<u8>>, String> {
        if !validate_cid(&media.thumb) {
            return Err("Invalid media CID.".into());
        }
        let mut blocks = vec![
            self.verified_block(cache, &media.cid, Duration::from_secs(25))?
                .0,
        ];
        if media.thumb != media.cid {
            blocks.push(
                self.verified_block(cache, &media.thumb, Duration::from_secs(25))?
                    .0,
            );
        }
        Ok(blocks)
    }

    /// Only the native Windows reader calls this. Cached display copies can
    /// outlive a Kubo repository, so put the exact checked blocks back into
    /// the managed node before announcing. Never add or remove a pin.
    #[cfg(all(windows, feature = "bundled-kubo"))]
    pub(super) fn share_temporarily(
        &self,
        cache: &Path,
        media: &Media,
        allowed: impl Fn() -> bool,
    ) -> Result<(), String> {
        let check = || {
            if self.is_managed() && allowed() {
                Ok(())
            } else {
                Err("Public image sharing paused.")
            }
        };
        if !validate_cid(&media.cid) || !validate_cid(&media.thumb) {
            return Err("Invalid media CID.".into());
        }
        let mut blocks = Vec::with_capacity(2);
        let mut ids = vec![&media.cid];
        if media.thumb != media.cid {
            ids.push(&media.thumb);
        }
        for cid in ids {
            check()?;
            let (bytes, _) = self.verified_block(cache, cid, Duration::from_secs(8))?;
            blocks.push(bytes);
        }
        // Validate both the full picture and thumbnail before publishing either.
        for bytes in blocks {
            check()?;
            let cid = self.put(&bytes, false)?;
            check()?;
            self.announce_public(&cid)?;
        }
        Ok(())
    }

    /// Validate the entire pair before the first write. A Kubo error on the
    /// second pin can leave the first pinned. Retrying the same pair is safe.
    pub fn keep(&self, cache: &Path, media: &Media) -> Result<usize, String> {
        origin(&self.kubo, true)?;
        let blocks = self.verified_media(cache, media)?;
        let mut total = 0;
        for bytes in blocks {
            let cid = self.pin(&bytes)?;
            self.announce_public(&cid)?;
            total += bytes.len();
        }
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(format: ImageFormat) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        let mut image = image::RgbImage::new(480, 240);
        for (x, y, p) in image.enumerate_pixels_mut() {
            *p = image::Rgb([200, (x / 4) as u8, (y / 8) as u8]);
        }
        DynamicImage::ImageRgb8(image)
            .write_to(&mut buf, format)
            .unwrap();
        buf.into_inner()
    }

    #[test]
    fn reject_external_rpc_and_untrusted_paths() {
        let local = "http://127.0.0.1:5001";
        assert!(validate_endpoints(local, "https://ipfs.example").is_ok());
        assert!(validate_endpoints("http://[::1]:5001", "http://localhost:8080").is_ok());
        for bad in [
            "https://localhost.example",
            "https://127.0.0.1@remote.test",
            "http://127.0.0.1:5001/api",
            "http://localhost/?token=x",
            "http://localhost#x",
            "file:///tmp",
            "http://192.168.1.1",
            "https://10.0.0.1",
        ] {
            assert!(validate_endpoints(bad, local).is_err(), "{bad}");
        }
        assert!(validate_endpoints(local, "http://ipfs.example").is_err());
        assert!(Backend::manual(local, local)
            .load(Path::new("."), "../secret")
            .is_err());
    }

    #[test]
    fn image_validation_and_limits() {
        assert!(sanitize(b"<svg onload=alert(1)>").is_err());
        assert!(sanitize(b"GIF89a").is_err());
        assert!(sanitize(&[0xff, 0xd8, 0xff, 0x00]).is_err());
        assert!(pixels((6000, 6000)).is_err());
        assert!(pixels((1, 6001)).is_err());
        assert!(read_limited(&b"abcdef"[..], 5).is_err());
        let mut oversized = fixture(ImageFormat::Gif);
        oversized[6..8].copy_from_slice(&6001u16.to_le_bytes());
        assert!(sanitize(&oversized).is_err());
    }

    #[test]
    fn reject_gateway_redirects_and_truncated_content() {
        assert!(response(
            Ok(ureq::Response::new(302, "Redirect", "body").unwrap()),
            BLOCK_MAX
        )
        .is_err());
        assert!(response(Ok(ureq::Response::new(200, "OK", "too long").unwrap()), 3).is_err());
        assert!(response(Ok(ureq::Response::new(200, "OK", "").unwrap()), BLOCK_MAX).is_err());
    }

    #[test]
    fn reencode_and_thumbnail_supported_files() {
        for format in [
            ImageFormat::Jpeg,
            ImageFormat::Png,
            ImageFormat::WebP,
            ImageFormat::Gif,
        ] {
            let mut bytes = fixture(format);
            if format == ImageFormat::Jpeg {
                // APP1 segment with an EXIF marker, followed by arbitrary metadata.
                bytes.splice(2..2, *b"\xff\xe1\x00\x0fExif\0\0GPSDATA");
            }
            bytes.extend_from_slice(b"GPSDATA");
            let pictures = sanitize(&bytes).unwrap();
            assert_eq!((pictures.full.width, pictures.full.height), (480, 240));
            assert_eq!(
                (pictures.preview.width, pictures.preview.height),
                (320, 160)
            );
            for picture in [pictures.full, pictures.preview] {
                assert!(picture.bytes.len() <= BLOCK_MAX);
                assert!(!picture.bytes.windows(7).any(|s| s == b"GPSDATA"));
                assert!(validate_cid(&raw_cid(&picture.bytes)));
                image::load_from_memory(&picture.bytes).unwrap();
            }
        }
    }

    #[test]
    fn gif_keeps_animation_but_rejects_too_many_frames() {
        fn animation(n: usize) -> Vec<u8> {
            let mut buf = Vec::new();
            {
                let mut encoder = GifEncoder::new(&mut buf);
                for i in 0..n {
                    let frame =
                        image::RgbaImage::from_pixel(5, 3, image::Rgba([i as u8, 0, 0, 255]));
                    encoder.encode_frame(image::Frame::new(frame)).unwrap();
                }
            }
            buf
        }
        let clean = sanitize(&animation(3)).unwrap();
        let frames = GifDecoder::new(Cursor::new(clean.full.bytes))
            .unwrap()
            .into_frames();
        assert_eq!(frames.collect_frames().unwrap().len(), 3);
        assert!(sanitize(&animation(81)).is_err());
    }

    #[test]
    fn cache_checks_the_digest_and_never_accepts_tampering() {
        let path = std::env::temp_dir().join(format!("zecmail-media-{}", rand::random::<u128>()));
        let bytes = fixture(ImageFormat::Png);
        let id = raw_cid(&bytes);
        remember(&path, &id, &bytes).unwrap();
        assert_eq!(cached(&path, &id).unwrap(), bytes);
        fs::write(path.join(&id), b"altered").unwrap();
        assert!(cached(&path, &id).is_none());
        remember(&path, &id, &bytes).unwrap();
        assert_eq!(cached(&path, &id).unwrap(), bytes);
        fs::remove_file(path.join(&id)).unwrap();
        fs::remove_dir(path).unwrap();
    }

    #[test]
    fn keeping_preserves_exact_bytes_and_deduplicates_shared_cids() {
        let dir = std::env::temp_dir().join(format!("zecmail-keep-{}", rand::random::<u128>()));
        let full = fixture(ImageFormat::Png);
        let pictures = sanitize(&full).unwrap();
        assert_ne!(full, pictures.full.bytes);
        let thumb = pictures.preview.bytes;
        let media = Media {
            cid: raw_cid(&full),
            thumb: raw_cid(&thumb),
            width: 480,
            height: 240,
        };
        remember(&dir, &media.cid, &full).unwrap();
        remember(&dir, &media.thumb, &thumb).unwrap();
        let offline = "http://127.0.0.1:1";
        assert_eq!(
            Backend::manual(offline, offline)
                .verified_media(&dir, &media)
                .unwrap(),
            vec![full, thumb.clone()]
        );
        let shared = Media {
            cid: media.thumb.clone(),
            thumb: media.thumb.clone(),
            width: 320,
            height: 160,
        };
        assert_eq!(
            Backend::manual(offline, offline)
                .verified_media(&dir, &shared)
                .unwrap(),
            vec![thumb]
        );
        fs::remove_file(dir.join(media.cid)).unwrap();
        fs::remove_file(dir.join(media.thumb)).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn keeping_rejects_invalid_thumbnail_before_any_pin() {
        let dir = std::env::temp_dir().join(format!("zecmail-keep-{}", rand::random::<u128>()));
        let full = fixture(ImageFormat::Png);
        let bad = b"GIF89a";
        let media = Media {
            cid: raw_cid(&full),
            thumb: raw_cid(bad),
            width: 480,
            height: 240,
        };
        remember(&dir, &media.cid, &full).unwrap();
        remember(&dir, &media.thumb, bad).unwrap();
        let offline = "http://127.0.0.1:1";
        assert_eq!(
            Backend::manual(offline, offline)
                .keep(&dir, &media)
                .unwrap_err(),
            INVALID
        );
        assert_eq!(
            Backend::manual("https://remote.invalid", offline)
                .keep(&dir, &media)
                .unwrap_err(),
            ENDPOINT
        );
        fs::remove_file(dir.join(media.cid)).unwrap();
        fs::remove_file(dir.join(media.thumb)).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    // Run in separate processes against an isolated, offline daemon. See docs/IPFS.md.
    #[test]
    #[ignore = "requires an isolated, offline Kubo test repository"]
    fn kubo_sender() {
        let rpc = std::env::var("ZECMAIL_TEST_KUBO_RPC").unwrap();
        let path = std::env::var("ZECMAIL_TEST_TRANSFER").unwrap();
        let file = fs::File::create_new(path).unwrap();
        let media = Backend::manual(&rpc, &rpc)
            .upload(&STANDARD.encode(fixture(ImageFormat::Png)))
            .unwrap();
        assert_ne!(media.cid, media.thumb);
        for cid in [&media.cid, &media.thumb] {
            let req = agent()
                .post(&format!("{rpc}/api/v0/pin/ls?arg={cid}&type=recursive"))
                .call();
            let pins: serde_json::Value =
                serde_json::from_slice(&response(req, 4096).unwrap()).unwrap();
            assert_eq!(pins["Keys"][cid]["Type"], "recursive");
        }
        serde_json::to_writer(file, &media).unwrap();
    }

    #[test]
    #[ignore = "requires the sender descriptor, loopback gateway and isolated recipient Kubo"]
    fn kubo_keeper() {
        let rpc = origin(&std::env::var("ZECMAIL_TEST_KUBO_RPC").unwrap(), true).unwrap();
        let gateway = origin(&std::env::var("ZECMAIL_TEST_GATEWAY").unwrap(), true).unwrap();
        let path = std::env::var("ZECMAIL_TEST_TRANSFER").unwrap();
        let media: Media = serde_json::from_reader(fs::File::open(path).unwrap()).unwrap();
        assert_ne!(media.cid, media.thumb);
        let cache = std::env::temp_dir().join(format!("zecmail-keeper-{}", rand::random::<u128>()));
        assert!(!cache.exists());
        let kept = Backend::manual(&rpc, &gateway)
            .keep(&cache, &media)
            .unwrap();
        let mut total = 0;
        for cid in [&media.cid, &media.thumb] {
            let req = agent()
                .post(&format!("{rpc}/api/v0/pin/ls?arg={cid}&type=recursive"))
                .call();
            let pins: serde_json::Value =
                serde_json::from_slice(&response(req, 4096).unwrap()).unwrap();
            assert_eq!(pins["Keys"][cid]["Type"], "recursive");
            total += cached(&cache, cid).unwrap().len();
            fs::remove_file(cache.join(cid)).unwrap();
        }
        assert_eq!(kept, total);
        fs::remove_dir(cache).unwrap();
    }

    #[test]
    #[ignore = "requires the sender descriptor and a persistent offline Kubo node"]
    fn kubo_receiver() {
        let gateway = std::env::var("ZECMAIL_TEST_GATEWAY").unwrap();
        assert!(origin(&gateway, true).is_ok());
        let path = std::env::var("ZECMAIL_TEST_TRANSFER").unwrap();
        let media: Media = serde_json::from_reader(fs::File::open(path).unwrap()).unwrap();
        let cache =
            std::env::temp_dir().join(format!("zecmail-receiver-{}", rand::random::<u128>()));
        assert!(!cache.exists());
        for (cid, size) in [(&media.cid, (480, 240)), (&media.thumb, (320, 160))] {
            let url = Backend::manual(&gateway, &gateway)
                .load(&cache, cid)
                .unwrap();
            let data = STANDARD.decode(url.split_once(',').unwrap().1).unwrap();
            let image = image::load_from_memory(&data).unwrap();
            assert_eq!((image.width(), image.height()), size);
            assert_eq!(
                url,
                Backend::manual(&gateway, "http://127.0.0.1:1")
                    .load(&cache, cid)
                    .unwrap()
            );
            fs::remove_file(cache.join(cid)).unwrap();
        }
        fs::remove_dir(cache).unwrap();
    }
}
