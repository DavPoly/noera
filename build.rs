//! Rebuilds the program when the migrations built into it change.

fn main() {
    println!("cargo::rerun-if-changed=migrations");
}
