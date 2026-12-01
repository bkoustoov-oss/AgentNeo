use agentneo::gui::{build_router, SharedSupervisor};
use agentneo::supervisor::Supervisor;
use agentneo::types::{Clearance, ReasoningMode};
use clap::{Parser, Subcommand};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Parser)]
#[command(name = "agentneo", version, about = "AgentNeo — Deterministic, Zero-Copy Reasoning Supervisor")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Launch the AgentNeo Web GUI & Control Plane
    Gui {
        #[arg(long, default_value_t = 8420)]
        port: u16,
        #[arg(long, default_value_t = false)]
        open: bool,
    },
    /// Run a single deterministic question from the CLI
    Ask {
        question: String,
        #[arg(long, default_value = "network_osi")]
        profile: String,
        #[arg(long, default_value = "anomaly")]
        mode: String,
    },
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    match cli.command {
        Commands::Gui { port, open } => {
            let sup: SharedSupervisor = Arc::new(Mutex::new(Supervisor::new(Some("worm_audit.jsonl".into()))));
            let app = build_router(sup);
            let addr = SocketAddr::from(([127, 0, 0, 1], port));
            println!("AgentNeo GUI running at http://{}", addr);
            if open {
                #[cfg(target_os = "windows")]
                let _ = std::process::Command::new("cmd").args(["/C", "start", &format!("http://{}", addr)]).spawn();
                #[cfg(target_os = "macos")]
                let _ = std::process::Command::new("open").arg(format!("http://{}", addr)).spawn();
                #[cfg(target_os = "linux")]
                let _ = std::process::Command::new("xdg-open").arg(format!("http://{}", addr)).spawn();
            }
            let listener = tokio::net::TcpListener::bind(addr).await.expect("bind port");
            axum::serve(listener, app).await.expect("serve");
        }
        Commands::Ask { question, profile, mode } => {
            let mut sup = Supervisor::new(None);
            let _ = sup.set_active_profile(&profile);
            let m = if mode == "audit" { ReasoningMode::Audit } else { ReasoningMode::Anomaly };
            let resp = sup.ask("cli", &question, m, Clearance::Internal).await;
            println!("{}", serde_json::to_string_pretty(&resp).unwrap());
        }
    }
}
