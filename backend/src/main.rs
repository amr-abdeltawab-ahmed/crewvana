use std::{env, io, net::SocketAddr};

use crewvana::{
    App, Config, openapi, router,
    service::{Error, auth, secrets::Key, seed},
    worker,
};
use lettre::{AsyncSmtpTransport, Tokio1Executor, message::Mailbox};
use sqlx::postgres::PgPoolOptions;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

const PORT: u16 = 8080;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    match env::args().nth(1).as_deref().unwrap_or("serve") {
        "serve" => serve().await,
        "migrate" => connect().await.map(drop),
        "openapi" => {
            println!("{}", openapi().to_pretty_json()?);
            Ok(())
        }
        "health" => Ok(health().await?),
        "seed" => demo_data().await,
        "reset-link" => reset_link(env::args().nth(2).unwrap_or_default()).await,
        other => anyhow::bail!(
            "unknown command {other}: use serve, migrate, openapi, health, seed or reset-link <email>"
        ),
    }
}

/// The pool, with the database brought up to date.
async fn connect() -> anyhow::Result<sqlx::PgPool> {
    let url = env::var("DATABASE_URL").map_err(|_| anyhow::anyhow!("DATABASE_URL is not set"))?;
    let db = PgPoolOptions::new()
        .max_connections(10)
        .connect(&url)
        .await?;
    sqlx::migrate!().run(&db).await?;
    Ok(db)
}

/// Reads the environment, and reports every problem in it at once.
fn configuration() -> anyhow::Result<(Config, Option<worker::Smtp>)> {
    let var = |name: &str| env::var(name).unwrap_or_default();
    let mut problems = Vec::new();

    let url = var("APP_URL").trim_end_matches('/').to_owned();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        problems.push("APP_URL must start with http:// or https://");
    }
    let key = Key::from_hex(&var("ENCRYPTION_KEY"));
    if key.is_none() {
        problems.push("ENCRYPTION_KEY must be 64 hexadecimal digits: openssl rand -hex 32");
    }
    let mut smtp = None;
    let server = var("SMTP_URL");
    if !server.is_empty() {
        let transport = AsyncSmtpTransport::<Tokio1Executor>::from_url(&server);
        let from = var("SMTP_FROM").parse::<Mailbox>();
        match (transport, from) {
            (Ok(transport), Ok(from)) => {
                let transport = transport.build();
                smtp = Some(worker::Smtp { transport, from });
            }
            (transport, from) => {
                if transport.is_err() {
                    problems.push("SMTP_URL is not a valid smtp:// or smtps:// address");
                }
                if from.is_err() {
                    problems.push("SMTP_FROM must be an email address");
                }
            }
        }
    }
    match key {
        Some(key) if problems.is_empty() => {
            let config = Config {
                url,
                trust_proxy: var("TRUST_PROXY") == "true",
                mail: smtp.is_some(),
                key,
            };
            Ok((config, smtp))
        }
        _ => anyhow::bail!("configuration: {}", problems.join("; ")),
    }
}

/// Prints a one-hour reset link: the way back for a locked-out admin when no email is set up.
async fn reset_link(email: String) -> anyhow::Result<()> {
    let app = App::new(connect().await?, configuration()?.0);
    match auth::reset_link(&app, &email).await {
        Ok(link) => println!("{link}"),
        Err(Error::NotFound) => anyhow::bail!("no active account with the email {email:?}"),
        Err(error) => anyhow::bail!("{error:?}"),
    }
    Ok(())
}

/// Demo data, only into an empty database. A password that was made up is printed once.
async fn demo_data() -> anyhow::Result<()> {
    let config = configuration()?.0;
    let given = env::var("DEMO_PASSWORD").ok().filter(|p| !p.is_empty());
    let password = given
        .clone()
        .unwrap_or_else(|| format!("{:024x}", rand::random::<u128>() >> 32));
    match seed::run(&connect().await?, config, &password).await {
        Ok(()) => {}
        Err(Error::Conflict("already_set_up")) => {
            anyhow::bail!("seed fills an empty database only; this one has a company already")
        }
        Err(error) => anyhow::bail!("{error:?}"),
    }
    println!("Demo data is in. Sign in as hr@, manager@ or employee@example.com.");
    match given {
        Some(_) => println!("Their password is the one in DEMO_PASSWORD."),
        None => println!("Their password, shown only now: {password}"),
    }
    Ok(())
}

async fn serve() -> anyhow::Result<()> {
    tracing_subscriber::fmt().with_ansi(false).init();
    let (config, smtp) = configuration()?;
    let db = connect().await?;
    tokio::spawn(worker::run(db.clone(), smtp));
    let app = App::new(db, config);
    let static_dir = env::var("STATIC_DIR").unwrap_or_else(|_| "/static".into());
    let listener = TcpListener::bind(("0.0.0.0", PORT)).await?;
    tracing::info!("listening on port {PORT}");
    let service = router(app, &static_dir).into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, service)
        .with_graceful_shutdown(stopped())
        .await?;
    Ok(())
}

async fn stopped() {
    use tokio::signal::unix::{SignalKind, signal};
    let mut terminate = signal(SignalKind::terminate()).expect("signal handler");
    tokio::select! {
        _ = terminate.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}

/// Asks the running server for /healthz; the runtime image has no curl.
async fn health() -> io::Result<()> {
    let mut stream = TcpStream::connect(("127.0.0.1", PORT)).await?;
    stream
        .write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await?;
    match answer.starts_with("HTTP/1.1 200") {
        true => Ok(()),
        false => Err(io::Error::other("unhealthy")),
    }
}
