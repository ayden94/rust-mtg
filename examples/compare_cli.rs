use serde_json::Value;
use std::env;
use std::error::Error;
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn run(binary: &Path, request: &[u8]) -> Result<(Duration, Value), Box<dyn Error>> {
    let start = Instant::now();
    let mut child = Command::new(binary)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("missing stdin"))?;
    let write = stdin.write_all(request);
    drop(stdin);
    let output = child.wait_with_output()?;
    let duration = start.elapsed();
    write?;
    if !output.status.success() || !output.stderr.is_empty() {
        return Err(format!(
            "{}: {}, stderr: {}",
            binary.display(),
            output.status,
            String::from_utf8_lossy(&output.stderr),
        )
        .into());
    }
    Ok((duration, serde_json::from_slice(&output.stdout)?))
}

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<_> = env::args_os().skip(1).collect();
    let [left, right, request] = arguments.as_slice() else {
        return Err("usage: compare_cli LEFT_BINARY RIGHT_BINARY REQUEST_JSON".into());
    };
    let paths = [Path::new(left), Path::new(right)];
    let input = std::fs::read(request)?;
    let (_, expected) = run(paths[0], &input)?;
    let mut samples = [Vec::with_capacity(100), Vec::with_capacity(100)];
    for round in 0..110 {
        for index in [round % 2, 1 - round % 2] {
            let (duration, response) = run(paths[index], &input)?;
            if response != expected {
                return Err(format!("{}: divergent JSON response", paths[index].display()).into());
            }
            if round >= 10 {
                samples[index].push(duration);
            }
        }
    }
    for (path, durations) in paths.into_iter().zip(&mut samples) {
        durations.sort_unstable();
        let millis = |time: Duration| time.as_secs_f64() * 1000.0;
        let median = (millis(durations[49]) + millis(durations[50])) / 2.0;
        println!(
            "{}: median {median:.2} ms, p95 {:.2} ms",
            path.display(),
            millis(durations[94])
        );
    }
    Ok(())
}
