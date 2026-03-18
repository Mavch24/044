use regex::Regex;
use std::env;
use std::fmt;
use std::io;
use std::process::{Command, Output};


#[derive(Debug)]
pub enum PingError {
    HostNotFound,
    CommandTimeout,
    PermissionDenied,
    OutputParseError(String),
    SystemCommandError(String),
}

impl fmt::Display for PingError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            PingError::HostNotFound => write!(f, "Помилка: Цільовий хост не знайдено або невідомий."),
            PingError::CommandTimeout => write!(f, "Помилка: Час виконання команди вичерпано."),
            PingError::PermissionDenied => write!(f, "Помилка: Відсутні необхідні права для виконання команди ping."),
            PingError::OutputParseError(details) => write!(f, "Помилка парсингу виводу: {}", details),
            PingError::SystemCommandError(details) => write!(f, "Помилка системної команди: {}", details),
        }
    }
}

impl std::error::Error for PingError {}


pub struct PingAdapter {
    target_host: String,
    count: u8,
}

impl PingAdapter {
    pub fn new(target_host: &str, count: u8) -> Self {
        PingAdapter {
            target_host: target_host.to_string(),
            count,
        }
    }

    // Формує команду ping відповідно до поточної ОС
    pub fn get_ping_command(&self) -> Command {
        let mut command = Command::new("ping");

        if cfg!(target_os = "windows") {
            command.arg("-n").arg(self.count.to_string());
        } else if cfg!(target_os = "linux") || cfg!(target_os = "macos") {
            command.arg("-c").arg(self.count.to_string());
        }

        command.arg(&self.target_host);
        command
    }

    pub fn detect_os(&self) -> &'static str {
        if cfg!(target_os = "windows") {
            "windows"
        } else if cfg!(target_os = "linux") {
            "linux"
        } else if cfg!(target_os = "macos") {
            "macos"
        } else {
            "unknown"
        }
    }
}


pub struct OutputParser {
    os_type: &'static str,
    reply_pattern: Regex,
    stats_pattern: Regex,
}

impl OutputParser {
    pub fn new(os_type: &'static str) -> Self {
        // Адаптивні регулярні вирази для різних ОС
        let (reply_str, stats_str) = match os_type {
            "windows" => (
                r"time[=<](\d+)ms",
                r"Sent = (\d+), Received = (\d+)",
            ),
            _ => (
                // Універсальніший паттерн для Linux/macOS
                r"time=([\d.]+) ms",
                r"(\d+) packets transmitted, (\d+) received",
            ),
        };

        OutputParser {
            os_type,
            reply_pattern: Regex::new(reply_str).unwrap(),
            stats_pattern: Regex::new(stats_str).unwrap(),
        }
    }

    pub fn parse_output(&self, output: &str) -> Result<(u32, u32, Vec<f64>), PingError> {
        let mut rtt_times: Vec<f64> = Vec::new();

        // 1. Збираємо всі значення RTT
        for cap in self.reply_pattern.captures_iter(output) {
            if let Some(time_match) = cap.get(1) {
                if let Ok(time) = time_match.as_str().parse::<f64>() {
                    rtt_times.push(time);
                }
            }
        }

        // 2. Витягуємо загальну статистику відправлених/отриманих пакетів
        let mut sent = rtt_times.len() as u32; // Fallback
        let mut received = rtt_times.len() as u32;

        if let Some(caps) = self.stats_pattern.captures(output) {
            if let Some(s) = caps.get(1) {
                sent = s.as_str().parse::<u32>().unwrap_or(sent);
            }
            if let Some(r) = caps.get(2) {
                received = r.as_str().parse::<u32>().unwrap_or(received);
            }
        }

        Ok((sent, received, rtt_times))
    }
}

#[derive(Debug)]
pub struct PingStatistics {
    pub packets_sent: u32,
    pub packets_received: u32,
    pub packet_loss_percent: f64,
    pub min_rtt: f64,
    pub max_rtt: f64,
    pub avg_rtt: f64,
}

pub struct StatisticsCalculator;

impl StatisticsCalculator {
    pub fn calculate_statistics(
        packets_sent: u32,
        packets_received: u32,
        rtt_times: Vec<f64>,
    ) -> Option<PingStatistics> {
        if packets_sent == 0 {
            return None;
        }

        let packets_lost = packets_sent.saturating_sub(packets_received);
        let packet_loss_percent = (packets_lost as f64 / packets_sent as f64) * 100.0;

        let (min_rtt, max_rtt, avg_rtt) = if packets_received > 0 && !rtt_times.is_empty() {
            let min = rtt_times.iter().cloned().fold(f64::INFINITY, f64::min);
            let max = rtt_times.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            let sum: f64 = rtt_times.iter().sum();
            let avg = sum / (rtt_times.len() as f64);
            (min, max, avg)
        } else {
            (0.0, 0.0, 0.0)
        };

        Some(PingStatistics {
            packets_sent,
            packets_received,
            packet_loss_percent,
            min_rtt,
            max_rtt,
            avg_rtt,
        })
    }
}


pub struct ResultPresenter;

impl ResultPresenter {
    pub fn display_results(statistics: &PingStatistics, target_host: &str) {
        println!("\n=== Ping statistics for {} ===", target_host);
        println!(
            "    Packets: Sent = {}, Received = {}, Lost = {} ({:.1}% loss)",
            statistics.packets_sent,
            statistics.packets_received,
            statistics.packets_sent.saturating_sub(statistics.packets_received),
            statistics.packet_loss_percent
        );

        if statistics.packets_received > 0 {
            println!("Approximate round trip times in milli-seconds:");
            println!(
                "    Minimum = {:.1}ms, Maximum = {:.1}ms, Average = {:.1}ms",
                statistics.min_rtt, statistics.max_rtt, statistics.avg_rtt
            );
        }
    }
}


pub fn execute_command(mut command: Command) -> Result<Output, io::Error> {
    command.output()
}


fn main() {
    let args: Vec<String> = env::args().collect();
    
    if args.len() < 2 {
        eprintln!("Використання: cargo run <hostname_or_ip>");
        eprintln!("Приклад: cargo run google.com");
        std::process::exit(1);
    }

    let target_host = &args[1];
    let count: u8 = 4; // Стандартна кількість пакетів

    // 1. Ініціалізація адаптера та формування команди
    let adapter = PingAdapter::new(target_host, count);
    let os_type = adapter.detect_os();
    let command = adapter.get_ping_command();

    println!("Виконується ping до {} (Платформа: {})...", target_host, os_type);

    // 2. Виконання команди
    match execute_command(command) {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);

            if !stderr.is_empty() {
                eprintln!("--- Повідомлення системи ---");
                eprintln!("{}", stderr);
            }

            // 3. Парсинг результатів
            let parser = OutputParser::new(os_type);
            match parser.parse_output(&stdout) {
                Ok((sent, received, rtt_times)) => {
                    // 4. Обчислення статистики
                    if let Some(stats) = StatisticsCalculator::calculate_statistics(sent, received, rtt_times) {
                        // 5. Вивід результату
                        ResultPresenter::display_results(&stats, target_host);
                    } else {
                        eprintln!("Не вдалося обчислити статистику: 0 пакетів відправлено.");
                    }
                }
                Err(e) => eprintln!("{}", e),
            }
        }
        Err(e) => eprintln!("Критична помилка виконання системної команди: {}", e),
    }
}