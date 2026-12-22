//! Device information, ported from the Dibs tools. All of it is read-only except
//! `notify` and `speak`.

use std::io::Read;
use std::process::Command;
use std::process::Stdio;
use std::time::Duration;
use std::time::Instant;

const TIMEOUT: Duration = Duration::from_secs(8);
const MAX_OUTPUT: u64 = 8 * 1024;

/// Runs a program without a shell, with a timeout and a bounded output.
fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("{program}: {err}"))?;
    let stdout = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let mut text = Vec::new();
        if let Some(mut stdout) = stdout {
            let _ = (&mut stdout).take(MAX_OUTPUT).read_to_end(&mut text);
            let _ = std::io::copy(&mut stdout, &mut std::io::sink());
        }
        String::from_utf8_lossy(&text).trim().to_string()
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(status)) => return Err(format!("{program}: {status}")),
            Ok(None) if start.elapsed() < TIMEOUT => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{program}: timed out (is the Termux:API app installed?)"
                ));
            }
            Err(err) => return Err(format!("{program}: {err}")),
        }
    }
    reader.join().map_err(|_| format!("{program}: no output"))
}

pub fn battery() -> Result<String, String> {
    run("termux-battery-status", &[])
}

pub fn thermal() -> Result<String, String> {
    let status = battery()?;
    serde_json::from_str::<serde_json::Value>(&status)
        .ok()
        .and_then(|value| value.get("temperature")?.as_f64())
        .map(|celsius| format!("battery temperature: {celsius:.1} C"))
        .ok_or_else(|| "no temperature in the battery status".to_string())
}

pub fn system() -> Result<String, String> {
    let memory = std::fs::read_to_string("/proc/meminfo")
        .map(|text| text.lines().take(3).collect::<Vec<_>>().join("\n"))
        .unwrap_or_else(|_| "memory: unavailable".to_string());
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let disk = run("df", &["-h", &home]).unwrap_or_else(|err| err);
    let kernel = run("uname", &["-srm"]).unwrap_or_else(|err| err);
    Ok(format!("{kernel}\n{memory}\n{disk}"))
}

pub fn notify(title: &str, content: &str) -> Result<String, String> {
    run(
        "termux-notification",
        &["--title", title, "--content", content],
    )
    .map(|_| "notification sent".to_string())
}

pub fn speak(text: &str) -> Result<String, String> {
    run("termux-tts-speak", &["--", text]).map(|_| "spoken".to_string())
}
