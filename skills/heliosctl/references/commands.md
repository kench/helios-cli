# heliosctl commands

Every command takes `--json` (always use it), and the settings `--endpoint` (or
`HELIOS_CONTROL_URL`), `--profile` (the AWS profile, default `helios-operator`, or
`AWS_PROFILE`) and `--region`. `<device>` is a thing name (`t-…`) or a device ID (`d-…`).
`heliosctl <command> --help` and `man heliosctl-<command>` say the same as this page.

The reads served from the device's last report (`inputs list`, `profiles list`, `location`,
`uplinks`, `wifi list`, `streams list`, `streams get`) also return `connected` and
`connectionChangedAt` when the service knows them. Without `--json`, heliosctl starts with
"Device offline since …: this is its last report" when `connected` is false.

## Devices

- `heliosctl --json devices list`: every device: `deviceId`, `thingName`, `role`, `status`,
  `heliosVersion`.
- `heliosctl --json devices get <device>`: one device, and its modules' states
  (`modules: {"net": "running", ...}`).
- `heliosctl --json devices reboot <device> --yes [--force]`: restarts the device. Prints
  `{"action": "reboot", "at"}` once the device has taken it; it goes down at `at` (a few seconds
  later) and reconnects when it's back, usually within a couple of minutes. Without `--force`
  it refuses while a stream is live: exit 4, `DevicePowerRefused` with `reason: streams_live`
  and `liveStreams`, nothing changed. `--force` goes ahead and those streams stop (they start
  again after the restart if they're still wanted live). Without `--yes` it does nothing
  (exit 2). Never retried: after a timeout, check `devices get` before sending it again.
- `heliosctl --json devices power-off <device> --yes [--force]`: shuts the device down and
  turns it off, the same way. It doesn't come back by itself: someone has to turn it on by hand.

## Streams

Reads:

- `heliosctl --json streams list <device>`: every stream, each with `desired`, `reported`,
  `pending` and `rejected`; and `recording`, the device's recordings disk (`dir`, `mounted`,
  `full`, `totalBytes`, `freeBytes`, `segments`, `oldest`), if it reports one. Recordings are
  MPEG-TS segments on the device at `<dir>/<stream>/<run start>-<n>.ts`, fetched over SSH;
  the oldest are deleted when the disk fills.
- `heliosctl --json streams get <device> <stream>`: one stream.

Metrics (LLD 15), from the cloud's store rather than the device, so they answer while it's
offline. A session is one live run of a stream (its ID is a ULID), kept 28 days; a window is
one `stream.metrics` report from the device, normally 10 s, kept 14 days:

- `heliosctl --json streams sessions <device> <stream>`: `{"sessions": [...]}`, newest first,
  every page. Each: `sessionId`, `outputId`, `transport` (`srt`, `srtla`), `startedAt`,
  `lastWindowAt`, `endedAt` (absent while live, or if the final window never came),
  `windowsReceived`, `windowsMissing`, `windowsAvailable`, `liveSeconds`,
  `encoderBitrateKbps` (`avg`, `max`), `droppedFrames`, `maxLinkRttMs`, `totalNaks`,
  `degradedLinkSeconds` (fewer links than the output has), `stateSeconds` and `links` (per
  interface: `kind`, `connectedSeconds`, `weakSeconds`, `rttMs`, `bitrateKbps`, `naks`,
  `txBytes`). Empty when the stream hasn't been live in 28 days.
- `heliosctl --json streams metrics <device> <stream> [--session <id>] [--windows]
  [--after-seq <n>] [--step 10s|1m|5m]`: `{"session": {...}}`, the latest session (or
  `--session`), the same summary as above. `--windows` adds `windows`, every page, in order:
  each `seq`, `windows` (how many it merges), `start`, `durationMs`, `samples`, `final`,
  `encoder` (`kind`, `fps`, `bitrateKbps`, `dropFrames`, `dupFrames`, `speed`), `sourceKbps`,
  `state` (`starting`, `up`, `degraded`, `down`, `no_uplinks`), `negotiatedLatencyMs`,
  `activeLinks` (`min`, `max`), `totalLinks` and `links` (per interface: `rttMs`,
  `bitrateKbps`, `window`, `inFlight`, `ccLossPermille` as `{min, avg, max}`, `naks`,
  `txBytes`, `txDropped`, `reset`, `wifiSignalDbm`, `shapingRateKbps`, ...). `--after-seq`
  gives only windows after that `seq` (to follow a live session); `--step` merges windows into
  buckets (for an hour or more, use `1m` or `5m`: an hour is 360 windows). Both need
  `--windows`. Exit 3 (`StreamSessionNotFound`) when the stream has no session in 28 days.
  Links are named by interface, never by address.

Changes (each takes `--dry-run`, `--wait`, `--timeout <seconds>` (default 60) and
`--client-token <token>`):

- `heliosctl --json streams start <device> <stream>`: desired state live.
- `heliosctl --json streams stop <device> <stream>`: desired state stopped.
- `heliosctl --json streams update <device> <stream> [--source <source>]
  [--encoding-profile <name>] [--bitrate <kbps>|default] [--source-ceiling-percent <0-400>]
  [--record on|off]`:
  - `--source`: `camera:<video>[,audio=<device>]` (the video is `usb:<port>`, such as
    `usb:1-1.3`, or `<vid>:<pid>:<serial>`, as `inputs list` shows), `rtmp:<key>` (`ingest`,
    `ingest-2`, ...), or `test[:<width>x<height>][@<fps>]`.
  - `--encoding-profile`: a profile from `profiles list`. (`--profile` is the AWS profile.)
  - `--bitrate`: kbit/s, 100 to 100000, within the profile's range; `default` for the
    profile's own.
  - `--source-ceiling-percent`: adaptive RTMP streams: the bitrate ceiling as a percentage of
    the camera's.
  - `--record`: record the stream on the device as sent (`on`) or not (`off`). Switching
    restarts the stream's encoder, a few seconds' gap in the stream; ask before switching a
    live stream. The stream's `reported.recording.state` then says `recording`, `idle` (set to
    record, not running), `unavailable` (no recordings disk mounted), `disk_full` or `error`;
    `off` when it isn't set to record.
- `heliosctl --json streams set-destination <device> <stream> --url <url>` or
  `--url-file <file|->`: an `srt://` or `srtla://` URL, `host:port`, with only `streamid`,
  `latency` (20 to 30000 ms) and `passphrase` (10 to 79 characters) parameters. A URL with a
  passphrase must use `--url-file`.

A stream change returns `{"stream": {...}, "shadowVersion": n}`. On a device with Helios 0.16.0
or later the device has already applied it (`reported` is the stream after the change), or it
refused all of it: exit 4, `StreamChangeRefused` with `refused: [{"setting", "reason"}]`, nothing
changed. A device that's offline gives `DeviceUnreachable` (5): nothing is queued. With `--wait`
the command returns once the stream is `live` (desired live) or `stopped`, or fails with exit 1
(the stream failed: see `lastError`), 4 or 5 (time ran out; the message says the stream's
state). `pending` is deprecated: always false on Helios 0.16.0 and later.

## Inputs and profiles

- `heliosctl --json inputs list <device>`: cameras (`selector`, `port`, `product`,
  `hasAudio`), audio devices, RTMP ingest keys (and whether something is publishing), test
  patterns.
- `heliosctl --json profiles list <device>`: encoding profiles: `name`, `video` (encoder),
  `encoder`, `bitrateMode`, `bitrateKbps`, `minBitrateKbps`, `maxBitrateKbps`, `audio`.

## Location

- `heliosctl --json location <device>`: the device's GPS state (GetDeviceLocation): `gpsd`
  (`connected` or `unavailable`), `fix` (`mode`: `none`, `2d` or `3d`; with a fix, `time`,
  `latitude`, `longitude`, `altitudeM`, `speedMps`, `trackDeg`, `climbMps`,
  `horizontalErrorM`, `verticalErrorM`), `lastFix` (the last fix, while `fix` is `none`; its
  `time` says how old it is), `satellites` (`used`, `visible`, `hdop`, `pdop`), `receivers`,
  `since` (when the fix mode last changed), `configuredReceiver` and `reportedAt`. Exit 7
  (`DeviceStateUnavailable`) when the device has never reported GPS. **This is the device's
  exact position.** Since helios-contract v0.23.0 a fix has `quality` (`good` or `poor`, judged
  on the device; absent from older devices), and `networkLocation` is the cloud's latest lookup
  from the device's Wi-Fi and Bluetooth scan: `result` (`found` or `not_found`), `latitude`,
  `longitude` and `accuracyM` when found, `scannedAt`, `wifiAccessPoints`, `bluetoothBeacons`,
  `provider`.
- `heliosctl --json locations <device> [--start <RFC 3339>] [--end <RFC 3339>] [--limit <N>]`:
  where the device has been (ListDeviceLocations), newest first, from the cloud's last 30 days
  (it answers while the device is offline): `{"locations": [...], "more"}`, each with `fix`,
  `source` (`gps`, or `network` for a position looked up from its scan, with `horizontalErrorM`
  the accuracy; absent on old rows, which are GPS), `satellitesUsed` and `receivedAt`. `--start`
  defaults to 30 days ago and `--end` to now; `--limit` (default 100) stops after that many, with
  `"more": true` if there are older ones. A bad time is exit 2 (`ValidationException`). **These
  are exact positions.**

## Uplinks

- `heliosctl --json uplinks <device> [--show-public-addresses]`: the device's network
  interfaces (GetDeviceUplinks), as `uplinks`, each with `interface`, `kind` (`ethernet`,
  `wifi`, `cellular`, `virtual`, `other`), `operState`, `carrier`, `ipv4`,
  `defaultRouteMetric` (lower is preferred), `sourceRouted`, `wifi` (`ssid`, `signalDbm`,
  `frequencyMhz`), `publicIpv4` (`sharesPublicAddressWith`, `checkedAt`, `error`, `failedAt`,
  and `address` only with `--show-public-addresses`; absent when not checked yet) and
  `bonding` (per running SRTLA output: `output`, `state` `bonded` or `standby`, and
  `sharesPublicAddressWith` for standby); plus `reportedAt`. Exit 7 (`DeviceStateUnavailable`)
  when the device has never reported its interfaces. **Public addresses are personal data.**

## Wi-Fi

- `heliosctl --json wifi list <device>`: the networks the device joins: `ssid`, `security`
  (`personal` or `open`), `hidden`, and `passphrase` as `***` when the Control API keeps one
  (`--show-secrets` prints it: only when the user asks).
- `heliosctl --json wifi set <device> --ssid <ssid> --passphrase-file <file|->`, or `--open`
  for an open network; `--hidden` if it doesn't broadcast its SSID; `--dry-run` (shows the
  passphrase as `***`). The device applies it before the command returns.
- `heliosctl --json wifi remove <device> --ssid <ssid>`, with `--dry-run`. Returns
  `{"removed": true|false}`.

## Cellular hotspots

- `heliosctl --json cellular list <device>`: the mobile hotspots the device reads cellular
  signal from, each with its configuration (`name`, `vendor` (`netgear`, `fujisoft`, `glinet`),
  `interface`, `host` when overridden, `port`, `security` (`password` or `none`)) merged with its
  latest reading (`address` polled, `operator`, `technology`, `roaming`, `cellId`, `plmn`,
  `bands`, and `lte`/`nr5g` signal blocks with `rsrpDbm`, `rsrqDb`, `sinrDb`, `rssiDbm`), or
  `error` when it couldn't be read; plus `reportedAt`.
- `heliosctl --json cellular add <device> --name <name> --vendor <netgear|fujisoft|glinet> --interface <iface>`:
  add or replace a hotspot. `--host <ip>` overrides the address (the default is auto-detected
  from the interface's gateway); `--port <n>` (default 80); `--password-file <file|->` (with
  `--username <user>`) for a hotspot that needs a credential, or `--no-credential` for one that
  doesn't; `--dry-run` (shows the password as `***`). The device saves it before the command
  returns.
- `heliosctl --json cellular remove <device> --name <name>`, with `--dry-run`. Returns
  `{"removed": true|false}`.

## Schema

- `heliosctl schema`: the Control API's OpenAPI description.
- `heliosctl schema <Operation>`: one operation's method, path, input and output, such as
  `heliosctl schema SetStreamDestination`.
