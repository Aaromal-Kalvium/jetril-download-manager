//! User-requested diagnostic only. Never use one site's result to disable downloads.
use mdm_engine::{DnsChoice, Route};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

const SITE: &str = "https://www.gstatic.com/generate_204";

pub(super) struct Check {
    pub route: Route,
    started: Instant,
    result: oneshot::Receiver<&'static str>,
    label: Option<&'static str>,
}

impl Check {
    pub fn start(
        rt: &tokio::runtime::Handle,
        ctx: egui::Context,
        route: Route,
        dns: DnsChoice,
    ) -> Self {
        let (tx, result) = oneshot::channel();
        let path = route.clone();
        rt.spawn(async move {
            let label = request(&path, &dns, SITE).await;
            let _ = tx.send(label);
            ctx.request_repaint();
        });
        Self {
            route,
            started: Instant::now(),
            result,
            label: None,
        }
    }

    pub fn status(&mut self) -> (&'static str, bool) {
        if self.label.is_none() {
            self.label = match self.result.try_recv() {
                Ok(value) => Some(value),
                Err(oneshot::error::TryRecvError::Empty) => None,
                Err(_) => Some("Check interrupted"),
            };
        }
        (self.label.unwrap_or("Checking…"), self.label.is_none())
    }

    pub fn current(&self, route: &Route) -> bool {
        self.route == *route && self.started.elapsed() < Duration::from_secs(60)
    }
}

async fn request(route: &Route, dns: &DnsChoice, site: &str) -> &'static str {
    if !matches!(route, Route::Bound(_)) {
        return "Adapter unavailable";
    }
    if site == SITE && mdm_engine::net::system_proxy(&url::Url::parse(SITE).unwrap()).is_some() {
        return "Check skipped for system proxy";
    }
    let builder = reqwest::Client::builder()
        .dns_resolver(mdm_engine::dns::client_resolver(dns, route))
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(6));
    let Ok(builder) = mdm_engine::net::bind_client(builder, route, false) else {
        return "Adapter unavailable";
    };
    let Ok(client) = builder.build() else {
        return "Check unavailable";
    };
    match client.get(site).send().await {
        Ok(r) if r.status().as_u16() == 204 => "Check passed",
        Ok(r) if r.status().is_redirection() || r.status().as_u16() == 200 => {
            "Unexpected page · check network sign-in"
        }
        Ok(_) => "Check site returned an error",
        Err(e) if e.is_timeout() => "Check timed out",
        Err(_) => "Could not reach check site",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn local_probe() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let dns = DnsChoice::default();
        assert_eq!(
            rt.block_on(request(&Route::Any, &dns, "http://127.0.0.1")),
            "Adapter unavailable"
        );
        let path = Route::Bound(std::sync::Arc::new(mdm_engine::net::Binding {
            v4: Some([127, 0, 0, 2].into()),
            loopback_too: true,
            ..Default::default()
        }));
        for (code, expected) in [
            (204, "Check passed"),
            (302, "Unexpected page · check network sign-in"),
            (503, "Check site returned an error"),
        ] {
            let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/", server.local_addr().unwrap());
            let worker = std::thread::spawn(move || {
                let (mut connection, peer) = server.accept().unwrap();
                assert_eq!(peer.ip().to_string(), "127.0.0.2");
                connection
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut data = [0; 4096];
                assert!(connection.read(&mut data).unwrap() > 0);
                write!(connection,"HTTP/1.1 {code} Test\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
            });
            assert_eq!(rt.block_on(request(&path, &dns, &url)), expected);
            worker.join().unwrap();
        }
    }
}
