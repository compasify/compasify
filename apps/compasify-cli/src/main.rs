mod app;
use compasify_mcp::{Server, tools};
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "tools".into());
    if command == "app" {
        return app::run(args.collect()).await;
    }
    if command == "tools" {
        println!("{}", serde_json::to_string_pretty(&tools())?);
        return Ok(());
    }
    let mut server = Server::new(
        &std::env::var("COMPASIFY_URL").map_err(|_| "Set COMPASIFY_URL")?,
        std::env::var("COMPASIFY_TOKEN").map_err(|_| "Set COMPASIFY_TOKEN")?,
    )?;
    if command == "stream" {
        let mut once = false;
        let mut last_event_id: Option<i64> = None;
        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--once" => once = true,
                "--last-event-id" => {
                    let raw = args.next().ok_or("Missing value for --last-event-id")?;
                    last_event_id = Some(raw.parse::<i64>().map_err(|_| "Invalid --last-event-id")?);
                }
                _ => return Err(format!("Unknown stream flag: {flag}").into()),
            }
        }
        server
            .stream_events(once, last_event_id, |line| {
                println!("{line}");
                io::stdout().flush()
            })
            .await?;
        return Ok(());
    }
    if command == "stdio" {
        for line in io::stdin().lock().lines() {
            let response = match serde_json::from_str(&line?) {
                Ok(message) => server.rpc(message).await,
                Err(_) => Some(json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}})),
            };
            if let Some(response) = response {
                println!("{response}");
                io::stdout().flush()?;
            }
        }
    } else if command == "batch" {
        let calls: Vec<Value> = serde_json::from_reader(io::stdin().lock())?;
        if calls.len() > 50 {
            return Err("Maximum 50 calls".into());
        }
        for call in calls {
            let name = call["name"].as_str().ok_or("Missing tool name")?;
            let result = server
                .call(name, call.get("arguments").cloned().unwrap_or(json!({})))
                .await?;
            println!("{result}");
        }
    } else {
        let input = args.next().unwrap_or_else(|| "{}".into());
        if args.next().is_some() {
            return Err("Expected a single JSON object".into());
        }
        let result = server.call(&command, serde_json::from_str(&input)?).await?;
        println!("{result}");
    }
    Ok(())
}
