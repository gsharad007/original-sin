//! Running a helper program: lines in on its input, lines out as it writes
//! them, and stopped as soon as the listener has heard enough.

use sin_cast::SaturatingFrom;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::thread;

/// A program with its arguments, ready to run.
#[derive(Clone, Debug)]
pub struct Process {
    program: OsString,
    args: Vec<OsString>,
}

impl Process {
    /// The program with these arguments.
    pub fn new<A: Into<OsString>>(
        program: impl Into<OsString>,
        args: impl IntoIterator<Item = A>,
    ) -> Self {
        Self { program: program.into(), args: args.into_iter().map(Into::into).collect() }
    }

    /// Windows PowerShell running `script`, as every Windows since 7 has it.
    #[must_use]
    pub fn powershell(script: &str) -> Self {
        let flags = ["-NoLogo", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass"];
        let script = encoded(script);
        let args = flags.into_iter().chain(["-EncodedCommand", script.as_str()]);
        Self::new("powershell.exe", args)
    }

    /// Runs the program with `input`, handing `heard` each line it writes
    /// until `heard` says to stop, when the program is ended. Fails with
    /// what the program said when it could not start or ended badly.
    ///
    /// # Errors
    ///
    /// Fails when the program cannot be started or ends with an error.
    pub fn run(&self, input: &str, heard: &mut dyn FnMut(&str) -> bool) -> Result<(), String> {
        let mut child = self.start()?;
        let writer = child.stdin.take().map(|mut stdin| {
            let input = input.to_owned();
            thread::spawn(move || drop(stdin.write_all(input.as_bytes())))
        });
        let errors = child.stderr.take().map(|mut stderr| {
            thread::spawn(move || {
                let mut said = String::new();
                drop(stderr.read_to_string(&mut said));
                said
            })
        });
        let stopped = listen(&mut child, heard);
        let status = child.wait().map_err(|e| e.to_string())?;
        drop(writer.map(thread::JoinHandle::join));
        let said = errors.and_then(|e| e.join().ok()).unwrap_or_default();
        if stopped || status.success() { Ok(()) } else { Err(reason(&said, status)) }
    }

    fn start(&self) -> Result<Child, String> {
        let mut command = Command::new(&self.program);
        command.args(&self.args).stdin(Stdio::piped()).stdout(Stdio::piped());
        command.stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(NO_WINDOW);
        }
        let name = self.program.to_string_lossy();
        command.spawn().map_err(|e| format!("Could not start {name}: {e}"))
    }
}

/// Hands each line the child writes to `heard`; true when `heard` stopped
/// it.
fn listen(child: &mut Child, heard: &mut dyn FnMut(&str) -> bool) -> bool {
    let Some(stdout) = child.stdout.take() else { return false };
    let mut lines = BufReader::new(stdout);
    let mut line = Vec::new();
    while matches!(lines.read_until(b'\n', &mut line), Ok(read) if read > 0) {
        let text = String::from_utf8_lossy(&line);
        if !heard(text.trim_end_matches(['\r', '\n'])) {
            drop(child.kill());
            return true;
        }
        line.clear();
    }
    false
}

/// The first thing the program said on failing, or how it ended.
fn reason(said: &str, status: std::process::ExitStatus) -> String {
    said.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map_or_else(|| format!("The helper program failed ({status})."), str::to_owned)
}

/// A script as `-EncodedCommand` takes it: UTF-16 little-endian, in base64.
fn encoded(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64(&bytes)
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let word =
            chunk.iter().enumerate().fold(0_u32, |w, (i, b)| w | u32::from(*b) << (16 - 8 * i));
        for at in 0..4 {
            let letter = LETTERS.get(usize::saturating_from(word >> (18 - 6 * at)) & 63);
            text.push(letter.filter(|_| at <= chunk.len()).map_or('=', |&l| char::from(l)));
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str) -> Process {
        Process::new("sh", ["-c", script])
    }

    #[test]
    fn scripts_are_encoded_as_powershell_reads_them() {
        assert_eq!(encoded("ab"), "YQBiAA==");
        assert_eq!(
            (base64(b"M"), base64(b"Ma"), base64(b"Man")),
            ("TQ==".into(), "TWE=".into(), "TWFu".into())
        );
        let shell = Process::powershell("Write-Output 1");
        assert!(shell.args.iter().any(|a| a == "-EncodedCommand"));
    }

    #[test]
    fn lines_go_in_and_come_out_and_failures_say_why() {
        let mut heard = Vec::new();
        let echo = sh("while read l; do echo \"got $l\"; done; echo 'it broke' >&2; exit 3");
        let ended = echo.run("a\nb\n", &mut |line| {
            heard.push(line.to_owned());
            true
        });
        assert_eq!(heard, ["got a", "got b"]);
        assert_eq!(ended, Err("it broke".to_owned()));
        assert!(sh("exit 4").run("", &mut |_| true).is_err_and(|why| why.contains("failed")));
    }

    #[test]
    fn the_listener_can_stop_it_and_a_missing_program_is_reported() {
        let mut count = 0;
        assert_eq!(
            sh("yes").run("", &mut |_| {
                count += 1;
                count < 3
            }),
            Ok(())
        );
        assert_eq!(count, 3);
        let missing = Process::new("no-such-program-here", Vec::<String>::new());
        assert!(
            missing.run("", &mut |_| true).is_err_and(|why| why.starts_with("Could not start"))
        );
    }
}
