//! The languages an assistant may answer in. English is the default; a tenant chooses one in its job's
//! `language` setting, and every generated surface (FAQ answers, research and legal reports) follows it.
//!
//! The set matches carebus-api's `SIGNUP_LOCALES`; a drift test there keeps the two lists equal. Values
//! read from settings or a stored row are normalised leniently: a language tag's primary subtag decides
//! (`de-DE` is German), and an unknown or empty value is English — never a refusal. The settings write is
//! where an unsupported code is refused.

/// The answer language when nothing is set.
pub const DEFAULT: &str = "en";

/// The supported languages: the code, its English name and its native name.
pub const LANGUAGES: [(&str, &str, &str); 8] = [
    ("ar", "Arabic", "العربية"),
    ("de", "German", "Deutsch"),
    ("en", "English", "English"),
    ("es", "Spanish", "Español"),
    ("fr", "French", "Français"),
    ("he", "Hebrew", "עברית"),
    ("nl", "Dutch", "Nederlands"),
    ("pl", "Polish", "Polski"),
];

/// The supported language codes, in the order they are offered.
pub fn codes() -> [&'static str; 8] {
    LANGUAGES.map(|(code, _, _)| code)
}

/// A lenient read: trimmed, lowercased, its primary subtag matched against [`LANGUAGES`]; an unknown or
/// empty value is [`DEFAULT`].
pub fn normalise(value: Option<&str>) -> &'static str {
    let Some(raw) = value else {
        return DEFAULT;
    };
    let tag = raw.trim().to_lowercase();
    let primary = tag.split(['-', '_']).next().unwrap_or("");
    LANGUAGES
        .iter()
        .find(|(code, _, _)| *code == primary)
        .map(|(code, _, _)| *code)
        .unwrap_or(DEFAULT)
}

/// The English name of a language value, after normalisation.
pub fn name(value: Option<&str>) -> &'static str {
    let code = normalise(value);
    LANGUAGES
        .iter()
        .find(|(candidate, _, _)| *candidate == code)
        .map(|(_, name, _)| *name)
        .unwrap_or("English")
}

/// The native name of a stored language code, if it is one of [`LANGUAGES`].
pub fn native_name(code: &str) -> Option<&'static str> {
    LANGUAGES
        .iter()
        .find(|(candidate, _, _)| *candidate == code)
        .map(|(_, _, native)| *native)
}

/// Whether a value is a stored language code: exactly one of [`LANGUAGES`], lowercase.
pub fn is_supported(code: &str) -> bool {
    LANGUAGES.iter().any(|(candidate, _, _)| *candidate == code)
}

/// The directive appended to a `faq.ask`'s instructions (strata_rag prepends them to its fixed rules).
pub fn answer_directive(value: Option<&str>) -> String {
    format!(
        "Answer in {}, regardless of the language of the question.",
        name(value)
    )
}

/// The directive appended to a research or legal run's system prompt. Quotations stay in their source
/// language: the verifier matches them verbatim against the tool results.
pub fn report_directive(value: Option<&str>) -> String {
    format!(
        "Write everything the reader sees in {}, regardless of the language of the question or the \
         sources. Keep quotations from sources verbatim in their original language.",
        name(value)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_values_are_lenient_and_closed() {
        assert_eq!(normalise(Some("pl")), "pl");
        assert_eq!(normalise(Some("de-DE")), "de");
        assert_eq!(normalise(Some(" PT_br ")), DEFAULT);
        assert_eq!(normalise(Some("xx")), DEFAULT);
        assert_eq!(normalise(Some("")), DEFAULT);
        assert_eq!(normalise(None), DEFAULT);
        assert!(is_supported("pl") && is_supported("en"));
        assert!(!is_supported("PL") && !is_supported("xx"));
        assert_eq!(codes(), ["ar", "de", "en", "es", "fr", "he", "nl", "pl"]);
        assert_eq!(name(Some("de-DE")), "German");
        assert_eq!(native_name("nl"), Some("Nederlands"));
        assert_eq!(native_name("he"), Some("עברית"));
        assert_eq!(native_name("xx"), None);
    }

    #[test]
    fn directives_name_the_language_and_keep_quotes_verbatim() {
        assert_eq!(
            answer_directive(None),
            "Answer in English, regardless of the language of the question."
        );
        assert_eq!(
            answer_directive(Some("pl")),
            "Answer in Polish, regardless of the language of the question."
        );
        let report = report_directive(Some("nl"));
        assert!(
            report.contains(
                "Write everything the reader sees in Dutch, regardless of the language of the question"
            ),
            "{report}"
        );
        assert!(
            report.ends_with("Keep quotations from sources verbatim in their original language."),
            "{report}"
        );
    }
}
