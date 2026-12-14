#[path = "../../../samples/canvas/build.rs"]
mod sample;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1).peekable();
    if args.peek().is_some_and(|arg| arg == "--screens") {
        args.next();
        let output = args
            .next()
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| "target/screens-sample".into());
        println!(
            "{}",
            sample::build_demo(&output, "screens", "ScreensDemo", "Screens")?.display()
        );
        return Ok(());
    }
    let output = args
        .next()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("target/canvas-sample"));
    println!("{}", sample::build(&output)?.display());
    Ok(())
}
