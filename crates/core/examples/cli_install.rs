//! Installs a managed CLI into a tools folder: `cargo run -p mindpalace-core --example cli_install -- <tools dir> <claude|codex>`.
//! For testing the install path without touching the real tools folder.

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(dir), Some(id)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: cli_install <tools dir> <claude|codex>");
        std::process::exit(2);
    };
    let tools = std::path::PathBuf::from(dir);
    let mut last = String::new();
    let r = mindpalace_core::cli_manager::install_cli(&tools, id, &mut |p| {
        let l = p.label();
        if l != last {
            println!("{:?} {}", p.phase, l);
            last = l;
        }
    });
    println!("result: {r:?}");
    println!("managed binary: {:?}", mindpalace_core::provider_status::managed_binary(&tools, id));
}
