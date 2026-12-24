//! Has a setting of every type, and logs the value of each.

use std::fmt::Display;

use whispercms::{Host, RequestReceived, SettingError, setting};

setting! {
    /// The currency of all prices.
    pub Currency = "currency": choice { values: ["EUR", "USD"], required: true }
}
setting! {
    /// How many days a customer has to pay.
    pub Days = "days": integer { min: 1, max: 90, default: 14, label: "Days to pay" }
}
setting! { pub Share = "share_of_all": decimal { min: 0, max: 100.5 } }
setting! { pub Loud = "loud": boolean }
setting! { pub Title = "title": text { min_length: 2, max_length: 40 } }
setting! { pub Footer = "footer": long_text { default: "Bye\n\"you\" */" } }
setting! { pub Tags = "tags": text { list: true, min_count: 1, max_count: 3 } }
setting! { pub Sizes = "sizes": integer { list: true, default: [1, -2] } }
setting! { pub Ratios = "ratios": decimal { list: true } }
setting! { pub Answers = "answers": boolean { list: true } }
setting! {
    pub Since = "since": date { min: "2026-01-01T00:00:00Z", default: "2026-12-24T08:00:00Z" }
}
setting! { pub Accent = "accent": color { default: "#336699" } }
setting! { pub Terms = "terms": address }
setting! { pub Logo = "logo": media }
setting! {
    /// What sending costs.
    pub struct Rate = "rates": group {
        max_count: 5,
        default: [{ "country": "AT" }, { "country": "DE", "price": 6.25, "express": true }],
    } {
        /// Two letters, such as `AT`.
        pub country: text { max_length: 2, required: true },
        pub price: decimal { min: 0, default: 4.5 },
        pub free_above: integer,
        pub express: boolean,
        pub zones: integer { list: true },
        pub r#type: choice { values: ["post", "van"] },
    }
}
setting! {
    pub struct Shop = "shops": group { min_count: 1 } { pub name: text }
}

fn none(value: Option<impl Display>) -> String {
    value.map_or_else(|| "none".to_owned(), |value| value.to_string())
}

fn joined(values: &[impl ToString]) -> String {
    let values: Vec<_> = values.iter().map(ToString::to_string).collect();
    values.join(",")
}

fn rate(rate: &Rate) -> String {
    [
        rate.country.clone(),
        rate.price.to_string(),
        none(rate.free_above),
        none(rate.express),
        none(rate.zones.as_deref().map(joined)),
        none(rate.r#type.as_ref()),
    ]
    .join("/")
}

fn all(host: &impl Host) -> Result<Vec<(&'static str, String)>, SettingError> {
    let rates: Vec<_> = host.setting(&Rate)?.iter().map(rate).collect();
    let shops = host.setting(&Shop)?.map(|shops| {
        let names: Vec<_> = shops.into_iter().map(|shop| none(shop.name)).collect();
        names.join(";")
    });
    Ok(vec![
        ("currency", host.setting(&Currency)?),
        ("days", host.setting(&Days)?.to_string()),
        ("share", none(host.setting(&Share)?)),
        ("loud", none(host.setting(&Loud)?)),
        ("title", none(host.setting(&Title)?)),
        ("footer", host.setting(&Footer)?),
        ("tags", none(host.setting(&Tags)?.as_deref().map(joined))),
        ("sizes", joined(&host.setting(&Sizes)?)),
        ("ratios", none(host.setting(&Ratios)?.as_deref().map(joined))),
        ("answers", none(host.setting(&Answers)?.as_deref().map(joined))),
        ("since", host.setting(&Since)?),
        ("accent", host.setting(&Accent)?),
        ("terms", none(host.setting(&Terms)?)),
        ("logo", none(host.setting(&Logo)?)),
        ("rates", rates.join(";")),
        ("shops", none(shops)),
    ])
}

fn on_request(_: &RequestReceived, host: &impl Host) {
    match all(host) {
        Ok(all) => {
            for (name, value) in all {
                let _ = host.info(&format!("{name}={value}"));
            }
        }
        Err(SettingError::Denied) => {
            let _ = host.warning("denied");
        }
        Err(SettingError::Unreadable) => {
            let _ = host.error("unreadable");
        }
    }
}

whispercms::plugin! {
    request_received: on_request,
    settings: [
        Currency, Days, Share, Loud, Title, Footer, Tags, Sizes, Ratios, Answers, Since, Accent, Terms,
        Logo, Rate, Shop,
    ],
}
