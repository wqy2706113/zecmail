use std::{env, time::Duration};
fn main() -> Result<(), String> {
    let addr = env::var("ZSOCIAL_BIND").unwrap_or_else(|_| "127.0.0.1:8791".into());
    let dir = env::var_os("ZSOCIAL_DATA").unwrap_or_else(|| "zsocial-data".into());
    let mut relay =
        zsocial_relay::Relay::bind(addr.parse().map_err(|_| "Bad ZSOCIAL_BIND")?, dir.into())?;
    println!("ZSOCIAL1 listening on {}", relay.address());
    loop {
        relay
            .step(Duration::from_secs(2))
            .map_err(|e| e.to_string())?;
    }
}
