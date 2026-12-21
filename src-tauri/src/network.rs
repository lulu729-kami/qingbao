use reqwest::header::{ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED, LOCATION};
use reqwest::{Client, Proxy, StatusCode};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;
use url::Url;

pub(crate) const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
const MAX_REDIRECTS: usize = 5;

pub(crate) enum DocumentResponse {
    NotModified {
        etag: Option<String>,
        last_modified: Option<String>,
    },
    Body {
        url: String,
        bytes: Vec<u8>,
        etag: Option<String>,
        last_modified: Option<String>,
    },
}

/// Direct connections resolve once per hop, validate every returned address,
/// and pin the connection to those addresses. Remote hosts instead follow the
/// Windows system proxy (e.g. Clash Verge) while it is enabled, so the proxy
/// resolves DNS and the address pins cannot apply there.
pub(crate) async fn fetch_document(
    input: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
    allow_private: bool,
) -> Result<DocumentResponse, String> {
    fetch_document_with_accept(
        input, etag, last_modified, allow_private,
        "application/rss+xml, application/atom+xml, application/feed+json, application/xml, text/xml, text/html;q=0.8, */*;q=0.5",
        None,
        None,
    ).await
}

pub(crate) async fn fetch_document_with_cookie(
    input: &str,
    cookie: &str,
    allow_private: bool,
) -> Result<DocumentResponse, String> {
    fetch_document_with_accept(
        input, None, None, allow_private,
        "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        None,
        Some(cookie),
    ).await
}

/// Native platform APIs negotiate JSON rather than an RSS/HTML document.
/// Keep the same proxy, redirect, address validation and response-size policy.
pub(crate) async fn fetch_json_document(
    input: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
    allow_private: bool,
) -> Result<DocumentResponse, String> {
    fetch_document_with_accept(input, etag, last_modified, allow_private, "application/json", None, None).await
}

/// NewsNow's public edge accepts a browser-compatible application identifier.
/// Identify Mudu explicitly; this does not bypass interactive challenges.
pub(crate) async fn fetch_newsnow_document(
    input: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
    allow_private: bool,
) -> Result<DocumentResponse, String> {
    fetch_document_with_accept(
        input, etag, last_modified, allow_private, "application/json",
        Some("Mozilla/5.0 (compatible; Mudu/0.1; personal-feed-reader)"),
        None,
    ).await
}

async fn fetch_document_with_accept(
    input: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
    allow_private: bool,
    accept: &str,
    user_agent: Option<&str>,
    cookie: Option<&str>,
) -> Result<DocumentResponse, String> {
    let mut url = validated_url(input)?;
    let proxy_url = detect_system_proxy();
    for redirect_count in 0..=MAX_REDIRECTS {
        // Self-hosted feeds (localhost, private IP literals) always connect
        // directly so they keep working with a proxy switched on.
        let use_proxy = proxy_url.is_some() && !is_direct_target(&url);
        let mut addresses: Vec<SocketAddr> = Vec::new();
        let client = if use_proxy {
            client_builder()
                .proxy(
                    Proxy::all(proxy_url.as_deref().ok_or("系统代理地址无效")?)
                        .map_err(|_| "系统代理地址无效".to_owned())?,
                )
                .build()
                .map_err(|_| "无法创建订阅网络客户端".to_owned())?
        } else {
            let host = url.host_str().ok_or("订阅地址缺少主机名")?;
            addresses = resolve_addresses(&url, allow_private).await?;
            client_builder()
                // System TLS (Schannel on Windows): no extra C toolchain
                // dependencies, certificates come from the OS store.
                .no_proxy()
                .resolve_to_addrs(host, &addresses)
                .build()
                .map_err(|_| "无法创建订阅网络客户端".to_owned())?
        };
        let mut request = client.get(url.clone()).header("Accept", accept);
        if let Some(value) = user_agent {
            request = request.header("User-Agent", value);
        }
        if let Some(value) = cookie {
            request = request.header("Cookie", value);
        }
        if let Some(value) = etag {
            request = request.header(IF_NONE_MATCH, value);
        }
        if let Some(value) = last_modified {
            request = request.header(IF_MODIFIED_SINCE, value);
        }
        let mut response = request
            .send()
            .await
            .map_err(|error| network_error(&error))?;

        // Verify the connected peer as well as the DNS result (direct mode
        // only: through a proxy the peer is the proxy itself). IP literals do
        // not need DNS overrides, but still pass the same address policy.
        if !use_proxy {
            if let Some(peer) = response.remote_addr() {
                let port = url.port_or_known_default().unwrap_or_default();
                if peer.port() != port
                    || !addresses.iter().any(|address| address.ip() == peer.ip())
                {
                    return Err("订阅连接地址与已验证的地址不一致".to_owned());
                }
            }
        }
        let response_etag = header_text(response.headers(), ETAG);
        let response_modified = header_text(response.headers(), LAST_MODIFIED);
        if response.status() == StatusCode::NOT_MODIFIED {
            return Ok(DocumentResponse::NotModified {
                etag: response_etag,
                last_modified: response_modified,
            });
        }
        if matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
            if redirect_count == MAX_REDIRECTS {
                return Err("订阅地址的重定向超过 5 次".to_owned());
            }
            let destination = response
                .headers()
                .get(LOCATION)
                .and_then(|value| value.to_str().ok())
                .ok_or("订阅重定向缺少有效地址")?;
            let next = url.join(destination).map_err(|_| "订阅重定向地址无效")?;
            url = validated_url(next.as_str())?;
            continue;
        }
        if !response.status().is_success() {
            let status = response.status().as_u16();
            if status == 429 {
                return Err("来源暂时限制请求频率，请稍后重试".to_owned());
            }
            if status == 403 && url.host_str() == Some("api.github.com") {
                return Err("GitHub 拒绝了请求，可能已达到匿名 API 配额；请稍后重试并确认仓库公开可读".to_owned());
            }
            return Err(format!("来源返回 HTTP {status}"));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|error| network_error(&error))?
        {
            // reqwest's gzip decoder runs before chunk(), so the limit applies
            // to decompressed bytes rather than the compressed Content-Length.
            if chunk.len() > MAX_RESPONSE_BYTES.saturating_sub(bytes.len()) {
                return Err("订阅内容超过 4 MiB，请使用较小的订阅源".to_owned());
            }
            bytes.extend_from_slice(&chunk);
        }
        return Ok(DocumentResponse::Body {
            url: url.to_string(),
            bytes,
            etag: response_etag,
            last_modified: response_modified,
        });
    }
    Err("无法完成订阅请求".to_owned())
}

fn client_builder() -> reqwest::ClientBuilder {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(25))
        .gzip(true)
        .user_agent("Mudu/0.1 (+personal-feed-reader)")
}

/// Remote-only API calls (translation) follow the Windows system proxy when
/// one is enabled: the endpoints they hit are exactly the kind that stay
/// unreachable without it, and there is no address pinning to preserve.
pub(crate) fn remote_api_client() -> Result<Client, String> {
    let builder = match detect_system_proxy() {
        Some(proxy_url) => client_builder()
            .proxy(Proxy::all(&proxy_url).map_err(|_| "系统代理地址无效".to_owned())?),
        None => client_builder(),
    };
    builder.build().map_err(|_| "无法创建网络客户端".to_owned())
}

/// AI requests can stream for minutes, so they need a longer budget than feed
/// fetches. Local endpoints (a loopback model router) skip the system proxy,
/// exactly like self-hosted feeds do.
pub(crate) fn ai_api_client(direct: bool) -> Result<Client, String> {
    let mut builder = Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(300))
        .gzip(true)
        .user_agent("Mudu/0.1 (+personal-feed-reader)");
    if direct {
        builder = builder.no_proxy();
    } else if let Some(proxy_url) = detect_system_proxy() {
        builder = builder
            .proxy(Proxy::all(&proxy_url).map_err(|_| "系统代理地址无效".to_owned())?);
    }
    builder.build().map_err(|_| "无法创建网络客户端".to_owned())
}

/// Local names and IP literals always connect directly: self-hosted feeds
/// must keep working while a system proxy is on, and IP literals keep the
/// address-pinning path.
pub(crate) fn is_direct_target(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(host)) => {
            let host = host.to_ascii_lowercase();
            host == "localhost" || host.ends_with(".localhost")
        }
        _ => true,
    }
}

/// Read the per-user WinINET proxy — the switch Clash Verge and other
/// clients toggle when they turn the system proxy on or off — so RSS fetches
/// follow it automatically. Returns a full proxy URL when enabled.
#[cfg(windows)]
fn detect_system_proxy() -> Option<String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    // Reader can use a proxy independently of Windows/Clash's system-proxy
    // switch. This also works with TUN fake-IP DNS, which direct address
    // validation correctly rejects. Local feed hosts still connect directly.
    // Keep this key stable: the installed compatibility repair uses it too.
    if let Ok(settings) = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\Mudu\\Network\\ReaderProxyCompatibilityV1___________")
    {
        if let Ok(enabled) = settings.get_value::<u32, _>("ProxyEnable") {
            if enabled == 0 {
                return None;
            }
            if let Ok(server) = settings.get_value::<String, _>("ProxyServer") {
                if let Some(proxy) = parse_wininet_proxy(&server) {
                    return Some(proxy);
                }
            }
        }
    }
    let settings = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings")
        .ok()?;
    let enabled: u32 = settings.get_value("ProxyEnable").ok()?;
    if enabled == 0 {
        return None;
    }
    let server: String = settings.get_value("ProxyServer").ok()?;
    parse_wininet_proxy(&server)
}

#[cfg(not(windows))]
fn detect_system_proxy() -> Option<String> {
    // Non-Windows desktops follow the common proxy environment variables.
    for key in [
        "HTTPS_PROXY",
        "https_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "ALL_PROXY",
        "all_proxy",
    ] {
        if let Ok(value) = std::env::var(key) {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_owned());
            }
        }
    }
    None
}

/// WinINET's ProxyServer is either "host:port" (one proxy for everything) or
/// "http=…;https=…;ftp=…". The HTTPS entry wins, then HTTP.
#[cfg(windows)]
fn parse_wininet_proxy(server: &str) -> Option<String> {
    let server = server.trim();
    if server.is_empty() {
        return None;
    }
    let host_port = if server.contains('=') {
        ["https", "http"]
            .into_iter()
            .find_map(|scheme| {
                server
                    .split(';')
                    .into_iter()
                    .find_map(|part| {
                        let part = part.trim();
                        part.strip_prefix(&format!("{scheme}="))
                            .filter(|value| !value.is_empty())
                            .map(str::to_owned)
                    })
            })?
    } else {
        server.rsplit("://").next().unwrap_or(server).to_owned()
    };
    let host_port = host_port.trim().trim_end_matches('/');
    if host_port.is_empty() {
        None
    } else {
        Some(format!("http://{host_port}"))
    }
}

pub(crate) fn validated_url(input: &str) -> Result<Url, String> {
    let mut url = Url::parse(input.trim()).map_err(|_| "请输入完整的 HTTP 或 HTTPS 地址")?;
    if !matches!(url.scheme(), "http" | "https") || url.host().is_none() {
        return Err("仅支持 HTTP 和 HTTPS 订阅地址".to_owned());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("订阅地址不能包含用户名或密码".to_owned());
    }
    url.set_fragment(None);
    Ok(url)
}

/// Content navigation keeps its fragment. Fetch/source URLs deliberately omit
/// it, but stripping it from an article link would destroy in-page anchors.
pub(crate) fn validated_navigation_url(input: &str) -> Result<Url, String> {
    let original = Url::parse(input.trim()).map_err(|_| "请输入完整的 HTTP 或 HTTPS 地址")?;
    let mut url = validated_url(input)?;
    url.set_fragment(original.fragment());
    Ok(url)
}

async fn resolve_addresses(url: &Url, allow_private: bool) -> Result<Vec<SocketAddr>, String> {
    let port = url.port_or_known_default().ok_or("订阅地址的端口无效")?;
    let addresses: Vec<SocketAddr> = match url.host().ok_or("订阅地址缺少主机名")? {
        url::Host::Ipv4(address) => vec![SocketAddr::new(IpAddr::V4(address), port)],
        url::Host::Ipv6(address) => vec![SocketAddr::new(IpAddr::V6(address), port)],
        url::Host::Domain(host) => {
            let resolved = tokio::time::timeout(
                Duration::from_secs(8),
                tokio::net::lookup_host((host, port)),
            )
            .await
            .map_err(|_| "解析来源主机名超时")?
            .map_err(|_| "无法解析来源主机名")?;
            resolved.collect()
        }
    };
    if addresses.is_empty() {
        return Err("来源主机名没有可用地址".to_owned());
    }
    if addresses
        .iter()
        .any(|address| !address_allowed(address.ip(), allow_private))
    {
        return Err("来源指向本机或内网地址，可在设置中允许自建内网订阅".to_owned());
    }
    Ok(addresses)
}

fn address_allowed(address: IpAddr, allow_private: bool) -> bool {
    match address {
        IpAddr::V4(address) => {
            if address.is_unspecified() || address.is_multicast() || address.is_broadcast() {
                return false;
            }
            allow_private || public_ipv4(address)
        }
        IpAddr::V6(address) => {
            if address.is_unspecified() || address.is_multicast() {
                return false;
            }
            if let Some(mapped) = address.to_ipv4_mapped() {
                return address_allowed(IpAddr::V4(mapped), allow_private);
            }
            allow_private || public_ipv6(address)
        }
    }
}

fn public_ipv4(address: Ipv4Addr) -> bool {
    let [a, b, c, _] = address.octets();
    !(a == 0
        || a == 10
        || a == 127
        || a >= 224
        || (a == 100 && (64..=127).contains(&b))
        || (a == 169 && b == 254)
        || (a == 172 && (16..=31).contains(&b))
        || (a == 192 && b == 168)
        || (a == 192 && b == 0 && (c == 0 || c == 2))
        || (a == 192 && b == 88 && c == 99)
        || (a == 198 && (b == 18 || b == 19))
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113))
}

fn public_ipv6(address: Ipv6Addr) -> bool {
    let segments = address.segments();
    // Public unicast currently occupies 2000::/3. Exclude documentation,
    // protocol assignments, 6to4, and Teredo ranges that can tunnel private IPs.
    (segments[0] & 0xe000) == 0x2000
        && !(segments[0] == 0x2001 && segments[1] < 0x0200)
        && !(segments[0] == 0x2001 && segments[1] == 0x0db8)
        && segments[0] != 0x2002
        && !(segments[0] == 0x3fff && segments[1] < 0x1000)
}

fn header_text(
    headers: &reqwest::header::HeaderMap,
    name: reqwest::header::HeaderName,
) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

fn network_error(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "请求来源超时，请稍后重试".to_owned()
    } else if error.is_connect() {
        "无法连接来源，请检查网络或代理设置".to_owned()
    } else {
        "读取来源失败，请稍后重试".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_private_and_special_addresses_by_default() {
        for value in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.100.100.200",
            "0.0.0.0",
            "224.0.0.1",
            "198.18.0.1",
            "192.0.2.1",
            "::1",
            "fe80::1",
            "fc00::1",
            "::ffff:127.0.0.1",
            "2002:7f00:1::",
        ] {
            assert!(!address_allowed(value.parse().unwrap(), false), "{value}");
        }
        for value in ["1.1.1.1", "8.8.8.8", "2606:4700:4700::1111"] {
            assert!(address_allowed(value.parse().unwrap(), false), "{value}");
        }
        assert!(address_allowed("127.0.0.1".parse().unwrap(), true));
        assert!(address_allowed("::1".parse().unwrap(), true));
    }

    #[test]
    #[cfg(windows)]
    fn parses_wininet_proxy_server_formats() {
        assert_eq!(
            parse_wininet_proxy("127.0.0.1:7897").as_deref(),
            Some("http://127.0.0.1:7897")
        );
        assert_eq!(
            parse_wininet_proxy("http=127.0.0.1:8080;https=127.0.0.1:8443").as_deref(),
            Some("http://127.0.0.1:8443")
        );
        assert_eq!(
            parse_wininet_proxy("http://127.0.0.1:7897").as_deref(),
            Some("http://127.0.0.1:7897")
        );
        assert_eq!(parse_wininet_proxy(""), None);
        assert_eq!(parse_wininet_proxy("ftp=127.0.0.1:21"), None);
    }

    #[test]
    fn localhost_always_connects_directly() {
        assert!(is_direct_target(
            &validated_url("http://localhost:1200/rss").unwrap()
        ));
        assert!(is_direct_target(
            &validated_url("http://127.0.0.1:1200/rss").unwrap()
        ));
        assert!(!is_direct_target(
            &validated_url("https://blog.rust-lang.org/feed.xml").unwrap()
        ));
    }

    #[test]
    fn navigation_keeps_fragments_without_weakening_url_validation() {
        for input in [
            "https://example.com/article?q=1#part-2",
            "https://example.com/article#%E6%A8%A1%E5%9E%8B",
            "https://example.com/article#",
        ] {
            assert_eq!(validated_navigation_url(input).unwrap().as_str(), input);
            assert!(validated_url(input).unwrap().fragment().is_none());
        }
        for input in ["javascript:alert(1)#part", "file:///etc/passwd#part", "https://user:secret@example.com/#part"] {
            assert!(validated_navigation_url(input).is_err());
        }
    }

    #[test]
    fn validates_schemes_and_credentials() {
        assert!(validated_url("file:///etc/passwd").is_err());
        assert!(validated_url("https://user:secret@example.com/feed").is_err());
        assert_eq!(
            validated_url("https://example.com/feed#part")
                .unwrap()
                .as_str(),
            "https://example.com/feed"
        );
    }

    #[test]
    fn validates_redirect_destination_before_connecting() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 2048];
            let _ = stream.read(&mut request);
            stream.write_all(b"HTTP/1.1 302 Found\r\nLocation: file:///etc/passwd\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        });
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let result = runtime.block_on(fetch_document(
            &format!("http://127.0.0.1:{port}/feed"),
            None,
            None,
            true,
        ));
        assert!(result.is_err());
        server.join().unwrap();
    }
}
