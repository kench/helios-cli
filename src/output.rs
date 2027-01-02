//! What a command prints: the API's JSON with `--json`, a short summary for people otherwise.

use std::fmt::Write;

use serde_json::Value;

/// A command's result.
#[derive(Debug, Clone, PartialEq)]
pub enum Output {
    /// `{"devices": [...]}`.
    Devices(Value),
    /// One device (GetDevice's output).
    Device(Value),
    /// `{"streams": [...]}` (ListStreams).
    Streams(Value),
    /// `{"stream": {...}}`: GetStream, or a change's result.
    Stream(Value),
    /// `{"inputs": [...], "reportedAt"}` (ListInputs).
    Inputs(Value),
    /// `{"profiles": [...]}` (ListProfiles).
    Profiles(Value),
    /// `{"networks": [...], "reportedAt"}` (ListWifiNetworks).
    Wifi(Value),
    /// `{"hotspots": [...], "reportedAt"}` (ListHotspots).
    Hotspots(Value),
    /// GetDeviceLocation's output: `gpsd`, `fix`, `lastFix`, `satellites`, `receivers`...
    Location(Value),
    /// ListDeviceLocations' output, as many pages as asked: `{"locations": [...], "more"}`.
    Locations(Value),
    /// GetDeviceUplinks' output: `{"uplinks": [...], "reportedAt"}`.
    Uplinks(Value),
    /// RebootDevice's or PowerOffDevice's output: `{"action", "at"}`.
    Power(Value),
    /// ListStreamSessions' output, every page: `{"sessions": [...]}`.
    Sessions(Value),
    /// GetStreamMetrics' output: `{"session", "windows"?}`, every page of windows.
    Metrics(Value),
    /// Plain JSON either way (`schema`, `--dry-run`).
    Json(Value),
}

impl Output {
    /// The same output with its secrets as `***` ([`crate::secrets::hide`]).
    #[must_use]
    pub fn hide_secrets(self) -> Self {
        use crate::secrets::hide;
        match self {
            Self::Devices(v) => Self::Devices(hide(v)),
            Self::Device(v) => Self::Device(hide(v)),
            Self::Streams(v) => Self::Streams(hide(v)),
            Self::Stream(v) => Self::Stream(hide(v)),
            Self::Inputs(v) => Self::Inputs(hide(v)),
            Self::Profiles(v) => Self::Profiles(hide(v)),
            Self::Wifi(v) => Self::Wifi(hide(v)),
            Self::Hotspots(v) => Self::Hotspots(hide(v)),
            Self::Location(v) => Self::Location(hide(v)),
            Self::Locations(v) => Self::Locations(hide(v)),
            Self::Uplinks(v) => Self::Uplinks(hide(v)),
            Self::Power(v) => Self::Power(hide(v)),
            Self::Sessions(v) => Self::Sessions(hide(v)),
            Self::Metrics(v) => Self::Metrics(hide(v)),
            Self::Json(v) => Self::Json(hide(v)),
        }
    }

    /// The text to print: one JSON document with `json`, a summary otherwise.
    #[must_use]
    pub fn render(&self, json: bool) -> String {
        match (self, json) {
            (
                Self::Devices(value)
                | Self::Device(value)
                | Self::Streams(value)
                | Self::Stream(value)
                | Self::Inputs(value)
                | Self::Profiles(value)
                | Self::Wifi(value)
                | Self::Hotspots(value)
                | Self::Location(value)
                | Self::Locations(value)
                | Self::Uplinks(value)
                | Self::Power(value)
                | Self::Sessions(value)
                | Self::Metrics(value)
                | Self::Json(value),
                true,
            )
            | (Self::Json(value), false) => {
                serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
            }
            (Self::Devices(value), false) => devices(value),
            (Self::Device(value), false) => device(value),
            (Self::Streams(value), false) => offline(value, streams(value)),
            (Self::Stream(value), false) => offline(value, stream(&value["stream"])),
            (Self::Inputs(value), false) => offline(value, inputs(value)),
            (Self::Profiles(value), false) => offline(value, profiles(value)),
            (Self::Wifi(value), false) => offline(value, wifi(value)),
            (Self::Hotspots(value), false) => offline(value, hotspots(value)),
            (Self::Location(value), false) => offline(value, location(value)),
            (Self::Locations(value), false) => locations(value),
            (Self::Uplinks(value), false) => offline(value, uplinks(value)),
            (Self::Power(value), false) => power(value),
            (Self::Sessions(value), false) => sessions(value),
            (Self::Metrics(value), false) => metrics(value),
        }
    }
}

/// A read served from the device's last report, headed by a line saying the device is offline
/// when the API says so, so an old report isn't taken for a current one.
fn offline(value: &Value, summary: String) -> String {
    if value["connected"] != Value::Bool(false) {
        return summary;
    }
    let mut note = String::from("Device offline");
    if let Some(since) = value["connectionChangedAt"].as_str() {
        let _ = write!(note, " since {since}");
    }
    note.push_str(": this is its last report");
    if let Some(reported) = value["reportedAt"].as_str() {
        let _ = write!(note, ", from {reported}");
    }
    note.push('.');
    if summary.is_empty() {
        note
    } else {
        format!("{note}\n{summary}")
    }
}

fn power(value: &Value) -> String {
    match value["action"].as_str() {
        Some("poweroff") => format!(
            "Powering off at {}. It stays off until someone turns it on by hand.",
            text(&value["at"])
        ),
        Some("reboot") => format!(
            "Restarting at {}. It reconnects when it's back, usually within a couple of minutes.",
            text(&value["at"])
        ),
        _ => serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string()),
    }
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => "-".into(),
        other => other.to_string(),
    }
}

fn devices(value: &Value) -> String {
    let rows: Vec<[String; 6]> = value["devices"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|device| {
            [
                text(&device["deviceId"]),
                text(&device["thingName"]),
                text(&device["role"]),
                text(&device["status"]),
                match device["connected"].as_bool() {
                    Some(true) => "yes".into(),
                    Some(false) => "no".into(),
                    None => "-".into(),
                },
                text(&device["heliosVersion"]),
            ]
        })
        .collect();
    let header = ["DEVICE", "THING", "ROLE", "STATUS", "CONNECTED", "HELIOS"].map(str::to_owned);
    let mut widths = header.clone().map(|cell| cell.len());
    for row in &rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.len());
        }
    }
    let mut out = String::new();
    for row in std::iter::once(&header).chain(&rows) {
        let line: Vec<String> = row
            .iter()
            .zip(widths)
            .map(|(cell, width)| format!("{cell:width$}"))
            .collect();
        let _ = writeln!(out, "{}", line.join("  ").trim_end());
    }
    if rows.is_empty() {
        out.push_str("(no devices)\n");
    }
    out.trim_end().to_owned()
}

/// `{"camera": {"video": "usb:1-1"}}` as `camera usb:1-1`.
fn source(value: &Value) -> String {
    match value.as_object().and_then(|map| map.iter().next()) {
        Some((kind, details)) => {
            let detail = ["video", "key", "size"]
                .iter()
                .find_map(|key| details[*key].as_str())
                .unwrap_or_default();
            format!("{kind} {detail}").trim_end().to_owned()
        }
        None => "-".into(),
    }
}

fn table<const N: usize>(header: [&str; N], rows: &[[String; N]], empty: &str) -> String {
    let header = header.map(str::to_owned);
    let mut widths = header.clone().map(|cell| cell.len());
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.len());
        }
    }
    let mut out = String::new();
    for row in std::iter::once(&header).chain(rows) {
        let line: Vec<String> = row
            .iter()
            .zip(widths)
            .map(|(cell, width)| format!("{cell:width$}"))
            .collect();
        let _ = writeln!(out, "{}", line.join("  ").trim_end());
    }
    if rows.is_empty() {
        let _ = writeln!(out, "({empty})");
    }
    out.trim_end().to_owned()
}

fn rows<const N: usize>(
    value: &Value,
    key: &str,
    row: impl Fn(&Value) -> [String; N],
) -> Vec<[String; N]> {
    value[key]
        .as_array()
        .into_iter()
        .flatten()
        .map(row)
        .collect()
}

fn reported(out: String, value: &Value) -> String {
    match value["reportedAt"].as_str() {
        Some(at) => format!("{out}\n(reported {at})"),
        None => out,
    }
}

fn inputs(value: &Value) -> String {
    let rows = rows(value, "inputs", |input| {
        let (kind, details) = crate::inventory::kind(input);
        let what = details["selector"]
            .as_str()
            .or(details["key"].as_str())
            .unwrap_or_default()
            .to_owned();
        let about = [&details["manufacturer"], &details["product"]]
            .iter()
            .filter_map(|v| v.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let extra = match kind.as_str() {
            "camera" if details["hasAudio"] == true => "has audio".to_owned(),
            "rtmp" => details["publisher"]
                .as_object()
                .map_or("idle", |_| "publishing")
                .to_owned(),
            _ => String::new(),
        };
        [kind, what, text(&details["port"]), about, extra]
    });
    reported(
        table(
            ["KIND", "SELECTOR", "PORT", "DEVICE", "NOTE"],
            &rows,
            "no inputs",
        ),
        value,
    )
}

fn profiles(value: &Value) -> String {
    let rows = rows(value, "profiles", |profile| {
        [
            text(&profile["name"]),
            text(&profile["video"]),
            text(&profile["encoder"]),
            text(&profile["bitrateMode"]),
            text(&profile["bitrateKbps"]),
            format!(
                "{}-{}",
                text(&profile["minBitrateKbps"]),
                text(&profile["maxBitrateKbps"])
            ),
            text(&profile["audio"]),
        ]
    });
    table(
        [
            "PROFILE", "VIDEO", "ENCODER", "MODE", "KBPS", "RANGE", "AUDIO",
        ],
        &rows,
        "no profiles",
    )
}

fn wifi(value: &Value) -> String {
    let rows = rows(value, "networks", |network| {
        [
            text(&network["ssid"]),
            text(&network["security"]),
            if network["hidden"] == true {
                "yes"
            } else {
                "no"
            }
            .into(),
            // *** unless --show-secrets; - when the cloud keeps none for it.
            text(&network["passphrase"]),
        ]
    });
    reported(
        table(
            ["SSID", "SECURITY", "HIDDEN", "PASSPHRASE"],
            &rows,
            "no networks",
        ),
        value,
    )
}

fn hotspots(value: &Value) -> String {
    let rows = rows(value, "hotspots", |hotspot| {
        [
            text(&hotspot["name"]),
            text(&hotspot["vendor"]),
            text(&hotspot["interface"]),
            text(&hotspot["address"]),
            text(&hotspot["operator"]),
            text(&hotspot["technology"]),
            hotspot_signal(hotspot),
        ]
    });
    reported(
        table(
            [
                "NAME",
                "VENDOR",
                "INTERFACE",
                "ADDRESS",
                "OPERATOR",
                "TECH",
                "SIGNAL",
            ],
            &rows,
            "no hotspots",
        ),
        value,
    )
}

/// The SIGNAL cell: the read error when there is one, else the primary RSRP (5G NR if present,
/// otherwise LTE) with a roaming marker, else `-`.
fn hotspot_signal(hotspot: &Value) -> String {
    if let Some(error) = hotspot["error"].as_str() {
        return format!("error: {error}");
    }
    let rsrp = hotspot["nr5g"]["rsrpDbm"]
        .as_i64()
        .or_else(|| hotspot["lte"]["rsrpDbm"].as_i64());
    match rsrp {
        Some(dbm) => {
            let mut cell = format!("{dbm} dBm");
            if hotspot["roaming"] == true {
                cell.push_str(" (roaming)");
            }
            cell
        }
        None => "-".into(),
    }
}

fn streams(value: &Value) -> String {
    let rows: Vec<[String; 7]> = value["streams"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|stream| {
            [
                text(&stream["streamId"]),
                text(&stream["desired"]["state"]),
                text(&stream["reported"]["state"]),
                if stream["pending"] == true {
                    "yes"
                } else {
                    "no"
                }
                .into(),
                source(&stream["reported"]["source"]),
                text(&stream["reported"]["bitrateKbps"]),
                text(&stream["reported"]["recording"]["state"]),
            ]
        })
        .collect();
    let out = table(
        [
            "STREAM",
            "DESIRED",
            "REPORTED",
            "PENDING",
            "SOURCE",
            "KBPS",
            "RECORDING",
        ],
        &rows,
        "no streams",
    );
    match storage(&value["recording"]) {
        Some(storage) => format!("{out}\n\nRecordings: {storage}"),
        None => out,
    }
}

/// The device's recordings storage in one line, if it reports one.
fn storage(value: &Value) -> Option<String> {
    let dir = value["dir"].as_str()?;
    if value["mounted"] != true {
        return Some(format!("{dir} not mounted (not recording)"));
    }
    let mut line = dir.to_owned();
    if let (Some(free), Some(total)) = (value["freeBytes"].as_u64(), value["totalBytes"].as_u64()) {
        let _ = write!(line, ", {} free of {}", gigabytes(free), gigabytes(total));
    }
    if let Some(segments) = value["segments"].as_u64() {
        let _ = write!(line, ", {segments} segments");
    }
    if let Some(oldest) = value["oldest"].as_str() {
        let _ = write!(line, " since {oldest}");
    }
    if value["full"] == true {
        line.push_str(", FULL");
    }
    if let Some(error) = value["lastError"].as_str() {
        let _ = write!(line, " ({error})");
    }
    Some(line)
}

#[allow(clippy::cast_precision_loss)] // bytes to a rounded figure for people
fn gigabytes(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9)
}

fn stream(stream: &Value) -> String {
    let (desired, reported) = (&stream["desired"], &stream["reported"]);
    let mut out = String::new();
    let mut line = |label: &str, value: String| {
        let _ = writeln!(out, "{label:12} {value}");
    };
    line("Stream", text(&stream["streamId"]));
    line(
        "State",
        format!(
            "{} (desired {})",
            text(&reported["state"]),
            text(&desired["state"])
        ),
    );
    line(
        "Pending",
        if stream["pending"] == true {
            "yes"
        } else {
            "no"
        }
        .into(),
    );
    line("Source", source(&reported["source"]));
    line("Profile", text(&reported["profile"]));
    line("Destination", text(&reported["destination"]));
    line(
        "Bitrate",
        format!("{} kbit/s", text(&reported["bitrateKbps"])),
    );
    let recording = &reported["recording"];
    if recording.is_object() || desired["record"].is_boolean() {
        let mut about = text(&recording["state"]);
        if let Some(want) = desired["record"].as_bool() {
            let _ = write!(about, " (desired {})", if want { "on" } else { "off" });
        }
        if let Some(since) = recording["since"].as_str() {
            let _ = write!(about, " since {since}");
        }
        if let Some(files) = recording["files"].as_str() {
            let _ = write!(about, ", files {files}");
        }
        if let Some(segment) = recording["segment"].as_str() {
            let _ = write!(about, ", newest {segment}");
        }
        if let Some(error) = recording["lastError"].as_str() {
            let _ = write!(about, " ({error})");
        }
        line("Recording", about);
    }
    if let Some(error) = reported["lastError"].as_str() {
        line("Last error", error.to_owned());
    }
    for rejected in stream["rejected"].as_array().into_iter().flatten() {
        line(
            "Rejected",
            format!(
                "{}: {} ({})",
                text(&rejected["setting"]),
                text(&rejected["reason"]),
                text(&rejected["at"])
            ),
        );
    }
    out.trim_end().to_owned()
}

/// A figure as people read it: whole numbers without decimals, others to one place.
fn number(value: &Value) -> String {
    match value {
        Value::Number(n) if n.is_f64() => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{f:.0}"),
            Some(f) => format!("{f:.1}"),
            None => n.to_string(),
        },
        other => text(other),
    }
}

/// `{"avg", "max"}` (or with `min`) as `min/avg/max`, `-` when absent.
fn range(value: &Value) -> String {
    if !value.is_object() {
        return "-".into();
    }
    ["min", "avg", "max"]
        .iter()
        .filter(|key| !value[**key].is_null())
        .map(|key| number(&value[*key]))
        .collect::<Vec<_>>()
        .join("/")
}

/// Seconds as `1h02m03s`, `2m03s` or `3s`.
fn duration(value: &Value) -> String {
    let Some(seconds) = value.as_u64() else {
        return text(value);
    };
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}h{m:02}m{s:02}s")
    } else if m > 0 {
        format!("{m}m{s:02}s")
    } else {
        format!("{s}s")
    }
}

#[allow(clippy::cast_precision_loss)] // bytes to a rounded figure for people
fn megabytes(value: &Value) -> String {
    value.as_u64().map_or_else(
        || "-".into(),
        |bytes| format!("{:.1} MB", bytes as f64 / 1e6),
    )
}

fn sessions(value: &Value) -> String {
    let rows = rows(value, "sessions", |session| {
        [
            text(&session["sessionId"]),
            text(&session["startedAt"]),
            text(&session["endedAt"]),
            text(&session["outputId"]),
            duration(&session["liveSeconds"]),
            text(&session["windowsReceived"]),
            text(&session["windowsMissing"]),
            range(&session["encoderBitrateKbps"]),
        ]
    });
    table(
        [
            "SESSION", "STARTED", "ENDED", "OUTPUT", "LIVE", "WINDOWS", "MISSING", "KBPS",
        ],
        &rows,
        "no sessions in the last 28 days",
    )
}

fn metrics(value: &Value) -> String {
    let session = &value["session"];
    let mut out = String::new();
    let mut line = |label: &str, value: String| {
        let _ = writeln!(out, "{label:12} {value}");
    };
    line(
        "Session",
        match session["endedAt"].as_str() {
            Some(ended) => format!("{} (ended {ended})", text(&session["sessionId"])),
            None => format!("{} (no final window yet)", text(&session["sessionId"])),
        },
    );
    let mut stream = text(&session["streamId"]);
    if let Some(output) = session["outputId"].as_str() {
        let _ = write!(stream, ", output {output}");
        if let Some(transport) = session["transport"].as_str() {
            let _ = write!(stream, " ({transport})");
        }
    }
    line("Stream", stream);
    line("Started", text(&session["startedAt"]));
    line("Last window", text(&session["lastWindowAt"]));
    let mut windows = format!(
        "{} received, {} missing",
        text(&session["windowsReceived"]),
        text(&session["windowsMissing"])
    );
    if session["windowsAvailable"] == false {
        windows.push_str(" (expired: summary only)");
    }
    line("Windows", windows);
    line("Live", duration(&session["liveSeconds"]));
    if session["encoderBitrateKbps"].is_object() {
        line(
            "Bitrate",
            format!(
                "{} avg, {} max kbit/s",
                number(&session["encoderBitrateKbps"]["avg"]),
                number(&session["encoderBitrateKbps"]["max"])
            ),
        );
    }
    if !session["droppedFrames"].is_null() {
        line(
            "Dropped",
            format!("{} frames", text(&session["droppedFrames"])),
        );
    }
    if !session["maxLinkRttMs"].is_null() {
        line(
            "Link RTT",
            format!("{} ms max", number(&session["maxLinkRttMs"])),
        );
    }
    if !session["totalNaks"].is_null() {
        line("NAKs", text(&session["totalNaks"]));
    }
    if !session["degradedLinkSeconds"].is_null() {
        line("Fewer links", duration(&session["degradedLinkSeconds"]));
    }
    if let Some(states) = session["stateSeconds"]
        .as_object()
        .filter(|s| !s.is_empty())
    {
        let each: Vec<String> = states
            .iter()
            .map(|(state, seconds)| format!("{state} {}", duration(seconds)))
            .collect();
        line("States", each.join(", "));
    }
    let links = rows(session, "links", |link| {
        [
            text(&link["interface"]),
            text(&link["kind"]),
            duration(&link["connectedSeconds"]),
            duration(&link["weakSeconds"]),
            range(&link["rttMs"]),
            range(&link["bitrateKbps"]),
            text(&link["naks"]),
            megabytes(&link["txBytes"]),
        ]
    });
    let mut out = format!(
        "{}\n\n{}",
        out.trim_end(),
        table(
            [
                "LINK",
                "KIND",
                "CONNECTED",
                "WEAK",
                "RTT MS AVG/MAX",
                "KBPS AVG/MAX",
                "NAKS",
                "SENT",
            ],
            &links,
            "no links",
        )
    );
    if value["windows"].is_array() {
        let windows = rows(value, "windows", window);
        let _ = write!(
            out,
            "\n\n{}",
            table(
                [
                    "SEQ",
                    "START",
                    "WINDOWS",
                    "STATE",
                    "KBPS MIN/AVG/MAX",
                    "FPS AVG",
                    "LINKS",
                    "RTT MS MAX",
                    "NAKS",
                    "DROPPED",
                ],
                &windows,
                "no windows: expired, or none after --after-seq",
            )
        );
    }
    out
}

/// One window (or bucket) as a row: the highest RTT and the NAKs across its links.
fn window(window: &Value) -> [String; 10] {
    let links = window["links"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let rtt = links
        .iter()
        .filter_map(|link| link["rttMs"]["max"].as_f64())
        .reduce(f64::max);
    let naks: u64 = links.iter().filter_map(|link| link["naks"].as_u64()).sum();
    let active = &window["activeLinks"];
    let count = match (active["min"].as_u64(), active["max"].as_u64()) {
        (Some(min), Some(max)) if min == max => min.to_string(),
        (Some(min), Some(max)) => format!("{min}-{max}"),
        _ => "-".into(),
    };
    let count = match window["totalLinks"].as_u64() {
        Some(total) => format!("{count}/{total}"),
        None => count,
    };
    [
        text(&window["seq"]),
        text(&window["start"]),
        text(&window["windows"]),
        if window["final"] == true {
            format!("{} (final)", text(&window["state"]))
        } else {
            text(&window["state"])
        },
        range(&window["encoder"]["bitrateKbps"]),
        number(&window["encoder"]["fps"]["avg"]),
        count,
        rtt.map_or_else(|| "-".into(), |rtt| number(&Value::from(rtt))),
        if links.is_empty() {
            "-".into()
        } else {
            naks.to_string()
        },
        text(&window["encoder"]["dropFrames"]),
    ]
}

fn location(value: &Value) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "{:10} {}", "gpsd", text(&value["gpsd"]));
    let fix = &value["fix"];
    if fix["mode"] == "none" || fix["mode"].is_null() {
        let _ = writeln!(out, "{:10} none since {}", "Fix", text(&value["since"]));
        if value["lastFix"].is_object() {
            fix_lines(&mut out, "Last fix", &value["lastFix"]);
        }
    } else {
        fix_lines(&mut out, "Fix", fix);
    }
    let network = &value["networkLocation"];
    if network.is_object() {
        let line = if network["result"] == "found" {
            format!(
                "{}, {} (±{} m), from {} access points and {} beacons, scanned {}",
                text(&network["latitude"]),
                text(&network["longitude"]),
                text(&network["accuracyM"]),
                text(&network["wifiAccessPoints"]),
                text(&network["bluetoothBeacons"]),
                text(&network["scannedAt"])
            )
        } else {
            format!(
                "not found ({} access points, {} beacons), scanned {}",
                text(&network["wifiAccessPoints"]),
                text(&network["bluetoothBeacons"]),
                text(&network["scannedAt"])
            )
        };
        let _ = writeln!(out, "{:10} {line}", "Network");
    }
    let satellites = &value["satellites"];
    if satellites.is_object() {
        let mut line = format!(
            "{} used of {} visible",
            text(&satellites["used"]),
            text(&satellites["visible"])
        );
        if let Some(hdop) = satellites["hdop"].as_f64() {
            let _ = write!(line, ", HDOP {hdop}");
        }
        let _ = writeln!(out, "{:10} {line}", "Satellites");
    }
    let receivers: Vec<String> = value["receivers"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|receiver| {
            let mut about: Vec<String> = Vec::new();
            if let Some(driver) = receiver["driver"].as_str() {
                about.push(driver.to_owned());
            }
            if let Some(port) = receiver["usbPort"].as_str() {
                about.push(format!("USB {port}"));
            }
            if about.is_empty() {
                text(&receiver["path"])
            } else {
                format!("{} ({})", text(&receiver["path"]), about.join(", "))
            }
        })
        .collect();
    let _ = writeln!(
        out,
        "{:10} {}",
        "Receivers",
        if receivers.is_empty() {
            "none".to_owned()
        } else {
            receivers.join("; ")
        }
    );
    let configured = &value["configuredReceiver"];
    if configured["added"] == false {
        let _ = writeln!(
            out,
            "{:10} {} not open in gpsd: {}",
            "Configured",
            text(&configured["path"]),
            text(&configured["error"])
        );
    }
    reported(out.trim_end().to_owned(), value)
}

/// A fix's lines: mode and time, then the position, altitude and motion it has.
fn fix_lines(out: &mut String, label: &str, fix: &Value) {
    let quality = fix["quality"]
        .as_str()
        .map(|quality| format!(", {quality}"))
        .unwrap_or_default();
    let _ = writeln!(
        out,
        "{label:10} {}{quality} at {}",
        text(&fix["mode"]),
        text(&fix["time"])
    );
    if let (Some(latitude), Some(longitude)) = (fix["latitude"].as_f64(), fix["longitude"].as_f64())
    {
        let mut line = format!("{latitude}, {longitude}");
        if let Some(error) = fix["horizontalErrorM"].as_f64() {
            let _ = write!(line, " (±{error} m)");
        }
        let _ = writeln!(out, "{:10} {line}", "Position");
    }
    if let Some(altitude) = fix["altitudeM"].as_f64() {
        let _ = writeln!(out, "{:10} {altitude} m", "Altitude");
    }
    if let Some(speed) = fix["speedMps"].as_f64() {
        let mut line = format!("{speed} m/s");
        if let Some(track) = fix["trackDeg"].as_f64() {
            let _ = write!(line, ", track {track}°");
        }
        let _ = writeln!(out, "{:10} {line}", "Speed");
    }
}

fn locations(value: &Value) -> String {
    let rows = rows(value, "locations", |record| {
        let fix = &record["fix"];
        let error = fix["horizontalErrorM"]
            .as_f64()
            .map(|m| format!("±{m} m"))
            .unwrap_or_default();
        [
            text(&fix["time"]),
            record["source"].as_str().unwrap_or("gps").to_owned(),
            text(&fix["mode"]),
            fix["quality"].as_str().unwrap_or("").to_owned(),
            format!("{}, {}", text(&fix["latitude"]), text(&fix["longitude"])),
            error,
        ]
    });
    let mut out = table(
        ["TIME", "SOURCE", "MODE", "QUALITY", "POSITION", "ERROR"],
        &rows,
        "no positions in that time",
    );
    if value["more"] == true {
        out.push_str("\n(more: give a larger --limit, or an earlier --end)");
    }
    out
}

fn uplinks(value: &Value) -> String {
    let rows = rows(value, "uplinks", |uplink| {
        let ipv4: Vec<&str> = uplink["ipv4"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let mut kind = text(&uplink["kind"]);
        if let Some(ssid) = uplink["wifi"]["ssid"].as_str() {
            let _ = write!(kind, " ({ssid})");
        }
        [
            text(&uplink["interface"]),
            kind,
            text(&uplink["operState"]),
            if ipv4.is_empty() {
                "-".into()
            } else {
                ipv4.join(" ")
            },
            text(&uplink["defaultRouteMetric"]),
            public_address(uplink),
            bonding(uplink),
        ]
    });
    reported(
        table(
            [
                "INTERFACE",
                "KIND",
                "STATE",
                "IPV4",
                "METRIC",
                "PUBLIC IPV4",
                "BONDING",
            ],
            &rows,
            "no interfaces",
        ),
        value,
    )
}

/// The PUBLIC IPV4 cell: the address only when the API returned it, then whether it's shared.
fn public_address(uplink: &Value) -> String {
    let check = &uplink["publicIpv4"];
    if !check.is_object() {
        return if uplink["sourceRouted"] == true {
            "not checked yet".into()
        } else {
            "-".into()
        };
    }
    let shares: Vec<&str> = check["sharesPublicAddressWith"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut cell = check["address"].as_str().unwrap_or_default().to_owned();
    let about = if let Some(error) = check["error"].as_str() {
        format!("failing: {error}")
    } else if shares.is_empty() {
        "own".to_owned()
    } else {
        format!("shared with {}", shares.join(", "))
    };
    if cell.is_empty() {
        cell = about;
    } else {
        let _ = write!(cell, " ({about})");
    }
    cell
}

/// The BONDING cell: each running bond's use of the uplink.
fn bonding(uplink: &Value) -> String {
    let entries: Vec<String> = uplink["bonding"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            let mut cell = format!("{}: {}", text(&entry["output"]), text(&entry["state"]));
            if let Some(with) = entry["sharesPublicAddressWith"].as_str() {
                let _ = write!(cell, " behind {with}");
            }
            cell
        })
        .collect();
    if entries.is_empty() {
        "-".into()
    } else {
        entries.join("; ")
    }
}

fn device(value: &Value) -> String {
    let device = &value["device"];
    let mut out = String::new();
    for (label, key) in [
        ("Device", "deviceId"),
        ("Thing", "thingName"),
        ("Role", "role"),
        ("Status", "status"),
        ("Connected", "connected"),
        ("Helios", "heliosVersion"),
    ] {
        let _ = writeln!(out, "{label:10} {}", text(&device[key]));
    }
    if let Some(modules) = value["modules"].as_object() {
        let list: Vec<String> = modules
            .iter()
            .map(|(name, state)| format!("{name} {}", text(state)))
            .collect();
        let _ = writeln!(out, "{:10} {}", "Modules", list.join(", "));
    }
    if let Some(dsm) = synology(&value["synology"]) {
        let _ = writeln!(out, "{:10} {dsm}", "DSM");
    }
    out.trim_end().to_owned()
}

/// A Synology NAS's DSM and model (GetDevice's `synology`), for example
/// `7.2.2-72806 Update 11 (DS220+, geminilake)`; `None` for other devices.
fn synology(value: &Value) -> Option<String> {
    let mut dsm = value["dsmVersion"].as_str()?.to_owned();
    if let Some(build) = value["dsmBuild"].as_u64() {
        dsm.push_str(&format!("-{build}"));
    }
    if let Some(update) = value["dsmUpdate"].as_u64().filter(|&update| update > 0) {
        dsm.push_str(&format!(" Update {update}"));
    }
    let about: Vec<&str> = ["model", "platform"]
        .iter()
        .filter_map(|key| value[*key].as_str())
        .collect();
    if !about.is_empty() {
        dsm.push_str(&format!(" ({})", about.join(", ")));
    }
    Some(dsm)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn hotspots_summary_shows_signal_roaming_and_errors() {
        let value = json!({"hotspots": [
            {"name": "home", "vendor": "glinet", "interface": "eth1", "address": "192.168.8.1",
             "operator": "Example", "technology": "5G", "roaming": false,
             "nr5g": {"rsrpDbm": -99}, "lte": {"rsrpDbm": -110}},
            {"name": "van", "vendor": "fujisoft", "interface": "eth2", "address": "192.168.100.1",
             "operator": "Example", "technology": "LTE", "roaming": true, "lte": {"rsrpDbm": -95}},
            {"name": "garage", "vendor": "netgear", "interface": "eth3",
             "error": "interface eth3 is not present"},
        ], "reportedAt": "2026-12-20T01:17:56Z"});
        let out = Output::Hotspots(value).render(false);
        assert!(out.contains("home") && out.contains("glinet"), "{out}");
        // 5G RSRP is preferred over LTE; no roaming marker when not roaming.
        assert!(
            out.contains("-99 dBm") && !out.contains("-110 dBm"),
            "{out}"
        );
        // LTE RSRP with a roaming marker.
        assert!(out.contains("-95 dBm (roaming)"), "{out}");
        // The read error is shown, and a hotspot without a reading is just "-".
        assert!(
            out.contains("error: interface eth3 is not present"),
            "{out}"
        );
        assert!(out.contains("(reported 2026-12-20T01:17:56Z)"), "{out}");

        // Empty, and --json is the document as it is.
        assert!(
            Output::Hotspots(json!({"hotspots": []}))
                .render(false)
                .contains("no hotspots")
        );
        assert!(
            Output::Hotspots(json!({"hotspots": []}))
                .render(true)
                .contains("hotspots")
        );
    }

    #[test]
    fn says_when_a_report_is_from_an_offline_device() {
        let offline = Output::Profiles(json!({
            "connected": false,
            "connectionChangedAt": "2026-12-20T01:17:56Z",
            "profiles": [],
        }))
        .render(false);
        assert!(
            offline.starts_with(
                "Device offline since 2026-12-20T01:17:56Z: this is its last report.\n"
            ),
            "{offline}"
        );

        let location = Output::Location(json!({
            "connected": false,
            "gpsd": "connected",
            "receivers": [],
            "fix": {"mode": "none"},
            "since": "2026-11-22T20:10:02Z",
            "reportedAt": "2026-11-22T20:15:30Z",
        }))
        .render(false);
        assert!(
            location.starts_with(
                "Device offline: this is its last report, from 2026-11-22T20:15:30Z.\ngpsd"
            ),
            "{location}"
        );

        let networks = json!({"connected": false, "networks": []});
        assert_eq!(
            Output::Wifi(networks.clone()).render(false),
            format!(
                "Device offline: this is its last report.\n{}",
                wifi(&networks)
            )
        );

        // Connected, or not known: no note. And --json is the API's document as it is.
        let connected = json!({"connected": true, "profiles": []});
        assert!(
            !Output::Profiles(connected)
                .render(false)
                .contains("offline")
        );
        let unknown = json!({"profiles": []});
        assert!(!Output::Profiles(unknown).render(false).contains("offline"));
        assert!(
            !Output::Location(json!({"connected": false}))
                .render(true)
                .contains("offline")
        );
    }

    #[test]
    fn summarizes_a_location() {
        // Made-up coordinates.
        let current = Output::Location(json!({
            "gpsd": "connected",
            "receivers": [{"path": "/dev/ttyACM0", "driver": "NMEA0183", "usbPort": "3-1.2"}],
            "fix": {"mode": "3d", "time": "2026-11-22T20:15:30Z", "latitude": 12.345678,
                    "longitude": -98.765432, "altitudeM": 41.5, "speedMps": 0.12,
                    "trackDeg": 270.0, "horizontalErrorM": 4.2},
            "satellites": {"used": 9, "visible": 14, "hdop": 0.9},
            "since": "2026-11-22T20:10:02Z",
            "configuredReceiver": {"path": "/dev/ttyACM0", "added": true},
            "reportedAt": "2026-11-22T20:15:30Z",
        }))
        .render(false);
        assert_eq!(
            current,
            "gpsd       connected\n\
             Fix        3d at 2026-11-22T20:15:30Z\n\
             Position   12.345678, -98.765432 (±4.2 m)\n\
             Altitude   41.5 m\n\
             Speed      0.12 m/s, track 270°\n\
             Satellites 9 used of 14 visible, HDOP 0.9\n\
             Receivers  /dev/ttyACM0 (NMEA0183, USB 3-1.2)\n\
             (reported 2026-11-22T20:15:30Z)"
        );
        let lost = Output::Location(json!({
            "gpsd": "unavailable",
            "receivers": [{"path": "/dev/ttyUSB0"}],
            "fix": {"mode": "none"},
            "lastFix": {"mode": "2d", "time": "2026-11-22T19:00:00Z", "latitude": 12.3,
                        "longitude": -98.7},
            "since": "2026-11-22T19:00:05Z",
            "configuredReceiver": {"path": "/dev/ttyACM0", "added": false, "error": "gpsd: ERROR"},
        }))
        .render(false);
        assert_eq!(
            lost,
            "gpsd       unavailable\n\
             Fix        none since 2026-11-22T19:00:05Z\n\
             Last fix   2d at 2026-11-22T19:00:00Z\n\
             Position   12.3, -98.7\n\
             Receivers  /dev/ttyUSB0\n\
             Configured /dev/ttyACM0 not open in gpsd: gpsd: ERROR"
        );
        let nothing = Output::Location(json!({"gpsd": "connected", "fix": {"mode": "none"},
                                              "receivers": [], "since": "2026-11-22T19:00:05Z"}))
        .render(false);
        assert!(nothing.ends_with("Receivers  none"), "{nothing}");
        let json = Output::Location(json!({"fix": {"mode": "none"}})).render(true);
        assert!(json.contains("\"mode\": \"none\""), "{json}");
    }

    #[test]
    fn summarizes_uplinks() {
        // Documentation addresses.
        let value = json!({
            "uplinks": [
                {"interface": "enP3p49s0", "kind": "ethernet", "operState": "down",
                 "ipv4": [], "sourceRouted": false, "bonding": []},
                {"interface": "enP4p65s0", "kind": "ethernet", "operState": "up",
                 "ipv4": ["192.168.5.31/24"], "defaultRouteMetric": 100, "sourceRouted": true,
                 "publicIpv4": {"sharesPublicAddressWith": ["wlP2p33s0"],
                                "checkedAt": "2026-11-23T16:12:00Z"},
                 "bonding": [{"output": "bond", "state": "bonded"}]},
                {"interface": "usb0", "kind": "ethernet", "operState": "up",
                 "ipv4": ["172.20.10.2/28"], "defaultRouteMetric": 700, "sourceRouted": true,
                 "bonding": []},
                {"interface": "wlP2p33s0", "kind": "wifi", "operState": "up",
                 "ipv4": ["192.168.5.12/24"], "defaultRouteMetric": 600, "sourceRouted": true,
                 "wifi": {"ssid": "Bench", "signalDbm": -38},
                 "publicIpv4": {"sharesPublicAddressWith": ["enP4p65s0"]},
                 "bonding": [{"output": "bond", "state": "standby",
                              "sharesPublicAddressWith": "enP4p65s0"}]},
                {"interface": "wwan0", "kind": "cellular", "operState": "up",
                 "ipv4": ["10.64.12.9/30"], "defaultRouteMetric": 800, "sourceRouted": true,
                 "publicIpv4": {"sharesPublicAddressWith": [], "error": "timeout"},
                 "bonding": [{"output": "bond", "state": "bonded"}]},
            ],
            "reportedAt": "2026-11-23T16:12:10Z",
        });
        assert_eq!(
            Output::Uplinks(value).render(false),
            "INTERFACE  KIND          STATE  IPV4             METRIC  PUBLIC IPV4            BONDING\n\
             enP3p49s0  ethernet      down   -                -       -                      -\n\
             enP4p65s0  ethernet      up     192.168.5.31/24  100     shared with wlP2p33s0  bond: bonded\n\
             usb0       ethernet      up     172.20.10.2/28   700     not checked yet        -\n\
             wlP2p33s0  wifi (Bench)  up     192.168.5.12/24  600     shared with enP4p65s0  bond: standby behind enP4p65s0\n\
             wwan0      cellular      up     10.64.12.9/30    800     failing: timeout       bond: bonded\n\
             (reported 2026-11-23T16:12:10Z)"
        );
        let shown = Output::Uplinks(json!({"uplinks": [
            {"interface": "eth0", "kind": "ethernet", "operState": "up", "ipv4": [],
             "sourceRouted": true, "bonding": [],
             "publicIpv4": {"address": "203.0.113.7", "sharesPublicAddressWith": []}}]}))
        .render(false);
        assert!(shown.contains("203.0.113.7 (own)"), "{shown}");
        assert!(
            Output::Uplinks(json!({"uplinks": []}))
                .render(false)
                .ends_with("(no interfaces)")
        );
    }

    #[test]
    fn summarizes_sessions_and_metrics() {
        let session = json!({
            "sessionId": "01MB0000000000000000000000", "streamId": "pocket",
            "outputId": "kenley", "transport": "srtla",
            "startedAt": "2026-12-28T20:00:00Z", "lastWindowAt": "2026-12-28T21:00:10Z",
            "windowsReceived": 359, "windowsMissing": 2, "windowsAvailable": true,
            "liveSeconds": 3725, "encoderBitrateKbps": {"avg": 6010.4, "max": 6400.0},
            "droppedFrames": 3, "maxLinkRttMs": 120.0, "totalNaks": 7,
            "degradedLinkSeconds": 10, "stateSeconds": {"up": 3715, "degraded": 10},
            "links": [{"interface": "wlan0", "kind": "wifi", "connectedSeconds": 3725,
                       "weakSeconds": 0, "rttMs": {"avg": 45.0, "max": 120.0},
                       "bitrateKbps": {"avg": 3000.0, "max": 3600.0}, "naks": 7,
                       "txBytes": 1_396_875_000_u64}],
        });
        let summary = Output::Metrics(json!({"session": session})).render(false);
        assert_eq!(
            summary,
            "Session      01MB0000000000000000000000 (no final window yet)\n\
             Stream       pocket, output kenley (srtla)\n\
             Started      2026-12-28T20:00:00Z\n\
             Last window  2026-12-28T21:00:10Z\n\
             Windows      359 received, 2 missing\n\
             Live         1h02m05s\n\
             Bitrate      6010.4 avg, 6400 max kbit/s\n\
             Dropped      3 frames\n\
             Link RTT     120 ms max\n\
             NAKs         7\n\
             Fewer links  10s\n\
             States       degraded 10s, up 1h01m55s\n\
             \n\
             LINK   KIND  CONNECTED  WEAK  RTT MS AVG/MAX  KBPS AVG/MAX  NAKS  SENT\n\
             wlan0  wifi  1h02m05s   0s    45/120          3000/3600     7     1396.9 MB"
        );
        let with_windows = Output::Metrics(json!({
            "session": {"sessionId": "01MB0000000000000000000000", "streamId": "pocket",
                        "endedAt": "2026-12-28T21:00:10Z", "windowsAvailable": false,
                        "windowsReceived": 1, "windowsMissing": 0, "links": []},
            "windows": [
                {"seq": 0, "windows": 6, "start": "2026-12-28T20:00:00Z", "state": "up",
                 "encoder": {"kind": "ffmpeg", "bitrateKbps": {"min": 5800.0, "avg": 6010.0,
                             "max": 6400.0}, "fps": {"min": 29.8, "avg": 29.95, "max": 30.1},
                             "dropFrames": 0},
                 "activeLinks": {"min": 1, "max": 2}, "totalLinks": 2,
                 "links": [{"interface": "wlan0", "rttMs": {"max": 80.0}, "naks": 2},
                           {"interface": "usb0", "rttMs": {"max": 120.5}, "naks": 1}]},
                {"seq": 6, "windows": 1, "start": "2026-12-28T20:01:00Z", "state": "down",
                 "final": true, "links": []},
            ],
        }))
        .render(false);
        assert!(
            with_windows.starts_with(
                "Session      01MB0000000000000000000000 (ended 2026-12-28T21:00:10Z)\n"
            )
        );
        assert!(
            with_windows.contains("Windows      1 received, 0 missing (expired: summary only)"),
            "{with_windows}"
        );
        let lines: Vec<&str> = with_windows.lines().collect();
        assert_eq!(
            lines[lines.len() - 3..],
            [
                "SEQ  START                 WINDOWS  STATE         KBPS MIN/AVG/MAX  FPS AVG  LINKS  RTT MS MAX  NAKS  DROPPED",
                "0    2026-12-28T20:00:00Z  6        up            5800/6010/6400    29.9     1-2/2  120.5       3     0",
                "6    2026-12-28T20:01:00Z  1        down (final)  -                 -        -      -           -     -",
            ],
            "{with_windows}"
        );
        let none = Output::Metrics(json!({"session": {"links": []}, "windows": []})).render(false);
        assert!(
            none.ends_with("(no windows: expired, or none after --after-seq)"),
            "{none}"
        );

        let sessions = Output::Sessions(json!({"sessions": [session]})).render(false);
        assert_eq!(
            sessions,
            "SESSION                     STARTED               ENDED  OUTPUT  LIVE      WINDOWS  MISSING  KBPS\n\
             01MB0000000000000000000000  2026-12-28T20:00:00Z  -      kenley  1h02m05s  359      2        6010.4/6400"
        );
        assert!(
            Output::Sessions(json!({"sessions": []}))
                .render(false)
                .ends_with("(no sessions in the last 28 days)")
        );
        let json = Output::Sessions(json!({"sessions": []})).render(true);
        assert_eq!(
            serde_json::from_str::<Value>(&json).unwrap(),
            json!({"sessions": []})
        );
    }

    #[test]
    fn json_is_the_api_response() {
        let value = json!({"devices": [{"deviceId": "d-1"}]});
        let rendered = Output::Devices(value.clone()).render(true);
        assert_eq!(serde_json::from_str::<Value>(&rendered).unwrap(), value);
        assert_eq!(
            serde_json::from_str::<Value>(&Output::Json(json!({"a": 1})).render(false)).unwrap(),
            json!({"a": 1})
        );
    }

    #[test]
    fn people_get_a_table() {
        let value = json!({"devices": [
            {"deviceId": "d-01M80KB9C9", "thingName": "t-01M80KAX04", "role": "transcoder",
             "status": "active", "connected": true, "heliosVersion": "0.6.0"},
            {"deviceId": "d-2", "thingName": "t-2", "role": "scanner", "status": "active"},
        ]});
        let table = Output::Devices(value).render(false);
        let lines: Vec<&str> = table.lines().collect();
        assert!(lines[0].starts_with("DEVICE"), "{table}");
        assert!(
            lines[1].contains("t-01M80KAX04")
                && lines[1].contains("yes")
                && lines[1].contains("0.6.0")
        );
        assert!(lines[2].contains("scanner") && lines[2].ends_with('-'));
        let none = Output::Devices(json!({"devices": [
            {"deviceId": "d-3", "connected": false},
        ]}))
        .render(false);
        assert!(none.contains("no"), "{none}");
        assert!(
            Output::Devices(json!({"devices": []}))
                .render(false)
                .contains("(no devices)")
        );
    }

    #[test]
    fn people_get_stream_tables_and_summaries() {
        let stream = json!({
            "streamId": "main", "pending": true,
            "desired": {"state": "live"},
            "reported": {"state": "starting", "source": {"camera": {"video": "usb:1-1"}},
                         "profile": "hd", "destination": "srt://h:1", "bitrateKbps": 4500,
                         "lastError": "no signal",
                         "recording": {"state": "recording", "since": "2026-11-26T10:15:00Z",
                                       "files": "main/20261126T101500Z-*.ts",
                                       "segment": "20261126T101500Z-00003.ts"}},
            "rejected": [{"setting": "source", "reason": "busy", "at": "2026-11-22T00:00:00Z"}],
        });
        let table = Output::Streams(json!({
            "streams": [stream, {"streamId": "b"}],
            "recording": {"dir": "/rec", "mounted": true, "full": true, "totalBytes": 125_371_473_920_u64,
                          "freeBytes": 118_000_000_000_u64, "segments": 4,
                          "oldest": "2026-11-26T10:25:00Z", "lastError": "slow"},
        }))
        .render(false);
        assert!(
            table.ends_with(
                "Recordings: /rec, 118.0 GB free of 125.4 GB, 4 segments since \
                 2026-11-26T10:25:00Z, FULL (slow)"
            ),
            "{table}"
        );
        assert!(
            table
                .lines()
                .nth(1)
                .is_some_and(|l| l.ends_with("recording")),
            "{table}"
        );
        let unmounted =
            Output::Streams(json!({"streams": [], "recording": {"dir": "/rec", "mounted": false}}))
                .render(false);
        assert!(
            unmounted.ends_with("Recordings: /rec not mounted (not recording)"),
            "{unmounted}"
        );
        let lines: Vec<&str> = table.lines().collect();
        assert!(lines[0].starts_with("STREAM"), "{table}");
        assert!(
            lines[1].contains("camera usb:1-1") && lines[1].contains("yes"),
            "{table}"
        );
        assert!(
            lines[2].starts_with('b') && lines[2].contains("no"),
            "{table}"
        );
        assert!(
            Output::Streams(json!({"streams": []}))
                .render(false)
                .contains("(no streams)")
        );
        let summary = Output::Stream(json!({"stream": stream})).render(false);
        for line in [
            "State        starting (desired live)",
            "Pending      yes",
            "Source       camera usb:1-1",
            "Bitrate      4500 kbit/s",
            "Last error   no signal",
            "Rejected     source: busy (2026-11-22T00:00:00Z)",
            "Recording    recording since 2026-11-26T10:15:00Z, files main/20261126T101500Z-*.ts, \
             newest 20261126T101500Z-00003.ts",
        ] {
            assert!(summary.contains(line), "{line}\n{summary}");
        }
        let mut off = stream.clone();
        off["desired"]["record"] = json!(false);
        off["reported"]["recording"] = json!({"state": "error", "lastError": "no disk"});
        let summary = Output::Stream(json!({"stream": off})).render(false);
        assert!(
            summary.contains("Recording    error (desired off) (no disk)"),
            "{summary}"
        );
    }

    #[test]
    fn people_get_inputs_profiles_and_networks() {
        let inputs = Output::Inputs(json!({"inputs": [
            {"camera": {"selector": "0bda:5830:CAM1", "port": "usb:1-1", "manufacturer": "Acme",
                        "product": "Cam", "hasAudio": true}},
            {"audio": {"selector": "hw:1", "port": "usb:1-2"}},
            {"rtmp": {"key": "ingest", "publisher": {"address": "192.0.2.1"}}},
            {"rtmp": {"key": "ingest-2"}},
            {"test": {}},
        ], "reportedAt": "2026-11-22T00:00:00Z"}))
        .render(false);
        let lines: Vec<&str> = inputs.lines().collect();
        assert!(
            lines[1].contains("0bda:5830:CAM1") && lines[1].contains("Acme Cam"),
            "{inputs}"
        );
        assert!(lines[1].ends_with("has audio"), "{inputs}");
        assert!(
            lines[3].ends_with("publishing") && lines[4].ends_with("idle"),
            "{inputs}"
        );
        assert!(inputs.ends_with("(reported 2026-11-22T00:00:00Z)"));
        let profiles =
            Output::Profiles(json!({"profiles": [{"name": "hevc", "video": "hevc_rkmpp",
            "encoder": "belacoder", "bitrateMode": "adaptive", "bitrateKbps": 6000,
            "minBitrateKbps": 1000, "maxBitrateKbps": 8000, "audio": "copy"}]}))
            .render(false);
        assert!(
            profiles.contains("1000-8000") && profiles.contains("belacoder"),
            "{profiles}"
        );
        let wifi = json!({"networks": [
            {"ssid": "Home", "security": "personal", "hidden": false, "passphrase": "correct horse battery"},
            {"ssid": "Back", "security": "open", "hidden": true},
        ]});
        let networks = Output::Wifi(wifi.clone()).hide_secrets().render(false);
        assert!(networks.contains("PASSPHRASE"), "{networks}");
        assert!(
            networks.lines().nth(1).unwrap().ends_with("***"),
            "{networks}"
        );
        let back = networks.lines().nth(2).unwrap();
        assert!(back.contains("yes") && back.ends_with('-'), "{networks}");
        assert!(!networks.contains("correct horse"), "{networks}");
        let shown = Output::Wifi(wifi).render(false);
        assert!(
            shown.contains("correct horse battery"),
            "--show-secrets: {shown}"
        );
        assert!(
            Output::Wifi(json!({"networks": []}))
                .render(false)
                .contains("(no networks)")
        );
    }

    #[test]
    fn people_get_a_summary_of_one_device() {
        let value = json!({
            "device": {"deviceId": "d-1", "thingName": "t-1", "role": "transcoder",
                       "status": "active", "heliosVersion": "0.6.0"},
            "modules": {"net": "running", "usb": "running"},
        });
        let summary = Output::Device(value).render(false);
        assert!(summary.contains("Thing      t-1"), "{summary}");
        assert!(summary.contains("Connected  -"));
        assert!(summary.contains("Modules    net running, usb running"));
        assert!(
            !Output::Device(json!({"device": {}}))
                .render(false)
                .contains("Modules")
        );
        assert!(!summary.contains("DSM"), "not a NAS");
    }

    #[test]
    fn a_nas_shows_its_dsm() {
        let nas = |synology: Value| {
            Output::Device(json!({"device": {"deviceId": "d-1"}, "synology": synology}))
                .render(false)
        };
        let full = nas(
            json!({"dsmVersion": "7.2.2", "dsmBuild": 72806, "dsmUpdate": 11,
                              "model": "DS220+", "platform": "geminilake"}),
        );
        assert!(
            full.contains("DSM        7.2.2-72806 Update 11 (DS220+, geminilake)"),
            "{full}"
        );
        let bare = nas(json!({"dsmVersion": "7.2.1", "dsmUpdate": 0}));
        assert!(bare.ends_with("DSM        7.2.1"), "{bare}");
    }

    #[test]
    fn shows_fix_quality_and_the_network_location() {
        // Made-up positions, never a real device's.
        let text = Output::Location(json!({
            "gpsd": "connected",
            "receivers": [],
            "fix": {"mode": "3d", "quality": "poor", "time": "2027-01-01T20:00:00Z",
                    "latitude": -33.5, "longitude": 151.25},
            "networkLocation": {"result": "found", "latitude": -33.51, "longitude": 151.26,
                                "accuracyM": 42.5, "scannedAt": "2027-01-01T19:55:00Z",
                                "wifiAccessPoints": 12, "bluetoothBeacons": 3,
                                "provider": "beacondb"},
            "since": "2027-01-01T19:00:00Z",
        }))
        .render(false);
        assert!(
            text.contains("Fix        3d, poor at 2027-01-01T20:00:00Z"),
            "{text}"
        );
        assert!(
            text.contains(
                "Network    -33.51, 151.26 (±42.5 m), from 12 access points and 3 beacons, \
                 scanned 2027-01-01T19:55:00Z"
            ),
            "{text}"
        );
        let missed = Output::Location(json!({
            "gpsd": "connected", "receivers": [], "fix": {"mode": "none"},
            "since": "2027-01-01T19:00:00Z",
            "networkLocation": {"result": "not_found", "scannedAt": "2027-01-01T19:55:00Z",
                                "wifiAccessPoints": 20, "bluetoothBeacons": 0,
                                "provider": "beacondb"},
        }))
        .render(false);
        assert!(
            missed.contains("Network    not found (20 access points, 0 beacons)"),
            "{missed}"
        );
    }

    #[test]
    fn lists_locations_newest_first() {
        let value = json!({"locations": [
            {"fix": {"mode": "2d", "time": "2027-01-01T20:00:00Z", "latitude": -33.5,
                     "longitude": 151.25, "horizontalErrorM": 42.5},
             "source": "network", "receivedAt": "2027-01-01T20:00:00Z"},
            {"fix": {"mode": "3d", "quality": "good", "time": "2027-01-01T19:00:00Z",
                     "latitude": -33.5, "longitude": 151.25},
             "receivedAt": "2027-01-01T19:00:01Z"},
        ], "more": true});
        let text = Output::Locations(value.clone()).render(false);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("TIME"), "{text}");
        assert!(
            lines[1].contains("network") && lines[1].contains("±42.5 m"),
            "{text}"
        );
        assert!(
            lines[2].contains("gps") && lines[2].contains("good"),
            "{text}"
        );
        assert!(
            text.ends_with("(more: give a larger --limit, or an earlier --end)"),
            "{text}"
        );
        assert_eq!(
            Output::Locations(json!({"locations": [], "more": false})).render(false),
            "TIME  SOURCE  MODE  QUALITY  POSITION  ERROR\n(no positions in that time)"
        );
        let json: serde_json::Value =
            serde_json::from_str(&Output::Locations(value.clone()).render(true)).unwrap();
        assert_eq!(json, value);
    }
}
