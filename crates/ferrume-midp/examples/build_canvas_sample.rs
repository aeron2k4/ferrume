#[path = "../../../samples/canvas/build.rs"]
mod sample;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("target/canvas-sample"));
    let jar = if std::env::args().nth(2).as_deref() == Some("game") {
        sample::build_sample(&output, "game", "GameDemo", "Board")?
    } else {
        sample::build(&output)?
    };
    println!("{}", jar.display());
    Ok(())
}
