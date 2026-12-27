//! Optional local speech. Text always travels on stdin. The controls never
//! modify system output settings. Closing the reader stops only its own job.
use super::settings::Prefs;
use eframe::egui::Context;
use std::io::{self, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;

#[derive(Default)]
pub(super) struct Voice {
    pub(super) enabled: bool,
    pub(super) names: Vec<String>,
    list: Option<mpsc::Receiver<Vec<String>>>,
    child: Option<Child>,
    clip: Option<tempfile::NamedTempFile>,
    pitch: f32,
    pub(super) end: usize,
}

#[cfg(windows)]
fn powershell(script: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let base = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let mut cmd = Command::new(
        std::path::PathBuf::from(base).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
    );
    cmd.creation_flags(0x08000000)
        .args(["-NoProfile", "-NonInteractive", "-Command", script]);
    cmd
}

fn available() -> Vec<String> {
    #[cfg(windows)]
    let mut cmd = powershell(
        r#"[Console]::OutputEncoding=[Text.Encoding]::UTF8;Add-Type -AssemblyName System.Speech; $s=New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.GetInstalledVoices()|Where-Object {$_.Enabled}|ForEach-Object {$_.VoiceInfo.Name}"#,
    );
    #[cfg(not(windows))]
    let mut cmd = {
        let mut list = Command::new("/usr/bin/say");
        list.args(["-v", "?"]);
        list
    };
    let Ok(result) = cmd.stdin(Stdio::null()).stderr(Stdio::null()).output() else {
        return vec![];
    };
    let mut names: Vec<_> = String::from_utf8_lossy(&result.stdout)
        .lines()
        .filter_map(|s| {
            #[cfg(not(windows))]
            let s = s
                .split_once('#')?
                .0
                .trim()
                .rsplit_once(char::is_whitespace)?
                .0;
            let s = s.trim().trim_start_matches('\u{feff}');
            (!s.is_empty()).then(|| s.to_owned())
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

fn launch(cmd: &mut Command, text: &str) -> io::Result<Child> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .stdout(Stdio::null())
        .spawn()?;
    if let Some(mut pipe) = child.stdin.take() {
        // Disable embedded speech-control sequences in untrusted books.
        let s = text.replace(['[', ']'], " ");
        if let Err(e) = pipe.write_all(s.as_bytes()) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
    }
    Ok(child)
}

impl Voice {
    pub(super) fn voices(&mut self, ctx: &Context) -> &[String] {
        if self.list.is_none() && !cfg!(test) {
            let (send, recv) = mpsc::channel();
            let wake = ctx.clone();
            self.list = Some(recv);
            std::thread::spawn(move || {
                let _ = send.send(available());
                wake.request_repaint();
            });
        }
        if let Some(list) = self.list.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.names = list;
        }
        &self.names
    }

    pub(super) fn start(&mut self, s: &str, end: usize, p: &Prefs) -> io::Result<()> {
        self.stop();
        self.end = end;
        self.pitch = p.narration_pitch;
        #[cfg(windows)]
        let mut cmd = {
            // All parameters are data. The command itself is constant.
            let mut say = powershell(
                r#" $ErrorActionPreference='Stop';[Console]::InputEncoding=[Text.Encoding]::UTF8; Add-Type -AssemblyName System.Speech; $s=New-Object System.Speech.Synthesis.SpeechSynthesizer; if($env:BOOK_VOICE){try{$s.SelectVoice($env:BOOK_VOICE)}catch{}};$s.Rate=[int]$env:BOOK_RATE; $b=New-Object System.Speech.Synthesis.PromptBuilder; $b.StartVoice($s.Voice.Name); $b.AppendSsmlMarkup(('<prosody pitch="{0}%">{1}</prosody>' -f $env:BOOK_PITCH,[Security.SecurityElement]::Escape([Console]::In.ReadToEnd())));$b.EndVoice();$s.Speak($b)"#,
            );
            say.env("BOOK_VOICE", &p.narration_voice_id)
                .env("BOOK_RATE", format!("{:.0}", p.narration_rate.log2() * 5.))
                .env(
                    "BOOK_PITCH",
                    format!("{:+.0}", (p.narration_pitch - 1.) * 100.),
                );
            say
        };
        #[cfg(not(windows))]
        let mut cmd = {
            let mut say = Command::new("/usr/bin/say");
            if !p.narration_voice_id.is_empty() {
                let name = p
                    .narration_voice_id
                    .strip_prefix("com.apple.")
                    .map_or(p.narration_voice_id.as_str(), |v| {
                        v.rsplit('.').next().unwrap_or(v)
                    });
                say.arg("-v").arg(name);
            }
            say.arg("-r")
                .arg(format!("{:.0}", 180. * p.narration_rate / self.pitch));
            if self.pitch != 1. {
                let file = tempfile::Builder::new().suffix(".aiff").tempfile()?;
                say.arg("-o").arg(file.path());
                self.clip = Some(file);
            }
            say.args(["-f", "-"]);
            say
        };
        self.child = Some(launch(&mut cmd, s)?);
        Ok(())
    }

    pub(super) fn busy(&mut self) -> io::Result<bool> {
        let Some(child) = self.child.as_mut() else {
            return Ok(false);
        };
        let Some(result) = child.try_wait()? else {
            return Ok(true);
        };
        self.child = None;
        if !result.success() {
            return Err(io::Error::other("Проверьте выбранный голос"));
        }
        if let Some(file) = &self.clip {
            if self.pitch != 0. {
                self.child = Some(
                    Command::new("/usr/bin/afplay")
                        .args(["-q", "1", "-r"])
                        .arg(self.pitch.to_string())
                        .arg(file.path())
                        .stdin(Stdio::null())
                        .stderr(Stdio::null())
                        .stdout(Stdio::null())
                        .spawn()?,
                );
                self.pitch = 0.;
                return Ok(true);
            }
        }
        self.stop();
        Ok(false)
    }

    pub(super) fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.clip = None;
        self.end = 0;
    }
}

impl Drop for Voice {
    fn drop(&mut self) {
        self.stop();
    }
}
