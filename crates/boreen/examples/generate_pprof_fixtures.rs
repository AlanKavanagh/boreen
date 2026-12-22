#[path = "../tests/support/pprof_fixture.rs"]
mod pprof_fixture;

use std::path::PathBuf;

fn main() {
    let output = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/pprof"));
    std::fs::create_dir_all(&output).expect("create pprof example directory");
    std::fs::write(output.join("base.pprof"), pprof_fixture::base_bytes())
        .expect("write base.pprof");
    std::fs::write(output.join("target.pprof"), pprof_fixture::target_bytes())
        .expect("write target.pprof");
}
