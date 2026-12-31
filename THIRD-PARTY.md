# Third-party parts

## Fonts (`web/design/fonts`)
Sora and Noto Sans, Noto Serif Display and Noto Sans Mono, SIL Open Font License 1.1. Licence texts next to the files (`LICENSE-Sora.txt`, `LICENSE-Noto.txt`).

## Data
- `src/unicode.rs` holds tables generated from the Unicode 15.1.0 character database (Unicode License v3, https://www.unicode.org/license.txt).
- `tests/fixtures` holds a saved answer of the Open Journey Planner of [opentransportdata.swiss](https://opentransportdata.swiss/) (their terms of use apply) and an example answer in the Transitous (MOTIS) format.
- The built program contains the Europe/Zurich time zone file of the build machine (IANA tz database, public domain).

## Rust crates (Linux x86-64)
Downloaded by Cargo, not part of this repository. A built program contains them: keep their notices when you pass it on.

| Crate | Version | Licence |
|---|---|---|
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| arraydeque | 0.5.1 | MIT/Apache-2.0 |
| cc | 1.16.0 | MIT OR Apache-2.0 |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 |
| find-msvc-tools | 0.1.18 | MIT OR Apache-2.0 |
| foldhash | 0.1.5 | Zlib |
| getrandom | 0.2.17 | MIT OR Apache-2.0 |
| hashbrown | 0.15.5 | MIT OR Apache-2.0 |
| hashlink | 0.10.0 | MIT OR Apache-2.0 |
| libc | 0.2.192 | MIT OR Apache-2.0 |
| miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 |
| once_cell | 1.21.4 | MIT OR Apache-2.0 |
| openssl-probe | 0.2.2 | MIT OR Apache-2.0 |
| ring | 0.17.14 | Apache-2.0 AND ISC |
| roxmltree | 0.20.0 | MIT OR Apache-2.0 |
| rustls | 0.23.49 | Apache-2.0 OR ISC OR MIT |
| rustls-native-certs | 0.8.3 | Apache-2.0 OR ISC OR MIT |
| rustls-pki-types | 1.16.0 | MIT OR Apache-2.0 |
| rustls-webpki | 0.103.17 | ISC |
| saphyr-parser | 0.0.6 | MIT OR Apache-2.0 |
| shlex | 2.0.1 | MIT OR Apache-2.0 |
| socket2 | 0.6.1 | MIT OR Apache-2.0 |
| subtle | 2.6.1 | BSD-3-Clause |
| tz-rs | 0.7.3 | MIT OR Apache-2.0 |
| untrusted | 0.9.0 | ISC |
| zeroize | 1.9.2 | Apache-2.0 OR MIT |
