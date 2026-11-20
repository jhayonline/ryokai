use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "wallets")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub currency: String,
    pub balance_pesewas: i64,
    pub low_balance_threshold_pesewas: i64,
    pub unsettled_micropesewas: i64,
    pub usage_settled_through: Option<DateTimeWithTimeZone>,
    pub balance_reconciled_at: Option<DateTimeWithTimeZone>,
    pub low_balance_notified_at: Option<DateTimeWithTimeZone>,
    pub suspended_at: Option<DateTimeWithTimeZone>,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
