//! The web server of an agent that a request starts.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::TcpListener;

#[derive(Debug, Clone)]
pub struct Asked {
    /// The request line and the headers, as sent.
    pub head: String,
    pub body: String,
}

pub struct Hook {
    pub port: u16,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl Hook {
    /// Answers every request with `status`, a redirect to `/elsewhere`.
    pub async fn start(status: &'static str) -> Self {
        Self::answering(Some(status)).await
    }

    /// Takes every request and answers none.
    pub async fn silent() -> Self {
        Self::answering(None).await
    }

    async fn answering(status: Option<&'static str>) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let all = asked.clone();
        tokio::spawn(async move {
            let mut unanswered = Vec::new();
            while let Ok((stream, _)) = listener.accept().await {
                let mut stream = BufReader::new(stream);
                let (mut head, mut length) = (String::new(), 0);
                loop {
                    let mut line = String::new();
                    if stream.read_line(&mut line).await.unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    let low = line.to_ascii_lowercase();
                    if let Some(n) = low.strip_prefix("content-length:") {
                        length = n.trim().parse().unwrap();
                    }
                    head += &line;
                }
                let mut body = vec![0; length];
                stream.read_exact(&mut body).await.unwrap();
                let body = String::from_utf8(body).unwrap();
                all.lock().unwrap().push(Asked { head, body });
                let Some(status) = status else {
                    unanswered.push(stream);
                    continue;
                };
                let answer = format!(
                    "HTTP/1.1 {status}\r\nlocation: /elsewhere\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                );
                stream.write_all(answer.as_bytes()).await.unwrap();
            }
        });
        Self { port, asked }
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}/{path}", self.port)
    }

    /// Those that asked for `path`.
    pub fn asked(&self, path: &str) -> Vec<Asked> {
        let start = format!("POST /{path} ");
        let all = self.asked.lock().unwrap();
        all.iter()
            .filter(|a| a.head.starts_with(&start))
            .cloned()
            .collect()
    }

    pub async fn wait_for(&self, path: &str, secs: u64) -> Asked {
        let end = Instant::now() + Duration::from_secs(secs);
        loop {
            if let Some(first) = self.asked(path).first() {
                return first.clone();
            }
            assert!(Instant::now() < end, "nobody asked for /{path}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
}
