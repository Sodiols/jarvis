//! Today's weather from Open-Meteo, which needs no account. Only the city the owner entered is sent, and only when asked.
use crate::tools::Fail;
use serde_json::Value;
use std::time::Duration;
use ureq::tls::{TlsConfig, TlsProvider};

fn get(url: &str, query: &[(&str, &str)]) -> Result<Value, Fail> {
    let offline = || Fail::Error("I couldn't reach the weather service.".into(), "Check the internet connection and try again.".into());
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).build())
        .timeout_global(Some(Duration::from_secs(8)))
        .build()
        .into();
    let text = agent.get(url).query_pairs(query.iter().copied()).call().map_err(|_| offline())?.into_body().read_to_string().map_err(|_| offline())?;
    serde_json::from_str(&text).map_err(|_| offline())
}

pub fn today(city: &str) -> Result<(String, Value), Fail> {
    let found = get("https://geocoding-api.open-meteo.com/v1/search", &[("name", city), ("count", "1"), ("language", "en")])?;
    let place = &found["results"][0];
    let (Some(lat), Some(lon)) = (place["latitude"].as_f64(), place["longitude"].as_f64()) else {
        return Err(Fail::Error(format!("I can't find a city called {city}."), "Check the city in Settings, You.".into()));
    };
    let forecast = get("https://api.open-meteo.com/v1/forecast", &[
        ("latitude", &lat.to_string()), ("longitude", &lon.to_string()), ("timezone", "auto"), ("forecast_days", "1"),
        ("current", "temperature_2m,weather_code"), ("daily", "temperature_2m_max,temperature_2m_min,precipitation_probability_max"),
    ])?;
    Ok((describe(city, &forecast).ok_or_else(|| Fail::Error("The weather service sent something I can't read.".into(), "Try again later.".into()))?, forecast))
}

fn describe(city: &str, f: &Value) -> Option<String> {
    let degrees = |v: &Value| v.as_f64().map(|t| t.round() as i64);
    let now = degrees(&f["current"]["temperature_2m"])?;
    let sky = match f["current"]["weather_code"].as_i64()? {
        0 => "clear",
        1 | 2 => "partly cloudy",
        3 => "cloudy",
        45 | 48 => "foggy",
        51..=57 => "drizzling",
        61..=67 | 80..=82 => "raining",
        71..=77 | 85 | 86 => "snowing",
        95..=99 => "stormy",
        _ => "unsettled",
    };
    let day = &f["daily"];
    let (high, low) = (degrees(&day["temperature_2m_max"][0])?, degrees(&day["temperature_2m_min"][0])?);
    let rain = day["precipitation_probability_max"][0].as_i64().map(|p| format!(", {p}% chance of rain")).unwrap_or_default();
    Some(format!("It's {now}°C and {sky} in {city}. Today goes from {low} to {high}°C{rain}."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn describes_the_day_and_rejects_nonsense() {
        let f = json!({"current": {"temperature_2m": 23.6, "weather_code": 61}, "daily": {"temperature_2m_max": [27.4], "temperature_2m_min": [14.5], "precipitation_probability_max": [80]}});
        assert_eq!(describe("Sylhet", &f).unwrap(), "It's 24°C and raining in Sylhet. Today goes from 15 to 27°C, 80% chance of rain.");
        assert_eq!(describe("Sylhet", &json!({"error": true})), None);
    }
}
