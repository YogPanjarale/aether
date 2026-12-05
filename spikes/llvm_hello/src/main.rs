//! `cargo run -p llvm_hello [out_dir]`: build the hello program and say where it is.

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args().nth(1).unwrap_or_else(|| "llvm_hello_out".into());
    let built = llvm_hello::build(std::path::Path::new(&out))?;
    println!("IR:         {}", built.ir.display());
    println!("object:     {}", built.object.display());
    println!("executable: {}", built.executable.display());
    Ok(())
}
