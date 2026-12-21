use quick_xml::events::Event;
use quick_xml::Reader;

pub struct OpmlFeed {
    pub title: String,
    pub url: String,
    pub folder: String,
    pub kind: String,
    pub link_only: bool,
}

/// Parse an OPML 2.0 document into feed entries. Nested outlines become
/// folder names joined with `/`; only outlines carrying `xmlUrl` count as
/// subscriptions.
pub fn parse_opml(content: &str) -> Result<Vec<OpmlFeed>, String> {
    let mut reader = Reader::from_str(content);
    reader.config_mut().trim_text(true);
    let mut feeds = Vec::new();
    let mut folders: Vec<String> = Vec::new();
    // Tracks whether each open <outline> pushed a folder name, so the matching
    // End event pops exactly what its Start pushed.
    let mut opened_folders: Vec<bool> = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(element)) if is_outline(&element) => {
                let attributes = outline_attributes(&element);
                if let Some(url) = attributes.xml_url {
                    feeds.push(OpmlFeed {
                        title: attributes.title.unwrap_or_default(),
                        url,
                        folder: current_folder(&folders),
                        kind: attributes.kind,
                        link_only: attributes.link_only,
                    });
                    opened_folders.push(false);
                } else {
                    folders.push(attributes.title.unwrap_or_default());
                    opened_folders.push(true);
                }
            }
            Ok(Event::Empty(element)) if is_outline(&element) => {
                let attributes = outline_attributes(&element);
                if let Some(url) = attributes.xml_url {
                    feeds.push(OpmlFeed {
                        title: attributes.title.unwrap_or_default(),
                        url,
                        folder: current_folder(&folders),
                        kind: attributes.kind,
                        link_only: attributes.link_only,
                    });
                }
            }
            Ok(Event::End(element)) if element.name().as_ref() == b"outline" => {
                if opened_folders.pop() == Some(true) {
                    folders.pop();
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => return Err("OPML 文件无法解析".into()),
            _ => (),
        }
    }
    if feeds.is_empty() {
        return Err("OPML 中没有找到带订阅地址的条目".into());
    }
    Ok(feeds)
}

/// Render subscriptions grouped by folder as an OPML 2.0 document. Rows must
/// be ordered by folder so each folder becomes a single outline node.
pub fn build_opml(rows: &[(String, String, String, Option<String>, String, bool)]) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n<head><title>暮读订阅</title><dateCreated>",
    );
    out.push_str(&chrono::Local::now().to_rfc2822());
    out.push_str("</dateCreated></head>\n<body>\n");
    let mut open_folder: Option<String> = None;
    for (folder, title, url, site_url, kind, link_only) in rows {
        let folder_name = if folder.is_empty() {
            "我的订阅"
        } else {
            folder
        };
        if open_folder.as_deref() != Some(folder_name) {
            if open_folder.is_some() {
                out.push_str("  </outline>\n");
            }
            out.push_str(&format!(
                "  <outline text=\"{}\">\n",
                escape_xml(folder_name)
            ));
            open_folder = Some(folder_name.to_owned());
        }
        let site = site_url
            .as_ref()
            .map(|site| format!(" htmlUrl=\"{}\"", escape_xml(site)))
            .unwrap_or_default();
        out.push_str(&format!(
            "    <outline type=\"rss\" text=\"{}\" title=\"{}\" xmlUrl=\"{}\" muduKind=\"{}\" muduLinkOnly=\"{}\"{}/>\n",
            escape_xml(title),
            escape_xml(title),
            escape_xml(url),
            escape_xml(supported_kind(kind)),
            escape_xml(if *link_only { "true" } else { "false" }),
            site
        ));
    }
    if open_folder.is_some() {
        out.push_str("  </outline>\n");
    }
    out.push_str("</body>\n</opml>\n");
    out
}

fn is_outline(element: &quick_xml::events::BytesStart<'_>) -> bool {
    element.name().as_ref() == b"outline"
}

fn current_folder(folders: &[String]) -> String {
    folders
        .iter()
        .filter(|folder| !folder.trim().is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join("/")
}

struct OutlineAttributes {
    title: Option<String>,
    xml_url: Option<String>,
    kind: String,
    link_only: bool,
}

fn outline_attributes(element: &quick_xml::events::BytesStart<'_>) -> OutlineAttributes {
    let mut attributes = OutlineAttributes {
        title: None,
        xml_url: None,
        kind: "rss".into(),
        link_only: false,
    };
    for attribute in element.attributes().flatten() {
        let value = String::from_utf8_lossy(&attribute.value);
        let value = unescape_xml(&value);
        match attribute.key.as_ref() {
            b"text" | b"title" if attributes.title.is_none() => attributes.title = Some(value),
            b"xmlUrl" if attributes.xml_url.is_none() => attributes.xml_url = Some(value),
            b"muduKind" => attributes.kind = supported_kind(&value).to_owned(),
            b"muduLinkOnly" => attributes.link_only = value.eq_ignore_ascii_case("true"),
            _ => (),
        }
    }
    attributes
}

/// Other readers continue to see standard RSS outlines. Only the app's
/// explicit extension can select a native API provider on reimport.
fn supported_kind(kind: &str) -> &str {
    match kind {
        "github" | "hackernews" | "newsnow" | "rss" | "bilibili" | "cctv" => kind,
        "linuxdo" => "linuxdo",
        _ => "rss",
    }
}

/// Unescape the predefined XML entities. `&amp;` is handled last so escaped
/// entity names themselves survive a round trip.
fn unescape_xml(input: &str) -> String {
    input
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn escape_xml(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_folders_and_duplicate_urls_survive_parsing() {
        let document = r#"<?xml version="1.0" encoding="UTF-8"?>
<opml version="2.0"><head><title>Export</title></head><body>
<outline text="技术">
  <outline text="&lt;A&gt; &amp; B" type="rss" xmlUrl="https://a.example/rss"/>
  <outline text="播客">
    <outline type="rss" xmlUrl="https://pod.example/feed.mp3"/>
  </outline>
</outline>
<outline text="单独" type="rss" xmlUrl="https://s.example/atom"/>
</body></opml>"#;
        let feeds = parse_opml(document).unwrap();
        assert_eq!(feeds.len(), 3);
        assert_eq!(feeds[0].title, "<A> & B");
        assert_eq!(feeds[0].folder, "技术");
        assert_eq!(feeds[1].folder, "技术/播客");
        assert_eq!(feeds[2].folder, "");
        assert_eq!(feeds[1].url, "https://pod.example/feed.mp3");
        assert!(parse_opml("<opml version=\"2.0\"><body></body></opml>").is_err());
        assert!(parse_opml("not xml at all <<<<").is_err());
    }

    #[test]
    fn export_round_trips_through_import() {
        let rows = vec![
            (
                String::new(),
                "首个".into(),
                "https://a.example/rss".into(),
                None,
                "rss".into(),
                false,
            ),
            (
                "技术".into(),
                "含\"引号\"与&符".into(),
                "https://b.example/rss".into(),
                Some("https://b.example/".into()),
                "rss".into(),
                false,
            ),
            (
                "技术".into(),
                "第二条".into(),
                "https://c.example/rss".into(),
                None,
                "rss".into(),
                false,
            ),
        ];
        let document = build_opml(&rows);
        assert!(document.contains("htmlUrl=\"https://b.example/\""));
        assert!(document.contains("&quot;引号&quot;与&amp;符"));
        let feeds = parse_opml(&document).unwrap();
        assert_eq!(feeds.len(), 3);
        assert_eq!(feeds[0].folder, "我的订阅");
        assert_eq!(feeds[0].title, "首个");
        assert_eq!(feeds[1].folder, "技术");
        assert_eq!(feeds[1].title, "含\"引号\"与&符");
        assert_eq!(feeds[2].url, "https://c.example/rss");
    }

    #[test]
    fn folders_reopen_after_sibling_groups() {
        let rows = vec![
            (
                "甲".into(),
                "一".into(),
                "https://a.example/rss".into(),
                None,
                "rss".into(),
                false,
            ),
            (
                "乙".into(),
                "二".into(),
                "https://b.example/rss".into(),
                None,
                "rss".into(),
                false,
            ),
            (
                "甲".into(),
                "三".into(),
                "https://c.example/rss".into(),
                None,
                "rss".into(),
                false,
            ),
        ];
        let document = build_opml(&rows);
        assert_eq!(document.matches("<outline text=\"甲\">").count(), 2);
        assert_eq!(document.matches("</outline>").count(), 3);
    }

    #[test]
    fn native_api_providers_and_link_mode_round_trip_with_escaped_attributes() {
        let rows = ["github", "hackernews", "newsnow", "rss", "bilibili"]
            .iter()
            .enumerate()
            .map(|(index, kind)| {
                (
                    "技术 & \"更新\"".into(),
                    format!("<{kind}> & \"名称\""),
                    format!("https://example.com/api/s?id={kind}&filter=\"quoted\""),
                    Some("https://example.com/?q=\"x\"&key='y'".into()),
                    (*kind).into(),
                    index % 2 == 0,
                )
            })
            .collect::<Vec<_>>();
        let document = build_opml(&rows);
        assert_eq!(document.matches("type=\"rss\"").count(), rows.len());
        assert!(document.contains("&amp;filter=&quot;quoted&quot;"));
        assert!(document
            .contains("htmlUrl=\"https://example.com/?q=&quot;x&quot;&amp;key=&apos;y&apos;\""));
        let parsed = parse_opml(&document).unwrap();
        for (row, feed) in rows.iter().zip(parsed) {
            assert_eq!(feed.folder, row.0);
            assert_eq!(feed.title, row.1);
            assert_eq!(feed.url, row.2);
            assert_eq!(feed.kind, row.4);
            assert_eq!(feed.link_only, row.5);
        }
    }

    #[test]
    fn unknown_kinds_fall_back_and_ordinary_atom_rss_keep_defaults() {
        let document = r#"<opml version="2.0"><body>
            <outline type="rss" xmlUrl="https://a.example/rss" muduKind="unknown"/>
            <outline type="atom" xmlUrl="https://b.example/atom"/>
            <outline type="github" xmlUrl="https://c.example/feed"/>
            <outline type="rss" muduKind="newsnow" muduLinkOnly="true" xmlUrl="https://d.example/api/s?id=zhihu"></outline>
        </body></opml>"#;
        let parsed = parse_opml(document).unwrap();
        assert_eq!(parsed.len(), 4);
        for feed in &parsed[..3] {
            assert_eq!(feed.kind, "rss");
            assert!(!feed.link_only);
        }
        assert_eq!(parsed[3].kind, "newsnow");
        assert!(parsed[3].link_only);
        let exported = build_opml(&[(
            "".into(),
            "unknown".into(),
            "https://e.example/".into(),
            None,
            "\" onload=\"bad".into(),
            false,
        )]);
        assert!(exported.contains("muduKind=\"rss\""));
        assert!(!exported.contains("onload="));
    }
}
