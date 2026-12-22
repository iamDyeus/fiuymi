//! The masking engine: turns real addresses into display addresses and back.
//!
//! Everything here is pure string/URL work so it can be tested without a window.

use serde::{Deserialize, Serialize};
use url::Url;

/// One "show X instead of Y" entry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    /// Where the site really lives, e.g. `https://myappdomain.com` or `http://localhost:3000`.
    pub real: String,
    /// What the address bar shows, e.g. `stealth-startup.com`.
    pub alias: String,
    /// Words to replace on the site's pages.
    #[serde(default)]
    pub texts: Vec<TextSwap>,
    /// Images to replace on the site's pages.
    #[serde(default)]
    pub images: Vec<ImageSwap>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextSwap {
    pub find: String,
    pub replace: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImageSwap {
    /// Recognises the original wherever it appears; made by `swap.js`.
    pub key: String,
    /// `img`, `svg` or `background`.
    pub kind: String,
    /// Size of the original, so the page keeps its layout.
    pub w: u32,
    pub h: u32,
    /// The replacement, as a `data:` URL.
    pub image: String,
}

impl ImageSwap {
    pub fn is_valid(&self) -> bool {
        let safe = |c: char| c.is_ascii_alphanumeric() || "+/=;,:.-_%".contains(c);
        self.image.starts_with("data:image/")
            && self.image.len() < 8_000_000
            && self.image.chars().all(safe)
            && self.key.len() < 4_000
    }
}

/// Names we refuse as a display address. This is a demo tool for your own product; showing a
/// bank's or a government's address over some other site is only useful for fooling people.
const PROTECTED_NAMES: &[&str] = &[
    "airbnb", "aliexpress", "amazon", "americanexpress", "anthropic", "apple", "axisbank",
    "bankofamerica", "barclays", "binance", "capitalone", "cashapp", "chase", "citi", "citibank",
    "claude", "coinbase", "discord", "dropbox", "ebay", "facebook", "flipkart", "github", "gmail",
    "google", "googlepay", "hdfc", "hdfcbank", "hsbc", "icici", "icicibank", "icloud", "instagram",
    "kotak", "kraken", "linkedin", "metamask", "microsoft", "microsoftonline", "netflix",
    "onlinesbi", "openai", "outlook", "paypal", "paytm", "phonepe", "razorpay", "reddit",
    "revolut", "sbi", "schwab", "shopify", "snapchat", "steamcommunity", "steampowered", "stripe",
    "telegram", "tiktok", "twitter", "usbank", "venmo", "wellsfargo", "whatsapp", "wise", "yahoo",
    "youtube", "zerodha",
];
const PROTECTED_SUFFIX_LABELS: &[&str] = &["gov", "mil", "bank", "gouv", "nic"];

struct Real {
    scheme: String,
    host: String,
    port: Option<u16>,
}

impl Rule {
    /// Validates what the user typed and normalises it. Accepts full URLs or bare hosts.
    pub fn parse(real: &str, alias: &str) -> Result<Rule, String> {
        let real_url = parse_site(real).ok_or("Enter your real site, like myappdomain.com")?;
        let alias_url = parse_site(alias).ok_or("Enter a display address, like stealth-startup.com")?;

        let host = strip_www(real_url.host_str().unwrap_or_default());
        // Pages of these sites can be rewritten, so this has to be a site of your own.
        if is_protected(host, true) {
            return Err(format!("{host} belongs to someone else. The real site has to be your own."));
        }
        let mut real = format!("{}://{host}", real_url.scheme());
        if let Some(port) = real_url.port() {
            real.push_str(&format!(":{port}"));
        }

        let alias = strip_www(alias_url.host_str().unwrap_or_default()).to_string();
        if alias_url.domain().is_none() || !alias.contains('.') {
            return Err("The display address needs to be a domain, like stealth-startup.com".into());
        }
        if is_protected(&alias, false) || alias.split('.').any(|l| l.starts_with("xn--")) {
            return Err(format!(
                "{alias} looks like a well-known company, bank or government address. Pick a made-up name or one you own."
            ));
        }
        if alias == host {
            return Err("The real site and the display address are the same".into());
        }
        Ok(Rule { real, alias, texts: vec![], images: vec![] })
    }

    /// What `swap.js` needs to know about this site.
    pub fn swap_config(&self) -> Option<serde_json::Value> {
        let real = self.real_parts()?;
        let port = real.port.map(|p| p.to_string()).unwrap_or_default();
        Some(serde_json::json!({ "host": real.host, "port": port, "texts": self.texts, "images": self.images }))
    }

    fn real_parts(&self) -> Option<Real> {
        let url = Url::parse(&self.real).ok()?;
        Some(Real {
            scheme: url.scheme().into(),
            host: url.host_str()?.into(),
            port: url.port(),
        })
    }
}

impl Real {
    fn covers(&self, url: &Url) -> bool {
        url.port_or_known_default() == port_or_default(self)
            && url.host_str().is_some_and(|h| subdomain_of(h, &self.host).is_some())
    }
}

/// `owner_only` looks at who owns the domain (`paypal.com`), not at every label, so that
/// hosting addresses such as `me.github.io` are fine.
fn is_protected(host: &str, owner_only: bool) -> bool {
    if owner_only && host.ends_with(".github.io") {
        return false;
    }
    let labels: Vec<&str> = host.split('.').collect();
    let n = labels.len();
    let country = n >= 3 && labels[n - 1].len() == 2 && matches!(labels[n - 2], "co" | "com" | "net" | "org");
    let names = if owner_only { &labels[n.saturating_sub(if country { 3 } else { 2 })..] } else { &labels[..] };
    names.iter().any(|l| PROTECTED_NAMES.contains(l))
        || labels[n.saturating_sub(2)..].iter().any(|l| PROTECTED_SUFFIX_LABELS.contains(l))
}

/// Case-insensitive replace, used for tab titles. `swap.js` does the same inside pages.
fn replace_text(text: &str, find: &str, to: &str) -> String {
    let (hay, needle): (Vec<char>, Vec<char>) = (text.chars().collect(), find.chars().collect());
    if needle.is_empty() {
        return text.to_string();
    }
    let same = |a: &char, b: &char| a.to_lowercase().eq(b.to_lowercase());
    let mut out = String::new();
    let mut i = 0;
    while i < hay.len() {
        if hay[i..].len() >= needle.len() && hay[i..].iter().zip(&needle).all(|(a, b)| same(a, b)) {
            out.push_str(to);
            i += needle.len();
        } else {
            out.push(hay[i]);
            i += 1;
        }
    }
    out
}

fn parse_site(text: &str) -> Option<Url> {
    let text = text.trim();
    if text.is_empty() || text.contains(char::is_whitespace) {
        return None;
    }
    let full = if text.contains("://") {
        text.to_string()
    } else {
        format!("{}://{text}", default_scheme(text))
    };
    let url = Url::parse(&full).ok()?;
    (matches!(url.scheme(), "http" | "https") && url.host_str().is_some()).then_some(url)
}

fn strip_www(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

/// Local servers rarely have certificates, everything else should be https.
fn default_scheme(address: &str) -> &'static str {
    let host = address.split(['/', ':', '?', '#']).next().unwrap_or("");
    let private = host == "localhost"
        || host.ends_with(".localhost")
        || host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_private() || ip.is_loopback());
    if private { "http" } else { "https" }
}

/// `app.site.com` under `site.com` -> `Some("app.")`; `site.com` itself -> `Some("")`.
fn subdomain_of<'a>(host: &'a str, base: &str) -> Option<&'a str> {
    let prefix = host.strip_suffix(base)?;
    (prefix.is_empty() || prefix.ends_with('.')).then_some(prefix)
}

/// Replaces `from` with `to` wherever it stands as a host name inside `text`: plain, in a page
/// title, or percent-encoded in a query such as `?redirect_uri=https%3A%2F%2Fapp.site.com`.
fn replace_host(text: &str, from: &str, to: &str) -> String {
    if from.is_empty() {
        return text.to_string();
    }
    let lower = text.to_ascii_lowercase(); // same byte offsets as `text`
    let bytes = lower.as_bytes();
    let is_name = |b: u8| b.is_ascii_alphanumeric() || b == b'-';
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    let mut search = 0;
    while let Some(found) = lower[search..].find(from) {
        let start = search + found;
        let end = start + from.len();
        let after_escape = start >= 3
            && bytes[start - 3] == b'%'
            && bytes[start - 2].is_ascii_hexdigit()
            && bytes[start - 1].is_ascii_hexdigit();
        let starts_ok = start == 0 || after_escape || !is_name(bytes[start - 1]);
        let ends_ok = match bytes.get(end) {
            None => true,
            Some(b'.') => !bytes.get(end + 1).is_some_and(|b| is_name(*b)),
            Some(b) => !is_name(*b),
        };
        if starts_ok && ends_ok {
            out.push_str(&text[done..start]);
            out.push_str(to);
            done = end;
        }
        search = end;
    }
    out.push_str(&text[done..]);
    out
}

pub struct Masker<'a> {
    rules: Vec<(&'a Rule, Real)>,
}

impl<'a> Masker<'a> {
    pub fn new(enabled: bool, rules: &'a [Rule]) -> Self {
        let mut rules: Vec<_> = if enabled {
            rules.iter().filter_map(|r| Some((r, r.real_parts()?))).collect()
        } else {
            vec![]
        };
        // Most specific first, so a rule for `app.site.com` beats one for `site.com`.
        rules.sort_by_key(|(_, real)| std::cmp::Reverse(real.host.len()));
        Masker { rules }
    }

    /// Hides every mention of a real host in free text (page titles, query strings).
    pub fn text(&self, text: &str) -> String {
        let mut out = text.to_string();
        for (rule, real) in &self.rules {
            if let Some(port) = real.port {
                out = replace_host(&out, &format!("{}:{port}", real.host), &rule.alias);
                out = replace_host(&out, &format!("{}%3a{port}", real.host), &rule.alias);
            }
            // A bare "localhost" is not a secret and is common in ordinary text.
            if real.host != "localhost" {
                out = replace_host(&out, &real.host, &rule.alias);
            }
        }
        out
    }

    /// The rule for one of the user's own sites, if `url` is on it.
    pub fn site(&self, url: &Url) -> Option<&'a Rule> {
        self.rules.iter().find(|(_, real)| real.covers(url)).map(|(rule, _)| *rule)
    }

    /// A page title as it should appear on the tab.
    pub fn title(&self, url: &Url, title: &str) -> String {
        let mut out = title.to_string();
        if let Some(rule) = self.site(url) {
            let mut texts: Vec<_> = rule.texts.iter().collect();
            texts.sort_by_key(|t| std::cmp::Reverse(t.find.chars().count()));
            for t in texts {
                out = replace_text(&out, &t.find, &t.replace);
            }
        }
        self.text(&out)
    }

    /// The address to show for a page.
    pub fn display(&self, url: &Url) -> String {
        for (rule, real) in &self.rules {
            let Some(host) = url.host_str() else { break };
            if url.port_or_known_default() != port_or_default(real) {
                continue;
            }
            if let Some(sub) = subdomain_of(host, &real.host) {
                let mut rest = url[url::Position::BeforePath..].to_string();
                if rest == "/" {
                    rest.clear();
                }
                return format!("https://{sub}{}{}", rule.alias, self.text(&rest));
            }
        }
        self.text(url.as_str())
    }

    /// Maps a display address back to the real one. Real addresses pass through untouched.
    pub fn resolve(&self, url: &Url) -> Url {
        let mut by_alias: Vec<_> = self.rules.iter().collect();
        by_alias.sort_by_key(|(rule, _)| std::cmp::Reverse(rule.alias.len()));
        for (rule, real) in by_alias {
            let Some(sub) = url.host_str().and_then(|h| subdomain_of(h, &rule.alias)) else {
                continue;
            };
            let sub = if sub == "www." { "" } else { sub };
            let port = real.port.map(|p| format!(":{p}")).unwrap_or_default();
            let rest = &url[url::Position::BeforePath..];
            let host_port = format!("{}{port}", real.host);
            let rest = replace_host(rest, &rule.alias, &host_port);
            if let Ok(resolved) = Url::parse(&format!("{}://{sub}{host_port}{rest}", real.scheme)) {
                return resolved;
            }
        }
        url.clone()
    }

    /// Turns whatever was typed in the address bar into a page to load.
    pub fn parse_input(&self, input: &str, search: &str) -> Option<Url> {
        let input = input.trim();
        if input.is_empty() {
            return None;
        }
        if input.starts_with("http://") || input.starts_with("https://") {
            if let Ok(url) = Url::parse(input) {
                return Some(self.resolve(&url));
            }
        }
        let host = input.split(['/', '?', '#']).next().unwrap_or("");
        let (name, port) = host.split_once(':').unwrap_or((host, ""));
        let looks_like_host = !input.contains(char::is_whitespace)
            && !name.is_empty()
            && port.chars().all(|c| c.is_ascii_digit())
            && (name == "localhost"
                || (name.contains('.') && !name.starts_with('.') && !name.ends_with('.')));
        if looks_like_host {
            if let Ok(url) = Url::parse(&format!("{}://{input}", default_scheme(input))) {
                return Some(self.resolve(&url));
            }
        }
        let query: String = url::form_urlencoded::byte_serialize(input.as_bytes()).collect();
        Url::parse(&search.replace("%s", &query)).ok()
    }
}

fn port_or_default(real: &Real) -> Option<u16> {
    real.port.or(match real.scheme.as_str() {
        "http" => Some(80),
        _ => Some(443),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH: &str = "https://duckduckgo.com/?q=%s";

    fn rules() -> Vec<Rule> {
        vec![
            Rule::parse("myappdomain.com", "stealth-startup.com").unwrap(),
            Rule::parse("http://localhost:3000", "local-demo.dev").unwrap(),
        ]
    }
    fn show(url: &str) -> String {
        Masker::new(true, &rules()).display(&Url::parse(url).unwrap())
    }
    fn go(text: &str) -> String {
        Masker::new(true, &rules()).parse_input(text, SEARCH).unwrap().into()
    }

    #[test]
    fn shows_alias_for_every_page_and_subdomain() {
        assert_eq!(show("https://myappdomain.com/"), "https://stealth-startup.com");
        assert_eq!(show("https://app.myappdomain.com/signin?a=1#x"), "https://app.stealth-startup.com/signin?a=1#x");
        assert_eq!(show("http://localhost:3000/x"), "https://local-demo.dev/x");
    }

    #[test]
    fn leaves_other_sites_alone() {
        assert_eq!(show("https://example.org/a"), "https://example.org/a");
        assert_eq!(show("https://notmyappdomain.com/"), "https://notmyappdomain.com/");
        assert_eq!(show("https://myappdomain.com.evil.org/"), "https://myappdomain.com.evil.org/");
        assert_eq!(show("http://localhost:9999/"), "http://localhost:9999/");
    }

    #[test]
    fn hides_real_host_inside_query_strings_and_titles() {
        let shown = show("https://accounts.example.com/o?redirect_uri=https%3A%2F%2Fapp.myappdomain.com%2Fcb");
        assert_eq!(shown, "https://accounts.example.com/o?redirect_uri=https%3A%2F%2Fapp.stealth-startup.com%2Fcb");
        assert!(!show("https://a.example.com/?r=http%3A%2F%2Flocalhost%3A3000%2F").contains("3000"));
        let r = rules();
        assert_eq!(Masker::new(true, &r).text("MyAppDomain.com – café"), "stealth-startup.com – café");
    }

    #[test]
    fn typing_the_alias_opens_the_real_site() {
        assert_eq!(go("stealth-startup.com"), "https://myappdomain.com/");
        assert_eq!(go("www.stealth-startup.com"), "https://myappdomain.com/");
        assert_eq!(go("app.stealth-startup.com/signin"), "https://app.myappdomain.com/signin");
        assert_eq!(go("https://local-demo.dev/x?q=1"), "http://localhost:3000/x?q=1");
        assert_eq!(go("myappdomain.com/a"), "https://myappdomain.com/a");
    }

    #[test]
    fn display_and_resolve_round_trip() {
        for url in ["https://app.myappdomain.com/a/b?next=https%3A%2F%2Fmyappdomain.com%2Fc", "http://localhost:3000/z"] {
            assert_eq!(go(&show(url)), url);
        }
    }

    #[test]
    fn other_input() {
        assert_eq!(go("hello world"), "https://duckduckgo.com/?q=hello+world");
        assert_eq!(go("what is rust?"), "https://duckduckgo.com/?q=what+is+rust%3F");
        assert_eq!(go("localhost:8080/a"), "http://localhost:8080/a");
        assert_eq!(go("192.168.1.5"), "http://192.168.1.5/");
        assert_eq!(go("example.org"), "https://example.org/");
    }

    #[test]
    fn switched_off_shows_the_truth() {
        let r = rules();
        let m = Masker::new(false, &r);
        assert_eq!(m.display(&Url::parse("https://myappdomain.com/a").unwrap()), "https://myappdomain.com/a");
    }

    #[test]
    fn titles_use_the_replacement_words_only_on_own_sites() {
        let mut r = rules();
        r[0].texts = vec![TextSwap { find: "Acme".into(), replace: "Acme Demo".into() }];
        let m = Masker::new(true, &r);
        let title = |url: &str| m.title(&Url::parse(url).unwrap(), "ACME – é acme");
        assert_eq!(title("https://app.myappdomain.com/x"), "Acme Demo – é Acme Demo");
        assert_eq!(title("https://example.org/"), "ACME – é acme");
    }

    #[test]
    fn real_site_must_be_your_own() {
        for real in ["paypal.com", "www.chase.com", "amazon.co.uk", "irs.gov"] {
            assert!(Rule::parse(real, "stealth-startup.com").is_err(), "{real}");
        }
        for real in ["me.github.io", "localhost:3000", "myapp.vercel.app", "google.myappdomain.com"] {
            assert!(Rule::parse(real, "stealth-startup.com").is_ok(), "{real}");
        }
    }

    #[test]
    fn specific_rule_wins() {
        let r = vec![
            Rule::parse("site.com", "one.dev").unwrap(),
            Rule::parse("app.site.com", "two.dev").unwrap(),
        ];
        let m = Masker::new(true, &r);
        assert_eq!(m.display(&Url::parse("https://app.site.com/x").unwrap()), "https://two.dev/x");
        assert_eq!(m.resolve(&Url::parse("https://two.dev/x").unwrap()).as_str(), "https://app.site.com/x");
    }

    #[test]
    fn rejects_bad_aliases() {
        for alias in ["paypal.com", "login.paypal.com", "irs.gov", "tax.gov.in", "xn--pple-43d.com", "nodot", "", "1.2.3.4"] {
            assert!(Rule::parse("myappdomain.com", alias).is_err(), "{alias}");
        }
        assert!(Rule::parse("a.com", "a.com").is_err());
        assert!(Rule::parse("https://www.a.com/path", "https://b.dev/").is_ok_and(|r| r.real == "https://a.com" && r.alias == "b.dev"));
    }
}
