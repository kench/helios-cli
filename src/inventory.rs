//! `heliosctl inputs`, `profiles`, `location`, `uplinks`, `wifi` and `cellular` (HLD 7.3.4.1):
//! what a device can stream from, its encoding profiles, where it is, its network interfaces, the
//! Wi-Fi networks it joins, and the mobile hotspots it reads cellular signal from.
//!
//! A Wi-Fi passphrase or a hotspot password is read from a file or stdin, never the command line,
//! and never printed: the API takes it over TLS and seals it for the device.

use std::io::Read;
use std::path::PathBuf;

use clap::Subcommand;
use serde_json::{Value, json};

use crate::cli::{device_id, segment};
use crate::client::{Client, Method};
use crate::error::Failure;
use crate::output::Output;

/// `heliosctl inputs`.
#[derive(Debug, Subcommand)]
pub enum Inputs {
    /// What the device can stream from: cameras, audio devices, RTMP ingest keys, test patterns.
    List {
        /// A device ID (d-…) or thing name (t-…).
        device: String,
    },
}

/// `heliosctl profiles`.
#[derive(Debug, Subcommand)]
pub enum Profiles {
    /// The device's encoding profiles.
    List {
        /// A device ID (d-…) or thing name (t-…).
        device: String,
    },
}

/// `heliosctl wifi`.
#[derive(Debug, Subcommand)]
pub enum Wifi {
    /// The Wi-Fi networks the device is set to join (passphrases as *** unless --show-secrets).
    List {
        /// A device ID (d-…) or thing name (t-…).
        device: String,
    },
    /// Add a network, or change one: the device applies it before this returns.
    Set {
        /// A device ID (d-…) or thing name (t-…).
        device: String,
        /// The network's name (SSID), at most 32 bytes.
        #[arg(long)]
        ssid: String,
        /// A file holding the WPA2/WPA3-Personal passphrase, or - for stdin.
        #[arg(long, conflicts_with = "open", required_unless_present = "open")]
        passphrase_file: Option<PathBuf>,
        /// An open network, with no passphrase.
        #[arg(long)]
        open: bool,
        /// The network doesn't broadcast its SSID.
        #[arg(long)]
        hidden: bool,
        /// Check the input and print the request (passphrase hidden) without sending it.
        #[arg(long)]
        dry_run: bool,
    },
    /// Remove a network.
    Remove {
        /// A device ID (d-…) or thing name (t-…).
        device: String,
        /// The network's name (SSID).
        #[arg(long)]
        ssid: String,
        /// Print the request without sending it.
        #[arg(long)]
        dry_run: bool,
    },
}

/// A mobile hotspot's vendor: which adapter the device uses to read it.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum Vendor {
    /// Netgear Nighthawk (M6, M1).
    Netgear,
    /// Fujisoft +F FS030W (needs no credential).
    Fujisoft,
    /// GL.iNet (Mudi 7, GL-E5800): needs the root SSH credential.
    Glinet,
}

impl Vendor {
    /// The value the API takes.
    #[must_use]
    fn as_str(self) -> &'static str {
        match self {
            Self::Netgear => "netgear",
            Self::Fujisoft => "fujisoft",
            Self::Glinet => "glinet",
        }
    }
}

/// `heliosctl cellular`.
#[derive(Debug, Subcommand)]
pub enum Cellular {
    /// The mobile hotspots the device reads cellular signal from, with their latest reading.
    List {
        /// A device ID (d-…) or thing name (t-…).
        device: String,
    },
    /// Add a hotspot, or change one: the device saves it before this returns.
    Add {
        /// A device ID (d-…) or thing name (t-…).
        device: String,
        /// The hotspot's name (its key on the device), at most 64 characters.
        #[arg(long)]
        name: String,
        /// Which adapter reads it.
        #[arg(long, value_enum)]
        vendor: Vendor,
        /// The uplink interface that currently reaches it (for example eth1 or wwan0).
        #[arg(long)]
        interface: String,
        /// The hotspot's management address on the LAN. Omit to auto-detect it from the
        /// interface's default gateway.
        #[arg(long)]
        host: Option<String>,
        /// The management port (the web interface's TCP port, or the SSH port for GL.iNet).
        /// Defaults to 80 on the device.
        #[arg(long, value_parser = clap::value_parser!(u16).range(1..))]
        port: Option<u16>,
        /// A file holding the management password, or - for stdin. Omit only with
        /// --no-credential.
        #[arg(
            long,
            conflicts_with = "no_credential",
            required_unless_present = "no_credential"
        )]
        password_file: Option<PathBuf>,
        /// The management user, when the hotspot needs one (GL.iNet's is root).
        #[arg(long)]
        username: Option<String>,
        /// The hotspot needs no credential (an open Fujisoft web interface).
        #[arg(long)]
        no_credential: bool,
        /// Check the input and print the request (the password hidden) without sending it.
        #[arg(long)]
        dry_run: bool,
    },
    /// Remove a hotspot.
    Remove {
        /// A device ID (d-…) or thing name (t-…).
        device: String,
        /// The hotspot's name.
        #[arg(long)]
        name: String,
        /// Print the request without sending it.
        #[arg(long)]
        dry_run: bool,
    },
}

fn path(id: &str, suffix: &str) -> String {
    format!("/v1/control/devices/{}{suffix}", segment(id))
}

/// Runs `inputs list`.
///
/// # Errors
///
/// The API's [`Failure`].
pub async fn inputs(client: &Client, command: &Inputs) -> Result<Output, Failure> {
    let Inputs::List { device } = command;
    let id = device_id(client, device).await?;
    let found = client
        .call(Method::Get, &path(&id, "/inputs"), &[], None, true)
        .await?;
    Ok(Output::Inputs(found))
}

/// Runs `profiles list`.
///
/// # Errors
///
/// The API's [`Failure`].
pub async fn profiles(client: &Client, command: &Profiles) -> Result<Output, Failure> {
    let Profiles::List { device } = command;
    let id = device_id(client, device).await?;
    let found = client
        .call(Method::Get, &path(&id, "/profiles"), &[], None, true)
        .await?;
    Ok(Output::Profiles(found))
}

/// Runs `location`: GetDeviceLocation, the device's GPS fix.
///
/// # Errors
///
/// The API's [`Failure`].
pub async fn location(client: &Client, device: &str) -> Result<Output, Failure> {
    let id = device_id(client, device).await?;
    let found = client
        .call(Method::Get, &path(&id, "/location"), &[], None, true)
        .await?;
    Ok(Output::Location(found))
}

/// Runs `locations`: ListDeviceLocations, page after page until `limit` positions or the end.
///
/// # Errors
///
/// The API's [`Failure`]: a time that isn't RFC 3339, or an end not after the start, is
/// `ValidationException` (exit 2).
pub async fn locations(
    client: &Client,
    device: &str,
    start: Option<&str>,
    end: Option<&str>,
    limit: u32,
) -> Result<Output, Failure> {
    let id = device_id(client, device).await?;
    let path = path(&id, "/locations");
    let mut gathered: Vec<Value> = Vec::new();
    let mut token: Option<String> = None;
    let mut more = false;
    loop {
        let wanted = (limit as usize).saturating_sub(gathered.len()).min(500);
        let size = wanted.to_string();
        let mut query: Vec<(&str, &str)> = vec![("maxResults", size.as_str())];
        if let Some(start) = start {
            query.push(("startTime", start));
        }
        if let Some(end) = end {
            query.push(("endTime", end));
        }
        if let Some(token) = &token {
            query.push(("nextToken", token));
        }
        let page = client.call(Method::Get, &path, &query, None, true).await?;
        gathered.extend(page["locations"].as_array().cloned().unwrap_or_default());
        token = page["nextToken"]
            .as_str()
            .filter(|next| !next.is_empty())
            .map(str::to_owned);
        if token.is_none() {
            break;
        }
        if gathered.len() >= limit as usize {
            more = true;
            break;
        }
    }
    gathered.truncate(limit as usize);
    Ok(Output::Locations(
        json!({"locations": gathered, "more": more}),
    ))
}

/// Runs `uplinks`: GetDeviceUplinks, the device's interfaces and bonding. Public addresses only
/// with `public_addresses`.
///
/// # Errors
///
/// The API's [`Failure`].
pub async fn uplinks(
    client: &Client,
    device: &str,
    public_addresses: bool,
) -> Result<Output, Failure> {
    let id = device_id(client, device).await?;
    let query: &[(&str, &str)] = if public_addresses {
        &[("includePublicAddresses", "true")]
    } else {
        &[]
    };
    let found = client
        .call(Method::Get, &path(&id, "/uplinks"), query, None, true)
        .await?;
    Ok(Output::Uplinks(found))
}

/// Whether a `wifi` command is a dry run for a device ID, which needs no API.
#[must_use]
pub fn offline(command: &Wifi) -> bool {
    match command {
        Wifi::Set {
            device, dry_run, ..
        }
        | Wifi::Remove {
            device, dry_run, ..
        } => *dry_run && device.starts_with("d-"),
        Wifi::List { .. } => false,
    }
}

/// Runs a `wifi` command. `client` is `None` only for an [`offline`] dry run.
///
/// # Errors
///
/// The command's [`Failure`].
pub async fn wifi(client: Option<&Client>, command: &Wifi) -> Result<Output, Failure> {
    let need = || {
        client.ok_or_else(|| Failure::Other("no client for a command that calls the API".into()))
    };
    let resolve = |device: &str| {
        let device = device.to_owned();
        async move {
            match client {
                Some(client) => device_id(client, &device).await,
                None => Ok(device),
            }
        }
    };
    match command {
        Wifi::List { device } => {
            let client = need()?;
            let id = device_id(client, device).await?;
            let found = client
                .call(Method::Get, &path(&id, "/wifi/networks"), &[], None, true)
                .await?;
            Ok(Output::Wifi(found))
        }
        Wifi::Set {
            device,
            ssid,
            passphrase_file,
            open: _,
            hidden,
            dry_run,
        } => {
            check_ssid(ssid)?;
            let mut body = json!({"ssid": ssid, "hidden": hidden});
            if let Some(file) = passphrase_file {
                let passphrase = read_secret_line(file)?;
                check_passphrase(&passphrase)?;
                body["passphrase"] = json!(passphrase);
            }
            let id = resolve(device).await?;
            let path = path(&id, "/wifi/networks");
            if *dry_run {
                let mut shown = body.clone();
                if shown.get("passphrase").is_some() {
                    shown["passphrase"] = json!("***");
                }
                return Ok(Output::Json(json!({
                    "dryRun": true,
                    "request": {"method": "PUT", "path": path, "body": shown},
                })));
            }
            let set = need()?
                .call(Method::Put, &path, &[], Some(&body), true)
                .await?;
            Ok(Output::Json(set))
        }
        Wifi::Remove {
            device,
            ssid,
            dry_run,
        } => {
            check_ssid(ssid)?;
            let id = resolve(device).await?;
            let path = path(&id, "/wifi/networks");
            if *dry_run {
                return Ok(Output::Json(json!({
                    "dryRun": true,
                    "request": {"method": "DELETE", "path": path, "query": {"ssid": ssid}},
                })));
            }
            let removed = need()?
                .call(Method::Delete, &path, &[("ssid", ssid)], None, true)
                .await?;
            Ok(Output::Json(removed))
        }
    }
}

/// Whether a `cellular` command is a dry run for a device ID, which needs no API.
#[must_use]
pub fn cellular_offline(command: &Cellular) -> bool {
    match command {
        Cellular::Add {
            device, dry_run, ..
        }
        | Cellular::Remove {
            device, dry_run, ..
        } => *dry_run && device.starts_with("d-"),
        Cellular::List { .. } => false,
    }
}

/// Runs a `cellular` command. `client` is `None` only for a [`cellular_offline`] dry run.
///
/// # Errors
///
/// The command's [`Failure`].
pub async fn cellular(client: Option<&Client>, command: &Cellular) -> Result<Output, Failure> {
    let need = || {
        client.ok_or_else(|| Failure::Other("no client for a command that calls the API".into()))
    };
    let resolve = |device: &str| {
        let device = device.to_owned();
        async move {
            match client {
                Some(client) => device_id(client, &device).await,
                None => Ok(device),
            }
        }
    };
    match command {
        Cellular::List { device } => {
            let client = need()?;
            let id = device_id(client, device).await?;
            let found = client
                .call(
                    Method::Get,
                    &path(&id, "/cellular/hotspots"),
                    &[],
                    None,
                    true,
                )
                .await?;
            Ok(Output::Hotspots(found))
        }
        Cellular::Add {
            device,
            name,
            vendor,
            interface,
            host,
            port,
            password_file,
            username,
            no_credential: _,
            dry_run,
        } => {
            check_name(name)?;
            check_interface(interface)?;
            if let Some(host) = host {
                check_host(host)?;
            }
            let mut body = json!({
                "name": name,
                "vendor": vendor.as_str(),
                "interface": interface,
            });
            if let Some(host) = host {
                body["host"] = json!(host);
            }
            if let Some(port) = port {
                body["port"] = json!(port);
            }
            if let Some(file) = password_file {
                let secret = read_secret_line(file)?;
                check_secret(&secret)?;
                let mut credential = json!({ "secret": secret });
                if let Some(username) = username {
                    credential["username"] = json!(username);
                }
                body["credential"] = credential;
            }
            let id = resolve(device).await?;
            let path = path(&id, "/cellular/hotspots");
            if *dry_run {
                let mut shown = body.clone();
                if shown.get("credential").is_some() {
                    shown["credential"]["secret"] = json!("***");
                }
                return Ok(Output::Json(json!({
                    "dryRun": true,
                    "request": {"method": "PUT", "path": path, "body": shown},
                })));
            }
            let set = need()?
                .call(Method::Put, &path, &[], Some(&body), true)
                .await?;
            Ok(Output::Json(set))
        }
        Cellular::Remove {
            device,
            name,
            dry_run,
        } => {
            check_name(name)?;
            let id = resolve(device).await?;
            let path = path(&id, "/cellular/hotspots");
            if *dry_run {
                return Ok(Output::Json(json!({
                    "dryRun": true,
                    "request": {"method": "DELETE", "path": path, "query": {"name": name}},
                })));
            }
            let removed = need()?
                .call(Method::Delete, &path, &[("name", name)], None, true)
                .await?;
            Ok(Output::Json(removed))
        }
    }
}

/// 1–64 characters, no control characters.
fn check_name(name: &str) -> Result<(), Failure> {
    if (1..=64).contains(&name.len()) && !name.chars().any(char::is_control) {
        Ok(())
    } else {
        Err(Failure::Invalid(
            "--name: 1 to 64 characters, no control characters".into(),
        ))
    }
}

/// 1–15 characters, no slash or whitespace (an interface name).
fn check_interface(interface: &str) -> Result<(), Failure> {
    if (1..=15).contains(&interface.len())
        && !interface
            .chars()
            .any(|c| c == '/' || c.is_whitespace() || c.is_control())
    {
        Ok(())
    } else {
        Err(Failure::Invalid(
            "--interface: 1 to 15 characters, no slash or whitespace".into(),
        ))
    }
}

/// 1–253 characters, no slash or whitespace (an IP address or host name).
fn check_host(host: &str) -> Result<(), Failure> {
    if (1..=253).contains(&host.len())
        && !host
            .chars()
            .any(|c| c == '/' || c.is_whitespace() || c.is_control())
    {
        Ok(())
    } else {
        Err(Failure::Invalid(
            "--host: 1 to 253 characters, no slash or whitespace".into(),
        ))
    }
}

/// 1–1024 characters. The message never includes the password.
fn check_secret(secret: &str) -> Result<(), Failure> {
    if (1..=1024).contains(&secret.len()) {
        Ok(())
    } else {
        Err(Failure::Invalid(
            "the password must be 1 to 1024 characters".into(),
        ))
    }
}

/// A secret (a Wi-Fi passphrase or a hotspot password): a file's (or stdin's) first line, without
/// its line ending. Spaces are kept: they can be part of a secret.
fn read_secret_line(file: &PathBuf) -> Result<String, Failure> {
    let mut text = String::new();
    let read = if file.as_os_str() == "-" {
        std::io::stdin().read_to_string(&mut text).map(|_| ())
    } else {
        std::fs::read_to_string(file).map(|found| text = found)
    };
    read.map_err(|error| Failure::Invalid(format!("{}: {error}", file.display())))?;
    Ok(text
        .split('\n')
        .next()
        .unwrap_or_default()
        .trim_end_matches('\r')
        .to_owned())
}

/// 1–32 bytes.
fn check_ssid(ssid: &str) -> Result<(), Failure> {
    if (1..=32).contains(&ssid.len()) {
        Ok(())
    } else {
        Err(Failure::Invalid(format!(
            "--ssid: 1 to 32 bytes, not {}",
            ssid.len()
        )))
    }
}

/// WPA2/WPA3-Personal: 8–63 printable ASCII characters, or 64 hex digits. The message never
/// includes the passphrase.
fn check_passphrase(passphrase: &str) -> Result<(), Failure> {
    let printable = (8..=63).contains(&passphrase.len())
        && passphrase.bytes().all(|b| (b' '..=b'~').contains(&b));
    let hex = passphrase.len() == 64 && passphrase.bytes().all(|b| b.is_ascii_hexdigit());
    if printable || hex {
        Ok(())
    } else {
        Err(Failure::Invalid(
            "the passphrase must be 8 to 63 printable ASCII characters, or 64 hex digits".into(),
        ))
    }
}

/// `{"camera": {...}}` as (`camera`, the details).
#[must_use]
pub fn kind(input: &Value) -> (String, &Value) {
    match input.as_object().and_then(|map| map.iter().next()) {
        Some((kind, details)) => (kind.clone(), details),
        None => ("-".into(), &Value::Null),
    }
}

#[cfg(test)]
mod tests;
