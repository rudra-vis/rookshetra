// sqlx::migrate! embeds the SQL files at compile time; rebuild when one changes.
fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
