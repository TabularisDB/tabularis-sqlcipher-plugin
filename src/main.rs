mod connection;
mod crud;
mod metadata;
mod query;
mod rpc;
mod values;

use std::io::{self, BufRead, Write};

fn main() -> io::Result<()> {
    let mut connections = connection::Connections::default();
    let mut output = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        if let Some(response) = rpc::respond(&mut connections, &line) {
            writeln!(output, "{response}")?;
            output.flush()?;
        }
    }
    Ok(())
}
