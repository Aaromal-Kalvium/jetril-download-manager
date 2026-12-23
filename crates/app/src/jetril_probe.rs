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

pub(super) fn families(route: &Route) -> Vec<(&'static str, Route)> {
    let Route::Bound(b) = route else {
        return vec![];
    };
    let mut paths = Vec::new();
    if b.v4.is_some() {
        let mut v = (**b).clone();
        v.v6 = None;
        paths.push(("IPv4", Route::Bound(std::sync::Arc::new(v))));
    }
    if b.v6.is_some() {
        let mut v = (**b).clone();
        v.v4 = None;
        paths.push(("IPv6", Route::Bound(std::sync::Arc::new(v))));
    }
    paths
}

pub(crate) struct Cooler {
    pub(crate) limiter: std::sync::Arc<mdm_engine::limiter::Limiter>,
    sample: Option<(Instant, u64)>,
    rate: u32,
    sustained: Duration,
}
impl Default for Cooler {
    fn default() -> Self {
        Self {
            limiter: std::sync::Arc::new(mdm_engine::limiter::Limiter::new(None)),
            sample: None,
            rate: 0,
            sustained: Duration::ZERO,
        }
    }
}
impl Cooler {
    pub(super) fn tick(&mut self, rate: u32, now: Instant) {
        self.observe(rate, now, self.limiter.taken());
    }
    fn observe(&mut self, rate: u32, now: Instant, total: u64) {
        if rate != self.rate {
            self.rate = rate;
            self.sample = None;
            self.sustained = Duration::ZERO;
            self.limiter.set(None);
        }
        if rate == 0 {
            return;
        }
        let (start, bytes) = *self.sample.get_or_insert((now, total));
        let dt = now.duration_since(start);
        if dt < Duration::from_secs(3) {
            return;
        }
        self.sample = Some((now, total));
        let cap = u64::from(rate) << 20;
        let speed = total.saturating_sub(bytes) as f64 / dt.as_secs_f64();
        let active = self.limiter.get().is_some();
        let qualifies = if active {
            speed < (cap as f64) * 0.5
        } else {
            speed > cap as f64
        };
        if qualifies {
            self.sustained += dt;
        } else {
            self.sustained = Duration::ZERO;
        }
        if self.sustained >= Duration::from_secs(if active { 60 } else { 180 }) {
            self.limiter.set((!active).then_some(cap));
            self.sustained = Duration::ZERO;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn cooling_is_optional_and_reversible() {
        let mut c = Cooler::default();
        let t = Instant::now();
        for i in 0..=180 {
            c.observe(2, t + Duration::from_secs(i), (i * 3) << 20);
            if i < 180 {
                assert_eq!(c.limiter.get(), None);
            }
        }
        assert_eq!(c.limiter.get(), Some(2 << 20));
        c.observe(2, t + Duration::from_secs(240), 540 << 20);
        assert_eq!(c.limiter.get(), None);
        c.observe(2, t + Duration::from_secs(420), 1080 << 20);
        assert!(c.limiter.get().is_some());
        c.observe(0, t + Duration::from_secs(421), 1080 << 20);
        assert_eq!(c.limiter.get(), None);
    }
    #[test]
    fn dual_stack_checks_are_independent() {
        let mut b = mdm_engine::net::Binding {
            v4: Some([127, 0, 0, 2].into()),
            v6: Some(std::net::Ipv6Addr::LOCALHOST),
            ..Default::default()
        };
        let first = families(&Route::Bound(b.clone().into()));
        assert_eq!(first.len(), 2);
        b.v4 = Some([127, 0, 0, 3].into());
        let second = families(&Route::Bound(b.into()));
        assert_ne!(first[0], second[0]);
        assert_eq!(first[1], second[1]);
        assert!(families(&Route::Any).is_empty());
    }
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
