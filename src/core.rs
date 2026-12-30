mod events;
pub use events::{write_events, Page};
mod retention;
use crate::{discovery::Neighbor, Result};
pub use retention::Retention;
use serde_json::{json, Value};
use sqlx::{
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqliteSynchronous},
    SqlitePool,
};

pub async fn open(path: &str) -> Result<SqlitePool> {
    open_pool(path, 1).await
}

pub async fn open_pool(path: &str, connections: u32) -> Result<SqlitePool> {
    let connections = if path == ":memory:" { 1 } else { connections };
    let mut options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .busy_timeout(std::time::Duration::from_secs(5))
        .synchronous(SqliteSynchronous::Full);
    if path != ":memory:" {
        let pages = crate::number("SENTINEL_WAL_PAGES", 384, 1000000)?;
        let limit = crate::number("SENTINEL_WAL_LIMIT_MIB", 2, 4096)?;
        // O limite vale para a reutilização do WAL, nunca para páginas em leitura.
        options = options
            .journal_mode(SqliteJournalMode::Wal)
            .pragma("wal_autocheckpoint", pages.to_string())
            .pragma("journal_size_limit", (limit * 1024 * 1024).to_string());
    }
    // Duas primeiras aberturas podem disputar a conversão do arquivo para WAL.
    let mut retries = 0;
    let db = loop {
        let result = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(connections)
            // Não há conexão de rede a sondar antes de cada consulta SQLite local.
            .test_before_acquire(false)
            .connect_with(options.clone())
            .await;
        match result {
            Ok(pool) => break pool,
            Err(sqlx::Error::Database(ref err))
                if err.code().as_deref() == Some("5") && retries < 4 =>
            {
                tokio::time::sleep(std::time::Duration::from_millis(25 << retries)).await;
                retries += 1;
            }
            Err(err) => return Err(err.into()),
        }
    };
    sqlx::raw_sql("CREATE TABLE IF NOT EXISTS devices(scope TEXT,identity TEXT,ip TEXT,mac TEXT,hostname TEXT,status TEXT,first_seen INTEGER,last_seen INTEGER,PRIMARY KEY(scope,identity));
 CREATE TABLE IF NOT EXISTS events(id INTEGER PRIMARY KEY,at INTEGER,kind TEXT,scope TEXT,identity TEXT,ip TEXT,status TEXT);
 CREATE INDEX IF NOT EXISTS events_retention ON events(at,id);").execute(&db).await?;
    Ok(db)
}
mod inventory;
pub use inventory::record;

pub async fn devices(db: &SqlitePool) -> Result<Vec<Value>> {
    Ok(serde_json::from_str(&inventory::json(db).await?)?)
}

#[cfg(test)]
async fn list(db: &SqlitePool, events: bool) -> Result<Vec<Value>> {
    if !events {
        return devices(db).await;
    }
    let mut bytes = Vec::new();
    write_events(db, Page::default(), &mut bytes).await?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub async fn serve(db: SqlitePool, port: u16) -> Result<()> {
    use axum::{
        extract::Query,
        http::{header, StatusCode},
        routing::get,
        Router,
    };
    fn internal(e: Box<dyn std::error::Error + Send + Sync>) -> StatusCode {
        eprintln!("{}", json!({"error":e.to_string()}));
        StatusCode::INTERNAL_SERVER_ERROR
    }
    let pool = db.clone();
    let app = Router::new()
        .route(
            "/devices",
            get(move || async move {
                inventory::json(&pool)
                    .await
                    .map(|body| ([(header::CONTENT_TYPE, "application/json")], body))
                    .map_err(internal)
            }),
        )
        .route(
            "/events",
            get(move |Query(page): Query<Page>| async move {
                page.validate().map_err(|_| StatusCode::BAD_REQUEST)?;
                let bytes = events::response(&db, page).await.map_err(internal)?;
                Ok::<_, StatusCode>(([(header::CONTENT_TYPE, "application/json")], bytes))
            }),
        );
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await?;
    eprintln!("{}", json!({"listen":listener.local_addr()?}));
    axum::serve(listener, app).await?;
    Ok(())
}
#[tokio::test]
async fn history() -> Result<()> {
    let db = open(":memory:").await?;
    for state in ["Reachable", "Reachable", "Stale"] {
        let r = serde_json::from_value(json!({"ip":"192.0.2.4","state":state}))?;
        record(&db, "test", &[r]).await?;
    }
    let devices = list(&db, false).await?;
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0]["status"], "unknown");
    let events = list(&db, true).await?;
    assert_eq!(events.len(), 2);
    assert_eq!(events[1]["kind"], "new");
    assert_eq!(events[0]["kind"], "changed");
    Ok(())
}

#[tokio::test]
async fn identity_and_scope() -> Result<()> {
    let db = open(":memory:").await?;
    for (scope, ip) in [("a", "192.0.2.8"), ("a", "192.0.2.9"), ("b", "192.0.2.9")] {
        let row = serde_json::from_value(json!({
            "ip": ip, "mac": "02:00:00:00:00:01", "state": "Unreachable"
        }))?;
        record(&db, scope, &[row]).await?;
    }
    let rows = list(&db, false).await?;
    assert_eq!(rows.len(), 2);
    assert!(rows
        .iter()
        .all(|r| r["ip"] == "192.0.2.9" && r["status"] == "unreachable"));
    let events = list(&db, true).await?;
    assert_eq!(events.len(), 3);
    assert_eq!(events[1]["kind"], "changed");
    Ok(())
}
