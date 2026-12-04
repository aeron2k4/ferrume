#[path = "../../../samples/canvas/build.rs"]
mod sample;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("target/canvas-sample"));
    println!("{}", sample::build(&output)?.display());
    Ok(())
}
