use crate::{env, val, json, Msg, R};
use crate::{web::web, time::*, output::*, service::Source, spec::Spec, network::Deadline};
use std::{fs, time::Instant};

pub(crate) fn provider() -> String {
    let p = env("PLANNER_PROVIDER").trim().to_lowercase();
    if matches!(p.as_str(), "auto" | "motis") { p } else { "ojp".into() }
}

fn usage(cmd: &str, help: bool) -> &'static str {
    macro_rules! page {
        ($name:literal) => {
            if help {
                include_str!(concat!($name, ".help"))
            } else {
                include_str!(concat!($name, ".usage"))
            }
        };
    }
    match cmd {
        "check" => page!("check"),
        "lookup" => page!("lookup"),
        "run" => page!("run"),
        "departures" => page!("departures"),
        "list" => page!("list"),
        _ => page!("main"),
    }
}

pub(crate) fn wrong(cmd: &str, msg: &str) -> ! {
    eprintln!("{}{}: error: {msg}", usage(cmd, false), format!("planner {cmd}").trim());
    std::process::exit(2)
}

fn cli(cmd: &str, args: Vec<String>) -> R<i32> {
    let mut provider = provider();
    let mut pos = vec![];
    let mut flags = vec![];
    let mut file = None;
    let mut time = None;
    let mut n = if cmd == "departures" { 8 } else { 5 };
    let mut it = args.into_iter();
    let mut extra = vec![];
    while let Some(arg) = it.next() {
        if arg == "--" { pos.extend(it); break }
        if matches!(arg.as_str(), "-h" | "--help") {
            print!("{}", usage(cmd, true));
            return Ok(0)
        }
        let arg = if arg.starts_with("-n") && arg.len() > 2 && !arg.starts_with("-n=") {
            format!("-n={}", &arg[2..])
        } else { arg };
        let (k, v) = arg.split_once('=').map_or((arg.as_str(), None),
            |(k, v)| (k, Some(v.to_string())));
        let mut take = || v.clone().or_else(|| it.next().filter(|x|
            !x.starts_with("--"))).unwrap_or_else(|| wrong(cmd,
            &format!("argument {k}: expected one argument")));
        match k {
            "--provider" if matches!(cmd, "check" | "lookup" | "run") => {
                provider = take();
                if !matches!(provider.as_str(), "ojp" | "motis" | "auto") {
                    wrong(cmd,
                        &format!("argument --provider: invalid choice: {} (choose from ojp, motis, auto)",
                            val(&provider).repr()))
                }
            }
            "--ics" if cmd == "run" => file = Some(take()),
            "--time" if cmd == "departures" => time = Some(take()),
            "-n" if matches!(cmd, "lookup" | "departures") => {
                let x = take();
                n = x.parse().unwrap_or_else(|_| wrong(cmd,
                    &format!("argument -n: invalid int value: {}", val(x).repr())))
            }
            "--json" | "--no-cache" | "--costs" | "--stay-options" if cmd == "run" => flags.push(arg),
            "--non-interactive" if matches!(cmd, "run" | "departures") => flags.push(arg),
            _ if k.starts_with('-') => extra.push(arg),
            _ => pos.push(arg),
        }
    }
    let name = match cmd {
        "lookup" => "text",
        "departures" => "place",
        "run" => "trip_file",
        _ => "",
    };
    if !name.is_empty() && pos.is_empty() {
        wrong(cmd, &format!("the following arguments are required: {name}"))
    }
    extra.extend(pos.drain(usize::from(!name.is_empty())..));
    if !extra.is_empty() {
        wrong("", &format!("unrecognized arguments: {}", extra.join(" ")))
    }
    let has = |x: &str| flags.iter().any(|a| a == x);
    if cmd == "list" {
        let mut files: Vec<_> = fs::read_dir("trips").into_iter().flatten().flatten().filter_map(|f|
            f.path().to_str().map(String::from)).filter(|s| s.ends_with(".json") ||
            s.contains(".y") && s.ends_with("ml")).collect();
        files.sort_by_key(|s| (s.ends_with(".json"), s.clone()));
        if files.is_empty() {
            println!("No trip files found in the trips folder.")
        }
        for f in files { println!("{f}") }
        return Ok(0)
    }
    let started = Instant::now();
    let spec = if cmd == "run" { Some(Spec::load(&pos[0])?) } else { None };
    if cmd == "departures" { provider = "ojp".into() }
    let mut src = Source::new(&provider, !has("--no-cache"),
        !has("--non-interactive"))?;
    src.deadline = if cmd == "run" { Deadline::plan(started) } else { Deadline::lookup(started) };
    match cmd {
        "check" => {
            let len = src.lookup("Bern", 1, true)?.len();
            let what = if provider == "ojp" {
                "the key works".into()
            } else { format!("provider {provider} answers") };
            println!("OK: {what} (test lookup returned {len} place).")
        }
        "lookup" => for (p, prob) in src.lookup(&pos[0], n, true)? {
            println!("{prob:.2}  {}  [{}: {}]", p.name, p.source, if
                p.id.is_empty() { "None" } else { &p.id })
        },
        "departures" => {
            let p = src.resolve(&pos[0])?;
            let mut t = now();
            if let Some(x) = time {
                t = parse_time(&format!("{}T{x}", day(t))).ok_or_else(||
                    Msg::plain("Invalid departure time"))?
            }
            println!("Departures from {} after {}:", p.name, hm(t));
            let deps = src.departures(&p, t, n)?;
            if deps.is_empty() { println!("No departures found.") }
            for d in deps {
                let r = d.ride;
                let status = if d.cancelled {
                    "  CANCELLED".into()
                } else { delay(r.a.delay()) };
                println!("{}", format!("{}{status}  {} to {}  {}", time_day(r.a.time.unwrap(), &day(t)), r.line,
                    r.dir, plat(&r.a.platform)).trim_end())
            }
        }
        _ => {
            let p = src.resolve_plan(&spec.unwrap())?;
            if has("--json") {
                println!("{}", json::render(&p.json(), Some("  ")))
            } else {
                println!("{}", p.text());
                if p.complete && !p.s.stops.is_empty() {
                    if has("--costs") {
                        let costs = src.costs(&p)?;
                        println!("\nCost of each stop (compared with the same trip without it)");
                        for c in costs.arr() {
                            println!("  {}: {}", c.s("place"), if let
                                Some(m) = c.at("minutes").num() { format!("{m} min {}",
                                    c.s("kind")) } else { "without it there is no better trip either".into() })
                        }
                    }
                    if has("--stay-options") {
                        let options = src.options(&p)?;
                        println!("\nStay options (next connections onward from each stop)");
                        for v in options.arr() {
                            println!("  {}:", v.s("place"));
                            let opts = v.at("options").arr();
                            if opts.is_empty() {
                                println!("    no further connections found")
                            }
                            for o in opts {
                                let h = |k| time_day(parse_time(&o.s(k)).unwrap(), &p.s.date);
                                println!("    {} {} -> arrives {}: stay {} min{}", h("dep"), o.s("line"), h("arr"),
                                    o.s("stay_min"), if
                                    o.at("chosen").yes() { "  <- planned" } else { "" })
                            }
                        }
                    }
                }
            }
            if let Some(f) = file && !p.trips.is_empty() {
                fs::write(&f, p.ics())?;
                eprintln!("\nCalendar file written: {f}")
            }
            eprintln!("({} API requests used)", src.count);
            return Ok(if p.complete { 0 } else { 2 })
        }
    }
    Ok(0)
}

pub(crate) fn main() {
    let mut args = std::env::args().skip(1);
    let Some(cmd) = args.next() else {
        wrong("", "the following arguments are required: command")
    };

    if cmd == "web" { web(args.collect()); return }
    match cmd.as_str() {
        "--help" | "-h" => { print!("{}", usage("", true)); return }
        "check" | "lookup" | "run" | "list" | "departures" => (),
        _ => wrong("",
            &format!("argument command: invalid choice: {} (choose from check, lookup, run, departures, list)",
                val(&cmd).repr())),
    }
    match cli(&cmd, args.collect()) {
        Ok(code) => std::process::exit(code),
        Err(e) => { eprintln!("Error: {}", e.en); std::process::exit(1) }
    }
}
