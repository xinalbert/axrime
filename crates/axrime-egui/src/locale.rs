use std::borrow::Cow;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};
use unic_langid::LanguageIdentifier;

pub struct Locale(FluentBundle<FluentResource>);

impl Locale {
    pub fn new(preferred: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        let language = preferred
            .into_iter()
            .filter_map(|tag| tag.as_ref().parse::<LanguageIdentifier>().ok())
            .find(|id| matches!(id.language.as_str(), "zh" | "en"));
        let (tag, source) = match language.as_ref().map(|id| id.language.as_str()) {
            Some("zh") => ("zh-Hans", include_str!("../locales/zh-Hans/panel.ftl")),
            _ => ("en-US", include_str!("../locales/en-US/panel.ftl")),
        };
        let resource = FluentResource::try_new(source.to_owned()).expect("valid bundled FTL");
        let mut bundle = FluentBundle::new(vec![tag.parse().expect("valid bundled locale")]);
        bundle
            .add_resource(resource)
            .expect("unique bundled messages");
        Self(bundle)
    }

    pub(crate) fn message(&self, id: &str, args: Option<&FluentArgs<'_>>) -> Cow<'_, str> {
        let value = self
            .0
            .get_message(id)
            .and_then(|m| m.value())
            .expect("bundled panel message");
        self.0.format_pattern(value, args, &mut Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_preferred_supported_language_or_english() {
        let chinese = Locale::new(["fr-CA", "zh-Hans-CN", "en-US"]);
        let mut args = FluentArgs::new();
        args.set("number", 2);
        assert_eq!(
            chinese.message("page-number", Some(&args)),
            "第 \u{2068}2\u{2069} 页"
        );
        assert_eq!(
            Locale::new(["en-GB", "zh-CN"]).message("next-page", None),
            "Next"
        );
        assert_eq!(
            Locale::new(["de"]).message("previous-page", None),
            "Previous"
        );
    }
}
