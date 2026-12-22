use super::*;

fn input(kind: &str, url: &str) -> AddSubscription {
    AddSubscription {
        kind: kind.into(), url: url.into(), title: None, folder: String::new(),
        rsshub_url: None, api_base_url: None, flaresolverr_url: None, allow_private_network: false, link_only: false,
    }
}

#[test]
fn juya_bilibili_page_and_native_rss_share_one_subscription_address() {
    for url in ["https://www.bilibili.com/toy/juya-ai-daily/index.html", feeds::JUYA_FEED_URL] {
        let (canonical, title) = resolve_new_source(&input("rss", url)).unwrap();
        assert_eq!(canonical, feeds::JUYA_FEED_URL);
        assert_eq!(title, "橘鸦 AI 早报");
    }
    let mut custom = input("rss", "https://www.bilibili.com/toy/juya-ai-daily/index.html");
    custom.title = Some("我的 AI 日报".into());
    assert_eq!(resolve_new_source(&custom).unwrap().1, "我的 AI 日报");
}

#[test]
fn api_sources_resolve_without_rsshub_and_keep_custom_titles() {
    for (kind, url, expected) in [
        ("github", "Tauri-Apps/Tauri", "https://api.github.com/repos/tauri-apps/tauri/releases?per_page=30"),
        ("hackernews", "top", "https://hacker-news.firebaseio.com/v0/topstories.json"),
        ("newsnow", "zhihu", "https://newsnow.busiyi.world/api/s?id=zhihu"),
    ] {
        let mut value = input(kind, url);
        value.title = Some("  我的关注  ".into());
        value.rsshub_url = Some("not a valid RSSHub instance".into());
        let (resolved, title) = resolve_new_source(&value).unwrap();
        assert_eq!(resolved, expected);
        assert_eq!(title, "我的关注");
    }
    let mut custom = input("newsnow", "weibo");
    custom.api_base_url = Some("http://localhost:3000/feeds".into());
    assert_eq!(resolve_new_source(&custom).unwrap().0, "http://localhost:3000/feeds/api/s?id=weibo");
}

#[test]
fn exported_api_subscriptions_restore_the_same_endpoint_and_reading_mode() {
    let rows = [
        ("项目".into(), "Tauri".into(), resolve_new_source(&input("github", "tauri-apps/tauri")).unwrap().0, None, "github".into(), false),
        ("资讯".into(), "HN".into(), resolve_new_source(&input("hackernews", "best")).unwrap().0, None, "hackernews".into(), true),
        ("热榜".into(), "微博".into(), resolve_new_source(&input("newsnow", "weibo")).unwrap().0, None, "newsnow".into(), true),
    ];
    let parsed = opml::parse_opml(&opml::build_opml(&rows)).unwrap();
    for (item, row) in parsed.iter().zip(&rows) {
        assert_eq!(item.kind, row.4);
        assert_eq!(item.link_only, row.5);
        assert_eq!(resolve_new_source(&input(&item.kind, &item.url)).unwrap().0, row.2);
    }
}

fn live(kind: &str, url: &str) {
    let (url, _) = resolve_new_source(&input(kind, url)).unwrap();
    let source = Source { id: 0, url, kind: kind.into(), etag: None, last_modified: None, allow_private_network: false, failures: 0, flaresolverr_url: None };
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    let result = runtime.block_on(fetch_source(&source, None)).unwrap_or_else(|error| panic!("{kind}: {error}"));
    let FetchResult::Updated { entries, url, .. } = result else { panic!("A fresh request must return data") };
    assert!(!entries.is_empty(), "No entries from {url}");
    let unique = entries.iter().map(|entry| &entry.external_id).collect::<std::collections::HashSet<_>>();
    assert_eq!(unique.len(), entries.len());
    assert!(entries.iter().all(|entry| !entry.title.is_empty() && network::validated_url(&entry.url).is_ok()));
    println!("{kind}: {} entries from {url}", entries.len());
}

#[test]
#[ignore = "requires public network; run explicitly for release verification"]
fn live_github_releases() { live("github", "tauri-apps/tauri"); }

#[test]
#[ignore = "requires public network; run explicitly for release verification"]
fn live_github_discovery() { live("github", "search:language:rust stars:>1000"); }

#[test]
#[ignore = "requires public network; run explicitly for release verification"]
fn live_hacker_news() { live("hackernews", "top"); }

#[test]
#[ignore = "requires public network; run explicitly for release verification"]
fn live_newsnow_sources() {
    for source in ["zhihu", "weibo", "baidu", "bilibili-hot-search"] { live("newsnow", source); }
}

#[test]
#[ignore = "requires public network; run explicitly for release verification"]
fn live_juya_fulltext_from_bilibili_page() {
    // Use the original address here to cover old subscriptions created before
    // the add-source form learned the alias, not just already-canonical URLs.
    let source = Source {
        id: 0, kind: "rss".into(), url: "https://www.bilibili.com/toy/juya-ai-daily/index.html".into(),
        etag: None, last_modified: None, allow_private_network: false, failures: 0, flaresolverr_url: None,
    };
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    let FetchResult::Updated { entries, url, .. } = runtime.block_on(fetch_source(&source, None)).unwrap() else { panic!("Expected fresh feed data") };
    assert_eq!(url, feeds::JUYA_FEED_URL);
    assert!(!entries.is_empty());
    assert!(entries.iter().all(|entry| entry.url.starts_with("https://daily.juya.uk/issues/") && entry.kind == "article" && entry.bvid.is_none() && entry.published_at > 0));
    assert!(entries.iter().any(|entry| entry.content_html.contains("<img")));
    assert!(entries.iter().any(|entry| entry.content_html.contains("https://www.bilibili.com/video/")));
    assert!(entries.iter().all(|entry| !entry.content_html.contains("<script")));
    assert!(entries.iter().any(|entry| entry.content_html.contains("id=\"mudu-content-s")));
    println!("Juya: {} full-text daily issues, latest: {}", entries.len(), entries[0].title);
}

