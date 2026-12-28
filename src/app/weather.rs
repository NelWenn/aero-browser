//! Météo de l'accueil : la ville choisie, et ce que répond Open-Meteo, sans compte ni clé.
//!
//! Module pur. Les demandes partent de `widgets`, quand le modèle le décide (`state::widgets`).

use super::dates::DAY;
use super::home::{list, tidy};
use crate::json::{Json, quote};
use crate::navigation::percent_encode;

pub const MAX_NAME: usize = 80;
/// Villes proposées pour un nom tapé.
const MOST_CITIES: usize = 6;
const HOUR: i64 = 3600;

/// Ville de la météo, à un kilomètre près : rien de plus précis n'est gardé, ni envoyé.
#[derive(Clone, Debug, PartialEq)]
pub struct City {
    name: String,
    lat: f64,
    lon: f64,
}

impl City {
    fn new(name: &str, lat: &Json, lon: &Json) -> Option<Self> {
        let within = |at: &Json, most: f64| {
            let at = at.number().filter(|at: &f64| at.abs() <= most)?;
            // Sans zéro négatif.
            Some((at * 100.0).round() / 100.0 + 0.0)
        };
        let name = name.trim();
        let valid = (1..=MAX_NAME).contains(&name.chars().count());
        (valid && !name.contains(char::is_control)).then_some(Self {
            name: name.into(),
            lat: within(lat, 90.0)?,
            lon: within(lon, 180.0)?,
        })
    }

    pub fn read(json: &Json) -> Option<Self> {
        Self::new(json.str("name")?, json.get("lat")?, json.get("lon")?)
    }

    pub fn json(&self) -> String {
        let Self { name, lat, lon } = self;
        format!("{{\"name\":{},\"lat\":{lat},\"lon\":{lon}}}", quote(name))
    }

    /// Un jour de plus que ce qui est montré : la page peut passer minuit.
    pub fn forecast(&self) -> String {
        format!(
            "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}\
             &current=temperature_2m,apparent_temperature,is_day,weather_code,wind_speed_10m,\
             wind_direction_10m,cloud_cover\
             &hourly=temperature_2m,weather_code,precipitation_probability,is_day\
             &daily=temperature_2m_min,temperature_2m_max,weather_code,precipitation_probability_max\
             &timezone=auto&timeformat=unixtime&forecast_days=8",
            self.lat, self.lon
        )
    }
}

pub fn search(name: &str, french: bool) -> String {
    format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count={MOST_CITIES}&language={}&format=json",
        percent_encode(name),
        if french { "fr" } else { "en" }
    )
}

/// Villes trouvées, en JSON pour la page.
pub fn cities(reply: &str) -> Option<String> {
    let reply = Json::parse(reply)?;
    let city = |found: &Json| {
        let at = |axis| found.get(axis);
        let city = City::new(found.str("name")?, at("latitude")?, at("longitude")?)?.json();
        let part = |key| quote(&tidy(found.str(key).unwrap_or_default(), MAX_NAME));
        let (region, country) = (part("admin1"), part("country"));
        let city = city.trim_start_matches('{');
        Some(format!(
            "{{\"region\":{region},\"country\":{country},{city}"
        ))
    };
    // La liste manque à la réponse quand rien ne porte ce nom.
    let found = reply.get("results").map(Json::list).unwrap_or_default();
    Some(list(found.iter().filter_map(city).take(MOST_CITIES)))
}

fn number(json: &Json, low: f32, high: f32) -> Option<f32> {
    let number: f32 = json.number()?;
    number.is_finite().then(|| number.clamp(low, high))
}

fn degrees(json: &Json) -> Option<f32> {
    number(json, -90.0, 60.0)
}

/// Code WMO du temps qu'il fait.
fn code(json: &Json) -> Option<u8> {
    number(json, 0.0, 99.0).map(|code| code as u8)
}

/// Risque de pluie en pour cent ; 0 si le service ne le connaît pas.
fn rain(json: &Json) -> u8 {
    number(json, 0.0, 100.0).unwrap_or_default().round() as u8
}

/// Lignes d'un tableau que le service donne par colonnes, de l'instant `from` à dix jours de là.
fn rows<'a>(
    table: &'a Json,
    names: [&str; 5],
    from: i64,
) -> impl Iterator<Item = (i64, [&'a Json; 4])> {
    let columns = names.map(|name| table.get(name).map(Json::list).unwrap_or_default());
    (0..columns[0].len()).filter_map(move |row| {
        let cell = |column: usize| columns[column].get(row);
        let at: i64 = cell(0)?.number()?;
        let near = at > from && at < from + 10 * DAY;
        near.then_some((at, [cell(1)?, cell(2)?, cell(3)?, cell(4)?]))
    })
}

/// Le temps qu'il fait et qu'il va faire, en JSON pour la page. Rien si la réponse n'est pas entière.
///
/// Toutes les heures y sont de vrais instants. Un jour y est son minuit dans la ville : c'est déjà la
/// veille, ou encore le lendemain, sur une horloge d'un autre fuseau. `offset`, ajouté à un instant,
/// donne la date et l'heure de la ville quand on le lit en temps universel.
pub fn read(reply: &str, now: i64) -> Option<String> {
    let reply = Json::parse(reply)?;
    let offset: i64 = reply.get("utc_offset_seconds")?.number()?;
    let current = reply.get("current")?;
    let names = [
        "time",
        "temperature_2m",
        "weather_code",
        "precipitation_probability",
        "is_day",
    ];
    let hours = rows(reply.get("hourly")?, names, now - HOUR);
    let hours = hours.filter_map(|(at, [temp, sky, wet, day])| {
        let (temp, sky, day) = (degrees(temp)?, code(sky)?, day.number() == Some(1));
        Some(format!("[{at},{temp},{sky},{},{day}]", rain(wet)))
    });
    let names = [
        "time",
        "temperature_2m_min",
        "temperature_2m_max",
        "weather_code",
        "precipitation_probability_max",
    ];
    let days = rows(reply.get("daily")?, names, now - DAY);
    let days = days.filter_map(|(at, [min, max, sky, wet])| {
        let (min, max, sky) = (degrees(min)?, degrees(max)?, code(sky)?);
        Some(format!("[{at},{min},{max},{sky},{}]", rain(wet)))
    });
    let (hours, days): (Vec<_>, Vec<_>) = (hours.take(28).collect(), days.take(8).collect());
    let whole = offset.abs() <= DAY && !hours.is_empty() && !days.is_empty();
    // Pour le paysage seulement : le ciel couvert en pour cent, et d'où vient le vent. L'un peut manquer.
    let extra = |name, high| {
        let value = current.get(name).and_then(|json| number(json, 0.0, high));
        value.map_or("null".into(), |value| value.to_string())
    };
    whole.then_some(format!(
        "{{\"at\":{now},\"offset\":{offset},\"temp\":{},\"feels\":{},\"code\":{},\"day\":{},\"wind\":{},\
         \"cover\":{},\"from\":{},\"hours\":{},\"days\":{}}}",
        degrees(current.get("temperature_2m")?)?,
        degrees(current.get("apparent_temperature")?)?,
        code(current.get("weather_code")?)?,
        current.get("is_day")?.number() == Some(1),
        number(current.get("wind_speed_10m")?, 0.0, 500.0)?,
        extra("cloud_cover", 100.0),
        extra("wind_direction_10m", 360.0),
        list(hours.into_iter()),
        list(days.into_iter()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 27 décembre 2026, 05:45 UTC.
    const NOW: i64 = 1_798_350_300;

    /// Réponse d'Open-Meteo pour une ville à `offset` secondes : heures et jours partent de son minuit.
    fn reply(offset: i64) -> String {
        let midnight = (NOW + offset).div_euclid(DAY) * DAY - offset;
        let column = |count: i64, cell: &dyn Fn(i64) -> String| list((0..count).map(cell));
        let same = |count, value: &str| column(count, &|_| value.into());
        format!(
            "{{\"utc_offset_seconds\":{offset},\"current\":{{\"time\":{NOW},\"temperature_2m\":12.3,\
             \"apparent_temperature\":-400,\"is_day\":0,\"weather_code\":3,\"wind_speed_10m\":14.2,\"cloud_cover\":87}},\
             \"hourly\":{{\"time\":{},\"temperature_2m\":{},\"weather_code\":{},\
             \"precipitation_probability\":{},\"is_day\":{}}},\
             \"daily\":{{\"time\":{},\"temperature_2m_min\":{},\"temperature_2m_max\":{},\
             \"weather_code\":{},\"precipitation_probability_max\":{}}}}}",
            column(192, &|i| (midnight + i * HOUR).to_string()),
            column(192, &|i| format!("{}.5", i % 24)),
            same(192, "61"),
            same(192, "null"),
            same(192, "1"),
            column(8, &|i| (midnight + i * DAY).to_string()),
            column(8, &|i| i.to_string()),
            same(8, "9.5"),
            same(8, "250"),
            same(8, "40"),
        )
    }

    #[test]
    fn days_are_those_of_the_city_and_not_of_the_clock() {
        // Paris, Sydney, New York (encore la veille à minuit passé), Inde, îles de la Ligne, Samoa.
        for offset in [3600, 39_600, -18_000, 19_800, 50_400, -39_600] {
            let weather = Json::parse(&read(&reply(offset), NOW).unwrap()).unwrap();
            let row = |table: &str, at: usize| -> Vec<Json> {
                weather.get(table).unwrap().list()[at].list().to_vec()
            };
            let time = |row: &[Json]| row[0].number::<i64>().unwrap();
            let days = weather.get("days").unwrap().list().len();
            assert_eq!((days, weather.get("hours").unwrap().list().len()), (8, 28));

            // Le premier jour est celui qu'il est là-bas, et `offset` en donne la date.
            let today = time(&row("days", 0));
            assert!(today <= NOW && NOW < today + DAY, "{offset}");
            assert_eq!((today + offset).rem_euclid(DAY), 0);
            assert_eq!((today + offset) / DAY, (NOW + offset) / DAY);
            // La première heure est celle en cours, à la bonne ligne de la réponse.
            let hour = row("hours", 0);
            assert!(time(&hour) <= NOW && NOW < time(&hour) + HOUR);
            let local = (time(&hour) + offset).rem_euclid(DAY) / HOUR;
            assert_eq!(hour[1].number(), Some(local as f32 + 0.5));
            assert_eq!(weather.get("offset").unwrap().number(), Some(offset));
        }
    }

    #[test]
    fn a_forecast_is_bounded_or_refused() {
        let good = reply(3600);
        let weather = Json::parse(&read(&good, NOW).unwrap()).unwrap();
        let number = |name: &str| weather.get(name).unwrap().number::<f32>();
        assert_eq!((number("temp"), number("feels")), (Some(12.3), Some(-90.0)));
        assert_eq!((number("wind"), number("code")), (Some(14.2), Some(3.0)));
        // Le sens du vent manque à cette réponse : le reste vaut toujours.
        assert_eq!((number("cover"), number("from")), (Some(87.0), None));
        assert_eq!(weather.get("day"), Some(&Json::Bool(false)));
        let last = |table: &str| weather.get(table).unwrap().list()[0].list()[3..].to_vec();
        assert_eq!(last("hours"), [Json::Number("0".into()), Json::Bool(true)]);
        assert_eq!(
            last("days"),
            [Json::Number("99".into()), Json::Number("40".into())]
        );

        for (from, to) in [
            ("12.3", "1e999"),
            ("12.3", "null"),
            ("12.3", "\"12\""),
            ("\"current\"", "\"other\""),
            ("\"daily\"", "\"other\""),
            (
                "\"utc_offset_seconds\":3600",
                "\"utc_offset_seconds\":999999",
            ),
            ("}", ""),
        ] {
            assert_eq!(read(&good.replacen(from, to, 1), NOW), None, "{to}");
        }
        // Une réponse d'un autre jour n'est pas le temps d'aujourd'hui.
        assert_eq!(read(&good, NOW + 9 * DAY), None);
        assert_eq!(read(&good, NOW - 20 * DAY), None);
        assert_eq!((read("", NOW), read("{\"error\":true}", NOW)), (None, None));
    }

    #[test]
    fn a_city_is_known_to_the_kilometre() {
        let read = |text: &str| City::read(&Json::parse(text).unwrap());
        let lyon = read("{\"name\":\" Lyon \",\"lat\":45.763421,\"lon\":4.835659}").unwrap();
        assert_eq!(
            lyon.json(),
            "{\"name\":\"Lyon\",\"lat\":45.76,\"lon\":4.84}"
        );
        assert!(lyon.forecast().contains("?latitude=45.76&longitude=4.84&"));
        assert_eq!(read(&lyon.json()), Some(lyon));
        let zero = read("{\"name\":\"A\",\"lat\":-0.001,\"lon\":-180}").unwrap();
        assert_eq!(zero.json(), "{\"name\":\"A\",\"lat\":0,\"lon\":-180}");
        let long = format!(
            "{{\"name\":\"{}\",\"lat\":1,\"lon\":1}}",
            "é".repeat(MAX_NAME + 1)
        );
        for bad in [
            "{\"name\":\"\",\"lat\":1,\"lon\":1}",
            "{\"name\":\"a\\u0007\",\"lat\":1,\"lon\":1}",
            "{\"name\":\"a\",\"lat\":90.1,\"lon\":1}",
            "{\"name\":\"a\",\"lat\":1,\"lon\":1e999}",
            "{\"name\":\"a\",\"lat\":\"1\",\"lon\":1}",
            "{\"name\":\"a\",\"lat\":1}",
            "[]",
            &long,
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    #[test]
    fn cities_are_told_apart_by_their_region() {
        let place = "{\"name\":\"Paris\",\"latitude\":48.85341,\"longitude\":2.3488,\"country\":\"France\",\
                     \"admin1\":\"Île-de-\\nFrance\",\"population\":2138551}";
        let nameless = "{\"latitude\":1,\"longitude\":1}";
        let found = cities(&format!("{{\"results\":[{nameless},{place}]}}")).unwrap();
        let city = "{\"region\":\"Île-de- France\",\"country\":\"France\",\"name\":\"Paris\",\"lat\":48.85,\"lon\":2.35}";
        assert_eq!(found, format!("[{city}]"));
        let many = vec![place; 20].join(",");
        let many = cities(&format!("{{\"results\":[{many}]}}")).unwrap();
        assert_eq!(Json::parse(&many).unwrap().list().len(), MOST_CITIES);
        assert_eq!(
            cities("{\"generationtime_ms\":0.06}").as_deref(),
            Some("[]")
        );
        assert_eq!(cities("<html>"), None);
        assert_eq!(
            search("Saint-Étienne & co", true),
            "https://geocoding-api.open-meteo.com/v1/search?name=Saint-%C3%89tienne+%26+co&count=6&language=fr&format=json"
        );
    }
}
