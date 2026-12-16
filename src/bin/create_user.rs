//! Create a user from the command line, for example the first author or admin:
//!
//!     cargo run --bin create_user -- jsmith@email.com John Smith --author --superuser

use clap::Parser;
use example_for_you::{
    auth::hash_password,
    config::Settings,
    db::{
        self,
        user::{User, UserIn},
    },
};

/// Create a user.
#[derive(Parser)]
struct Args {
    email: String,
    first_name: String,
    last_name: String,
    /// Can create and edit blog posts
    #[arg(long)]
    author: bool,
    /// Can use the site admin pages
    #[arg(long)]
    superuser: bool,
}

#[tokio::main]
async fn main() {
    let args = Args::parse();

    let password = rpassword::prompt_password("Password: ").unwrap();
    if password.len() < 8 || password != rpassword::prompt_password("Password (again): ").unwrap() {
        eprintln!("Passwords must match and be at least 8 characters.");
        std::process::exit(1);
    }

    let settings = Settings::load();
    let pool = db::connect(&settings.database_url).await;
    if User::email_exists(&pool, &args.email).await.unwrap() {
        eprintln!("A user with the email {} already exists.", args.email);
        std::process::exit(1);
    }

    let user = UserIn {
        first_name: args.first_name,
        last_name: args.last_name,
        email: args.email.clone(),
        profile_image: "/static/img/default_profile.png".into(),
        is_superuser: args.superuser,
        is_active: true,
        is_author: args.author,
        is_member: false,
        password: String::new(),
    };
    User::create(&pool, &user, &hash_password(&password)).await.unwrap();
    println!("Created {}.", args.email);
}
