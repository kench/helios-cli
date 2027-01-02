use serde_json::json;

use super::*;
use crate::client::tests::{client, server};

const DEVICE: &str = "d-01M80KB9C9T0ZSPC64NZVY1QRA";

fn set(passphrase_file: Option<PathBuf>, dry_run: bool) -> Wifi {
    Wifi::Set {
        device: DEVICE.into(),
        ssid: "Venue Media".into(),
        open: passphrase_file.is_none(),
        passphrase_file,
        hidden: true,
        dry_run,
    }
}

#[test]
fn checks_ssids_and_passphrases() {
    assert!(check_ssid("Home").is_ok());
    assert!(check_ssid(&"é".repeat(16)).is_ok(), "32 bytes");
    assert!(check_ssid(&"é".repeat(17)).is_err(), "34 bytes");
    assert!(check_ssid("").is_err());
    for good in ["eight ch", &"x".repeat(63), &"aB09".repeat(16)] {
        assert!(check_passphrase(good).is_ok(), "{good}");
    }
    for bad in [
        "seven c",
        &"x".repeat(65),
        &"g".repeat(64),
        "caf\u{e9} pass",
    ] {
        let error = check_passphrase(bad).unwrap_err().to_string();
        assert!(!error.contains(bad), "never echoes it");
    }
}

#[tokio::test]
async fn reads_the_passphrase_from_a_file_and_never_prints_it() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pass");
    std::fs::write(&file, "two words ok\r\nignored\n").unwrap();
    assert_eq!(
        read_secret_line(&file).unwrap(),
        "two words ok",
        "spaces kept"
    );
    let Output::Json(printed) = wifi(None, &set(Some(file.clone()), true)).await.unwrap() else {
        panic!("not JSON");
    };
    assert_eq!(
        printed,
        json!({"dryRun": true, "request": {
            "method": "PUT",
            "path": format!("/v1/control/devices/{DEVICE}/wifi/networks"),
            "body": {"ssid": "Venue Media", "hidden": true, "passphrase": "***"},
        }})
    );
    std::fs::write(&file, "short\n").unwrap();
    assert_eq!(
        wifi(None, &set(Some(file), true))
            .await
            .unwrap_err()
            .exit_code(),
        2
    );
    let missing = set(Some(dir.path().join("missing")), true);
    assert_eq!(wifi(None, &missing).await.unwrap_err().exit_code(), 2);
    let Output::Json(open) = wifi(None, &set(None, true)).await.unwrap() else {
        panic!("not JSON");
    };
    assert_eq!(
        open["request"]["body"],
        json!({"ssid": "Venue Media", "hidden": true})
    );
}

#[tokio::test]
async fn sets_and_removes_networks() {
    let (endpoint, received) = server(vec![
        (
            200,
            vec![],
            json!({"network": {"ssid": "Venue Media", "security": "personal", "hidden": true}})
                .to_string(),
        ),
        (200, vec![], json!({"removed": true}).to_string()),
    ])
    .await;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pass");
    std::fs::write(&file, "not-a-real-pass\n").unwrap();
    let client = client(&endpoint);
    let Output::Json(answer) = wifi(Some(&client), &set(Some(file), false)).await.unwrap() else {
        panic!("not JSON");
    };
    assert_eq!(answer["network"]["security"], "personal");
    let remove = Wifi::Remove {
        device: DEVICE.into(),
        ssid: "Venue Media".into(),
        dry_run: false,
    };
    let Output::Json(removed) = wifi(Some(&client), &remove).await.unwrap() else {
        panic!("not JSON");
    };
    assert_eq!(removed, json!({"removed": true}));
    let requests = received.lock().unwrap().clone();
    assert_eq!(requests[0].method, "PUT");
    assert_eq!(
        serde_json::from_str::<Value>(&requests[0].body).unwrap(),
        json!({"ssid": "Venue Media", "hidden": true, "passphrase": "not-a-real-pass"}),
        "the API gets the passphrase"
    );
    assert_eq!(requests[1].method, "DELETE");
    assert_eq!(
        requests[1].target,
        format!("/dev/v1/control/devices/{DEVICE}/wifi/networks?ssid=Venue+Media")
    );
    let dry = Wifi::Remove {
        device: DEVICE.into(),
        ssid: "Venue Media".into(),
        dry_run: true,
    };
    assert!(offline(&dry));
    let Output::Json(printed) = wifi(None, &dry).await.unwrap() else {
        panic!("not JSON");
    };
    assert_eq!(printed["request"]["query"]["ssid"], "Venue Media");
    assert!(!offline(&Wifi::List {
        device: DEVICE.into()
    }));
    assert!(
        wifi(
            None,
            &Wifi::List {
                device: DEVICE.into()
            }
        )
        .await
        .is_err()
    );
}

fn add(password_file: Option<PathBuf>, host: Option<String>, dry_run: bool) -> Cellular {
    Cellular::Add {
        device: DEVICE.into(),
        name: "van roof".into(),
        vendor: Vendor::Glinet,
        interface: "eth1".into(),
        host,
        port: None,
        no_credential: password_file.is_none(),
        password_file,
        username: Some("root".into()),
        dry_run,
    }
}

#[test]
fn checks_hotspot_fields() {
    assert!(check_name("van roof").is_ok());
    assert!(check_name(&"x".repeat(64)).is_ok());
    assert!(check_name(&"x".repeat(65)).is_err());
    assert!(check_name("").is_err());
    assert!(check_name("bad\nname").is_err());
    assert!(check_interface("eth1").is_ok());
    assert!(check_interface("wwan0").is_ok());
    assert!(check_interface("").is_err());
    assert!(check_interface(&"e".repeat(16)).is_err());
    assert!(check_interface("eth 1").is_err());
    assert!(check_interface("eth/1").is_err());
    assert!(check_host("192.168.8.1").is_ok());
    assert!(check_host("router.lan").is_ok());
    assert!(check_host("").is_err());
    assert!(check_host("has space").is_err());
    assert!(check_host("a/b").is_err());
    assert!(check_secret("p").is_ok());
    assert!(check_secret("").is_err());
    let long = "s".repeat(2000);
    assert!(
        !check_secret(&long).unwrap_err().to_string().contains(&long),
        "never echoes the secret"
    );
    assert_eq!(Vendor::Netgear.as_str(), "netgear");
    assert_eq!(Vendor::Fujisoft.as_str(), "fujisoft");
    assert_eq!(Vendor::Glinet.as_str(), "glinet");
}

#[tokio::test]
async fn adds_a_hotspot_from_a_file_and_never_prints_the_password() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pass");
    std::fs::write(&file, "root-secret\r\nignored\n").unwrap();
    assert_eq!(read_secret_line(&file).unwrap(), "root-secret");
    let Output::Json(printed) = cellular(None, &add(Some(file.clone()), None, true))
        .await
        .unwrap()
    else {
        panic!("not JSON");
    };
    assert_eq!(
        printed,
        json!({"dryRun": true, "request": {
            "method": "PUT",
            "path": format!("/v1/control/devices/{DEVICE}/cellular/hotspots"),
            "body": {
                "name": "van roof", "vendor": "glinet", "interface": "eth1",
                "credential": {"secret": "***", "username": "root"},
            },
        }}),
        "the password is hidden, and no host means auto-detect"
    );
    // No credential, with a host override.
    let Output::Json(open) = cellular(None, &add(None, Some("192.168.100.1".into()), true))
        .await
        .unwrap()
    else {
        panic!("not JSON");
    };
    assert_eq!(
        open["request"]["body"],
        json!({"name": "van roof", "vendor": "glinet", "interface": "eth1", "host": "192.168.100.1"})
    );
    // A missing file is a clean error (exit 2), not a panic.
    assert_eq!(
        cellular(None, &add(Some(dir.path().join("missing")), None, true))
            .await
            .unwrap_err()
            .exit_code(),
        2
    );
}

#[tokio::test]
async fn sets_and_removes_hotspots() {
    let (endpoint, received) = server(vec![
        (
            200,
            vec![],
            json!({"hotspot": {"name": "van roof", "vendor": "glinet", "interface": "eth1",
                   "port": 80, "security": "password"}})
            .to_string(),
        ),
        (200, vec![], json!({"removed": true}).to_string()),
    ])
    .await;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pass");
    std::fs::write(&file, "root-secret\n").unwrap();
    let client = client(&endpoint);
    let Output::Json(answer) = cellular(Some(&client), &add(Some(file), None, false))
        .await
        .unwrap()
    else {
        panic!("not JSON");
    };
    assert_eq!(answer["hotspot"]["security"], "password");
    let remove = Cellular::Remove {
        device: DEVICE.into(),
        name: "van roof".into(),
        dry_run: false,
    };
    let Output::Json(removed) = cellular(Some(&client), &remove).await.unwrap() else {
        panic!("not JSON");
    };
    assert_eq!(removed, json!({"removed": true}));
    let requests = received.lock().unwrap().clone();
    assert_eq!(requests[0].method, "PUT");
    assert_eq!(
        serde_json::from_str::<Value>(&requests[0].body).unwrap(),
        json!({"name": "van roof", "vendor": "glinet", "interface": "eth1",
               "credential": {"secret": "root-secret", "username": "root"}}),
        "the API gets the secret and user"
    );
    assert_eq!(requests[1].method, "DELETE");
    assert_eq!(
        requests[1].target,
        format!("/dev/v1/control/devices/{DEVICE}/cellular/hotspots?name=van+roof")
    );
    let dry = Cellular::Remove {
        device: DEVICE.into(),
        name: "van roof".into(),
        dry_run: true,
    };
    assert!(cellular_offline(&dry));
    let Output::Json(printed) = cellular(None, &dry).await.unwrap() else {
        panic!("not JSON");
    };
    assert_eq!(printed["request"]["query"]["name"], "van roof");
    assert!(!cellular_offline(&Cellular::List {
        device: DEVICE.into()
    }));
    assert!(
        cellular(
            None,
            &Cellular::List {
                device: DEVICE.into()
            }
        )
        .await
        .is_err()
    );
}

#[tokio::test]
async fn lists_hotspots_and_sends_a_port() {
    let (endpoint, received) = server(vec![
        (
            200,
            vec![],
            json!({"hotspots": [{"name": "home", "vendor": "netgear", "interface": "eth1",
                   "port": 80, "security": "none", "operator": "Telco"}],
                   "reportedAt": "2026-12-20T01:17:56Z"})
            .to_string(),
        ),
        (
            200,
            vec![],
            json!({"hotspot": {"name": "home"}}).to_string(),
        ),
    ])
    .await;
    let client = client(&endpoint);
    let Output::Hotspots(listed) = cellular(
        Some(&client),
        &Cellular::List {
            device: DEVICE.into(),
        },
    )
    .await
    .unwrap() else {
        panic!("not hotspots");
    };
    assert_eq!(listed["hotspots"][0]["operator"], "Telco");
    // An add with an explicit port and no credential (an open Fujisoft-style web interface).
    let with_port = Cellular::Add {
        device: DEVICE.into(),
        name: "home".into(),
        vendor: Vendor::Netgear,
        interface: "eth1".into(),
        host: None,
        port: Some(8080),
        password_file: None,
        username: None,
        no_credential: true,
        dry_run: false,
    };
    cellular(Some(&client), &with_port).await.unwrap();
    let requests = received.lock().unwrap().clone();
    assert_eq!(requests[0].method, "GET");
    assert!(requests[0].target.ends_with("/cellular/hotspots"));
    let body = serde_json::from_str::<Value>(&requests[1].body).unwrap();
    assert_eq!(body["port"], 8080);
    assert!(body.get("credential").is_none(), "no credential sent");
}

#[tokio::test]
async fn lists_inputs_profiles_and_networks() {
    let (endpoint, received) = server(vec![
        (200, vec![], json!({"inputs": [{"test": {}}]}).to_string()),
        (
            200,
            vec![],
            json!({"profiles": [{"name": "hevc"}]}).to_string(),
        ),
        (200, vec![], json!({"networks": []}).to_string()),
    ])
    .await;
    let client = client(&endpoint);
    let listed = inputs(
        &client,
        &Inputs::List {
            device: DEVICE.into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(listed, Output::Inputs(json!({"inputs": [{"test": {}}]})));
    let listed = profiles(
        &client,
        &Profiles::List {
            device: DEVICE.into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        listed,
        Output::Profiles(json!({"profiles": [{"name": "hevc"}]}))
    );
    let listed = wifi(
        Some(&client),
        &Wifi::List {
            device: DEVICE.into(),
        },
    )
    .await
    .unwrap();
    assert_eq!(listed, Output::Wifi(json!({"networks": []})));
    let targets: Vec<String> = received
        .lock()
        .unwrap()
        .iter()
        .map(|request| request.target.clone())
        .collect();
    assert_eq!(
        targets,
        ["inputs", "profiles", "wifi/networks"]
            .map(|suffix| format!("/dev/v1/control/devices/{DEVICE}/{suffix}"))
    );
    assert_eq!(kind(&json!("odd")).0, "-");
}

/// A made-up position record, never a real device's.
fn record(time: &str, source: Option<&str>) -> serde_json::Value {
    let mut record = json!({
        "fix": {"mode": "2d", "time": time, "latitude": -33.5, "longitude": 151.25,
                "horizontalErrorM": 42.5},
        "receivedAt": time,
    });
    if let Some(source) = source {
        record["source"] = json!(source);
    }
    record
}

#[tokio::test]
async fn pages_through_locations_up_to_the_limit() {
    let (endpoint, received) = server(vec![
        (
            200,
            vec![],
            json!({"locations": [record("2027-01-01T20:00:00Z", Some("network")),
                                 record("2027-01-01T19:00:00Z", Some("gps"))],
                   "nextToken": "page2"})
            .to_string(),
        ),
        (
            200,
            vec![],
            json!({"locations": [record("2027-01-01T18:00:00Z", None)], "nextToken": "page3"})
                .to_string(),
        ),
    ])
    .await;
    let client = client(&endpoint);
    let Output::Locations(found) = locations(
        &client,
        DEVICE,
        Some("2027-01-01T00:00:00Z"),
        Some("2027-01-02T00:00:00Z"),
        3,
    )
    .await
    .unwrap() else {
        panic!("not locations");
    };
    assert_eq!(found["locations"].as_array().unwrap().len(), 3);
    assert_eq!(found["more"], true, "a next page was left");
    let targets: Vec<String> = received
        .lock()
        .unwrap()
        .iter()
        .map(|request| request.target.clone())
        .collect();
    assert_eq!(targets.len(), 2, "{targets:?}");
    assert!(targets[0].starts_with(&format!("/dev/v1/control/devices/{DEVICE}/locations?")));
    assert!(targets[0].contains("maxResults=3"), "{}", targets[0]);
    assert!(
        targets[0].contains("startTime=2027-01-01T00%3A00%3A00Z"),
        "{}",
        targets[0]
    );
    assert!(targets[0].contains("endTime="), "{}", targets[0]);
    assert!(!targets[0].contains("nextToken"));
    assert!(targets[1].contains("maxResults=1"), "{}", targets[1]);
    assert!(targets[1].contains("nextToken=page2"), "{}", targets[1]);
}

#[tokio::test]
async fn stops_at_the_last_page() {
    let (endpoint, _) = server(vec![(
        200,
        vec![],
        json!({"locations": [record("2027-01-01T20:00:00Z", None)]}).to_string(),
    )])
    .await;
    let Output::Locations(found) = locations(&client(&endpoint), DEVICE, None, None, 100)
        .await
        .unwrap()
    else {
        panic!("not locations");
    };
    assert_eq!(found["more"], false);
    assert_eq!(found["locations"].as_array().unwrap().len(), 1);
}
