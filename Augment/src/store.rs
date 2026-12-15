//! What is kept, in the tool's database: the tools Augment installed.
//!
//! The proxy beside the program serves it Postgres on the loopback, in
//! three scopes. One is used here: **`Instance`**, this Augment's
//! alone, which goes with the agent it is of.
//!
//! The rules:
//!
//! 1. **A tool Augment installed is one row**: its template's id, and
//!    when. It is what makes the tool Augment's to list and to take
//!    off.
//! 2. **A template is kept once.** Kept again, it is left as it is.
//! 3. **Nothing else is kept**: not the template itself, and not what
//!    the agent has from anyone else.

use chrono::{DateTime, Utc};
use diverge_sdk::container_proxy::inside::{Client, Scope};
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, Row as _};
use tokio::sync::OnceCell;

/// How many times making the table is tried.
const ENSURED: u32 = 3;

/// The tools Augment installed: rules 1 and 2.
pub const INSTALLED: &str = "create table if not exists installed (template text primary key, installed timestamptz not null default now())";

/// One tool Augment installed: rule 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// Its template, by id.
    pub template: String,
    /// When Augment installed it.
    pub installed: DateTime<Utc>,
}

/// What a database's failure says.
pub fn failed(error: sqlx::Error) -> String {
    format!("the database could not be used: {error}")
}

/// What is kept in a test: in memory, and no database.
#[cfg(test)]
#[derive(Default)]
pub struct Memory {
    /// The tools installed, in the order they were.
    pub installed: Vec<Installed>,
    /// Whether everything fails, as a database that cannot be reached.
    pub broken: bool,
}

/// The pool, made and its table ensured on first use. A failure
/// leaves nothing behind, so the next use tries again.
#[derive(Default)]
pub struct Store {
    instance: OnceCell<PgPool>,
    /// In a test, what stands in the database's place.
    #[cfg(test)]
    memory: Option<std::sync::Mutex<Memory>>,
}

impl Store {
    /// A store in memory, for a test.
    #[cfg(test)]
    pub fn memory() -> Store {
        Store { instance: OnceCell::new(), memory: Some(std::sync::Mutex::new(Memory::default())) }
    }

    /// What a test's store holds.
    #[cfg(test)]
    pub fn held(&self) -> std::sync::MutexGuard<'_, Memory> {
        self.memory.as_ref().expect("a store in memory").lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A test's store, where this is one, or the failure it is told to
    /// have.
    #[cfg(test)]
    fn test(&self) -> Option<Result<std::sync::MutexGuard<'_, Memory>, String>> {
        let memory = self.memory.as_ref()?.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        Some(if memory.broken { Err("the database could not be used: it is not there".to_string()) } else { Ok(memory) })
    }

    /// This instance's database.
    async fn instance(&self, client: &Client) -> Result<&PgPool, String> {
        self.instance
            .get_or_try_init(|| async {
                let pool = PgPoolOptions::new().max_connections(4).connect(&client.postgres_url(Scope::Instance)).await?;
                let mut attempt = 1;
                loop {
                    match sqlx::query(INSTALLED).execute(&pool).await {
                        Ok(_) => break,
                        Err(error) if attempt == ENSURED => return Err(error),
                        Err(_) => attempt += 1,
                    }
                }
                Ok(pool)
            })
            .await
            .map_err(failed)
    }

    /// Keep the template `id` as one Augment installed: rules 1 and 2.
    pub async fn keep(&self, client: &Client, id: &str) -> Result<(), String> {
        #[cfg(test)]
        if let Some(memory) = self.test() {
            let mut memory = memory?;
            if !memory.installed.iter().any(|installed| installed.template == id) {
                memory.installed.push(Installed { template: id.to_string(), installed: Utc::now() });
            }
            return Ok(());
        }
        sqlx::query("insert into installed (template) values ($1) on conflict (template) do nothing").bind(id).execute(self.instance(client).await?).await.map_err(failed)?;
        Ok(())
    }

    /// The template `id` is Augment's no longer.
    pub async fn forget(&self, client: &Client, id: &str) -> Result<(), String> {
        #[cfg(test)]
        if let Some(memory) = self.test() {
            memory?.installed.retain(|installed| installed.template != id);
            return Ok(());
        }
        sqlx::query("delete from installed where template = $1").bind(id).execute(self.instance(client).await?).await.map_err(failed)?;
        Ok(())
    }

    /// Every tool Augment installed, the first installed first.
    pub async fn all(&self, client: &Client) -> Result<Vec<Installed>, String> {
        #[cfg(test)]
        if let Some(memory) = self.test() {
            return Ok(memory?.installed.clone());
        }
        let rows = sqlx::query("select template, installed from installed order by installed, template").fetch_all(self.instance(client).await?).await.map_err(failed)?;
        rows.iter().map(|row| Ok(Installed { template: row.try_get("template").map_err(failed)?, installed: row.try_get("installed").map_err(failed)? })).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_installed_is_one_row_by_its_templates_id() {
        assert!(INSTALLED.contains("template text primary key") && INSTALLED.contains("installed timestamptz not null default now()"));
    }

    #[tokio::test]
    async fn a_store_in_memory_keeps_and_forgets_as_the_database_does() {
        let (store, client) = (Store::memory(), Client::new());
        assert_eq!(store.all(&client).await, Ok(Vec::new()));
        store.keep(&client, "ab").await.expect("kept");
        store.keep(&client, "cd").await.expect("kept");
        // Kept again, it is left as it is.
        store.keep(&client, "ab").await.expect("kept");
        assert_eq!(store.all(&client).await.expect("read").iter().map(|installed| installed.template.as_str()).collect::<Vec<_>>(), ["ab", "cd"]);
        store.forget(&client, "ab").await.expect("forgotten");
        store.forget(&client, "never").await.expect("nothing to forget is no failure");
        assert_eq!(store.all(&client).await.expect("read").len(), 1);
        // One that cannot be reached says so of everything.
        store.held().broken = true;
        assert!(store.keep(&client, "ef").await.is_err() && store.forget(&client, "cd").await.is_err() && store.all(&client).await.is_err());
    }
}
