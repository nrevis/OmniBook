use super::*;
use std::borrow::Cow;
use std::io::{Read, Seek, SeekFrom};
use wry::http::{Request, Response};
type Reply = Response<Cow<'static, [u8]>>;

fn resource(kind: &str, bytes: &'static [u8]) -> Reply {
    Response::builder().header("Content-Type",kind)
        .header("Content-Security-Policy","default-src 'none'; script-src 'self' omni:; style-src 'self' omni: 'unsafe-inline'; img-src 'self' omni: data:; media-src 'self' omni: blob:; connect-src 'self' omni:; object-src 'none'; base-uri 'none'; form-action 'none'")
        .header("X-Content-Type-Options","nosniff")
        .body(Cow::Borrowed(bytes)).unwrap()
}
fn portion(range: Option<&str>, size: u64) -> Option<(u64, u64)> {
    if size == 0 {
        return None;
    }
    let Some(value) = range else {
        return Some((0, size - 1));
    };
    let (a, b) = value.strip_prefix("bytes=")?.split_once('-')?;
    if a.is_empty() {
        let n = b.parse::<u64>().ok()?;
        return (n > 0).then_some((size.saturating_sub(n), size - 1));
    }
    let from = a.parse::<u64>().ok()?;
    let last = if b.is_empty() {
        size - 1
    } else {
        b.parse::<u64>().ok()?.min(size - 1)
    };
    (from <= last).then_some((from, last.min(from.saturating_add(2 * 1024 * 1024 - 1))))
}
pub fn serve(media: &Media, r: &Request<Vec<u8>>) -> Reply {
    let path = r.uri().path();
    let fail = |status| {
        Response::builder()
            .status(status)
            .body(Cow::Borrowed(&[][..]))
            .unwrap()
    };
    match path {
        "/" | "" => return resource("text/html; charset=utf-8", include_bytes!("index.html")),
        "/style.css" => return resource("text/css; charset=utf-8", include_bytes!("style.css")),
        "/app.js" => return resource("text/javascript; charset=utf-8", include_bytes!("app.js")),
        "/speed.js" => {
            return resource("text/javascript; charset=utf-8", include_bytes!("speed.js"))
        }
        "/reader-tools.js" => {
            return resource(
                "text/javascript; charset=utf-8",
                include_bytes!("reader-tools.js"),
            )
        }
        "/reader-tools.css" => {
            return resource(
                "text/css; charset=utf-8",
                include_bytes!("reader-tools.css"),
            )
        }
        _ => {}
    }
    let file = media.lock().unwrap().get(path).cloned();
    let Some(file) = file else { return fail(404) };
    if file.is_symlink() || !file.is_file() {
        return fail(404);
    }
    let Ok(mut f) = fs::File::open(&file) else {
        return fail(404);
    };
    let size = f.metadata().map_or(0, |m| m.len());
    let range = r.headers().get("range").and_then(|v| v.to_str().ok());
    let Some((from, to)) = portion(range, size) else {
        return fail(416);
    };
    let len = to - from + 1;
    let mime = match ext(&file).as_str() {
        "png" => "image/png",
        "mp3" => "audio/mpeg",
        "m4a" | "m4b" => "audio/mp4",
        "wav" => "audio/wav",
        "aac" => "audio/aac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        _ => return fail(404),
    };
    let mut res = Response::builder()
        .header("Content-Type", mime)
        .header("Accept-Ranges", "bytes")
        .header("Content-Length", len)
        .header("Cache-Control", "no-store")
        .header("X-Content-Type-Options", "nosniff");
    if range.is_some() {
        res = res
            .status(206)
            .header("Content-Range", format!("bytes {from}-{to}/{size}"))
    }
    let mut buf = Vec::new();
    if r.method() != "HEAD" {
        if len > 64 * 1024 * 1024 {
            return fail(413);
        }
        if f.seek(SeekFrom::Start(from))
            .and_then(|_| f.take(len).read_to_end(&mut buf))
            .is_err()
            || buf.len() as u64 != len
        {
            return fail(404);
        }
    }
    res.body(Cow::Owned(buf)).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges() {
        assert_eq!(portion(Some("bytes=0-1"), 100), Some((0, 1)));
        assert_eq!(portion(Some("bytes=-10"), 100), Some((90, 99)));
        assert_eq!(portion(Some("bytes=97-"), 100), Some((97, 99)));
        assert_eq!(portion(Some("bytes=7-1"), 100), None);
        assert_eq!(portion(Some("bytes=200-"), 100), None);
        assert_eq!(portion(Some("bytes=0-"), 1 << 32), Some((0, 2097151)));
    }
    #[test]
    fn unregistered_paths_are_never_served() {
        let req = Request::builder()
            .uri("omni://localhost/cover/secret")
            .body(vec![])
            .unwrap();
        assert_eq!(serve(&Media::default(), &req).status(), 404);
    }
}
