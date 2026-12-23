//! Sites whose links aren't the file's own address (#34): a Google Drive link leads to Drive's
//! viewer, not to the file. `download::get` asks these hooks on its way to the file; everything a
//! site knows stays in its own module, so the engine stays generic and a later site is one more
//! module here.

pub mod gdrive;

use url::Url;

/// A site's own refusal to give the file, in its words where it has them: no retry helps now,
/// and the interface says what to do instead (`Error::Refused`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Google Drive's own error page (most often: too many downloads of this file lately),
    /// with Google's words, in the language Google chose.
    Drive { message: String },
    /// The file isn't shared with everyone: sign in to Google (in the browser MDM takes the
    /// cookies from).
    SignIn,
    /// Signed in, but this account has no access (or the owner turned downloading off).
    NoAccess,
    /// A Drive folder: it lists files, it isn't one.
    Folder,
    /// A service account's refusal to unlock the link (#44, `crate::unlock`).
    Service {
        service: String,
        fault: crate::unlock::ServiceFault,
    },
}

impl std::fmt::Display for Refusal {
    /// English, for the command line and the event log (the app words it in its language).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::Drive { message } => {
                write!(f, "Google Drive won't give this file now: {message}")
            }
            Refusal::SignIn => write!(
                f,
                "this Google Drive file needs you to sign in: sign in to Google in your browser, \
                 then download it from there"
            ),
            Refusal::NoAccess => write!(
                f,
                "your Google account has no access to this file, or its owner turned off \
                 downloading"
            ),
            Refusal::Folder => write!(f, "this is a Google Drive folder, not a file"),
            Refusal::Service { service, fault } => write!(f, "{service}: {fault}"),
        }
    }
}

/// What a site's web page says about the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PageSays {
    /// Ask this address next (a confirmation form's target).
    Next(Url),
    /// The site refuses (its error page).
    Refused(Refusal),
    /// Nothing the site's rules know: the generic reading (meta refresh, the page itself) goes on.
    Nothing,
}

/// A link that names something that isn't a file (a Drive folder): refused before asking.
pub(crate) fn not_a_file(url: &Url) -> Option<Refusal> {
    gdrive::not_a_file(url)
}

/// The address to ask instead of `url`, when `url` is a site's link to a file rather than the
/// file (a Drive viewer link → its download address). None: ask `url` itself.
pub(crate) fn rewrite(url: &Url) -> Option<Url> {
    gdrive::rewrite(url).or_else(|| repository_file(url))
}

/// Same-origin public file pages. Never rewrite signed, credentialed or nonstandard URLs.
pub fn repository_file(url: &Url) -> Option<Url> {
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
    {
        return None;
    }
    let mut path: Vec<_> = url.path().split('/').collect();
    if path[1..].iter().any(|s| s.is_empty()) {
        return None;
    }
    let (i, raw) = match url.host_str()? {
        "github.com" => (3, "raw"),
        "codeberg.org" | "gitea.com"
            if path.len() >= 7
                && path[3] == "src"
                && matches!(path[4], "branch" | "tag" | "commit") =>
        {
            (3, "raw")
        }
        "gitlab.com" => (
            path.iter().position(|s| *s == "-").filter(|i| *i >= 3)? + 1,
            "raw",
        ),
        "huggingface.co" => {
            let start = if matches!(path[1], "datasets" | "spaces") {
                2
            } else {
                1
            };
            (
                (start + 1..=start + 2).find(|&i| path.get(i) == Some(&"blob"))?,
                "resolve",
            )
        }
        _ => return None,
    };
    if path.len() < i + 3
        || !matches!(path[i], "blob" | "src")
        || (path[i] == "src" && !matches!(url.host_str(), Some("codeberg.org" | "gitea.com")))
    {
        return None;
    }
    path[i] = raw;
    let mut file = url.clone();
    file.set_path(&path.join("/"));
    file.set_fragment(None);
    Some(file)
}

/// What the web page `page` (its first `PAGE_PEEK` bytes), answered 200 at `at`, says.
pub(crate) fn read_page(at: &Url, page: &[u8]) -> PageSays {
    if hosted_page(at) {
        let html = String::from_utf8_lossy(page);
        let mut found = None;
        let buttons = crate::html::tags(&html, "a")
            .chain(crate::html::tags(&html, "button"))
            .filter_map(|(_, tag)| {
                crate::html::attribute(tag, "data-download-url")
                    .or_else(|| crate::html::attribute(tag, "data-file-url"))
                    .or_else(|| crate::html::attribute(tag, "href"))
            })
            .filter_map(|value| at.join(crate::html::decode(&value).trim()).ok());
        // Read literal targets only. Never execute page scripts or guess between files.
        let literals = html.split("window.open(").skip(1).filter_map(|tail| {
            let arg = tail.trim_start();
            let Some(q @ ('"' | '\'')) = arg.chars().next() else {
                return None;
            };
            let (raw, end) = arg[1..].split_once(q)?;
            if !end.trim_start().starts_with([',', ')']) {
                return None;
            }
            at.join(raw).ok()
        });
        for file in literals.chain(buttons) {
            let host = file.host_str().unwrap_or("");
            if file.scheme() == "https"
                && file.port().is_none()
                && file.username().is_empty()
                && file.password().is_none()
                && (host == "fuckingfast.co" || host.ends_with(".fuckingfast.co"))
                && file.path().starts_with("/dl/")
                && file.path().len() > 4
            {
                if found.as_ref().is_some_and(|prev| prev != &file) {
                    return PageSays::Nothing;
                }
                found = Some(file);
            }
        }
        return found.map_or(PageSays::Nothing, PageSays::Next);
    }
    if !gdrive::is_drive_host(at) {
        return PageSays::Nothing;
    }
    gdrive::read_page(at, &String::from_utf8_lossy(page))
}

#[test]
fn repository_file_pages() {
    for host in ["codeberg.org", "gitea.com"] {
        for kind in ["tag", "branch", "commit"] {
            let page =
                Url::parse(&format!("https://{host}/org/proj/src/{kind}/main/f.zip")).unwrap();
            assert_eq!(
                repository_file(&page).unwrap().path(),
                format!("/org/proj/raw/{kind}/main/f.zip")
            );
        }
        for path in [
            "src/branch/main",
            "src/branch/main/file?token=abc",
            "src/unknown/main/file",
        ] {
            assert!(
                repository_file(&Url::parse(&format!("https://{host}/org/proj/{path}")).unwrap())
                    .is_none()
            );
        }
    }
    for (page, file) in [
        (
            "https://gitlab.com/team/group/repo/-/blob/main/dir/a%20b.zip#L8",
            "https://gitlab.com/team/group/repo/-/raw/main/dir/a%20b.zip",
        ),
        (
            "https://huggingface.co/org/model/blob/main/x.bin",
            "https://huggingface.co/org/model/resolve/main/x.bin",
        ),
        (
            "https://huggingface.co/datasets/team/data/blob/v1/a.parquet",
            "https://huggingface.co/datasets/team/data/resolve/v1/a.parquet",
        ),
        (
            "https://huggingface.co/bert/blob/main/config.json",
            "https://huggingface.co/bert/resolve/main/config.json",
        ),
    ] {
        let result = rewrite(&Url::parse(page).unwrap()).unwrap();
        assert_eq!(result.as_str(), file);
        assert!(rewrite(&result).is_none());
    }
    for value in [
        "https://huggingface.co/",
        "https://user@gitlab.com/a/b/-/blob/main/file",
        "https://gitlab.com/a/b/-/tree/main/folder",
        "https://huggingface.co.evil.test/org/model/blob/main/file",
        "https://huggingface.co/org/repo/blob/main/file?token=1",
        "https://gitlab.com/group/repo/-/blob/main",
    ] {
        assert!(rewrite(&Url::parse(value).unwrap()).is_none());
    }
}

#[test]
fn extra_file_controls_respect_origin() {
    let base = Url::parse("https://example.org/files/").unwrap();
    let html = r#"<div role="button" data-download-href="get?id=1&amp;v=2"></div>
        <area href="book.mobi"><button data-url="deck.pptx"></button>
        <button data-url="https://elsewhere.test/deck.pptx"></button>
        <div data-url="ignore.docx"></div><button data-url="javascript:alert(1)"></button>"#;
    let got = page_files(&base, html);
    assert_eq!(got.len(), 3, "{got:?}");
    for path in ["get?id=1&v=2", "book.mobi", "deck.pptx"] {
        assert!(got.contains(&format!("https://example.org/files/{path}")));
    }
}

#[test]
fn rendered_links() {
    assert_eq!(
        page_files(
            &Url::parse("https://example.org/").unwrap(),
            "<button data-download-url='/asset'><button data-download-url='https://other.org/item'>"
        ),
        vec!["https://example.org/asset"]
    );
    let base = Url::parse("https://example.org/").unwrap();
    assert_eq!(
        page_files(&base, "<a download href='/asset'>File</a>"),
        vec!["https://example.org/asset"]
    );
    let html = "<a href='https://example.org/a?x=1&amp;y=2'>file</a><a href='javascript:foo'>skip</a><a href='https://user@example.org/x'>skip</a>";
    assert_eq!(
        copied_links(html).unwrap(),
        vec!["https://example.org/a?x=1&y=2"]
    );
}
pub fn copied_links(html: &str) -> Result<Vec<String>, String> {
    if html.len() > 2 * 1024 * 1024 {
        return Err("Copy a smaller selection.".into());
    }
    let mut seen = std::collections::HashSet::new();
    let mut result = Vec::new();
    for (_, tag) in crate::html::tags(html, "a") {
        let Some(raw) = crate::html::attribute(tag, "href") else {
            continue;
        };
        let Ok(url) = Url::parse(crate::html::decode(&raw).trim()) else {
            continue;
        };
        if url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && seen.insert(url.to_string())
        {
            result.push(url.to_string());
            if result.len() > 1000 {
                return Err("Copy at most 1,000 links.".into());
            }
        }
    }
    if result.is_empty() {
        Err("No HTTPS links. Try Copy link address and paste the URL.".into())
    } else {
        Ok(result)
    }
}
pub fn page_files(base: &Url, page: &str) -> Vec<String> {
    let mut files = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let resolved_base = crate::html::tags(page, "base")
        .find_map(|(_, tag)| crate::html::attribute(tag, "href"))
        .and_then(|v| base.join(crate::html::decode(&v).trim()).ok());
    let relative_to = resolved_base.as_ref().unwrap_or(base);
    let links = crate::html::tags(page, "a")
        .chain(crate::html::tags(page, "area"))
        .chain(crate::html::tags(page, "div").filter(|(_, tag)| {
            crate::html::attribute(tag, "role")
                .is_some_and(|role| role.eq_ignore_ascii_case("button"))
        }))
        .chain(crate::html::tags(page, "button"))
        .map(|(_, tag)| (false, tag));
    let media = ["audio", "video", "source"]
        .into_iter()
        .flat_map(|kind| crate::html::tags(page, kind))
        .map(|(_, tag)| (true, tag));
    for (embedded, tag) in links.chain(media) {
        let explicit = crate::html::attribute(tag, "data-download-url")
            .or_else(|| crate::html::attribute(tag, "data-file-url"))
            .or_else(|| crate::html::attribute(tag, "data-download-href"));
        let download = explicit.is_some();
        let Some(href) = explicit
            .or_else(|| {
                if embedded {
                    crate::html::attribute(tag, "src")
                } else {
                    None
                }
            })
            .or_else(|| crate::html::attribute(tag, "data-href"))
            .or_else(|| crate::html::attribute(tag, "data-url"))
            .or_else(|| crate::html::attribute(tag, "href"))
        else {
            continue;
        };
        let decoded = crate::html::decode(&href);
        let raw = decoded.trim();
        if raw.is_empty() || raw.starts_with('#') || raw.len() > 16384 {
            continue;
        }
        let Ok(url) = relative_to.join(raw) else {
            continue;
        };
        if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
            continue;
        }
        let path = url.path().to_ascii_lowercase();
        let ext = path.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
        let file = download
            || crate::html::attribute(tag, "download").is_some()
            || matches!(
                ext,
                "rar"
                    | "safetensors"
                    | "gguf"
                    | "parquet"
                    | "zip"
                    | "7z"
                    | "gz"
                    | "xz"
                    | "bz2"
                    | "tar"
                    | "tgz"
                    | "iso"
                    | "exe"
                    | "msi"
                    | "msix"
                    | "apk"
                    | "dmg"
                    | "deb"
                    | "rpm"
                    | "torrent"
                    | "zst"
                    | "doc"
                    | "docx"
                    | "xlsx"
                    | "pptx"
                    | "txt"
                    | "jpeg"
                    | "gif"
                    | "avi"
                    | "aac"
                    | "pdf"
                    | "epub"
                    | "odt"
                    | "ods"
                    | "mobi"
                    | "azw3"
                    | "woff2"
                    | "ttf"
                    | "otf"
                    | "stl"
                    | "glb"
                    | "gltf"
                    | "csv"
                    | "mp4"
                    | "mp3"
                    | "mkv"
                    | "flac"
                    | "m4a"
                    | "wav"
                    | "ogg"
                    | "webm"
                    | "mov"
                    | "opus"
                    | "jpg"
                    | "png"
                    | "webp"
            )
            || (ext.len() == 3 && ext.bytes().all(|b| b.is_ascii_digit()));
        if ((url.origin() == base.origin() && file) || expects_file(&url))
            && seen.insert(url.to_string())
        {
            files.push(url.to_string());
            if files.len() > 2000 {
                break;
            }
        }
    }
    files
}

pub async fn collect_page(url: Url, opts: crate::Options) -> Result<Vec<String>, String> {
    collect_listing(url, opts, false).await
}

fn children(base: &Url, html: &str) -> Vec<Url> {
    let mut result = Vec::new();
    if !base.path().ends_with('/') {
        return result;
    }
    for (_, tag) in crate::html::tags(html, "a") {
        let Some(href) = crate::html::attribute(tag, "href") else {
            continue;
        };
        let Ok(child) = base.join(&href) else {
            continue;
        };
        if child.origin() != base.origin()
            || child.query().is_some()
            || child.fragment().is_some()
            || !child.username().is_empty()
            || child.password().is_some()
        {
            continue;
        }
        let Some(part) = child
            .path()
            .strip_prefix(base.path())
            .and_then(|p| p.strip_suffix('/'))
        else {
            continue;
        };
        if part.is_empty() || part.contains(['/', '%']) || result.contains(&child) {
            continue;
        }
        result.push(child);
        if result.len() > 32 {
            break;
        }
    }
    result
}

#[test]
fn listing_children() {
    let base = Url::parse("https://example.org/releases/").unwrap();
    let urls = children(
        &base,
        "<a href='one/'><a href='../'><a href='//other.org/releases/a/'><a href='one/'><a href='a/b/'><a href='?sort=1'>",
    );
    assert_eq!(urls, vec![base.join("one/").unwrap()]);
}

pub async fn collect_listing(
    url: Url,
    opts: crate::Options,
    nested: bool,
) -> Result<Vec<String>, String> {
    let client = crate::http_client(&opts, &url).map_err(|_| "Network unavailable")?;
    let mut todo = std::collections::VecDeque::from([(url, 0)]);
    let mut files = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut pages = 1;
    while let Some((url, depth)) = todo.pop_front() {
        let mut resp = client
            .get(url.clone())
            .timeout(std::time::Duration::from_secs(20))
            .send()
            .await
            .map_err(|_| "Page request failed")?;
        if !resp.status().is_success()
            || resp.url().scheme() != "https"
            || resp.headers().contains_key("cf-mitigated")
        {
            return Err("Page unavailable or requires browser verification".into());
        }
        if !resp
            .headers()
            .get("content-type")
            .and_then(|h| h.to_str().ok())
            .is_some_and(|t| t.to_ascii_lowercase().starts_with("text/html"))
        {
            return Err("Expected a public HTML page".into());
        }
        let mut bytes = vec![];
        while let Some(chunk) = resp.chunk().await.map_err(|_| "Page read failed")? {
            if bytes.len() + chunk.len() > 2 * 1024 * 1024 {
                return Err("Page exceeds 2 MiB".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        if depth > 0 && resp.url() != &url {
            return Err("Subfolder redirected. Review it separately.".into());
        }
        let html = String::from_utf8_lossy(&bytes);
        for file in page_files(resp.url(), &html) {
            if seen.insert(file.clone()) {
                files.push(file);
            }
            if files.len() > 2000 {
                return Err("More than 2,000 links".into());
            }
        }
        if nested {
            for child in children(resp.url(), &html) {
                pages += 1;
                if pages > 33 || depth >= 4 {
                    return Err("Folder tree too large. Select a smaller folder.".into());
                }
                todo.push_back((child, depth + 1));
            }
        }
    }
    match files.len() {
        0 => Err("No supported public links found".into()),
        2001.. => Err("More than 2,000 links".into()),
        _ => Ok(files),
    }
}

#[test]
#[ignore = "live public listing"]
fn live_listing() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let files = rt
        .block_on(collect_page(
            Url::parse("https://www.python.org/ftp/python/3.12.0/").unwrap(),
            Default::default(),
        ))
        .unwrap();
    assert!(files.iter().any(|u| u.ends_with("/Python-3.12.0.tar.xz")));
    println!("{} public files", files.len());
}

#[test]
fn listing_base_and_file_hosts() {
    let base = Url::parse("https://example.org/downloads/").unwrap();
    let page = r##"<base href="../assets/"><a href="tool.MSI?key=abc!"><a href="./tool.MSI?key=abc!">
        <a href="https://drive.google.com/file/d/abc123456789xyz1234567890abc/view">
        <a href="https://drive.google.com.evil.example/file/d/abc123456789xyz1234567890abc/view">
        <a download href="#fake"><a download href=""><a href="https://user@example.org/b.zip">"##;
    assert_eq!(
        page_files(&base, page),
        vec![
            "https://example.org/assets/tool.MSI?key=abc!",
            "https://drive.google.com/file/d/abc123456789xyz1234567890abc/view"
        ]
    );
    assert!(page_files(&base, "<base href='https://other.org/'><a href='a.zip'>").is_empty());
}

#[test]
fn collect_public_links() {
    let base = Url::parse("https://example.org/set/").unwrap();
    let files = page_files(
        &base,
        "<a href='a.zip'>a</a><a href='a.zip'>copy</a><a href='../b.part02.rar'>b</a><a href='javascript:bad.zip'>bad</a><a href='https://other.org/x.zip'>other</a>",
    );
    assert_eq!(
        files,
        vec![
            "https://example.org/set/a.zip",
            "https://example.org/b.part02.rar"
        ]
    );
}
#[test]
fn public_file_button() {
    let u = Url::parse("https://fuckingfast.co/abc123def456#part01.rar").unwrap();
    let page = br#"window.open("https://download.fuckingfast.co/dl/file?x=1")"#;
    assert!(matches!(read_page(&u, page), PageSays::Next(_)));
    assert!(expects_file(&u));
    assert!(
        matches!(read_page(&u,br#"<button data-file-url="/dl/test?a=1&amp;b=2">Save</button>"#),
        PageSays::Next(url) if url.as_str()=="https://fuckingfast.co/dl/test?a=1&b=2")
    );
    assert!(matches!(
        read_page(
            &u,
            br#"<a href="/dl/first">x</a><a href="/dl/second">y</a>"#
        ),
        PageSays::Nothing
    ));
    for bad in [
        "https://evil.org/dl/x",
        "https://fuckingfast.co.evil.org/dl/x",
        "javascript:alert(1)",
    ] {
        assert!(matches!(
            read_page(&u, format!("window.open('{bad}')").as_bytes()),
            PageSays::Nothing
        ));
    }
    assert!(matches!(read_page(&u, b"Just a moment"), PageSays::Nothing));
}

/// An answer that is a site's refusal by where it ended (`at`, asked as `asked`) and its status.
pub(crate) fn refused(asked: &Url, at: &Url, status: u16) -> Option<Refusal> {
    gdrive::refused(asked, at, status)
}

/// `a` and `b` are one party's hosts (Drive's three): the user's credentials given for one go to
/// the other, as the browser's own `.google.com` cookies do (see `gdrive::same_party`).
pub(crate) fn same_party(a: &Url, b: &Url) -> bool {
    gdrive::same_party(a, b)
}

/// The User-Agent a site's hosts want instead of MDM's default (Drive: a browser's, see
/// `gdrive::USER_AGENT`). None: the download's own.
pub(crate) fn user_agent(url: &Url) -> Option<&'static str> {
    gdrive::user_agent(url)
}

/// Where to ask once more before a site's refusal at `at` is reported (Drive: whether the ID is
/// a Google Doc, which Drive's file address answers with an error page).
pub(crate) fn second_look(at: &Url) -> Option<Url> {
    gdrive::second_look(at)
}

/// `at` is a site's address for a file: a web page from it without a file name is the site
/// talking, never the file (it is an error, not saved).
pub(crate) fn expects_file(at: &Url) -> bool {
    hosted_page(at) || gdrive::expects_file(at) || repository_file(at).is_some()
}

pub(crate) fn hosted_page(at: &Url) -> bool {
    let id = at.path().strip_prefix('/').unwrap_or("");
    at.scheme() == "https"
        && at.port().is_none()
        && at.username().is_empty()
        && at.password().is_none()
        && matches!(at.host_str(), Some("fuckingfast.co" | "www.fuckingfast.co"))
        && id.len() == 12
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

#[test]
fn collects_public_direct_media_without_scripts_or_foreign_sources() {
    let base = Url::parse("https://example.org/").unwrap();
    let page = "<audio src='/a.m4a'><video src='/b.webm'><source src='/b.webm'><source src='https://other.org/a.mp3'><source src='/live.m3u8'>";
    assert_eq!(
        page_files(&base, page),
        vec!["https://example.org/a.m4a", "https://example.org/b.webm"]
    );
}
