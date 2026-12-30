mod core;
mod discovery;
use serde_json::json;
use std::{env, io::BufRead, process::ExitCode, time::Duration};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
const HELP: &str =
    "apex-sentinel interfaces | discover ID... | watch ID... | --simulate FILE discover|watch ID... | devices | events [--limit N] [--before ID] | prune | serve";
fn number(name: &str, default: u64, max: u64) -> Result<u64> {
    let n = match env::var(name) {
        Ok(v) => v.parse()?,
        Err(env::VarError::NotPresent) => default,
        Err(e) => return Err(e.into()),
    };
    let min = u64::from(default != 0);
    if !(min..=max).contains(&n) {
        return Err(format!("{name}: esperado {min}..={max}").into());
    }
    Ok(n)
}
async fn cycle(
    db: &sqlx::SqlitePool,
    ids: &[u32],
    limit: Duration,
    parallel: usize,
    snapshot: Option<discovery::Snapshot>,
    retention: core::Retention,
) -> Result<()> {
    let mut recorded = false;
    let mut failures = Vec::new();
    let mut pending = discovery::jobs(ids, limit, snapshot)
        .await?
        .into_iter()
        .peekable();
    while pending.peek().is_some() {
        let mut jobs = tokio::task::JoinSet::new();
        for job in pending.by_ref().take(parallel) {
            jobs.spawn(async move { (job.id, discovery::collect(job, limit).await) });
        }
        while let Some(job) = jobs.join_next().await {
            let (id, batch) = match job {
                Ok((id, Ok(batch))) => (id, batch),
                Ok((id, Err(e))) => {
                    failures.push(format!("interface {id}: {e}"));
                    continue;
                }
                Err(e) => {
                    failures.push(e.to_string());
                    continue;
                }
            };
            for error in batch.errors {
                failures.push(format!("interface {id}: {error}"));
            }
            for net in batch.scopes {
                let scope = format!("{id}@{}", net.subnet);
                let rows = batch.rows.iter().filter(|row| net.accepts(row.ip));
                match core::record(db, &scope, rows).await {
                    Ok(count) => {
                        recorded = true;
                        println!("{}", json!({"scope":scope,"observations":count}));
                    }
                    Err(e) => failures.push(format!("{scope}: {e}")),
                }
            }
        }
    }
    if recorded {
        match retention.apply(db).await {
            Ok(0) => (),
            Ok(n) => eprintln!("{}", json!({"events_removed":n})),
            Err(e) => failures.push(format!("retenção: {e}")),
        }
    }
    if !failures.is_empty() {
        return Err(failures.join(" | ").into());
    }
    Ok(())
}
async fn run() -> Result<()> {
    let mut args = env::args().skip(1);
    let mut cmd = args.next().unwrap_or_default();
    let mut simulation = None;
    if cmd == "--simulate" {
        let path = args.next().ok_or(HELP)?;
        cmd = args.next().ok_or(HELP)?;
        if !matches!(cmd.as_str(), "discover" | "watch") {
            return Err(HELP.into());
        }
        let file = std::fs::File::open(&path)?;
        simulation = Some((format!("{path}.db"), std::io::BufReader::new(file)));
    }
    let page = if cmd == "events" {
        core::Page::parse(args.by_ref())?
    } else {
        core::Page::default()
    };
    let ids = args
        .map(|s| s.parse::<u32>())
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let collect = matches!(cmd.as_str(), "discover" | "watch");
    if collect == ids.is_empty() {
        return Err(HELP.into());
    }
    let limit = Duration::from_millis(number("SENTINEL_TIMEOUT_MS", 60000, 300000)?);
    match cmd.as_str() {
        "" | "help" | "--help" => {
            println!("{HELP}");
            return Ok(());
        }
        "interfaces" => {
            println!(
                "{}",
                serde_json::to_string_pretty(&discovery::interfaces(limit).await?)?
            );
            return Ok(());
        }
        "devices" | "events" | "prune" | "serve" | "discover" | "watch" => (),
        _ => return Err(HELP.into()),
    }
    let retention = if collect || cmd == "prune" {
        core::Retention {
            days: number("SENTINEL_RETENTION_DAYS", 0, 36500)?,
            max_events: number("SENTINEL_MAX_EVENTS", 0, i64::MAX as u64)?,
        }
    } else {
        core::Retention::default()
    };
    let path = match &simulation {
        Some((path, _)) => path.clone(),
        None => env::var("SENTINEL_DB").unwrap_or_else(|_| "sentinel.db".into()),
    };
    let db = if cmd == "serve" {
        let connections = number("SENTINEL_API_CONNECTIONS", 2, 16)? as u32;
        core::open_pool(&path, connections).await?
    } else {
        core::open(&path).await?
    };
    let result: Result<()> = async {
        match cmd.as_str() {
            "prune" => println!("{}", json!({"events_removed":retention.apply(&db).await?})),
            "serve" => {
                core::serve(db.clone(), number("SENTINEL_PORT", 8787, 65535)? as u16).await?
            }
            "events" => {
                core::write_events(&db, page, std::io::BufWriter::new(std::io::stdout())).await?;
                println!();
            }
            "devices" => println!(
                "{}",
                serde_json::to_string_pretty(&core::devices(&db).await?)?
            ),
            _ => {
                let parallel = number("SENTINEL_CONCURRENCY", 2, 16)? as usize;
                let interval = Duration::from_secs(number("SENTINEL_INTERVAL", 60, 86400)?);
                let mut line = String::new();
                loop {
                    let snapshot = match &mut simulation {
                        Some((_, reader)) => {
                            line.clear();
                            if reader.read_line(&mut line)? == 0 {
                                return Err("simulação vazia".into());
                            }
                            let frame = serde_json::from_str(&line)?;
                            // Uma entrada excepcional não deve manter o buffer grande pelo resto do watch.
                            if line.capacity() > 256 * 1024 {
                                line = String::new();
                            }
                            Some(frame)
                        }
                        None => None,
                    };
                    let result = cycle(&db, &ids, limit, parallel, snapshot, retention).await;
                    if cmd == "discover" {
                        return result;
                    }
                    if let Some((_, reader)) = &mut simulation {
                        if reader.fill_buf()?.is_empty() {
                            return result;
                        }
                    }
                    if let Err(e) = result {
                        eprintln!(
                            "{}",
                            json!({"error":e.to_string(),"retry_seconds":interval.as_secs()})
                        )
                    }
                    tokio::time::sleep(interval).await;
                }
            }
        }
        Ok(())
    }
    .await;
    db.close().await;
    result
}
#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", json!({"error":e.to_string()}));
            ExitCode::FAILURE
        }
    }
}
