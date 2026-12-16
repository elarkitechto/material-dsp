use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char, c_void},
    io::{self, BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError},
    thread,
    time::{Duration, Instant},
};

const RESPONSE: &str = "@MARFIL-HOST@";
const REPLY_TIMEOUT: Duration = Duration::from_millis(250);
const PLUGIN_TIMEOUT: Duration = Duration::from_secs(75);

pub(crate) fn library_path() -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(format!(
        "{}marfil_host{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    )))
}

struct Native {
    instance: *mut c_void,
    destroy: unsafe extern "C" fn(*mut c_void),
    tick_native: unsafe extern "C" fn(*mut c_void),
    pump: unsafe extern "C" fn(),
    request: unsafe extern "C" fn(*mut c_void, *const c_char) -> *const c_char,
    _library: std::mem::ManuallyDrop<libloading::Library>,
}

impl Native {
    fn open() -> Result<Self, Box<dyn std::error::Error>> {
        let path = library_path()?;
        unsafe {
            let library =
                libloading::Library::new(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let create = *library.get::<unsafe extern "C" fn() -> *mut c_void>(b"marfil_create")?;
            let destroy = *library.get(b"marfil_destroy")?;
            let tick_native = *library.get(b"marfil_tick")?;
            let pump = *library.get(b"marfil_pump")?;
            let request = *library.get(b"marfil_request")?;
            let instance = create();
            if instance.is_null() {
                return Err("Could not initialize the native audio host".into());
            }
            Ok(Self {
                instance,
                destroy,
                tick_native,
                pump,
                request,
                _library: std::mem::ManuallyDrop::new(library),
            })
        }
    }

    fn call(&mut self, request: &str) -> Result<&CStr, Box<dyn std::error::Error>> {
        let request = CString::new(request)?;
        let reply = unsafe { (self.request)(self.instance, request.as_ptr()) };
        if reply.is_null() {
            return Err("The native host returned an invalid response".into());
        }
        Ok(unsafe { CStr::from_ptr(reply) })
    }

    fn tick(&mut self) {
        unsafe {
            (self.pump)();
            (self.tick_native)(self.instance);
        }
    }
}

impl Drop for Native {
    fn drop(&mut self) {
        unsafe { (self.destroy)(self.instance) }
    }
}

pub(crate) fn worker_main() -> Result<(), Box<dyn std::error::Error>> {
    let (send, requests) = mpsc::channel();
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if send.send(line).is_err() {
                break;
            }
        }
        // The UI vanished. Exit even if a plug-in is blocking the message thread.
        std::process::exit(0);
    });
    let mut native = Native::open()?;
    let write_response = |bytes: &[u8]| -> io::Result<()> {
        let mut output = io::stdout().lock();
        let mut message = format!("\n{RESPONSE}").into_bytes();
        message.extend_from_slice(bytes);
        message.push(b'\n');
        output.write_all(&message)?;
        output.flush()
    };
    write_response(br#"{"ready":true}"#)?;
    loop {
        match requests.recv_timeout(Duration::from_millis(5)) {
            Ok(request) => {
                if request == "{\"op\":\"shutdown\"}" {
                    return Ok(());
                }
                let no_reply = serde_json::from_str::<Value>(&request)
                    .is_ok_and(|value| matches!(value["op"].as_str(), Some("note" | "wheel")));
                let reply = native.call(&request);
                if no_reply {
                    continue;
                }
                match reply {
                    Ok(reply) => write_response(reply.to_bytes())?,
                    Err(error) => {
                        write_response(json!({"error":error.to_string()}).to_string().as_bytes())?
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
        native.tick();
    }
}

struct Worker {
    process: Child,
    commands: SyncSender<String>,
    responses: Receiver<Value>,
}

impl Worker {
    fn start() -> Result<Self, Box<dyn std::error::Error>> {
        let mut command = Command::new(std::env::current_exe()?);
        command
            .arg("--audio-host")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut process = command.spawn()?;
        let mut input = process
            .stdin
            .take()
            .ok_or("The audio host has no command pipe")?;
        let (commands, queue) = mpsc::sync_channel::<String>(128);
        thread::spawn(move || {
            for request in queue {
                if writeln!(input, "{request}").is_err() {
                    break;
                }
            }
        });
        let output = process
            .stdout
            .take()
            .ok_or("The audio host has no response pipe")?;
        let (send, responses) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(output).split(b'\n').map_while(Result::ok) {
                if let Some(payload) = line.strip_prefix(RESPONSE.as_bytes())
                    && let Ok(reply) = serde_json::from_slice(&payload)
                    && send.send(reply).is_err()
                {
                    break;
                }
            }
        });
        Ok(Self {
            process,
            commands,
            responses,
        })
    }

    fn send(&self, data: &Value) -> io::Result<()> {
        self.commands
            .try_send(data.to_string())
            .map_err(|error| match error {
                TrySendError::Full(_) => io::ErrorKind::WouldBlock.into(),
                TrySendError::Disconnected(_) => io::ErrorKind::BrokenPipe.into(),
            })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.send(&json!({"op":"shutdown"}));
        let until = Instant::now() + Duration::from_millis(120);
        while self.process.try_wait().ok().flatten().is_none() && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
        if self.process.try_wait().ok().flatten().is_none() {
            let _ = self.process.kill();
        }
        let _ = self.process.wait();
    }
}

struct Pending {
    operation: String,
    description: String,
    since: Instant,
}

pub(crate) struct Host {
    worker: Option<Worker>,
    pending: Option<Pending>,
    status: Value,
    completed: Option<Value>,
    recovery_notice: Option<String>,
    recovery_commands: Vec<Value>,
    active_plugin: String,
    reset_midi: bool,
    next_retry: Instant,
}

impl Host {
    pub(crate) fn open() -> Result<Self, Box<dyn std::error::Error>> {
        let worker = Worker::start()?;
        if worker.responses.recv_timeout(Duration::from_secs(8))?["ready"] != true {
            return Err("The audio host did not start".into());
        }
        Ok(Self {
            worker: Some(worker),
            pending: None,
            status: json!({}),
            completed: None,
            recovery_notice: None,
            recovery_commands: Vec::new(),
            active_plugin: String::new(),
            reset_midi: false,
            next_retry: Instant::now(),
        })
    }

    pub(crate) fn tick(&mut self) {
        if let Some(worker) = self.worker.as_mut() {
            if let Ok(Some(exit)) = worker.process.try_wait() {
                self.failed(&format!("Audio host exited ({exit})"));
                return;
            }
            let Some(pending) = &self.pending else { return };
            match worker.responses.try_recv() {
                Ok(reply) => {
                    let pending = self.pending.take().unwrap();
                    match pending.operation.as_str() {
                        "status" => self.status = reply,
                        "starting" if reply["ready"] == true => {
                            self.recovery_notice = Some(
                                "Audio host restarted. Reload your instrument or session.".into(),
                            );
                        }
                        "load" | "restore" if reply["pending"] != true => {
                            if reply.get("error").is_none() {
                                self.active_plugin = pending.description;
                            }
                            self.completed = Some(reply);
                        }
                        "load" | "restore" => self.active_plugin = pending.description,
                        "edit" if let Some(error) = reply["error"].as_str() => {
                            self.recovery_notice = Some(error.into());
                        }
                        _ => {}
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.failed("Audio host stopped responding")
                }
                Err(mpsc::TryRecvError::Empty) if pending.since.elapsed() > PLUGIN_TIMEOUT => {
                    self.failed("Audio host timed out")
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        } else if Instant::now() >= self.next_retry {
            self.next_retry = Instant::now() + Duration::from_secs(4);
            if let Ok(worker) = Worker::start() {
                self.worker = Some(worker);
                self.pending = Some(Pending {
                    operation: "starting".into(),
                    description: String::new(),
                    since: Instant::now(),
                });
            }
        }
        if self.pending.is_none()
            && self.reset_midi
            && self
                .send(&json!({"op":"panic"}), "recovery", String::new())
                .is_ok()
        {
            self.reset_midi = false;
        }
        if self.pending.is_none() && !self.recovery_commands.is_empty() {
            let request = self.recovery_commands.remove(0);
            let _ = self.send(&request, "recovery", String::new());
        }
    }

    fn failed(&mut self, message: &str) {
        let suspect = self
            .pending
            .take()
            .map(|pending| pending.description)
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| self.active_plugin.clone());
        let notice = if suspect.is_empty() {
            format!("{message}. Restarting audio.")
        } else {
            format!("{message} while running {suspect}. Restarting audio.")
        };
        self.worker = None;
        self.active_plugin.clear();
        self.reset_midi = false;
        self.recovery_notice = Some(notice.clone());
        self.completed = Some(json!({"error":notice}));
        self.status["instrument"] = json!("");
        self.status["session"] = json!("");
        self.status["pressed"] = json!([0, 0, 0, 0]);
        self.status["held"] = json!([0, 0, 0, 0]);
        self.status["meters"] = json!([0, 0]);
        self.status["pluginPeak"] = json!(0);
        self.status["loading"] = json!(false);
        self.next_retry = Instant::now() + Duration::from_millis(500);
    }

    fn send(&mut self, request: &Value, op: &str, description: String) -> Result<(), String> {
        let worker = self.worker.as_mut().ok_or("Audio host is restarting")?;
        #[cfg(windows)]
        if matches!(op, "load" | "restore" | "edit") {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn AllowSetForegroundWindow(process_id: u32) -> i32;
            }
            // A user-triggered load may activate the editor owned by the audio process.
            unsafe {
                AllowSetForegroundWindow(worker.process.id());
            }
        }
        worker.send(request).map_err(|error| error.to_string())?;
        self.pending = Some(Pending {
            operation: op.into(),
            description,
            since: Instant::now(),
        });
        Ok(())
    }

    pub(crate) fn call(&mut self, request: Value) -> Result<Value, String> {
        let operation = request["op"].as_str().unwrap_or_default();
        if operation == "status" {
            if self.pending.is_none() && self.worker.is_some() {
                let _ = self.send(&request, operation, String::new());
            }
            let mut status = self.status.clone();
            if self
                .pending
                .as_ref()
                .is_some_and(|pending| matches!(pending.operation.as_str(), "load" | "restore"))
            {
                status["loading"] = json!(true);
            }
            if let Some(completed) = self.completed.take() {
                status["loadCompletion"] = completed;
            } else {
                self.status["loadCompletion"] = Value::Null;
            }
            if let Some(notice) = self.recovery_notice.take() {
                status["hostNotice"] = json!(notice);
            }
            self.status["learned"] = json!(-1);
            self.status["meters"] = json!([0, 0]);
            self.status["pluginPeak"] = json!(0);
            return Ok(status);
        }
        if matches!(operation, "note" | "wheel") {
            if let Some(worker) = self.worker.as_ref()
                && worker.send(&request).is_err()
            {
                self.reset_midi = true;
            }
            return Ok(json!({}));
        }
        // A routine status poll should never block a user action behind a plug-in load.
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.operation == "status")
        {
            if let Some(worker) = self.worker.as_mut()
                && let Ok(reply) = worker.responses.recv_timeout(Duration::from_millis(25))
            {
                self.status = reply;
                self.pending = None;
            }
        }
        if self.pending.is_some() {
            return Err("Wait for the audio host to finish its current operation".into());
        }
        if matches!(operation, "load" | "restore" | "edit") {
            let name = request["label"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| self.active_plugin.clone());
            self.send(&request, operation, name)?;
            return Ok(json!({"pending":true}));
        }
        self.send(&request, operation, String::new())?;
        let Some(worker) = self.worker.as_mut() else {
            return Err("Audio host is restarting".into());
        };
        let timeout = if matches!(
            operation,
            "devices" | "audio" | "deviceOutputs" | "scan" | "folders" | "save"
        ) {
            Duration::from_secs(3)
        } else {
            REPLY_TIMEOUT
        };
        let reply = match worker.responses.recv_timeout(timeout) {
            Ok(reply) => {
                self.pending = None;
                reply
            }
            Err(RecvTimeoutError::Timeout) => return Err("The audio host is still working".into()),
            Err(RecvTimeoutError::Disconnected) => {
                self.failed("Audio host stopped responding");
                return Err("Audio host stopped responding. Restarting audio.".into());
            }
        };
        if let Some(error) = reply["error"].as_str().filter(|e| !e.is_empty()) {
            return Err(error.into());
        }
        if operation == "unload" {
            self.active_plugin.clear();
        }
        Ok(reply)
    }

    pub(crate) fn restore_after_restart(&mut self, requests: Vec<Value>) {
        self.recovery_commands = requests;
    }
}
