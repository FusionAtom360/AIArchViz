//! The texture converter process (spec 10.5, T-511). Run only through
//! `archviz_converters::convert_map`, inside the sandbox.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(archviz_converters::texture_work::run(&args));
}
