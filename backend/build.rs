/// A new migration file rebuilds the binary that embeds them.
fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
