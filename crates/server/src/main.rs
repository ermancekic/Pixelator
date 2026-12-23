//! pixelator: the local service (default), "stdio" for agents over stdin and stdout, with or without that service,
//! "compact" to pack old revisions.
use std::path::PathBuf;

use pixelator::server::{self, DEFAULT_PORT, Options};
use pixelator::store::{Store, announce_service};

fn data_dir() -> PathBuf {
    match std::env::var("PIXELATOR_DATA_DIR") {
        Ok(dir) => std::path::absolute(&dir).unwrap_or_else(|_| PathBuf::from(dir)),
        Err(_) => server::folders().data,
    }
}

fn port() -> Result<u16, String> {
    let Ok(text) = std::env::var("PORT") else {
        return Ok(DEFAULT_PORT);
    };
    let number = pixelator::schema::js_number_from_str(&text);
    if number.fract() != 0.0 || !(1024.0..=65535.0).contains(&number) {
        return Err(format!(
            "PORT must be a whole number from 1024 to 65535, not {text}."
        ));
    }
    Ok(number as u16)
}

async fn serve() -> Result<(), String> {
    let port = port()?;
    let data_dir = data_dir();
    let database = data_dir.join("pixelator.sqlite");
    let options = Options {
        data_dir: data_dir.clone(),
        database_path: None,
        port,
        web_dir: Some(server::folders().web),
    };
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|error| format!("Cannot listen on 127.0.0.1:{port}: {error}"))?;
    let (app, state) = server::create_app(options).map_err(|error| error.to_string())?;
    announce_service(&database.to_string_lossy(), port).map_err(|error| error.to_string())?;
    println!("Pixelator listening at http://127.0.0.1:{port}");
    println!("Projects: {}", data_dir.display());
    server::spawn_session_cleanup(state.clone());
    let stopping = state.clone();
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            server::begin_shutdown(&stopping);
        })
        .await
        .map_err(|error| error.to_string())
}

async fn shutdown_signal() {
    let interrupt = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .expect("signal handler");
        tokio::select! {
            _ = interrupt => {},
            _ = terminate.recv() => {},
        }
    }
    #[cfg(not(unix))]
    {
        let _ = interrupt.await;
    }
}

/// One-time maintenance: revisions written before packed storage stay plain JSON until this rewrites them. Stop the
/// app first and keep a copy of the data folder; older Pixelator versions cannot read packed revisions.
fn compact() -> Result<(), String> {
    let path = data_dir().join("pixelator.sqlite");
    if !path.exists() {
        return Err(format!("No database at {}.", path.display()));
    }
    let megabytes = |bytes: i64| format!("{:.1} MB", bytes as f64 / 1_048_576.0);
    let store =
        Store::open_when_free(&path.to_string_lossy()).map_err(|error| error.to_string())?;
    let (revisions, before, after) = store.compact().map_err(|error| error.to_string())?;
    println!(
        "{}: packed {revisions} revisions, {} -> {}.",
        path.display(),
        megabytes(before),
        megabytes(after)
    );
    Ok(())
}

fn main() {
    let command = std::env::args().nth(1).unwrap_or_else(|| "serve".into());
    let result = match command.as_str() {
        "serve" => tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())
            .and_then(|runtime| runtime.block_on(serve())),
        "stdio" => pixelator::stdio::run(&data_dir()),
        "compact" => compact(),
        other => Err(format!(
            "Unknown command {other}. Use serve (default), stdio or compact."
        )),
    };
    if let Err(message) = result {
        eprintln!("{message}");
        std::process::exit(1);
    }
}
