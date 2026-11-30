//! Pictures of people and workspaces.
//!
//! The browser makes every picture a small PNG before it is sent. [`clean`] does not
//! rely on that: it takes nothing else, and keeps only what draws the picture.

use std::collections::HashMap;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, prelude::Uuid};
use serde_json::json;

use super::{
    Refused, RequestContext,
    audit::{self, AuditAction, AuditEntry},
    workspaces::role_in,
};
use crate::backend::{
    auth::rbac::{self, Capability},
    db::scope::{self, Scope},
};

/// The width and height of every picture.
const SIDE: u32 = 256;
/// The most a picture can be. One of that size without any compression is smaller.
pub const MOST: usize = 300 * 1024;

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The picture with only what draws it: no location, camera or comments. `None` if it
/// is not a PNG of the one size and kind the browser makes.
#[must_use]
pub fn clean(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() > MOST {
        return None;
    }
    let mut rest = bytes.strip_prefix(SIGNATURE)?;
    let mut kept = SIGNATURE.to_vec();
    let mut pixels = false;
    loop {
        let length = usize::try_from(u32::from_be_bytes(rest.get(..4)?.try_into().ok()?)).ok()?;
        // Its length, its name, what is in it, and a checksum.
        let chunk = rest.get(..length.checked_add(12)?)?;
        let (name, data) = (&chunk[4..8], &chunk[8..8 + length]);
        let first = kept.len() == SIGNATURE.len();
        match name {
            b"IHDR" if first && is_small_and_plain(data) => kept.extend_from_slice(chunk),
            b"IDAT" if !first => {
                pixels = true;
                kept.extend_from_slice(chunk);
            }
            b"IEND" if pixels && data.is_empty() => {
                kept.extend_from_slice(chunk);
                return Some(kept);
            }
            // A capital first letter means that it cannot be drawn without this one.
            _ if first || name[0].is_ascii_uppercase() => return None,
            _ => {}
        }
        rest = &rest[chunk.len()..];
    }
}

/// 256 by 256, 8 bits a channel, colour with or without transparency, not interlaced.
fn is_small_and_plain(header: &[u8]) -> bool {
    let side = SIDE.to_be_bytes();
    header.len() == 13
        && header[..4] == side
        && header[4..8] == side
        && header[8] == 8
        && matches!(header[9], 2 | 6)
        && header[10..] == [0, 0, 0]
}

/// The pictures someone sees on every page, each by its version.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pub mine: Option<Uuid>,
    /// By workspace.
    pub logos: HashMap<Uuid, Uuid>,
}

/// # Errors
///
/// Returns the database error if a query fails.
pub async fn seen(db: &DatabaseConnection, user: Uuid) -> loco_rs::Result<Seen> {
    let tx = scope::begin(db, Scope::user(user)).await?;
    let mine = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT version FROM user_avatars WHERE user_id = $1",
            [user.into()],
        ))
        .await?
        .map(|row| row.try_get("", "version"))
        .transpose()?;
    let logos = tx
        .conn()
        .query_all_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT workspace_id AS owner, version FROM workspace_logos",
        ))
        .await?;
    tx.commit().await?;
    Ok(Seen {
        mine,
        logos: versions(&logos)?,
    })
}

/// The pictures of the people who have joined a workspace, by person.
///
/// # Errors
///
/// Returns the database error if the query fails.
pub async fn people(
    db: &DatabaseConnection,
    workspace: Uuid,
    actor: Uuid,
) -> loco_rs::Result<HashMap<Uuid, Uuid>> {
    let tx = scope::begin(db, Scope::workspace(workspace, actor)).await?;
    let rows = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT a.user_id AS owner, a.version FROM user_avatars a
             JOIN members m ON m.user_id = a.user_id
             WHERE m.workspace_id = $1 AND m.accepted_at IS NOT NULL",
            [workspace.into()],
        ))
        .await?;
    tx.commit().await?;
    Ok(versions(&rows)?)
}

fn versions(rows: &[sea_orm::QueryResult]) -> Result<HashMap<Uuid, Uuid>, sea_orm::DbErr> {
    rows.iter()
        .map(|row| Ok((row.try_get("", "owner")?, row.try_get("", "version")?)))
        .collect()
}

/// Whose picture to read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    /// Someone who has joined the workspace.
    Person(Uuid),
    Workspace,
}

/// A picture, for someone who has joined the workspace. `None` if there is none.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn image(
    db: &DatabaseConnection,
    workspace: Uuid,
    actor: Uuid,
    of: Of,
) -> loco_rs::Result<Option<Vec<u8>>> {
    let tx = scope::begin(db, Scope::workspace(workspace, actor)).await?;
    if role_in(&tx, workspace, actor).await?.is_none() {
        return Ok(None);
    }
    let statement = match of {
        Of::Person(person) => Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT a.image FROM user_avatars a
             JOIN members m ON m.user_id = a.user_id
             WHERE a.user_id = $1 AND m.workspace_id = $2 AND m.accepted_at IS NOT NULL",
            [person.into(), workspace.into()],
        ),
        Of::Workspace => Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT image FROM workspace_logos WHERE workspace_id = $1",
            [workspace.into()],
        ),
    };
    let image = tx
        .conn()
        .query_one_raw(statement)
        .await?
        .map(|row| row.try_get("", "image"))
        .transpose()?;
    tx.commit().await?;
    Ok(image)
}

/// Changes someone's own picture, or removes it. Returns the new one's version.
///
/// # Errors
///
/// Returns the database error if it cannot be changed.
pub async fn set_person(
    db: &DatabaseConnection,
    user: Uuid,
    image: Option<Vec<u8>>,
) -> loco_rs::Result<Option<Uuid>> {
    let tx = scope::begin(db, Scope::user(user)).await?;
    let version = match image {
        Some(image) => tx
            .conn()
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "INSERT INTO user_avatars (user_id, version, image) VALUES ($1, gen_random_uuid(), $2)
                 ON CONFLICT (user_id) DO UPDATE
                    SET version = excluded.version, image = excluded.image, updated_at = now()
                 RETURNING version",
                [user.into(), image.into()],
            ))
            .await?
            .map(|row| row.try_get("", "version"))
            .transpose()?,
        None => {
            tx.conn()
                .execute_raw(Statement::from_sql_and_values(
                    DbBackend::Postgres,
                    "DELETE FROM user_avatars WHERE user_id = $1",
                    [user.into()],
                ))
                .await?;
            None
        }
    };
    tx.commit().await?;
    Ok(version)
}

/// Changes a workspace's logo, or removes it, for someone who may rename it. Returns
/// the new one's version.
///
/// # Errors
///
/// Returns the database error if it cannot be changed.
pub async fn set_logo(
    db: &DatabaseConnection,
    workspace: Uuid,
    actor: Uuid,
    image: Option<Vec<u8>>,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<Option<Uuid>, Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace, actor)).await?;
    let Some(role) = role_in(&tx, workspace, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, Capability::WorkspaceUpdate) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    let after = if image.is_some() {
        "changed"
    } else {
        "removed"
    };
    let version = match image {
        Some(image) => tx
            .conn()
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "INSERT INTO workspace_logos (workspace_id, version, image) VALUES ($1, gen_random_uuid(), $2)
                 ON CONFLICT (workspace_id) DO UPDATE
                    SET version = excluded.version, image = excluded.image, updated_at = now()
                 RETURNING version",
                [workspace.into(), image.into()],
            ))
            .await?
            .map(|row| row.try_get("", "version"))
            .transpose()?,
        None => {
            let removed = tx
                .conn()
                .execute_raw(Statement::from_sql_and_values(
                    DbBackend::Postgres,
                    "DELETE FROM workspace_logos WHERE workspace_id = $1",
                    [workspace.into()],
                ))
                .await?;
            if removed.rows_affected() == 0 {
                return Ok(Ok(None));
            }
            None
        }
    };
    audit::record(
        &tx,
        AuditEntry {
            workspace_id: workspace,
            actor_user_id: Some(actor),
            action: AuditAction::WorkspaceLogoChanged,
            subject_type: "Workspace",
            subject_id: Some(workspace),
            before: None,
            after: Some(json!({ "logo": after })),
            request,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(version))
}

#[cfg(test)]
mod tests {
    use super::{MOST, SIGNATURE, clean};

    fn chunk(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let length = u32::try_from(data.len()).unwrap().to_be_bytes();
        [&length[..], name, data, b"sum!"].concat()
    }

    fn header(side: u32, kind: u8) -> Vec<u8> {
        let side = side.to_be_bytes();
        chunk(b"IHDR", &[&side[..], &side, &[8, kind, 0, 0, 0]].concat())
    }

    fn png(chunks: &[Vec<u8>]) -> Vec<u8> {
        [SIGNATURE.to_vec(), chunks.concat()].concat()
    }

    #[test]
    fn only_what_draws_the_picture_is_kept() {
        let (head, pixels, end) = (
            header(256, 6),
            chunk(b"IDAT", b"pixels"),
            chunk(b"IEND", b""),
        );
        let plain = png(&[head.clone(), pixels.clone(), end.clone()]);
        assert_eq!(clean(&plain).as_ref(), Some(&plain));

        let mut full = png(&[
            head,
            chunk(b"eXIf", b"5.6037 N, 0.1870 W"),
            chunk(b"tEXt", b"Author\0Ama"),
            pixels,
            end,
        ]);
        full.extend_from_slice(b"<script>anything after the end</script>");
        assert_eq!(clean(&full), Some(plain));
    }

    #[test]
    fn anything_else_is_refused() {
        let (pixels, end) = (chunk(b"IDAT", b"pixels"), chunk(b"IEND", b""));
        let good = png(&[header(256, 2), pixels.clone(), end.clone()]);
        assert!(clean(&good).is_some());
        for length in 0..good.len() {
            assert!(clean(&good[..length]).is_none(), "cut short at {length}");
        }
        let mut endless = good[..SIGNATURE.len()].to_vec();
        endless.extend_from_slice(b"\xff\xff\xff\xffIHDR");
        for (why, bytes) in [
            ("a page", b"<svg onload=alert(1)>".to_vec()),
            (
                "too wide",
                png(&[header(50_000, 6), pixels.clone(), end.clone()]),
            ),
            (
                "a palette",
                png(&[header(256, 3), pixels.clone(), end.clone()]),
            ),
            ("no header", png(&[pixels.clone(), end.clone()])),
            ("no pixels", png(&[header(256, 6), end.clone()])),
            (
                "two headers",
                png(&[header(256, 6), header(256, 6), pixels.clone(), end.clone()]),
            ),
            (
                "an unknown part it needs",
                png(&[header(256, 6), chunk(b"ABCD", b""), pixels, end.clone()]),
            ),
            (
                "too big",
                png(&[header(256, 6), chunk(b"IDAT", &vec![0; MOST]), end]),
            ),
            ("a length past the end", endless),
        ] {
            assert!(clean(&bytes).is_none(), "{why}");
        }
    }
}
