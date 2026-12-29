use crate::{
    Result, checked,
    project::{Project, WASM},
    tools,
};
use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Component, Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

mod font_asset;

fn folder(p: &Project) -> PathBuf {
    p.target.join("birlinn/web").join(&p.id).join(p.profile())
}
pub fn build(p: &Project) -> Result<()> {
    tools::doctor("web")?;
    checked(p.cargo("build", Some(WASM)).arg("--lib"))?;
    let wasm = p
        .target
        .join(WASM)
        .join(p.profile())
        .join(format!("{}.wasm", p.lib));
    let out = folder(p);
    checked(
        Command::new("wasm-bindgen")
            .args([
                "--target",
                "web",
                "--no-typescript",
                "--out-name",
                "app",
                "--out-dir",
            ])
            .arg(&out)
            .arg(wasm),
    )?;
    let m = p.metadata(WASM)?;
    crate::notices(&m, &out)?;
    fs::copy(&p.icon, out.join("icon.png")).map_err(|e| format!("copy app icon ({e})"))?;
    for file in [
        "Inter-Regular.ttf",
        "Inter-Medium.ttf",
        "Inter-SemiBold.ttf",
    ] {
        let bytes = fs::read(m.directory("rune")?.join("assets").join(file))
            .map_err(|e| format!("read {file} ({e})"))?;
        font_asset::check(&bytes).map_err(|reason| format!("invalid {file} ({reason})"))?;
        fs::write(out.join(file), bytes).map_err(|e| format!("write {file} ({e})"))?;
    }
    let page = match fs::read_to_string("platforms/web/index.html") {
        Ok(page) => page,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            include_str!("../template/platforms/web/index.html").to_owned()
        }
        Err(e) => return Err(e.to_string()),
    };
    fs::write(
        out.join("index.html"),
        page.replace("{{name}}", &crate::escape(&p.name)),
    )
    .map_err(|e| e.to_string())?;
    println!("Built {}", out.display());
    Ok(())
}

fn local(root: &Path, url: &str) -> Option<PathBuf> {
    let name = url.split('?').next()?.strip_prefix('/')?;
    let path = Path::new(if name.is_empty() { "index.html" } else { name });
    if name.contains(['\\', ':', '%'])
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return None;
    }
    let path = root.join(path).canonicalize().ok()?;
    (path.starts_with(root) && path.is_file()).then_some(path)
}
#[derive(Clone, Copy)]
struct Status {
    revision: usize,
    failed: bool,
}

#[derive(Clone)]
pub struct Preview(Arc<Mutex<Status>>);

impl Preview {
    pub fn update(&self, success: bool) {
        let mut state = self.0.lock().unwrap();
        state.failed = !success;
        if success {
            state.revision += 1;
        }
    }
}

fn respond(mut stream: TcpStream, root: &Path, status: Status) -> io::Result<()> {
    let revision = status.revision;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new((&stream).take(8192));
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut headers = String::new();
    while !headers.ends_with("\r\n\r\n") && reader.read_line(&mut headers)? > 0 {
        if headers == "\r\n" {
            break;
        }
    }
    let mut parts = line.split_whitespace();
    let Some(url) = parts
        .next()
        .filter(|s| *s == "GET")
        .and_then(|_| parts.next())
    else {
        return Ok(());
    };
    let reply = |s: &mut TcpStream, code: &str, mime: &str, size: u64| {
        write!(
            s,
            "HTTP/1.1 {code}\r\nConnection: close\r\nContent-Type: {mime}\r\nContent-Length: {size}\r\nCache-Control: no-store\r\n\r\n"
        )
    };
    if url == "/__birlinn" && revision > 0 {
        let value = if status.failed {
            "failed".to_owned()
        } else {
            revision.to_string()
        };
        reply(&mut stream, "200 OK", "text/plain", value.len() as u64)?;
        return stream.write_all(value.as_bytes());
    }
    let Some(path) = local(root, url) else {
        return reply(&mut stream, "404 Not Found", "text/plain", 0);
    };
    let mime = match path.extension().and_then(|s| s.to_str()).unwrap_or("") {
        "html" => "text/html;charset=utf-8",
        "js" => "text/javascript",
        "wasm" => "application/wasm",
        "ttf" => "font/ttf",
        "css" => "text/css",
        "png" => "image/png",
        "json" => "application/json",
        _ => "application/octet-stream",
    };
    if revision > 0 && path.ends_with("index.html") {
        let page = fs::read_to_string(path)?
            + &include_str!("preview.html").replace("{{revision}}", &revision.to_string());
        reply(&mut stream, "200 OK", mime, page.len() as u64)?;
        return stream.write_all(page.as_bytes());
    }
    let mut file = fs::File::open(path)?;
    reply(&mut stream, "200 OK", mime, file.metadata()?.len())?;
    io::copy(&mut file, &mut stream)?;
    Ok(())
}
pub fn serve(p: &Project, watch: bool) -> Result<Preview> {
    let listener = TcpListener::bind(("127.0.0.1", p.port)).map_err(|e| e.to_string())?;
    let root = folder(p).canonicalize().map_err(|e| e.to_string())?;
    println!(
        "Open http://{}/",
        listener.local_addr().map_err(|e| e.to_string())?
    );
    let revision = Arc::new(Mutex::new(Status {
        revision: usize::from(watch),
        failed: false,
    }));
    let state = revision.clone();
    let server = move || {
        for connection in listener.incoming().flatten() {
            let dir = root.clone();
            let n = *state.lock().unwrap();
            thread::spawn(move || {
                let _ = respond(connection, &dir, n);
            });
        }
    };
    if watch {
        thread::spawn(server);
    } else {
        server();
    }
    Ok(Preview(revision))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stays_in_web_directory() {
        let root = Path::new("template/platforms/web").canonicalize().unwrap();
        assert!(local(&root, "/?v=1").unwrap().ends_with("index.html"));
        for bad in [
            "/../../Cargo.toml",
            "//index.html",
            "/..\\Cargo.toml",
            "/%2e%2e/a",
            "/C:/foo",
        ] {
            assert!(local(&root, bad).is_none());
        }
    }
}
