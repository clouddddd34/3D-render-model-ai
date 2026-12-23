fn main() {
    // Keep LibTorch's CUDA registrations even when tch calls only the generic tensor API.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/INCLUDE:?warp_size@cuda@at@@YAHXZ");
    }
}
