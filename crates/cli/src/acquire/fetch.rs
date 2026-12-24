use super::*;
// ----- fetching

/// Why a fetch did not give a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    /// The address is not one this tool may fetch.
    NotAllowed(String),
    Network(String),
    TooLarge,
    Status(u16),
    TooManyRedirects,
    /// The reply is not the kind of thing asked for.
    WrongType(String),
    /// Given up before the reply came: stopped, or no longer wanted.
    Abandoned(&'static str),
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FetchError::NotAllowed(why) => f.write_str(why),
            FetchError::Network(why) => write!(f, "the request failed: {why}"),
            FetchError::TooLarge => f.write_str("the reply is larger than the limit"),
            FetchError::Status(s) => write!(f, "the server answered {s}"),
            FetchError::TooManyRedirects => f.write_str("too many redirects"),
            FetchError::WrongType(what) => f.write_str(what),
            FetchError::Abandoned(why) => f.write_str(why),
        }
    }
}

impl From<FetchError> for CliError {
    fn from(e: FetchError) -> Self {
        let code = match e {
            FetchError::NotAllowed(_) => ErrorCode::BadRequest,
            _ => ErrorCode::Io,
        };
        CliError::new(code, e.to_string())
    }
}

/// One reply, redirects not followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hop {
    pub status: u16,
    pub location: Option<String>,
    pub content_type: String,
    pub body: Vec<u8>,
}

/// One GET, with the body read up to `max_bytes` (more is `TooLarge`) and no
/// redirect followed: [`fetch_confined`] decides where to go next.
pub trait Transport: Send {
    fn get(&mut self, url: &str, max_bytes: usize) -> Result<Hop, FetchError>;
    /// A client like this one, for a fetch made while the project is not
    /// locked (T-652).
    fn fork(&self) -> Box<dyn Transport>;
}

/// The HTTPS client. TLS and root certificates are Windows' own, a redirect
/// is never followed here, and no header names the user or the project.
pub struct UreqTransport {
    http: ureq::Agent,
    https_only: bool,
}

impl Default for UreqTransport {
    fn default() -> Self {
        UreqTransport::new()
    }
}

impl UreqTransport {
    pub fn new() -> Self {
        UreqTransport::build(true)
    }

    pub(super) fn build(https_only: bool) -> Self {
        let config = ureq::Agent::config_builder()
            .tls_config(
                TlsConfig::builder()
                    .provider(TlsProvider::NativeTls)
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .max_redirects(0)
            .user_agent("archviz")
            .build();
        UreqTransport {
            http: config.new_agent(),
            https_only,
        }
    }
}

impl Transport for UreqTransport {
    fn fork(&self) -> Box<dyn Transport> {
        Box::new(UreqTransport {
            http: self.http.clone(),
            https_only: self.https_only,
        })
    }

    fn get(&mut self, url: &str, max_bytes: usize) -> Result<Hop, FetchError> {
        if self.https_only && !url.starts_with("https://") {
            return Err(FetchError::NotAllowed("only https is fetched".to_string()));
        }
        let mut reply = self
            .http
            .get(url)
            .call()
            .map_err(|e| FetchError::Network(e.to_string()))?;
        let header = |name: &str| {
            reply
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        };
        let location = header("location");
        let content_type = header("content-type").unwrap_or_default();
        let status = reply.status().as_u16();
        let limit = u64::try_from(max_bytes).unwrap_or(u64::MAX);
        let body = reply
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|e| match e {
                ureq::Error::BodyExceedsLimit(_) => FetchError::TooLarge,
                other => FetchError::Network(other.to_string()),
            })?;
        Ok(Hop {
            status,
            location,
            content_type,
            body,
        })
    }
}

/// `url` as an https address on `domain` and nothing else, or why not. The
/// authority must equal the domain exactly: no user info, no port, no
/// look-alike host, no backslash. A fragment is dropped.
pub fn target(url: &str, domain: &str) -> Result<String, FetchError> {
    let refuse = |why: &str| FetchError::NotAllowed(why.to_string());
    if url.len() > MAX_URL
        || !url.bytes().all(|b| b.is_ascii_graphic())
        || url.contains(['\\', '@'])
    {
        return Err(refuse("the address has characters a fetch does not take"));
    }
    let url = url.split('#').next().unwrap_or_default();
    let rest = match (url.get(..8), url.get(8..)) {
        (Some(head), Some(rest)) if head.eq_ignore_ascii_case("https://") => rest,
        _ => return Err(refuse("only https addresses are fetched")),
    };
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, tail) = (rest.get(..end), rest.get(end..));
    match (authority, tail) {
        (Some(a), Some(tail)) if a.eq_ignore_ascii_case(domain) => {
            Ok(format!("https://{domain}{tail}"))
        }
        _ => Err(refuse("the address is not on the approved domain")),
    }
}

/// Where a redirect or a link points, as an absolute address text (not yet
/// checked).
pub(crate) fn resolve(base: &str, reference: &str) -> String {
    let reference = reference.trim();
    if reference.contains("://") {
        return reference.to_string();
    }
    let after = base.get(8..).unwrap_or_default();
    let host_end = after.find(['/', '?']).unwrap_or(after.len());
    let origin = base.get(..8 + host_end).unwrap_or(base);
    if let Some(rest) = reference.strip_prefix("//") {
        return format!("https://{rest}");
    }
    if reference.starts_with('/') {
        return format!("{origin}{reference}");
    }
    let path = base.get(origin.len()..).unwrap_or_default();
    let path = path.split('?').next().unwrap_or_default();
    let dir = path.rfind('/').and_then(|i| path.get(..=i)).unwrap_or("/");
    format!("{origin}{dir}{reference}")
}

/// A reply the fetch accepted.
#[derive(Debug)]
pub struct Fetched {
    pub content_type: String,
    pub body: Vec<u8>,
}

/// Fetches `url`, which must be on `domain`, following at most a few
/// redirects, each checked the same way, so no reply from elsewhere is read.
pub fn fetch_confined(
    transport: &mut dyn Transport,
    domain: &str,
    url: &str,
    max_bytes: usize,
) -> Result<Fetched, FetchError> {
    let mut url = target(url, domain)?;
    for _ in 0..=MAX_REDIRECTS {
        let hop = transport.get(&url, max_bytes)?;
        match hop.status {
            200 => {
                return Ok(Fetched {
                    content_type: hop.content_type,
                    body: hop.body,
                });
            }
            301 | 302 | 303 | 307 | 308 => {
                let to = hop.location.ok_or(FetchError::Status(hop.status))?;
                url = target(&resolve(&url, &to), domain)?;
            }
            other => return Err(FetchError::Status(other)),
        }
    }
    Err(FetchError::TooManyRedirects)
}
