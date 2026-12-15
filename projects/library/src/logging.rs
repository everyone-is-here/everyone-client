// BepInEx owns its own log; calling into managed code from a native thread is
// not safe on Mono, so the library writes its own file.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use log::{LevelFilter, Log, Metadata, Record};

struct FileLogger {
    file: Mutex<File>,
}

impl Log for FileLogger {
    fn enabled(&self, _metadata: &Metadata) -> bool {
        true
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }

        let Ok(mut file) = self.file.lock() else {
            return;
        };

        let line = format!(
            "{} [{}] {}\n",
            unix_millis(),
            record.level(),
            record.args()
        );
        let _ = file.write_all(line.as_bytes());
    }

    fn flush(&self) {
        if let Ok(mut file) = self.file.lock() {
            let _ = file.flush();
        }
    }
}

pub fn init_file() {
    let Ok(directory) = crate::settings::logs_dir() else {
        return;
    };
    if std::fs::create_dir_all(&directory).is_err() {
        return;
    }
    let path = directory.join("everyone-native.log");
    let Ok(file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(Path::new(&path))
    else {
        return;
    };

    let logger: &'static FileLogger = Box::leak(Box::new(FileLogger {
        file: Mutex::new(file),
    }));

    if log::set_logger(logger).is_ok() {
        log::set_max_level(LevelFilter::Debug);
        log::info!(
            "everyone-library starting; logging to {}",
            path.display()
        );
    }
}

fn unix_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}
