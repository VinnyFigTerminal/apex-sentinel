//! Retenção global. A limpeza nunca participa da transação de inventário.
use crate::Result;
use sqlx::SqlitePool;

#[derive(Clone, Copy, Default)]
pub struct Retention {
    pub days: u64,
    pub max_events: u64,
}

impl Retention {
    pub async fn apply(self, db: &SqlitePool) -> Result<u64> {
        if self.days == 0 && self.max_events == 0 {
            return Ok(0);
        }
        let now: i64 = sqlx::query_scalar("SELECT unixepoch()")
            .fetch_one(db)
            .await?;
        self.apply_at(db, now).await
    }

    async fn apply_at(self, db: &SqlitePool, now: i64) -> Result<u64> {
        let mut tx = db.begin_with("BEGIN IMMEDIATE").await?;
        let mut removed = 0;
        if self.days > 0 {
            let cutoff = now - i64::try_from(self.days)? * 86400;
            removed += sqlx::query("DELETE FROM events WHERE at < ?")
                .bind(cutoff)
                .execute(&mut *tx)
                .await?
                .rows_affected();
        }
        if self.max_events > 0 {
            let total: i64 = sqlx::query_scalar("SELECT count(*) FROM events")
                .fetch_one(&mut *tx)
                .await?;
            let keep = i64::try_from(self.max_events)?;
            let excess = total - keep;
            if excess > 0 {
                // Localiza a última exclusão pela extremidade mais próxima do índice.
                let (sql, offset) = if excess <= keep {
                    (
                        "SELECT at,id FROM events ORDER BY at,id LIMIT 1 OFFSET ?",
                        excess - 1,
                    )
                } else {
                    (
                        "SELECT at,id FROM events ORDER BY at DESC,id DESC LIMIT 1 OFFSET ?",
                        keep,
                    )
                };
                let (at, id): (Option<i64>, i64) =
                    sqlx::query_as(sql).bind(offset).fetch_one(&mut *tx).await?;
                if let Some(timestamp) = at {
                    removed += sqlx::query("DELETE FROM events WHERE at IS NULL")
                        .execute(&mut *tx)
                        .await?
                        .rows_affected();
                    removed += sqlx::query("DELETE FROM events WHERE at < ?")
                        .bind(timestamp)
                        .execute(&mut *tx)
                        .await?
                        .rows_affected();
                }
                removed += sqlx::query("DELETE FROM events WHERE at IS ? AND id<=?")
                    .bind(at)
                    .bind(id)
                    .execute(&mut *tx)
                    .await?
                    .rows_affected();
            }
        }
        tx.commit().await?;
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{list, open};

    async fn fixture() -> Result<SqlitePool> {
        let db = open(":memory:").await?;
        sqlx::raw_sql(
            "INSERT INTO devices VALUES ('lab','a','192.0.2.1',NULL,'test','reachable',1,2);
            INSERT INTO events(id,at) VALUES (1,13600),(2,99000),(3,13599),(4,99000),(5,80000);",
        )
        .execute(&db)
        .await?;
        Ok(db)
    }
    async fn ids(db: &SqlitePool) -> Result<Vec<i64>> {
        Ok(sqlx::query_scalar("SELECT id FROM events ORDER BY id")
            .fetch_all(db)
            .await?)
    }

    #[tokio::test]
    async fn boundaries_ties_and_preservation() -> Result<()> {
        let db = fixture().await?;
        let before = list(&db, false).await?;
        assert_eq!(Retention::default().apply(&db).await?, 0);
        assert_eq!(
            Retention {
                days: 1,
                max_events: 0
            }
            .apply_at(&db, 100000)
            .await?,
            1
        );
        assert_eq!(ids(&db).await?, [1, 2, 4, 5]);
        let policy = Retention {
            days: 1,
            max_events: 1,
        };
        assert_eq!(policy.apply_at(&db, 100000).await?, 3);
        assert_eq!(ids(&db).await?, [4]);
        assert_eq!(policy.apply_at(&db, 100000).await?, 0);
        assert_eq!(policy.apply_at(&db, 200000).await?, 1);
        assert!(ids(&db).await?.is_empty());
        assert_eq!(list(&db, false).await?, before);
        Ok(())
    }

    #[tokio::test]
    async fn rollback_both_limits() -> Result<()> {
        let db = fixture().await?;
        sqlx::query(
            "CREATE TRIGGER reject BEFORE DELETE ON events WHEN OLD.id=1
            BEGIN SELECT RAISE(ABORT,'synthetic failure'); END",
        )
        .execute(&db)
        .await?;
        let policy = Retention {
            days: 1,
            max_events: 2,
        };
        assert!(policy.apply_at(&db, 100000).await.is_err());
        assert_eq!(ids(&db).await?, [1, 2, 3, 4, 5]);
        sqlx::query("DROP TRIGGER reject").execute(&db).await?;
        assert_eq!(policy.apply_at(&db, 100000).await?, 3);
        assert_eq!(ids(&db).await?, [2, 4]);
        Ok(())
    }
    #[tokio::test]
    async fn small_excess_and_legacy_nulls() -> Result<()> {
        let db = fixture().await?;
        sqlx::query("INSERT INTO events(id,at) VALUES(6,NULL),(7,NULL)")
            .execute(&db)
            .await?;
        for (cap, expected) in [
            (6, vec![1, 2, 3, 4, 5, 7]),
            (4, vec![1, 2, 4, 5]),
            (3, vec![2, 4, 5]),
        ] {
            let policy = Retention {
                days: 0,
                max_events: cap,
            };
            policy.apply(&db).await?;
            assert_eq!(ids(&db).await?, expected);
            assert_eq!(policy.apply(&db).await?, 0);
        }
        Ok(())
    }
}
