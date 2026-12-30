//! The network between one machine and the node, which a test can cut.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

pub struct Link {
    pub port: u16,
    up: watch::Sender<bool>,
}

impl Link {
    /// Carries what comes to [`Self::port`] to the loopback port `to`.
    pub async fn to(to: u16) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (up, is_up) = watch::channel(true);
        tokio::spawn(async move {
            while let Ok((near, _)) = listener.accept().await {
                if *is_up.borrow() {
                    tokio::spawn(carry(near, to, is_up.clone()));
                }
            }
        });
        Self { port, up }
    }

    pub fn cut(&self) {
        self.up.send(false).unwrap();
    }

    pub fn mend(&self) {
        self.up.send(true).unwrap();
    }
}

async fn carry(mut near: TcpStream, to: u16, mut is_up: watch::Receiver<bool>) {
    let mut far = TcpStream::connect(("127.0.0.1", to)).await.unwrap();
    tokio::select! {
        _ = tokio::io::copy_bidirectional(&mut near, &mut far) => {}
        _ = is_up.wait_for(|up| !up) => {}
    }
}
