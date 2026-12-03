fn main() {
    // `db::migrations!` embeds this directory, so a new migration file needs a rebuild.
    println!("cargo::rerun-if-changed=database/migrations");
}
