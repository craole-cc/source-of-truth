//! Minimal static HTTP responder for the serve.sh lifecycle fixture, replacing
//! the `python3 -m http.server` fixture binaries.
use std::{
  env, fs,
  io::{
    Read,
    Write,
  },
  net::{
    TcpListener,
    TcpStream,
  },
  path::{
    Path,
    PathBuf,
  },
  process::exit,
  thread,
  time::Duration,
};

fn main() {
  let mut root = PathBuf::from(".");
  let mut port: u16 = 0;
  let mut pick_port = false;
  let mut delay: u64 = 0;
  let mut args = env::args().skip(1);
  while let Some(arg) = args.next() {
    match arg.as_str() {
      "--root" => root = PathBuf::from(args.next().expect("root")),
      "--port" => port = args.next().expect("port").parse().expect("numeric port"),
      "--pick-port" => pick_port = true,
      "--delay" => delay = args.next().expect("delay").parse().expect("numeric delay"),
      other => {
        eprintln!("serve-static: unknown argument {other}");
        exit(2);
      }
    }
  }
  if pick_port {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind ephemeral port");
    println!("{}", listener.local_addr().expect("local address").port());
    return;
  }
  if delay > 0 {
    thread::sleep(Duration::from_secs(delay));
  }
  let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind port");
  if port == 0 {
    println!("{}", listener.local_addr().expect("local address").port());
  }
  for stream in listener.incoming() {
    let Ok(stream) = stream else { continue };
    let root = root.clone();
    thread::spawn(move || handle(stream, &root));
  }
}

fn handle(mut stream: TcpStream, root: &Path) {
  let mut buffer = [0u8; 4096];
  let Ok(count) = stream.read(&mut buffer) else {
    return;
  };
  let request = String::from_utf8_lossy(&buffer[..count]);
  let target = request
    .lines()
    .next()
    .and_then(|line| line.split_whitespace().nth(1))
    .unwrap_or("/");
  let relative = target
    .split(['?', '#'])
    .next()
    .unwrap_or("/")
    .trim_start_matches('/');
  let (status, body) = if relative.is_empty() {
    ("200 OK", b"ok\n".to_vec())
  } else {
    match fs::read(root.join(relative)) {
      Ok(bytes) => ("200 OK", bytes),
      Err(_) => ("404 Not Found", b"missing\n".to_vec()),
    }
  };
  let header = format!(
    "HTTP/1.0 {status}\r\nContent-Length: {}\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\n",
    body.len()
  );
  let _ = stream.write_all(header.as_bytes());
  let _ = stream.write_all(&body);
}
