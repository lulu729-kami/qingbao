//! NewsHub exposes RSS directly; its HTML alternate links omit the active topic.
//! Resolve known pages before HTML discovery so Ship never becomes the AI feed.
use crate::network::validated_url;
use url::Url;

fn topic_name(topic: &str) -> Option<&'static str> {
    match topic {
        "ai" => Some("AI"),
        "invest" => Some("投资"),
        "ship" => Some("开发依赖"),
        "biz" => Some("商业"),
        "collab" => Some("创作者合作"),
        _ => None,
    }
}

fn query_value(url: &Url, key: &str) -> Result<Option<String>, String> {
    let mut values = url.query_pairs().filter(|(name, _)| name == key);
    let value = values.next().map(|(_, value)| value.into_owned());
    if values.next().is_some() {
        return Err(format!("NewsHub 地址的 {key} 参数不能重复"));
    }
    Ok(value.filter(|value| !value.is_empty()))
}

fn topic(url: &Url) -> Result<String, String> {
    let value = query_value(url, "topic")?.unwrap_or_else(|| "ai".into());
    let value = if value == "crypto" { "invest".into() } else { value };
    topic_name(&value)
        .ok_or("NewsHub 主题应为 ai、invest、ship、biz 或 collab")?;
    Ok(value)
}

/// Only known public pages and RSS paths are aliases. Article/API URLs and
/// other hosts keep their normal feed-discovery behavior.
pub(crate) fn resolve_url(url: &Url) -> Result<Option<Url>, String> {
    if url.host_str() != Some("wqu.guru") || url.port().is_some() {
        return Ok(None);
    }
    let path = url.path().trim_end_matches('/');
    let dated_daily = path.strip_prefix("/newshub/daily/").is_some_and(|date| {
        date.len() == 10 && chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok()
    });
    let daily = matches!(path, "/newshub/daily" | "/feed/daily.xml") || dated_daily;
    let listing = matches!(path, "" | "/newshub");
    let feed = matches!(path, "/feed.xml" | "/feed/all.xml" | "/rss" | "/rss.xml" | "/atom.xml");
    if !daily && !listing && !feed {
        return Ok(None);
    }

    // A filtered web page must not quietly turn into an unfiltered RSS feed.
    // These filters are documented for the JSON API, but not for RSS.
    for key in ["category", "q", "since", "cursor", "mode"] {
        if query_value(url, key)?.is_some() {
            return Err("此 NewsHub 筛选不支持 RSS；请使用日报地址，或按 topic、source、tag 订阅".into());
        }
    }
    let topic = topic(url)?;
    let source = query_value(url, "source")?;
    let tag = query_value(url, "tag")?;
    if daily && (source.is_some() || tag.is_some()) {
        return Err("NewsHub 日报按主题订阅；按信源或标签订阅请使用 /feed.xml 或 /feed/all.xml".into());
    }
    let all = if listing {
        match query_value(url, "sort")?.as_deref() {
            None | Some("selected") => false,
            Some("live") => true,
            _ => return Err("NewsHub 列表仅支持精选或实时订阅".into()),
        }
    } else {
        path == "/feed/all.xml"
    };
    let endpoint = if daily { "/feed/daily.xml" } else if all { "/feed/all.xml" } else { "/feed.xml" };
    let mut resolved = validated_url(&format!("https://wqu.guru{endpoint}"))?;
    // AI is the default. Canonical ordering also deduplicates page/feed aliases.
    if topic != "ai" {
        resolved.query_pairs_mut().append_pair("topic", &topic);
    }
    for (key, value) in [("source", source), ("tag", tag)] {
        if let Some(value) = value {
            resolved.query_pairs_mut().append_pair(key, &value);
        }
    }
    Ok(Some(resolved))
}

pub(crate) fn feed_title(url: &Url) -> Option<String> {
    if url.host_str() != Some("wqu.guru") || url.port().is_some() {
        return None;
    }
    let kind = match url.path() {
        "/feed/daily.xml" => "日报",
        "/feed.xml" => "精选",
        "/feed/all.xml" => "全部动态",
        _ => return None,
    };
    let topic = topic(url).ok()?;
    let mut title = format!("NewsHub · {}{kind}", topic_name(&topic)?);
    for key in ["source", "tag"] {
        if let Some(value) = query_value(url, key).ok()? {
            title.push_str(&format!(" · {value}"));
        }
    }
    Some(title)
}

#[cfg(test)]
mod tests {
    fn resolve(input: &str) -> String {
        crate::feeds::resolve_source_url(input).unwrap().to_string()
    }

    #[test]
    fn daily_pages_keep_their_topic_and_deduplicate_with_rss() {
        for topic in ["ai", "invest", "ship", "biz", "collab"] {
            let suffix = if topic == "ai" { String::new() } else { format!("?topic={topic}") };
            let expected = format!("https://wqu.guru/feed/daily.xml{suffix}");
            for path in ["/newshub/daily", "/newshub/daily/2026-12-01", "/feed/daily.xml"] {
                assert_eq!(resolve(&format!("https://wqu.guru{path}?topic={topic}#history")), expected);
            }
            assert_eq!(resolve(&expected), expected);
        }
        assert_eq!(resolve("https://wqu.guru/newshub/daily/?topic=crypto"), "https://wqu.guru/feed/daily.xml?topic=invest");
    }

    #[test]
    fn listing_preserves_live_source_and_tag_filters() {
        let page = "https://wqu.guru/newshub?tag=OpenAI+Agents+SDK&sort=live&topic=ship&source=GitHub+Changelog&utm_source=share";
        let feed = "https://wqu.guru/feed/all.xml?topic=ship&source=GitHub+Changelog&tag=OpenAI+Agents+SDK";
        assert_eq!(resolve(page), feed);
        assert_eq!(resolve(feed), feed);
        assert_eq!(resolve("https://wqu.guru/newshub?topic=ship"), "https://wqu.guru/feed.xml?topic=ship");
        assert_eq!(resolve("https://wqu.guru/rss.xml?topic=ai"), "https://wqu.guru/feed.xml");
    }

    #[test]
    fn ambiguous_or_unsupported_filters_are_not_silently_broadened() {
        for query in ["topic=typo", "topic=ship&topic=ai", "category=languages", "q=rust", "source=a&source=b", "sort=unknown"] {
            assert!(crate::feeds::resolve_source_url(&format!("https://wqu.guru/newshub?{query}")).is_err(), "{query}");
        }
        assert!(crate::feeds::resolve_source_url("https://wqu.guru/newshub/daily?topic=ship&tag=security").is_err());
    }

    #[test]
    fn unrelated_hosts_and_paths_are_not_rewritten() {
        for input in [
            "https://wqu.guru.evil.example/newshub/daily?topic=ship",
            "https://wqu.guru:8443/newshub/daily?topic=ship",
            "https://wqu.guru/i/article-id",
            "https://wqu.guru/newshub/daily/2026-99-99?topic=ship",
            "https://wqu.guru/api/public/items?topic=ship",
        ] {
            assert_eq!(resolve(input), input);
        }
        assert!(crate::feeds::resolve_source_url("https://name:secret@wqu.guru/newshub/daily").is_err());
    }
}
