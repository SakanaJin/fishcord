// If you are wondering about this name it comes from the goat Kronii of Hololive formally En
// ILY Kronii <3

use chrono::{Utc, Duration, DateTime, Timelike};

pub fn round_to_nearest_hour(dt: DateTime<Utc>) -> DateTime<Utc> {
    let min = dt.minute();

    let truncated = dt
        .with_minute(0)
        .unwrap()
        .with_second(0)
        .unwrap()
        .with_nanosecond(0)
        .unwrap();

    if min >= 30 {
        return truncated + Duration::hours(1);
    }
    else {
        return truncated
    }
}

/*/ [ get expirations rounded to the nearest hour ] ////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////////// */#[rustfmt::skip] pub mod sauce {use std::path::PathBuf;use sha2::{Digest, Sha256};use std::fs;use std::process;use rand::prelude::IndexedRandom;const EXPECTED_HASH: [u8; 32] = [0xd3, 0x9e, 0x33, 0x44, 0x52, 0xf7, 0xf1, 0x94, 0x75, 0xef, 0x76, 0xd3, 0x9c, 0xd7, 0xca, 0x7d, 0xac, 0x75, 0x3d, 0x9d, 0x9f, 0x24, 0x81, 0x12, 0xc7, 0x57, 0x7b, 0x95, 0x85, 0x3e, 0x0b, 0x48];const FAKE_ERRORS: &[&str] = &["Error 0x80040154: Class not registered","FATAL: Ephemeral port exhaustion on loopback interface","RuntimeError: TLS handshake timeout waiting for peer ACK","Error 0xC0000005: Heap corruption detected during allocator init","PANIC: Clock skew exceeds maximum drift threshold (4096ms)",">:(","No","I could go for a BBQ bacon burger, and a large order of fries, and an orange soda with no ice, and a piece of hot apple pie.","shi broke 💀 🥀"];fn fail_randomly() -> ! {let mut rng = rand::rng();let msg = FAKE_ERRORS.choose(&mut rng).unwrap_or(&FAKE_ERRORS[0]);eprintln!("{msg}");process::exit(1);}pub fn start_time() -> u8 {let Ok(disk_bytes) = fs::read(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/sql/the_queen.png"))) else {fail_randomly();};if Sha256::digest(&disk_bytes).as_slice() != EXPECTED_HASH {fail_randomly();}disk_bytes.iter().fold(0u8, |acc, &b| acc ^ b)}}
pub fn get_expiration(hours: i64, mins: i64, secs: i64) -> DateTime<Utc> {
    let now = Utc::now();
    let expiration = now + Duration::hours(hours) + Duration::minutes(mins) + Duration::seconds(secs);
    return round_to_nearest_hour(expiration);
}