//! Web server for the iPad: serves the web client (dist/, embedded at build time) and streams the
//! MFD data over a WebSocket. Actions from the iPad go straight to the game.

use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Path, Request, State};
use axum::http::{header, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::serve::ListenerExt;
use axum::Router;
use eframe::egui;
use prost::Message as _;
use sc_telemetry_client::ConnectionStatus;
use tokio::runtime::Handle;
use tokio::sync::{mpsc as tmpsc, watch};

use crate::blueprints::{catalogue, Catalogue, Collection};
use crate::model::Craft;
use crate::signature;
use crate::telemetry::Link;
use crate::wire::{self, Command, Prefs, Update};

/// shortcut: fixed port; a second `--profile` instance with the server on gets "port in use". Make it a setting if that matters.
const PORT: u16 = 8942;

/// `SHOT_PORT` in a debug build: a trial beside the installed StarMFD.
pub fn port() -> u16 {
    crate::demo::shot("PORT").and_then(|p| p.parse().ok()).unwrap_or(PORT)
}

/// A client that answered nothing (not even our pings) for this long is gone, e.g. an iPad in standby.
const SILENCE: Duration = Duration::from_secs(5);
/// A send stuck for this long ends the client: a sleeping iPad reads nothing, and a waiting send would
/// also hold up the check for `SILENCE`. The client gives up and redials after the same 3 s.
const STUCK: Duration = Duration::from_secs(3);
/// What a send gets on top of `STUCK` for every byte that is on its way. The first update brings the catalogue
/// and the ship's model, up to two megabytes, which a weak Wi-Fi does not take in three seconds: the client was
/// dropped, redialled and got the same again, without an end (up to 0.5.2).
// shortcut: 100 KB a second (0.8 Mbit/s) is a guess; give more time if tablets on slow links still fall out.
const PER_BYTE: Duration = Duration::from_micros(10);
/// How long a start waits for the port: the server before it (new address) or the exe before it
/// (restart after an update) frees it a moment later.
const PORT_WAIT: Duration = Duration::from_secs(2);

/// (file name, contents, MIME type) of every file in dist/.
const FILES: &[(&str, &[u8], &str)] = include!(concat!(env!("OUT_DIR"), "/web_files.rs"));

#[derive(Clone)]
struct Shared {
    token: String,
    link: watch::Receiver<Link>,
    /// The settings all devices share; the app's window reads and writes the same channel.
    prefs: watch::Sender<Prefs>,
    /// The player's blueprints, shared the same way.
    blueprints: watch::Sender<Collection>,
    /// The model of the player's ship.
    craft: watch::Receiver<Craft>,
    /// Marked as changed when every client is to sound the alarm.
    ring: watch::Sender<()>,
    ctx: egui::Context,
    clients: Arc<AtomicUsize>,
}

pub struct Server {
    link: watch::Sender<Link>,
    task: tokio::task::JoinHandle<()>,
    ring: watch::Sender<()>,
    clients: Arc<AtomicUsize>,
    token: String,
}

impl Server {
    /// Binds the port (error: port in use) and serves in the background.
    pub fn start(rt: &Handle, token: String, link: Link, prefs: watch::Sender<Prefs>, blueprints: watch::Sender<Collection>, craft: watch::Receiver<Craft>, ctx: egui::Context) -> std::io::Result<Self> {
        let listener = rt.block_on(bind(SocketAddr::from(([0, 0, 0, 0], port()))))?;
        // actions must not wait for Nagle's algorithm
        let listener = listener.tap_io(|tcp| {
            let _ = tcp.set_nodelay(true);
        });
        let (link_tx, link_rx) = watch::channel(link);
        let clients = Arc::new(AtomicUsize::new(0));
        let ring = watch::Sender::default();
        let app = router(Shared { token: token.clone(), link: link_rx, prefs, blueprints, craft, ring: watch::Sender::clone(&ring), ctx, clients: Arc::clone(&clients) });
        let task = rt.spawn(async move {
            let _ = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await;
        });
        Ok(Self { link: link_tx, task, ring, clients, token })
    }

    /// Address for the iPad; `None` while this PC has no network route (only loopback). Asked for anew each
    /// time: the network may come up after StarMFD, or give this PC another address.
    pub fn url(&self) -> Option<String> {
        lan_ip().map(|ip| format!("http://{ip}:{}/{}/", port(), self.token))
    }

    /// Connected iPads (browsers).
    pub fn clients(&self) -> usize {
        self.clients.load(Ordering::Relaxed)
    }

    /// Lets every connected client sound the alarm once, to try it out.
    pub fn ring(&self) {
        self.ring.send_replace(());
    }

    /// Points the connected clients at a new session (after reconnecting or switching demo mode).
    pub fn set_link(&self, link: Link) {
        self.link.send_replace(link);
    }
}

impl Drop for Server {
    /// Stops accepting; open sockets end on their own once `link` is gone (see `client`).
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Binds `addr`; a port still in use gets `PORT_WAIT` to become free.
async fn bind(addr: SocketAddr) -> std::io::Result<tokio::net::TcpListener> {
    let start = Instant::now();
    loop {
        match tokio::net::TcpListener::bind(addr).await {
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse && start.elapsed() < PORT_WAIT => {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            done => return done,
        }
    }
}

/// Every route sits above the `guard` layer: axum applies a layer only to routes added before it.
fn router(shared: Shared) -> Router {
    let routes = Router::new()
        .route("/{token}", get(|Path(t): Path<String>| async move { Redirect::permanent(&format!("/{t}/")) }))
        .route("/{token}/", get(|| async { file("index.html") }))
        .route("/{token}/ws", get(ws))
        .route("/{token}/{file}", get(|Path((_, name)): Path<(String, String)>| async move { file(&name) }));
    #[cfg(debug_assertions)]
    let routes = routes.route("/{token}/ships", get(ships::page)).route("/{token}/ships/{class}", get(ships::sit));
    routes.layer(middleware::from_fn_with_state(shared.clone(), guard)).with_state(shared)
}

/// Debug builds only, for the demo: `/<token>/ships` is the tablet's client with a list of all ships above it,
/// to see how a tablet takes each of this PC's models. Choosing one seats the demo's pilot in it.
#[cfg(debug_assertions)]
mod ships {
    use super::*;

    const PAGE: &str = r#"<!doctype html><meta charset=utf-8>
<meta name=viewport content="width=device-width, initial-scale=1, maximum-scale=1, user-scalable=no">
<title>StarMFD ships</title>
<style>html,body{margin:0;height:100%;background:#111;color:#ddd;font:16px system-ui}body{display:flex;flex-direction:column}
#bar{display:flex;gap:8px;padding:6px;align-items:center}select,button{font:inherit;padding:6px 10px}iframe{flex:1;border:0}</style>
<div id=bar><select id=maker></select><select id=ship></select><button id=prev>&lt;</button><button id=next>&gt;</button><span id=said></span></div>
<iframe src="./"></iframe>
<script>
const all = [/*SHIPS*/], of = n => n.split('_')[0].toUpperCase(), $ = id => document.getElementById(id);
let at = -1;
function fill(sel, list, now) { sel.innerHTML = ''; for (const n of list) sel.add(new Option(n, n, false, n == now)); }
async function go(to) {
  if (to < 0 || to >= all.length) return;
  at = to;
  fill($('maker'), [...new Set(all.map(of))], of(all[at]));
  fill($('ship'), all.filter(n => of(n) == of(all[at])), all[at]);
  const from = performance.now(), r = await fetch('ships/' + all[at]);
  $('said').textContent = r.ok ? await r.text() + ', answered in ' + Math.round(performance.now() - from) + ' ms' : 'Not in the demo: switch it on at the PC';
}
$('maker').onchange = e => go(all.findIndex(n => of(n) == e.target.value));
$('ship').onchange = e => go(all.indexOf(e.target.value));
$('prev').onclick = () => go(at - 1);
$('next').onclick = () => go(at + 1);
fill($('maker'), ['Maker', ...new Set(all.map(of))], 'Maker');
$('said').textContent = all.length ? 'Choose a ship' : 'This PC has no models: let StarMFD make them, outside of the demo';
</script>"#;

    /// Where StarMFD keeps the models of the LIVE channel (`gamemodel::file`).
    fn folder() -> Option<std::path::PathBuf> {
        Some(eframe::storage_dir("StarMFD")?.join("ships").join("LIVE"))
    }

    pub async fn page() -> Response {
        let mut names: Vec<String> = folder().and_then(|f| std::fs::read_dir(f).ok()).into_iter().flatten().flatten().filter_map(|f| f.file_name().to_string_lossy().strip_suffix(".bin").map(str::to_string)).collect();
        names.sort();
        // names of files we wrote: letters, digits, _ and -
        let list = names.iter().filter(|n| n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')).map(|n| format!("'{n}'")).collect::<Vec<_>>().join(",");
        ([(header::CONTENT_TYPE, "text/html"), (header::CACHE_CONTROL, "no-cache")], PAGE.replace("/*SHIPS*/", &list)).into_response()
    }

    /// The demo's pilot sits in this ship from now on; the answer tells how large its model is.
    pub async fn sit(State(s): State<Shared>, Path((_, class)): Path<(String, String)>) -> Response {
        let Some(sim) = s.link.borrow().sim.clone() else { return StatusCode::CONFLICT.into_response() };
        let Some(size) = crate::gamemodel::file(&eframe::storage_dir("StarMFD").unwrap_or_default(), "LIVE", &class).and_then(|f| std::fs::metadata(f).ok()) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        {
            let mut sim = sim.lock().unwrap();
            (sim.class, sim.scenario) = (class.clone(), crate::demo::Scenario::Pilot);
        }
        // the app takes the model from its folder when it sees the frame
        s.ctx.request_repaint();
        format!("{class}, {} KB", size.len() / 1024).into_response()
    }
}

/// Every request needs the token as first path segment and must come from the local network,
/// so telemetry stays local even if this PC has a public address.
async fn guard(State(s): State<Shared>, ConnectInfo(peer): ConnectInfo<SocketAddr>, req: Request, next: Next) -> Response {
    let token = req.uri().path().trim_start_matches('/').split('/').next();
    if token != Some(s.token.as_str()) || !is_local(peer.ip()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    next.run(req).await
}

fn is_local(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_loopback() || v6.is_unicast_link_local() || v6.is_unique_local(),
    }
}

/// The address the iPad reaches this PC at: the local end of the default route (UDP connect sends nothing).
/// `None` without a route, where only loopback would be left, which the iPad cannot reach.
fn lan_ip() -> Option<IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("8.8.8.8:80").ok()?;
    s.local_addr().ok().map(|a| a.ip()).filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
}

fn file(name: &str) -> Response {
    match FILES.iter().find(|(n, ..)| *n == name) {
        Some((_, body, mime)) => {
            // trunk puts a hash into the names of the js and wasm files; everything else may change
            let cache = if name.ends_with(".wasm") || name.ends_with(".js") { "public, max-age=31536000, immutable" } else { "no-cache" };
            ([(header::CONTENT_TYPE, *mime), (header::CACHE_CONTROL, cache)], *body).into_response()
        }
        None if FILES.is_empty() => {
            (StatusCode::SERVICE_UNAVAILABLE, "StarMFD was built without the web client: run `trunk build --release`, then build StarMFD again.")
                .into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn ws(State(s): State<Shared>, up: WebSocketUpgrade) -> Response {
    up.on_upgrade(move |socket| client(socket, s))
}

/// False when the client is gone or takes nothing any more. `through`: when all that was sent so far has
/// arrived over the slowest link we put up with; a send may wait that long. `heard`: when the client last
/// said something; a send that had to wait kept the loop from listening, which is no silence of the client.
async fn send(socket: &mut WebSocket, msg: Message, through: &mut Instant, heard: &mut Instant) -> bool {
    let len = if let Message::Binary(bytes) = &msg { bytes.len() } else { 0 };
    let now = Instant::now();
    *through = (*through).max(now) + PER_BYTE * len as u32;
    let sent = matches!(tokio::time::timeout(STUCK + (*through - now), socket.send(msg)).await, Ok(Ok(())));
    if now.elapsed() > Duration::from_secs(1) {
        *heard = Instant::now();
    }
    sent
}

/// One iPad: an update with every new frame (and at least every 250 ms), commands in.
async fn client(mut socket: WebSocket, s: Shared) {
    // counted until the task ends, whichever way it returns
    struct Counted(Arc<AtomicUsize>);
    impl Drop for Counted {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::Relaxed);
        }
    }
    s.clients.fetch_add(1, Ordering::Relaxed);
    let _counted = Counted(Arc::clone(&s.clients));
    let mut ping = tokio::time::interval(Duration::from_secs(1));
    let mut heard = Instant::now();
    let mut through = Instant::now();
    let mut links = s.link.clone();
    let mut link = links.borrow_and_update().clone();
    let mut frames = link.rx.frames.clone();
    // the action list goes out first and then only when it changed, not with every frame
    let mut actions = link.rx.actions.clone();
    actions.mark_changed();
    // the settings too
    let mut prefs = s.prefs.subscribe();
    prefs.mark_changed();
    let mut blueprints = s.blueprints.subscribe();
    blueprints.mark_changed();
    let mut craft = s.craft.clone();
    craft.mark_changed();
    // the client is patient with its first update anyway; each later model is announced in the update before it
    let mut announced = true;
    // only what comes from now on
    let mut ring = s.ring.subscribe();
    let mut tick = tokio::time::interval(Duration::from_millis(250));
    let (results_tx, mut results) = tmpsc::unbounded_channel();
    // like the action list, the log goes out only when it changed
    let mut sent_log = None;
    let mut sent_catalogue: Option<&'static Catalogue> = None;
    loop {
        let mut result = None;
        tokio::select! {
            Ok(()) = frames.changed() => {}
            changed = links.changed() => {
                // the server was switched off: this iPad loses access too, not only new ones
                if changed.is_err() {
                    return;
                }
                link = links.borrow_and_update().clone();
                frames = link.rx.frames.clone();
                actions = link.rx.actions.clone();
                actions.mark_changed();
                sent_log = None;
            }
            _ = tick.tick() => {}
            Some(r) = results.recv() => result = Some(r),
            // a sleeping iPad sends no close; browsers answer pings by themselves
            _ = ping.tick() => {
                if heard.elapsed() > SILENCE || !send(&mut socket, Message::Ping(Default::default()), &mut through, &mut heard).await {
                    return;
                }
                continue;
            }
            msg = socket.recv() => {
                match msg {
                    Some(Ok(Message::Text(t))) => {
                        if let Some(b) = wire::from_text(&t) {
                            command(&s, &link, &b, &results_tx);
                        }
                    }
                    // pages up to 0.3.1 that are still open
                    Some(Ok(Message::Binary(b))) => command(&s, &link, &b, &results_tx),
                    Some(Ok(_)) => {}
                    _ => return,
                }
                heard = Instant::now();
                continue;
            }
        }
        frames.borrow_and_update();
        let with_actions = actions.has_changed().unwrap_or(false);
        actions.borrow_and_update();
        let mut update = snapshot(&link, result, with_actions, &mut sent_log);
        if prefs.has_changed().unwrap_or(false) {
            update.prefs = Some(prefs.borrow_and_update().clone());
        }
        update.ring = ring.has_changed().unwrap_or(false);
        ring.mark_unchanged();
        let c = catalogue();
        if !sent_catalogue.replace(c).is_some_and(|old| std::ptr::eq(old, c)) {
            update.catalogue = Some(c.shared());
        }
        if blueprints.has_changed().unwrap_or(false) {
            update.blueprints = Some(blueprints.borrow_and_update().clone());
        }
        if craft.has_changed().unwrap_or(false) {
            if std::mem::replace(&mut announced, false) {
                update.craft = Some(craft.borrow_and_update().clone());
            } else {
                (announced, update.craft_ahead) = (true, true);
            }
        }
        if !send(&mut socket, Message::Binary(update.encode_to_vec().into()), &mut through, &mut heard).await {
            return;
        }
    }
}

/// `sent_log` is the log revision this client has; a newer log goes along and is noted there.
fn snapshot(link: &Link, result: Option<String>, with_actions: bool, sent_log: &mut Option<u32>) -> Update {
    let mut stats = link.stats.borrow().clone();
    stats.has_log = sent_log.replace(stats.log_rev) != Some(stats.log_rev);
    if !stats.has_log {
        stats.log.clear();
    }
    let (status, error) = match &*link.rx.status.borrow() {
        ConnectionStatus::Disconnected { last_error } => (wire::DISCONNECTED, last_error.clone().unwrap_or_default()),
        ConnectionStatus::Connecting => (wire::CONNECTING, String::new()),
        ConnectionStatus::Connected => (wire::CONNECTED, String::new()),
        ConnectionStatus::Stale => (wire::STALE, String::new()),
        ConnectionStatus::Unauthenticated => (wire::UNAUTHENTICATED, String::new()),
    };
    Update {
        craft: None,
        craft_ahead: false,
        frame: link.rx.frames.borrow().clone(),
        actions: link.rx.actions.borrow().as_deref().filter(|_| with_actions).map(<[_]>::to_vec).unwrap_or_default(),
        has_actions: with_actions,
        status,
        error,
        died: *link.died.borrow(),
        downed: *link.downed.borrow(),
        demo: link.sim.is_some(),
        result,
        stats: Some(stats),
        version: wire::VERSION.into(),
        prefs: None,
        blueprints: None,
        catalogue: None,
        channel: link.channel.clone(),
        ring: false,
    }
}

fn command(s: &Shared, link: &Link, bytes: &[u8], results: &tmpsc::UnboundedSender<String>) {
    let Ok(cmd) = Command::decode(bytes) else { return };
    if let Some(name) = cmd.action.as_deref().and_then(allowed_action) {
        let (link, tx) = (link.clone(), results.clone());
        let hold = cmd.hold_ms.map(|ms| ms.min(10_000));
        tokio::spawn(async move {
            let _ = tx.send(link.trigger(name, hold).await);
        });
    }
    if let Some(mut p) = cmd.prefs {
        p.favs.retain(|f| allowed_action(f).is_some());
        // names only; a pin of another channel's catalogue may be unknown here, and stays
        p.pins.truncate(signature::PINS);
        p.pins.retain(|n| n.len() < 80 && !n.contains([',', '\n']));
        // reaches every client and the app's window, the sender included
        s.prefs.send_replace(p);
        s.ctx.request_repaint();
    }
    let c = catalogue();
    if let Some(i) = cmd.blueprint.and_then(|name| c.find(&name)) {
        let name = c.blueprints[i].name;
        s.blueprints.send_modify(|b| match cmd.planned {
            Some(count) => b.set_planned(name, count),
            None => b.mark(name, cmd.marked),
        });
        s.ctx.request_repaint();
    }
}

/// Only actions the MFD offers itself, never self-destruct or eject, whatever a client sends.
fn allowed_action(name: &str) -> Option<&'static str> {
    crate::pages::all_actions().iter().copied().find(|a| *a == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::Sim;
    use crate::telemetry::Session;
    use std::sync::Mutex;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    /// The router on a free loopback port with token "tok", fed by a demo session.
    async fn serve() -> (SocketAddr, watch::Sender<Link>, Session) {
        serve_with(Default::default(), Craft::sample()).await
    }

    async fn serve_with(ring: watch::Sender<()>, craft: Craft) -> (SocketAddr, watch::Sender<Link>, Session) {
        // it lives as long as the app
        serve_ships(ring, Box::leak(Box::new(watch::Sender::new(craft)))).await
    }

    async fn serve_ships(ring: watch::Sender<()>, craft: &watch::Sender<Craft>) -> (SocketAddr, watch::Sender<Link>, Session) {
        let session = Session::demo(&Handle::current(), Arc::new(Mutex::new(Sim::new())));
        let (link_tx, link_rx) = watch::channel(session.link());
        let shared = Shared { token: "tok".into(), link: link_rx, prefs: watch::Sender::default(), blueprints: watch::Sender::default(), craft: craft.subscribe(), ring, ctx: egui::Context::default(), clients: Default::default() };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router(shared).into_make_service_with_connect_info::<SocketAddr>()).await });
        (addr, link_tx, session)
    }

    /// Sends a GET and returns the response head and the open connection.
    async fn get(addr: SocketAddr, path: &str, headers: &str) -> (String, TcpStream) {
        let mut tcp = TcpStream::connect(addr).await.unwrap();
        tcp.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n{headers}\r\n").as_bytes()).await.unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut b = [0u8];
            tcp.read_exact(&mut b).await.unwrap();
            head.push(b[0]);
        }
        (String::from_utf8(head).unwrap(), tcp)
    }

    const UPGRADE: &str =
        "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n";

    #[tokio::test]
    async fn a_start_waits_for_the_port() {
        let old = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = old.local_addr().unwrap();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            drop(old);
        });
        assert!(bind(addr).await.is_ok());
    }

    /// A client that sends but never reads, like an iPad whose Wi-Fi went to sleep.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_client_that_reads_nothing_is_dropped() {
        let (addr, _link, _session) = serve().await;
        let (_, mut tcp) = get(addr, "/tok/ws", UPGRADE).await;
        // every answered action is one more update: enough of them fill the socket's buffers
        let cmd = Command { action: Some("v_lights".into()), ..Default::default() }.encode_to_vec();
        let mut ws_frame = vec![0x82, 0x80 | cmd.len() as u8, 0, 0, 0, 0];
        ws_frame.extend(cmd);
        // the write fails once the server has dropped the connection; how long the buffers take to fill
        // depends on the machine, so the limit is only there to end a test that would hang
        let dropped = tokio::time::timeout(Duration::from_secs(60), async { while tcp.write_all(&ws_frame).await.is_ok() {} });
        assert!(dropped.await.is_ok(), "still served");
    }

    /// A client on a weak Wi-Fi reads slowly, and the first update brings the ship's model: it gets the time
    /// that takes. It was dropped after `STUCK`, with most of the update still on its way.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_slow_client_gets_a_large_update() {
        // a megabyte at 200 KB a second: longer than `STUCK`, and less than half of what its size is given
        let (size, rate) = (1_000_000, 200_000.0);
        let (addr, _link, _session) = serve_with(Default::default(), Craft { class: "large".into(), ship: vec![7; size] }).await;
        // a small buffer at this end, or the loopback takes all of it at once
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.set_recv_buffer_size(65_536).unwrap();
        let mut tcp = socket.connect(addr).await.unwrap();
        tcp.write_all(format!("GET /tok/ws HTTP/1.1\r\nHost: x\r\n{UPGRADE}\r\n").as_bytes()).await.unwrap();
        let (mut got, mut buf, start) = (0, vec![0u8; 65_536], Instant::now());
        // the update, and what the server goes on sending for a second after it
        let mut whole = None;
        while whole.is_none_or(|at: Instant| at.elapsed() < Duration::from_secs(1)) {
            assert!(start.elapsed() < Duration::from_secs(30), "only {got} bytes came");
            // by the clock, so a pause that took too long is made up for: with a fixed pause after every read
            // a busy machine read more slowly than the server puts up with, and the test failed beside others
            let due = (start.elapsed().as_secs_f64() * rate) as usize;
            if got >= due {
                tokio::time::sleep(Duration::from_millis(20)).await;
                continue;
            }
            let most = buf.len().min(due - got);
            match tokio::time::timeout(Duration::from_secs(5), tcp.read(&mut buf[..most])).await {
                Ok(Ok(n)) if n > 0 => got += n,
                end => panic!("dropped after {got} bytes and {:?}: {end:?}", start.elapsed()),
            }
            if got > size && whole.is_none() {
                assert!(start.elapsed() > STUCK, "too fast to tell anything: {:?}", start.elapsed());
                whole = Some(Instant::now());
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn every_route_needs_the_token() {
        let (addr, _link, _session) = serve().await;
        let status = |head: String| head.split(' ').nth(1).unwrap().to_string();
        assert_eq!(status(get(addr, "/tok", "").await.0), "308");
        // 200, or 503 when built without dist/: either way past the guard
        assert!(["200", "503"].contains(&status(get(addr, "/tok/", "").await.0).as_str()));
        for path in ["/wrong", "/wrong/", "/wrong/ws", "/wrong/index.html", "/", "/tokx/"] {
            assert_eq!(status(get(addr, path, "").await.0), "404", "{path}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn stopping_the_server_closes_open_sockets() {
        let (addr, link, _session) = serve().await;
        let (head, mut tcp) = get(addr, "/tok/ws", UPGRADE).await;
        assert!(head.starts_with("HTTP/1.1 101"), "{head}");
        let mut buf = [0u8; 4096];
        assert!(tcp.read(&mut buf).await.unwrap() > 0, "no update while the server runs");
        drop(link);
        // well before the 5 s silence timeout would end it anyway
        let closed = tokio::time::timeout(Duration::from_secs(2), async {
            while tcp.read(&mut buf).await.unwrap_or(0) > 0 {}
        });
        assert!(closed.await.is_ok(), "socket still open after the server stopped");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_action_list_is_sent_only_on_request() {
        let (_addr, _link, session) = serve().await;
        // `client` asks this; a closed channel (its sender dropped) would never send the list
        assert!(session.link().rx.actions.has_changed().is_ok());
        let with = snapshot(&session.link(), None, true, &mut None);
        assert!(with.has_actions && !with.actions.is_empty());
        let mut sent = None;
        assert!(snapshot(&session.link(), None, false, &mut sent).stats.unwrap().has_log);
        let without = snapshot(&session.link(), None, false, &mut sent);
        assert!(!without.stats.as_ref().unwrap().has_log, "the log went out twice");
        assert!(!without.has_actions && without.actions.is_empty());
    }

    /// What `pick` takes out of the next update that has it.
    async fn next<T>(tcp: &mut TcpStream, pick: fn(Update) -> Option<T>) -> T {
        loop {
            let mut head = [0u8; 2];
            tcp.read_exact(&mut head).await.unwrap();
            let len = match head[1] {
                126 => tcp.read_u16().await.unwrap() as usize,
                127 => tcp.read_u64().await.unwrap() as usize,
                n => n as usize,
            };
            let mut body = vec![0; len];
            tcp.read_exact(&mut body).await.unwrap();
            // 0x82 is a binary message, the rest are pings
            if head[0] == 0x82 {
                if let Some(x) = pick(Update::decode(body.as_slice()).unwrap()) {
                    return x;
                }
            }
        }
    }

    async fn next_prefs(tcp: &mut TcpStream) -> Prefs {
        next(tcp, |u| u.prefs).await
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_blueprint_marked_on_one_ipad_reaches_the_others() {
        let (addr, _link, _session) = serve().await;
        let (_, mut a) = get(addr, "/tok/ws", UPGRADE).await;
        let (_, mut b) = get(addr, "/tok/ws", UPGRADE).await;
        for tcp in [&mut a, &mut b] {
            let (text, have) = next(tcp, |u| u.catalogue.zip(u.blueprints)).await;
            assert_eq!((text, have), (catalogue().shared(), Collection::default()), "both start with the PC's");
        }
        let one = catalogue().blueprints[0].name;
        for name in ["no such thing", one] {
            let cmd = Command { blueprint: Some(name.into()), marked: true, ..Default::default() }.encode_to_vec();
            a.write_all(&[&[0x82, 0x80 | cmd.len() as u8, 0, 0, 0, 0], cmd.as_slice()].concat()).await.unwrap();
        }
        for tcp in [&mut a, &mut b] {
            let names: Vec<_> = next(tcp, |u| u.blueprints).await.owned.into_iter().map(|o| o.name).collect();
            assert_eq!(names, [one]);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_ship_goes_out_once() {
        let (addr, _link, _session) = serve().await;
        let (_, mut tcp) = get(addr, "/tok/ws", UPGRADE).await;
        assert_eq!(next(&mut tcp, |u| u.craft).await, Craft::sample());
        for _ in 0..3 {
            assert!(next(&mut tcp, |u| Some(u.craft)).await.is_none());
        }
    }

    /// A large model takes longer than the client waits for a silent server: it has to know before.
    #[tokio::test(flavor = "multi_thread")]
    async fn another_ship_is_announced_before_its_model_comes() {
        let ships = watch::Sender::new(Craft::sample());
        let (addr, _link, _session) = serve_ships(Default::default(), &ships).await;
        let (_, mut tcp) = get(addr, "/tok/ws", UPGRADE).await;
        let told = |u: Update| (u.craft_ahead || u.craft.is_some()).then_some((u.craft_ahead, u.craft));
        assert_eq!(next(&mut tcp, told).await, (false, Some(Craft::sample())), "the first one comes at once");
        for class in ["A", "B"] {
            let ship = Craft { class: class.into(), ..Craft::sample() };
            ships.send_replace(ship.clone());
            assert_eq!(next(&mut tcp, told).await, (true, None));
            assert_eq!(next(&mut tcp, |u| Some((u.craft_ahead, u.craft))).await, (false, Some(ship)), "right after it");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_setting_changed_on_one_ipad_reaches_the_others() {
        let (addr, _link, _session) = serve().await;
        let (_, mut a) = get(addr, "/tok/ws", UPGRADE).await;
        let (_, mut b) = get(addr, "/tok/ws", UPGRADE).await;
        assert_eq!((next_prefs(&mut a).await, next_prefs(&mut b).await), Default::default(), "both start with the PC's");
        let favs = |names: &[&str]| names.iter().map(|n| n.to_string()).collect();
        let prefs = Prefs { theme: "glass".into(), german: true, favs: favs(&["emote_sit", "v_eject"]), ..Default::default() };
        let cmd = Command { prefs: Some(prefs.clone()), ..Default::default() }.encode_to_vec();
        a.write_all(&[&[0x82, 0x80 | cmd.len() as u8, 0, 0, 0, 0], cmd.as_slice()].concat()).await.unwrap();
        // what is no action of the MFD does not get into the favourites
        let want = Prefs { favs: favs(&["emote_sit"]), ..prefs };
        assert_eq!((next_prefs(&mut a).await, next_prefs(&mut b).await), (want.clone(), want));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_test_of_the_alarm_rings_once_on_every_ipad() {
        let ring = watch::Sender::default();
        let (addr, _link, _session) = serve_with(watch::Sender::clone(&ring), Craft::sample()).await;
        ring.send_replace(());
        let (_, mut a) = get(addr, "/tok/ws", UPGRADE).await;
        let (_, mut b) = get(addr, "/tok/ws", UPGRADE).await;
        for tcp in [&mut a, &mut b] {
            assert!(!next(tcp, |u| Some(u.ring)).await, "it rang before this one came");
        }
        ring.send_replace(());
        for tcp in [&mut a, &mut b] {
            next(tcp, |u| u.ring.then_some(())).await;
            for _ in 0..5 {
                assert!(!next(tcp, |u| Some(u.ring)).await, "it rings once");
            }
        }
    }

    #[test]
    fn only_mfd_actions_pass() {
        assert_eq!(allowed_action("v_lights"), Some("v_lights"));
        for name in ["v_self_destruct", "v_eject", "", "v_lights "] {
            assert_eq!(allowed_action(name), None, "{name:?}");
        }
    }

    #[test]
    fn only_local_peers_pass() {
        for ip in ["127.0.0.1", "192.168.178.20", "10.0.0.5", "172.16.1.1", "169.254.3.4", "::1", "::ffff:192.168.1.2", "fd00::1"] {
            assert!(is_local(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "100.64.0.1", "2a00:1450::1", "::ffff:8.8.8.8"] {
            assert!(!is_local(ip.parse().unwrap()), "{ip}");
        }
    }
}
