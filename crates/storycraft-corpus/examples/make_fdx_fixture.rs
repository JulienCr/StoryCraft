//! Regenerates `fixtures/film-en.fdx` from `fixtures/film-en.fountain` through scriptcraft-fdx.

fn main() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures");
    let src = std::fs::read_to_string(dir.join("film-en.fountain")).expect("read fountain");
    let fdx = scriptcraft_fdx::write(&scriptcraft_fountain::parse(&src));
    std::fs::write(dir.join("film-en.fdx"), fdx.replace("\r\n", "\n")).expect("write fdx");
}
