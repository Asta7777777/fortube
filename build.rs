fn main() {
    println!("cargo:rerun-if-changed=assets/ForTube.ico");
    println!("cargo:rerun-if-changed=src/ForTube.rc");
    println!("cargo:rerun-if-changed=src/ForTube.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        embed_resource::compile("src/ForTube.rc", embed_resource::NONE)
            .manifest_required()
            .expect("Windows resource compilation");
    }
}
