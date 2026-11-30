use sea_orm_migration::{prelude::*, sea_orm::sea_query::Table};

use crate::{
    identifiers::PgIdent,
    migration_support::{id, timestamp},
    postgres::{
        CheckConstraintSpec, CommentSpec, CommentTarget, GrantSpec, PolicyCommand, PolicySpec,
        Privilege, add_check_constraint, comment_on, create_policy, enable_rls, forward_only,
        revoke_table,
    },
};

#[derive(DeriveMigrationName)]
pub struct Migration;

struct Picture {
    table: &'static str,
    owner: &'static str,
    owners: &'static str,
    /// Whose it is, and so who may change it.
    own: (&'static str, &'static str),
    /// Who else may see it.
    seen: (&'static str, &'static str),
    size: &'static str,
    comment: &'static str,
}

const PICTURES: [Picture; 2] = [
    Picture {
        table: "user_avatars",
        owner: "user_id",
        owners: "users",
        own: ("user_avatars_own", "user_id = current_user_id()"),
        seen: (
            "user_avatars_of_members",
            "EXISTS (SELECT 1 FROM members m WHERE m.user_id = user_avatars.user_id AND m.workspace_id = current_workspace_id() AND m.accepted_at IS NOT NULL)",
        ),
        size: "user_avatars_size",
        comment: "A person's picture: a 256 by 256 PNG. Seen by people in a workspace they have joined, not one they have only been invited to.",
    },
    Picture {
        table: "workspace_logos",
        owner: "workspace_id",
        owners: "workspaces",
        own: (
            "workspace_logos_in_scope",
            "workspace_id = current_workspace_id()",
        ),
        seen: (
            "workspace_logos_joined",
            "EXISTS (SELECT 1 FROM members m WHERE m.workspace_id = workspace_logos.workspace_id AND m.user_id = current_user_id() AND m.accepted_at IS NOT NULL)",
        ),
        size: "workspace_logos_size",
        comment: "A workspace's logo: a 256 by 256 PNG. Seen by everyone who has joined it.",
    },
];

/// Pictures of people and workspaces. Kept apart from `users` and `workspaces`, which
/// are read far more often than a picture is.
#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for picture in PICTURES {
            let table = PgIdent::new(picture.table)?;
            manager
                .create_table(
                    Table::create()
                        .table(id(picture.table))
                        .col(
                            ColumnDef::new(id(picture.owner))
                                .uuid()
                                .not_null()
                                .primary_key(),
                        )
                        .col(ColumnDef::new(id("version")).uuid().not_null())
                        .col(ColumnDef::new(id("image")).binary().not_null())
                        .col(timestamp("updated_at"))
                        .foreign_key(
                            ForeignKey::create()
                                .from(id(picture.table), id(picture.owner))
                                .to(id(picture.owners), id("id"))
                                .on_delete(ForeignKeyAction::Cascade),
                        )
                        .to_owned(),
                )
                .await?;
            add_check_constraint(
                manager,
                &CheckConstraintSpec {
                    table: table.clone(),
                    name: PgIdent::new(picture.size)?,
                    expression: "octet_length(image) BETWEEN 1 AND 307200",
                },
            )
            .await?;
            enable_rls(manager, &table).await?;
            for (name, command, using, check) in [
                (
                    picture.own.0,
                    PolicyCommand::All,
                    picture.own.1,
                    Some(picture.own.1),
                ),
                (picture.seen.0, PolicyCommand::Select, picture.seen.1, None),
            ] {
                create_policy(
                    manager,
                    &PolicySpec {
                        name: PgIdent::new(name)?,
                        table: table.clone(),
                        command,
                        roles: Vec::new(),
                        using_expression: Some(using),
                        check_expression: check,
                    },
                )
                .await?;
            }
            // Workers bypass row-level security, and none has a use for these.
            revoke_table(
                manager,
                &GrantSpec {
                    privileges: vec![Privilege::Select],
                    tables: vec![table.clone()],
                    roles: [
                        "ryokai_conductor",
                        "ryokai_forge",
                        "ryokai_lens",
                        "ryokai_meter",
                        "ryokai_postman",
                        "ryokai_relay",
                        "ryokai_releaser",
                        "ryokai_steward",
                        "ryokai_treasury",
                        "ryokai_warden",
                    ]
                    .into_iter()
                    .map(PgIdent::new)
                    .collect::<Result<_, _>>()?,
                },
            )
            .await?;
            comment_on(
                manager,
                &CommentSpec {
                    target: CommentTarget::Table(table),
                    text: picture.comment,
                },
            )
            .await?;
        }
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Err(forward_only(self.name()))
    }
}
