use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{entities::users};

// [ users and auth ] ///////////////////////////////////////////////////////////////////////////////////

#[derive(Deserialize, Serialize)]
pub struct UserGetDto {
    pub id: Uuid,
    pub username: String,
    pub display_name: Option<String>,
    pub avatar_key: Option<String>,
    pub is_bot: bool,
    pub created_at: String,
}

impl From<users::Model> for UserGetDto {
    fn from(u: users::Model) -> Self {
        Self {
            id: u.id,
            username: u.username,
            display_name: u.display_name,
            avatar_key: u.avatar_key,
            is_bot: u.is_bot,
            created_at: u.created_at.to_string(),
        }
    }
}

#[derive(Deserialize, Serialize)]
pub struct LoginDto {
    pub email: String,
    pub password: String,
}

#[derive(Deserialize, Serialize)]
pub struct LoginResponseDto {
    pub token: String,
    pub user: UserGetDto,
}