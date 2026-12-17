//! Contract tests for the diagnostic settings: `LogFilter`, `LogFormat`, and `use_color`
//! (contracts/library-api.md, data-model.md `LogFilter.directives`, `LogFormat`).

use std::ffi::OsStr;

use adapter_telemetry::{LogFilter, LogFilterError, LogFormat, LogFormatError, use_color};

fn filter(text: &str) -> Result<LogFilter, LogFilterError> {
    text.parse()
}

#[test]
fn the_default_filter_is_warn() {
    assert_eq!(LogFilter::default().to_string(), "warn");
}

#[test]
fn every_level_is_accepted_alone() -> Result<(), LogFilterError> {
    for level in ["off", "error", "warn", "info", "debug", "trace"] {
        assert_eq!(filter(level)?.to_string(), level);
    }
    Ok(())
}

#[test]
fn levels_ignore_case_and_surrounding_spaces() -> Result<(), LogFilterError> {
    assert_eq!(
        filter(" Info , whisper = DEBUG ")?.to_string(),
        "info,whisper=debug"
    );
    Ok(())
}

#[test]
fn target_directives_are_kept_in_order() -> Result<(), LogFilterError> {
    let text = "warn,whisper=debug,adapter_telemetry::export=trace,my-crate.x=off";
    assert_eq!(filter(text)?.to_string(), text);
    Ok(())
}

#[test]
fn unknown_targets_are_accepted() -> Result<(), LogFilterError> {
    assert_eq!(
        filter("not_a_crate_yet=info")?.to_string(),
        "not_a_crate_yet=info"
    );
    Ok(())
}

#[test]
fn an_empty_filter_is_rejected() {
    for text in ["", "   "] {
        let error = filter(text).err().map_or_default(|e| e.to_string());
        assert!(error.contains("empty"), "{error}");
        assert!(
            error.contains("off, error, warn, info, debug, trace"),
            "{error}"
        );
    }
}

#[test]
fn a_bare_word_that_is_not_a_level_is_rejected_naming_it() {
    let error = filter("warn,loud").err().map_or_default(|e| e.to_string());
    assert!(error.contains("`loud`"), "{error}");
    assert!(
        error.contains("off, error, warn, info, debug, trace"),
        "{error}"
    );
    assert!(error.contains("<target>=<level>"), "{error}");
}

#[test]
fn an_unknown_level_after_a_target_is_rejected() {
    let error = filter("whisper=chatty").err().map(|e| e.to_string());
    assert!(
        error
            .as_deref()
            .is_some_and(|e| e.contains("`whisper=chatty`")),
        "{error:?}"
    );
}

#[test]
fn an_empty_directive_is_rejected() {
    let error = filter("warn,,debug").err().map(|e| e.to_string());
    assert!(
        error.as_deref().is_some_and(|e| e.contains("``")),
        "{error:?}"
    );
}

#[test]
fn a_directive_without_a_target_is_rejected() {
    let error = filter("=debug").err();
    assert!(
        matches!(&error, Some(LogFilterError::InvalidTarget { directive }) if directive == "=debug"),
        "{error:?}"
    );
    let message = error.map_or_default(|e| e.to_string());
    assert!(message.contains("`=debug`"), "{message}");
}

#[test]
fn a_target_with_spaces_or_symbols_is_rejected() {
    for text in ["my crate=info", "a/b=info", "x*=debug"] {
        assert!(
            matches!(filter(text), Err(LogFilterError::InvalidTarget { .. })),
            "{text}"
        );
    }
}

#[test]
fn formats_parse_and_print() -> Result<(), LogFormatError> {
    assert_eq!("human".parse::<LogFormat>()?, LogFormat::Human);
    assert_eq!("json".parse::<LogFormat>()?, LogFormat::Json);
    assert_eq!(LogFormat::Human.to_string(), "human");
    assert_eq!(LogFormat::Json.to_string(), "json");
    assert_eq!(LogFormat::default(), LogFormat::Human);
    Ok(())
}

#[test]
fn an_unknown_format_is_rejected_naming_the_accepted_ones() {
    for text in ["xml", "JSON", ""] {
        let error = text.parse::<LogFormat>().err().map(|e| e.to_string());
        let message = error.unwrap_or_default();
        assert!(message.contains(&format!("`{text}`")), "{message}");
        assert!(message.contains("human, json"), "{message}");
    }
}

#[test]
fn colour_is_used_only_on_a_terminal_without_no_color() {
    assert!(use_color(true, None));
    assert!(use_color(true, Some(OsStr::new(""))));
    assert!(!use_color(true, Some(OsStr::new("1"))));
    assert!(!use_color(false, None));
    assert!(!use_color(false, Some(OsStr::new("1"))));
}

mod endpoints {
    use adapter_telemetry::{CollectorEndpoint, EndpointError, Signal};

    fn parse(url: &str) -> Result<CollectorEndpoint, EndpointError> {
        CollectorEndpoint::parse(url, false)
    }

    #[test]
    fn loopback_addresses_are_accepted() -> Result<(), EndpointError> {
        for url in [
            "http://localhost:4318",
            "http://127.0.0.1:4318",
            "http://127.1.2.3",
            "http://[::1]:4318",
            "http://LOCALHOST:4318",
        ] {
            let endpoint = parse(url)?;
            assert_eq!(endpoint.to_string(), url, "{url}");
        }
        Ok(())
    }

    #[test]
    fn signal_urls_are_appended_to_the_base() -> Result<(), EndpointError> {
        let endpoint = parse(" http://localhost:4318/ ")?;
        assert_eq!(
            endpoint.signal_url(Signal::Metrics),
            "http://localhost:4318/v1/metrics"
        );
        assert_eq!(
            endpoint.signal_url(Signal::Traces),
            "http://localhost:4318/v1/traces"
        );
        let prefixed = parse("http://localhost:4318/otlp/")?;
        assert_eq!(
            prefixed.signal_url(Signal::Traces),
            "http://localhost:4318/otlp/v1/traces"
        );
        assert_eq!(Signal::Metrics.to_string(), "metrics");
        assert_eq!(Signal::Traces.to_string(), "traces");
        Ok(())
    }

    #[test]
    fn a_remote_host_needs_the_insecure_remote_setting() -> Result<(), EndpointError> {
        for url in [
            "http://collector.example:4318",
            "http://203.0.113.5:4318",
            "http://[2001:db8::1]",
        ] {
            let error = parse(url).err();
            assert_eq!(
                error,
                Some(EndpointError::InsecureRemote { url: url.into() })
            );
            let message = error.map_or_default(|e| e.to_string());
            assert!(
                message.contains(url) && message.contains("unencrypted"),
                "{message}"
            );
            assert_eq!(CollectorEndpoint::parse(url, true)?.to_string(), url);
        }
        Ok(())
    }

    #[test]
    fn https_is_refused_until_tls_is_supported() {
        let error = CollectorEndpoint::parse("https://localhost:4318", true).err();
        assert_eq!(
            error,
            Some(EndpointError::Tls {
                url: "https://localhost:4318".into()
            })
        );
        let message = error.map_or_default(|e| e.to_string());
        assert!(
            message.contains("TLS") && message.contains("https://localhost:4318"),
            "{message}"
        );
    }

    #[test]
    fn other_schemes_and_missing_hosts_are_invalid_naming_the_url() {
        for url in [
            "localhost:4318",
            "ftp://localhost",
            "http://",
            "http://:4318/x",
            "http://[::1",
        ] {
            let error = parse(url).err();
            assert!(
                matches!(&error, Some(EndpointError::Invalid { url: u, .. }) if u == url),
                "{url}: {error:?}"
            );
            let message = error.map_or_default(|e| e.to_string());
            assert!(message.contains(url), "{message}");
        }
    }
}
