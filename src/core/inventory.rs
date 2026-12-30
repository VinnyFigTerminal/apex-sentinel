use super::{Neighbor, Result, SqlitePool};
use std::collections::HashSet;

pub async fn json(db: &SqlitePool) -> Result<String> {
    Ok(sqlx::query_scalar(
        "SELECT json_group_array(json_object(
        'scope',scope,'ip',ip,'mac',mac,'hostname',hostname,'status',status,
        'first_seen',first_seen,'last_seen',last_seen))
        FROM (SELECT * FROM devices ORDER BY last_seen DESC)",
    )
    .fetch_one(db)
    .await?)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(untagged)]
enum Identity<'a> {
    Mac(&'a str),
    Ip(std::net::Ipv4Addr),
}

// Um lote por vez. As chaves e os dados textuais referenciam a coleta original.
fn batches<'a, I: Iterator<Item = &'a Neighbor>>(
    rows: I,
) -> impl Iterator<Item = serde_json::Result<(String, usize)>> + use<'a, I> {
    let mut rows = rows.peekable();
    let mut keys = HashSet::new();
    let mut batch = Vec::new();
    std::iter::from_fn(move || {
        batch.clear();
        keys.clear();
        while batch.len() < 512 {
            let Some(&row) = rows.peek() else { break };
            let key = row
                .mac
                .as_deref()
                .map_or(Identity::Ip(row.ip), Identity::Mac);
            // Deixe a identidade repetida para o próximo lote, após a atualização.
            if !keys.insert(key) {
                break;
            }
            batch.push((key, row.ip, &row.mac, &row.hostname, row.status()));
            rows.next();
        }
        if batch.is_empty() {
            return None;
        }
        Some(serde_json::to_string(&batch).map(|data| (data, batch.len())))
    })
}

pub async fn record<'a>(
    db: &SqlitePool,
    scope: &str,
    rows: impl IntoIterator<Item = &'a Neighbor>,
) -> Result<usize> {
    let mut batches = batches(rows.into_iter());
    let Some(first) = batches.next().transpose()? else {
        return Ok(0);
    };
    let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
    let mut count = 0;
    for chunk in std::iter::once(Ok(first)).chain(batches) {
        let (data, len) = chunk?;
        count += len;
        sqlx::query(
            "WITH incoming AS (
                SELECT key AS pos,value->>0 AS identity,value->>1 AS ip,
                       value->>3 AS hostname,value->>4 AS status FROM json_each(?1)
            )
            INSERT INTO events(at,kind,scope,identity,ip,status)
            SELECT unixepoch(),CASE WHEN d.identity IS NULL THEN 'new' ELSE 'changed' END,
                   ?2,i.identity,i.ip,i.status
            FROM incoming i LEFT JOIN devices d ON d.scope=?2 AND d.identity=i.identity
            WHERE d.identity IS NULL OR d.ip IS NOT i.ip OR d.status IS NOT i.status
               OR (i.hostname IS NOT NULL AND d.hostname IS NOT i.hostname)
            ORDER BY i.pos",
        )
        .bind(&data)
        .bind(scope)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO devices(scope,identity,ip,mac,hostname,status,first_seen,last_seen)
             SELECT ?2,value->>0,value->>1,value->>2,value->>3,value->>4,unixepoch(),unixepoch()
             FROM json_each(?1) WHERE true
             ON CONFLICT(scope,identity) DO UPDATE SET
             ip=excluded.ip,hostname=coalesce(excluded.hostname,devices.hostname),
             status=excluded.status,last_seen=excluded.last_seen",
        )
        .bind(&data)
        .bind(scope)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{devices, list, open};
    use serde_json::json;

    #[test]
    fn serialization_consumes_only_one_batch() {
        use std::cell::Cell;
        let rows: Vec<Neighbor> = (0..1025)
            .map(|i| {
                serde_json::from_value(
                    json!({"ip":format!("198.18.{}.{}",i/250,i%250+1),"state":"Reachable"}),
                )
                .unwrap()
            })
            .collect();
        let read = Cell::new(0);
        let mut chunks = batches(rows.iter().inspect(|_| read.set(read.get() + 1)));
        for (size, total) in [(512, 512), (512, 1024), (1, 1025)] {
            let (data, n) = chunks.next().unwrap().unwrap();
            assert_eq!(n, size);
            assert_eq!(read.get(), total);
            let values: Vec<serde_json::Value> = serde_json::from_str(&data).unwrap();
            assert_eq!(values.len(), size);
            assert_eq!(values[0][0], values[0][1]);
        }
        assert!(chunks.next().is_none());
    }

    #[tokio::test]
    async fn repeated_identity_preserves_order_and_names() -> Result<()> {
        let db = open(":memory:").await?;
        let mut rows = Vec::new();
        for (ip, name) in [(1, Some("lab")), (2, None), (2, None), (2, Some("novo"))] {
            rows.push(serde_json::from_value(json!({
                "ip":format!("192.0.2.{ip}"), "state":"Reachable",
                "mac":"02:00:00:00:00:01","hostname":name
            }))?);
        }
        record(&db, "scope", &rows[..3]).await?;
        let host = devices(&db).await?;
        assert_eq!(host.len(), 1);
        assert_eq!(host[0]["hostname"], "lab");
        record(&db, "scope", &rows[3..]).await?;
        assert_eq!(devices(&db).await?[0]["hostname"], "novo");
        let history = list(&db, true).await?;
        assert_eq!(history.len(), 3);
        assert_eq!(history[2]["ip"], "192.0.2.1");
        assert_eq!(history[2]["kind"], "new");
        assert_eq!(history[1]["ip"], "192.0.2.2");
        assert_eq!(history[0]["kind"], "changed");
        Ok(())
    }

    #[tokio::test]
    async fn last_batch_failure_rolls_back_scope() -> Result<()> {
        let db = open(":memory:").await?;
        let rows = (0..513)
            .map(|i| {
                serde_json::from_value(json!({
                    "ip":format!("198.18.{}.{}",i/250,i%250+1),"state":"Reachable"
                }))
            })
            .collect::<serde_json::Result<Vec<Neighbor>>>()?;
        sqlx::query(
            "CREATE TRIGGER fail_last BEFORE INSERT ON devices
            WHEN NEW.ip='198.18.2.13' BEGIN SELECT RAISE(ABORT,'test'); END",
        )
        .execute(&db)
        .await?;
        assert!(record(&db, "lab", &rows).await.is_err());
        assert!(devices(&db).await?.is_empty());
        assert!(list(&db, true).await?.is_empty());
        sqlx::query("DROP TRIGGER fail_last").execute(&db).await?;
        record(&db, "lab", &rows).await?;
        record(&db, "lab", &rows).await?;
        assert_eq!(devices(&db).await?.len(), 513);
        assert_eq!(list(&db, true).await?.len(), 513);
        Ok(())
    }
}
