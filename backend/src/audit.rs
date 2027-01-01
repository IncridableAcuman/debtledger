use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

/// Append an audit record inside the caller's DB transaction.
pub async fn record(
    conn: &mut PgConnection,
    shop_id: Option<Uuid>,
    user_id: Option<Uuid>,
    action: &str,
    entity: &str,
    entity_id: Option<Uuid>,
    details: Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO audit_logs (id, shop_id, user_id, action, entity, entity_id, details)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(Uuid::new_v4())
    .bind(shop_id)
    .bind(user_id)
    .bind(action)
    .bind(entity)
    .bind(entity_id)
    .bind(details)
    .execute(conn)
    .await?;
    Ok(())
}
