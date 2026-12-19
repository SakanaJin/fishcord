use clap::{Parser, Subcommand};
use dotenvy::dotenv;
use sea_orm::{ActiveModelTrait, ColumnTrait, Database, EntityTrait, QueryFilter, Set};
use sha2::{Digest, Sha256};
use std::env;

use fishcord_backend::entities::user_create_tokens;
use fishcord_backend::auth::new_token;

#[derive(Parser, Debug)]
#[command(name = "fishy", about = "Manage user creation tokens")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Generate a new creation token tied to an email
    Gen {
        /// Email address allowed to redeem this token
        #[arg(short, long)]
        email: String,
    },
    /// Delete existing token(s) associated with an email
    #[command(alias = "rm", alias = "del")]
    Delete {
        /// Email address whose token(s) should be removed
        #[arg(short, long)]
        email: String,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenv().ok();
    let cli = Cli::parse();

    let db_url = env::var("DATABASE_URL")?;
    let db = Database::connect(&db_url).await?;

    match cli.command {
        Commands::Gen { email }=> {
            let email = email.trim().to_lowercase();
            let raw_token = new_token();
            let token_hash = Sha256::digest(raw_token.as_bytes()).to_vec();

            user_create_tokens::ActiveModel {
                email: Set(email.clone()),
                token_hash: Set(token_hash),
                ..Default::default()
            }.insert(&db).await?;

            println!("{email}: {raw_token}");
        }
        Commands::Delete { email } => {
            let email = email.trim().to_lowercase();

            let res = user_create_tokens::Entity::delete_many()
                .filter(user_create_tokens::Column::Email.eq(&email))
                .exec(&db)
                .await?;
            println!("Deleted {} token(s) for {}.", res.rows_affected, email);
        }
    }

    Ok(())
}
