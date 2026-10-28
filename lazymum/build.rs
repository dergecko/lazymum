//! Embeds version information into the Windows executable so it isn't an anonymous binary to virus scanners.

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .compile()
            .expect("the Windows resource compiler should embed the version information");
    }
}
