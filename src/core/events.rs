use crate::Result;
use serde::Deserialize;
use sqlx::SqlitePool;
use std::io::Write;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    limit: Option<i64>,
    before: Option<i64>,
}

impl Page {
    pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Self> {
        let mut page = Self::default();
        while let Some(flag) = args.next() {
            let field = match flag.as_str() {
                "--limit" if page.limit.is_none() => &mut page.limit,
                "--before" if page.before.is_none() => &mut page.before,
                _ => return Err(format!("opção inválida ou repetida: {flag}").into()),
            };
            *field = Some(args.next().ok_or("valor ausente")?.parse()?);
        }
        page.validate()?;
        Ok(page)
    }

    fn upper(&self) -> i64 {
        self.before.map_or(i64::MAX, |id| id - 1)
    }

    pub fn validate(&self) -> Result<()> {
        if self.limit.is_some_and(|v| !(1..=10000).contains(&v))
            || self.before.is_some_and(|v| v <= 0)
        {
            return Err("limit deve ser 1..=10000 e before deve ser positivo".into());
        }
        Ok(())
    }
}

const BATCH_SQL: &str = "SELECT min(id),count(*),json_group_array(json_object(
            'id',id,'at',at,'kind',kind,'scope',scope,'identity',identity,'ip',ip,'status',status))
            FROM (SELECT id,at,kind,scope,identity,ip,status FROM events
                  WHERE id<=? ORDER BY id DESC LIMIT ?)";

pub async fn response(db: &SqlitePool, page: Page) -> Result<Vec<u8>> {
    page.validate()?;
    if let Some(limit) = page.limit {
        // Um SELECT isolado já lê um snapshot consistente no SQLite.
        let (_, _, json): (Option<i64>, i64, String) = sqlx::query_as(BATCH_SQL)
            .bind(page.upper())
            .bind(limit)
            .fetch_one(db)
            .await?;
        return Ok(json.into_bytes());
    }
    let mut bytes = Vec::new();
    write_events(db, page, &mut bytes).await?;
    Ok(bytes)
}

// Uma transação mantém a mesma visão dos eventos em todos os lotes.
pub async fn write_events(db: &SqlitePool, page: Page, mut writer: impl Write) -> Result<()> {
    page.validate()?;
    let mut tx = db.begin().await?;
    let mut remaining = page.limit.unwrap_or(i64::MAX);
    let mut upper = page.upper();
    let mut first = true;
    writer.write_all(b"[")?;
    while remaining > 0 {
        let size = remaining.min(1024);
        let (min_id, count, body): (Option<i64>, i64, String) = sqlx::query_as(BATCH_SQL)
            .bind(upper)
            .bind(size)
            .fetch_one(&mut *tx)
            .await?;
        let Some(last) = min_id else { break };
        if !first {
            writer.write_all(b",")?;
        }
        first = false;
        writer.write_all(&body.as_bytes()[1..body.len() - 1])?;
        remaining -= count;
        if count < size || last == i64::MIN {
            break;
        }
        upper = last - 1;
    }
    tx.commit().await?;
    writer.write_all(b"]")?;
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn page_matches_export_and_sees_changes() -> Result<()> {
        let db = crate::core::open_pool(":memory:", 4).await?;
        assert_eq!(db.options().get_max_connections(), 1);
        sqlx::query(
            "WITH RECURSIVE seq(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM seq WHERE n<2100)
            INSERT INTO events(id,at,kind,identity) SELECT n*2,100,'changed','teste' FROM seq",
        )
        .execute(&db)
        .await?;
        let all = response(&db, Page::default()).await?;
        for (limit, before) in [
            (10000, None),
            (1024, Some(3999)),
            (2000, Some(4001)),
            (10, Some(1)),
        ] {
            let page = || Page {
                limit: Some(limit),
                before,
            };
            let mut expected = Vec::new();
            write_events(&db, page(), &mut expected).await?;
            let actual = response(&db, page()).await?;
            assert_eq!(actual, expected);
            if before.is_none() {
                assert_eq!(actual, all);
            }
        }
        sqlx::query("DELETE FROM events WHERE id>=4200")
            .execute(&db)
            .await?;
        let recent = response(
            &db,
            Page {
                limit: Some(1),
                before: None,
            },
        )
        .await?;
        let rows: serde_json::Value = serde_json::from_slice(&recent)?;
        assert_eq!(rows[0]["id"], 4198);
        Ok(())
    }
}
