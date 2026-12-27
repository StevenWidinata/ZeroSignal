// Rebuild when a migration is added or changed: `sqlx::migrate!` embeds the
// folder at compile time, and cargo doesn't watch it on its own.
fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
