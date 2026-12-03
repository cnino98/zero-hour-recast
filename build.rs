fn main() {
    println!("cargo::rerun-if-env-changed=GENERALS_LOCAL_VALIDATION");
    if std::env::var_os("GENERALS_LOCAL_VALIDATION").is_some_and(|path| !path.is_empty()) {
        println!("cargo::rustc-cfg=local_validation");
    }
}
