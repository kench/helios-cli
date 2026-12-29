//! `heliosctl streams`: list, get, start, stop, update and set-destination (HLD 7.3.4.1), and
//! the cloud's metrics of each live run (sessions and metrics; LLD 15).
//!
//! Changes carry a client token, so they're retried safely; `--dry-run` checks the input with
//! the service's rules and prints the request without sending it. A device on Helios 0.16.0 or
//! later applies a change before the API answers, or refuses it whole (exit 4, every refused
//! setting listed); an older one applies it later. `--wait` then polls GetStream until the stream
//! has reached its runtime state: `live` if its desired state is live, else `stopped` (exit 0).
//! It ends early if the stream fails (1) or a setting is refused (4), and at `--timeout` (5).

use std::io::Read;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use clap::{Args, Subcommand};
use serde_json::{Value, json};

use crate::cli::{device_id, segment};
use crate::client::{Client, Method};
use crate::destination;
use crate::error::Failure;
use crate::output::Output;

/// `heliosctl streams`.
#[derive(Debug, Subcommand)]
pub enum Streams {
    /// A device's streams: desired and reported state.
    List {
        /// A device ID (d-…) or thing name (t-…).
        device: String,
    },
    /// One stream.
    Get {
        /// A device ID (d-…) or thing name (t-…).
        device: String,
        /// The stream's name.
        stream: String,
    },
    /// A stream's metrics sessions, newest first: one per time it went live, kept 28 days.
    ///
    /// From the cloud's store, not the device: it answers while the device is offline.
    Sessions {
        /// A device ID (d-…) or thing name (t-…).
        device: String,
        /// The stream's name.
        stream: String,
    },
    /// A stream's metrics: a session's summary (the latest by default) and, with --windows,
    /// its windows (normally 10 s each, kept 14 days).
    ///
    /// From the cloud's store, not the device: it answers while the device is offline. Exit 3
    /// (`StreamSessionNotFound`) when the stream has no session in the last 28 days.
    Metrics {
        /// A device ID (d-…) or thing name (t-…).
        device: String,
        /// The stream's name.
        stream: String,
        /// The session's ID (from `streams sessions`) [default: the latest].
        #[arg(long, value_name = "ID")]
        session: Option<String>,
        /// Also print the session's windows, in order.
        #[arg(long)]
        windows: bool,
        /// Only the windows after this sequence number (to follow a live session).
        #[arg(long, value_name = "SEQ", requires = "windows")]
        after_seq: Option<u64>,
        /// Merge the windows into buckets of 10s, 1m or 5m (for a long session).
        #[arg(long, value_parser = ["10s", "1m", "5m"], requires = "windows")]
        step: Option<String>,
    },
    /// Start a stream (desired state live).
    Start(Target),
    /// Stop a stream (desired state stopped).
    Stop(Target),
    /// Change a stream's source, profile, bitrate, source ceiling or recording.
    Update {
        /// The stream, and how to make the change.
        #[command(flatten)]
        target: Target,
        /// camera:<video>[,audio=<device>], rtmp:<key>, or test[:<WxH>][@<fps>].
        #[arg(long)]
        source: Option<String>,
        /// The encoding profile's name (--profile is the AWS profile).
        #[arg(long, value_name = "NAME")]
        encoding_profile: Option<String>,
        /// A bitrate override in kbit/s (100–100000), or `default` for the profile's.
        #[arg(long)]
        bitrate: Option<String>,
        /// Adaptive RTMP streams: the ceiling as a percentage of the camera's bitrate (0–400).
        #[arg(long)]
        source_ceiling_percent: Option<u16>,
        /// Record the stream on the device as sent (on) or not (off). Switching restarts the
        /// stream's encoder: a few seconds' gap.
        #[arg(long, value_parser = ["on", "off"])]
        record: Option<String>,
    },
    /// Set where a stream goes: an srt:// or srtla:// URL.
    ///
    /// A URL with an SRT passphrase must come from a file or stdin (--url-file -), never the
    /// command line.
    SetDestination {
        /// The stream, and how to make the change.
        #[command(flatten)]
        target: Target,
        /// The URL, if it has no passphrase.
        #[arg(
            long,
            conflicts_with = "url_file",
            required_unless_present = "url_file"
        )]
        url: Option<String>,
        /// A file holding the URL, or - for stdin.
        #[arg(long)]
        url_file: Option<PathBuf>,
    },
}

/// The stream a change is for, and how to make it.
#[derive(Debug, Args)]
pub struct Target {
    /// A device ID (d-…) or thing name (t-…).
    pub device: String,
    /// The stream's name.
    pub stream: String,
    /// Check the input and print the request without sending it.
    #[arg(long)]
    pub dry_run: bool,
    /// Wait until the stream is live (desired live) or stopped, and the change applied.
    #[arg(long)]
    pub wait: bool,
    /// How long --wait waits, in seconds.
    #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u64).range(1..=3600))]
    pub timeout: u64,
    /// Makes the change safe to retry (default: a new random one).
    #[arg(long)]
    pub client_token: Option<String>,
}

/// How often `--wait` reads the stream.
const POLL: Duration = Duration::from_secs(2);

/// Runs a `streams` command. `client` is `None` only for a dry run of a device ID, which needs
/// no API at all.
///
/// # Errors
///
/// The command's [`Failure`].
pub async fn run(client: Option<&Client>, command: &Streams) -> Result<Output, Failure> {
    let need = || {
        client.ok_or_else(|| Failure::Other("no client for a command that calls the API".into()))
    };
    match command {
        Streams::List { device } => {
            let client = need()?;
            let id = device_id(client, device).await?;
            let path = format!("/v1/control/devices/{}/streams", segment(&id));
            let listed = client.call(Method::Get, &path, &[], None, true).await?;
            Ok(Output::Streams(listed))
        }
        Streams::Get { device, stream } => {
            check_name("stream", stream)?;
            let client = need()?;
            let id = device_id(client, device).await?;
            Ok(Output::Stream(get(client, &id, stream).await?))
        }
        Streams::Sessions { device, stream } => {
            check_name("stream", stream)?;
            let client = need()?;
            let id = device_id(client, device).await?;
            let path = format!("{}/sessions", stream_path(&id, stream));
            let listed = all_pages(client, &path, Vec::new(), "sessions", "100").await?;
            Ok(Output::Sessions(listed))
        }
        Streams::Metrics {
            device,
            stream,
            session,
            windows,
            after_seq,
            step,
        } => {
            check_name("stream", stream)?;
            let mut query = Vec::new();
            if let Some(session) = session {
                check_session(session)?;
                query.push(("sessionId", session.clone()));
            }
            if let Some(after) = after_seq {
                query.push(("afterSeq", after.to_string()));
            }
            if let Some(step) = step {
                query.push(("step", step.clone()));
            }
            let client = need()?;
            let id = device_id(client, device).await?;
            let path = format!("{}/metrics", stream_path(&id, stream));
            let metrics = if *windows {
                query.push(("windows", "true".to_owned()));
                all_pages(client, &path, query, "windows", "500").await?
            } else {
                let query: Vec<(&str, &str)> =
                    query.iter().map(|(k, v)| (*k, v.as_str())).collect();
                client.call(Method::Get, &path, &query, None, true).await?
            };
            Ok(Output::Metrics(metrics))
        }
        Streams::Start(target) => change(client, target, Method::Post, "/start", json!({})).await,
        Streams::Stop(target) => change(client, target, Method::Post, "/stop", json!({})).await,
        Streams::Update {
            target,
            source,
            encoding_profile,
            bitrate,
            source_ceiling_percent,
            record,
        } => {
            let mut body = serde_json::Map::new();
            if let Some(source) = source {
                body.insert("source".into(), parse_source(source)?);
            }
            if let Some(profile) = encoding_profile {
                check_name("profile", profile)?;
                body.insert("profile".into(), json!(profile));
            }
            if let Some(bitrate) = bitrate {
                body.insert("bitrate".into(), parse_bitrate(bitrate)?);
            }
            if let Some(percent) = source_ceiling_percent {
                if *percent > 400 {
                    return Err(Failure::Invalid(
                        "--source-ceiling-percent must be 0 to 400".into(),
                    ));
                }
                body.insert("sourceCeilingPercent".into(), json!(percent));
            }
            if let Some(record) = record {
                body.insert("record".into(), json!(record == "on"));
            }
            if body.is_empty() {
                return Err(Failure::Invalid(
                    "nothing to change: give --source, --encoding-profile, --bitrate, \
                     --source-ceiling-percent or --record"
                        .into(),
                ));
            }
            change(client, target, Method::Patch, "", Value::Object(body)).await
        }
        Streams::SetDestination {
            target,
            url,
            url_file,
        } => {
            let url = match (url, url_file) {
                (Some(url), _) => {
                    if url.contains("passphrase=") {
                        return Err(Failure::Invalid(
                            "a destination with a passphrase must come from --url-file (a file, \
                             or - for stdin), not the command line"
                                .into(),
                        ));
                    }
                    url.clone()
                }
                (None, Some(path)) => read_url(path)?,
                (None, None) => return Err(Failure::Invalid("give --url or --url-file".into())),
            };
            let checked = destination::parse(&url).map_err(|refused| Failure::Api {
                status: 400,
                kind: "InvalidDestination".into(),
                message: refused.message.clone(),
                members: serde_json::Map::from_iter([("part".into(), json!(refused.part))]),
            })?;
            change(
                client,
                target,
                Method::Put,
                "/destination",
                json!({"url": checked.url()}),
            )
            .await
        }
    }
}

/// Reads a URL from a file or stdin (`-`): its first line, trimmed.
fn read_url(path: &PathBuf) -> Result<String, Failure> {
    let mut text = String::new();
    let read = if path.as_os_str() == "-" {
        std::io::stdin().read_to_string(&mut text).map(|_| ())
    } else {
        std::fs::read_to_string(path).map(|found| text = found)
    };
    read.map_err(|error| Failure::Invalid(format!("{}: {error}", path.display())))?;
    let url = text.lines().next().unwrap_or_default().trim().to_owned();
    if url.is_empty() {
        return Err(Failure::Invalid(format!("{}: no URL", path.display())));
    }
    Ok(url)
}

fn stream_path(id: &str, stream: &str) -> String {
    format!(
        "/v1/control/devices/{}/streams/{}",
        segment(id),
        segment(stream)
    )
}

async fn get(client: &Client, id: &str, stream: &str) -> Result<Value, Failure> {
    client
        .call(Method::Get, &stream_path(id, stream), &[], None, true)
        .await
}

/// GET `path` with `query`, following `nextToken`: the first page, with every page's `items`
/// and no `nextToken`.
async fn all_pages(
    client: &Client,
    path: &str,
    query: Vec<(&str, String)>,
    items: &str,
    page_size: &str,
) -> Result<Value, Failure> {
    let mut first: Option<Value> = None;
    let mut gathered = Vec::new();
    let mut token: Option<String> = None;
    loop {
        let mut pairs: Vec<(&str, &str)> = query.iter().map(|(k, v)| (*k, v.as_str())).collect();
        pairs.push(("maxResults", page_size));
        if let Some(token) = &token {
            pairs.push(("nextToken", token));
        }
        let page = client.call(Method::Get, path, &pairs, None, true).await?;
        gathered.extend(page[items].as_array().cloned().unwrap_or_default());
        let next = page["nextToken"]
            .as_str()
            .filter(|next| !next.is_empty())
            .map(str::to_owned);
        first.get_or_insert(page);
        match next {
            Some(next) => token = Some(next),
            None => break,
        }
    }
    let mut document = first.unwrap_or_else(|| json!({}));
    if let Some(map) = document.as_object_mut() {
        map.remove("nextToken");
        map.insert(items.to_owned(), Value::Array(gathered));
    }
    Ok(document)
}

/// A metrics session's ID: a ULID (26 of `0-9A-HJKMNP-TV-Z`).
fn check_session(session: &str) -> Result<(), Failure> {
    let ok = session.len() == 26
        && session.bytes().all(|b| {
            b.is_ascii_digit()
                || (b.is_ascii_uppercase() && !matches!(b, b'I' | b'L' | b'O' | b'U'))
        });
    if ok {
        Ok(())
    } else {
        Err(Failure::Invalid(format!(
            "--session {session:?}: a session ID is 26 characters (a ULID), as `streams sessions` shows"
        )))
    }
}

/// Sends a change (or, with `--dry-run`, prints it), then waits if asked.
async fn change(
    client: Option<&Client>,
    target: &Target,
    method: Method,
    suffix: &str,
    mut body: Value,
) -> Result<Output, Failure> {
    check_name("stream", &target.stream)?;
    let token = match &target.client_token {
        Some(token) => {
            check_token(token)?;
            token.clone()
        }
        None => uuid::Uuid::new_v4().simple().to_string(),
    };
    body["clientToken"] = json!(token);
    let id = match client {
        Some(client) => device_id(client, &target.device).await?,
        None => target.device.clone(),
    };
    let path = format!(
        "/v1/control/devices/{}/streams/{}{suffix}",
        segment(&id),
        segment(&target.stream)
    );
    if target.dry_run {
        return Ok(Output::Json(json!({
            "dryRun": true,
            "request": {"method": method.as_str(), "path": path, "body": body},
        })));
    }
    let client = client
        .ok_or_else(|| Failure::Other("no client for a command that calls the API".into()))?;
    let changed = client.call(method, &path, &[], Some(&body), true).await?;
    if !target.wait {
        return Ok(Output::Stream(changed));
    }
    let before = changed["stream"]["rejected"].clone();
    let deadline = Instant::now() + Duration::from_secs(target.timeout);
    let mut stream = changed;
    loop {
        if let Some(refused) = newly_rejected(&before, &stream["stream"]["rejected"]) {
            return Err(Failure::Refused(format!(
                "the device refused {}: {}",
                refused["setting"].as_str().unwrap_or("the change"),
                refused["reason"].as_str().unwrap_or("no reason given"),
            )));
        }
        let described = &stream["stream"];
        let want = if described["desired"]["state"] == "live" {
            "live"
        } else {
            "stopped"
        };
        let have = described["reported"]["state"].as_str();
        let applied = described["pending"] != true;
        if applied && have == Some(want) {
            return Ok(Output::Stream(stream));
        }
        if applied && want == "live" && have == Some("failed") {
            return Err(Failure::Other(format!(
                "the stream failed: {}",
                described["reported"]["lastError"]
                    .as_str()
                    .unwrap_or("no reason given")
            )));
        }
        if Instant::now() >= deadline {
            let now = match (applied, have) {
                (false, _) => "the device hadn't applied the change yet".to_owned(),
                (true, Some(state)) => format!("it's {state}"),
                (true, None) => "the device hasn't reported it".to_owned(),
            };
            return Err(Failure::TimedOut(format!(
                "the stream wasn't {want} after {} s: {now} (it may still be)",
                target.timeout
            )));
        }
        tokio::time::sleep(POLL.min(deadline.saturating_duration_since(Instant::now()))).await;
        stream = get(client, &id, &target.stream).await?;
    }
}

/// A rejection in `now` that wasn't in `before`.
fn newly_rejected<'a>(before: &Value, now: &'a Value) -> Option<&'a Value> {
    let before = before.as_array().map(Vec::as_slice).unwrap_or_default();
    now.as_array()?
        .iter()
        .find(|rejected| !before.contains(rejected))
}

/// `camera:<video>[,audio=<device>]`, `rtmp:<key>`, `test[:<WxH>][@<fps>]`.
///
/// # Errors
///
/// [`Failure::Invalid`] if it isn't one of those.
pub fn parse_source(text: &str) -> Result<Value, Failure> {
    let invalid = |why: &str| Failure::Invalid(format!("--source {text:?}: {why}"));
    if let Some(rest) = text.strip_prefix("camera:") {
        let (video, audio) = match rest.split_once(",audio=") {
            Some((video, audio)) => (video, Some(audio)),
            None => (rest, None),
        };
        let usb = video.strip_prefix("usb:").is_some_and(|port| {
            let mut parts = port.split(['-', '.']);
            port.contains('-')
                && parts.all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        });
        let ids: Vec<&str> = video.splitn(3, ':').collect();
        let vid_pid = ids.len() == 3
            && ids[..2]
                .iter()
                .all(|id| id.len() == 4 && id.bytes().all(|b| b.is_ascii_hexdigit()))
            && !ids[2].is_empty()
            && !ids[2].chars().any(char::is_whitespace);
        if !(5..=200).contains(&video.len()) || !(usb || vid_pid) {
            return Err(invalid(
                "the video is usb:<port> (usb:1-1.3) or <vid>:<pid>:<serial>",
            ));
        }
        let mut camera = json!({"video": video});
        if let Some(audio) = audio {
            if audio.is_empty() {
                return Err(invalid("audio= needs a device"));
            }
            camera["audio"] = json!(audio);
        }
        return Ok(json!({"camera": camera}));
    }
    if let Some(key) = text.strip_prefix("rtmp:") {
        let ok = key == "ingest"
            || key.strip_prefix("ingest-").is_some_and(|n| {
                (1..=3).contains(&n.len())
                    && !n.starts_with('0')
                    && n.bytes().all(|b| b.is_ascii_digit())
            });
        if !ok {
            return Err(invalid("the RTMP key is ingest or ingest-<n>"));
        }
        return Ok(json!({"rtmp": {"key": key}}));
    }
    if let Some(rest) = text.strip_prefix("test") {
        let rest = rest.strip_prefix(':').unwrap_or(rest);
        let (size, fps) = match rest.split_once('@') {
            Some((size, fps)) => (size, Some(fps)),
            None => (rest, None),
        };
        let mut test = serde_json::Map::new();
        if !size.is_empty() {
            let ok = size.split_once('x').is_some_and(|(w, h)| {
                [w, h]
                    .iter()
                    .all(|n| (2..=4).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
            });
            if !ok {
                return Err(invalid("the size is WIDTHxHEIGHT, such as 1280x720"));
            }
            test.insert("size".into(), json!(size));
        }
        if let Some(fps) = fps {
            let fps: u8 = fps
                .parse()
                .ok()
                .filter(|fps| (1..=120).contains(fps))
                .ok_or_else(|| invalid("fps is 1 to 120"))?;
            test.insert("fps".into(), json!(fps));
        }
        return Ok(json!({"test": test}));
    }
    Err(invalid(
        "it's camera:<video>[,audio=<device>], rtmp:<key> or test[:<WxH>][@<fps>]",
    ))
}

/// A kbit/s figure (100–100000), or `default`.
///
/// # Errors
///
/// [`Failure::Invalid`] if it's neither.
pub fn parse_bitrate(text: &str) -> Result<Value, Failure> {
    if text == "default" {
        return Ok(json!({"profileDefault": {}}));
    }
    text.parse::<u32>()
        .ok()
        .filter(|kbps| (100..=100_000).contains(kbps))
        .map(|kbps| json!({"overrideKbps": kbps}))
        .ok_or_else(|| {
            Failure::Invalid(format!(
                "--bitrate {text:?}: kbit/s from 100 to 100000, or default"
            ))
        })
}

/// A stream or profile name: 1–64 letters, digits, `-` and `_`.
fn check_name(what: &str, name: &str) -> Result<(), Failure> {
    let ok = (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if ok {
        Ok(())
    } else {
        Err(Failure::Invalid(format!(
            "{what} {name:?}: 1 to 64 letters, digits, - and _"
        )))
    }
}

fn check_token(token: &str) -> Result<(), Failure> {
    check_name("client token", token)
}

/// Secrets as `***` (see [`crate::secrets::hide`]); kept for the tests' sake.
#[cfg(test)]
pub fn redact(value: Value) -> Value {
    crate::secrets::hide(value)
}

#[cfg(test)]
mod tests;
