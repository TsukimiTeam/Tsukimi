use std::sync::Arc;

use serde_json::{Value, json};
use sqlx::Row;
use tokio::{sync::mpsc, task::JoinHandle};

use crate::{
    CoreError, Engine, Result, instance_types::LogPolicy, instances::detail, model::page_query,
    now, record,
};

const LOG_CHUNK: usize = 2048;

struct Decoder {
    remainder: Vec<u8>,
    credentials: Vec<String>,
}

impl Decoder {
    fn push(&mut self, bytes: &[u8], end: bool) -> Vec<String> {
        self.remainder.extend_from_slice(bytes);
        let mut text = String::new();
        let mut remaining = self.remainder.as_slice();
        if !self.credentials.is_empty() {
            let mut safe = Vec::with_capacity(remaining.len());
            while !remaining.is_empty() {
                if let Some(secret) = self
                    .credentials
                    .iter()
                    .find(|secret| remaining.starts_with(secret.as_bytes()))
                {
                    safe.extend_from_slice(b"[redacted]");
                    remaining = &remaining[secret.len()..];
                } else if self
                    .credentials
                    .iter()
                    .any(|secret| secret.as_bytes().starts_with(remaining))
                {
                    break;
                } else {
                    safe.push(remaining[0]);
                    remaining = &remaining[1..];
                }
            }
            let held = remaining.to_vec();
            let tail = append_utf8(&mut text, &safe, end);
            self.remainder = tail.to_vec();
            if !end {
                self.remainder.extend_from_slice(&held);
            }
        } else {
            let tail = append_utf8(&mut text, remaining, end);
            self.remainder = tail.to_vec();
        }
        let mut chunks = Vec::new();
        let mut rest = text.as_str();
        while !rest.is_empty() {
            let boundary = rest.floor_char_boundary(rest.len().min(LOG_CHUNK));
            let (head, tail) = rest.split_at(boundary);
            chunks.push(head.to_string());
            rest = tail;
        }
        chunks
    }
}

fn append_utf8<'input>(text: &mut String, mut input: &'input [u8], end: bool) -> &'input [u8] {
    loop {
        match std::str::from_utf8(input) {
            Ok(valid) => {
                text.push_str(valid);
                return &[];
            }
            Err(error) => {
                let (valid, next) = input.split_at(error.valid_up_to());
                text.push_str(std::str::from_utf8(valid).unwrap_or_default());
                if let Some(length) = error.error_len() {
                    text.push('\u{fffd}');
                    input = &next[length..];
                } else if end {
                    text.push('\u{fffd}');
                    return &[];
                } else {
                    return next;
                }
            }
        }
    }
}

impl Engine {
    pub(crate) fn consume_logs(
        &self,
        id: String,
        session: String,
        policy: LogPolicy,
        credentials: Vec<String>,
        mut output: mpsc::Receiver<Vec<u8>>,
    ) -> JoinHandle<()> {
        let weak = Arc::downgrade(&self.inner);
        tokio::spawn(async move {
            let mut decoder = Decoder {
                remainder: Vec::new(),
                credentials: credentials
                    .into_iter()
                    .filter(|credential| !credential.is_empty())
                    .collect(),
            };
            loop {
                let next = output.recv().await;
                let Some(inner) = weak.upgrade() else {
                    break;
                };
                let engine = Engine { inner };
                let mut chunks = decoder.push(next.as_deref().unwrap_or_default(), next.is_none());
                if next.is_some() {
                    for _ in 0..7 {
                        let Ok(bytes) = output.try_recv() else {
                            break;
                        };
                        chunks.extend(decoder.push(&bytes, false));
                    }
                }
                if !chunks.is_empty()
                    && let Err(error) = engine.store_logs(&id, &session, &policy, chunks).await
                {
                    tracing::error!(code = %error.code, instance_id = %id, "Instance log storage failed");
                    engine.log_loss(&id, &session).await;
                    break;
                }
                if next.is_none() {
                    break;
                }
            }
        })
    }

    async fn log_loss(&self, id: &str, session: &str) {
        let _guard = self.inner.writer.lock().await;
        if let Ok(mut transaction) = self.pool().begin().await
            && record(
                &mut transaction,
                "local",
                "instance.logStorageFailed",
                Some(id),
                None,
                json!({"sessionId":session}),
            )
            .await
            .is_ok()
        {
            let _ = transaction.commit().await;
        }
    }

    async fn store_logs(
        &self,
        id: &str,
        session: &str,
        policy: &LogPolicy,
        chunks: Vec<String>,
    ) -> Result<()> {
        let _guard = self.inner.writer.lock().await;
        let mut transaction = self.pool().begin().await?;
        let at = now();
        for text in chunks {
            sqlx::query("INSERT INTO instance_logs(instance_id,session_id,timestamp,stream,text,bytes) VALUES (?,?,?,'pty',?,?)")
                .bind(id).bind(session).bind(at).bind(&text).bind(text.len() as i64).execute(&mut *transaction).await?;
        }
        let removed: Option<i64> = sqlx::query_scalar("SELECT MAX(seq) FROM (SELECT seq, ROW_NUMBER() OVER (ORDER BY seq DESC) AS position, SUM(bytes) OVER (ORDER BY seq DESC ROWS UNBOUNDED PRECEDING) AS total FROM instance_logs WHERE instance_id=?) WHERE position>? OR total>?")
            .bind(id).bind(i64::from(policy.max_rows)).bind(policy.max_bytes as i64).fetch_one(&mut *transaction).await?;
        if let Some(removed) = removed {
            sqlx::query("DELETE FROM instance_logs WHERE instance_id=? AND seq<=?")
                .bind(id)
                .bind(removed)
                .execute(&mut *transaction)
                .await?;
            sqlx::query("UPDATE instance_details SET logs_pruned_through=MAX(logs_pruned_through,?) WHERE instance_id=?")
                .bind(removed).bind(id).execute(&mut *transaction).await?;
        }
        transaction.commit().await?;
        Ok(())
    }

    pub(crate) async fn read_instance_logs(&self, id: &str, query: &str) -> Result<Value> {
        let (after, limit) = page_query(query)?;
        if limit > 64 {
            return Err(CoreError::invalid(
                "At most 64 instance log chunks may be read at once",
            ));
        }
        let mut transaction = self.pool().begin().await?;
        let detail = detail(&mut transaction, id).await?;
        let pruned: i64 = detail.try_get("logs_pruned_through")?;
        let earliest: Option<i64> =
            sqlx::query_scalar("SELECT MIN(seq) FROM instance_logs WHERE instance_id=?")
                .bind(id)
                .fetch_one(&mut *transaction)
                .await?;
        let latest: i64 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(seq), ?) FROM instance_logs WHERE instance_id=?",
        )
        .bind(pruned)
        .bind(id)
        .fetch_one(&mut *transaction)
        .await?;
        if after > latest {
            return Err(CoreError::conflict(
                "RESYNC_REQUIRED",
                "The log cursor is ahead of this instance",
            ));
        }
        let gap = after < pruned;
        let mut rows = sqlx::query("SELECT seq,session_id,timestamp,stream,text FROM instance_logs WHERE instance_id=? AND seq>? ORDER BY seq LIMIT ?")
            .bind(id).bind(after).bind(limit + 1).fetch_all(&mut *transaction).await?;
        let has_more = rows.len() > limit as usize;
        rows.truncate(limit as usize);
        let cursor = rows
            .last()
            .map(|row| row.get::<i64, _>("seq"))
            .unwrap_or(after.max(pruned));
        let items: Vec<_> = rows.iter().map(|row| json!({
            "seq":row.get::<i64,_>("seq"), "sessionId":row.get::<String,_>("session_id"),
            "timestamp":row.get::<i64,_>("timestamp"), "stream":row.get::<String,_>("stream"), "text":row.get::<String,_>("text")
        })).collect();
        transaction.commit().await?;
        Ok(
            json!({"items":items,"cursor":cursor,"hasMore":has_more,"earliestSeq":earliest,"gap":gap}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::Decoder;

    #[test]
    fn split_utf8_and_split_credential_are_handled_without_dropping_ansi() {
        let mut decoder = Decoder {
            remainder: Vec::new(),
            credentials: vec!["deadbeef".into(), "different-token".into()],
        };
        let first = "\u{1b}[32m中文dead".as_bytes();
        let mut chunks = decoder.push(&first[..6], false);
        chunks.extend(decoder.push(&first[6..], false));
        chunks.extend(decoder.push(b"beef\x1b[0m\n", false));
        chunks.extend(decoder.push(&[], true));
        assert_eq!(chunks.join(""), "\u{1b}[32m中文[redacted]\u{1b}[0m\n");
    }
}
