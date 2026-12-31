# trip-planner

Plan a day trip with several stops in a row on Swiss public transport, as a command line tool and a small web page, written in Rust.

![The web page with the invented demo timetable](docs/screenshot.png)

The point is the short stop with a chosen length ("get off, shop for 10 minutes, take the next connection"): times and transfers are worked out for the whole chain. Timetable data comes from the official [Open Journey Planner (OJP 2.0)](https://opentransportdata.swiss/en/cookbook/open-journey-planner-ojp/).

## What it does
- Plans a chain of stops, each with a minimum stay, walking time and an optional "be there by" time.
- Searches forwards from a start time, or backwards from an arrival time.
- Can try other orders of the stops, show what each stop costs, and list other stay lengths.
- Warns about tight transfers, missed times, trips past midnight and disruption notices.
- Web page in English and German: saved trips with their next departures, today's "leave in ... min", calendar (`.ics`) and JSON download.
- Optional second provider, [Transitous](https://transitous.org/), for places outside Switzerland.

## Install
You need Linux, [Rust](https://rustup.rs/) 1.97 or newer, a C compiler, the time zone data (`tzdata`) and, for live timetables, the root certificates (`ca-certificates`). On Debian or Ubuntu:

```sh
sudo apt install build-essential git curl tzdata ca-certificates   # curl is for installing Rust
```

```sh
git clone https://github.com/n-stampfli/trip-planner
cd trip-planner
cargo build --release
```

## Try it without a key
```sh
target/release/planner web --demo
```
Open http://127.0.0.1:8765. The demo timetable is invented. Stop the server with Ctrl+C before you start another one on the same port.

## Use real timetables
1. Register at https://api-manager.opentransportdata.swiss/, create an application and subscribe it to **OJP 2.0**.
2. `cp .env.example .env` and paste the token after `OJP_API_KEY=`. `.env` is ignored by git.
3. Start:

```sh
target/release/planner check                      # does the key work?
target/release/planner lookup "Zürich HB"         # find the exact station name
target/release/planner run trips/example.yaml     # plan a trip
target/release/planner run trips/example.yaml --costs --stay-options --ics trip.ics
target/release/planner departures "Zürich HB"
target/release/planner web                        # web page with live data
```
The command line uses the date written in the trip file, so change the date in `trips/example.yaml` first.

Run the program from the folder that should hold `trips/` (saved trips) and `.cache/`. The web page files are read from `web/` in the folder where the program was built, so keep the source folder.

## Trip file
```yaml
date: 2027-03-15
start: { place: "Bern", depart_after: "08:00" }
stops:
  - place: "Zürich HB"
    stay_min: 10          # minimum time at the stop
    walk_buffer_min: 3    # walking one way; counted twice (there and back)
  - place: "Winterthur"
    stay_min: 45
    fixed_arrival: "10:30"  # optional: must arrive by this time
end: { place: "Bern", arrive_by: "18:00" }
options: { min_transfer_min: 4, max_transfers: 3, optimize_order: false }
```
Places are station names or `lat,lon`. Quote the times.

## Settings
| Setting | Meaning |
|---|---|
| `OJP_API_KEY` | token for the Swiss timetable |
| `PLANNER_PROVIDER` | `ojp` (default), `motis` (Transitous) or `auto` (both) |
| `TRANSITOUS_CONTACT` | e-mail or website, required by Transitous and sent only there |
| `TRANSITOUS_DAILY_LIMIT` | route requests to Transitous per day, default 720 |
| `PLANNER_HOST` | listen address of the web page, default `127.0.0.1` (also `--host`, `--port`) |
| `PLANNER_WEB_PASSWORD` | password for the web page (HTTP Basic, any user name) |
| `PLANNER_ALLOW_NO_PASSWORD` | `1` to listen on another address without a password, for private networks only |
| `PLANNER_CORS_ORIGINS` | comma separated origins that may read `/launcher-status`; none by default |

The first three, `OJP_API_KEY`, `TRANSITOUS_CONTACT` and `TRANSITOUS_DAILY_LIMIT`, can be in `.env`; set the others as environment variables.

The program refuses to listen on a network address without a password unless you allow it. It speaks plain HTTP, so use a TLS reverse proxy for remote access.

`GET /launcher-status` is a tile for your own start page. It needs no login and returns only time, line, platform and delay, never a place name.

## What is sent where
- `api.opentransportdata.swiss`: the station names and times you enter, and your token.
- `api.transitous.org` (only with `motis` or `auto`): station names or coordinates, times and your contact. Its [rules](https://transitous.org/api/) ask for non-commercial, open-source use.

## Tests
```sh
cargo test
```
Offline, no key needed: the planner's own logic, saved answers, and the real program answering on 127.0.0.1.

## Limits
- The Swiss OJP part was checked against the live service in November 2026, with the earlier Python version of this planner. The Rust version has been tested only offline and with the demo timetable.
- The Transitous provider has not been tried against the live service.
- Walking speed cannot be set. No fares or occupancy.
- `departures` works with the Swiss OJP only.
- The server was rewritten in Rust from a Python program; comments that mention Python describe behaviour it keeps.
- Linux only.

## Deutsch
Plant eine Tagesreise mit mehreren Halten hintereinander im Schweizer öffentlichen Verkehr, mit frei gewählter Aufenthaltszeit pro Halt. Die Webseite gibt es auf Deutsch und Englisch. Ohne Schlüssel ausprobieren: `cargo build --release`, dann `target/release/planner web --demo`.

## Licence and credits
MIT, see `LICENSE`. Fonts and other third-party parts: `THIRD-PARTY.md`. Timetable data: [opentransportdata.swiss](https://opentransportdata.swiss/), under their terms of use. Not affiliated with SBB or opentransportdata.swiss.
