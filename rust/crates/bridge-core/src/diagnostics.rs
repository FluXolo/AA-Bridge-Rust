//! Diagnostics, hex previews, frame rate statistics, and thread-safe rotating log writer
//! (`DiagnosticLogger.kt`, `PerfStats.kt`, `ProtocolSniffer.kt`).

use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use chrono::Local;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const MAX_BYTES_PER_FILE: u64 = 4 * 1024 * 1024;

/// Formats up to `max` bytes of `data` as uppercase space-separated hex in brackets,
/// matching `ProtocolSniffer.hexPreview` (`""` when empty, `"[AA BB ...]"` when truncated).
pub fn hex_preview(data: &[u8], max: usize) -> String {
    if data.is_empty() {
        return String::new();
    }
    let count = max.min(data.len());
    let mut hex = String::with_capacity(count * 3);
    for (i, &b) in data[..count].iter().enumerate() {
        if i > 0 {
            hex.push(' ');
        }
        let _ = write!(hex, "{b:02X}");
    }
    if data.len() > max {
        format!("[{hex} ...]")
    } else {
        format!("[{hex}]")
    }
}

/// Sliding 1-second frame rate and bit rate counter (`PerfStats.Rate`).
#[derive(Debug, Clone, Default)]
pub struct FrameRateCounter {
    window_start_ms: i64,
    count: i32,
    bytes: i64,
    fps: f64,
    kbps: f64,
}

impl FrameRateCounter {
    const WINDOW_MS: i64 = 1_000;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, size: usize, now_ms: i64) {
        if self.window_start_ms == 0 {
            self.window_start_ms = now_ms;
        }
        self.count += 1;
        self.bytes += size as i64;
        let elapsed = now_ms - self.window_start_ms;
        if elapsed >= Self::WINDOW_MS {
            self.fps = self.count as f64 * 1000.0 / elapsed as f64;
            self.kbps = self.bytes as f64 * 8.0 / elapsed as f64;
            self.count = 0;
            self.bytes = 0;
            self.window_start_ms = now_ms;
        }
    }

    pub fn fps(&self) -> f64 {
        self.fps
    }

    pub fn kbps(&self) -> f64 {
        self.kbps
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Thread-safe performance telemetry aggregator (`PerfStats.kt`).
pub struct PerfStats {
    epoch: Instant,
    mirror: Mutex<FrameRateCounter>,
    aa: Mutex<FrameRateCounter>,
    mirror_dropped: AtomicU64,
    aa_reconnects: AtomicU64,
    aa_decoder_misses: AtomicU64,
}

impl Default for PerfStats {
    fn default() -> Self {
        Self::new()
    }
}

impl PerfStats {
    pub fn new() -> Self {
        Self {
            epoch: Instant::now(),
            mirror: Mutex::new(FrameRateCounter::new()),
            aa: Mutex::new(FrameRateCounter::new()),
            mirror_dropped: AtomicU64::new(0),
            aa_reconnects: AtomicU64::new(0),
            aa_decoder_misses: AtomicU64::new(0),
        }
    }

    fn now_ms(&self) -> i64 {
        self.epoch.elapsed().as_millis() as i64
    }

    pub fn record_mirror_frame(&self, size: usize) {
        let now = self.now_ms();
        self.mirror
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .record(size, now);
    }

    pub fn record_aa_frame(&self, size: usize) {
        let now = self.now_ms();
        self.aa
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .record(size, now);
    }

    pub fn add_mirror_dropped(&self, delta: u64) {
        self.mirror_dropped.fetch_add(delta, Ordering::Relaxed);
    }

    pub fn inc_aa_reconnects(&self) {
        self.aa_reconnects.fetch_add(1, Ordering::Relaxed);
    }

    pub fn inc_aa_decoder_misses(&self) {
        self.aa_decoder_misses.fetch_add(1, Ordering::Relaxed);
    }

    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        {
            let m = self.mirror.lock().unwrap_or_else(|e| e.into_inner());
            if m.fps() > 0.0 || m.kbps() > 0.0 {
                parts.push(format!("Mirror {:.0}fps/{:.0}kbps", m.fps(), m.kbps()));
            }
        }
        {
            let a = self.aa.lock().unwrap_or_else(|e| e.into_inner());
            if a.fps() > 0.0 || a.kbps() > 0.0 {
                parts.push(format!("AA {:.0}fps/{:.0}kbps", a.fps(), a.kbps()));
            }
        }
        let dropped = self.mirror_dropped.load(Ordering::Relaxed);
        if dropped > 0 {
            parts.push(format!("dropped {dropped}"));
        }
        let reconnects = self.aa_reconnects.load(Ordering::Relaxed);
        if reconnects > 0 {
            parts.push(format!("AA reconnects {reconnects}"));
        }
        let misses = self.aa_decoder_misses.load(Ordering::Relaxed);
        if misses > 0 {
            parts.push(format!("AA decoder misses {misses}"));
        }
        if parts.is_empty() {
            "No active stream".to_string()
        } else {
            parts.join("  ")
        }
    }

    pub fn reset(&self) {
        self.mirror
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .reset();
        self.aa.lock().unwrap_or_else(|e| e.into_inner()).reset();
        self.mirror_dropped.store(0, Ordering::Relaxed);
        self.aa_reconnects.store(0, Ordering::Relaxed);
        self.aa_decoder_misses.store(0, Ordering::Relaxed);
    }
}

enum LogCmd {
    Write(String),
    Flush(mpsc::Sender<Option<PathBuf>>),
    Clear(mpsc::Sender<()>),
    Shutdown,
}

struct WriterState {
    logs_dir: PathBuf,
    current_file: Option<PathBuf>,
    writer: Option<BufWriter<File>>,
    bytes_written: u64,
    roll_seq: u64,
}

impl WriterState {
    fn new(logs_dir: PathBuf) -> Self {
        Self {
            logs_dir,
            current_file: None,
            writer: None,
            bytes_written: 0,
            roll_seq: 0,
        }
    }

    fn ensure_file(&mut self) -> io::Result<&PathBuf> {
        if self.writer.is_some() && self.bytes_written <= MAX_BYTES_PER_FILE {
            if let Some(ref path) = self.current_file {
                return Ok(path);
            }
        }
        if let Some(mut w) = self.writer.take() {
            let _ = w.flush();
        }
        fs::create_dir_all(&self.logs_dir)?;
        let stamp = Local::now().format("%Y%m%d-%H%M%S");
        let base_name = format!("caraalink-{stamp}.log");
        let mut candidate = self.logs_dir.join(&base_name);
        // If rolling over within the same second as the closed file, pick a distinct name
        // so the previous rolled-over log file isn't appended back over 4 MiB immediately.
        if self.current_file.as_ref() == Some(&candidate)
            || (candidate.exists()
                && candidate
                    .metadata()
                    .map(|m| m.len() >= MAX_BYTES_PER_FILE)
                    .unwrap_or(false))
        {
            loop {
                self.roll_seq += 1;
                let alt = self
                    .logs_dir
                    .join(format!("caraalink-{stamp}-{}.log", self.roll_seq));
                if !alt.exists() {
                    candidate = alt;
                    break;
                }
            }
        }
        let existing_len = candidate.metadata().map(|m| m.len()).unwrap_or(0);
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&candidate)?;
        self.bytes_written = existing_len;
        self.writer = Some(BufWriter::new(file));
        self.current_file = Some(candidate);
        Ok(self.current_file.as_ref().expect("just set"))
    }

    fn write_line(&mut self, formatted: &str) {
        if self.ensure_file().is_ok() {
            if let Some(w) = self.writer.as_mut() {
                if w.write_all(formatted.as_bytes()).is_ok() {
                    self.bytes_written += formatted.len() as u64;
                }
            }
        }
    }

    fn flush_current(&mut self) -> Option<PathBuf> {
        let path = self.ensure_file().ok().cloned();
        if let Some(w) = self.writer.as_mut() {
            let _ = w.flush();
        }
        path
    }

    fn clear_all(&mut self) {
        if let Some(mut w) = self.writer.take() {
            let _ = w.flush();
        }
        self.current_file = None;
        self.bytes_written = 0;
        if let Ok(entries) = fs::read_dir(&self.logs_dir) {
            for entry in entries.flatten() {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

/// Rotating, non-blocking diagnostic logger backed by a single writer thread (`DiagnosticLogger.kt`).
pub struct DiagnosticLogger {
    logs_dir: PathBuf,
    tx: mpsc::Sender<LogCmd>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl DiagnosticLogger {
    pub fn new(logs_dir: impl Into<PathBuf>) -> Self {
        let logs_dir = logs_dir.into();
        let (tx, rx) = mpsc::channel::<LogCmd>();
        let worker_dir = logs_dir.clone();
        let handle = thread::Builder::new()
            .name("aabridge-diag-log".to_string())
            .spawn(move || Self::writer_loop(worker_dir, rx))
            .ok();
        Self {
            logs_dir,
            tx,
            worker: Mutex::new(handle),
        }
    }

    fn writer_loop(logs_dir: PathBuf, rx: mpsc::Receiver<LogCmd>) {
        let mut state = WriterState::new(logs_dir);
        while let Ok(cmd) = rx.recv() {
            match cmd {
                LogCmd::Write(line) => {
                    state.write_line(&line);
                    // Drain any immediately queued writes before flushing to batch disk I/O.
                    let mut flush_now = true;
                    while let Ok(next) = rx.try_recv() {
                        match next {
                            LogCmd::Write(more) => state.write_line(&more),
                            LogCmd::Flush(reply) => {
                                let p = state.flush_current();
                                let _ = reply.send(p);
                                flush_now = false;
                            }
                            LogCmd::Clear(reply) => {
                                state.clear_all();
                                let _ = reply.send(());
                                flush_now = false;
                            }
                            LogCmd::Shutdown => {
                                let _ = state.flush_current();
                                return;
                            }
                        }
                    }
                    if flush_now {
                        if let Some(w) = state.writer.as_mut() {
                            let _ = w.flush();
                        }
                    }
                }
                LogCmd::Flush(reply) => {
                    let p = state.flush_current();
                    let _ = reply.send(p);
                }
                LogCmd::Clear(reply) => {
                    state.clear_all();
                    let _ = reply.send(());
                }
                LogCmd::Shutdown => {
                    if let Some(w) = state.writer.as_mut() {
                        let _ = w.flush();
                    }
                    break;
                }
            }
        }
    }

    pub fn logs_dir(&self) -> &Path {
        &self.logs_dir
    }

    pub fn log(&self, tag: &str, line: &str) {
        let ts = Local::now().format("%Y-%m-%dT%H:%M:%S%.3f");
        let formatted = format!("{ts}  [{tag}] {line}\n");
        let _ = self.tx.send(LogCmd::Write(formatted));
    }

    pub fn log_bytes(&self, tag: &str, direction: &str, bytes: &[u8], len: usize) {
        let n = len.min(bytes.len());
        let mut hex = String::with_capacity(n * 3);
        let mut ascii = String::with_capacity(n);
        for &b in &bytes[..n] {
            let _ = write!(hex, "{b:02X} ");
            if (0x20..=0x7e).contains(&b) {
                ascii.push(b as char);
            } else {
                ascii.push('.');
            }
        }
        self.log(tag, &format!("{direction} ({n} bytes): {hex} | {ascii}"));
    }

    pub fn latest_log_file(&self) -> Option<PathBuf> {
        let (rtx, rrx) = mpsc::channel();
        if self.tx.send(LogCmd::Flush(rtx)).is_err() {
            return None;
        }
        rrx.recv_timeout(Duration::from_secs(2)).ok().flatten()
    }

    pub fn zip_all_logs(&self, reports_dir: &Path) -> io::Result<Option<PathBuf>> {
        let _ = self.latest_log_file();
        if !self.logs_dir.exists() {
            return Ok(None);
        }
        let mut files: Vec<PathBuf> = fs::read_dir(&self.logs_dir)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("log"))
            .collect();
        files.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
        if files.is_empty() {
            return Ok(None);
        }

        fs::create_dir_all(reports_dir)?;
        if let Ok(entries) = fs::read_dir(reports_dir) {
            for entry in entries.flatten() {
                let _ = fs::remove_file(entry.path());
            }
        }

        let stamp = Local::now().format("%Y%m%d-%H%M%S");
        let zip_path = reports_dir.join(format!("AABridge-logs-{stamp}.zip"));
        let zip_file = File::create(&zip_path)?;
        let mut zip = ZipWriter::new(zip_file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        for path in files {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            zip.start_file(name, options).map_err(io::Error::other)?;
            let mut src = File::open(&path)?;
            io::copy(&mut src, &mut zip)?;
        }
        zip.finish().map_err(io::Error::other)?;
        Ok(Some(zip_path))
    }

    pub fn clear_all(&self) {
        let (rtx, rrx) = mpsc::channel();
        if self.tx.send(LogCmd::Clear(rtx)).is_ok() {
            let _ = rrx.recv_timeout(Duration::from_secs(2));
        }
    }
}

impl Drop for DiagnosticLogger {
    fn drop(&mut self) {
        let _ = self.tx.send(LogCmd::Shutdown);
        if let Some(handle) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::sync::Arc;
    use std::time::{SystemTime, UNIX_EPOCH};
    use zip::ZipArchive;

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("aabridge_diag_{name}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn hex_preview_formatting() {
        assert_eq!(hex_preview(&[], 8), "");
        assert_eq!(hex_preview(&[0x01, 0xab, 0xff], 8), "[01 AB FF]");
        assert_eq!(hex_preview(&[0x01, 0x02, 0x03], 3), "[01 02 03]");
        assert_eq!(hex_preview(&[0x01, 0x02, 0x03, 0x04], 3), "[01 02 03 ...]");
    }

    #[test]
    fn frame_rate_counter_and_perf_stats_summary() {
        let mut rate = FrameRateCounter::new();
        rate.record(500, 1_000);
        rate.record(500, 1_500);
        assert_eq!(rate.fps(), 0.0);
        rate.record(250, 2_000);
        assert!((rate.fps() - 3.0).abs() < 1e-6);
        assert!((rate.kbps() - 10.0).abs() < 1e-6);

        let stats = PerfStats::new();
        assert_eq!(stats.summary(), "No active stream");
        stats.add_mirror_dropped(2);
        stats.inc_aa_reconnects();
        stats.inc_aa_decoder_misses();
        assert_eq!(
            stats.summary(),
            "dropped 2  AA reconnects 1  AA decoder misses 1"
        );
        stats.reset();
        assert_eq!(stats.summary(), "No active stream");
    }

    #[test]
    fn concurrent_writers_reach_file_in_per_writer_order() {
        let dir = temp_dir("concurrent");
        let logger = Arc::new(DiagnosticLogger::new(&dir));

        let mut handles = Vec::new();
        for t in 0..4 {
            let l = Arc::clone(&logger);
            handles.push(thread::spawn(move || {
                let tag = format!("t{t}");
                for i in 0..500 {
                    l.log(&tag, &format!("line {i}"));
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }

        let log_file = logger.latest_log_file().expect("latest log file");
        let content = fs::read_to_string(&log_file).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        for t in 0..4 {
            let needle = format!("[t{t}] ");
            let mine: Vec<usize> = lines
                .iter()
                .filter(|line| line.contains(&needle))
                .map(|line| {
                    line.split("line ")
                        .nth(1)
                        .unwrap()
                        .parse::<usize>()
                        .unwrap()
                })
                .collect();
            let expected: Vec<usize> = (0..500).collect();
            assert_eq!(mine, expected);
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn log_bytes_zip_and_clear_all() {
        let root = temp_dir("zip_clear");
        let logs = root.join("logs");
        let reports = root.join("reports");
        fs::create_dir_all(&reports).unwrap();
        fs::write(reports.join("stale.zip"), b"old").unwrap();

        let logger = DiagnosticLogger::new(&logs);
        logger.log_bytes("Sniff", "RX", &[0x5A, 0x5A, b'A', 0x00], 4);
        let log_file = logger.latest_log_file().expect("log file");
        let text = fs::read_to_string(&log_file).unwrap();
        assert!(text.contains("[Sniff] RX (4 bytes): 5A 5A 41 00  | ZZA."));

        let zip_path = logger
            .zip_all_logs(&reports)
            .unwrap()
            .expect("zip path created");
        assert!(!reports.join("stale.zip").exists());
        let file = File::open(&zip_path).unwrap();
        let mut archive = ZipArchive::new(file).unwrap();
        assert_eq!(archive.len(), 1);
        let mut entry = archive.by_index(0).unwrap();
        let mut unzipped = String::new();
        entry.read_to_string(&mut unzipped).unwrap();
        assert!(unzipped.contains("ZZA."));
        drop(entry);
        drop(archive);

        logger.clear_all();
        assert_eq!(fs::read_dir(&logs).unwrap().count(), 0);
        logger.log("Test", "after clear");
        let new_file = logger.latest_log_file().unwrap();
        assert!(fs::read_to_string(new_file)
            .unwrap()
            .contains("after clear"));

        drop(logger);
        let _ = fs::remove_dir_all(&root);
    }
}
