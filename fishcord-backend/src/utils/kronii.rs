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

pub fn get_expiration(hours: i64, mins: i64, secs: i64) -> DateTime<Utc> {
    let now = Utc::now();
    let expiration = now + Duration::hours(hours) + Duration::minutes(mins) + Duration::seconds(secs);
    return round_to_nearest_hour(expiration);
}