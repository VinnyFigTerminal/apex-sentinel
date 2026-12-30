use serde_json::{json, Value};
use std::{fs, path::Path, process::Command};

fn remove_test_db(path: &Path) {
    fs::remove_file(path).unwrap();
    for suffix in ["-wal", "-shm"] {
        let mut sidecar = path.as_os_str().to_owned();
        sidecar.push(suffix);
        if let Err(err) = fs::remove_file(sidecar) {
            assert_eq!(err.kind(), std::io::ErrorKind::NotFound, "{err}");
        }
    }
}

fn cli() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_apex-sentinel"));
    cmd.env_remove("SENTINEL_RETENTION_DAYS")
        .env_remove("SENTINEL_MAX_EVENTS")
        .env_remove("SENTINEL_WAL_PAGES")
        .env_remove("SENTINEL_WAL_LIMIT_MIB");
    cmd
}

fn frame(state: &str) -> Value {
    json!({"interfaces":[{"id":7,"ip":"192.0.2.4","prefix":24,"name":"lab"}],
    "neighbors":{"7":[
    {"ip":"192.0.2.9","mac":"02-00-00-00-00-ab","hostname":"lab.local","state":state},
    {"ip":"198.51.100.4","state":"Reachable"},
    {"ip":"192.0.2.4","state":"Reachable"},
    {"ip":"192.0.2.11","state":"Incomplete"}]}})
}

fn lab() -> std::path::PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "sentinel-{}-{}-{}",
        NEXT.fetch_add(1, Ordering::Relaxed),
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    dir
}

#[tokio::test]
async fn discover_watch_restart() {
    let dir = lab();
    let file = dir.join("lab.jsonl");
    let db = dir.join("lab.jsonl.db");
    let run = |args: &[&str]| {
        cli()
            .current_dir(&dir)
            .env("SENTINEL_INTERVAL", "1")
            .env("SENTINEL_TIMEOUT_MS", "1000")
            .env("SENTINEL_CONCURRENCY", "1")
            .env(
                "SENTINEL_DB",
                if args[0] == "--simulate" {
                    "untouched.db"
                } else {
                    "lab.jsonl.db"
                },
            )
            .args(args)
            .output()
            .unwrap()
    };
    let query = |cmd: &str| -> Vec<Value> {
        let out = run(&[cmd]);
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let first = frame("Reachable");
    fs::write(&file, first.to_string()).unwrap();
    let discover = ["--simulate", "lab.jsonl", "discover", "7"];
    for _ in 0..2 {
        let out = run(&discover);
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stdout).unwrap(),
            json!({"scope":"7@192.0.2.0/24","observations":1})
        );
    }
    assert!(db.exists());
    let initial = query("devices");
    assert_eq!(initial.len(), 1);
    assert_eq!(initial[0]["mac"], "02:00:00:00:00:AB");
    assert_eq!(query("events").len(), 1);
    let mut down = frame("Unreachable");
    down["neighbors"]["7"][0]["hostname"] = Value::Null;
    for ip in ["192.0.2.20", "192.0.2.21"] {
        down["neighbors"]["7"]
            .as_array_mut()
            .unwrap()
            .push(json!({"ip":ip,"mac":"zz:zz:zz:zz:zz:zz","state":"Reachable"}));
    }
    let missing = json!({"interfaces":[],"neighbors":{}});
    fs::write(&file, format!("{missing}\n{down}\n{down}\n{first}\n")).unwrap();
    let out = run(&["--simulate", "lab.jsonl", "watch", "7"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stderr).unwrap()["retry_seconds"],
        1
    );
    assert_eq!(String::from_utf8(out.stdout).unwrap().lines().count(), 3);
    let devices = query("devices");
    assert_eq!(devices.len(), 3);
    let host = devices.iter().find(|d| d["ip"] == "192.0.2.9").unwrap();
    assert_eq!(host["first_seen"], initial[0]["first_seen"]);
    assert!(host["last_seen"].as_i64().unwrap() > host["first_seen"].as_i64().unwrap());
    assert_eq!(host["status"], "reachable");
    let events = query("events");
    assert_eq!(events.len(), 5);
    assert_eq!(events.iter().filter(|e| e["kind"] == "new").count(), 3);
    assert_eq!(events[3]["kind"], "changed");
    assert_eq!(events[3]["status"], "unreachable");
    assert_eq!(events[0]["kind"], "changed");
    assert_eq!(events[0]["status"], "reachable");
    fs::write(&file, "{}").unwrap();
    assert!(!run(&discover).status.success());
    assert_eq!(query("events"), events);
    assert!(!dir.join("untouched.db").exists());
    let mut conn = <sqlx::SqliteConnection as sqlx::Connection>::connect_with(
        &sqlx::sqlite::SqliteConnectOptions::new()
            .filename(&db)
            .read_only(true),
    )
    .await
    .unwrap();
    let counts: (i64, i64) =
        sqlx::query_as("SELECT (SELECT count(*) FROM devices), (SELECT count(*) FROM events)")
            .fetch_one(&mut conn)
            .await
            .unwrap();
    assert_eq!(counts, (3, 5));
    sqlx::Connection::close(conn).await.unwrap();
    fs::remove_file(file).unwrap();
    remove_test_db(&db);
    fs::remove_dir(dir).unwrap();
}

#[test]
fn watch_multiple_interfaces() {
    let dir = lab();
    let file = dir.join("multi.jsonl");
    let host = |ip: &str| json!({"ip":ip,"mac":"02-00-00-00-00-01","state":"Reachable"});
    let initial = json!({
        "interfaces":[
            {"id":7,"name":"A","ip":"192.0.2.1","prefix":25},
            {"id":7,"name":"A","ip":"192.0.2.2","prefix":25},
            {"id":7,"name":"A","ip":"192.0.2.129","prefix":25},
            {"id":8,"name":"B","ip":"198.51.100.1","prefix":24},
            {"id":9,"name":"C","ip":"203.0.113.1","prefix":24}
        ],
        "neighbors":{
            "7":[host("192.0.2.9"),host("192.0.2.139"),host("192.0.2.2"),host("203.0.113.10")],
            "8":[host("198.51.100.9")],
            "9":[host("203.0.113.9")]
        }
    });
    let mut partial = initial.clone();
    partial["interfaces"].as_array_mut().unwrap().remove(3);
    partial["interfaces"][2]["prefix"] = json!(33);
    for id in ["7", "9"] {
        partial["neighbors"][id][0]["state"] = json!("Unreachable");
    }
    let mut next = initial.clone();
    next["neighbors"].as_object_mut().unwrap().remove("7");
    next["neighbors"]["9"][0]["ip"] = json!("invalid");
    next["neighbors"]["8"][0]["state"] = json!("Stale");
    let run = |args: &[&str], parallel: &str| {
        cli()
            .current_dir(&dir)
            .env("SENTINEL_INTERVAL", "1")
            .env("SENTINEL_CONCURRENCY", parallel)
            .env("SENTINEL_DB", "multi.jsonl.db")
            .args(args)
            .output()
            .unwrap()
    };
    fs::write(&file, format!("{initial}\n{partial}\n{next}\n{initial}")).unwrap();
    let watch = run(
        &["--simulate", "multi.jsonl", "watch", "7", "8", "9", "7"],
        "2",
    );
    assert!(watch.status.success(), "{watch:?}");
    let lines = |bytes: &[u8]| {
        String::from_utf8_lossy(bytes)
            .lines()
            .map(|s| serde_json::from_str::<Value>(s).unwrap())
            .collect::<Vec<_>>()
    };
    let errors = lines(&watch.stderr);
    assert_eq!(errors.len(), 2);
    for (error, ids) in errors.iter().zip([["7", "8"], ["7", "9"]]) {
        assert_eq!(error["retry_seconds"], 1);
        for id in ids {
            assert!(error["error"]
                .as_str()
                .unwrap()
                .contains(&format!("interface {id}:")));
        }
    }
    let reports = lines(&watch.stdout);
    assert_eq!(reports.len(), 11);
    assert!(reports.iter().all(|r| r["observations"] == 1));
    let query = |cmd: &str| serde_json::from_slice::<Vec<Value>>(&run(&[cmd], "2").stdout).unwrap();
    let devices = query("devices");
    assert_eq!(devices.len(), 4);
    assert!(devices
        .iter()
        .all(|r| r["status"] == "reachable" && r["last_seen"].as_i64() > r["first_seen"].as_i64()));
    let events = query("events");
    assert_eq!(events.len(), 10);
    for (scope, states) in [
        (
            "7@192.0.2.0/25",
            vec!["reachable", "unreachable", "reachable"],
        ),
        ("7@192.0.2.128/25", vec!["reachable"]),
        (
            "8@198.51.100.0/24",
            vec!["reachable", "unknown", "reachable"],
        ),
        (
            "9@203.0.113.0/24",
            vec!["reachable", "unreachable", "reachable"],
        ),
    ] {
        let history: Vec<_> = events
            .iter()
            .rev()
            .filter(|e| e["scope"] == scope)
            .collect();
        assert_eq!(history.len(), states.len());
        for (i, (event, state)) in history.iter().zip(states).enumerate() {
            assert_eq!(event["status"], state);
            assert_eq!(event["kind"], if i == 0 { "new" } else { "changed" });
        }
    }
    fs::write(&file, partial.to_string()).unwrap();
    let one = run(
        &["--simulate", "multi.jsonl", "discover", "8", "7", "9"],
        "1",
    );
    assert!(!one.status.success());
    assert_eq!(lines(&one.stdout).len(), 2);
    assert_eq!(query("events").len(), 12);
    fs::remove_file(file).unwrap();
    remove_test_db(&dir.join("multi.jsonl.db"));
    fs::remove_dir(dir).unwrap();
}

#[tokio::test]
async fn retention_across_processes() {
    let dir = lab();
    let file = dir.join("history.jsonl");
    let db = dir.join("history.jsonl.db");
    let run = |args: &[&str], days: &str, max: &str| {
        cli()
            .current_dir(&dir)
            .env("SENTINEL_DB", &db)
            .env("SENTINEL_INTERVAL", "1")
            .env("SENTINEL_RETENTION_DAYS", days)
            .env("SENTINEL_MAX_EVENTS", max)
            .args(args)
            .output()
            .unwrap()
    };
    let read = |cmd: &str| -> Vec<Value> {
        let output = run(&[cmd], "1", "1");
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    };
    let a = frame("Reachable");
    let b = frame("Unreachable");
    let c = frame("Stale");
    fs::write(&file, format!("{a}\n{b}\n{c}")).unwrap();
    let watch = run(&["--simulate", "history.jsonl", "watch", "7"], "0", "2");
    assert!(watch.status.success(), "{watch:?}");
    assert_eq!(read("events").len(), 2);
    let before = read("devices");
    assert_eq!(before.len(), 1);
    for (days, max) in [("36501", "1"), ("0", "-1"), ("oops", "0")] {
        assert!(!run(&["prune"], days, max).status.success());
    }
    assert_eq!(read("events").len(), 2);
    let mut conn = <sqlx::SqliteConnection as sqlx::Connection>::connect_with(
        &sqlx::sqlite::SqliteConnectOptions::new().filename(&db),
    )
    .await
    .unwrap();
    sqlx::query("UPDATE events SET at=1")
        .execute(&mut conn)
        .await
        .unwrap();
    sqlx::Connection::close(conn).await.unwrap();
    let prune = run(&["prune"], "1", "0");
    assert!(prune.status.success(), "{prune:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&prune.stdout).unwrap()["events_removed"],
        2
    );
    assert!(read("events").is_empty());
    assert_eq!(read("devices"), before);
    let discover = ["--simulate", "history.jsonl", "discover", "7"];
    fs::write(&file, c.to_string()).unwrap();
    assert!(run(&discover, "1", "1").status.success());
    assert!(read("events").is_empty());
    for f in [a, b] {
        fs::write(&file, f.to_string()).unwrap();
        assert!(run(&discover, "0", "1").status.success());
    }
    let events = read("events");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["kind"], "changed");
    assert_eq!(events[0]["status"], "unreachable");
    assert_eq!(read("devices")[0]["first_seen"], before[0]["first_seen"]);
    fs::remove_file(file).unwrap();
    remove_test_db(&db);
    fs::remove_dir(dir).unwrap();
}

#[tokio::test]
async fn event_pages_cross_batch_boundaries() {
    let dir = lab();
    let db = dir.join("pages.db");
    let run = |flags: &[&str]| {
        cli()
            .env("SENTINEL_DB", &db)
            .arg("events")
            .args(flags)
            .output()
            .unwrap()
    };
    assert_eq!(
        serde_json::from_slice::<Value>(&run(&[]).stdout).unwrap(),
        json!([])
    );
    let mut conn = <sqlx::SqliteConnection as sqlx::Connection>::connect_with(
        &sqlx::sqlite::SqliteConnectOptions::new().filename(&db),
    )
    .await
    .unwrap();
    sqlx::query(
        "WITH RECURSIVE seq(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM seq WHERE n<2050)
        INSERT INTO events(id,at,kind) SELECT n*2,100,'changed' FROM seq",
    )
    .execute(&mut conn)
    .await
    .unwrap();
    sqlx::Connection::close(conn).await.unwrap();
    let page = |flags: &[&str]| serde_json::from_slice::<Vec<Value>>(&run(flags).stdout).unwrap();
    let all = page(&[]);
    assert_eq!(all.len(), 2050);
    for (i, row) in all.iter().enumerate() {
        assert_eq!(row["id"], 4100 - 2 * i);
    }
    let mut split = page(&["--limit", "1025"]);
    let cursor = split.last().unwrap()["id"].to_string();
    split.extend(page(&["--before", &cursor, "--limit", "1025"]));
    assert_eq!(split, all);
    assert!(page(&["--before", "2"]).is_empty());
    for args in [["--limit", "0"], ["--before", "-1"], ["--limit", "10001"]] {
        assert!(!run(&args).status.success());
    }
    remove_test_db(&db);
    fs::remove_dir(dir).unwrap();
}

#[tokio::test]
async fn concurrent_inventory_and_snapshot() {
    use sqlx::Connection;
    let dir = lab();
    let file = dir.join("parallel.jsonl");
    let db = dir.join("parallel.jsonl.db");
    let data = frame("Reachable");
    fs::write(&file, data.to_string()).unwrap();
    let run = || {
        cli()
            .current_dir(&dir)
            .args(["--simulate", "parallel.jsonl", "discover", "7"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    };
    let initial = run().wait_with_output().unwrap();
    assert!(initial.status.success(), "{initial:?}");
    let mut reader = sqlx::SqliteConnection::connect_with(
        &sqlx::sqlite::SqliteConnectOptions::new().filename(&db),
    )
    .await
    .unwrap();
    let mode: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(&mut reader)
        .await
        .unwrap();
    assert_eq!(mode, "wal");
    let mut snapshot = reader.begin().await.unwrap();
    let status = "SELECT status FROM devices";
    let old: String = sqlx::query_scalar(status)
        .fetch_one(&mut *snapshot)
        .await
        .unwrap();
    assert_eq!(old, "reachable");
    fs::write(&file, frame("Unreachable").to_string()).unwrap();
    let writers = [run(), run()];
    for child in writers {
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{out:?}");
    }
    let still_old: String = sqlx::query_scalar(status)
        .fetch_one(&mut *snapshot)
        .await
        .unwrap();
    assert_eq!(old, still_old);
    snapshot.commit().await.unwrap();
    let current: String = sqlx::query_scalar(status)
        .fetch_one(&mut reader)
        .await
        .unwrap();
    assert_eq!(current, "unreachable");
    let counts: (i64, i64) = sqlx::query_as("SELECT count(*),sum(kind='changed') FROM events")
        .fetch_one(&mut reader)
        .await
        .unwrap();
    assert_eq!(counts, (2, 1));
    reader.close().await.unwrap();
    fs::remove_file(file).unwrap();
    remove_test_db(&db);
    fs::remove_dir(dir).unwrap();
}

#[tokio::test]
async fn wal_recovers_after_reader_finishes() {
    use sqlx::Connection;
    let dir = lab();
    let file = dir.join("wal.jsonl");
    let db = dir.join("wal.jsonl.db");
    let wal = dir.join("wal.jsonl.db-wal");
    let run = |state: &str| {
        let neighbors: Vec<_> = (0..1000)
            .map(|i| {
                json!({
                    "ip":format!("198.18.{}.{}",i/250,i%250+1),
                    "state":state
                })
            })
            .collect();
        let data = json!({"interfaces":[{"name":"lab","id":7,"ip":"198.18.255.1","prefix":16}],
            "neighbors":{"7":neighbors}});
        fs::write(&file, data.to_string()).unwrap();
        let out = cli()
            .current_dir(&dir)
            .env("SENTINEL_WAL_PAGES", "32")
            .env("SENTINEL_WAL_LIMIT_MIB", "1")
            .env("SENTINEL_MAX_EVENTS", "1000")
            .args(["--simulate", "wal.jsonl", "discover", "7"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    run("Reachable");
    let mut reader = sqlx::SqliteConnection::connect_with(
        &sqlx::sqlite::SqliteConnectOptions::new().filename(&db),
    )
    .await
    .unwrap();
    let mut snapshot = reader.begin().await.unwrap();
    let head = "SELECT max(id) FROM events";
    let initial: i64 = sqlx::query_scalar(head)
        .fetch_one(&mut *snapshot)
        .await
        .unwrap();
    assert_eq!(initial, 1000);
    for _ in 0..3 {
        run("Unreachable");
        run("Reachable");
    }
    let pinned: i64 = sqlx::query_scalar(head)
        .fetch_one(&mut *snapshot)
        .await
        .unwrap();
    assert_eq!(pinned, initial);
    assert!(fs::metadata(&wal).unwrap().len() > 1_048_576);
    snapshot.commit().await.unwrap();
    run("Unreachable");
    run("Reachable");
    assert!(fs::metadata(&wal).unwrap().len() <= 1_048_576);
    let counts: (i64, i64, i64) =
        sqlx::query_as("SELECT count(*),max(id),(SELECT count(*) FROM devices) FROM events")
            .fetch_one(&mut reader)
            .await
            .unwrap();
    assert_eq!(counts, (1000, 9000, 1000));
    reader.close().await.unwrap();
    fs::remove_file(file).unwrap();
    remove_test_db(&db);
    fs::remove_dir(dir).unwrap();
}

#[test]
fn wal_rejects_invalid_limits_before_opening() {
    let dir = lab();
    for (key, value) in [
        ("SENTINEL_WAL_PAGES", "0"),
        ("SENTINEL_WAL_PAGES", "1000001"),
        ("SENTINEL_WAL_LIMIT_MIB", "-1"),
        ("SENTINEL_WAL_LIMIT_MIB", "4097"),
    ] {
        let out = cli()
            .current_dir(&dir)
            .env("SENTINEL_DB", "invalid.db")
            .env(key, value)
            .arg("events")
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(!dir.join("invalid.db").exists());
    }
    fs::remove_dir(dir).unwrap();
}
