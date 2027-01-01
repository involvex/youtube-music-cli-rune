use crate::PlayerError;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::fs::OpenOptions;
#[cfg(unix)]
use std::os::unix::net::UnixStream;

pub struct IpcClient {
    #[cfg(windows)]
    file: std::fs::File,
    #[cfg(unix)]
    stream: UnixStream,
}

impl IpcClient {
    pub fn connect(path: &str, timeout: Duration) -> Result<Self, PlayerError> {
        let start = Instant::now();
        loop {
            match Self::try_connect(path) {
                Ok(client) => return Ok(client),
                Err(err) => {
                    if start.elapsed() > timeout {
                        return Err(err);
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }

    fn try_connect(path: &str) -> Result<Self, PlayerError> {
        #[cfg(windows)]
        {
            let file = OpenOptions::new().read(true).write(true).open(path)?;
            Ok(Self { file })
        }
        #[cfg(unix)]
        {
            let stream = UnixStream::connect(path)?;
            stream.set_nonblocking(false)?;
            Ok(Self { stream })
        }
    }

    fn writer(&mut self) -> &mut dyn Write {
        #[cfg(windows)]
        {
            &mut self.file
        }
        #[cfg(unix)]
        {
            &mut self.stream
        }
    }

    fn reader_clone(&self) -> Result<Box<dyn BufRead>, PlayerError> {
        #[cfg(windows)]
        {
            Ok(Box::new(BufReader::new(self.file.try_clone()?)))
        }
        #[cfg(unix)]
        {
            Ok(Box::new(BufReader::new(self.stream.try_clone()?)))
        }
    }

    pub fn command(&mut self, args: Value) -> Result<Value, PlayerError> {
        let payload = json!({ "command": args });
        let line = format!("{payload}\n");
        self.writer().write_all(line.as_bytes())?;
        self.writer().flush()?;
        self.read_reply()
    }

    fn read_reply(&mut self) -> Result<Value, PlayerError> {
        let mut reader = self.reader_clone()?;
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if Instant::now() > deadline {
                return Err(PlayerError::Message("mpv ipc reply timeout".into()));
            }
            let mut line = String::new();
            let n = reader.read_line(&mut line)?;
            if n == 0 {
                return Err(PlayerError::Message("mpv ipc closed".into()));
            }
            let value: Value = serde_json::from_str(line.trim()).unwrap_or(Value::Null);
            if value.get("event").is_some() {
                continue;
            }
            if value.get("error").is_some()
                || value.get("request_id").is_some()
                || value.get("data").is_some()
            {
                return Ok(value);
            }
        }
    }

    pub fn set_property(&mut self, name: &str, value: Value) -> Result<(), PlayerError> {
        self.command(json!(["set_property", name, value]))?;
        Ok(())
    }

    pub fn get_property(&mut self, name: &str) -> Result<Value, PlayerError> {
        let reply = self.command(json!(["get_property", name]))?;
        Ok(reply.get("data").cloned().unwrap_or(Value::Null))
    }

    pub fn loadfile(&mut self, url: &str, start: Option<f64>) -> Result<(), PlayerError> {
        if let Some(offset) = start.filter(|s| *s > 0.5) {
            self.command(json!([
                "loadfile",
                url,
                "replace",
                format!("start={offset}")
            ]))?;
        } else {
            self.command(json!(["loadfile", url, "replace"]))?;
        }
        Ok(())
    }

    pub fn observe(&mut self) -> Result<(), PlayerError> {
        // Drain each reply before sending the next command: undrained
        // observe replies would otherwise be consumed as the reply to the
        // next get_property call, misaligning every later read.
        for (id, name) in [
            (1, "time-pos"),
            (2, "pause"),
            (3, "duration"),
            (4, "volume"),
            (5, "eof-reached"),
        ] {
            let payload = json!({ "command": ["observe_property", id, name] });
            let line = format!("{payload}\n");
            self.writer().write_all(line.as_bytes())?;
            self.writer().flush()?;
            let _ = self.read_reply();
        }
        Ok(())
    }
}

pub fn ipc_path(pid: u32, session: u64) -> String {
    if cfg!(windows) {
        format!(r"\\.\pipe\mpvsocket-{pid}-{session}")
    } else {
        std::env::temp_dir()
            .join(format!("mpvsocket-{pid}-{session}"))
            .to_string_lossy()
            .into()
    }
}
